//! 多格式图片解码管线（Clean-Room 设计参考 `woelper/oculante`，不含任何 GPL 资源）。
//!
//! 默认使用 `image` crate 解码主流光栅格式并自动应用 EXIF 方向校正；
//! `svg`（`resvg`）、`jxl`（`jxl-oxide`）与 `heic`（`heifer`）通过 Cargo optional feature 独立启用。

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use exif::{In, Reader, Tag};
use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{FilterType as FirFilter, PixelType, ResizeAlg, ResizeOptions, Resizer};
use gpui::{RenderImage, swap_rgba_pa_to_bgra};
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, DynamicImage, Frame, ImageFormat, RgbImage, RgbaImage};
use smallvec::smallvec;
use thiserror::Error;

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
    #[cfg_attr(
        all(feature = "svg", feature = "jxl", feature = "heic"),
        allow(dead_code)
    )]
    #[error("当前构建未启用 {format} 格式支持，请使用 `--features {feature}` 重新编译")]
    FeatureDisabled {
        /// 格式名称。
        format: &'static str,
        /// 对应的 Cargo feature 名称。
        feature: &'static str,
    },
    /// 可选解码器内部错误。
    #[cfg_attr(
        not(any(feature = "svg", feature = "jxl", feature = "heic")),
        allow(dead_code)
    )]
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
}

/// 默认显示代理最长边（像素）：适应窗口浏览时大幅降低 4K/8K 原图与 GPU 纹理内存，
/// 放大超过代理分辨率或执行复制/打印/编辑/转换时自动切换完整原图。
pub const DISPLAY_PROXY_MAX_EDGE: u32 = 2048;
/// GPU 渲染允许的最大纹理边长（对齐 macOS Metal 与 Windows Direct3D 11 的 16384px 上限）。
pub const MAX_GPU_TEXTURE_EDGE: u32 = 16384;

/// 解码完成且可直接交给 GPUI 使用的单缓冲图片对象（仅常驻单份预乘 BGRA8）。
#[derive(Clone, Debug)]
pub struct DecodedImage {
    /// 预乘 BGRA8 格式的 GPUI 渲染句柄（零拷贝跨帧复用）。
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
        }
    }

    /// 构造带显示代理降采样的 `DecodedImage`（原图宽高仍完整保留，使用 SIMD 高速缩放）。
    #[must_use]
    pub fn from_rgba_with_proxy(rgba: RgbaImage, format_label: String, max_edge: u32) -> Self {
        let orig_width = rgba.width();
        let orig_height = rgba.height();
        let limit = max_edge.max(1);
        let longest = orig_width.max(orig_height);
        if longest <= limit {
            return Self::from_rgba(rgba, format_label);
        }
        let (new_w, new_h) = fit_dimensions(orig_width, orig_height, limit);
        let resized = simd_resize_rgba(&rgba, new_w, new_h);
        drop(rgba);
        let render_image = build_render_image_owned(resized);
        Self {
            render_image,
            width: new_w,
            height: new_h,
            orig_width,
            orig_height,
            is_proxy: true,
            format_label,
            animation: None,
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
        })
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
                };
            }
        }
        let (render_image, width, height) =
            rotate_render_image(&self.render_image, self.width, self.height, direction);
        Self {
            render_image,
            width,
            height,
            orig_width: self.orig_height,
            orig_height: self.orig_width,
            is_proxy: self.is_proxy,
            format_label: self.format_label.clone(),
            animation: None,
        }
    }

    /// 估算该解码图片占用的内存字节数（单份 BGRA8 缓冲）。
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        if let Some(ref anim) = self.animation {
            return anim.estimated_bytes();
        }
        let pixels = (self.width as usize).saturating_mul(self.height as usize);
        pixels.saturating_mul(4)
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
        "svg" | "svgz" => decode_svg(path),
        "jxl" => match decode_jxl(path, proxy_max_edge) {
            Ok(img) => Ok(img),
            Err(jxl_err) => {
                // 部分文件后缀为 `.jxl` 但实际内容为 JPG/PNG/WebP；尝试按真实文件头回退解码。
                decode_raster(path, &ext, proxy_max_edge).or(Err(jxl_err))
            }
        },
        "heic" | "heif" => match decode_heic(path, proxy_max_edge) {
            Ok(img) => Ok(img),
            // 传输工具常把已转为 JPG 的照片保留 `.heic` 后缀；同样按真实文件头回退解码。
            Err(heic_err) => decode_raster(path, &ext, proxy_max_edge).or(Err(heic_err)),
        },
        _ => decode_raster(path, &ext, proxy_max_edge),
    }
}

/// 放宽超高分辨率原图（如航拍/地图）的解码内存与尺寸限制，避免默认 512 MiB 上限误报失败。
fn high_res_decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(65_536);
    limits.max_image_height = Some(65_536);
    limits.max_alloc = Some(2 * 1024 * 1024 * 1024);
    limits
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
    let mut reader = image::ImageReader::with_format(Cursor::new(png_slice), ImageFormat::Png);
    reader.limits(high_res_decode_limits());
    reader.decode().ok()
}

fn decode_dynamic_from_bytes(
    raw_bytes: &[u8],
    guessed: Option<ImageFormat>,
    ext: &str,
) -> Result<DynamicImage, DecodeError> {
    let ext_fmt = ImageFormat::from_extension(ext);
    let primary = guessed.or(ext_fmt);
    let primary_res = match primary {
        Some(fmt) => {
            let mut reader = image::ImageReader::with_format(Cursor::new(raw_bytes), fmt);
            reader.limits(high_res_decode_limits());
            reader.decode()
        }
        None => {
            let mut reader =
                image::ImageReader::new(Cursor::new(raw_bytes)).with_guessed_format()?;
            reader.limits(high_res_decode_limits());
            reader.decode()
        }
    };
    match primary_res {
        Ok(img) => Ok(img),
        Err(primary_err) => {
            if (primary == Some(ImageFormat::Ico) || ext_fmt == Some(ImageFormat::Ico))
                && let Some(img) = try_decode_ico_embedded_png(raw_bytes)
            {
                return Ok(img);
            }
            if let Some(fallback_fmt) = ext_fmt
                && primary != Some(fallback_fmt)
            {
                let mut reader =
                    image::ImageReader::with_format(Cursor::new(raw_bytes), fallback_fmt);
                reader.limits(high_res_decode_limits());
                if let Ok(img) = reader.decode() {
                    return Ok(img);
                }
            }
            Err(primary_err.into())
        }
    }
}

fn decode_raster(
    path: &Path,
    ext: &str,
    proxy_max_edge: Option<u32>,
) -> Result<DecodedImage, DecodeError> {
    let raw_bytes = fs::read(path)?;
    let guessed = image::guess_format(&raw_bytes).ok();

    if guessed == Some(ImageFormat::Gif)
        && let Some(animated) = try_decode_gif_animation(&raw_bytes)
    {
        return Ok(animated);
    }
    if guessed == Some(ImageFormat::WebP)
        && let Some(animated) = try_decode_webp_animation(&raw_bytes)
    {
        return Ok(animated);
    }

    // 直接从已读入内存的字节流解析 EXIF 方向，避免第二次打开与读取磁盘文件。
    let orientation = if matches!(
        guessed,
        Some(ImageFormat::Jpeg | ImageFormat::Tiff | ImageFormat::WebP | ImageFormat::Png) | None
    ) {
        read_exif_orientation_bytes(&raw_bytes).unwrap_or(1)
    } else {
        1
    };

    let decoded = decode_dynamic_from_bytes(&raw_bytes, guessed, ext)?;
    drop(raw_bytes);

    let format_label = match (guessed, ext) {
        (Some(image::ImageFormat::Jpeg), "jpg") => "JPG".to_owned(),
        (Some(image::ImageFormat::Tiff), "tif") => "TIF".to_owned(),
        (Some(f), _) => format!("{f:?}").to_ascii_uppercase(),
        (None, "") => "UNKNOWN".to_owned(),
        (None, e) => e.to_ascii_uppercase(),
    };

    let swaps_dims = matches!(orientation, 5..=8);
    let (raw_w, raw_h) = (decoded.width(), decoded.height());
    let (orig_width, orig_height) = if swaps_dims {
        (raw_h, raw_w)
    } else {
        (raw_w, raw_h)
    };

    // 90%+ 的日常照片为不透明 RGB8（JPEG / 无透明 PNG）：
    // 先 SIMD 缩放 U8x3 → 在小尺寸上旋转 EXIF → 单次直转 BGRA8，省掉整帧 RGBA 中间拷贝与预乘除法。
    if let DynamicImage::ImageRgb8(rgb) = decoded {
        let (work_rgb, is_proxy) = match proxy_max_edge {
            Some(limit) if raw_w.max(raw_h) > limit.max(1) => {
                let (new_w, new_h) = fit_dimensions(raw_w, raw_h, limit.max(1));
                let resized = simd_resize_rgb(&rgb, new_w, new_h);
                drop(rgb);
                (resized, true)
            }
            _ => (rgb, false),
        };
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
        });
    }

    // 含透明通道或其余色彩类型：同样先 SIMD 缩放 U8x4，再在小尺寸上应用 EXIF 方向。
    let rgba = decoded.into_rgba8();
    let (work_rgba, is_proxy) = match proxy_max_edge {
        Some(limit) if raw_w.max(raw_h) > limit.max(1) => {
            let (new_w, new_h) = fit_dimensions(raw_w, raw_h, limit.max(1));
            let resized = simd_resize_rgba(&rgba, new_w, new_h);
            drop(rgba);
            (resized, true)
        }
        _ => (rgba, false),
    };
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
    })
}

fn try_decode_gif_animation(raw_bytes: &[u8]) -> Option<DecodedImage> {
    let decoder = GifDecoder::new(Cursor::new(raw_bytes)).ok()?;
    let frames = collect_animation_frames(decoder.into_frames());
    if frames.len() < 2 {
        return None;
    }
    DecodedImage::from_animation(frames, "GIF".to_owned())
}

fn try_decode_webp_animation(raw_bytes: &[u8]) -> Option<DecodedImage> {
    let decoder = WebPDecoder::new(Cursor::new(raw_bytes)).ok()?;
    if !decoder.has_animation() {
        return None;
    }
    let frames = collect_animation_frames(decoder.into_frames());
    if frames.len() < 2 {
        return None;
    }
    DecodedImage::from_animation(frames, "WEBP".to_owned())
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
        if !frames.is_empty() && total_bytes.saturating_add(frame_bytes) > MAX_ANIM_BYTES {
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

/// 懒加载并全局缓存系统字体库，使 SVG `<text>` 节点可正常渲染中英文字体，且不影响普通图片启动速度。
#[cfg(feature = "svg")]
fn svg_system_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTDB: std::sync::OnceLock<Arc<resvg::usvg::fontdb::Database>> =
        std::sync::OnceLock::new();
    Arc::clone(FONTDB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    }))
}

#[cfg(feature = "svg")]
fn decode_svg(path: &Path) -> Result<DecodedImage, DecodeError> {
    use resvg::tiny_skia::Pixmap;
    use resvg::usvg::{Options, Transform, Tree};

    let svg_data = fs::read(path)?;
    let opt = Options {
        fontdb: svg_system_fontdb(),
        ..Options::default()
    };
    let tree = Tree::from_data(&svg_data, &opt).map_err(|err| DecodeError::OptionalDecoder {
        format: "SVG",
        message: err.to_string(),
    })?;

    let size = tree.size().to_int_size();
    let width = size.width().max(1);
    let height = size.height().max(1);
    let mut pixmap = Pixmap::new(width, height).ok_or_else(|| DecodeError::OptionalDecoder {
        format: "SVG",
        message: "无法分配 SVG 光栅化画布".to_owned(),
    })?;

    resvg::render(&tree, Transform::default(), &mut pixmap.as_mut());
    let rgba = RgbaImage::from_raw(width, height, pixmap.take()).ok_or_else(|| {
        DecodeError::OptionalDecoder {
            format: "SVG",
            message: "SVG 像素缓冲区尺寸不匹配".to_owned(),
        }
    })?;

    Ok(DecodedImage::from_rgba(rgba, "SVG".to_owned()))
}

#[cfg(not(feature = "svg"))]
fn decode_svg(_path: &Path) -> Result<DecodedImage, DecodeError> {
    Err(DecodeError::FeatureDisabled {
        format: "SVG",
        feature: "svg",
    })
}

#[cfg(feature = "jxl")]
fn decode_jxl(path: &Path, proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    let image =
        jxl_oxide::JxlImage::builder()
            .open(path)
            .map_err(|err| DecodeError::OptionalDecoder {
                format: "JXL",
                message: err.to_string(),
            })?;
    let render = image
        .render_frame(0)
        .map_err(|err| DecodeError::OptionalDecoder {
            format: "JXL",
            message: err.to_string(),
        })?;
    let fb = render.image_all_channels();
    let width = fb.width() as u32;
    let height = fb.height() as u32;
    let channels = fb.channels();
    let buf = fb.buf();

    let mut rgba_bytes = Vec::with_capacity((width as usize) * (height as usize) * 4);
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

/// 解码 HEIC / HEIF 主图并转换为 sRGB（iPhone 照片多为 Display P3）。
///
/// 容器内的旋转与镜像已由 `heifer` 应用，EXIF 方向仅供参考，不可再次旋转。
/// 超过 `proxy_max_edge` 的网格图直接解码到缩小后的缓冲区，不展开整张原图。
#[cfg(feature = "heic")]
fn decode_heic(path: &Path, proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    let heic_err = |err: heifer::Error| DecodeError::OptionalDecoder {
        format: "HEIC",
        message: err.to_string(),
    };
    let bytes = fs::read(path)?;
    let info = heifer::read_info(&bytes).map_err(heic_err)?;
    // 无法转换的 ICC 配置按原始颜色显示，而不是拒绝打开。
    let options = heifer::Options::new().with_fallback_to_coded_color(true);
    let limit = proxy_max_edge.filter(|&edge| info.width.max(info.height) > edge.max(1));
    let image = match limit {
        Some(edge) => {
            let edge = edge.max(1);
            let preview = heifer::PreviewOptions::new(edge, edge).with_decode_options(options);
            heifer::decode_preview_rgba8(&bytes, &preview)
        }
        None => heifer::decode_srgb_rgba8(&bytes, &options),
    }
    .map_err(heic_err)?;
    drop(bytes);

    let rgba = RgbaImage::from_raw(image.width, image.height, image.data).ok_or_else(|| {
        DecodeError::OptionalDecoder {
            format: "HEIC",
            message: "HEIC 像素缓冲区尺寸不匹配".to_owned(),
        }
    })?;
    Ok(DecodedImage {
        orig_width: info.width,
        orig_height: info.height,
        is_proxy: limit.is_some(),
        ..DecodedImage::from_rgba(rgba, "HEIC".to_owned())
    })
}

#[cfg(not(feature = "heic"))]
fn decode_heic(_path: &Path, _proxy_max_edge: Option<u32>) -> Result<DecodedImage, DecodeError> {
    Err(DecodeError::FeatureDisabled {
        format: "HEIC",
        feature: "heic",
    })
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
fn simd_resize_rgba(src: &RgbaImage, new_w: u32, new_h: u32) -> RgbaImage {
    simd_resize_u8x4_slice(src.width(), src.height(), src.as_raw(), new_w, new_h).unwrap_or_else(
        || image::imageops::resize(src, new_w, new_h, image::imageops::FilterType::Triangle),
    )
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
        let raw_bytes = fs::read(path)?;
        let guessed = image::guess_format(&raw_bytes).ok();
        let decoded = decode_dynamic_from_bytes(&raw_bytes, guessed, &ext)?;
        let rgba = decoded.into_rgba8();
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

    /// 手绘四色块测试图：横向存储 2400×1600，容器要求旋转，且 EXIF 方向同为 6（与 iPhone 相同）。
    #[cfg(feature = "heic")]
    const ROTATED_HEIC: &[u8] = include_bytes!("../tests/fixtures/rotated.heic");

    #[cfg(feature = "heic")]
    fn assert_upright_quadrants(img: &DecodedImage) {
        let rgba = img.to_rgba_image();
        let (w, h) = (img.width, img.height);
        for (x, y, expected) in [
            (w / 4, h / 4, [40, 70, 200]),
            (w * 3 / 4, h / 4, [200, 40, 40]),
            (w / 4, h * 3 / 4, [230, 200, 60]),
            (w * 3 / 4, h * 3 / 4, [40, 160, 60]),
        ] {
            let got = rgba.get_pixel(x, y).0;
            for (g, e) in got.iter().zip(expected) {
                assert!(g.abs_diff(e) <= 6, "({x},{y}): {got:?} != {expected:?}");
            }
            assert_eq!(got[3], 255);
        }
    }

    #[cfg(feature = "heic")]
    #[test]
    fn decodes_heic_upright_once_in_proxy_and_full_size() {
        let dir = std::env::temp_dir().join(format!("viewrs-heic-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("IMG_0001.HEIC");
        fs::write(&path, ROTATED_HEIC).expect("write heic");
        let proxy = decode_file(&path).expect("decode heic proxy");
        let full = decode_file_full(&path).expect("decode heic full");
        let thumb = decode_thumbnail_file(&path, 160).expect("decode heic thumbnail");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!((proxy.orig_width, proxy.orig_height), (1600, 2400));
        assert!(proxy.is_proxy);
        assert_eq!(proxy.width.max(proxy.height), DISPLAY_PROXY_MAX_EDGE);
        assert_eq!(proxy.format_label, "HEIC");
        assert_upright_quadrants(&proxy);

        assert_eq!((full.width, full.height), (1600, 2400));
        assert_eq!((full.orig_width, full.orig_height), (1600, 2400));
        assert!(!full.is_proxy);
        assert_upright_quadrants(&full);

        let size = thumb.size(0);
        assert_eq!((size.width.0, size.height.0), (107, 160));
    }

    #[cfg(feature = "heic")]
    #[test]
    fn misnamed_heic_falls_back_and_damaged_heic_is_an_error() {
        let dir = std::env::temp_dir().join(format!("viewrs-heic-fb-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let fake = dir.join("fake.heic");
        RgbImage::from_pixel(12, 8, image::Rgb([20, 120, 220]))
            .save_with_format(&fake, ImageFormat::Jpeg)
            .expect("write jpeg with .heic ext");
        let cut = dir.join("cut.heic");
        fs::write(&cut, &ROTATED_HEIC[..ROTATED_HEIC.len() / 2]).expect("write cut heic");
        let img = decode_file(&fake);
        let err = decode_file(&cut);
        let _ = fs::remove_dir_all(&dir);
        let img = img.expect("fallback decode misnamed heic");
        assert_eq!((img.width, img.height), (12, 8));
        assert_eq!(img.format_label, "JPEG");
        assert!(matches!(
            err,
            Err(DecodeError::OptionalDecoder { format: "HEIC", .. })
        ));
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
}
