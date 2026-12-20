//! 多格式图片解码管线（Clean-Room 设计参考 `woelper/oculante`，不含任何 GPL 资源）。
//!
//! 默认使用 `image` crate 解码主流光栅格式并自动应用 EXIF 方向校正；
//! `svg`（`resvg`）与 `jxl`（`jxl-oxide`）通过 Cargo optional feature 独立启用。

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

use exif::{In, Reader, Tag};
use gpui::{RenderImage, swap_rgba_pa_to_bgra};
use image::{DynamicImage, Frame, RgbaImage};
use smallvec::smallvec;
use thiserror::Error;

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

/// 解码完成且可直接交给 GPUI 与剪贴板使用的图片对象。
#[derive(Clone, Debug)]
pub struct DecodedImage {
    /// 原始 RGBA8 像素（用于剪贴板复制与旋转操作）。
    pub rgba: Arc<RgbaImage>,
    /// 预乘 BGRA8 格式的 GPUI 渲染句柄（零拷贝跨帧复用）。
    pub render_image: Arc<RenderImage>,
    /// 图片宽度（像素）。
    pub width: u32,
    /// 图片高度（像素）。
    pub height: u32,
    /// 格式短名称（如 `PNG`、`JPEG`）。
    pub format_label: String,
}

impl DecodedImage {
    /// 从 RGBA8 像素缓冲区构造 `DecodedImage`。
    #[must_use]
    pub fn from_rgba(rgba: RgbaImage, format_label: String) -> Self {
        let width = rgba.width();
        let height = rgba.height();
        let render_image = build_render_image(&rgba);
        Self {
            rgba: Arc::new(rgba),
            render_image,
            width,
            height,
            format_label,
        }
    }

    /// 按指定方向旋转 90° 并返回新的 `DecodedImage`。
    #[must_use]
    pub fn rotated(&self, direction: Rotation) -> Self {
        let next_rgba = match direction {
            Rotation::Cw90 => image::imageops::rotate90(self.rgba.as_ref()),
            Rotation::Ccw90 => image::imageops::rotate270(self.rgba.as_ref()),
        };
        Self::from_rgba(next_rgba, self.format_label.clone())
    }

    /// 估算该解码图片占用的内存字节数（RGBA + BGRA 两份缓冲）。
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        let pixels = (self.width as usize).saturating_mul(self.height as usize);
        pixels.saturating_mul(8)
    }
}

/// 按路径扩展名分派到对应解码器。
pub fn decode_file(path: &Path) -> Result<DecodedImage, DecodeError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "svg" | "svgz" => decode_svg(path),
        "jxl" => decode_jxl(path),
        _ => decode_raster(path, &ext),
    }
}

fn decode_raster(path: &Path, ext: &str) -> Result<DecodedImage, DecodeError> {
    let raw_bytes = fs::read(path)?;
    let orientation = read_exif_orientation(path).unwrap_or(1);

    let decoded = image::load_from_memory(&raw_bytes)?;
    let oriented = apply_exif_orientation(decoded, orientation);
    let rgba = oriented.into_rgba8();

    let format_label = image::guess_format(&raw_bytes)
        .map(|f| format!("{f:?}").to_ascii_uppercase())
        .unwrap_or_else(|_| {
            if ext.is_empty() {
                "UNKNOWN".to_owned()
            } else {
                ext.to_ascii_uppercase()
            }
        });

    Ok(DecodedImage::from_rgba(rgba, format_label))
}

#[cfg(feature = "svg")]
fn decode_svg(path: &Path) -> Result<DecodedImage, DecodeError> {
    use resvg::tiny_skia::Pixmap;
    use resvg::usvg::{Options, Transform, Tree};

    let svg_data = fs::read(path)?;
    let tree = Tree::from_data(&svg_data, &Options::default()).map_err(|err| {
        DecodeError::OptionalDecoder {
            format: "SVG",
            message: err.to_string(),
        }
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
fn decode_jxl(path: &Path) -> Result<DecodedImage, DecodeError> {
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

    Ok(DecodedImage::from_rgba(rgba, "JXL".to_owned()))
}

#[cfg(feature = "jxl")]
fn clamp_to_u8(sample: f32) -> u8 {
    (sample.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(not(feature = "jxl"))]
fn decode_jxl(_path: &Path) -> Result<DecodedImage, DecodeError> {
    Err(DecodeError::FeatureDisabled {
        format: "JXL",
        feature: "jxl",
    })
}

/// 将 RGBA8 图像等比缩略至最长边不超过 `max_edge` 像素，并构建 GPUI `RenderImage`。
#[must_use]
pub fn build_thumbnail_render_image(rgba: &RgbaImage, max_edge: u32) -> Arc<RenderImage> {
    let target_edge = max_edge.max(1);
    let (w, h) = (rgba.width(), rgba.height());
    let longest = w.max(h);
    if longest <= target_edge {
        return build_render_image(rgba);
    }
    let scale = target_edge as f32 / longest as f32;
    let new_w = ((w as f32 * scale).round() as u32).max(1);
    let new_h = ((h as f32 * scale).round() as u32).max(1);
    let resized =
        image::imageops::resize(rgba, new_w, new_h, image::imageops::FilterType::Triangle);
    build_render_image(&resized)
}

/// 解码并直接生成轻量缩略图 `RenderImage`，避免为缩略图常驻整张原图缓冲区。
pub fn decode_thumbnail_file(path: &Path, max_edge: u32) -> Result<Arc<RenderImage>, DecodeError> {
    let decoded = decode_file(path)?;
    Ok(build_thumbnail_render_image(&decoded.rgba, max_edge))
}

/// 将 RGBA8 转换为 GPUI `RenderImage` 所需的预乘 BGRA8 格式。
fn build_render_image(rgba: &RgbaImage) -> Arc<RenderImage> {
    let mut bgra = rgba.clone();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        swap_rgba_pa_to_bgra(pixel);
    }
    let frame = Frame::new(bgra);
    Arc::new(RenderImage::new(smallvec![frame]))
}

fn read_exif_orientation(path: &Path) -> Option<u16> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let exif = Reader::new().read_from_container(&mut reader).ok()?;
    let field = exif.get_field(Tag::Orientation, In::PRIMARY)?;
    field.value.get_uint(0).map(|v| v as u16)
}

fn apply_exif_orientation(img: DynamicImage, orientation: u16) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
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
        assert_eq!(*ccw.rgba.get_pixel(0, 3), image::Rgba([255, 0, 0, 255]));

        let cw = img.rotated(Rotation::Cw90);
        assert_eq!((cw.width, cw.height), (2, 4));
        // top-left moves to top-right on CW 90°
        assert_eq!(*cw.rgba.get_pixel(1, 0), image::Rgba([255, 0, 0, 255]));
    }
}
