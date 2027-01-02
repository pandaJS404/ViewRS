//! 多格式图片解码管线（Clean-Room 设计参考 `woelper/oculante`，不含任何 GPL 资源）。
//!
//! 默认使用 `image` crate 解码主流光栅格式并自动应用 EXIF 方向校正；
//! `svg`（`resvg`）与 `jxl`（`jxl-oxide`）通过 Cargo optional feature 独立启用。

use std::fs::{self, File};
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use exif::{In, Reader, Tag};
use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{
    FilterType as FirFilter, MulDiv, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use gpui::{RenderImage, swap_rgba_pa_to_bgra};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, RgbImage, RgbaImage,
};
use smallvec::smallvec;
use thiserror::Error;

use crate::icc::RgbIccTransform;
use crate::raw_preview;

/// 单张动图最多保留的帧数上限，防止异常大文件耗尽内存。
pub const MAX_ANIM_FRAMES: usize = 300;
/// 单张动图允许占用的渲染帧内存上限（128 MiB）。
const MAX_ANIM_BYTES: usize = 128 * 1024 * 1024;

/// 解码管线错误类型。
#[derive(Debug, Error)]
#[must_use]
pub enum DecodeError {
    /// 文件读取失败。
    #[error("读取图片文件失败：{0}")]
    Io(#[from] std::io::Error),
    /// `image` crate 解码失败。
    #[error("解码图片失败：{0}")]
    Image(#[from] image::ImageError),
    /// 当前构建未启用该可选格式 feature。
    #[cfg_attr(all(feature = "svg", feature = "jxl"), allow(dead_code))]
    #[error("当前构建未启用 {format} 格式支持，请使用 `--features {feature}` 重新编译")]
    FeatureDisabled {
        /// 格式名称。
        format: &'static str,
        /// 对应的 Cargo feature 名称。
        feature: &'static str,
    },
    /// 可选解码器内部错误。
    #[cfg_attr(not(any(feature = "svg", feature = "jxl")), allow(dead_code))]
    #[error("{format} 解码失败：{message}")]
    OptionalDecoder {
        /// 格式名称。
        format: &'static str,
        /// 错误描述。
        message: String,
    },
}

/// 90° 旋转方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    /// 顺时针旋转 90°。
    Cw90,
    /// 逆时针旋转 90°。
    Ccw90,
}

/// 动图中的单帧 GPU 渲染句柄与帧延迟（仅保存单份 BGRA 缓冲，节省 50% 内存）。
#[derive(Clone, Debug)]
pub struct AnimationFrame {
    /// 预乘 BGRA8 格式的 GPUI 渲染句柄。
    pub render_image: Arc<RenderImage>,
    /// 帧宽度（像素）。
    pub width: u32,
    /// 帧高度（像素）。
    pub height: u32,
    /// 该帧显示时长。
    pub delay: Duration,
}

/// 动图完整帧序列（至少包含 2 帧）。
#[derive(Clone, Debug)]
pub struct AnimationData {
    /// 按播放顺序排列的帧列表。
    pub frames: Vec<AnimationFrame>,
}

impl AnimationData {
    /// 返回动图总帧数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// 获取指定索引帧（越界时自动取模）。
    #[must_use]
    pub fn frame_at(&self, index: usize) -> Option<&AnimationFrame> {
        if self.frames.is_empty() {
            return None;
        }
        Some(&self.frames[index % self.frames.len()])
    }

    /// 估算全部帧占用的内存字节数（单份 BGRA 缓冲）。
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        self.frames
            .iter()
            .map(|f| {
                let pixels = (f.width as usize).saturating_mul(f.height as usize);
                pixels.saturating_mul(4)
            })
            .fold(0usize, usize::saturating_add)
    }

    /// 按指定方向无损旋转所有动图帧。
    #[must_use]
    pub fn rotated(&self, direction: Rotation) -> Self {
        let frames = self
            .frames
            .iter()
            .map(|frame| {
                let (render_image, width, height) =
                    rotate_render_image(&frame.render_image, frame.width, frame.height, direction);
                AnimationFrame {
                    render_image,
                    width,
                    height,
                    delay: frame.delay,
                }
            })
            .collect();
        Self { frames }
    }

    /// 将全部动画帧沿水平或垂直方向镜像翻转。
    #[must_use]
    pub fn flipped(&self, horizontal: bool) -> Self {
        let frames = self
            .frames
            .iter()
            .map(|frame| AnimationFrame {
                render_image: flip_render_image(
                    &frame.render_image,
                    frame.width,
                    frame.height,
                    horizontal,
                ),
                width: frame.width,
                height: frame.height,
                delay: frame.delay,
            })
            .collect();
        Self { frames }
    }
}

/// 默认显示代理最长边（像素）：适应窗口浏览时大幅降低 4K/8K 原图与 GPU 纹理内存，
/// 放大超过代理分辨率或执行复制/打印/编辑/转换时自动切换完整原图。
pub const DISPLAY_PROXY_MAX_EDGE: u32 = 2048;
/// GPU 渲染允许的最大纹理边长（对齐 macOS Metal 与 Windows Direct3D 11 的 16384px 上限）。
pub const MAX_GPU_TEXTURE_EDGE: u32 = 16384;
/// GPU 显示纹理允许的最大总像素数（3600 万像素 ≈ 单帧 BGRA8 137 MiB）：
/// 保留 4K/5K/6K/8K（33.2 MP）照片与 16384×617 超长卷轴（10.1 MP）原样锐利，
/// 同时把 10000×10000 / 43890×38875 等方形超大图放大时的 CPU+GPU 纹理总占用控制在 ~300–350 MiB 以内。
pub const MAX_GPU_TEXTURE_PIXELS: u64 = 36_000_000;
/// 超长图（单边 > 16384px 的条漫/网页长截图/长卷轴）分段切片的单段最大边长（2048px：单片仅 ~6 MiB，解压 ~12ms）。
pub const STRIP_TILE_EDGE: u32 = 2048;
/// 超长图分段切片允许的总像素预算（1.28 亿像素 ≈ 完整无损覆盖 `800×128000` / `1000×128000` 条漫，
/// 内存中以 `flate2` 快速压缩常驻，仅向 GPU 上传屏幕可见的 1–2 段切片并即时回收离屏纹理）。
pub const MAX_STRIP_TOTAL_PIXELS: u64 = 128_000_000;

/// 超长图分段切片的拼接方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripOrientation {
    /// 纵向超长图（沿 Y 轴从上到下无缝拼接）。
    Vertical,
    /// 横向超长图（沿 X 轴从左到右无缝拼接）。
    Horizontal,
}

/// 超长图中的单段高清切片（常驻内存为快速 deflate 压缩载荷，进入视口时按需解压并上传 GPU）。
#[derive(Clone, Debug)]
pub struct ImageStrip {
    /// `flate2` 快速压缩后的预乘 BGRA8 字节流。
    compressed_bgra: Arc<[u8]>,
    /// 本切片像素宽度。
    pub width: u32,
    /// 本切片像素高度。
    pub height: u32,
    /// 本切片在整图主轴上的归一化起点（`0.0..=1.0`）。
    pub offset_ratio: f32,
    /// 本切片在整图主轴上的归一化跨度（`0.0..=1.0`）。
    pub span_ratio: f32,
}

impl ImageStrip {
    /// 将压缩载荷即时解压为可供 GPUI 上传的预乘 BGRA8 `RenderImage`（仅对视口可见切片调用）。
    #[must_use]
    pub fn materialize(&self) -> Arc<RenderImage> {
        let expected = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        let mut out = Vec::with_capacity(expected);
        let decoder = flate2::read::DeflateDecoder::new(&self.compressed_bgra[..]);
        let mut limited = decoder.take((expected as u64).saturating_add(1));
        let ok = Read::read_to_end(&mut limited, &mut out).is_ok() && out.len() == expected;
        let img = if ok {
            RgbaImage::from_raw(self.width, self.height, out)
        } else {
            None
        }
        .unwrap_or_else(|| RgbaImage::new(self.width.max(1), self.height.max(1)));
        Arc::new(RenderImage::new(smallvec![Frame::new(img)]))
    }

    fn compress_bgra(raw: &[u8]) -> Arc<[u8]> {
        let mut encoder = flate2::write::DeflateEncoder::new(
            Vec::with_capacity((raw.len() / 8).max(256)),
            flate2::Compression::fast(),
        );
        let _ = std::io::Write::write_all(&mut encoder, raw);
        let bytes = encoder.finish().unwrap_or_default();
        Arc::from(bytes.into_boxed_slice())
    }
}

/// 超长图高清分段纹理集合（绕过 GPU 单纹理 `16384px` 硬件上限，实现 100% 物理像素级清晰渲染）。
#[derive(Clone, Debug)]
pub struct ImageStrips {
    /// 切片主轴拼接方向。
    pub orientation: StripOrientation,
    /// 按主轴顺序排列的切片列表。
    pub tiles: Vec<ImageStrip>,
}

impl ImageStrips {
    /// 估算全部压缩切片占用的 CPU 内存字节数。
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        self.tiles
            .iter()
            .map(|t| t.compressed_bgra.len())
            .fold(0usize, usize::saturating_add)
    }

    /// 逐片解压、旋转并重新压缩，同步翻转主轴方向与顺序（全程仅占用单片临时内存）。
    #[must_use]
    pub fn rotated(&self, direction: Rotation) -> Self {
        let next_orientation = match self.orientation {
            StripOrientation::Vertical => StripOrientation::Horizontal,
            StripOrientation::Horizontal => StripOrientation::Vertical,
        };
        let reverse = matches!(
            (self.orientation, direction),
            (StripOrientation::Vertical, Rotation::Cw90)
                | (StripOrientation::Horizontal, Rotation::Ccw90)
        );
        let ordered: Vec<&ImageStrip> = if reverse {
            self.tiles.iter().rev().collect()
        } else {
            self.tiles.iter().collect()
        };
        let mut rotated_raw = Vec::with_capacity(ordered.len());
        let mut total_axis: u64 = 0;
        for tile in ordered {
            let live = tile.materialize();
            let (rotated_img, w, h) =
                rotate_render_image(&live, tile.width, tile.height, direction);
            let compressed_bgra = rotated_img
                .as_bytes(0)
                .map(ImageStrip::compress_bgra)
                .unwrap_or_else(|| Arc::from(Vec::new().into_boxed_slice()));
            let axis = match next_orientation {
                StripOrientation::Vertical => u64::from(h),
                StripOrientation::Horizontal => u64::from(w),
            };
            total_axis = total_axis.saturating_add(axis);
            rotated_raw.push((compressed_bgra, w, h, axis));
        }
        let inv_total = 1.0_f32 / (total_axis.max(1) as f32);
        let mut cursor: u64 = 0;
        let tiles = rotated_raw
            .into_iter()
            .map(|(compressed_bgra, width, height, axis)| {
                let offset_ratio = cursor as f32 * inv_total;
                let span_ratio = axis as f32 * inv_total;
                cursor = cursor.saturating_add(axis);
                ImageStrip {
                    compressed_bgra,
                    width,
                    height,
                    offset_ratio,
                    span_ratio,
                }
            })
            .collect();
        Self {
            orientation: next_orientation,
            tiles,
        }
    }

    /// 将全部超长条切片沿水平或垂直方向镜像翻转。
    #[must_use]
    pub fn flipped(&self, horizontal: bool) -> Self {
        let reverse = match self.orientation {
            StripOrientation::Vertical => !horizontal,
            StripOrientation::Horizontal => horizontal,
        };
        let ordered: Vec<&ImageStrip> = if reverse {
            self.tiles.iter().rev().collect()
        } else {
            self.tiles.iter().collect()
        };
        let mut flipped_raw = Vec::with_capacity(ordered.len());
        let mut total_axis: u64 = 0;
        for tile in ordered {
            let live = tile.materialize();
            let flipped_img = flip_render_image(&live, tile.width, tile.height, horizontal);
            let compressed_bgra = flipped_img
                .as_bytes(0)
                .map(ImageStrip::compress_bgra)
                .unwrap_or_else(|| Arc::from(Vec::new().into_boxed_slice()));
            let axis = match self.orientation {
                StripOrientation::Vertical => u64::from(tile.height),
                StripOrientation::Horizontal => u64::from(tile.width),
            };
            total_axis = total_axis.saturating_add(axis);
            flipped_raw.push((compressed_bgra, tile.width, tile.height, axis));
        }
        let inv_total = 1.0_f32 / (total_axis.max(1) as f32);
        let mut cursor: u64 = 0;
        let tiles = flipped_raw
            .into_iter()
            .map(|(compressed_bgra, width, height, axis)| {
                let offset_ratio = cursor as f32 * inv_total;
                let span_ratio = axis as f32 * inv_total;
                cursor = cursor.saturating_add(axis);
                ImageStrip {
                    compressed_bgra,
                    width,
                    height,
                    offset_ratio,
                    span_ratio,
                }
            })
            .collect();
        Self {
            orientation: self.orientation,
            tiles,
        }
    }
}

/// 2D 压缩瓦片网格（每片边长 `TILE_GRID_EDGE = 2048px`，单瓦片 zlib-fast 压缩常驻内存，零常驻显存），
/// 让 36 MP–128 MP 的方形/大幅光栅图（如 `10000×10000`、`12000×8000`、`16384×16384`、超大 JPEG 等）
/// 在 100% 1:1 放大时仅解压屏幕可见的 1–4 块瓦片，实现高清晰度且不爆显存。
#[derive(Clone, Debug)]
pub struct ImageTileGrid {
    pub full_width: u32,
    pub full_height: u32,
    pub tile_edge: u32,
    pub cols: usize,
    pub rows: usize,
    /// 按行主序存储 `rows * cols` 块压缩预乘 BGRA8 瓦片。
    pub tiles: Vec<ImageStrip>,
}

const TILE_GRID_EDGE: u32 = 2048;

impl ImageTileGrid {
    /// 估算全部压缩瓦片占用的 CPU 内存字节数。
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        self.tiles
            .iter()
            .map(|t| t.compressed_bgra.len())
            .fold(0usize, usize::saturating_add)
    }

    /// 逐片解压、旋转并重排 2D 网格索引（峰值临时内存仅为单片瓦片）。
    #[must_use]
    pub fn rotated(&self, direction: Rotation) -> Self {
        let next_cols = self.rows;
        let next_rows = self.cols;
        let mut next_tiles: Vec<Option<ImageStrip>> = vec![None; next_cols * next_rows];
        for r in 0..self.rows {
            for c in 0..self.cols {
                let tile = &self.tiles[r * self.cols + c];
                let live = tile.materialize();
                let (rotated_img, w, h) =
                    rotate_render_image(&live, tile.width, tile.height, direction);
                let compressed_bgra = rotated_img
                    .as_bytes(0)
                    .map(ImageStrip::compress_bgra)
                    .unwrap_or_else(|| Arc::from(Vec::new().into_boxed_slice()));
                let (nr, nc) = match direction {
                    Rotation::Cw90 => (c, self.rows - 1 - r),
                    Rotation::Ccw90 => (self.cols - 1 - c, r),
                };
                next_tiles[nr * next_cols + nc] = Some(ImageStrip {
                    compressed_bgra,
                    width: w,
                    height: h,
                    offset_ratio: 0.0,
                    span_ratio: 0.0,
                });
            }
        }
        let tiles = next_tiles.into_iter().flatten().collect();
        Self {
            full_width: self.full_height,
            full_height: self.full_width,
            tile_edge: self.tile_edge,
            cols: next_cols,
            rows: next_rows,
            tiles,
        }
    }

    /// 逐片镜像翻转并同步重排 2D 网格索引。
    #[must_use]
    pub fn flipped(&self, horizontal: bool) -> Self {
        let mut next_tiles: Vec<Option<ImageStrip>> = vec![None; self.cols * self.rows];
        for r in 0..self.rows {
            for c in 0..self.cols {
                let tile = &self.tiles[r * self.cols + c];
                let live = tile.materialize();
                let flipped_img = flip_render_image(&live, tile.width, tile.height, horizontal);
                let compressed_bgra = flipped_img
                    .as_bytes(0)
                    .map(ImageStrip::compress_bgra)
                    .unwrap_or_else(|| Arc::from(Vec::new().into_boxed_slice()));
                let (nr, nc) = if horizontal {
                    (r, self.cols - 1 - c)
                } else {
                    (self.rows - 1 - r, c)
                };
                next_tiles[nr * self.cols + nc] = Some(ImageStrip {
                    compressed_bgra,
                    width: tile.width,
                    height: tile.height,
                    offset_ratio: 0.0,
                    span_ratio: 0.0,
                });
            }
        }
        let tiles = next_tiles.into_iter().flatten().collect();
        Self {
            full_width: self.full_width,
            full_height: self.full_height,
            tile_edge: self.tile_edge,
            cols: self.cols,
            rows: self.rows,
            tiles,
        }
    }
}

/// D4 二面体群变换（先按需水平翻转，再顺时针旋转 `rot_cw * 90°`），
/// 用于在零磁盘重载的前提下同步跟踪超大未压缩 TIFF 的 EXIF 初始方向、用户旋转与镜像翻转。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct D4Transform {
    flip_h: bool,
    rot_cw: u8,
}

impl D4Transform {
    #[inline]
    fn from_exif(orientation: u16) -> Self {
        match orientation {
            2 => Self {
                flip_h: true,
                rot_cw: 0,
            },
            3 => Self {
                flip_h: false,
                rot_cw: 2,
            },
            4 => Self {
                flip_h: true,
                rot_cw: 2,
            },
            5 => Self {
                flip_h: true,
                rot_cw: 3,
            },
            6 => Self {
                flip_h: false,
                rot_cw: 1,
            },
            7 => Self {
                flip_h: true,
                rot_cw: 1,
            },
            8 => Self {
                flip_h: false,
                rot_cw: 3,
            },
            _ => Self {
                flip_h: false,
                rot_cw: 0,
            },
        }
    }

    #[inline]
    fn then_rotate(self, dir: Rotation) -> Self {
        let delta = match dir {
            Rotation::Cw90 => 1,
            Rotation::Ccw90 => 3,
        };
        Self {
            flip_h: self.flip_h,
            rot_cw: (self.rot_cw + delta) % 4,
        }
    }

    #[inline]
    fn then_flip(self, horizontal: bool) -> Self {
        if horizontal {
            Self {
                flip_h: !self.flip_h,
                rot_cw: (4 - (self.rot_cw % 4)) % 4,
            }
        } else {
            Self {
                flip_h: !self.flip_h,
                rot_cw: (6 - (self.rot_cw % 4)) % 4,
            }
        }
    }

    #[inline]
    fn swaps_dims(self) -> bool {
        self.rot_cw % 2 == 1
    }

    /// 将显示空间归一化坐标 `(du, dv)` 逆映射到磁盘原始像素空间 `(ru, rv)`。
    #[inline]
    fn inverse_uv(self, du: f64, dv: f64) -> (f64, f64) {
        let (x, y) = match self.rot_cw % 4 {
            1 => (dv, 1.0 - du),
            2 => (1.0 - du, 1.0 - dv),
            3 => (1.0 - dv, du),
            _ => (du, dv),
        };
        if self.flip_h { (1.0 - x, y) } else { (x, y) }
    }

    /// 将局部补丁原始像素坐标 `(x, y) ∈ [0, w] × [0, h]` 正映射到变换后的补丁坐标。
    #[inline]
    fn forward_point(self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
        let fx = if self.flip_h { w - x } else { x };
        let fy = y;
        match self.rot_cw % 4 {
            1 => (h - fy, fx),
            2 => (w - fx, h - fy),
            3 => (fy, w - fx),
            _ => (fx, fy),
        }
    }

    /// 对 BGRA8 像素块执行正向 D4 变换（恒等变换零拷贝直接返回）。
    fn apply_to_bgra(self, src: Vec<u8>, w: u32, h: u32) -> (Vec<u8>, u32, u32) {
        let r = self.rot_cw % 4;
        if !self.flip_h && r == 0 {
            return (src, w, h);
        }
        let (out_w, out_h) = if self.swaps_dims() { (h, w) } else { (w, h) };
        let wu = w as usize;
        let hu = h as usize;
        let owu = out_w as usize;
        let mut dst = vec![0u8; owu.saturating_mul(out_h as usize).saturating_mul(4)];
        for sy in 0..hu {
            let src_row = sy * wu;
            for sx in 0..wu {
                let fx = if self.flip_h { wu - 1 - sx } else { sx };
                let fy = sy;
                let (dx, dy) = match r {
                    1 => (hu - 1 - fy, fx),
                    2 => (wu - 1 - fx, hu - 1 - fy),
                    3 => (fy, wu - 1 - fx),
                    _ => (fx, fy),
                };
                let s_off = (src_row + sx) * 4;
                let d_off = (dy * owu + dx) * 4;
                dst[d_off..d_off + 4].copy_from_slice(&src[s_off..s_off + 4]);
            }
        }
        (dst, out_w, out_h)
    }
}

/// 超大未压缩 TIFF 的轻量磁盘随机寻址源（仅存条带偏移，零像素常驻内存），
/// 供放大视口按需直读原图局部无损像素，避免被 16384px 底图缩放拖糊。
#[derive(Clone, Debug)]
pub struct DiskTiffSource {
    path: PathBuf,
    width: u32,
    height: u32,
    samples_per_pixel: u16,
    photometric: u16,
    rows_per_strip: u32,
    strip_offsets: Vec<u64>,
    transform: D4Transform,
}

impl DiskTiffSource {
    fn rotated(&self, dir: Rotation) -> Self {
        let mut next = self.clone();
        next.transform = next.transform.then_rotate(dir);
        next
    }

    fn flipped(&self, horizontal: bool) -> Self {
        let mut next = self.clone();
        next.transform = next.transform.then_flip(horizontal);
        next
    }
}

/// SVG 矢量视口实时重绘源（仅保存解析后的 `usvg::Tree` 与 D4 旋转/翻转状态），
/// 在任意放大倍数下直接按屏幕视口矢量光栅化，彻底消除位图拉伸发虚。
#[cfg(feature = "svg")]
#[derive(Clone)]
pub struct SvgViewportSource {
    tree: Arc<resvg::usvg::Tree>,
    width: f32,
    height: f32,
    transform: D4Transform,
}

#[cfg(feature = "svg")]
impl std::fmt::Debug for SvgViewportSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SvgViewportSource")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("transform", &self.transform)
            .finish()
    }
}

#[cfg(feature = "svg")]
impl SvgViewportSource {
    fn rotated(&self, dir: Rotation) -> Self {
        let mut next = self.clone();
        next.transform = next.transform.then_rotate(dir);
        next
    }

    fn flipped(&self, horizontal: bool) -> Self {
        let mut next = self.clone();
        next.transform = next.transform.then_flip(horizontal);
        next
    }
}

/// 解码完成且可直接交给 GPUI 使用的单缓冲图片对象（仅常驻单份预乘 BGRA8）。
#[derive(Clone, Debug)]
pub struct DecodedImage {
    /// 预乘 BGRA8 格式的 GPUI 渲染句柄（零拷贝跨帧复用；超长图启用切片时存放轻量总览纹理）。
    pub render_image: Arc<RenderImage>,
    /// 显示纹理宽度（像素；若为代理图则小于 `orig_width`）。
    pub width: u32,
    /// 显示纹理高度（像素；若为代理图则小于 `orig_height`）。
    pub height: u32,
    /// 原始图片宽度（像素）。
    pub orig_width: u32,
    /// 原始图片高度（像素）。
    pub orig_height: u32,
    /// 当前是否处于降采样显示代理状态。
    pub is_proxy: bool,
    /// 格式短名称（如 `PNG`、`JPEG`）。
    pub format_label: String,
    /// 若为动图（GIF / WebP 多帧），存储完整帧序列。
    pub animation: Option<Arc<AnimationData>>,
    /// 若为单边超过 GPU `16384px` 上限的超长图，存储高清分段切片序列（渲染时按视口裁剪挂载）。
    pub strips: Option<Arc<ImageStrips>>,
    /// 若为 36 MP–128 MP 的大幅方形/常规比例图，存储 2D 压缩瓦片网格（放大时按视口按需解压）。
    pub tile_grid: Option<Arc<ImageTileGrid>>,
    /// 若为超大未压缩 TIFF，挂载轻量磁盘随机寻址源，缩放时按当前视口直读原图局部像素。
    pub disk_tiff: Option<Arc<DiskTiffSource>>,
    /// 若为 SVG 矢量图，挂载矢量树以便在放大视口时实时无损矢量重绘。
    #[cfg(feature = "svg")]
    pub svg_source: Option<Arc<SvgViewportSource>>,
}

impl DecodedImage {
    /// 从 RGBA8 像素缓冲区原地转换为单份预乘 BGRA8 并构造 `DecodedImage`。
    #[must_use]
    pub fn from_rgba(rgba: RgbaImage, format_label: String) -> Self {
        let width = rgba.width();
        let height = rgba.height();
        let render_image = build_render_image_owned(rgba);
        Self {
            render_image,
            width,
            height,
            orig_width: width,
            orig_height: height,
            is_proxy: false,
            format_label,
            animation: None,
            strips: None,
            tile_grid: None,
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        }
    }

    /// 构造带显示代理降采样的 `DecodedImage`（原图宽高仍完整保留，使用 SIMD 高速缩放，同时遵守 GPU 像素预算）。
    #[must_use]
    pub fn from_rgba_with_proxy(rgba: RgbaImage, format_label: String, max_edge: u32) -> Self {
        let orig_width = rgba.width();
        let orig_height = rgba.height();
        let limit = max_edge.max(1);
        let (new_w, new_h) = fit_display_dimensions(orig_width, orig_height, limit);
        if new_w == orig_width && new_h == orig_height {
            return Self::from_rgba(rgba, format_label);
        }
        let resized = simd_resize_rgba(&rgba, new_w, new_h);
        drop(rgba);
        let render_image = build_render_image_owned(resized);
        Self {
            render_image,
            width: new_w,
            height: new_h,
            orig_width,
            orig_height,
            is_proxy: limit < MAX_GPU_TEXTURE_EDGE,
            format_label,
            animation: None,
            strips: None,
            tile_grid: None,
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        }
    }

    /// 从动图帧序列构造 `DecodedImage`（首帧作为静态兜底图）。
    #[must_use]
    fn from_animation(frames: Vec<AnimationFrame>, format_label: String) -> Option<Self> {
        let first = frames.first()?;
        let width = first.width;
        let height = first.height;
        let render_image = Arc::clone(&first.render_image);
        let animation = (frames.len() >= 2).then(|| Arc::new(AnimationData { frames }));
        Some(Self {
            render_image,
            width,
            height,
            orig_width: width,
            orig_height: height,
            is_proxy: false,
            format_label,
            animation,
            strips: None,
            tile_grid: None,
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        })
    }

    /// 是否挂载了支持按视口按需高清重绘/直读的源（超大未压缩 TIFF、2D 瓦片网格或矢量 SVG）。
    #[must_use]
    pub fn has_hi_res_viewport_source(&self) -> bool {
        #[cfg(feature = "svg")]
        if self.svg_source.is_some() {
            return true;
        }
        self.disk_tiff.is_some() || self.tile_grid.is_some()
    }

    /// 按需将内部预乘 BGRA8 还原为 RGBA8（仅在复制剪贴板、打印等低频操作时调用）。
    #[must_use]
    pub fn to_rgba_image(&self) -> RgbaImage {
        bgra_pa_to_rgba(&self.render_image, self.width, self.height)
    }

    /// 是否为多帧动图。
    #[must_use]
    pub fn is_animated(&self) -> bool {
        self.animation.as_ref().is_some_and(|a| a.len() >= 2)
    }

    /// 返回总帧数（静态图为 1）。
    #[must_use]
    pub fn frame_count(&self) -> usize {
        self.animation.as_ref().map_or(1, |a| a.len().max(1))
    }

    /// 按指定方向直接无损旋转预乘 BGRA8 像素并返回新的 `DecodedImage`。
    #[must_use]
    pub fn rotated(&self, direction: Rotation) -> Self {
        if let Some(ref anim) = self.animation {
            let rotated_anim = anim.rotated(direction);
            if let Some(first) = rotated_anim.frames.first() {
                return Self {
                    render_image: Arc::clone(&first.render_image),
                    width: first.width,
                    height: first.height,
                    orig_width: first.width,
                    orig_height: first.height,
                    is_proxy: false,
                    format_label: self.format_label.clone(),
                    animation: Some(Arc::new(rotated_anim)),
                    strips: None,
                    tile_grid: None,
                    disk_tiff: None,
                    #[cfg(feature = "svg")]
                    svg_source: None,
                };
            }
        }
        let (render_image, width, height) =
            rotate_render_image(&self.render_image, self.width, self.height, direction);
        let strips = self.strips.as_ref().map(|s| Arc::new(s.rotated(direction)));
        let tile_grid = self
            .tile_grid
            .as_ref()
            .map(|g| Arc::new(g.rotated(direction)));
        let disk_tiff = self
            .disk_tiff
            .as_ref()
            .map(|d| Arc::new(d.rotated(direction)));
        #[cfg(feature = "svg")]
        let svg_source = self
            .svg_source
            .as_ref()
            .map(|s| Arc::new(s.rotated(direction)));
        Self {
            render_image,
            width,
            height,
            orig_width: self.orig_height,
            orig_height: self.orig_width,
            is_proxy: self.is_proxy,
            format_label: self.format_label.clone(),
            animation: None,
            strips,
            tile_grid,
            disk_tiff,
            #[cfg(feature = "svg")]
            svg_source,
        }
    }

    /// 返回按水平或垂直方向镜像翻转后的新 `DecodedImage`（非破坏性视图翻转，支持单图、动图与超长条图）。
    #[must_use]
    pub fn flipped(&self, horizontal: bool) -> Self {
        if let Some(ref anim) = self.animation {
            let flipped_anim = anim.flipped(horizontal);
            if let Some(first) = flipped_anim.frames.first() {
                return Self {
                    render_image: Arc::clone(&first.render_image),
                    width: first.width,
                    height: first.height,
                    orig_width: first.width,
                    orig_height: first.height,
                    is_proxy: false,
                    format_label: self.format_label.clone(),
                    animation: Some(Arc::new(flipped_anim)),
                    strips: None,
                    tile_grid: None,
                    disk_tiff: None,
                    #[cfg(feature = "svg")]
                    svg_source: None,
                };
            }
        }
        let render_image =
            flip_render_image(&self.render_image, self.width, self.height, horizontal);
        let strips = self
            .strips
            .as_ref()
            .map(|s| Arc::new(s.flipped(horizontal)));
        let tile_grid = self
            .tile_grid
            .as_ref()
            .map(|g| Arc::new(g.flipped(horizontal)));
        let disk_tiff = self
            .disk_tiff
            .as_ref()
            .map(|d| Arc::new(d.flipped(horizontal)));
        #[cfg(feature = "svg")]
        let svg_source = self
            .svg_source
            .as_ref()
            .map(|s| Arc::new(s.flipped(horizontal)));
        Self {
            render_image,
            width: self.width,
            height: self.height,
            orig_width: self.orig_width,
            orig_height: self.orig_height,
            is_proxy: self.is_proxy,
            format_label: self.format_label.clone(),
            animation: None,
            strips,
            tile_grid,
            disk_tiff,
            #[cfg(feature = "svg")]
            svg_source,
        }
    }

    /// 估算该解码图片占用的内存字节数（单份 BGRA8 缓冲 + 切片/瓦片缓冲）。
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        if let Some(ref anim) = self.animation {
            return anim.estimated_bytes();
        }
        let pixels = (self.width as usize).saturating_mul(self.height as usize);
        let base = pixels.saturating_mul(4);
        let strip_bytes = self.strips.as_ref().map_or(0, |s| s.estimated_bytes());
        let tile_bytes = self.tile_grid.as_ref().map_or(0, |g| g.estimated_bytes());
        base.saturating_add(strip_bytes).saturating_add(tile_bytes)
    }
}

/// 按路径扩展名分派到对应解码器（默认启用 `DISPLAY_PROXY_MAX_EDGE` 显示代理降低内存）。
pub fn decode_file(path: &Path) -> Result<DecodedImage, DecodeError> {
    decode_file_with_limit(path, Some(DISPLAY_PROXY_MAX_EDGE))
}

/// 按路径扩展名分派到对应解码器，解码完整原始分辨率（用于打印 / 复制 / 编辑 / 格式转换）。
pub fn decode_file_full(path: &Path) -> Result<DecodedImage, DecodeError> {
    decode_file_with_limit(path, None)
}

/// 解码用于画布高清放大显示的完整原图（仅对超过 GPU 纹理上限 `16384px` 的巨图安全限边）。
pub fn decode_file_for_display_full(path: &Path) -> Result<DecodedImage, DecodeError> {
    decode_file_with_limit(path, Some(MAX_GPU_TEXTURE_EDGE))
}

/// 读取前 16 字节嗅探特殊容器魔数，确保伪装为 `.jpg`/`.png` 的 AVIF 或 JXL 也能正确分派。
fn sniff_special_container(path: &Path) -> Option<&'static str> {
    let mut file = File::open(path).ok()?;
    let mut head = [0u8; 16];
    let n = file.read(&mut head).ok()?;
    if n >= 12 && &head[4..8] == b"ftyp" && matches!(&head[8..12], b"avif" | b"avis") {
        return Some("avif");
    }
    if (n >= 2 && head[0] == 0xff && head[1] == 0x0a)
        || (n >= 12 && &head[0..12] == b"\x00\x00\x00\x0cJXL \x0d\x0a\x87\x0a")
    {
        return Some("jxl");
    }
    None
}

fn decode_file_with_limit(
    path: &Path,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, DecodeError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "svg" | "svgz" => decode_svg(path, proxy_max_edge),
        "jxl" => match decode_jxl(path, proxy_max_edge) {
            Ok(img) => Ok(img),
            Err(jxl_err) => {
                // 部分文件后缀为 `.jxl` 但实际内容为 JPG/PNG/WebP；尝试按真实文件头回退解码。
                decode_raster(path, &ext, proxy_max_edge).or(Err(jxl_err))
            }
        },
        "avif" => decode_avif(path, proxy_max_edge),
        _ if raw_preview::is_raw_extension(&ext) => decode_raw_preview(path, &ext, proxy_max_edge),
        _ => match sniff_special_container(path) {
            Some("avif") => decode_avif(path, proxy_max_edge),
            Some("jxl") => decode_jxl(path, proxy_max_edge)
                .or_else(|_| decode_raster(path, &ext, proxy_max_edge)),
            _ => decode_raster(path, &ext, proxy_max_edge),
        },
    }
}

/// 超过该未压缩 RGB8 估算字节数（1.25 GiB，约 4.47 亿像素）的 JPEG 在高清放大时走 DCT 缩解，
/// 避免一次性分配 3–12 GiB 内存导致 `Memory limit exceeded`；日常照片及 20000×12000 等图仍走极速 `zune-jpeg`。
const HUGE_JPEG_DCT_THRESHOLD_BYTES: u64 = 1280 * 1024 * 1024;
/// 显示代理（<= 2048px）与缩略图（160px）解码时，超过 48 MiB 未压缩 RGB8（约 16 MP）的顺序 JPEG
/// 直接走 1/2~1/8 DCT 缩解，避免为一张 2048px 预览先分配 300–950 MiB 原图缓冲造成瞬时峰值飙升。
const PROXY_JPEG_DCT_THRESHOLD_BYTES: u64 = 48 * 1024 * 1024;
/// 超过该磁盘体积（64 MiB）的 TIFF 优先尝试零整文件读入的流式未压缩下采样。
const HUGE_TIFF_STREAM_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// 超过该磁盘体积（256 MiB）的非流式大文件直接拒绝整文件读入，避免吃爆内存。
const STREAM_READ_FILE_THRESHOLD_BYTES: u64 = 256 * 1024 * 1024;
/// SVG 文件最大读取体积上限（32 MiB，防止畸形 XML 文本膨胀耗尽内存）。
#[cfg(any(feature = "svg", test))]
const MAX_SVG_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// JXL / 全尺寸系统解码允许的最大单帧像素总数（1.28 亿像素），在分配整帧像素缓冲前先预检。
#[cfg(any(feature = "jxl", target_os = "windows", test))]
const MAX_FULL_DECODE_PIXELS: u64 = MAX_STRIP_TOTAL_PIXELS;

/// 以严格字节上限读取文件（先检 `metadata` 快速拒绝，再通过 `Read::take` 防止并发追加导致 TOCTOU 超读）。
fn read_file_bounded(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>, DecodeError> {
    let file = File::open(path)?;
    let meta_len = file.metadata().map(|m| m.len()).unwrap_or(0);
    if meta_len > max_bytes {
        return Err(DecodeError::Io(std::io::Error::other(format!(
            "{label}文件体积过大（{:.1} MiB，上限 {:.0} MiB），已拒绝整文件载入",
            meta_len as f64 / (1024.0 * 1024.0),
            max_bytes as f64 / (1024.0 * 1024.0)
        ))));
    }
    let cap = usize::try_from(meta_len.min(max_bytes)).unwrap_or(0);
    let mut buf = Vec::with_capacity(cap);
    let limit = max_bytes.saturating_add(1);
    file.take(limit).read_to_end(&mut buf)?;
    if (buf.len() as u64) > max_bytes {
        return Err(DecodeError::Io(std::io::Error::other(format!(
            "{label}文件体积超过上限（{:.0} MiB），已拒绝整文件载入",
            max_bytes as f64 / (1024.0 * 1024.0)
        ))));
    }
    Ok(buf)
}

/// 仅读文件前 64 KiB 头部检测图片总像素数是否超过给定上限（零像素解码分配、不引入 `BufReader<File>` 泛型膨胀）。
#[must_use]
pub fn exceeds_background_pixel_budget(path: &Path, max_pixels: u64) -> bool {
    const HEADER_READ_BYTES: usize = 64 * 1024;
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut header = Vec::with_capacity(4096);
    if file
        .take(HEADER_READ_BYTES as u64)
        .read_to_end(&mut header)
        .is_err()
        || header.is_empty()
    {
        return false;
    }
    let Ok(fmt) = image::guess_format(&header) else {
        return false;
    };
    let Ok((w, h)) =
        image::ImageReader::with_format(Cursor::new(header.as_slice()), fmt).into_dimensions()
    else {
        return false;
    };
    u64::from(w).saturating_mul(u64::from(h)) > max_pixels
}

struct UncompressedTiffInfo {
    width: u32,
    height: u32,
    samples_per_pixel: u16,
    photometric: u16,
    orientation: u16,
    rows_per_strip: u32,
    strip_offsets: Vec<u64>,
    strip_byte_counts: Vec<u64>,
}

fn read_tiff_u16(bytes: &[u8], little_endian: bool) -> Option<u16> {
    let arr: [u8; 2] = bytes.get(0..2)?.try_into().ok()?;
    Some(if little_endian {
        u16::from_le_bytes(arr)
    } else {
        u16::from_be_bytes(arr)
    })
}

fn read_tiff_u32(bytes: &[u8], little_endian: bool) -> Option<u32> {
    let arr: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
    Some(if little_endian {
        u32::from_le_bytes(arr)
    } else {
        u32::from_be_bytes(arr)
    })
}

fn read_tiff_u64(bytes: &[u8], little_endian: bool) -> Option<u64> {
    let arr: [u8; 8] = bytes.get(0..8)?.try_into().ok()?;
    Some(if little_endian {
        u64::from_le_bytes(arr)
    } else {
        u64::from_be_bytes(arr)
    })
}

fn read_tiff_u64_values(
    file: &mut File,
    little_endian: bool,
    big_tiff: bool,
    field_type: u16,
    count: u64,
    inline_bytes: &[u8],
) -> Option<Vec<u64>> {
    let elem_size: u64 = match field_type {
        1 => 1,  // BYTE
        3 => 2,  // SHORT
        4 => 4,  // LONG
        16 => 8, // LONG8 (BigTIFF)
        _ => return None,
    };
    let count_usize = usize::try_from(count).ok()?;
    if count_usize == 0 || count_usize > 1_048_576 {
        return None;
    }
    let total_bytes = count.checked_mul(elem_size)?;
    let inline_cap: u64 = if big_tiff { 8 } else { 4 };
    let buf: Vec<u8> = if total_bytes <= inline_cap {
        inline_bytes
            .get(..usize::try_from(total_bytes).ok()?)?
            .to_vec()
    } else {
        let offset = if big_tiff {
            read_tiff_u64(inline_bytes, little_endian)?
        } else {
            u64::from(read_tiff_u32(inline_bytes, little_endian)?)
        };
        let total_usize = usize::try_from(total_bytes).ok()?;
        let mut data = vec![0u8; total_usize];
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(&mut data).ok()?;
        data
    };

    let mut out = Vec::with_capacity(count_usize);
    let step = usize::try_from(elem_size).ok()?;
    for chunk in buf.chunks_exact(step) {
        let val = match field_type {
            1 => u64::from(chunk[0]),
            3 => u64::from(read_tiff_u16(chunk, little_endian)?),
            4 => u64::from(read_tiff_u32(chunk, little_endian)?),
            16 => read_tiff_u64(chunk, little_endian)?,
            _ => return None,
        };
        out.push(val);
    }
    Some(out)
}

/// 零整文件读入解析 Classic TIFF / BigTIFF 首帧 IFD，仅接受未压缩 8-bit chunky 条带图像。
fn parse_uncompressed_tiff_header(file: &mut File, file_len: u64) -> Option<UncompressedTiffInfo> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut header = [0u8; 16];
    file.read_exact(&mut header[..8]).ok()?;
    let little_endian = match &header[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = read_tiff_u16(&header[2..4], little_endian)?;
    let (big_tiff, ifd_offset) = match magic {
        42 => (
            false,
            u64::from(read_tiff_u32(&header[4..8], little_endian)?),
        ),
        43 => {
            file.read_exact(&mut header[8..16]).ok()?;
            let offset_size = read_tiff_u16(&header[4..6], little_endian)?;
            if offset_size != 8 {
                return None;
            }
            (true, read_tiff_u64(&header[8..16], little_endian)?)
        }
        _ => return None,
    };

    if ifd_offset == 0 || ifd_offset >= file_len {
        return None;
    }
    file.seek(SeekFrom::Start(ifd_offset)).ok()?;

    let entry_count: usize = if big_tiff {
        let mut buf = [0u8; 8];
        file.read_exact(&mut buf).ok()?;
        usize::try_from(read_tiff_u64(&buf, little_endian)?).ok()?
    } else {
        let mut buf = [0u8; 2];
        file.read_exact(&mut buf).ok()?;
        usize::from(read_tiff_u16(&buf, little_endian)?)
    };
    if entry_count == 0 || entry_count > 512 {
        return None;
    }

    let entry_size = if big_tiff { 20usize } else { 12usize };
    let mut raw_entries = vec![0u8; entry_count.checked_mul(entry_size)?];
    file.read_exact(&mut raw_entries).ok()?;

    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut bits_per_sample: Vec<u64> = Vec::new();
    let mut compression: u16 = 1;
    let mut photometric: Option<u16> = None;
    let mut orientation: u16 = 1;
    let mut samples_per_pixel: u16 = 1;
    let mut rows_per_strip: Option<u32> = None;
    let mut planar_config: u16 = 1;
    let mut strip_offsets: Vec<u64> = Vec::new();
    let mut strip_byte_counts: Vec<u64> = Vec::new();
    let mut is_tiled = false;

    for chunk in raw_entries.chunks_exact(entry_size) {
        let tag = read_tiff_u16(&chunk[0..2], little_endian)?;
        let field_type = read_tiff_u16(&chunk[2..4], little_endian)?;
        let (count, inline) = if big_tiff {
            (read_tiff_u64(&chunk[4..12], little_endian)?, &chunk[12..20])
        } else {
            (
                u64::from(read_tiff_u32(&chunk[4..8], little_endian)?),
                &chunk[8..12],
            )
        };

        match tag {
            256 => {
                let vals =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
                width = u32::try_from(*vals.first()?).ok();
            }
            257 => {
                let vals =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
                height = u32::try_from(*vals.first()?).ok();
            }
            258 => {
                bits_per_sample =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
            }
            259 => {
                let vals =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
                compression = u16::try_from(*vals.first()?).ok()?;
            }
            262 => {
                let vals =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
                photometric = u16::try_from(*vals.first()?).ok();
            }
            273 => {
                strip_offsets =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
            }
            274 => {
                if let Some(vals) =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)
                    && let Some(&v) = vals.first()
                    && let Ok(o) = u16::try_from(v)
                {
                    orientation = o;
                }
            }
            277 => {
                let vals =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
                samples_per_pixel = u16::try_from(*vals.first()?).ok()?;
            }
            278 => {
                if let Some(vals) =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)
                    && let Some(&v) = vals.first()
                {
                    rows_per_strip = Some(u32::try_from(v).unwrap_or(u32::MAX));
                }
            }
            279 => {
                strip_byte_counts =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
            }
            284 => {
                let vals =
                    read_tiff_u64_values(file, little_endian, big_tiff, field_type, count, inline)?;
                planar_config = u16::try_from(*vals.first()?).ok()?;
            }
            322 | 323 => {
                is_tiled = true;
            }
            _ => {}
        }
    }

    let width = width.filter(|&w| w > 0)?;
    let height = height.filter(|&h| h > 0)?;
    let photometric = photometric?;
    if is_tiled || compression != 1 || planar_config != 1 {
        return None;
    }
    if !matches!(photometric, 0..=2) || !matches!(samples_per_pixel, 1 | 3 | 4) {
        return None;
    }
    if photometric == 2 && samples_per_pixel < 3 {
        return None;
    }
    if bits_per_sample.is_empty()
        || bits_per_sample.len() < usize::from(samples_per_pixel)
        || bits_per_sample
            .iter()
            .take(usize::from(samples_per_pixel))
            .any(|&b| b != 8)
    {
        return None;
    }
    if strip_offsets.is_empty() {
        return None;
    }
    let rows_per_strip = rows_per_strip.unwrap_or(height).max(1);
    let expected_strips = usize::try_from(height.div_ceil(rows_per_strip)).ok()?;
    if strip_offsets.len() < expected_strips {
        return None;
    }
    let row_stride = u64::from(width).checked_mul(u64::from(samples_per_pixel))?;
    // 单行缓冲上限 16 MiB（可覆盖超过 500 万像素宽度的超长卷轴），防止异常畸形头触发过大分配。
    if row_stride == 0 || row_stride > 16 * 1024 * 1024 {
        return None;
    }
    if !strip_byte_counts.is_empty() && strip_byte_counts.len() < expected_strips {
        return None;
    }
    for (idx, &off) in strip_offsets.iter().take(expected_strips).enumerate() {
        let strip_rows = u64::from(rows_per_strip).min(
            u64::from(height)
                .saturating_sub((idx as u64).saturating_mul(u64::from(rows_per_strip))),
        );
        let needed = strip_rows.checked_mul(row_stride)?;
        let end = off.checked_add(needed)?;
        if end > file_len {
            return None;
        }
        if let Some(&bc) = strip_byte_counts.get(idx)
            && bc < needed
        {
            return None;
        }
    }

    Some(UncompressedTiffInfo {
        width,
        height,
        samples_per_pixel,
        photometric,
        orientation,
        rows_per_strip,
        strip_offsets,
        strip_byte_counts,
    })
}

/// 零整文件读入地按行跳读并水平区域均值下采样超大未压缩 TIFF（如 132778×5000、1.9 GB 古籍长卷），
/// 同时返回轻量 `DiskTiffSource` 以便在放大查看时按当前视口直读原图局部无损像素。
fn try_decode_huge_uncompressed_tiff(
    path: &Path,
    limit: u32,
    force: bool,
) -> Option<(RgbImage, u32, u32, u16, DiskTiffSource)> {
    let mut file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    if !force && file_len < HUGE_TIFF_STREAM_FILE_BYTES {
        return None;
    }
    let info = parse_uncompressed_tiff_header(&mut file, file_len)?;
    let (dst_w, dst_h) = fit_display_dimensions(info.width, info.height, limit.max(1));
    let spp = usize::from(info.samples_per_pixel);
    let row_stride = usize::try_from(u64::from(info.width).checked_mul(spp as u64)?).ok()?;
    let mut row_buf = vec![0u8; row_stride];
    let dst_len = (dst_w as usize)
        .checked_mul(dst_h as usize)?
        .checked_mul(3)?;
    let mut out_rgb = vec![0u8; dst_len];

    let src_w = u64::from(info.width);
    let src_h = u64::from(info.height);
    let dw = u64::from(dst_w);
    let dh = u64::from(dst_h);
    let rps = u64::from(info.rows_per_strip);
    let invert_gray = info.photometric == 0;

    for dy in 0..dh {
        let src_y = ((dy * src_h) + (src_h / (2 * dh))) / dh;
        let src_y = src_y.min(src_h - 1);
        let strip_idx = usize::try_from(src_y / rps).ok()?;
        let row_in_strip = src_y % rps;
        let strip_off = *info.strip_offsets.get(strip_idx)?;
        let byte_off = strip_off.checked_add(row_in_strip.checked_mul(row_stride as u64)?)?;
        if let Some(&bc) = info.strip_byte_counts.get(strip_idx)
            && row_in_strip
                .checked_add(1)?
                .checked_mul(row_stride as u64)?
                > bc
        {
            return None;
        }
        file.seek(SeekFrom::Start(byte_off)).ok()?;
        file.read_exact(&mut row_buf).ok()?;

        let dst_row_base = (dy as usize) * (dst_w as usize) * 3;
        for dx in 0..dw {
            let x0 = usize::try_from((dx * src_w) / dw).ok()?;
            let x1 = usize::try_from((((dx + 1) * src_w) / dw).max((dx * src_w) / dw + 1))
                .ok()?
                .min(info.width as usize);
            let span = (x1 - x0).max(1) as u64;
            let (r, g, b) = match (info.photometric, spp) {
                (2, 3) | (2, 4) => {
                    let mut sr = 0u64;
                    let mut sg = 0u64;
                    let mut sb = 0u64;
                    for sx in x0..x1 {
                        let base = sx * spp;
                        sr += u64::from(row_buf[base]);
                        sg += u64::from(row_buf[base + 1]);
                        sb += u64::from(row_buf[base + 2]);
                    }
                    ((sr / span) as u8, (sg / span) as u8, (sb / span) as u8)
                }
                _ => {
                    let mut sg = 0u64;
                    for sx in x0..x1 {
                        let v = row_buf[sx * spp];
                        sg += u64::from(if invert_gray { 255 - v } else { v });
                    }
                    let gray = (sg / span) as u8;
                    (gray, gray, gray)
                }
            };
            let dst_idx = dst_row_base + (dx as usize) * 3;
            out_rgb[dst_idx] = r;
            out_rgb[dst_idx + 1] = g;
            out_rgb[dst_idx + 2] = b;
        }
    }

    let img = RgbImage::from_raw(dst_w, dst_h, out_rgb)?;
    let orig_w = info.width;
    let orig_h = info.height;
    let orientation = info.orientation;
    let disk_source = DiskTiffSource {
        path: path.to_path_buf(),
        width: orig_w,
        height: orig_h,
        samples_per_pixel: info.samples_per_pixel,
        photometric: info.photometric,
        rows_per_strip: info.rows_per_strip,
        strip_offsets: info.strip_offsets,
        transform: D4Transform::from_exif(orientation),
    };
    Some((img, orig_w, orig_h, orientation, disk_source))
}

/// 放宽超高分辨率原图（如航拍/地图/超长条漫与网页长截图）的解码内存与尺寸限制：
/// 单边支持最高 262,144px（如 `800×128000` PNG），同时由 `max_alloc = 2 GiB` 守住总内存防线。
fn high_res_decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(262_144);
    limits.max_image_height = Some(262_144);
    limits.max_alloc = Some(2 * 1024 * 1024 * 1024);
    limits
}

/// 使用 `jpeg-decoder` 的硬件友好 DCT 缩解（1/2、1/4、1/8）快速解码超大 JPEG。
/// 返回 `(缩解后的 RgbImage, 原始未缩放宽度, 原始未缩放高度)`。
/// 使用 `jpeg-decoder` 的硬件友好 DCT 缩解（1/2、1/4、1/8）快速解码超大 JPEG（内存字节切片入口）。
/// 返回 `(缩解后的 RgbImage, 原始未缩放宽度, 原始未缩放高度)`。
fn try_decode_huge_jpeg_scaled(
    raw_bytes: &[u8],
    target_max_edge: u32,
    force: bool,
) -> Option<(RgbImage, u32, u32)> {
    let mut cursor = Cursor::new(raw_bytes);
    try_decode_huge_jpeg_scaled_reader(&mut cursor, target_max_edge, force)
}

/// 零整文件读入地通过 `BufReader<File>` 流式 DCT 缩解超大 JPEG（如 >256 MiB、416 MiB 的十亿像素扫描图）。
/// 仅读取前 64 KiB 校验 JPEG 魔数与 EXIF 方向，再流式送入 `jpeg-decoder`，彻底避免数百 MB 整文件读入内存。
fn try_decode_huge_jpeg_stream_file(
    path: &Path,
    target_max_edge: u32,
    force: bool,
) -> Option<(RgbImage, u32, u32, u16)> {
    let mut file = File::open(path).ok()?;
    let mut head = vec![0u8; 64 * 1024];
    let n = file.read(&mut head).ok()?;
    if n < 2 || head[0] != 0xff || head[1] != 0xd8 {
        return None;
    }
    head.truncate(n);
    let orientation = read_exif_orientation_bytes(&head).unwrap_or(1);
    drop(head);

    file.seek(SeekFrom::Start(0)).ok()?;
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let (img, orig_w, orig_h) =
        try_decode_huge_jpeg_scaled_reader(&mut reader, target_max_edge, force)?;
    Some((img, orig_w, orig_h, orientation))
}

/// 超大 JPEG DCT 选档防跨档保护：
/// `jpeg-decoder` 仅支持 `1/8`、`1/4`、`1/2`、`1/1` 四档；当某一档已覆盖目标尺寸 ≥ 85%
/// 且强行向上升档会导致临时像素超过 256 MP（> 768 MiB RGB 峰值）时，回落至该档以降低 4× 峰值内存与解码耗时。
fn clamp_jpeg_dct_request(orig_w: u32, orig_h: u32, req_w: u32, req_h: u32) -> (u32, u32) {
    const DCT_CLIFF_MAX_PIXELS: u64 = 256_000_000;
    const DCT_NUMS: [u32; 4] = [1, 2, 4, 8];
    let mut prev: Option<(u32, u32)> = None;
    for num in DCT_NUMS {
        let sw = u64::from(orig_w)
            .saturating_mul(u64::from(num))
            .div_ceil(8)
            .max(1) as u32;
        let sh = u64::from(orig_h)
            .saturating_mul(u64::from(num))
            .div_ceil(8)
            .max(1) as u32;
        if sw >= req_w && sh >= req_h {
            let chosen_pixels = u64::from(sw).saturating_mul(u64::from(sh));
            if chosen_pixels > DCT_CLIFF_MAX_PIXELS
                && let Some((pw, ph)) = prev
                && u64::from(pw).saturating_mul(100) >= u64::from(req_w).saturating_mul(85)
                && u64::from(ph).saturating_mul(100) >= u64::from(req_h).saturating_mul(85)
            {
                return (pw, ph);
            }
            break;
        }
        prev = Some((sw, sh));
    }
    (req_w, req_h)
}

/// 统一的 `jpeg-decoder` DCT 缩解核心（通过 `&mut dyn Read` 避免对 `Cursor` / `BufReader` 二次单态化膨胀体积）。
fn try_decode_huge_jpeg_scaled_reader(
    reader: &mut dyn Read,
    target_max_edge: u32,
    force: bool,
) -> Option<(RgbImage, u32, u32)> {
    let mut decoder = jpeg_decoder::Decoder::new(reader);
    decoder.read_info().ok()?;
    let orig_info = decoder.info()?;
    let orig_w = u32::from(orig_info.width);
    let orig_h = u32::from(orig_info.height);
    if orig_w == 0 || orig_h == 0 {
        return None;
    }
    let est_rgb_bytes = u64::from(orig_w)
        .saturating_mul(u64::from(orig_h))
        .saturating_mul(3);
    let limit = target_max_edge.max(1);
    let is_proxy_target = limit <= DISPLAY_PROXY_MAX_EDGE;
    // 在 display-full 档位允许用 2D 瓦片网格保留高达 128 MP 的高分辨率细节，
    // 因此仅当原图超出 128 MP 目标 2× 以上时才启用 DCT 缩解，既保护内存又不牺牲 100 MP 级原图清晰度。
    let (raw_req_w, raw_req_h) = if !is_proxy_target && should_use_tile_grid(orig_w, orig_h) {
        fit_strip_dimensions(orig_w, orig_h)
    } else {
        fit_display_dimensions(orig_w, orig_h, limit)
    };
    let (req_w, req_h) = clamp_jpeg_dct_request(orig_w, orig_h, raw_req_w, raw_req_h);
    let is_sequential = orig_info.coding_process != jpeg_decoder::CodingProcess::DctProgressive;
    // 顺序 JPEG 在满足 2× 以上缩小倍数时，DCT 1/2~1/8 缩解的输出仍 >= 目标尺寸（零画质损失），
    // 可直接将解码峰值内存压低 4×~64×；渐进 JPEG 则仅在超大原图（> 1.25 GiB）时强制走此路径。
    let lossless_dct_eligible = is_sequential
        && est_rgb_bytes > PROXY_JPEG_DCT_THRESHOLD_BYTES
        && orig_w >= req_w.saturating_mul(2)
        && orig_h >= req_h.saturating_mul(2)
        && (is_proxy_target || est_rgb_bytes > 256 * 1024 * 1024);
    if !force && est_rgb_bytes <= HUGE_JPEG_DCT_THRESHOLD_BYTES && !lossless_dct_eligible {
        return None;
    }

    let req_w_u16 = u16::try_from(req_w.max(1)).unwrap_or(u16::MAX);
    let req_h_u16 = u16::try_from(req_h.max(1)).unwrap_or(u16::MAX);
    let (est_sw, est_sh) = match decoder.scale(req_w_u16, req_h_u16) {
        Ok((sw, sh)) => (u32::from(sw), u32::from(sh)),
        Err(_) => (orig_w, orig_h),
    };
    if u64::from(est_sw).saturating_mul(u64::from(est_sh)) > MAX_RASTER_DECODE_PIXELS {
        return None;
    }

    let pixels = decoder.decode().ok()?;
    let scaled_info = decoder.info()?;
    let sw = u32::from(scaled_info.width);
    let sh = u32::from(scaled_info.height);
    let expected_px = (sw as usize).checked_mul(sh as usize)?;

    let rgb_buf = match scaled_info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            if pixels.len() != expected_px.checked_mul(3)? {
                return None;
            }
            pixels
        }
        jpeg_decoder::PixelFormat::L8 => {
            if pixels.len() != expected_px {
                return None;
            }
            let mut out = Vec::with_capacity(expected_px.checked_mul(3)?);
            for &g in &pixels {
                out.extend_from_slice(&[g, g, g]);
            }
            out
        }
        jpeg_decoder::PixelFormat::L16 => {
            if pixels.len() != expected_px.checked_mul(2)? {
                return None;
            }
            let mut out = Vec::with_capacity(expected_px.checked_mul(3)?);
            for chunk in pixels.as_chunks::<2>().0 {
                let g = chunk[0];
                out.extend_from_slice(&[g, g, g]);
            }
            out
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            if pixels.len() != expected_px.checked_mul(4)? {
                return None;
            }
            let mut out = Vec::with_capacity(expected_px.checked_mul(3)?);
            for cmyk in pixels.as_chunks::<4>().0 {
                // `jpeg-decoder` 的 `color_convert_line_cmyk/ycck` 已输出标准非反相 CMYK（0=无油墨/白，255=满油墨/黑）。
                let (r, g, b) = cmyk32_pixel_to_rgb(cmyk[0], cmyk[1], cmyk[2], cmyk[3]);
                out.extend_from_slice(&[r, g, b]);
            }
            out
        }
    };

    RgbImage::from_raw(sw, sh, rgb_buf).map(|img| (img, orig_w, orig_h))
}

/// 将 `jpeg-decoder` 输出的标准非反相 CMYK8（0=白，255=满油墨）转换为 RGB8。
#[inline]
fn cmyk32_pixel_to_rgb(c: u8, m: u8, y: u8, k: u8) -> (u8, u8, u8) {
    let inv_k = 255 - u32::from(k);
    let r = ((255 - u32::from(c)) * inv_k / 255) as u8;
    let g = ((255 - u32::from(m)) * inv_k / 255) as u8;
    let b = ((255 - u32::from(y)) * inv_k / 255) as u8;
    (r, g, b)
}

fn try_decode_ico_embedded_png(raw_bytes: &[u8]) -> Option<DynamicImage> {
    if raw_bytes.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([raw_bytes[0], raw_bytes[1]]);
    let ico_type = u16::from_le_bytes([raw_bytes[2], raw_bytes[3]]);
    let count = usize::from(u16::from_le_bytes([raw_bytes[4], raw_bytes[5]]));
    if reserved != 0 || (ico_type != 1 && ico_type != 2) || count == 0 {
        return None;
    }

    const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    let mut best: Option<(u64, usize, &[u8])> = None;

    for i in 0..count {
        let base = 6usize.checked_add(i.checked_mul(16)?)?;
        let entry = raw_bytes.get(base..base.checked_add(16)?)?;
        let w = if entry[0] == 0 {
            256u64
        } else {
            u64::from(entry[0])
        };
        let h = if entry[1] == 0 {
            256u64
        } else {
            u64::from(entry[1])
        };
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let Some(end) = offset.checked_add(size) else {
            continue;
        };
        let Some(payload) = raw_bytes.get(offset..end) else {
            continue;
        };
        if !payload.starts_with(PNG_MAGIC) {
            continue;
        }
        let area = w.saturating_mul(h);
        let replace = match best {
            None => true,
            Some((best_area, best_size, _)) => {
                area > best_area || (area == best_area && size > best_size)
            }
        };
        if replace {
            best = Some((area, size, payload));
        }
    }

    let (_, _, png_slice) = best?;
    let reader = image::ImageReader::with_format(Cursor::new(png_slice), ImageFormat::Png);
    decode_reader_with_guard_and_icc(reader, png_slice.len())
        .ok()
        .map(|(img, _)| img)
}

/// 非流式光栅解码的硬像素上限（3 亿像素：放行 `1080×262144` 超长截图与 1.2 亿像素航拍，
/// 直接在分配前拦截 `20000×20000` 等 4 亿像素压缩炸弹）。
const MAX_RASTER_DECODE_PIXELS: u64 = 300_000_000;
/// 压缩炸弹比率检测像素门槛（1.5 亿像素以上、非超长条图且压缩比 > 300×）。
const BOMB_RATIO_MIN_PIXELS: u64 = 150_000_000;

fn check_raster_bomb_guard(w: u32, h: u32, raw_len: usize) -> Result<(), DecodeError> {
    let total_px = u64::from(w).saturating_mul(u64::from(h));
    if total_px > MAX_RASTER_DECODE_PIXELS {
        return Err(DecodeError::Io(std::io::Error::other(format!(
            "图片分辨率过高（{w}×{h}，超出安全解码上限），已拦截防内存溢出"
        ))));
    }
    let long_edge = u64::from(w.max(h));
    let short_edge = u64::from(w.min(h).max(1));
    let is_ultra_scroll = long_edge >= short_edge.saturating_mul(10);
    if !is_ultra_scroll
        && total_px > BOMB_RATIO_MIN_PIXELS
        && raw_len < 4 * 1024 * 1024
        && total_px.saturating_mul(3) / (raw_len.max(1) as u64) > 300
    {
        return Err(DecodeError::Io(std::io::Error::other(format!(
            "疑似超高压缩比炸弹图片（{w}×{h}），已拦截防内存溢出"
        ))));
    }
    Ok(())
}

fn decode_reader_with_guard_and_icc(
    mut reader: image::ImageReader<Cursor<&[u8]>>,
    raw_len: usize,
) -> Result<(DynamicImage, Option<Vec<u8>>), DecodeError> {
    reader.limits(high_res_decode_limits());
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    check_raster_bomb_guard(w, h, raw_len)?;
    let icc = decoder.icc_profile().ok().flatten();
    let img = DynamicImage::from_decoder(decoder)?;
    Ok((img, icc))
}

fn decode_dynamic_from_bytes(
    raw_bytes: &[u8],
    guessed: Option<ImageFormat>,
    ext: &str,
) -> Result<(DynamicImage, Option<Vec<u8>>), DecodeError> {
    let ext_fmt = ImageFormat::from_extension(ext);
    let primary = guessed.or(ext_fmt);
    let primary_res = match primary {
        Some(fmt) => decode_reader_with_guard_and_icc(
            image::ImageReader::with_format(Cursor::new(raw_bytes), fmt),
            raw_bytes.len(),
        ),
        None => {
            let reader = image::ImageReader::new(Cursor::new(raw_bytes)).with_guessed_format()?;
            decode_reader_with_guard_and_icc(reader, raw_bytes.len())
        }
    };
    match primary_res {
        Ok(pair) => Ok(pair),
        Err(primary_err) => {
            if (primary == Some(ImageFormat::Ico) || ext_fmt == Some(ImageFormat::Ico))
                && let Some(img) = try_decode_ico_embedded_png(raw_bytes)
            {
                return Ok((img, None));
            }
            if let Some(fallback_fmt) = ext_fmt
                && primary != Some(fallback_fmt)
                && let Ok(pair) = decode_reader_with_guard_and_icc(
                    image::ImageReader::with_format(Cursor::new(raw_bytes), fallback_fmt),
                    raw_bytes.len(),
                )
            {
                return Ok(pair);
            }
            Err(primary_err)
        }
    }
}

fn decode_raster(
    path: &Path,
    ext: &str,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, DecodeError> {
    let file_len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let is_tiff_ext = matches!(ext, "tif" | "tiff");

    // 1) 超大未压缩 TIFF（如 1.9 GB、132778×5000 古籍长卷）：
    // 直接通过 File + Seek 跳行流式下采样，不整文件读入内存，也不受 65536 宽/高上限限制。
    if is_tiff_ext
        && let Some(limit) = proxy_max_edge
        && file_len >= HUGE_TIFF_STREAM_FILE_BYTES
        && let Some((scaled_rgb, orig_raw_w, orig_raw_h, orientation, disk_source)) =
            try_decode_huge_uncompressed_tiff(path, limit, false)
    {
        let format_label = if ext == "tif" {
            "TIF".to_owned()
        } else {
            "TIFF".to_owned()
        };
        let mut decoded = finalize_scaled_rgb(
            scaled_rgb,
            orig_raw_w,
            orig_raw_h,
            limit,
            orientation,
            format_label,
        );
        decoded.disk_tiff = Some(Arc::new(disk_source));
        return Ok(decoded);
    }

    // 2) 超大 JPEG（>= 64 MiB 或超过 256 MiB 整文件阈值，如 416 MiB 29304×40986 扫描图）：
    // 直接通过 `BufReader<File>` 流式 DCT 缩解，完全跳过整文件读入内存（仅占 256 KiB I/O 缓冲）。
    let is_jpeg_ext = matches!(ext, "jpg" | "jpeg" | "jpe" | "jfif");
    if let Some(limit) = proxy_max_edge
        && (file_len > STREAM_READ_FILE_THRESHOLD_BYTES
            || (is_jpeg_ext && file_len >= HUGE_TIFF_STREAM_FILE_BYTES))
        && let Some((scaled_rgb, orig_raw_w, orig_raw_h, orientation)) =
            try_decode_huge_jpeg_stream_file(
                path,
                limit,
                file_len > STREAM_READ_FILE_THRESHOLD_BYTES,
            )
    {
        let format_label = if ext == "jpg" {
            "JPG".to_owned()
        } else if is_jpeg_ext {
            "JPEG".to_owned()
        } else {
            "JPG".to_owned()
        };
        return Ok(finalize_scaled_rgb(
            scaled_rgb,
            orig_raw_w,
            orig_raw_h,
            limit,
            orientation,
            format_label,
        ));
    }

    // 3) 其余超巨型文件（>256 MiB 且无法走流式未压缩 TIFF / 流式 JPEG 缩解）：
    // 通过有界读取拒绝整文件载入，防止 OOM 与 TOCTOU 并发追加超读。
    let raw_bytes = read_file_bounded(path, STREAM_READ_FILE_THRESHOLD_BYTES, "图片")?;
    decode_raster_bytes(&raw_bytes, ext, proxy_max_edge, None, None)
}

/// 相机 RAW 解码：提取容器内最大的一张内嵌 JPEG 预览图，
/// 复用既有 JPEG 管线（DCT 缩解、显示代理、EXIF 方向纠偏）。
///
/// 不做去马赛克：佳能 / 尼康 / 索尼新机型 / DNG 多为全尺寸预览，
/// 富士 / OM / 松下等为 1616~4416px 级预览，均可秒开浏览；
/// 格式标签保留 RAW 扩展名（如 `CR3`），让用户明确当前看的是预览图。
fn decode_raw_preview(
    path: &Path,
    ext: &str,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, DecodeError> {
    let raw_bytes = read_file_bounded(path, STREAM_READ_FILE_THRESHOLD_BYTES, "RAW ")?;
    let candidates = raw_preview::order_candidates_for_limit(
        raw_preview::find_embedded_jpegs(&raw_bytes),
        proxy_max_edge,
    );
    if candidates.is_empty() {
        return Err(DecodeError::Io(std::io::Error::other(format!(
            "该 {} 文件内未找到可显示的内嵌 JPEG 预览图",
            ext.to_ascii_uppercase()
        ))));
    }
    // 方向纠偏优先级：容器 IFD0 / CR3 CMT1 > 预览图自身 EXIF >
    // kamadak-exif 对整个容器的解析结果。预览图多按传感器方向存储
    // 且自身不带方向标签，容器方向才是权威来源。
    let container_orientation = raw_preview::container_orientation(&raw_bytes)
        .filter(|&o| o != 1)
        .or_else(|| read_exif_orientation_bytes(&raw_bytes).filter(|&o| o != 1));
    let format_label = ext.to_ascii_uppercase();

    let mut last_err: Option<DecodeError> = None;
    for candidate in &candidates {
        let preview = &raw_bytes[candidate.start..candidate.end];
        let orientation = container_orientation
            .or_else(|| raw_preview::preview_exif_orientation(preview))
            .or_else(|| read_exif_orientation_bytes(preview))
            .unwrap_or(1);
        match decode_raster_bytes(
            preview,
            "jpg",
            proxy_max_edge,
            Some(format_label.clone()),
            Some(orientation),
        ) {
            Ok(img) => return Ok(img),
            // 最大预览损坏时回退到次大预览 / EXIF 缩略图，不直接报错。
            Err(err) => last_err = Some(err),
        }
    }
    Err(last_err
        .unwrap_or_else(|| DecodeError::Io(std::io::Error::other("RAW 内嵌预览图解码失败"))))
}

/// 从内存字节流解码光栅图片（`decode_raster` 与 RAW 预览提取共用）。
///
/// `format_label_override` / `orientation_override` 供 RAW 预览使用：
/// 标签显示为 RAW 扩展名而非 JPEG，方向以容器 IFD0 为准。
fn decode_raster_bytes(
    raw_bytes: &[u8],
    ext: &str,
    proxy_max_edge: Option<u32>,
    format_label_override: Option<String>,
    orientation_override: Option<u16>,
) -> Result<DecodedImage, DecodeError> {
    let guessed = image::guess_format(raw_bytes).ok();

    if guessed == Some(ImageFormat::Gif)
        && let Some(animated) = try_decode_gif_animation(raw_bytes)
    {
        return Ok(animated);
    }
    if guessed == Some(ImageFormat::WebP)
        && let Some(animated) = try_decode_webp_animation(raw_bytes)
    {
        return Ok(animated);
    }
    if guessed == Some(ImageFormat::Png)
        && let Some(animated) = try_decode_apng_animation(raw_bytes)
    {
        return Ok(animated);
    }

    // 直接从已读入内存的字节流解析 EXIF 方向，避免第二次打开与读取磁盘文件。
    let orientation = if let Some(orientation) = orientation_override {
        orientation
    } else if matches!(
        guessed,
        Some(ImageFormat::Jpeg | ImageFormat::Tiff | ImageFormat::WebP | ImageFormat::Png) | None
    ) {
        read_exif_orientation_bytes(raw_bytes).unwrap_or(1)
    } else {
        1
    };

    let format_label = if let Some(label) = format_label_override {
        label
    } else {
        match (guessed, ext) {
            (Some(image::ImageFormat::Jpeg), "jpg") => "JPG".to_owned(),
            (Some(image::ImageFormat::Tiff), "tif") => "TIF".to_owned(),
            (Some(f), _) => format!("{f:?}").to_ascii_uppercase(),
            (None, "") => "UNKNOWN".to_owned(),
            (None, e) => e.to_ascii_uppercase(),
        }
    };

    let is_jpeg =
        guessed == Some(ImageFormat::Jpeg) || matches!(ext, "jpg" | "jpeg" | "jpe" | "jfif");
    let swaps_dims = matches!(orientation, 5..=8);

    // 超大 JPEG（>1.25 GiB 未压缩 RGB8，如 29304×40986 = 3.36 GiB、43890×38875 = 4.77 GiB）优先走 1/2~1/8 DCT 缩解，
    // 峰值内存降低至数十分之一且秒开，同时保留真实原图宽高。
    if is_jpeg
        && let Some(limit) = proxy_max_edge
        && let Some((scaled_rgb, orig_raw_w, orig_raw_h)) =
            try_decode_huge_jpeg_scaled(raw_bytes, limit, false)
    {
        return Ok(finalize_scaled_rgb(
            scaled_rgb,
            orig_raw_w,
            orig_raw_h,
            limit,
            orientation,
            format_label,
        ));
    }

    let (decoded, icc_profile) = match decode_dynamic_from_bytes(raw_bytes, guessed, ext) {
        Ok(pair) => pair,
        Err(err) => {
            // 兜底：若常规 JPEG 解码意外命中内存限制且允许缩放，再尝试强制 DCT 缩解。
            if is_jpeg
                && let Some(limit) = proxy_max_edge
                && let Some((scaled_rgb, orig_raw_w, orig_raw_h)) =
                    try_decode_huge_jpeg_scaled(raw_bytes, limit, true)
            {
                return Ok(finalize_scaled_rgb(
                    scaled_rgb,
                    orig_raw_w,
                    orig_raw_h,
                    limit,
                    orientation,
                    format_label,
                ));
            }
            return Err(err);
        }
    };
    let icc_transform = icc_profile
        .as_deref()
        .and_then(RgbIccTransform::from_icc_bytes);

    let (raw_w, raw_h) = (decoded.width(), decoded.height());
    let (orig_width, orig_height) = if swaps_dims {
        (raw_h, raw_w)
    } else {
        (raw_w, raw_h)
    };

    // 90%+ 的日常照片为不透明 RGB8（JPEG / 无透明 PNG）：
    // 先 SIMD 缩放 U8x3 → 在小尺寸上旋转 EXIF → 单次直转 BGRA8，省掉整帧 RGBA 中间拷贝与预乘除法。
    if let DynamicImage::ImageRgb8(rgb) = decoded {
        // 超长竖图 / 横图在高清放大档位（`limit == MAX_GPU_TEXTURE_EDGE`）启用分段切片：
        // 绕过单张 GPU 纹理 16384px 硬件上限，保持 100% 物理像素级锐利（如 `800×64000` / `800×128000`）。
        if proxy_max_edge == Some(MAX_GPU_TEXTURE_EDGE) && should_use_strip_tiling(raw_w, raw_h) {
            let (dst_w, dst_h) = fit_strip_dimensions(raw_w, raw_h);
            let mut work_rgb = if dst_w < raw_w || dst_h < raw_h {
                let resized = simd_resize_rgb(&rgb, dst_w, dst_h);
                drop(rgb);
                resized
            } else {
                rgb
            };
            if let Some(ref icc) = icc_transform {
                icc.apply_rgb_inplace(work_rgb.as_mut());
            }
            let oriented = apply_exif_orientation_rgb(work_rgb, orientation);
            let (ov_w, ov_h) = fit_strip_overview_dimensions(oriented.width(), oriented.height());
            let overview_rgb = simd_resize_rgb(&oriented, ov_w, ov_h);
            let render_image = build_render_image_from_rgb(&overview_rgb);
            drop(overview_rgb);
            let strips = build_strips_from_rgb(&oriented, STRIP_TILE_EDGE);
            drop(oriented);
            return Ok(DecodedImage {
                render_image,
                width: ov_w,
                height: ov_h,
                orig_width,
                orig_height,
                is_proxy: false,
                format_label,
                animation: None,
                strips: Some(Arc::new(strips)),
                tile_grid: None,
                disk_tiff: None,
                #[cfg(feature = "svg")]
                svg_source: None,
            });
        }

        if proxy_max_edge == Some(MAX_GPU_TEXTURE_EDGE) && should_use_tile_grid(raw_w, raw_h) {
            let (dst_w, dst_h) = fit_strip_dimensions(raw_w, raw_h);
            let mut work_rgb = if dst_w < raw_w || dst_h < raw_h {
                let resized = simd_resize_rgb(&rgb, dst_w, dst_h);
                drop(rgb);
                resized
            } else {
                rgb
            };
            if let Some(ref icc) = icc_transform {
                icc.apply_rgb_inplace(work_rgb.as_mut());
            }
            let oriented = apply_exif_orientation_rgb(work_rgb, orientation);
            let (ov_w, ov_h) = fit_strip_overview_dimensions(oriented.width(), oriented.height());
            let overview_rgb = simd_resize_rgb(&oriented, ov_w, ov_h);
            let render_image = build_render_image_from_rgb(&overview_rgb);
            drop(overview_rgb);
            let grid = build_tile_grid_from_rgb(&oriented, TILE_GRID_EDGE);
            drop(oriented);
            return Ok(DecodedImage {
                render_image,
                width: ov_w,
                height: ov_h,
                orig_width,
                orig_height,
                is_proxy: false,
                format_label,
                animation: None,
                strips: None,
                tile_grid: Some(Arc::new(grid)),
                disk_tiff: None,
                #[cfg(feature = "svg")]
                svg_source: None,
            });
        }

        let (mut work_rgb, is_proxy) = match proxy_max_edge {
            Some(limit) => {
                let (new_w, new_h) = fit_display_dimensions(raw_w, raw_h, limit.max(1));
                if new_w < raw_w || new_h < raw_h {
                    let resized = simd_resize_rgb(&rgb, new_w, new_h);
                    drop(rgb);
                    (resized, limit < MAX_GPU_TEXTURE_EDGE)
                } else {
                    (rgb, false)
                }
            }
            None => (rgb, false),
        };
        if let Some(ref icc) = icc_transform {
            icc.apply_rgb_inplace(work_rgb.as_mut());
        }
        let oriented = apply_exif_orientation_rgb(work_rgb, orientation);
        let (width, height) = (oriented.width(), oriented.height());
        let render_image = build_render_image_from_rgb(&oriented);
        return Ok(DecodedImage {
            render_image,
            width,
            height,
            orig_width,
            orig_height,
            is_proxy,
            format_label,
            animation: None,
            strips: None,
            tile_grid: None,
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        });
    }

    // 含透明通道或其余色彩类型：同样先 SIMD 缩放 U8x4，再在小尺寸上应用 EXIF 方向。
    let rgba = decoded.into_rgba8();
    if proxy_max_edge == Some(MAX_GPU_TEXTURE_EDGE) && should_use_strip_tiling(raw_w, raw_h) {
        let (dst_w, dst_h) = fit_strip_dimensions(raw_w, raw_h);
        let mut work_rgba = if dst_w < raw_w || dst_h < raw_h {
            let resized = simd_resize_rgba(&rgba, dst_w, dst_h);
            drop(rgba);
            resized
        } else {
            rgba
        };
        if let Some(ref icc) = icc_transform {
            icc.apply_rgba_inplace(work_rgba.as_mut());
        }
        let oriented = apply_exif_orientation_rgba(work_rgba, orientation);
        let (ov_w, ov_h) = fit_strip_overview_dimensions(oriented.width(), oriented.height());
        let overview_rgba = simd_resize_rgba(&oriented, ov_w, ov_h);
        let render_image = build_render_image_owned(overview_rgba);
        let strips = build_strips_from_rgba(&oriented, STRIP_TILE_EDGE);
        drop(oriented);
        return Ok(DecodedImage {
            render_image,
            width: ov_w,
            height: ov_h,
            orig_width,
            orig_height,
            is_proxy: false,
            format_label,
            animation: None,
            strips: Some(Arc::new(strips)),
            tile_grid: None,
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        });
    }

    if proxy_max_edge == Some(MAX_GPU_TEXTURE_EDGE) && should_use_tile_grid(raw_w, raw_h) {
        let (dst_w, dst_h) = fit_strip_dimensions(raw_w, raw_h);
        let mut work_rgba = if dst_w < raw_w || dst_h < raw_h {
            let resized = simd_resize_rgba(&rgba, dst_w, dst_h);
            drop(rgba);
            resized
        } else {
            rgba
        };
        if let Some(ref icc) = icc_transform {
            icc.apply_rgba_inplace(work_rgba.as_mut());
        }
        let oriented = apply_exif_orientation_rgba(work_rgba, orientation);
        let (ov_w, ov_h) = fit_strip_overview_dimensions(oriented.width(), oriented.height());
        let overview_rgba = simd_resize_rgba(&oriented, ov_w, ov_h);
        let render_image = build_render_image_owned(overview_rgba);
        let grid = build_tile_grid_from_rgba(&oriented, TILE_GRID_EDGE);
        drop(oriented);
        return Ok(DecodedImage {
            render_image,
            width: ov_w,
            height: ov_h,
            orig_width,
            orig_height,
            is_proxy: false,
            format_label,
            animation: None,
            strips: None,
            tile_grid: Some(Arc::new(grid)),
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        });
    }

    let (mut work_rgba, is_proxy) = match proxy_max_edge {
        Some(limit) => {
            let (new_w, new_h) = fit_display_dimensions(raw_w, raw_h, limit.max(1));
            if new_w < raw_w || new_h < raw_h {
                let resized = simd_resize_rgba(&rgba, new_w, new_h);
                drop(rgba);
                (resized, limit < MAX_GPU_TEXTURE_EDGE)
            } else {
                (rgba, false)
            }
        }
        None => (rgba, false),
    };
    if let Some(ref icc) = icc_transform {
        icc.apply_rgba_inplace(work_rgba.as_mut());
    }
    let oriented = apply_exif_orientation_rgba(work_rgba, orientation);
    let (width, height) = (oriented.width(), oriented.height());
    let render_image = build_render_image_owned(oriented);
    Ok(DecodedImage {
        render_image,
        width,
        height,
        orig_width,
        orig_height,
        is_proxy,
        format_label,
        animation: None,
        strips: None,
        tile_grid: None,
        disk_tiff: None,
        #[cfg(feature = "svg")]
        svg_source: None,
    })
}

fn finalize_scaled_rgb(
    scaled_rgb: RgbImage,
    orig_raw_w: u32,
    orig_raw_h: u32,
    limit: u32,
    orientation: u16,
    format_label: String,
) -> DecodedImage {
    let swaps_dims = matches!(orientation, 5..=8);
    let (orig_width, orig_height) = if swaps_dims {
        (orig_raw_h, orig_raw_w)
    } else {
        (orig_raw_w, orig_raw_h)
    };
    let (sw, sh) = (scaled_rgb.width(), scaled_rgb.height());
    if limit == MAX_GPU_TEXTURE_EDGE && should_use_tile_grid(sw, sh) {
        let (dst_w, dst_h) = fit_strip_dimensions(sw, sh);
        let work_rgb = if dst_w < sw || dst_h < sh {
            let resized = simd_resize_rgb(&scaled_rgb, dst_w, dst_h);
            drop(scaled_rgb);
            resized
        } else {
            scaled_rgb
        };
        let oriented = apply_exif_orientation_rgb(work_rgb, orientation);
        let (ov_w, ov_h) = fit_strip_overview_dimensions(oriented.width(), oriented.height());
        let overview_rgb = simd_resize_rgb(&oriented, ov_w, ov_h);
        let render_image = build_render_image_from_rgb(&overview_rgb);
        drop(overview_rgb);
        let grid = build_tile_grid_from_rgb(&oriented, TILE_GRID_EDGE);
        drop(oriented);
        return DecodedImage {
            render_image,
            width: ov_w,
            height: ov_h,
            orig_width,
            orig_height,
            is_proxy: false,
            format_label,
            animation: None,
            strips: None,
            tile_grid: Some(Arc::new(grid)),
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        };
    }

    let (target_w, target_h) = fit_display_dimensions(sw, sh, limit.max(1));
    let work_rgb = if target_w < sw || target_h < sh {
        let resized = simd_resize_rgb(&scaled_rgb, target_w, target_h);
        drop(scaled_rgb);
        resized
    } else {
        scaled_rgb
    };
    let oriented = apply_exif_orientation_rgb(work_rgb, orientation);
    let (width, height) = (oriented.width(), oriented.height());
    let render_image = build_render_image_from_rgb(&oriented);
    // 放大到 display-full 档位时标记为非代理，避免反复触发后台重解同一张超大图。
    DecodedImage {
        render_image,
        width,
        height,
        orig_width,
        orig_height,
        is_proxy: limit < MAX_GPU_TEXTURE_EDGE,
        format_label,
        animation: None,
        strips: None,
        tile_grid: None,
        disk_tiff: None,
        #[cfg(feature = "svg")]
        svg_source: None,
    }
}

/// 校验动图画布尺寸是否处于安全内存与 GPU 纹理边界内，防止畸形超大动图绕过压缩炸弹防护。
fn anim_canvas_within_budget(w: u32, h: u32, raw_len: usize) -> bool {
    if w == 0 || h == 0 || w > MAX_GPU_TEXTURE_EDGE || h > MAX_GPU_TEXTURE_EDGE {
        return false;
    }
    if check_raster_bomb_guard(w, h, raw_len).is_err() {
        return false;
    }
    let frame_bytes = u64::from(w).saturating_mul(u64::from(h)).saturating_mul(4);
    frame_bytes <= (MAX_ANIM_BYTES as u64) / 2
}

fn try_decode_gif_animation(raw_bytes: &[u8]) -> Option<DecodedImage> {
    let mut decoder = GifDecoder::new(Cursor::new(raw_bytes)).ok()?;
    let (w, h) = decoder.dimensions();
    if !anim_canvas_within_budget(w, h, raw_bytes.len()) {
        return None;
    }
    let _ = decoder.set_limits(high_res_decode_limits());
    let frames = collect_animation_frames(decoder.into_frames());
    if frames.len() < 2 {
        return None;
    }
    DecodedImage::from_animation(frames, "GIF".to_owned())
}

fn try_decode_webp_animation(raw_bytes: &[u8]) -> Option<DecodedImage> {
    let mut decoder = WebPDecoder::new(Cursor::new(raw_bytes)).ok()?;
    if !decoder.has_animation() {
        return None;
    }
    let (w, h) = decoder.dimensions();
    if !anim_canvas_within_budget(w, h, raw_bytes.len()) {
        return None;
    }
    let _ = decoder.set_limits(high_res_decode_limits());
    let frames = collect_animation_frames(decoder.into_frames());
    if frames.len() < 2 {
        return None;
    }
    DecodedImage::from_animation(frames, "WEBP".to_owned())
}

fn try_decode_apng_animation(raw_bytes: &[u8]) -> Option<DecodedImage> {
    let mut decoder = PngDecoder::new(Cursor::new(raw_bytes)).ok()?;
    if !decoder.is_apng().ok()? {
        return None;
    }
    let (w, h) = decoder.dimensions();
    if !anim_canvas_within_budget(w, h, raw_bytes.len()) {
        return None;
    }
    let _ = decoder.set_limits(high_res_decode_limits());
    let apng = decoder.apng().ok()?;
    let frames = collect_animation_frames(apng.into_frames());
    if frames.len() < 2 {
        return None;
    }
    DecodedImage::from_animation(frames, "APNG".to_owned())
}

fn collect_animation_frames(frames_iter: image::Frames<'_>) -> Vec<AnimationFrame> {
    let mut frames = Vec::new();
    let mut total_bytes: usize = 0;

    for frame_result in frames_iter {
        if frames.len() >= MAX_ANIM_FRAMES {
            break;
        }
        let Ok(frame) = frame_result else {
            break;
        };
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay_ms = if denom == 0 {
            100
        } else {
            u64::from(numer) / u64::from(denom)
        };
        let delay = normalize_frame_delay(delay_ms);
        let rgba = frame.into_buffer();
        let width = rgba.width();
        let height = rgba.height();
        let frame_bytes = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if total_bytes.saturating_add(frame_bytes) > MAX_ANIM_BYTES {
            break;
        }
        total_bytes = total_bytes.saturating_add(frame_bytes);
        let render_image = build_render_image_owned(rgba);
        frames.push(AnimationFrame {
            render_image,
            width,
            height,
            delay,
        });
    }

    frames
}

/// 归一化动图帧延迟（遵循浏览器惯例：`<= 10ms` 视为 100ms，上限 10s）。
#[must_use]
pub fn normalize_frame_delay(delay_ms: u64) -> Duration {
    if delay_ms <= 10 {
        Duration::from_millis(100)
    } else {
        Duration::from_millis(delay_ms.min(10_000))
    }
}

/// 判断 SVG 源码是否可能包含文本节点（gzip 压缩的 `.svgz` 保守视为含文本）。
#[cfg(feature = "svg")]
fn svg_needs_system_fonts(svg_data: &[u8]) -> bool {
    if svg_data.starts_with(&[0x1f, 0x8b]) {
        return true;
    }
    svg_data
        .windows(5)
        .any(|w| w.eq_ignore_ascii_case(b"<text"))
        || svg_data
            .windows(6)
            .any(|w| w.eq_ignore_ascii_case(b"<tspan"))
}

/// 按需加载并以 `Weak` 复用系统字体库：并发解码 SVG `<text>` 时共享，解码结束后自动归还内存，
/// 避免 Windows 字体元数据永久常驻 30+ MiB 堆内存。
#[cfg(feature = "svg")]
fn svg_system_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    use std::sync::{Mutex, Weak};

    static FONTDB: std::sync::OnceLock<Mutex<Weak<resvg::usvg::fontdb::Database>>> =
        std::sync::OnceLock::new();
    let slot = FONTDB.get_or_init(|| Mutex::new(Weak::new()));
    if let Ok(mut guard) = slot.lock() {
        if let Some(existing) = guard.upgrade() {
            return existing;
        }
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        let fresh = Arc::new(db);
        *guard = Arc::downgrade(&fresh);
        return fresh;
    }
    let mut db = resvg::usvg::fontdb::Database::new();
    db.load_system_fonts();
    Arc::new(db)
}

/// 对 `.svgz`（gzip 压缩 SVG）执行有界预解压，防止几百 KB 压缩炸弹在 `usvg` 内膨胀为数 GB XML。
#[cfg(any(feature = "svg", test))]
fn decompress_svgz_bounded(raw: &[u8], max_bytes: u64) -> Result<Vec<u8>, DecodeError> {
    let decoder = flate2::read::GzDecoder::new(raw);
    let mut out = Vec::new();
    let limit = max_bytes.saturating_add(1);
    decoder.take(limit).read_to_end(&mut out)?;
    if (out.len() as u64) > max_bytes {
        return Err(DecodeError::Io(std::io::Error::other(format!(
            "SVGZ 解压后体积超过安全上限（{:.0} MiB），已拦截防内存溢出",
            max_bytes as f64 / (1024.0 * 1024.0)
        ))));
    }
    Ok(out)
}

#[cfg(feature = "svg")]
fn decode_svg(path: &Path, proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    use resvg::tiny_skia::Pixmap;
    use resvg::usvg::{Options, Transform, Tree};

    let raw_svg = read_file_bounded(path, MAX_SVG_FILE_BYTES, "SVG ")?;
    let svg_data = if raw_svg.starts_with(&[0x1f, 0x8b]) {
        decompress_svgz_bounded(&raw_svg, MAX_SVG_FILE_BYTES)?
    } else {
        raw_svg
    };
    let fontdb = if svg_needs_system_fonts(&svg_data) {
        svg_system_fontdb()
    } else {
        Arc::new(resvg::usvg::fontdb::Database::new())
    };
    let opt = Options {
        fontdb,
        ..Options::default()
    };
    let tree = Tree::from_data(&svg_data, &opt).map_err(|err| DecodeError::OptionalDecoder {
        format: "SVG",
        message: err.to_string(),
    })?;

    let size = tree.size().to_int_size();
    let orig_width = size.width().max(1);
    let orig_height = size.height().max(1);
    // 即使 `proxy_max_edge == None`（复制/打印/编辑），也必须把光栅化尺寸 clamp 在 GPU 像素预算内，
    // 防止畸形 SVG（如 `width="100000" height="100000"`）在 `Pixmap::new` 阶段触发 OOM。
    let (dst_w, dst_h, is_proxy) = match proxy_max_edge {
        Some(limit) => {
            let (tw, th) = fit_display_dimensions(orig_width, orig_height, limit.max(1));
            (
                tw,
                th,
                (tw < orig_width || th < orig_height) && limit < MAX_GPU_TEXTURE_EDGE,
            )
        }
        None => {
            let (tw, th) = fit_display_dimensions(orig_width, orig_height, MAX_GPU_TEXTURE_EDGE);
            (tw, th, false)
        }
    };
    let mut pixmap = Pixmap::new(dst_w, dst_h).ok_or_else(|| DecodeError::OptionalDecoder {
        format: "SVG",
        message: "无法分配 SVG 光栅化画布".to_owned(),
    })?;

    let transform = if dst_w != orig_width || dst_h != orig_height {
        Transform::from_scale(
            dst_w as f32 / orig_width as f32,
            dst_h as f32 / orig_height as f32,
        )
    } else {
        Transform::default()
    };
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let rgba = RgbaImage::from_raw(dst_w, dst_h, pixmap.take()).ok_or_else(|| {
        DecodeError::OptionalDecoder {
            format: "SVG",
            message: "SVG 像素缓冲区尺寸不匹配".to_owned(),
        }
    })?;

    let svg_source = Arc::new(SvgViewportSource {
        tree: Arc::new(tree),
        width: orig_width as f32,
        height: orig_height as f32,
        transform: D4Transform::from_exif(1),
    });

    let render_image = build_render_image_owned(rgba);
    Ok(DecodedImage {
        render_image,
        width: dst_w,
        height: dst_h,
        orig_width,
        orig_height,
        is_proxy,
        format_label: "SVG".to_owned(),
        animation: None,
        strips: None,
        tile_grid: None,
        disk_tiff: None,
        svg_source: Some(svg_source),
    })
}

#[cfg(not(feature = "svg"))]
fn decode_svg(_path: &Path, _proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    Err(DecodeError::FeatureDisabled {
        format: "SVG",
        feature: "svg",
    })
}

/// 解码 AVIF 图片：优先走系统原生解码（Windows WIC / macOS ImageIO，零重型依赖、零 `unsafe`），
/// 失败时自动回退至通用光栅解码器（兼容 `--features avif` 与伪装扩展名）。
fn decode_avif(path: &Path, proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    #[cfg(target_os = "windows")]
    {
        match decode_avif_windows_wic(path, proxy_max_edge) {
            Ok(img) => Ok(img),
            Err(wic_err) => {
                if let Ok(img) = decode_raster(path, "avif", proxy_max_edge) {
                    return Ok(img);
                }
                Err(DecodeError::OptionalDecoder {
                    format: "AVIF",
                    message: wic_err,
                })
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        match decode_avif_macos_imageio(path, proxy_max_edge) {
            Ok(img) => Ok(img),
            Err(mac_err) => {
                if let Ok(img) = decode_raster(path, "avif", proxy_max_edge) {
                    return Ok(img);
                }
                Err(DecodeError::OptionalDecoder {
                    format: "AVIF",
                    message: mac_err,
                })
            }
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        decode_raster(path, "avif", proxy_max_edge)
    }
}

/// Windows 端通过 WinRT `BitmapDecoder`（底层 WIC + 微软商店免费 `AV1 Video Extension`）零 `unsafe` 解码 AVIF。
#[cfg(target_os = "windows")]
fn decode_avif_windows_wic(
    path: &Path,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, String> {
    // WinRT `IAsyncOperation::join()` 若在 Windows STA（UI 主线程）调用，会阻塞消息泵导致死锁未响应。
    // 将整个 WinRT 解码放到独立工作线程执行，确保无论同步或异步调用方都不会卡死 UI 线程。
    let path_owned = path.to_path_buf();
    std::thread::spawn(move || decode_avif_windows_wic_inner(&path_owned, proxy_max_edge))
        .join()
        .map_err(|_| "AVIF 解码线程异常退出".to_owned())?
}

#[cfg(target_os = "windows")]
fn decode_avif_windows_wic_inner(
    path: &Path,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, String> {
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    };
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    let raw_bytes = read_file_bounded(path, STREAM_READ_FILE_THRESHOLD_BYTES, "AVIF ")
        .map_err(|e| format!("读取 AVIF 文件失败：{e}"))?;
    if raw_bytes.is_empty() {
        return Err("AVIF 文件为空".to_owned());
    }

    let stream = InMemoryRandomAccessStream::new().map_err(|e| format!("初始化内存流失败：{e}"))?;
    let writer =
        DataWriter::CreateDataWriter(&stream).map_err(|e| format!("创建数据写入器失败：{e}"))?;
    writer
        .WriteBytes(&raw_bytes)
        .map_err(|e| format!("写入 AVIF 数据失败：{e}"))?;
    let _ = writer
        .StoreAsync()
        .map_err(|e| format!("提交 AVIF 数据失败：{e}"))?
        .join()
        .map_err(|e| format!("写入 AVIF 流失败：{e}"))?;
    let _ = writer
        .FlushAsync()
        .map_err(|e| format!("刷新 AVIF 流失败：{e}"))?
        .join()
        .map_err(|e| format!("刷新 AVIF 流失败：{e}"))?;
    let _ = writer.DetachStream();
    stream
        .Seek(0)
        .map_err(|e| format!("重置 AVIF 流位置失败：{e}"))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|_| {
            "无法调用系统 AVIF 解码器，请在 Microsoft Store 免费安装「AV1 Video Extension」后重试"
                .to_owned()
        })?
        .join()
        .map_err(|_| {
            "未检测到可用的系统 AVIF 解码器，请在 Microsoft Store 免费安装「AV1 Video Extension」后重试"
                .to_owned()
        })?;

    let orig_width = decoder
        .OrientedPixelWidth()
        .or_else(|_| decoder.PixelWidth())
        .map_err(|e| format!("读取 AVIF 宽度失败：{e}"))?
        .max(1);
    let orig_height = decoder
        .OrientedPixelHeight()
        .or_else(|_| decoder.PixelHeight())
        .map_err(|e| format!("读取 AVIF 高度失败：{e}"))?
        .max(1);
    check_raster_bomb_guard(orig_width, orig_height, raw_bytes.len()).map_err(|e| e.to_string())?;

    let (dst_w, dst_h, is_proxy) = match proxy_max_edge {
        Some(limit) => {
            let (tw, th) = fit_display_dimensions(orig_width, orig_height, limit.max(1));
            (
                tw,
                th,
                (tw < orig_width || th < orig_height) && limit < MAX_GPU_TEXTURE_EDGE,
            )
        }
        None => {
            let total_px = u64::from(orig_width).saturating_mul(u64::from(orig_height));
            if total_px > MAX_FULL_DECODE_PIXELS {
                return Err(format!(
                    "AVIF 分辨率过高（{orig_width}×{orig_height}，超出全尺寸解码预算）"
                ));
            }
            (orig_width, orig_height, false)
        }
    };

    let transform = BitmapTransform::new().map_err(|e| format!("创建缩放变换失败：{e}"))?;
    if dst_w != orig_width || dst_h != orig_height {
        let _ = transform.SetScaledWidth(dst_w);
        let _ = transform.SetScaledHeight(dst_h);
        let _ = transform.SetInterpolationMode(BitmapInterpolationMode::Fant);
    }

    let pixel_data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )
        .map_err(|e| format!("启动 AVIF 像素解码失败：{e}"))?
        .join()
        .map_err(|e| format!("AVIF 像素解码失败：{e}"))?;

    let bytes = pixel_data
        .DetachPixelData()
        .map_err(|e| format!("提取 AVIF 像素数据失败：{e}"))?;
    let expected = (dst_w as usize)
        .saturating_mul(dst_h as usize)
        .saturating_mul(4);
    let bgra = bytes.to_vec();
    if bgra.len() < expected {
        return Err("AVIF 解码输出像素缓冲长度不足".to_owned());
    }
    let img = RgbaImage::from_raw(dst_w, dst_h, bgra)
        .ok_or_else(|| "AVIF 像素缓冲尺寸不匹配".to_owned())?;
    let render_image = Arc::new(RenderImage::new(smallvec![Frame::new(img)]));

    Ok(DecodedImage {
        render_image,
        width: dst_w,
        height: dst_h,
        orig_width,
        orig_height,
        is_proxy,
        format_label: "AVIF".to_owned(),
        animation: None,
        strips: None,
        tile_grid: None,
        disk_tiff: None,
        #[cfg(feature = "svg")]
        svg_source: None,
    })
}

/// macOS 端通过系统自带 Swift + AppKit / ImageIO（macOS 13+ 原生支持 AVIF）解码至临时 PNG。
#[cfg(target_os = "macos")]
fn decode_avif_macos_imageio(
    path: &Path,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, String> {
    use std::os::unix::fs::DirBuilderExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static AVIF_TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = AVIF_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir =
        std::env::temp_dir().join(format!("viewrs-avif-{}-{nanos}-{seq}", std::process::id()));
    let mut builder = std::fs::DirBuilder::new();
    builder.mode(0o700);
    builder
        .create(&temp_dir)
        .map_err(|e| format!("创建 AVIF 临时目录失败：{e}"))?;
    let temp_path = temp_dir.join("decoded.png");

    const SWIFT_SCRIPT: &str = r#"
import Foundation
import AppKit

let src = CommandLine.arguments[1]
let dst = CommandLine.arguments[2]
guard let img = NSImage(contentsOfFile: src),
      let tiff = img.tiffRepresentation,
      let rep = NSBitmapImageRep(data: tiff),
      let png = rep.representation(using: .png, properties: [:]) else {
    fputs("Failed to decode AVIF via ImageIO\n", stderr)
    exit(1)
}
try png.write(to: URL(fileURLWithPath: dst))
"#;

    let src_str = path.to_str().ok_or_else(|| "AVIF 路径无效".to_owned())?;
    let dst_str = temp_path
        .to_str()
        .ok_or_else(|| "临时输出路径无效".to_owned())?;
    let output = Command::new("/usr/bin/swift")
        .args(["-e", SWIFT_SCRIPT, src_str, dst_str])
        .output()
        .map_err(|e| {
            let _ = fs::remove_dir_all(&temp_dir);
            format!("调用 macOS ImageIO 解码 AVIF 失败：{e}")
        })?;

    if !output.status.success() {
        let _ = fs::remove_dir_all(&temp_dir);
        return Err("macOS ImageIO 无法解码该 AVIF 文件（需要 macOS 13+）".to_owned());
    }

    let res = decode_raster(&temp_path, "png", proxy_max_edge).map(|mut d| {
        d.format_label = "AVIF".to_owned();
        d
    });
    let _ = fs::remove_dir_all(&temp_dir);
    res.map_err(|e| e.to_string())
}

#[cfg(feature = "jxl")]
fn decode_jxl(path: &Path, proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    let raw_bytes = read_file_bounded(path, STREAM_READ_FILE_THRESHOLD_BYTES, "JXL ")?;
    let image = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(raw_bytes))
        .map_err(|err| DecodeError::OptionalDecoder {
            format: "JXL",
            message: err.to_string(),
        })?;
    let header_w = image.width();
    let header_h = image.height();
    if header_w == 0 || header_h == 0 {
        return Err(DecodeError::OptionalDecoder {
            format: "JXL",
            message: "JXL 图片尺寸无效".to_owned(),
        });
    }
    let header_pixels = u64::from(header_w).saturating_mul(u64::from(header_h));
    if header_pixels > MAX_FULL_DECODE_PIXELS {
        return Err(DecodeError::OptionalDecoder {
            format: "JXL",
            message: format!("JXL 分辨率过高（{header_w}×{header_h}，超出解码像素预算）"),
        });
    }

    let render = image
        .render_frame(0)
        .map_err(|err| DecodeError::OptionalDecoder {
            format: "JXL",
            message: err.to_string(),
        })?;
    let fb = render.image_all_channels();
    let width = u32::try_from(fb.width()).map_err(|_| DecodeError::OptionalDecoder {
        format: "JXL",
        message: "JXL 帧宽度溢出".to_owned(),
    })?;
    let height = u32::try_from(fb.height()).map_err(|_| DecodeError::OptionalDecoder {
        format: "JXL",
        message: "JXL 帧高度溢出".to_owned(),
    })?;
    let channels = fb.channels();
    if width == 0 || height == 0 || channels == 0 {
        return Err(DecodeError::OptionalDecoder {
            format: "JXL",
            message: "JXL 帧尺寸或通道数无效".to_owned(),
        });
    }
    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| DecodeError::OptionalDecoder {
            format: "JXL",
            message: "JXL 像素缓冲区大小溢出".to_owned(),
        })?;
    let buf = fb.buf();

    let mut rgba_bytes = Vec::with_capacity(byte_len);
    for chunk in buf.chunks_exact(channels) {
        let r = clamp_to_u8(chunk[0]);
        let g = clamp_to_u8(if channels >= 3 { chunk[1] } else { chunk[0] });
        let b = clamp_to_u8(if channels >= 3 { chunk[2] } else { chunk[0] });
        let a = if channels == 2 {
            clamp_to_u8(chunk[1])
        } else if channels >= 4 {
            clamp_to_u8(chunk[3])
        } else {
            255
        };
        rgba_bytes.extend_from_slice(&[r, g, b, a]);
    }

    let rgba = RgbaImage::from_raw(width, height, rgba_bytes).ok_or_else(|| {
        DecodeError::OptionalDecoder {
            format: "JXL",
            message: "JXL 像素缓冲区尺寸不匹配".to_owned(),
        }
    })?;

    Ok(match proxy_max_edge {
        Some(limit) => DecodedImage::from_rgba_with_proxy(rgba, "JXL".to_owned(), limit),
        None => DecodedImage::from_rgba(rgba, "JXL".to_owned()),
    })
}

#[cfg(feature = "jxl")]
fn clamp_to_u8(sample: f32) -> u8 {
    (sample.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(not(feature = "jxl"))]
fn decode_jxl(_path: &Path, _proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    Err(DecodeError::FeatureDisabled {
        format: "JXL",
        feature: "jxl",
    })
}

/// 为放大浏览（`zoom > 1.05`）生成当前视口区域的 SIMD `CatmullRom` 双三次插值纹理，
/// 对齐 Windows Direct2D `HIGH_QUALITY_CUBIC` 与 macOS 双三次放大锐度，消除 GPU 2×2 双线性发虚。
///
/// `uv` 为视口在整图上的归一化范围 `(u0, v0, u1, v1)`，`dst_w × dst_h` 为目标物理屏幕像素尺寸。
#[must_use]
pub fn render_sharp_viewport_bgra(
    image: &DecodedImage,
    uv: (f64, f64, f64, f64),
    dst_w: u32,
    dst_h: u32,
) -> Option<Arc<RenderImage>> {
    let (u0, v0, u1, v1) = uv;
    if !(u0.is_finite() && v0.is_finite() && u1.is_finite() && v1.is_finite()) {
        return None;
    }
    let u0 = u0.clamp(0.0, 1.0);
    let v0 = v0.clamp(0.0, 1.0);
    let u1 = u1.clamp(u0, 1.0);
    let v1 = v1.clamp(v0, 1.0);
    if u1 - u0 < 1e-6 || v1 - v0 < 1e-6 {
        return None;
    }
    let dst_w = dst_w.clamp(1, 4096);
    let dst_h = dst_h.clamp(1, 4096);

    #[cfg(feature = "svg")]
    if let Some(ref svg_source) = image.svg_source
        && let Some(tile) =
            render_sharp_viewport_from_svg(svg_source, (u0, v0, u1, v1), dst_w, dst_h)
    {
        return Some(tile);
    }

    if let Some(ref disk_tiff) = image.disk_tiff
        && let Some(tile) =
            render_sharp_viewport_from_disk_tiff(disk_tiff, (u0, v0, u1, v1), dst_w, dst_h)
    {
        return Some(tile);
    }

    if let Some(ref tile_grid) = image.tile_grid
        && let Some(tile) =
            render_sharp_viewport_from_tile_grid(tile_grid, (u0, v0, u1, v1), dst_w, dst_h)
    {
        return Some(tile);
    }

    if let Some(ref strips) = image.strips {
        return render_sharp_viewport_from_strips(strips, (u0, v0, u1, v1), dst_w, dst_h);
    }

    let src_bytes = image.render_image.as_bytes(0)?;
    let (w, h) = (image.width, image.height);
    if w == 0 || h == 0 {
        return None;
    }
    let crop = (
        u0 * f64::from(w),
        v0 * f64::from(h),
        (u1 - u0) * f64::from(w),
        (v1 - v0) * f64::from(h),
    );
    catmull_rom_crop_bgra(src_bytes, w, h, crop, dst_w, dst_h)
}

/// 按当前视口范围直接从 `usvg::Tree` 实时矢量重绘（支持 D4 旋转/翻转），
/// 让任意尺寸 SVG 在 100%–3200% 放大下保持纯矢量锐利边缘。
#[cfg(feature = "svg")]
fn render_sharp_viewport_from_svg(
    source: &SvgViewportSource,
    uv: (f64, f64, f64, f64),
    dst_w: u32,
    dst_h: u32,
) -> Option<Arc<RenderImage>> {
    use resvg::tiny_skia::Pixmap;
    use resvg::usvg::Transform;

    let (u0, v0, u1, v1) = uv;
    if source.width <= 0.0 || source.height <= 0.0 {
        return None;
    }
    let corners = [
        source.transform.inverse_uv(u0, v0),
        source.transform.inverse_uv(u1, v0),
        source.transform.inverse_uv(u0, v1),
        source.transform.inverse_uv(u1, v1),
    ];
    let ru0 = corners
        .iter()
        .map(|c| c.0)
        .fold(1.0_f64, f64::min)
        .clamp(0.0, 1.0);
    let ru1 = corners
        .iter()
        .map(|c| c.0)
        .fold(0.0_f64, f64::max)
        .clamp(ru0, 1.0);
    let rv0 = corners
        .iter()
        .map(|c| c.1)
        .fold(1.0_f64, f64::min)
        .clamp(0.0, 1.0);
    let rv1 = corners
        .iter()
        .map(|c| c.1)
        .fold(0.0_f64, f64::max)
        .clamp(rv0, 1.0);

    let (raw_dst_w, raw_dst_h) = if source.transform.swaps_dims() {
        (dst_h, dst_w)
    } else {
        (dst_w, dst_h)
    };
    let mut pixmap = Pixmap::new(raw_dst_w, raw_dst_h)?;
    let x0 = ru0 * f64::from(source.width);
    let x1 = ru1 * f64::from(source.width);
    let y0 = rv0 * f64::from(source.height);
    let y1 = rv1 * f64::from(source.height);
    let sx = f64::from(raw_dst_w) / (x1 - x0).max(1e-6);
    let sy = f64::from(raw_dst_h) / (y1 - y0).max(1e-6);
    let tx = -x0 * sx;
    let ty = -y0 * sy;
    let transform = Transform::from_row(sx as f32, 0.0, 0.0, sy as f32, tx as f32, ty as f32);
    resvg::render(&source.tree, transform, &mut pixmap.as_mut());

    // `tiny-skia` 输出已预乘 RGBA8，原地交换 R/B 即得到 GPUI 预乘 BGRA8。
    let mut bgra = pixmap.take();
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let (disp_bgra, out_w, out_h) = source.transform.apply_to_bgra(bgra, raw_dst_w, raw_dst_h);
    let img = RgbaImage::from_raw(out_w, out_h, disp_bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(img)])))
}

/// 将单行未压缩 TIFF 原始字节片转为预乘 BGRA8 写入 `dst_row`（长度 `pixel_count * 4`）。
#[inline]
fn write_tiff_slice_as_bgra(src_slice: &[u8], dst_row: &mut [u8], photometric: u16, spp: usize) {
    let invert_gray = photometric == 0;
    let count = dst_row.len() / 4;
    match (photometric, spp) {
        (2, 3) => {
            for i in 0..count {
                let s = i * 3;
                let d = i * 4;
                dst_row[d] = src_slice[s + 2];
                dst_row[d + 1] = src_slice[s + 1];
                dst_row[d + 2] = src_slice[s];
                dst_row[d + 3] = 255;
            }
        }
        (2, 4) => {
            for i in 0..count {
                let s = i * 4;
                let d = i * 4;
                let a = u16::from(src_slice[s + 3]);
                dst_row[d] = ((u16::from(src_slice[s + 2]) * a + 127) / 255) as u8;
                dst_row[d + 1] = ((u16::from(src_slice[s + 1]) * a + 127) / 255) as u8;
                dst_row[d + 2] = ((u16::from(src_slice[s]) * a + 127) / 255) as u8;
                dst_row[d + 3] = a as u8;
            }
        }
        _ => {
            for i in 0..count {
                let v = src_slice[i * spp];
                let g = if invert_gray { 255 - v } else { v };
                let d = i * 4;
                dst_row[d] = g;
                dst_row[d + 1] = g;
                dst_row[d + 2] = g;
                dst_row[d + 3] = 255;
            }
        }
    }
}

/// 按当前视口范围直接从磁盘随机寻址读取超大未压缩 TIFF 的原图局部像素，
/// 在 1:1 / 高倍放大时走精确 `CatmullRom` 重采样，在中倍放大时走无锯齿区域均值下采样，
/// 彻底消除 `132778×5000` 等巨型卷轴受 16384px 底图缩放导致的模糊。
fn render_sharp_viewport_from_disk_tiff(
    source: &DiskTiffSource,
    uv: (f64, f64, f64, f64),
    dst_w: u32,
    dst_h: u32,
) -> Option<Arc<RenderImage>> {
    let (u0, v0, u1, v1) = uv;
    let src_w = source.width;
    let src_h = source.height;
    let spp = usize::from(source.samples_per_pixel);
    if src_w == 0 || src_h == 0 || spp == 0 {
        return None;
    }
    let row_stride = u64::from(src_w).checked_mul(spp as u64)?;
    let rps = u64::from(source.rows_per_strip.max(1));

    // 将显示空间 4 角逆映射到磁盘原始像素归一化矩形。
    let corners = [
        source.transform.inverse_uv(u0, v0),
        source.transform.inverse_uv(u1, v0),
        source.transform.inverse_uv(u0, v1),
        source.transform.inverse_uv(u1, v1),
    ];
    let ru0 = corners
        .iter()
        .map(|c| c.0)
        .fold(1.0_f64, f64::min)
        .clamp(0.0, 1.0);
    let ru1 = corners
        .iter()
        .map(|c| c.0)
        .fold(0.0_f64, f64::max)
        .clamp(ru0, 1.0);
    let rv0 = corners
        .iter()
        .map(|c| c.1)
        .fold(1.0_f64, f64::min)
        .clamp(0.0, 1.0);
    let rv1 = corners
        .iter()
        .map(|c| c.1)
        .fold(0.0_f64, f64::max)
        .clamp(rv0, 1.0);

    let fx0 = ru0 * f64::from(src_w);
    let fx1 = ru1 * f64::from(src_w);
    let fy0 = rv0 * f64::from(src_h);
    let fy1 = rv1 * f64::from(src_h);
    let crop_w = (fx1 - fx0).max(1.0);
    let crop_h = (fy1 - fy0).max(1.0);

    let (raw_dst_w, raw_dst_h) = if source.transform.swaps_dims() {
        (dst_h, dst_w)
    } else {
        (dst_w, dst_h)
    };

    let mut file = File::open(&source.path).ok()?;

    // 高倍放大 / 1:1（可见原图宽/高不超过目标屏幕像素 2×）：整块直读原始像素 + CatmullRom 精裁。
    if crop_w <= f64::from(raw_dst_w) * 2.0 && crop_h <= f64::from(raw_dst_h) * 2.0 {
        const PAD: i64 = 3;
        let rx0 = (fx0.floor() as i64 - PAD).clamp(0, i64::from(src_w - 1)) as u32;
        let rx1 = (fx1.ceil() as i64 + PAD).clamp(i64::from(rx0) + 1, i64::from(src_w)) as u32;
        let ry0 = (fy0.floor() as i64 - PAD).clamp(0, i64::from(src_h - 1)) as u32;
        let ry1 = (fy1.ceil() as i64 + PAD).clamp(i64::from(ry0) + 1, i64::from(src_h)) as u32;
        let pw = rx1 - rx0;
        let ph = ry1 - ry0;
        let patch_bytes = (pw as usize).checked_mul(ph as usize)?.checked_mul(4)?;
        if patch_bytes > 64 * 1024 * 1024 {
            return None;
        }
        let slice_bytes = (pw as usize).checked_mul(spp)?;
        let mut row_slice = vec![0u8; slice_bytes];
        let mut raw_bgra = vec![0u8; patch_bytes];
        let x_byte_off = u64::from(rx0).checked_mul(spp as u64)?;

        for row_idx in 0..ph {
            let sy = u64::from(ry0 + row_idx);
            let strip_idx = usize::try_from(sy / rps).ok()?;
            let row_in_strip = sy % rps;
            let strip_off = *source.strip_offsets.get(strip_idx)?;
            let byte_off = strip_off
                .checked_add(row_in_strip.checked_mul(row_stride)?)?
                .checked_add(x_byte_off)?;
            file.seek(SeekFrom::Start(byte_off)).ok()?;
            file.read_exact(&mut row_slice).ok()?;
            let dst_base = (row_idx as usize) * (pw as usize) * 4;
            write_tiff_slice_as_bgra(
                &row_slice,
                &mut raw_bgra[dst_base..dst_base + (pw as usize) * 4],
                source.photometric,
                spp,
            );
        }

        let (disp_bgra, dpw, dph) = source.transform.apply_to_bgra(raw_bgra, pw, ph);
        let lx0 = fx0 - f64::from(rx0);
        let lx1 = fx1 - f64::from(rx0);
        let ly0 = fy0 - f64::from(ry0);
        let ly1 = fy1 - f64::from(ry0);
        let p_corners = [
            source
                .transform
                .forward_point(lx0, ly0, f64::from(pw), f64::from(ph)),
            source
                .transform
                .forward_point(lx1, ly0, f64::from(pw), f64::from(ph)),
            source
                .transform
                .forward_point(lx0, ly1, f64::from(pw), f64::from(ph)),
            source
                .transform
                .forward_point(lx1, ly1, f64::from(pw), f64::from(ph)),
        ];
        let dfx0 = p_corners.iter().map(|c| c.0).fold(f64::from(dpw), f64::min);
        let dfx1 = p_corners.iter().map(|c| c.0).fold(0.0_f64, f64::max);
        let dfy0 = p_corners.iter().map(|c| c.1).fold(f64::from(dph), f64::min);
        let dfy1 = p_corners.iter().map(|c| c.1).fold(0.0_f64, f64::max);
        return catmull_rom_crop_bgra(
            &disp_bgra,
            dpw,
            dph,
            (dfx0, dfy0, (dfx1 - dfx0).max(1e-3), (dfy1 - dfy0).max(1e-3)),
            dst_w,
            dst_h,
        );
    }

    // 中倍放大（如 15%–50%，仍显著高于 16384px 底图分辨率）：
    // 仅读取视口水平区间 [rx0..rx1) 的采样行并做水平区域均值 + 2 行垂直抗锯齿下采样，
    // 单次 I/O 仅数 MB~数十 MB、内存仅 ~8–16 MB，既清晰又无摩尔纹。
    let rx0 = (fx0.floor() as i64).clamp(0, i64::from(src_w - 1)) as u32;
    let rx1 = (fx1.ceil() as i64).clamp(i64::from(rx0) + 1, i64::from(src_w)) as u32;
    let span_w = rx1 - rx0;
    let slice_bytes = (span_w as usize).checked_mul(spp)?;
    if slice_bytes > 16 * 1024 * 1024 {
        return None;
    }
    let out_bytes = (raw_dst_w as usize)
        .checked_mul(raw_dst_h as usize)?
        .checked_mul(4)?;
    if out_bytes > 64 * 1024 * 1024 {
        return None;
    }

    let mut row_a = vec![0u8; slice_bytes];
    let mut row_b = vec![0u8; slice_bytes];
    let mut raw_bgra = vec![0u8; out_bytes];
    let x_byte_off = u64::from(rx0).checked_mul(spp as u64)?;
    let invert_gray = source.photometric == 0;
    let dw_f = f64::from(raw_dst_w.max(1));
    let dh_f = f64::from(raw_dst_h.max(1));
    let two_rows = crop_h >= dh_f * 1.75;

    let read_slice = |file: &mut File, sy: u32, buf: &mut [u8]| -> Option<()> {
        let sy64 = u64::from(sy.min(src_h - 1));
        let strip_idx = usize::try_from(sy64 / rps).ok()?;
        let row_in_strip = sy64 % rps;
        let strip_off = *source.strip_offsets.get(strip_idx)?;
        let byte_off = strip_off
            .checked_add(row_in_strip.checked_mul(row_stride)?)?
            .checked_add(x_byte_off)?;
        file.seek(SeekFrom::Start(byte_off)).ok()?;
        file.read_exact(buf).ok()?;
        Some(())
    };

    for dy in 0..raw_dst_h {
        let y_start = fy0 + (f64::from(dy) / dh_f) * crop_h;
        let y_end = fy0 + (f64::from(dy + 1) / dh_f) * crop_h;
        let sy_a = if two_rows {
            (y_start + (y_end - y_start) * 0.25)
                .floor()
                .clamp(0.0, f64::from(src_h - 1)) as u32
        } else {
            ((y_start + y_end) * 0.5)
                .floor()
                .clamp(0.0, f64::from(src_h - 1)) as u32
        };
        read_slice(&mut file, sy_a, &mut row_a)?;
        let use_b = if two_rows {
            let sy_b = (y_start + (y_end - y_start) * 0.75)
                .floor()
                .clamp(0.0, f64::from(src_h - 1)) as u32;
            if sy_b != sy_a {
                read_slice(&mut file, sy_b, &mut row_b)?;
                true
            } else {
                false
            }
        } else {
            false
        };

        let dst_row_base = (dy as usize) * (raw_dst_w as usize) * 4;
        for dx in 0..raw_dst_w {
            let sx0_f = fx0 + (f64::from(dx) / dw_f) * crop_w - f64::from(rx0);
            let sx1_f = fx0 + (f64::from(dx + 1) / dw_f) * crop_w - f64::from(rx0);
            let sx0 = (sx0_f.floor() as i64).clamp(0, i64::from(span_w - 1)) as usize;
            let sx1 = (sx1_f.ceil() as i64).clamp(sx0 as i64 + 1, i64::from(span_w)) as usize;
            let count = (sx1 - sx0) as u64 * if use_b { 2 } else { 1 };
            let d = dst_row_base + (dx as usize) * 4;

            match (source.photometric, spp) {
                (2, 3) => {
                    let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
                    for sx in sx0..sx1 {
                        let base = sx * 3;
                        sr += u64::from(row_a[base]);
                        sg += u64::from(row_a[base + 1]);
                        sb += u64::from(row_a[base + 2]);
                        if use_b {
                            sr += u64::from(row_b[base]);
                            sg += u64::from(row_b[base + 1]);
                            sb += u64::from(row_b[base + 2]);
                        }
                    }
                    raw_bgra[d] = (sb / count) as u8;
                    raw_bgra[d + 1] = (sg / count) as u8;
                    raw_bgra[d + 2] = (sr / count) as u8;
                    raw_bgra[d + 3] = 255;
                }
                (2, 4) => {
                    let (mut sr, mut sg, mut sb, mut sa) = (0u64, 0u64, 0u64, 0u64);
                    for sx in sx0..sx1 {
                        let base = sx * 4;
                        let a = u64::from(row_a[base + 3]);
                        sr += u64::from(row_a[base]) * a;
                        sg += u64::from(row_a[base + 1]) * a;
                        sb += u64::from(row_a[base + 2]) * a;
                        sa += a;
                        if use_b {
                            let ab = u64::from(row_b[base + 3]);
                            sr += u64::from(row_b[base]) * ab;
                            sg += u64::from(row_b[base + 1]) * ab;
                            sb += u64::from(row_b[base + 2]) * ab;
                            sa += ab;
                        }
                    }
                    let denom = count * 255;
                    raw_bgra[d] = (sb / denom) as u8;
                    raw_bgra[d + 1] = (sg / denom) as u8;
                    raw_bgra[d + 2] = (sr / denom) as u8;
                    raw_bgra[d + 3] = (sa / count) as u8;
                }
                _ => {
                    let mut sg = 0u64;
                    for sx in sx0..sx1 {
                        let va = row_a[sx * spp];
                        sg += u64::from(if invert_gray { 255 - va } else { va });
                        if use_b {
                            let vb = row_b[sx * spp];
                            sg += u64::from(if invert_gray { 255 - vb } else { vb });
                        }
                    }
                    let g = (sg / count) as u8;
                    raw_bgra[d] = g;
                    raw_bgra[d + 1] = g;
                    raw_bgra[d + 2] = g;
                    raw_bgra[d + 3] = 255;
                }
            }
        }
    }

    let (disp_bgra, out_w, out_h) = source
        .transform
        .apply_to_bgra(raw_bgra, raw_dst_w, raw_dst_h);
    let img = RgbaImage::from_raw(out_w, out_h, disp_bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(img)])))
}

/// 从 2D 压缩瓦片网格按当前视口仅解压相交的 1–4 块瓦片并做 `CatmullRom` 重采样。
fn render_sharp_viewport_from_tile_grid(
    grid: &ImageTileGrid,
    uv: (f64, f64, f64, f64),
    dst_w: u32,
    dst_h: u32,
) -> Option<Arc<RenderImage>> {
    let (u0, v0, u1, v1) = uv;
    let full_w = grid.full_width;
    let full_h = grid.full_height;
    if full_w == 0 || full_h == 0 || grid.cols == 0 || grid.rows == 0 {
        return None;
    }

    // 计算每列实际 X 起点与每行实际 Y 起点（旋转/翻转后首列或首行可能为边界余数瓦片，不能假设等宽）。
    let mut col_x = Vec::with_capacity(grid.cols);
    let mut acc_x = 0u32;
    for c in 0..grid.cols {
        col_x.push(acc_x);
        acc_x = acc_x.saturating_add(grid.tiles.get(c)?.width);
    }
    let mut row_y = Vec::with_capacity(grid.rows);
    let mut acc_y = 0u32;
    for r in 0..grid.rows {
        row_y.push(acc_y);
        acc_y = acc_y.saturating_add(grid.tiles.get(r * grid.cols)?.height);
    }

    let fx0 = u0 * f64::from(full_w);
    let fx1 = u1 * f64::from(full_w);
    let fy0 = v0 * f64::from(full_h);
    let fy1 = v1 * f64::from(full_h);
    const PAD: i64 = 3;
    let px0 = (fx0.floor() as i64 - PAD).clamp(0, i64::from(full_w - 1)) as u32;
    let px1 = (fx1.ceil() as i64 + PAD).clamp(i64::from(px0) + 1, i64::from(full_w)) as u32;
    let py0 = (fy0.floor() as i64 - PAD).clamp(0, i64::from(full_h - 1)) as u32;
    let py1 = (fy1.ceil() as i64 + PAD).clamp(i64::from(py0) + 1, i64::from(full_h)) as u32;
    let patch_w = px1 - px0;
    let patch_h = py1 - py0;
    let patch_bytes = (patch_w as usize)
        .checked_mul(patch_h as usize)?
        .checked_mul(4)?;

    // 若视口覆盖超过 16 MP（如远景缩放到整图），逐块缩小并拼入 `dst_w × dst_h` 输出，
    // 峰值内存仅单片瓦片 + 1 屏（~30 MiB）。
    if patch_bytes > 64 * 1024 * 1024 {
        let out_bytes = (dst_w as usize)
            .checked_mul(dst_h as usize)?
            .checked_mul(4)?;
        let mut out = vec![0u8; out_bytes];
        let crop_w = (fx1 - fx0).max(1e-3);
        let crop_h = (fy1 - fy0).max(1e-3);
        for (r, &ty0) in row_y.iter().enumerate() {
            for (c, &tx0) in col_x.iter().enumerate() {
                let Some(tile) = grid.tiles.get(r * grid.cols + c) else {
                    continue;
                };
                let tx1 = tx0.saturating_add(tile.width);
                let ty1 = ty0.saturating_add(tile.height);
                let ov_x0 = fx0.max(f64::from(tx0));
                let ov_x1 = fx1.min(f64::from(tx1));
                let ov_y0 = fy0.max(f64::from(ty0));
                let ov_y1 = fy1.min(f64::from(ty1));
                if ov_x1 <= ov_x0 || ov_y1 <= ov_y0 {
                    continue;
                }
                let dx0 = (((ov_x0 - fx0) / crop_w) * f64::from(dst_w))
                    .floor()
                    .clamp(0.0, f64::from(dst_w - 1)) as u32;
                let dx1 = (((ov_x1 - fx0) / crop_w) * f64::from(dst_w))
                    .ceil()
                    .clamp(f64::from(dx0 + 1), f64::from(dst_w)) as u32;
                let dy0 = (((ov_y0 - fy0) / crop_h) * f64::from(dst_h))
                    .floor()
                    .clamp(0.0, f64::from(dst_h - 1)) as u32;
                let dy1 = (((ov_y1 - fy0) / crop_h) * f64::from(dst_h))
                    .ceil()
                    .clamp(f64::from(dy0 + 1), f64::from(dst_h)) as u32;
                let sub_w = dx1 - dx0;
                let sub_h = dy1 - dy0;
                let live = tile.materialize();
                let Some(bytes) = live.as_bytes(0) else {
                    continue;
                };
                let sub_crop = (
                    (ov_x0 - f64::from(tx0)).clamp(0.0, f64::from(tile.width)),
                    (ov_y0 - f64::from(ty0)).clamp(0.0, f64::from(tile.height)),
                    (ov_x1 - ov_x0).max(1e-3),
                    (ov_y1 - ov_y0).max(1e-3),
                );
                if let Some(sub_img) =
                    catmull_rom_crop_bgra(bytes, tile.width, tile.height, sub_crop, sub_w, sub_h)
                    && let Some(sub_bytes) = sub_img.as_bytes(0)
                {
                    let sub_stride = (sub_w as usize) * 4;
                    let dst_stride = (dst_w as usize) * 4;
                    for sy in 0..(sub_h as usize) {
                        let s_off = sy * sub_stride;
                        let d_off = ((dy0 as usize) + sy) * dst_stride + (dx0 as usize) * 4;
                        if s_off + sub_stride <= sub_bytes.len() && d_off + sub_stride <= out.len()
                        {
                            out[d_off..d_off + sub_stride]
                                .copy_from_slice(&sub_bytes[s_off..s_off + sub_stride]);
                        }
                    }
                }
            }
        }
        let img = RgbaImage::from_raw(dst_w, dst_h, out)?;
        return Some(Arc::new(RenderImage::new(smallvec![Frame::new(img)])));
    }

    let mut patch = vec![0u8; patch_bytes];
    let patch_stride = (patch_w as usize) * 4;

    for (r, &ty0) in row_y.iter().enumerate() {
        let row_h = grid.tiles[r * grid.cols].height;
        if ty0 >= py1 || ty0.saturating_add(row_h) <= py0 {
            continue;
        }
        for (c, &tx0) in col_x.iter().enumerate() {
            let Some(tile) = grid.tiles.get(r * grid.cols + c) else {
                continue;
            };
            let tx1 = tx0.saturating_add(tile.width);
            let ty1 = ty0.saturating_add(tile.height);
            let ov_x0 = tx0.max(px0);
            let ov_x1 = tx1.min(px1);
            let ov_y0 = ty0.max(py0);
            let ov_y1 = ty1.min(py1);
            if ov_x0 >= ov_x1 || ov_y0 >= ov_y1 {
                continue;
            }
            let live = tile.materialize();
            let Some(bytes) = live.as_bytes(0) else {
                continue;
            };
            let tile_stride = (tile.width as usize) * 4;
            let copy_bytes = ((ov_x1 - ov_x0) as usize) * 4;
            let src_x_off = ((ov_x0 - tx0) as usize) * 4;
            let dst_x_off = ((ov_x0 - px0) as usize) * 4;
            for y in ov_y0..ov_y1 {
                let s_off = ((y - ty0) as usize) * tile_stride + src_x_off;
                let d_off = ((y - py0) as usize) * patch_stride + dst_x_off;
                if s_off + copy_bytes <= bytes.len() && d_off + copy_bytes <= patch.len() {
                    patch[d_off..d_off + copy_bytes]
                        .copy_from_slice(&bytes[s_off..s_off + copy_bytes]);
                }
            }
        }
    }

    let crop = (
        fx0 - f64::from(px0),
        fy0 - f64::from(py0),
        fx1 - fx0,
        fy1 - fy0,
    );
    catmull_rom_crop_bgra(&patch, patch_w, patch_h, crop, dst_w, dst_h)
}

fn render_sharp_viewport_from_strips(
    strips: &ImageStrips,
    uv: (f64, f64, f64, f64),
    dst_w: u32,
    dst_h: u32,
) -> Option<Arc<RenderImage>> {
    let first = strips.tiles.first()?;
    let (u0, v0, u1, v1) = uv;
    const PAD: i64 = 3;

    match strips.orientation {
        StripOrientation::Vertical => {
            let full_w = first.width;
            let full_h: u32 = strips
                .tiles
                .iter()
                .fold(0u32, |acc, t| acc.saturating_add(t.height));
            if full_w == 0 || full_h == 0 {
                return None;
            }
            let fx0 = u0 * f64::from(full_w);
            let fx1 = u1 * f64::from(full_w);
            let fy0 = v0 * f64::from(full_h);
            let fy1 = v1 * f64::from(full_h);
            let py0 = (fy0.floor() as i64 - PAD).clamp(0, i64::from(full_h - 1)) as u32;
            let py1 = (fy1.ceil() as i64 + PAD).clamp(i64::from(py0) + 1, i64::from(full_h)) as u32;
            let patch_h = py1 - py0;
            let row_bytes = (full_w as usize).saturating_mul(4);
            let total_bytes = row_bytes.checked_mul(patch_h as usize)?;
            // 单次视口拼贴上限 64 MiB，防止极端情况异常分配。
            if total_bytes > 64 * 1024 * 1024 {
                return None;
            }
            let mut patch = vec![0u8; total_bytes];
            let mut tile_y0 = 0u32;
            for tile in &strips.tiles {
                let tile_y1 = tile_y0.saturating_add(tile.height);
                let ov_y0 = tile_y0.max(py0);
                let ov_y1 = tile_y1.min(py1);
                if ov_y0 < ov_y1 {
                    let live = tile.materialize();
                    if let Some(bytes) = live.as_bytes(0) {
                        let src_row_start = (ov_y0 - tile_y0) as usize;
                        let dst_row_start = (ov_y0 - py0) as usize;
                        let copy_rows = (ov_y1 - ov_y0) as usize;
                        let src_off = src_row_start.saturating_mul(row_bytes);
                        let dst_off = dst_row_start.saturating_mul(row_bytes);
                        let len = copy_rows.saturating_mul(row_bytes);
                        if src_off + len <= bytes.len() && dst_off + len <= patch.len() {
                            patch[dst_off..dst_off + len]
                                .copy_from_slice(&bytes[src_off..src_off + len]);
                        }
                    }
                }
                tile_y0 = tile_y1;
            }
            let crop = (fx0, fy0 - f64::from(py0), fx1 - fx0, fy1 - fy0);
            catmull_rom_crop_bgra(&patch, full_w, patch_h, crop, dst_w, dst_h)
        }
        StripOrientation::Horizontal => {
            let full_h = first.height;
            let full_w: u32 = strips
                .tiles
                .iter()
                .fold(0u32, |acc, t| acc.saturating_add(t.width));
            if full_w == 0 || full_h == 0 {
                return None;
            }
            let fx0 = u0 * f64::from(full_w);
            let fx1 = u1 * f64::from(full_w);
            let fy0 = v0 * f64::from(full_h);
            let fy1 = v1 * f64::from(full_h);
            let px0 = (fx0.floor() as i64 - PAD).clamp(0, i64::from(full_w - 1)) as u32;
            let px1 = (fx1.ceil() as i64 + PAD).clamp(i64::from(px0) + 1, i64::from(full_w)) as u32;
            let patch_w = px1 - px0;
            let dst_row_bytes = (patch_w as usize).saturating_mul(4);
            let total_bytes = dst_row_bytes.checked_mul(full_h as usize)?;
            if total_bytes > 64 * 1024 * 1024 {
                return None;
            }
            let mut patch = vec![0u8; total_bytes];
            let mut tile_x0 = 0u32;
            for tile in &strips.tiles {
                let tile_x1 = tile_x0.saturating_add(tile.width);
                let ov_x0 = tile_x0.max(px0);
                let ov_x1 = tile_x1.min(px1);
                if ov_x0 < ov_x1 {
                    let live = tile.materialize();
                    if let Some(bytes) = live.as_bytes(0) {
                        let tile_row_bytes = (tile.width as usize).saturating_mul(4);
                        let src_col_off = ((ov_x0 - tile_x0) as usize).saturating_mul(4);
                        let dst_col_off = ((ov_x0 - px0) as usize).saturating_mul(4);
                        let copy_bytes = ((ov_x1 - ov_x0) as usize).saturating_mul(4);
                        for y in 0..(full_h as usize) {
                            let s_off = y.saturating_mul(tile_row_bytes) + src_col_off;
                            let d_off = y.saturating_mul(dst_row_bytes) + dst_col_off;
                            if s_off + copy_bytes <= bytes.len()
                                && d_off + copy_bytes <= patch.len()
                            {
                                patch[d_off..d_off + copy_bytes]
                                    .copy_from_slice(&bytes[s_off..s_off + copy_bytes]);
                            }
                        }
                    }
                }
                tile_x0 = tile_x1;
            }
            let crop = (fx0 - f64::from(px0), fy0, fx1 - fx0, fy1 - fy0);
            catmull_rom_crop_bgra(&patch, patch_w, full_h, crop, dst_w, dst_h)
        }
    }
}

fn catmull_rom_crop_bgra(
    src_bgra: &[u8],
    src_w: u32,
    src_h: u32,
    crop: (f64, f64, f64, f64),
    dst_w: u32,
    dst_h: u32,
) -> Option<Arc<RenderImage>> {
    let expected = (src_w as usize)
        .saturating_mul(src_h as usize)
        .saturating_mul(4);
    if src_bgra.len() < expected || src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return None;
    }
    let (left, top, cw, ch) = crop;
    let left = left.clamp(0.0, f64::from(src_w));
    let top = top.clamp(0.0, f64::from(src_h));
    let cw = cw.clamp(1e-3, (f64::from(src_w) - left).max(1e-3));
    let ch = ch.clamp(1e-3, (f64::from(src_h) - top).max(1e-3));

    let src_view = FirImageRef::new(src_w, src_h, src_bgra, PixelType::U8x4).ok()?;
    let mut dst_view = FirImage::new(dst_w, dst_h, PixelType::U8x4);
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FirFilter::CatmullRom))
        .crop(left, top, cw, ch);
    let mut resizer = Resizer::new();
    resizer
        .resize(&src_view, &mut dst_view, Some(&options))
        .ok()?;

    let mut out = dst_view.into_vec();
    // 预乘 BGRA8 安全钳制：CatmullRom 负瓣可能让半透明边缘出现 RGB > Alpha，统一钳制避免混合发亮。
    for px in out.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a < 255 {
            if px[0] > a {
                px[0] = a;
            }
            if px[1] > a {
                px[1] = a;
            }
            if px[2] > a {
                px[2] = a;
            }
        }
    }
    let img = RgbaImage::from_raw(dst_w, dst_h, out)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(img)])))
}

/// 判断是否应为方形/大幅超清图启用 2D 压缩瓦片网格（总像素 > 36 MP 且不走 1D 超长条带切片）。
#[inline]
fn should_use_tile_grid(width: u32, height: u32) -> bool {
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    pixels > MAX_GPU_TEXTURE_PIXELS && !should_use_strip_tiling(width, height)
}

/// 将 RGB8 图像切分为 `tile_edge × tile_edge` 2D 压缩预乘 BGRA8 瓦片网格。
fn build_tile_grid_from_rgb(rgb: &RgbImage, tile_edge: u32) -> ImageTileGrid {
    let full_w = rgb.width();
    let full_h = rgb.height();
    let edge = tile_edge.max(64);
    let cols = full_w.div_ceil(edge) as usize;
    let rows = full_h.div_ceil(edge) as usize;
    let src = rgb.as_raw();
    let src_stride = (full_w as usize) * 3;
    let mut tiles = Vec::with_capacity(cols * rows);

    for r in 0..rows {
        let y0 = (r as u32) * edge;
        let th = (full_h - y0).min(edge);
        for c in 0..cols {
            let x0 = (c as u32) * edge;
            let tw = (full_w - x0).min(edge);
            let mut bgra = Vec::with_capacity((tw as usize) * (th as usize) * 4);
            for y in y0..(y0 + th) {
                let row_start = (y as usize) * src_stride + (x0 as usize) * 3;
                let row = &src[row_start..row_start + (tw as usize) * 3];
                for px in row.as_chunks::<3>().0 {
                    bgra.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
            }
            tiles.push(ImageStrip {
                compressed_bgra: ImageStrip::compress_bgra(&bgra),
                width: tw,
                height: th,
                offset_ratio: 0.0,
                span_ratio: 0.0,
            });
        }
    }

    ImageTileGrid {
        full_width: full_w,
        full_height: full_h,
        tile_edge: edge,
        cols,
        rows,
        tiles,
    }
}

/// 将 RGBA8 图像切分为 `tile_edge × tile_edge` 2D 压缩预乘 BGRA8 瓦片网格。
fn build_tile_grid_from_rgba(rgba: &RgbaImage, tile_edge: u32) -> ImageTileGrid {
    let full_w = rgba.width();
    let full_h = rgba.height();
    let edge = tile_edge.max(64);
    let cols = full_w.div_ceil(edge) as usize;
    let rows = full_h.div_ceil(edge) as usize;
    let src = rgba.as_raw();
    let src_stride = (full_w as usize) * 4;
    let mut tiles = Vec::with_capacity(cols * rows);

    for r in 0..rows {
        let y0 = (r as u32) * edge;
        let th = (full_h - y0).min(edge);
        for c in 0..cols {
            let x0 = (c as u32) * edge;
            let tw = (full_w - x0).min(edge);
            let mut bgra = Vec::with_capacity((tw as usize) * (th as usize) * 4);
            for y in y0..(y0 + th) {
                let row_start = (y as usize) * src_stride + (x0 as usize) * 4;
                let row = &src[row_start..row_start + (tw as usize) * 4];
                for px in row.as_chunks::<4>().0 {
                    let mut p = *px;
                    swap_rgba_pa_to_bgra(&mut p);
                    bgra.extend_from_slice(&p);
                }
            }
            tiles.push(ImageStrip {
                compressed_bgra: ImageStrip::compress_bgra(&bgra),
                width: tw,
                height: th,
                offset_ratio: 0.0,
                span_ratio: 0.0,
            });
        }
    }

    ImageTileGrid {
        full_width: full_w,
        full_height: full_h,
        tile_edge: edge,
        cols,
        rows,
        tiles,
    }
}

/// 判断是否应为超长图启用分段切片渲染（单边超过 GPU `16384px` 上限且另一边在单纹理范围内、长宽比 >= 2:1）。
#[inline]
fn should_use_strip_tiling(width: u32, height: u32) -> bool {
    let longest = width.max(height);
    let short = width.min(height);
    longest > MAX_GPU_TEXTURE_EDGE
        && short > 0
        && short <= MAX_GPU_TEXTURE_EDGE
        && u64::from(longest) >= u64::from(short).saturating_mul(2)
}

/// 计算超长图总览纹理尺寸（最长边 `<= 16384px` 且总像素 `<= 4 MP` ≈ 16 MiB）：
/// 供远景缩放或缩放动画过渡期间零切片开销渲染，防止单帧触发几十片纹理上传撑爆 D3D11 驱动池。
#[inline]
fn fit_strip_overview_dimensions(width: u32, height: u32) -> (u32, u32) {
    const MAX_OVERVIEW_PIXELS: u64 = 4_000_000;
    let (fw, fh) = fit_dimensions(width, height, MAX_GPU_TEXTURE_EDGE);
    let pixels = u64::from(fw).saturating_mul(u64::from(fh));
    if pixels <= MAX_OVERVIEW_PIXELS {
        return (fw, fh);
    }
    let scale = (MAX_OVERVIEW_PIXELS as f64 / pixels as f64).sqrt();
    let new_w = ((f64::from(fw) * scale).floor() as u32).max(1);
    let new_h = ((f64::from(fh) * scale).floor() as u32).max(1);
    (new_w, new_h)
}

/// 计算超长图分段切片在 `MAX_STRIP_TOTAL_PIXELS` 像素预算内的目标尺寸（如 `800×128000` 保持 100% 原尺寸零降采样）。
#[inline]
fn fit_strip_dimensions(width: u32, height: u32) -> (u32, u32) {
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    if pixels <= MAX_STRIP_TOTAL_PIXELS {
        return (width.max(1), height.max(1));
    }
    let scale = (MAX_STRIP_TOTAL_PIXELS as f64 / pixels as f64).sqrt();
    let new_w = ((f64::from(width) * scale).floor() as u32).max(1);
    let new_h = ((f64::from(height) * scale).floor() as u32).max(1);
    (new_w, new_h)
}

/// 将 RGB8 图像沿长边逐段转为预乘 BGRA8 并即时快速压缩（全程复用单份单片临时缓冲，避免峰值翻倍）。
fn build_strips_from_rgb(rgb: &RgbImage, tile_edge: u32) -> ImageStrips {
    let (w, h) = (rgb.width().max(1), rgb.height().max(1));
    let step = tile_edge.max(1);
    let src = rgb.as_raw();
    let mut tiles = Vec::new();
    let mut scratch: Vec<u8> = Vec::new();

    if h >= w {
        let row_bytes = (w as usize).saturating_mul(3);
        let inv_h = 1.0_f32 / (h as f32);
        let mut y0 = 0u32;
        while y0 < h {
            let y1 = (y0.saturating_add(step)).min(h);
            let th = y1 - y0;
            let start = (y0 as usize).saturating_mul(row_bytes);
            let end = (y1 as usize).saturating_mul(row_bytes);
            let slice = &src[start..end];
            let bgra_len = (w as usize).saturating_mul(th as usize).saturating_mul(4);
            scratch.resize(bgra_len, 255u8);
            for (dst_px, src_px) in scratch
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(slice.as_chunks::<3>().0.iter())
            {
                dst_px[0] = src_px[2];
                dst_px[1] = src_px[1];
                dst_px[2] = src_px[0];
                dst_px[3] = 255;
            }
            tiles.push(ImageStrip {
                compressed_bgra: ImageStrip::compress_bgra(&scratch),
                width: w,
                height: th,
                offset_ratio: y0 as f32 * inv_h,
                span_ratio: th as f32 * inv_h,
            });
            y0 = y1;
        }
        ImageStrips {
            orientation: StripOrientation::Vertical,
            tiles,
        }
    } else {
        let inv_w = 1.0_f32 / (w as f32);
        let src_row_bytes = (w as usize).saturating_mul(3);
        let mut x0 = 0u32;
        while x0 < w {
            let x1 = (x0.saturating_add(step)).min(w);
            let tw = x1 - x0;
            let dst_row_bytes = (tw as usize).saturating_mul(4);
            let bgra_len = dst_row_bytes.saturating_mul(h as usize);
            scratch.resize(bgra_len, 255u8);
            let x_byte_off = (x0 as usize).saturating_mul(3);
            let x_byte_len = (tw as usize).saturating_mul(3);
            for y in 0..(h as usize) {
                let s_off = y.saturating_mul(src_row_bytes).saturating_add(x_byte_off);
                let d_off = y.saturating_mul(dst_row_bytes);
                let src_row = &src[s_off..s_off + x_byte_len];
                let dst_row = &mut scratch[d_off..d_off + dst_row_bytes];
                for (dst_px, src_px) in dst_row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(src_row.as_chunks::<3>().0.iter())
                {
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = 255;
                }
            }
            tiles.push(ImageStrip {
                compressed_bgra: ImageStrip::compress_bgra(&scratch),
                width: tw,
                height: h,
                offset_ratio: x0 as f32 * inv_w,
                span_ratio: tw as f32 * inv_w,
            });
            x0 = x1;
        }
        ImageStrips {
            orientation: StripOrientation::Horizontal,
            tiles,
        }
    }
}

/// 将 RGBA8 图像沿长边逐段转为预乘 BGRA8 并即时快速压缩（全程复用单份单片临时缓冲）。
fn build_strips_from_rgba(rgba: &RgbaImage, tile_edge: u32) -> ImageStrips {
    let (w, h) = (rgba.width().max(1), rgba.height().max(1));
    let step = tile_edge.max(1);
    let src = rgba.as_raw();
    let mut tiles = Vec::new();
    let mut scratch: Vec<u8> = Vec::new();

    if h >= w {
        let row_bytes = (w as usize).saturating_mul(4);
        let inv_h = 1.0_f32 / (h as f32);
        let mut y0 = 0u32;
        while y0 < h {
            let y1 = (y0.saturating_add(step)).min(h);
            let th = y1 - y0;
            let start = (y0 as usize).saturating_mul(row_bytes);
            let end = (y1 as usize).saturating_mul(row_bytes);
            scratch.clear();
            scratch.extend_from_slice(&src[start..end]);
            for pixel in scratch.as_chunks_mut::<4>().0 {
                if pixel[3] == 255 {
                    pixel.swap(0, 2);
                } else {
                    swap_rgba_pa_to_bgra(pixel);
                }
            }
            tiles.push(ImageStrip {
                compressed_bgra: ImageStrip::compress_bgra(&scratch),
                width: w,
                height: th,
                offset_ratio: y0 as f32 * inv_h,
                span_ratio: th as f32 * inv_h,
            });
            y0 = y1;
        }
        ImageStrips {
            orientation: StripOrientation::Vertical,
            tiles,
        }
    } else {
        let inv_w = 1.0_f32 / (w as f32);
        let src_row_bytes = (w as usize).saturating_mul(4);
        let mut x0 = 0u32;
        while x0 < w {
            let x1 = (x0.saturating_add(step)).min(w);
            let tw = x1 - x0;
            let dst_row_bytes = (tw as usize).saturating_mul(4);
            let buf_len = dst_row_bytes.saturating_mul(h as usize);
            scratch.resize(buf_len, 0u8);
            let x_byte_off = (x0 as usize).saturating_mul(4);
            for y in 0..(h as usize) {
                let s_off = y.saturating_mul(src_row_bytes).saturating_add(x_byte_off);
                let d_off = y.saturating_mul(dst_row_bytes);
                scratch[d_off..d_off + dst_row_bytes]
                    .copy_from_slice(&src[s_off..s_off + dst_row_bytes]);
            }
            for pixel in scratch.as_chunks_mut::<4>().0 {
                if pixel[3] == 255 {
                    pixel.swap(0, 2);
                } else {
                    swap_rgba_pa_to_bgra(pixel);
                }
            }
            tiles.push(ImageStrip {
                compressed_bgra: ImageStrip::compress_bgra(&scratch),
                width: tw,
                height: h,
                offset_ratio: x0 as f32 * inv_w,
                span_ratio: tw as f32 * inv_w,
            });
            x0 = x1;
        }
        ImageStrips {
            orientation: StripOrientation::Horizontal,
            tiles,
        }
    }
}

/// 计算等比缩放至最长边不超过 `max_edge` 且总像素不超过 `MAX_GPU_TEXTURE_PIXELS` 的显示目标尺寸。
#[inline]
fn fit_display_dimensions(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    let (fw, fh) = fit_dimensions(width, height, max_edge);
    let pixels = u64::from(fw).saturating_mul(u64::from(fh));
    if pixels <= MAX_GPU_TEXTURE_PIXELS {
        return (fw, fh);
    }
    let scale = (MAX_GPU_TEXTURE_PIXELS as f64 / pixels as f64).sqrt();
    let new_w = ((f64::from(fw) * scale).floor() as u32).max(1);
    let new_h = ((f64::from(fh) * scale).floor() as u32).max(1);
    (new_w, new_h)
}

/// 计算等比缩放至最长边不超过 `max_edge` 后的目标像素尺寸。
#[inline]
fn fit_dimensions(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    let limit = max_edge.max(1);
    let longest = width.max(height).max(1);
    if longest <= limit {
        return (width.max(1), height.max(1));
    }
    let scale = limit as f32 / longest as f32;
    let new_w = ((width as f32 * scale).round() as u32).max(1);
    let new_h = ((height as f32 * scale).round() as u32).max(1);
    (new_w, new_h)
}

/// 使用 `fast_image_resize` SIMD（AVX2 / SSE4.1 / NEON）高速缩放 RGB8 图像。
fn simd_resize_rgb(src: &RgbImage, new_w: u32, new_h: u32) -> RgbImage {
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FirFilter::Bilinear));
    if let Ok(src_view) = FirImageRef::new(src.width(), src.height(), src.as_raw(), PixelType::U8x3)
    {
        let mut dst = FirImage::new(new_w, new_h, PixelType::U8x3);
        let mut resizer = Resizer::new();
        if resizer.resize(&src_view, &mut dst, Some(&opts)).is_ok()
            && let Some(img) = RgbImage::from_raw(new_w, new_h, dst.into_vec())
        {
            return img;
        }
    }
    image::imageops::resize(src, new_w, new_h, image::imageops::FilterType::Triangle)
}

/// 使用 `fast_image_resize` SIMD（AVX2 / SSE4.1 / NEON）高速缩放 RGBA8 / BGRA8 图像。
/// 含透明通道直通 RGBA8 的无黑边 SIMD 缩放：先预乘 Alpha 再缩放并解预乘，避免半透明羽化边缘发黑。
fn simd_resize_rgba(src: &RgbaImage, new_w: u32, new_h: u32) -> RgbaImage {
    let fallback =
        || image::imageops::resize(src, new_w, new_h, image::imageops::FilterType::Triangle);
    let Ok(src_view) = FirImageRef::new(src.width(), src.height(), src.as_raw(), PixelType::U8x4)
    else {
        return fallback();
    };
    let mut premul_src = FirImage::new(src.width(), src.height(), PixelType::U8x4);
    let mul_div = MulDiv::default();
    if mul_div.multiply_alpha(&src_view, &mut premul_src).is_err() {
        return fallback();
    }
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FirFilter::Bilinear));
    let mut dst = FirImage::new(new_w, new_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    if resizer.resize(&premul_src, &mut dst, Some(&opts)).is_err() {
        return fallback();
    }
    if mul_div.divide_alpha_inplace(&mut dst).is_err() {
        return fallback();
    }
    RgbaImage::from_raw(new_w, new_h, dst.into_vec()).unwrap_or_else(fallback)
}

/// 直接对原始 4 通道字节切片执行 SIMD 缩放，避免缩放前先整帧拷贝源缓冲区。
fn simd_resize_u8x4_slice(
    width: u32,
    height: u32,
    bytes: &[u8],
    new_w: u32,
    new_h: u32,
) -> Option<RgbaImage> {
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FirFilter::Bilinear));
    let src_view = FirImageRef::new(width, height, bytes, PixelType::U8x4).ok()?;
    let mut dst = FirImage::new(new_w, new_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    resizer.resize(&src_view, &mut dst, Some(&opts)).ok()?;
    RgbaImage::from_raw(new_w, new_h, dst.into_vec())
}

/// 将 RGBA8 图像等比缩略至最长边不超过 `max_edge` 像素，并构建 GPUI `RenderImage`。
#[must_use]
pub fn build_thumbnail_render_image(rgba: &RgbaImage, max_edge: u32) -> Arc<RenderImage> {
    let target_edge = max_edge.max(1);
    let (w, h) = (rgba.width(), rgba.height());
    if w.max(h) <= target_edge {
        return build_render_image_owned(rgba.clone());
    }
    let (new_w, new_h) = fit_dimensions(w, h, target_edge);
    let resized = simd_resize_rgba(rgba, new_w, new_h);
    build_render_image_owned(resized)
}

/// 直接从预乘 BGRA8 `RenderImage` 等比缩略，零额外 RGBA 往返转换、零源缓冲拷贝。
#[must_use]
pub fn thumbnail_from_render_image(
    src: &RenderImage,
    width: u32,
    height: u32,
    max_edge: u32,
) -> Arc<RenderImage> {
    let Some(bytes) = src.as_bytes(0) else {
        return build_render_image_owned(RgbaImage::new(1, 1));
    };
    let target_edge = max_edge.max(1);
    if width.max(height) <= target_edge {
        let Some(bgra) = RgbaImage::from_raw(width, height, bytes.to_vec()) else {
            return build_render_image_owned(RgbaImage::new(1, 1));
        };
        return Arc::new(RenderImage::new(smallvec![Frame::new(bgra)]));
    }
    let (new_w, new_h) = fit_dimensions(width, height, target_edge);
    let Some(resized) = simd_resize_u8x4_slice(width, height, bytes, new_w, new_h) else {
        return build_render_image_owned(RgbaImage::new(1, 1));
    };
    Arc::new(RenderImage::new(smallvec![Frame::new(resized)]))
}

/// 解码并直接生成轻量缩略图 `RenderImage`，避免为缩略图常驻整张原图缓冲区。
pub fn decode_thumbnail_file(path: &Path, max_edge: u32) -> Result<Arc<RenderImage>, DecodeError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "gif" || ext == "webp" {
        let raw_bytes = read_file_bounded(path, STREAM_READ_FILE_THRESHOLD_BYTES, "图片")?;
        let guessed = image::guess_format(&raw_bytes).ok();
        let (decoded, icc_profile) = decode_dynamic_from_bytes(&raw_bytes, guessed, &ext)?;
        let orientation = if matches!(
            guessed,
            Some(ImageFormat::WebP | ImageFormat::Jpeg | ImageFormat::Tiff | ImageFormat::Png)
        ) {
            read_exif_orientation_bytes(&raw_bytes).unwrap_or(1)
        } else {
            1
        };
        let mut rgba = apply_exif_orientation_rgba(decoded.into_rgba8(), orientation);
        if let Some(icc) = icc_profile
            .as_deref()
            .and_then(RgbIccTransform::from_icc_bytes)
        {
            icc.apply_rgba_inplace(rgba.as_mut());
        }
        return Ok(build_thumbnail_render_image(&rgba, max_edge));
    }
    let decoded = decode_file_with_limit(path, Some(max_edge.max(1)))?;
    Ok(decoded.render_image)
}

/// 不透明 RGB8 图像单次直转预乘 BGRA8（alpha 恒为 255，跳过预乘除法与中间 RGBA8 分配）。
fn build_render_image_from_rgb(rgb: &RgbImage) -> Arc<RenderImage> {
    let (width, height) = (rgb.width(), rgb.height());
    let src = rgb.as_raw();
    let mut bgra = vec![
        255u8;
        (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4)
    ];
    for (dst_px, src_px) in bgra
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<3>().0.iter())
    {
        dst_px[0] = src_px[2];
        dst_px[1] = src_px[1];
        dst_px[2] = src_px[0];
    }
    let img = RgbaImage::from_raw(width, height, bgra)
        .unwrap_or_else(|| RgbaImage::new(width.max(1), height.max(1)));
    Arc::new(RenderImage::new(smallvec![Frame::new(img)]))
}

/// 原地将 RGBA8 转换为 GPUI `RenderImage` 所需的预乘 BGRA8 格式（不透明像素走无除法快路径）。
fn build_render_image_owned(mut rgba: RgbaImage) -> Arc<RenderImage> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        if pixel[3] == 255 {
            pixel.swap(0, 2);
        } else {
            swap_rgba_pa_to_bgra(pixel);
        }
    }
    let frame = Frame::new(rgba);
    Arc::new(RenderImage::new(smallvec![frame]))
}

fn flip_render_image(
    src: &RenderImage,
    width: u32,
    height: u32,
    horizontal: bool,
) -> Arc<RenderImage> {
    let Some(bytes) = src.as_bytes(0) else {
        return build_render_image_owned(RgbaImage::new(1, 1));
    };
    let Some(bgra) = RgbaImage::from_raw(width, height, bytes.to_vec()) else {
        return build_render_image_owned(RgbaImage::new(1, 1));
    };
    let flipped = if horizontal {
        image::imageops::flip_horizontal(&bgra)
    } else {
        image::imageops::flip_vertical(&bgra)
    };
    Arc::new(RenderImage::new(smallvec![Frame::new(flipped)]))
}

fn rotate_render_image(
    src: &RenderImage,
    width: u32,
    height: u32,
    direction: Rotation,
) -> (Arc<RenderImage>, u32, u32) {
    let Some(bytes) = src.as_bytes(0) else {
        return (build_render_image_owned(RgbaImage::new(1, 1)), 1, 1);
    };
    let Some(bgra) = RgbaImage::from_raw(width, height, bytes.to_vec()) else {
        return (build_render_image_owned(RgbaImage::new(1, 1)), 1, 1);
    };
    let rotated = match direction {
        Rotation::Cw90 => image::imageops::rotate90(&bgra),
        Rotation::Ccw90 => image::imageops::rotate270(&bgra),
    };
    let (next_w, next_h) = (rotated.width(), rotated.height());
    (
        Arc::new(RenderImage::new(smallvec![Frame::new(rotated)])),
        next_w,
        next_h,
    )
}

fn bgra_pa_to_rgba(src: &RenderImage, width: u32, height: u32) -> RgbaImage {
    let Some(bytes) = src.as_bytes(0) else {
        return RgbaImage::new(width.max(1), height.max(1));
    };
    let mut out = bytes.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        let b = px[0];
        let g = px[1];
        let r = px[2];
        let a = px[3];
        if a == 255 {
            px[0] = r;
            px[1] = g;
            px[2] = b;
        } else if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else {
            let af = f32::from(a) / 255.0;
            px[0] = (f32::from(r) / af).round().clamp(0.0, 255.0) as u8;
            px[1] = (f32::from(g) / af).round().clamp(0.0, 255.0) as u8;
            px[2] = (f32::from(b) / af).round().clamp(0.0, 255.0) as u8;
        }
    }
    RgbaImage::from_raw(width, height, out).unwrap_or_else(|| RgbaImage::new(width, height))
}

fn read_exif_orientation_bytes(raw_bytes: &[u8]) -> Option<u16> {
    let mut reader = Cursor::new(raw_bytes);
    let exif = Reader::new().read_from_container(&mut reader).ok()?;
    let field = exif.get_field(Tag::Orientation, In::PRIMARY)?;
    field.value.get_uint(0).map(|v| v as u16)
}

fn apply_exif_orientation_rgb(img: RgbImage, orientation: u16) -> RgbImage {
    match orientation {
        2 => image::imageops::flip_horizontal(&img),
        3 => image::imageops::rotate180(&img),
        4 => image::imageops::flip_vertical(&img),
        5 => image::imageops::flip_horizontal(&image::imageops::rotate90(&img)),
        6 => image::imageops::rotate90(&img),
        7 => image::imageops::flip_horizontal(&image::imageops::rotate270(&img)),
        8 => image::imageops::rotate270(&img),
        _ => img,
    }
}

fn apply_exif_orientation_rgba(img: RgbaImage, orientation: u16) -> RgbaImage {
    match orientation {
        2 => image::imageops::flip_horizontal(&img),
        3 => image::imageops::rotate180(&img),
        4 => image::imageops::flip_vertical(&img),
        5 => image::imageops::flip_horizontal(&image::imageops::rotate90(&img)),
        6 => image::imageops::rotate90(&img),
        7 => image::imageops::flip_horizontal(&image::imageops::rotate270(&img)),
        8 => image::imageops::rotate270(&img),
        _ => img,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_swaps_dimensions() {
        let rgba = RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255]));
        let img = DecodedImage::from_rgba(rgba, "PNG".to_owned());
        let cw = img.rotated(Rotation::Cw90);
        assert_eq!((cw.width, cw.height), (2, 4));
        let ccw = img.rotated(Rotation::Ccw90);
        assert_eq!((ccw.width, ccw.height), (2, 4));
    }

    #[test]
    fn flip_horizontal_and_vertical_move_corner_pixels() {
        let mut rgba = RgbaImage::from_pixel(4, 2, image::Rgba([0, 0, 0, 255]));
        rgba.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        let img = DecodedImage::from_rgba(rgba, "PNG".to_owned());

        let fh = img.flipped(true);
        assert_eq!((fh.width, fh.height), (4, 2));
        let fh_rgba = fh.to_rgba_image();
        assert_eq!(*fh_rgba.get_pixel(3, 0), image::Rgba([255, 0, 0, 255]));

        let fv = img.flipped(false);
        assert_eq!((fv.width, fv.height), (4, 2));
        let fv_rgba = fv.to_rgba_image();
        assert_eq!(*fv_rgba.get_pixel(0, 1), image::Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn rotate_ccw_and_cw_move_corner_pixels() {
        let mut rgba = RgbaImage::from_pixel(4, 2, image::Rgba([0, 0, 0, 255]));
        rgba.put_pixel(0, 0, image::Rgba([255, 0, 0, 255])); // top-left red
        let img = DecodedImage::from_rgba(rgba, "PNG".to_owned());

        let ccw = img.rotated(Rotation::Ccw90);
        assert_eq!((ccw.width, ccw.height), (2, 4));
        // top-left moves to bottom-left on CCW 90°
        assert_eq!(
            *ccw.to_rgba_image().get_pixel(0, 3),
            image::Rgba([255, 0, 0, 255])
        );

        let cw = img.rotated(Rotation::Cw90);
        assert_eq!((cw.width, cw.height), (2, 4));
        // top-left moves to top-right on CW 90°
        assert_eq!(
            *cw.to_rgba_image().get_pixel(1, 0),
            image::Rgba([255, 0, 0, 255])
        );
    }

    #[test]
    fn normalizes_animation_delays_per_browser_convention() {
        assert_eq!(normalize_frame_delay(0), Duration::from_millis(100));
        assert_eq!(normalize_frame_delay(10), Duration::from_millis(100));
        assert_eq!(normalize_frame_delay(50), Duration::from_millis(50));
        assert_eq!(normalize_frame_delay(20_000), Duration::from_millis(10_000));
    }

    #[test]
    fn decodes_animated_gif_with_multiple_frames() {
        use image::Delay;
        use image::codecs::gif::GifEncoder;

        let mut buf = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut buf);
            let f1 = Frame::from_parts(
                RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])),
                0,
                0,
                Delay::from_numer_denom_ms(80, 1),
            );
            let f2 = Frame::from_parts(
                RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 255])),
                0,
                0,
                Delay::from_numer_denom_ms(120, 1),
            );
            enc.encode_frame(f1).expect("encode frame 1");
            enc.encode_frame(f2).expect("encode frame 2");
        }
        let decoded = try_decode_gif_animation(&buf).expect("should decode animated gif");
        assert!(decoded.is_animated());
        assert_eq!(decoded.frame_count(), 2);
        let rot = decoded.rotated(Rotation::Cw90);
        assert!(rot.is_animated());
        assert_eq!(rot.frame_count(), 2);
    }

    #[cfg(feature = "svg")]
    #[test]
    fn decodes_svg_bytes_with_text_when_feature_enabled() {
        let dir = std::env::temp_dir().join(format!("viewrs-svg-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let svg_path = dir.join("sample.svg");
        fs::write(
            &svg_path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="32"><rect width="80" height="32" fill="#ffffff"/><text x="8" y="22" font-size="14" fill="#000000">ViewRS</text></svg>"##,
        )
        .expect("write svg");
        let img = decode_file(&svg_path).expect("decode svg");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((img.width, img.height), (80, 32));
        assert_eq!(img.format_label, "SVG");
    }

    #[cfg(feature = "jxl")]
    #[test]
    fn misnamed_jxl_falls_back_to_raster_decoder() {
        let dir = std::env::temp_dir().join(format!("viewrs-jxl-fb-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let fake_jxl = dir.join("fake.jxl");
        let png = RgbaImage::from_pixel(12, 8, image::Rgba([20, 120, 220, 255]));
        png.save_with_format(&fake_jxl, ImageFormat::Png)
            .expect("write png with .jxl ext");
        let img = decode_file(&fake_jxl).expect("fallback decode misnamed jxl");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((img.width, img.height), (12, 8));
        assert_eq!(img.format_label, "PNG");
    }

    #[test]
    fn simd_rgb_resize_and_direct_bgra_preserve_color_and_dimensions() {
        let rgb = RgbImage::from_pixel(64, 32, image::Rgb([220, 100, 30]));
        let resized = simd_resize_rgb(&rgb, 16, 8);
        assert_eq!((resized.width(), resized.height()), (16, 8));
        let render = build_render_image_from_rgb(&resized);
        let bytes = render.as_bytes(0).expect("bgra frame bytes");
        assert_eq!(bytes.len(), 16 * 8 * 4);
        // BGRA order: [B, G, R, A=255]
        assert_eq!(&bytes[0..4], &[30, 100, 220, 255]);

        let rotated = apply_exif_orientation_rgb(resized, 6);
        assert_eq!((rotated.width(), rotated.height()), (8, 16));
    }

    #[test]
    fn decodes_ico_with_embedded_rgb_png() {
        let rgb = RgbImage::from_pixel(32, 32, image::Rgb([40, 140, 230]));
        let mut png_bytes = Vec::new();
        DynamicImage::ImageRgb8(rgb)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .expect("encode rgb png");

        // 构造标准 ICONDIR (6B) + ICONDIRENTRY (16B) + 内嵌 RGB PNG
        let mut ico = Vec::with_capacity(22 + png_bytes.len());
        ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
        ico.extend_from_slice(&1u16.to_le_bytes()); // count = 1
        ico.push(32); // width
        ico.push(32); // height
        ico.push(0); // color count
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&24u16.to_le_bytes()); // bit count
        ico.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes()); // bytes in res
        ico.extend_from_slice(&22u32.to_le_bytes()); // offset
        ico.extend_from_slice(&png_bytes);

        let dir = std::env::temp_dir().join(format!("viewrs-ico-rgb-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("rgb.ico");
        fs::write(&path, &ico).expect("write ico");
        let img = decode_file(&path).expect("decode ico with embedded rgb png");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((img.orig_width, img.orig_height), (32, 32));
        assert_eq!(img.format_label, "ICO");
    }

    #[test]
    fn decodes_raw_via_largest_embedded_jpeg_preview_with_orientation() {
        // 合成 CR2：TIFF 头（IFD0 含 Orientation=6）+ 小缩略图 + 大预览图。
        let thumb = RgbImage::from_pixel(160, 120, image::Rgb([200, 40, 20]));
        let mut thumb_jpeg = Vec::new();
        DynamicImage::ImageRgb8(thumb)
            .write_to(&mut Cursor::new(&mut thumb_jpeg), ImageFormat::Jpeg)
            .expect("encode thumb jpeg");
        let preview = RgbImage::from_pixel(640, 480, image::Rgb([20, 120, 220]));
        let mut preview_jpeg = Vec::new();
        DynamicImage::ImageRgb8(preview)
            .write_to(&mut Cursor::new(&mut preview_jpeg), ImageFormat::Jpeg)
            .expect("encode preview jpeg");

        let mut raw = Vec::new();
        raw.extend_from_slice(b"II*\0");
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(&1u16.to_le_bytes());
        raw.extend_from_slice(&0x0112u16.to_le_bytes());
        raw.extend_from_slice(&3u16.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&6u16.to_le_bytes());
        raw.extend_from_slice(&[0, 0]);
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&[0xaa; 2048]);
        raw.extend_from_slice(&thumb_jpeg);
        raw.extend_from_slice(&[0xbb; 8192]);
        raw.extend_from_slice(&preview_jpeg);

        let dir = std::env::temp_dir().join(format!("viewrs-raw-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("sample.CR2");
        fs::write(&path, &raw).expect("write synthetic cr2");
        let img = decode_file_full(&path).expect("decode raw preview");
        let thumb_img = decode_thumbnail_file(&path, 160).expect("raw thumbnail");
        let _ = fs::remove_dir_all(&dir);

        // 选中 640x480 大预览而非 160x120 缩略图，Orientation=6 旋转为竖幅。
        assert_eq!(img.format_label, "CR2");
        assert_eq!((img.orig_width, img.orig_height), (480, 640));
        assert_eq!((img.width, img.height), (480, 640));
        assert!(thumb_img.as_bytes(0).is_some_and(|b| !b.is_empty()));
    }

    #[test]
    fn raw_without_embedded_preview_reports_clear_error() {
        let dir = std::env::temp_dir().join(format!("viewrs-raw-empty-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("empty.nef");
        fs::write(&path, [0xaa; 4096]).expect("write empty nef");
        let err = decode_file(&path).expect_err("no preview should error");
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("内嵌 JPEG 预览图"), "{err}");
    }

    #[test]
    fn decodes_headerless_tga_by_extension() {
        let dir = std::env::temp_dir().join(format!("viewrs-tga-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("sample.tga");
        let rgba = RgbaImage::from_pixel(16, 12, image::Rgba([200, 80, 40, 255]));
        rgba.save_with_format(&path, ImageFormat::Tga)
            .expect("write tga");
        let img = decode_file(&path).expect("decode headerless tga");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((img.orig_width, img.orig_height), (16, 12));
        assert_eq!(img.format_label, "TGA");
    }

    #[test]
    fn dct_scaled_jpeg_preserves_orig_dimensions() {
        let rgb = RgbImage::from_pixel(640, 480, image::Rgb([30, 120, 210]));
        let mut buf = Vec::new();
        DynamicImage::ImageRgb8(rgb)
            .write_to(&mut Cursor::new(&mut buf), ImageFormat::Jpeg)
            .expect("encode jpeg");
        let (scaled, orig_w, orig_h) =
            try_decode_huge_jpeg_scaled(&buf, 160, true).expect("dct scaled decode");
        assert_eq!((orig_w, orig_h), (640, 480));
        assert!(scaled.width() < 640 && scaled.height() < 480);
    }

    #[test]
    fn streams_uncompressed_tiff_with_area_downsampling() {
        let dir = std::env::temp_dir().join(format!("viewrs-tiff-stream-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("scroll.tif");

        let mut src = RgbImage::new(64, 16);
        for (x, y, px) in src.enumerate_pixels_mut() {
            *px = if x < 32 {
                image::Rgb([200, 40, 20])
            } else {
                image::Rgb([20, 120, 220])
            };
            let _ = y;
        }
        src.save_with_format(&path, ImageFormat::Tiff)
            .expect("write uncompressed tiff");

        let (scaled, orig_w, orig_h, orient, disk_source) =
            try_decode_huge_uncompressed_tiff(&path, 16, true).expect("stream tiff");

        assert_eq!((orig_w, orig_h, orient), (64, 16, 1));
        assert_eq!((scaled.width(), scaled.height()), (16, 4));
        // 左半幅保持红色调，右半幅保持蓝色调
        assert!(scaled.get_pixel(2, 2)[0] > 180);
        assert!(scaled.get_pixel(13, 2)[2] > 200);

        // 验证磁盘随机寻址高清视口渲染（含顺时针 90° 旋转与水平翻转）
        let mut decoded = finalize_scaled_rgb(scaled, orig_w, orig_h, 16, orient, "TIF".to_owned());
        decoded.disk_tiff = Some(Arc::new(disk_source));

        let left_tile = render_sharp_viewport_bgra(&decoded, (0.0, 0.0, 0.5, 1.0), 32, 16)
            .expect("disk tiff left viewport should render");
        let left_rgba = bgra_pa_to_rgba(&left_tile, 32, 16);
        assert!(left_rgba.get_pixel(8, 8)[0] > 180);
        assert!(left_rgba.get_pixel(8, 8)[2] < 40);

        let flipped = decoded.flipped(true);
        let flipped_left = render_sharp_viewport_bgra(&flipped, (0.0, 0.0, 0.5, 1.0), 32, 16)
            .expect("flipped disk tiff left viewport should render");
        let flipped_rgba = bgra_pa_to_rgba(&flipped_left, 32, 16);
        // 水平翻转后左半幅变为原右半幅（蓝色）
        assert!(flipped_rgba.get_pixel(8, 8)[2] > 200);

        let rotated = decoded.rotated(Rotation::Cw90);
        let rot_top = render_sharp_viewport_bgra(&rotated, (0.0, 0.0, 1.0, 0.5), 16, 32)
            .expect("rotated disk tiff top viewport should render");
        let rot_rgba = bgra_pa_to_rgba(&rot_top, 16, 32);
        // 顺时针旋转 90° 后原左半幅（红色）移至上半幅
        assert!(rot_rgba.get_pixel(8, 8)[0] > 180);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fit_display_dimensions_caps_square_giants_without_hurting_scrolls() {
        // 4K / 8K (33.2 MP) 相机照片不受影响
        assert_eq!(
            fit_display_dimensions(7680, 4320, MAX_GPU_TEXTURE_EDGE),
            (7680, 4320)
        );
        // 超长卷轴《清明上河图》保持满 16384px 宽度（10.1 MP <= 36 MP）
        let (sw, sh) = fit_display_dimensions(132_778, 5_000, MAX_GPU_TEXTURE_EDGE);
        assert_eq!(sw, MAX_GPU_TEXTURE_EDGE);
        assert!((615..=620).contains(&sh));
        // 方形 17 亿像素《水经注图》按 36 MP 封顶（而非 16384×14512 = 238 MP）
        let (gw, gh) = fit_display_dimensions(43_890, 38_875, MAX_GPU_TEXTURE_EDGE);
        assert!(u64::from(gw) * u64::from(gh) <= MAX_GPU_TEXTURE_PIXELS);
        assert!((6000..=6500).contains(&gw));
        assert!((5400..=5900).contains(&gh));
    }

    #[test]
    fn cmyk32_pixel_to_rgb_matches_non_inverted_cmyk() {
        assert_eq!(cmyk32_pixel_to_rgb(0, 0, 0, 0), (255, 255, 255));
        assert_eq!(cmyk32_pixel_to_rgb(0, 0, 0, 255), (0, 0, 0));
        assert_eq!(cmyk32_pixel_to_rgb(255, 0, 0, 0), (0, 255, 255));
        assert_eq!(cmyk32_pixel_to_rgb(0, 255, 0, 0), (255, 0, 255));
        assert_eq!(cmyk32_pixel_to_rgb(0, 0, 255, 0), (255, 255, 0));
    }

    #[cfg(feature = "svg")]
    #[test]
    fn svg_text_detection_avoids_loading_fonts_for_pure_shapes() {
        assert!(!svg_needs_system_fonts(
            b"<svg xmlns='http://www.w3.org/2000/svg'><rect width='10' height='10'/></svg>"
        ));
        assert!(svg_needs_system_fonts(
            b"<svg xmlns='http://www.w3.org/2000/svg'><TEXT>hi</TEXT></svg>"
        ));
        assert!(svg_needs_system_fonts(&[0x1f, 0x8b, 0x08, 0x00]));
    }

    #[test]
    fn strip_tiling_preserves_native_resolution_for_ultra_long_images() {
        assert!(should_use_strip_tiling(800, 64_000));
        assert!(should_use_strip_tiling(800, 128_000));
        assert!(should_use_strip_tiling(3_000, 24_000));
        assert!(should_use_strip_tiling(24_000, 3_000));
        // 方形巨图与常规照片不触发一维分段切片
        assert!(!should_use_strip_tiling(43_890, 38_875));
        assert!(!should_use_strip_tiling(7_680, 4_320));
        // `800×64000` (51.2 MP) 与 `800×128000` (102.4 MP) 均保持 100% 原始尺寸零降采样
        assert_eq!(fit_strip_dimensions(800, 64_000), (800, 64_000));
        assert_eq!(fit_strip_dimensions(800, 128_000), (800, 128_000));
    }

    #[test]
    fn strip_tiling_slices_and_rotates_seamlessly() {
        let mut img = RgbImage::new(4, 10);
        // 顶部条纹涂红，底部条纹涂蓝，验证切片与 90° 旋转后的顺序与方向完全一致
        for y in 0..4 {
            for x in 0..4 {
                img.put_pixel(x, y, image::Rgb([255, 0, 0]));
            }
        }
        for y in 8..10 {
            for x in 0..4 {
                img.put_pixel(x, y, image::Rgb([0, 0, 255]));
            }
        }
        let strips = build_strips_from_rgb(&img, 4);
        assert_eq!(strips.orientation, StripOrientation::Vertical);
        assert_eq!(strips.tiles.len(), 3);
        let total_span: f32 = strips.tiles.iter().map(|t| t.span_ratio).sum();
        assert!((total_span - 1.0).abs() < 1e-4);

        let cw = strips.rotated(Rotation::Cw90);
        assert_eq!(cw.orientation, StripOrientation::Horizontal);
        assert_eq!(cw.tiles.len(), 3);
        // 顺时针 90° 后原底部（蓝）位于最左侧，原顶部（红）位于最右侧
        let left_live = cw.tiles[0].materialize();
        let right_live = cw.tiles[2].materialize();
        let left_rgba = bgra_pa_to_rgba(&left_live, cw.tiles[0].width, cw.tiles[0].height);
        let right_rgba = bgra_pa_to_rgba(&right_live, cw.tiles[2].width, cw.tiles[2].height);
        assert_eq!(*left_rgba.get_pixel(0, 0), image::Rgba([0, 0, 255, 255]));
        assert_eq!(*right_rgba.get_pixel(0, 0), image::Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn sharp_viewport_catmull_rom_renders_single_and_stripped_images() {
        let mut rgba = RgbaImage::from_pixel(16, 16, image::Rgba([255, 255, 255, 255]));
        for y in 4..12 {
            rgba.put_pixel(8, y, image::Rgba([15, 23, 42, 255]));
        }
        let img = DecodedImage::from_rgba(rgba, "PNG".to_owned());
        let sharp = render_sharp_viewport_bgra(&img, (0.25, 0.25, 0.75, 0.75), 32, 32)
            .expect("single-texture CatmullRom viewport should succeed");
        let sharp_rgba = bgra_pa_to_rgba(&sharp, 32, 32);
        let min_luma = sharp_rgba.pixels().map(|p| p[0]).min().unwrap_or(255);
        assert!(min_luma <= 20, "expected crisp dark stroke, got {min_luma}");

        let mut tall = RgbImage::from_pixel(8, 20, image::Rgb([255, 255, 255]));
        for x in 0..8 {
            tall.put_pixel(x, 10, image::Rgb([15, 23, 42]));
        }
        let strips = build_strips_from_rgb(&tall, 8);
        let stripped = DecodedImage {
            render_image: img.render_image.clone(),
            width: 8,
            height: 20,
            orig_width: 8,
            orig_height: 20,
            is_proxy: false,
            format_label: "PNG".to_owned(),
            animation: None,
            strips: Some(Arc::new(strips)),
            tile_grid: None,
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        };
        let sharp_strip = render_sharp_viewport_bgra(&stripped, (0.0, 0.25, 1.0, 0.75), 24, 30)
            .expect("stripped CatmullRom viewport should succeed");
        let strip_rgba = bgra_pa_to_rgba(&sharp_strip, 24, 30);
        let strip_min = strip_rgba.pixels().map(|p| p[0]).min().unwrap_or(255);
        assert!(
            strip_min <= 20,
            "expected crisp stripped stroke, got {strip_min}"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_wic_decodes_in_memory_image_stream() {
        let dir = std::env::temp_dir().join(format!("viewrs_wic_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("sample.avif");
        let img = RgbaImage::from_pixel(32, 24, image::Rgba([40, 120, 220, 255]));
        img.save_with_format(&path, ImageFormat::Png).unwrap();
        let decoded = decode_avif_windows_wic(&path, Some(DISPLAY_PROXY_MAX_EDGE))
            .expect("WIC BitmapDecoder should decode valid image stream");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!((decoded.width, decoded.height), (32, 24));
        assert_eq!(decoded.format_label, "AVIF");
        let out = decoded.to_rgba_image();
        let px = out.get_pixel(8, 8);
        assert!((i16::from(px[0]) - 40).abs() <= 2);
        assert!((i16::from(px[1]) - 120).abs() <= 2);
        assert!((i16::from(px[2]) - 220).abs() <= 2);
    }

    #[test]
    fn read_file_bounded_enforces_byte_limit() {
        let dir =
            std::env::temp_dir().join(format!("viewrs_bounded_read_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("payload.bin");
        fs::write(&path, [0x5au8; 16]).expect("write test payload");

        let ok = read_file_bounded(&path, 16, "测试").expect("exact limit should succeed");
        assert_eq!(ok.len(), 16);

        let err = read_file_bounded(&path, 15, "测试");
        assert!(err.is_err(), "file larger than max_bytes must be rejected");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn from_rgba_with_proxy_respects_limit_and_pixel_budget() {
        let img = RgbaImage::from_pixel(64, 32, image::Rgba([20, 80, 160, 255]));

        let proxied = DecodedImage::from_rgba_with_proxy(img.clone(), "PNG".to_owned(), 32);
        assert_eq!((proxied.width, proxied.height), (32, 16));
        assert_eq!((proxied.orig_width, proxied.orig_height), (64, 32));
        assert!(proxied.is_proxy);

        let full = DecodedImage::from_rgba_with_proxy(img, "PNG".to_owned(), MAX_GPU_TEXTURE_EDGE);
        assert_eq!((full.width, full.height), (64, 32));
        assert!(!full.is_proxy);

        let (cw, ch) = fit_display_dimensions(100_000, 100_000, MAX_GPU_TEXTURE_EDGE);
        assert!(cw <= MAX_GPU_TEXTURE_EDGE && ch <= MAX_GPU_TEXTURE_EDGE);
        assert!(u64::from(cw) * u64::from(ch) <= MAX_GPU_TEXTURE_PIXELS);
    }

    #[cfg(feature = "svg")]
    #[test]
    fn decode_svg_clamps_huge_canvas_even_without_proxy_limit() {
        let dir =
            std::env::temp_dir().join(format!("viewrs_svg_clamp_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("huge.svg");
        fs::write(
            &path,
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000"/>"#,
        )
        .expect("write huge svg");

        let decoded = decode_svg(&path, None).expect("huge svg should clamp instead of OOM");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(
            (decoded.orig_width, decoded.orig_height),
            (100_000, 100_000)
        );
        assert!(decoded.width <= MAX_GPU_TEXTURE_EDGE);
        assert!(decoded.height <= MAX_GPU_TEXTURE_EDGE);
        assert!(u64::from(decoded.width) * u64::from(decoded.height) <= MAX_GPU_TEXTURE_PIXELS);
        assert!(!decoded.is_proxy);
        assert!(decoded.has_hi_res_viewport_source());
    }

    #[cfg(feature = "svg")]
    #[test]
    fn svg_viewport_rerasterizes_crisp_at_high_zoom_and_rotation() {
        let dir = std::env::temp_dir().join(format!("viewrs_svg_vec_vp_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("split.svg");
        fs::write(
            &path,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect x="0" y="0" width="8" height="16" fill="#dc2626"/><rect x="8" y="0" width="8" height="16" fill="#2563eb"/></svg>"##,
        )
        .expect("write split svg");

        let decoded = decode_svg(&path, Some(DISPLAY_PROXY_MAX_EDGE)).expect("decode split svg");
        let _ = fs::remove_dir_all(&dir);

        // 800% 放大查看边界区域：矢量重绘应保持 1px 锐利跳变，无位图模糊过渡。
        let tile = render_sharp_viewport_bgra(&decoded, (0.25, 0.25, 0.75, 0.75), 64, 64)
            .expect("svg vector viewport should render");
        let rgba = bgra_pa_to_rgba(&tile, 64, 64);
        assert!(rgba.get_pixel(16, 32)[0] > 200);
        assert!(rgba.get_pixel(48, 32)[2] > 200);

        let rotated = decoded.rotated(Rotation::Cw90);
        let rot_tile = render_sharp_viewport_bgra(&rotated, (0.0, 0.0, 1.0, 0.5), 64, 32)
            .expect("rotated svg vector viewport should render");
        let rot_rgba = bgra_pa_to_rgba(&rot_tile, 64, 32);
        // 顺时针旋转 90° 后原左半红区移至上半幅。
        assert!(rot_rgba.get_pixel(32, 16)[0] > 200);
    }

    #[test]
    fn tile_grid_renders_sharp_viewport_and_rotates_seamlessly() {
        // 构造 4 象限不同颜色的 160×120 图像，按 64px 切为 3×2 瓦片网格，跨瓦片边界裁剪验证无缝拼贴。
        let mut rgb = RgbImage::new(160, 120);
        for (x, y, px) in rgb.enumerate_pixels_mut() {
            *px = match (x >= 80, y >= 60) {
                (false, false) => image::Rgb([220, 30, 30]), // 左上红
                (true, false) => image::Rgb([30, 200, 50]),  // 右上绿
                (false, true) => image::Rgb([30, 80, 220]),  // 左下蓝
                (true, true) => image::Rgb([230, 210, 30]),  // 右下黄
            };
        }
        let grid = build_tile_grid_from_rgb(&rgb, 64);
        assert_eq!((grid.cols, grid.rows), (3, 2));

        let overview = DecodedImage::from_rgba(
            RgbaImage::from_pixel(16, 12, image::Rgba([0, 0, 0, 255])),
            "PNG".to_owned(),
        );
        let tiled = DecodedImage {
            render_image: overview.render_image.clone(),
            width: 16,
            height: 12,
            orig_width: 160,
            orig_height: 120,
            is_proxy: false,
            format_label: "PNG".to_owned(),
            animation: None,
            strips: None,
            tile_grid: Some(Arc::new(grid)),
            disk_tiff: None,
            #[cfg(feature = "svg")]
            svg_source: None,
        };
        assert!(tiled.has_hi_res_viewport_source());

        // 跨中心 4 象限裁切（同时跨越瓦片边界 x=64, y=64）
        let center = render_sharp_viewport_bgra(&tiled, (0.25, 0.25, 0.75, 0.75), 80, 60)
            .expect("tile grid center viewport should render");
        let rgba = bgra_pa_to_rgba(&center, 80, 60);
        assert!(rgba.get_pixel(10, 10)[0] > 200); // 左上红
        assert!(rgba.get_pixel(70, 10)[1] > 180); // 右上绿
        assert!(rgba.get_pixel(10, 50)[2] > 200); // 左下蓝
        assert!(rgba.get_pixel(70, 50)[0] > 200 && rgba.get_pixel(70, 50)[1] > 190); // 右下黄

        // 顺时针旋转 90° 后，原左上红区应移至右上角
        let rotated = tiled.rotated(Rotation::Cw90);
        let rot_tr = render_sharp_viewport_bgra(&rotated, (0.5, 0.0, 1.0, 0.5), 60, 80)
            .expect("rotated tile grid should render");
        let rot_rgba = bgra_pa_to_rgba(&rot_tr, 60, 80);
        assert!(rot_rgba.get_pixel(30, 40)[0] > 200 && rot_rgba.get_pixel(30, 40)[2] < 50);

        // 水平翻转后，原左上红区应移至右上角
        let flipped = tiled.flipped(true);
        let flip_tr = render_sharp_viewport_bgra(&flipped, (0.5, 0.0, 1.0, 0.5), 80, 60)
            .expect("flipped tile grid should render");
        let flip_rgba = bgra_pa_to_rgba(&flip_tr, 80, 60);
        assert!(flip_rgba.get_pixel(40, 30)[0] > 200 && flip_rgba.get_pixel(40, 30)[2] < 50);
    }

    #[test]
    fn streams_huge_jpeg_from_file_without_whole_file_read() {
        let dir = std::env::temp_dir().join(format!("viewrs_stream_jpg_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("huge.jpg");

        let img = RgbImage::from_pixel(128, 64, image::Rgb([30, 140, 220]));
        img.save_with_format(&path, ImageFormat::Jpeg)
            .expect("write test jpeg");

        let (scaled, orig_w, orig_h, orientation) =
            try_decode_huge_jpeg_stream_file(&path, 64, true).expect("stream jpeg decode");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!((orig_w, orig_h, orientation), (128, 64, 1));
        assert!(scaled.width() <= 128 && scaled.height() <= 64);
        let px = scaled.get_pixel(scaled.width() / 2, scaled.height() / 2);
        assert!(px[2] > 180 && px[0] < 80);
    }

    #[test]
    fn bomb_guard_blocks_huge_square_but_allows_ultra_long_scroll() {
        // 20000×20000 压缩炸弹（4 亿像素）必须在分配前被拦截
        assert!(check_raster_bomb_guard(20_000, 20_000, 400_000).is_err());
        // 15000×15000 高压缩比纯色炸弹（2.25 亿像素但文件仅 300KB）应被拦截
        assert!(check_raster_bomb_guard(15_000, 15_000, 300_000).is_err());
        // 1080×262144 合法超长截图（2.83 亿像素，纵横比 242:1）必须放行
        assert!(check_raster_bomb_guard(1080, 262_144, 1_500_000).is_ok());
        // 12000×10000 1.2 亿像素航拍图必须放行
        assert!(check_raster_bomb_guard(12_000, 10_000, 12_000_000).is_ok());
    }

    #[test]
    fn simd_resize_rgba_avoids_dark_halo_on_transparent_black_edges() {
        // 左半为纯白不透明，右半为透明黑 (0,0,0,0)；若在直通 Alpha 空间直接双线性缩放，
        // 过渡边缘像素 RGB 会被透明黑拉暗到 ~127；先预乘再缩放应保持纯白 RGB ≈ 255。
        let mut src = RgbaImage::from_pixel(16, 4, image::Rgba([0, 0, 0, 0]));
        for y in 0..4 {
            for x in 0..8 {
                src.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let resized = simd_resize_rgba(&src, 6, 4);
        for x in 0..6 {
            let p = resized.get_pixel(x, 2).0;
            if p[3] > 20 {
                assert!(
                    p[0] >= 245 && p[1] >= 245 && p[2] >= 245,
                    "dark halo detected at x={x}: {p:?}"
                );
            }
        }
    }

    #[test]
    fn jpeg_dct_cliff_guard_avoids_gigabyte_octave_jump() {
        // 17.1 亿像素《水经注图》放大至 128 MP 瓦片目标 (12021×10647) 时，
        // 1/4 DCT (10973×9719) 已覆盖 91.3%，应防跨档落到 1/4 而非飙升 4× 到 1/2 (1.28 GB)。
        let (req_w, req_h) = fit_strip_dimensions(43_890, 38_875);
        let (clamped_w, clamped_h) = clamp_jpeg_dct_request(43_890, 38_875, req_w, req_h);
        assert_eq!((clamped_w, clamped_h), (10_973, 9_719));

        // 常规 8K (33.2 MP) 与 20000×12000 (240 MP <= 256 MP) 不受影响，保留原始目标尺寸。
        assert_eq!(clamp_jpeg_dct_request(7680, 4320, 7680, 4320), (7680, 4320));
        let (w20k, h20k) = fit_strip_dimensions(20_000, 12_000);
        assert_eq!(
            clamp_jpeg_dct_request(20_000, 12_000, w20k, h20k),
            (w20k, h20k)
        );
    }

    #[test]
    #[ignore = "local hell test suite benchmark (run with --ignored hell_suite_audit --nocapture)"]
    fn hell_suite_audit() {
        let root = std::env::var_os("VIEWRS_HELL_SUITE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("tests_hell"));
        assert!(
            root.exists(),
            "Run `python scripts/generate_hell_suite.py` or set VIEWRS_HELL_SUITE_DIR first"
        );

        fn sample_rss_mb() -> f64 {
            #[cfg(target_os = "windows")]
            {
                let pid = std::process::id().to_string();
                let out = std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!("(Get-Process -Id {pid}).WorkingSet64"),
                    ])
                    .output()
                    .ok();
                if let Some(o) = out
                    && let Ok(s) = String::from_utf8(o.stdout)
                    && let Ok(bytes) = s.trim().parse::<u64>()
                {
                    return bytes as f64 / (1024.0 * 1024.0);
                }
            }
            0.0
        }

        fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = fs::read_dir(dir) else {
                return;
            };
            let mut list: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            list.sort();
            for p in list {
                if p.is_dir() {
                    walk_files(&p, out);
                } else if p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !n.ends_with(".txt"))
                {
                    out.push(p);
                }
            }
        }

        for folder in [
            "01_极限尺寸与比例",
            "02_色彩与元数据",
            "03_格式兼容性",
            "04_畸形损坏与后缀伪装",
            "05_OCR专项校验",
        ] {
            println!("\n=== {folder} ===");
            let mut files = Vec::new();
            walk_files(&root.join(folder), &mut files);
            for path in files {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("<non-utf8>");
                let t0 = std::time::Instant::now();
                match decode_file(&path) {
                    Ok(img) => {
                        let ms = t0.elapsed().as_millis();
                        let frames = img.animation.as_ref().map_or(1, |a| a.len());
                        let rgba = Arc::new(img.clone()).to_rgba_image();
                        let top_px = *rgba.get_pixel(
                            rgba.width() / 2,
                            (rgba.height() / 20).min(rgba.height() - 1),
                        );
                        let mid_px = *rgba.get_pixel(rgba.width() / 2, rgba.height() / 2);
                        let bot_px = *rgba.get_pixel(
                            rgba.width() / 2,
                            rgba.height().saturating_sub(1 + rgba.height() / 25),
                        );
                        println!(
                            "  [OK]   {name:<48} {:>5}x{:<6} (orig {:>6}x{:<6}) fmt={:<5} frames={:<2} {:>4}ms top={:?} mid={:?} bot={:?}",
                            img.width,
                            img.height,
                            img.orig_width,
                            img.orig_height,
                            img.format_label,
                            frames,
                            ms,
                            top_px.0,
                            mid_px.0,
                            bot_px.0
                        );
                    }
                    Err(err) => {
                        let ms = t0.elapsed().as_millis();
                        println!("  [ERR]  {name:<48} {:>4}ms -> {err}", ms);
                    }
                }
            }
        }

        // 06: 220x 4K rapid flip memory & cache eviction stress test
        println!("\n=== 06_连翻内存与显存压测 (220x 4K) ===");
        let mut stress_files = Vec::new();
        walk_files(&root.join("06_连翻内存与显存压测"), &mut stress_files);
        let cache = crate::cache::ImageCache::default();
        let preloader = crate::cache::Preloader::new(cache.clone());
        let rss_start = sample_rss_mb();
        let mut rss_peak = rss_start;
        let t_all = std::time::Instant::now();
        let mut evicted_total = 0usize;
        for (i, path) in stress_files.iter().enumerate() {
            let img = cache.get_or_decode(path).expect("4k stress decode");
            preloader.schedule_around_dir(&stress_files, i, 1);
            evicted_total += cache.drain_evicted().len();
            drop(img);
            if i % 30 == 0 || i + 1 == stress_files.len() {
                let rss = sample_rss_mb();
                if rss > rss_peak {
                    rss_peak = rss;
                }
                println!(
                    "  step {:>3}/{}: RSS={:.1} MiB (evicted={})",
                    i + 1,
                    stress_files.len(),
                    rss,
                    evicted_total
                );
            }
        }
        drop(preloader);
        evicted_total += cache.drain_evicted().len();
        std::thread::sleep(Duration::from_millis(400));
        let rss_after_idle = sample_rss_mb();
        println!(
            "  SUMMARY: {} images in {:.2}s | RSS start={:.1} MiB, peak={:.1} MiB, after_idle={:.1} MiB | evicted={}",
            stress_files.len(),
            t_all.elapsed().as_secs_f32(),
            rss_start,
            rss_peak,
            rss_after_idle,
            evicted_total
        );
    }

    #[test]
    fn anim_canvas_within_budget_blocks_bombs_and_oversized_frames() {
        assert!(!anim_canvas_within_budget(0, 100, 1024));
        assert!(!anim_canvas_within_budget(100, 0, 1024));
        assert!(!anim_canvas_within_budget(20_000, 20_000, 8 * 1024));
        assert!(!anim_canvas_within_budget(16_385, 100, 8 * 1024));
        // 5000×5000×4 = 100 MiB > MAX_ANIM_BYTES / 2 (64 MiB)
        assert!(!anim_canvas_within_budget(5_000, 5_000, 1024 * 1024));
        // 常规 1080p 动图放行
        assert!(anim_canvas_within_budget(1920, 1080, 512 * 1024));
    }

    #[test]
    fn decompress_svgz_bounded_rejects_gzip_bomb_and_accepts_valid() {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;

        let valid_svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'/>";
        let mut gz_ok = GzEncoder::new(Vec::new(), Compression::fast());
        gz_ok.write_all(valid_svg).expect("write valid svgz");
        let compressed_ok = gz_ok.finish().expect("finish valid svgz");
        let out = decompress_svgz_bounded(&compressed_ok, 1024).expect("valid svgz passes");
        assert_eq!(out, valid_svg);

        // 构造解压后 16 KiB 但压缩态仅数百字节的 gzip 炸弹，配 1 KiB 上限应被拦截。
        let bomb_payload = vec![b' '; 16 * 1024];
        let mut gz_bomb = GzEncoder::new(Vec::new(), Compression::best());
        gz_bomb.write_all(&bomb_payload).expect("write bomb");
        let compressed_bomb = gz_bomb.finish().expect("finish bomb");
        assert!(compressed_bomb.len() < 1024);
        assert!(decompress_svgz_bounded(&compressed_bomb, 1024).is_err());
    }
}
