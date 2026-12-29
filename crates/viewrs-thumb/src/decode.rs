//! 纯安全 Rust 多格式缩略图解码管线（供 Windows `IThumbnailProvider` 调用）。

use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use flate2::read::GzDecoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader, Rgba, RgbaImage};

use crate::raw_preview;
use crate::tiff_stream;

/// 非流式路径允许一次性读入内存的最大文件体积（64 MiB，防止 `dllhost.exe` 吃爆内存）。
const MAX_READ_BYTES: u64 = 64 * 1024 * 1024;
/// 相机 RAW 允许读入的最大体积（256 MiB）：高像素机型单张可达 70~150 MiB，
/// 提取内嵌预览图必须整文件扫描，故单独放宽；预览图本身仅数 MiB。
const MAX_RAW_READ_BYTES: u64 = 256 * 1024 * 1024;
/// `.svgz` 解压后允许的最大字节数（16 MiB，防 gzip 炸弹）。
const MAX_SVGZ_DECOMPRESSED_BYTES: u64 = 16 * 1024 * 1024;

/// 计算等比缩放至最长边不超过 `max_edge` 的目标尺寸。
#[must_use]
pub fn fit_dimensions(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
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

/// 将 `RgbaImage` 等比缩放到 `max_edge` 以内。
#[must_use]
pub fn resize_thumbnail(rgba: RgbaImage, max_edge: u32) -> RgbaImage {
    let (w, h) = (rgba.width(), rgba.height());
    let (tw, th) = fit_dimensions(w, h, max_edge);
    if tw == w && th == h {
        return rgba;
    }
    image::imageops::resize(&rgba, tw, th, FilterType::Triangle)
}

/// 按本地文件路径解码缩略图（优先零整文件读入处理超大未压缩 TIFF）。
pub fn decode_thumbnail_from_path(path: &Path, max_edge: u32) -> Option<RgbaImage> {
    let mut file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());
    decode_thumbnail_from_reader(&mut file, file_len, ext.as_deref(), max_edge)
}

/// 按任意 `Read + Seek` 数据源解码缩略图（兼容 `File` 与 Windows `IStream`）。
pub fn decode_thumbnail_from_reader<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    ext_hint: Option<&str>,
    max_edge: u32,
) -> Option<RgbaImage> {
    if file_len == 0 {
        return None;
    }

    // 1) 优先探测 TIFF 文件头：对任意大小（包括 1.90 GB《清明上河图.tif》）尝试流式跳行下采样。
    let mut magic = [0u8; 16];
    let head_len = reader.read(&mut magic).ok()?;
    let head = &magic[..head_len];
    let is_tiff_magic = matches!(
        head,
        [b'I', b'I', 42, 0, ..]
            | [b'M', b'M', 0, 42, ..]
            | [b'I', b'I', 43, 0, ..]
            | [b'M', b'M', 0, 43, ..]
    );
    let is_raw = ext_hint.is_some_and(raw_preview::is_raw_extension);
    // TIFF 类 RAW（CR2 / NEF / ARW / DNG 等）不能走 TIFF 流式路径：
    // 那会解出 IFD0 的 160px 小缩略图或传感器条带，应提取内嵌高清预览。
    if is_tiff_magic
        && !is_raw
        && let Some(img) = tiff_stream::try_decode_thumbnail(reader, file_len, max_edge)
    {
        return Some(img);
    }

    // 2) 非流式格式限制总大小（RAW 256 MiB / 其余 64 MiB），避免打爆 dllhost.exe。
    let read_limit = if is_raw {
        MAX_RAW_READ_BYTES
    } else {
        MAX_READ_BYTES
    };
    if file_len > read_limit {
        return None;
    }
    reader.seek(SeekFrom::Start(0)).ok()?;
    let mut raw = Vec::with_capacity(usize::try_from(file_len).unwrap_or(0).min(16 * 1024 * 1024));
    reader.take(read_limit + 1).read_to_end(&mut raw).ok()?;
    if raw.len() as u64 > read_limit || raw.is_empty() {
        return None;
    }

    decode_thumbnail_from_bytes(&raw, ext_hint, max_edge)
}

/// 从内存字节解码缩略图（自动探测 gzip SVGZ、SVG、JXL、ICO 内嵌 PNG 与全部光栅格式）。
pub fn decode_thumbnail_from_bytes(
    raw: &[u8],
    ext_hint: Option<&str>,
    max_edge: u32,
) -> Option<RgbaImage> {
    if raw.is_empty() {
        return None;
    }

    // 0) 相机 RAW：提取容器内最大内嵌 JPEG 预览图并按容器方向纠偏。
    if ext_hint.is_some_and(raw_preview::is_raw_extension) {
        return decode_raw_preview_thumbnail(raw, max_edge);
    }

    // 1) gzip 压缩 SVGZ（或以 .svgz 结尾）
    if raw.starts_with(&[0x1f, 0x8b]) || ext_hint == Some("svgz") {
        let mut decompressed = Vec::new();
        let gz = GzDecoder::new(Cursor::new(raw));
        if gz
            .take(MAX_SVGZ_DECOMPRESSED_BYTES + 1)
            .read_to_end(&mut decompressed)
            .is_ok()
            && (decompressed.len() as u64) <= MAX_SVGZ_DECOMPRESSED_BYTES
            && let Some(img) = decode_svg_bytes(&decompressed, max_edge)
        {
            return Some(img);
        }
    }

    // 2) 纯文本 SVG
    if (ext_hint == Some("svg") || looks_like_svg(raw))
        && let Some(img) = decode_svg_bytes(raw, max_edge)
    {
        return Some(img);
    }

    // 3) JPEG XL（含伪装后缀回退到常规光栅解码）
    if (looks_like_jxl(raw) || ext_hint == Some("jxl"))
        && let Some(img) = decode_jxl_bytes(raw, max_edge)
    {
        return Some(img);
    }

    // 4) ICO：优先提取内嵌最大 PNG 帧（避免部分大图标 ICO 显示白纸）
    if (ext_hint == Some("ico") || raw.starts_with(&[0, 0, 1, 0]))
        && let Some(img) = try_decode_ico_embedded_png(raw, max_edge)
    {
        return Some(img);
    }

    // 5) 常规光栅格式（TGA / PNM / PPM / PGM / PBM / QOI / TIFF / ICO / PNG / JPEG / WebP / GIF / BMP）
    let guessed = image::guess_format(raw).ok();
    let dyn_img = if let Some(fmt) = guessed {
        let mut r = ImageReader::with_format(Cursor::new(raw), fmt);
        r.limits(decode_limits());
        r.decode().ok()
    } else if let Some(ext) = ext_hint {
        let fmt = format_from_ext(ext)?;
        let mut r = ImageReader::with_format(Cursor::new(raw), fmt);
        r.limits(decode_limits());
        r.decode().ok()
    } else if looks_like_tga_header(raw) {
        // Windows `IInitializeWithStream` 有时不提供文件名扩展名，而 TGA 无魔数头；
        // 按规范校验 TGA 18 字节头字段后回退给 `ImageFormat::Tga` 解码。
        let mut r = ImageReader::with_format(Cursor::new(raw), ImageFormat::Tga);
        r.limits(decode_limits());
        r.decode().ok()
    } else {
        None
    }?;

    Some(resize_thumbnail(dyn_img.into_rgba8(), max_edge))
}

/// 从相机 RAW 容器提取最大内嵌 JPEG 预览图生成缩略图，
/// 最大预览解码失败时依次回退到次大预览 / EXIF 缩略图。
fn decode_raw_preview_thumbnail(raw: &[u8], max_edge: u32) -> Option<RgbaImage> {
    let container_orientation = raw_preview::container_orientation(raw).filter(|&o| o != 1);
    let candidates = raw_preview::order_candidates_for_limit(
        raw_preview::find_embedded_jpegs(raw),
        Some(max_edge),
    );
    for candidate in candidates {
        let preview = &raw[candidate.start..candidate.end];
        let mut reader = ImageReader::with_format(Cursor::new(preview), ImageFormat::Jpeg);
        reader.limits(decode_limits());
        let Ok(dyn_img) = reader.decode() else {
            continue;
        };
        let orientation = container_orientation
            .or_else(|| raw_preview::preview_exif_orientation(preview))
            .unwrap_or(1);
        let rgba = apply_orientation(dyn_img.into_rgba8(), orientation);
        return Some(resize_thumbnail(rgba, max_edge));
    }
    None
}

/// 按 EXIF Orientation（1~8）纠偏缩略图方向。
fn apply_orientation(img: RgbaImage, orientation: u16) -> RgbaImage {
    use image::imageops;
    match orientation {
        2 => imageops::flip_horizontal(&img),
        3 => imageops::rotate180(&img),
        4 => imageops::flip_vertical(&img),
        5 => imageops::flip_horizontal(&imageops::rotate90(&img)),
        6 => imageops::rotate90(&img),
        7 => imageops::flip_horizontal(&imageops::rotate270(&img)),
        8 => imageops::rotate270(&img),
        _ => img,
    }
}

fn decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(32_768);
    limits.max_image_height = Some(32_768);
    limits.max_alloc = Some(512 * 1024 * 1024);
    limits
}

fn format_from_ext(ext: &str) -> Option<ImageFormat> {
    match ext {
        "tga" => Some(ImageFormat::Tga),
        "pnm" | "ppm" | "pgm" | "pbm" => Some(ImageFormat::Pnm),
        "qoi" => Some(ImageFormat::Qoi),
        "ico" => Some(ImageFormat::Ico),
        "tif" | "tiff" => Some(ImageFormat::Tiff),
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" | "jpe" | "jfif" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::WebP),
        "gif" => Some(ImageFormat::Gif),
        "bmp" => Some(ImageFormat::Bmp),
        _ => None,
    }
}

fn looks_like_tga_header(raw: &[u8]) -> bool {
    if raw.len() < 18 {
        return false;
    }
    let color_map_type = raw[1];
    let image_type = raw[2];
    let width = u16::from_le_bytes([raw[12], raw[13]]);
    let height = u16::from_le_bytes([raw[14], raw[15]]);
    let bpp = raw[16];
    matches!(color_map_type, 0 | 1)
        && matches!(image_type, 1 | 2 | 3 | 9 | 10 | 11)
        && width > 0
        && height > 0
        && matches!(bpp, 8 | 15 | 16 | 24 | 32)
}

fn looks_like_jxl(raw: &[u8]) -> bool {
    // Codestream signature (0xFF 0x0A) or ISOBMFF JXL container signature.
    raw.starts_with(&[0xff, 0x0a]) || raw.starts_with(b"\x00\x00\x00\x0CJXL \r\n\x87\n")
}

fn looks_like_svg(raw: &[u8]) -> bool {
    let prefix = &raw[..raw.len().min(512)];
    prefix.windows(4).any(|w| w.eq_ignore_ascii_case(b"<svg"))
}

fn svg_needs_system_fonts(svg_data: &[u8]) -> bool {
    svg_data
        .windows(5)
        .any(|w| w.eq_ignore_ascii_case(b"<text"))
        || svg_data
            .windows(6)
            .any(|w| w.eq_ignore_ascii_case(b"<tspan"))
}

/// 通过 `Weak` 复用系统字体库，渲染完成后立即归还内存。
fn svg_system_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTDB: OnceLock<Mutex<Weak<resvg::usvg::fontdb::Database>>> = OnceLock::new();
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

fn decode_svg_bytes(svg_data: &[u8], max_edge: u32) -> Option<RgbaImage> {
    use resvg::tiny_skia::Pixmap;
    use resvg::usvg::{Options, Transform, Tree};

    let fontdb = if svg_needs_system_fonts(svg_data) {
        svg_system_fontdb()
    } else {
        Arc::new(resvg::usvg::fontdb::Database::new())
    };
    let opt = Options {
        fontdb,
        ..Options::default()
    };
    let tree = Tree::from_data(svg_data, &opt).ok()?;
    let size = tree.size().to_int_size();
    let orig_w = size.width().max(1);
    let orig_h = size.height().max(1);
    let (dst_w, dst_h) = fit_dimensions(orig_w, orig_h, max_edge);

    let mut pixmap = Pixmap::new(dst_w, dst_h)?;
    let transform =
        Transform::from_scale(dst_w as f32 / orig_w as f32, dst_h as f32 / orig_h as f32);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // resvg `Pixmap` 输出的是预乘 RGBA，转为直通 RGBA 统一给上层转换 BGRA。
    let mut bytes = pixmap.take();
    for px in bytes.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = u32::from(a);
            px[0] = ((u32::from(px[0]) * 255) / af).min(255) as u8;
            px[1] = ((u32::from(px[1]) * 255) / af).min(255) as u8;
            px[2] = ((u32::from(px[2]) * 255) / af).min(255) as u8;
        }
    }
    RgbaImage::from_raw(dst_w, dst_h, bytes)
}

fn clamp_to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn decode_jxl_bytes(raw: &[u8], max_edge: u32) -> Option<RgbaImage> {
    let image = jxl_oxide::JxlImage::builder().read(Cursor::new(raw)).ok()?;
    let render = image.render_frame(0).ok()?;
    let fb = render.image_all_channels();
    let width = u32::try_from(fb.width()).ok()?;
    let height = u32::try_from(fb.height()).ok()?;
    let channels = fb.channels();
    if width == 0 || height == 0 || channels == 0 {
        return None;
    }
    let buf = fb.buf();
    let px_count = (width as usize).checked_mul(height as usize)?;
    if buf.len() < px_count.checked_mul(channels)? {
        return None;
    }
    let mut rgba_bytes = Vec::with_capacity(px_count.checked_mul(4)?);
    for chunk in buf.chunks_exact(channels).take(px_count) {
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
    let img = RgbaImage::from_raw(width, height, rgba_bytes)?;
    Some(resize_thumbnail(img, max_edge))
}

fn try_decode_ico_embedded_png(raw: &[u8], max_edge: u32) -> Option<RgbaImage> {
    if raw.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([raw[0], raw[1]]);
    let ico_type = u16::from_le_bytes([raw[2], raw[3]]);
    let count = usize::from(u16::from_le_bytes([raw[4], raw[5]]));
    if reserved != 0 || (ico_type != 1 && ico_type != 2) || count == 0 {
        return None;
    }

    const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    let mut best: Option<(u64, usize, &[u8])> = None;
    for i in 0..count {
        let base = 6usize.checked_add(i.checked_mul(16)?)?;
        let entry = raw.get(base..base.checked_add(16)?)?;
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
        let Some(payload) = raw.get(offset..end) else {
            continue;
        };
        if !payload.starts_with(PNG_MAGIC) {
            continue;
        }
        let area = w.saturating_mul(h);
        if best.is_none_or(|(ba, bs, _)| area > ba || (area == ba && size > bs)) {
            best = Some((area, size, payload));
        }
    }

    let (_, _, payload) = best?;
    let dyn_img: DynamicImage = ImageReader::with_format(Cursor::new(payload), ImageFormat::Png)
        .decode()
        .ok()?;
    Some(resize_thumbnail(dyn_img.into_rgba8(), max_edge))
}

/// 将直通 `RgbaImage` 转换为 Windows `WTSAT_ARGB` 所需的预乘 BGRA8 字节数组。
#[must_use]
pub fn rgba_to_premultiplied_bgra(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::with_capacity((img.width() as usize) * (img.height() as usize) * 4);
    for Rgba([r, g, b, a]) in img.pixels() {
        let a_u = u32::from(*a);
        if a_u == 255 {
            out.extend_from_slice(&[*b, *g, *r, 255]);
        } else if a_u == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let pb = (u32::from(*b) * a_u / 255) as u8;
            let pg = (u32::from(*g) * a_u / 255) as u8;
            let pr = (u32::from(*r) * a_u / 255) as u8;
            out.extend_from_slice(&[pb, pg, pr, *a]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rgba_to_premultiplied_bgra() {
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, Rgba([200, 100, 0, 128]));
        let bgra = rgba_to_premultiplied_bgra(&img);
        assert_eq!(&bgra[0..4], &[0, 0, 255, 255]);
        assert_eq!(bgra[7], 128);
        assert!(bgra[6] >= 99 && bgra[6] <= 101);
        assert!(bgra[5] >= 49 && bgra[5] <= 51);
        assert_eq!(bgra[4], 0);
    }

    #[test]
    fn decodes_real_problematic_formats_if_present() {
        let dir = Path::new(r"D:\viewRS图片集");
        if !dir.is_dir() {
            return;
        }
        let targets = [
            "北宋 张择端《清明上河图》.tif",
            "11_format_targa.tga",
            "12_format_color.ppm",
            "13_format_gray.pgm",
            "14_format_mono.pbm",
            "15_format_anymap.pnm",
            "17_format_real.jxl",
            "10_format_icon.ico",
            "20_vector_compressed.svgz",
        ];
        for name in targets {
            let path = dir.join(name);
            if !path.exists() {
                continue;
            }
            let img = decode_thumbnail_from_path(&path, 256)
                .unwrap_or_else(|| panic!("failed to decode thumbnail for {name}"));
            assert!(img.width() > 0 && img.width() <= 256, "{name}: bad width");
            assert!(
                img.height() > 0 && img.height() <= 256,
                "{name}: bad height"
            );
        }
    }
}
