//! 轻量图片编辑（裁剪 / 翻转 / 调色）与批量格式转换缩放模块（零新增依赖）。

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::RenderImage;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use crate::decoder::{self, DecodedImage};
use crate::i18n::Locale;

/// 支持导出的目标图片格式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
    Bmp,
    Tiff,
    Ico,
    Qoi,
    Tga,
}

impl ExportFormat {
    /// 供导出面板遍历的全部目标格式。
    pub const ALL: &'static [Self] = &[
        Self::Png,
        Self::Jpeg,
        Self::Webp,
        Self::Bmp,
        Self::Tiff,
        Self::Ico,
        Self::Qoi,
        Self::Tga,
    ];

    /// 根据源文件扩展名推导可直接编码保存的格式（只读格式如 SVG/JXL/GIF 返回 `None`）。
    #[must_use]
    pub fn from_source_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "bmp" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            "ico" => Some(Self::Ico),
            "qoi" => Some(Self::Qoi),
            "tga" => Some(Self::Tga),
            _ => None,
        }
    }

    /// 界面显示标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Ico => "ICO",
            Self::Qoi => "QOI",
            Self::Tga => "TGA",
        }
    }

    /// 输出文件扩展名（小写，无前导点）。
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Qoi => "qoi",
            Self::Tga => "tga",
        }
    }

    /// 是否支持质量参数（当前为 JPEG）。
    #[must_use]
    pub const fn supports_quality(self) -> bool {
        matches!(self, Self::Jpeg)
    }

    fn image_format(self) -> ImageFormat {
        match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Webp => ImageFormat::WebP,
            Self::Bmp => ImageFormat::Bmp,
            Self::Tiff => ImageFormat::Tiff,
            Self::Ico => ImageFormat::Ico,
            Self::Qoi => ImageFormat::Qoi,
            Self::Tga => ImageFormat::Tga,
        }
    }
}

/// 导出尺寸缩放预设。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResizePreset {
    /// 保持原尺寸。
    #[default]
    Original,
    /// 按比例缩放（如 `75%` / `50%` / `25%`）。
    Percent(u32),
    /// 限制最长边像素上限（只缩小不放大）。
    MaxEdge(u32),
}

impl ResizePreset {
    /// 界面显示选项。
    pub const ALL: &'static [Self] = &[
        Self::Original,
        Self::Percent(75),
        Self::Percent(50),
        Self::Percent(25),
        Self::MaxEdge(3840),
        Self::MaxEdge(1920),
        Self::MaxEdge(1080),
    ];

    /// 按当前语言返回简短标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Original => locale.pick("原尺寸", "原尺寸", "Original", "元のサイズ"),
            Self::Percent(75) => "75%",
            Self::Percent(50) => "50%",
            Self::Percent(25) => "25%",
            Self::MaxEdge(3840) => "≤3840",
            Self::MaxEdge(1920) => "≤1920",
            Self::MaxEdge(1080) => "≤1080",
            Self::Percent(_) => locale.pick("比例", "比例", "Scale", "比率"),
            Self::MaxEdge(_) => locale.pick("限长", "限長", "Max", "上限"),
        }
    }

    /// 计算等比缩放后的目标宽高（只缩小不放大 `MaxEdge`）。
    #[must_use]
    pub fn target_dimensions(self, src_w: u32, src_h: u32) -> (u32, u32) {
        let w = src_w.max(1);
        let h = src_h.max(1);
        match self {
            Self::Original => (w, h),
            Self::Percent(pct) => {
                let scale = (pct.clamp(1, 200) as f32) / 100.0;
                (
                    ((w as f32 * scale).round() as u32).max(1),
                    ((h as f32 * scale).round() as u32).max(1),
                )
            }
            Self::MaxEdge(max_edge) => {
                let limit = max_edge.max(1);
                let longest = w.max(h);
                if longest <= limit {
                    return (w, h);
                }
                let scale = limit as f32 / longest as f32;
                (
                    ((w as f32 * scale).round() as u32).max(1),
                    ((h as f32 * scale).round() as u32).max(1),
                )
            }
        }
    }
}

/// 导出配置。
#[derive(Clone, Debug)]
pub struct ExportSettings {
    /// 目标格式。
    pub format: ExportFormat,
    /// JPEG 质量（1–100）。
    pub jpeg_quality: u8,
    /// 尺寸缩放预设。
    pub resize: ResizePreset,
    /// 自定义输出目录；`None` 表示导出到源文件所在目录。
    pub output_dir: Option<PathBuf>,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::Png,
            jpeg_quality: 90,
            resize: ResizePreset::Original,
            output_dir: None,
        }
    }
}

/// 裁剪宽高比约束。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CropAspect {
    #[default]
    Free,
    Square,
    Landscape43,
    Landscape169,
    Portrait34,
    Portrait916,
}

impl CropAspect {
    /// 供编辑面板展示的全部比例选项。
    pub const ALL: &'static [Self] = &[
        Self::Free,
        Self::Square,
        Self::Landscape43,
        Self::Landscape169,
        Self::Portrait34,
        Self::Portrait916,
    ];

    /// 按当前语言返回简短标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Free => locale.pick("自由", "自由", "Free", "自由"),
            Self::Square => "1:1",
            Self::Landscape43 => "4:3",
            Self::Landscape169 => "16:9",
            Self::Portrait34 => "3:4",
            Self::Portrait916 => "9:16",
        }
    }

    /// 返回目标 `宽 / 高` 比例，`None` 表示自由比例。
    #[must_use]
    pub const fn ratio(self) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Square => Some(1.0),
            Self::Landscape43 => Some(4.0 / 3.0),
            Self::Landscape169 => Some(16.0 / 9.0),
            Self::Portrait34 => Some(3.0 / 4.0),
            Self::Portrait916 => Some(9.0 / 16.0),
        }
    }
}

/// 归一化裁剪矩形（坐标范围 `[0.0, 1.0]`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for CropRect {
    fn default() -> Self {
        Self::full()
    }
}

impl CropRect {
    /// 完整图像区域（无裁剪）。
    #[must_use]
    pub const fn full() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }

    /// 是否覆盖完整图像（几乎无裁剪）。
    #[must_use]
    pub fn is_full(self) -> bool {
        self.x < 0.002 && self.y < 0.002 && self.w > 0.996 && self.h > 0.996
    }

    /// 将矩形约束到 `[0.0, 1.0]` 并保持最小尺寸 `0.04`。
    #[must_use]
    pub fn clamped(self) -> Self {
        let w = self.w.clamp(0.04, 1.0);
        let h = self.h.clamp(0.04, 1.0);
        let x = self.x.clamp(0.0, 1.0 - w);
        let y = self.y.clamp(0.0, 1.0 - h);
        Self { x, y, w, h }
    }

    /// 生成在指定图片宽高下居中的最大指定比例裁剪框。
    #[must_use]
    pub fn centered_for_aspect(aspect: CropAspect, img_w: u32, img_h: u32) -> Self {
        let Some(target_ratio) = aspect.ratio() else {
            return Self::full();
        };
        let iw = img_w.max(1) as f32;
        let ih = img_h.max(1) as f32;
        let img_ratio = iw / ih;
        if img_ratio > target_ratio {
            let w = (target_ratio / img_ratio).clamp(0.04, 1.0);
            Self {
                x: (1.0 - w) * 0.5,
                y: 0.0,
                w,
                h: 1.0,
            }
        } else {
            let h = (img_ratio / target_ratio).clamp(0.04, 1.0);
            Self {
                x: 0.0,
                y: (1.0 - h) * 0.5,
                w: 1.0,
                h,
            }
        }
    }

    /// 将归一化矩形转换为整数像素裁剪框 `(x, y, width, height)`。
    #[must_use]
    pub fn to_pixel_rect(self, img_w: u32, img_h: u32) -> (u32, u32, u32, u32) {
        let c = self.clamped();
        let iw = img_w.max(1);
        let ih = img_h.max(1);
        let x = ((c.x * iw as f32).round() as u32).min(iw - 1);
        let y = ((c.y * ih as f32).round() as u32).min(ih - 1);
        let w = ((c.w * iw as f32).round() as u32).clamp(1, iw - x);
        let h = ((c.h * ih as f32).round() as u32).clamp(1, ih - y);
        (x, y, w, h)
    }
}

/// 轻量编辑参数集合。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EditAdjustments {
    /// 水平翻转。
    pub flip_h: bool,
    /// 垂直翻转。
    pub flip_v: bool,
    /// 亮度（`-100..=100`）。
    pub brightness: i32,
    /// 对比度（`-100..=100`）。
    pub contrast: i32,
    /// 饱和度（`-100..=100`）。
    pub saturation: i32,
    /// 灰度模式。
    pub grayscale: bool,
    /// 反色模式。
    pub invert: bool,
    /// 当前裁剪比例。
    pub crop_aspect: CropAspect,
    /// 当前裁剪框。
    pub crop: CropRect,
}

impl EditAdjustments {
    /// 是否尚未做任何编辑改动。
    #[allow(dead_code)]
    #[must_use]
    pub fn is_identity(&self) -> bool {
        !self.flip_h
            && !self.flip_v
            && self.brightness == 0
            && self.contrast == 0
            && self.saturation == 0
            && !self.grayscale
            && !self.invert
            && self.crop.is_full()
    }

    /// 仅重置调色与翻转（保留裁剪）。
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }
}

/// 对源图像应用完整编辑参数（可选是否执行裁剪）。
#[must_use]
pub fn apply_edits(src: &RgbaImage, edits: &EditAdjustments, include_crop: bool) -> RgbaImage {
    let mut img = src.clone();

    // 先翻转再裁剪，使裁剪框坐标作用在编辑弹窗预览（已翻转）的像素上。
    if edits.flip_h {
        img = imageops::flip_horizontal(&img);
    }
    if edits.flip_v {
        img = imageops::flip_vertical(&img);
    }
    if include_crop && !edits.crop.is_full() {
        let (x, y, w, h) = edits.crop.to_pixel_rect(img.width(), img.height());
        img = imageops::crop_imm(&img, x, y, w, h).to_image();
    }
    if edits.brightness != 0 {
        let delta = ((edits.brightness.clamp(-100, 100) as f32) * 1.2).round() as i32;
        img = imageops::brighten(&img, delta);
    }
    if edits.contrast != 0 {
        img = imageops::contrast(&img, edits.contrast.clamp(-100, 100) as f32 * 0.8);
    }
    if edits.saturation != 0 && !edits.grayscale {
        apply_saturation(&mut img, edits.saturation.clamp(-100, 100));
    }
    if edits.grayscale {
        let alpha_src = img.clone();
        let gray = imageops::grayscale(&img);
        img = DynamicImage::ImageLuma8(gray).into_rgba8();
        for (dst_px, orig_px) in img.pixels_mut().zip(alpha_src.pixels()) {
            dst_px[3] = orig_px[3];
        }
    }
    if edits.invert {
        for px in img.pixels_mut() {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
    }
    img
}

/// 生成编辑弹窗专用的轻量实时预览图（不含裁剪，裁剪框以遮罩叠加交互）。
#[must_use]
pub fn build_editor_preview(
    base_rgba: &RgbaImage,
    edits: &EditAdjustments,
    max_edge: u32,
) -> Arc<RenderImage> {
    let base = if base_rgba.width().max(base_rgba.height()) > max_edge.max(1) {
        let (tw, th) = ResizePreset::MaxEdge(max_edge.max(1))
            .target_dimensions(base_rgba.width(), base_rgba.height());
        imageops::resize(base_rgba, tw, th, FilterType::Triangle)
    } else {
        base_rgba.clone()
    };
    let adjusted = apply_edits(&base, edits, false);
    let decoded = DecodedImage::from_rgba(adjusted, "PREVIEW".to_owned());
    decoded.render_image
}

fn apply_saturation(img: &mut RgbaImage, saturation: i32) {
    let factor = 1.0 + (saturation as f32) / 100.0;
    for px in img.pixels_mut() {
        let r = f32::from(px[0]);
        let g = f32::from(px[1]);
        let b = f32::from(px[2]);
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        px[0] = (lum + (r - lum) * factor).round().clamp(0.0, 255.0) as u8;
        px[1] = (lum + (g - lum) * factor).round().clamp(0.0, 255.0) as u8;
        px[2] = (lum + (b - lum) * factor).round().clamp(0.0, 255.0) as u8;
    }
}

/// 构造唯一不覆盖原图的导出文件路径。
#[must_use]
pub fn unique_export_path(src_path: &Path, settings: &ExportSettings, edited: bool) -> PathBuf {
    let dir = settings
        .output_dir
        .as_deref()
        .or_else(|| src_path.parent())
        .unwrap_or_else(|| Path::new("."));
    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    let ext = settings.format.extension();
    let suffix = if edited { "_edited" } else { "" };

    let primary = dir.join(format!("{stem}{suffix}.{ext}"));
    if !primary.exists() {
        return primary;
    }
    for n in 2..10_000u32 {
        let candidate = dir.join(format!("{stem}{suffix}_{n}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    // 绝不返回已存在的 `_copy` 路径：继续探测 `_copy` / `_copy_N` 直到找到空位。
    let copy_stem = format!("{stem}{suffix}_copy");
    let copy_primary = dir.join(format!("{copy_stem}.{ext}"));
    if !copy_primary.exists() {
        return copy_primary;
    }
    let mut copy_idx = 2u64;
    loop {
        let candidate = dir.join(format!("{copy_stem}_{copy_idx}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        copy_idx += 1;
    }
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_sibling_path(dest: &Path, tag: &str) -> PathBuf {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = dest.file_name().and_then(|s| s.to_str()).unwrap_or("image");
    let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    parent.join(format!(".{name}.{tag}-{pid}-{nanos}-{counter}"))
}

fn create_temp_file(dest: &Path) -> Result<(PathBuf, File), String> {
    for _ in 0..32 {
        let path = unique_sibling_path(dest, "tmp");
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("创建临时输出文件失败：{err}")),
        }
    }
    Err("无法创建唯一的临时输出文件".to_owned())
}

/// 先写入同目录临时文件、刷新并同步，再直接重命名替换目标；失败时删除临时文件且不触碰目标。
fn write_file_atomically<F>(dest: &Path, write: F) -> Result<(), String>
where
    F: FnOnce(&mut BufWriter<File>) -> Result<(), String>,
{
    let (temp_path, temp_file) = create_temp_file(dest)?;
    let mut writer = BufWriter::new(temp_file);
    let encoded = write(&mut writer).and_then(|()| {
        writer
            .flush()
            .map_err(|err| format!("刷新输出文件失败：{err}"))?;
        writer
            .get_ref()
            .sync_all()
            .map_err(|err| format!("同步输出文件失败：{err}"))
    });
    // 关闭临时文件句柄后再替换目标（Windows 上已打开文件无法被重命名覆盖）。
    drop(writer);
    if let Err(err) = encoded {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, dest) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!("替换输出文件失败：{err}"));
    }
    Ok(())
}

/// 将 `RgbaImage` 按导出配置缩放并编码写入目标文件（先写入临时文件、刷新并同步，再原子替换目标）。
pub fn encode_image_to_path(
    rgba: &RgbaImage,
    dest: &Path,
    settings: &ExportSettings,
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("创建输出目录失败：{err}"))?;
    }

    let (mut tw, mut th) = settings
        .resize
        .target_dimensions(rgba.width(), rgba.height());
    if settings.format == ExportFormat::Ico && tw.max(th) > 256 {
        (tw, th) = ResizePreset::MaxEdge(256).target_dimensions(tw, th);
    }

    let working = if (tw, th) != (rgba.width(), rgba.height()) {
        imageops::resize(rgba, tw, th, FilterType::Lanczos3)
    } else {
        rgba.clone()
    };

    write_file_atomically(dest, |writer| match settings.format {
        ExportFormat::Jpeg => {
            let rgb = composite_over_white(&working);
            let mut enc =
                JpegEncoder::new_with_quality(writer, settings.jpeg_quality.clamp(1, 100));
            enc.encode_image(&rgb)
                .map_err(|err| format!("JPEG 编码失败：{err}"))
        }
        ExportFormat::Webp => {
            let enc = WebPEncoder::new_lossless(writer);
            enc.encode(
                working.as_raw(),
                working.width(),
                working.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|err| format!("WebP 编码失败：{err}"))
        }
        fmt => DynamicImage::ImageRgba8(working)
            .write_to(writer, fmt.image_format())
            .map_err(|err| format!("{} 编码失败：{err}", fmt.label())),
    })
}

/// 批量导出结果：成功数量、最后写入路径与逐文件失败列表。
#[derive(Clone, Debug)]
pub struct BatchExportResult {
    pub exported_count: usize,
    pub last_path: PathBuf,
    pub failures: Vec<(PathBuf, String)>,
}

/// 批量导出多张图片（阻塞调用，应在后台线程执行）；单个文件失败时继续处理其余图片。
pub fn batch_export(
    targets: &[(PathBuf, Option<RgbaImage>)],
    settings: &ExportSettings,
    edited_flag: bool,
) -> Result<BatchExportResult, String> {
    if targets.is_empty() {
        return Err("没有可导出的图片".to_owned());
    }
    let mut last_path = PathBuf::new();
    let mut exported_count = 0usize;
    let mut failures = Vec::new();

    for (path, preloaded_rgba) in targets {
        match export_single_target(path, preloaded_rgba.as_ref(), settings, edited_flag) {
            Ok(dest) => {
                last_path = dest;
                exported_count += 1;
            }
            Err(err) => failures.push((path.clone(), err)),
        }
    }

    if exported_count == 0 {
        return Err(format!(
            "全部 {} 张图片导出失败：{}",
            failures.len(),
            failures
                .iter()
                .map(|(path, err)| format!("{}：{err}", path.display()))
                .collect::<Vec<_>>()
                .join("；")
        ));
    }

    Ok(BatchExportResult {
        exported_count,
        last_path,
        failures,
    })
}

fn export_single_target(
    path: &Path,
    preloaded_rgba: Option<&RgbaImage>,
    settings: &ExportSettings,
    edited_flag: bool,
) -> Result<PathBuf, String> {
    let rgba = match preloaded_rgba {
        Some(buf) => buf.clone(),
        None => decoder::decode_file_full(path)
            .map_err(|err| format!("读取 {} 失败：{err}", path.display()))?
            .to_rgba_image(),
    };
    let dest = unique_export_path(path, settings, edited_flag);
    encode_image_to_path(&rgba, &dest, settings)?;
    Ok(dest)
}

fn composite_over_white(src: &RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(src.width(), src.height());
    for (x, y, px) in src.enumerate_pixels() {
        let Rgba([r, g, b, a]) = *px;
        if a == 255 {
            out.put_pixel(x, y, Rgb([r, g, b]));
        } else {
            let alpha = f32::from(a) / 255.0;
            let nr = (f32::from(r) * alpha + 255.0 * (1.0 - alpha))
                .round()
                .clamp(0.0, 255.0) as u8;
            let ng = (f32::from(g) * alpha + 255.0 * (1.0 - alpha))
                .round()
                .clamp(0.0, 255.0) as u8;
            let nb = (f32::from(b) * alpha + 255.0 * (1.0 - alpha))
                .round()
                .clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Rgb([nr, ng, nb]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_presets_preserve_aspect_and_do_not_upscale() {
        assert_eq!(
            ResizePreset::Original.target_dimensions(800, 600),
            (800, 600)
        );
        assert_eq!(
            ResizePreset::Percent(50).target_dimensions(800, 600),
            (400, 300)
        );
        assert_eq!(
            ResizePreset::MaxEdge(1920).target_dimensions(800, 600),
            (800, 600)
        );
        assert_eq!(
            ResizePreset::MaxEdge(1080).target_dimensions(2160, 1080),
            (1080, 540)
        );
    }

    #[test]
    fn crop_rect_clamps_and_converts_to_pixels() {
        let sq = CropRect::centered_for_aspect(CropAspect::Square, 200, 100);
        let (x, y, w, h) = sq.to_pixel_rect(200, 100);
        assert_eq!((x, y, w, h), (50, 0, 100, 100));

        let out_of_bounds = CropRect {
            x: -0.5,
            y: 0.9,
            w: 0.8,
            h: 0.5,
        }
        .clamped();
        assert!(out_of_bounds.x >= 0.0);
        assert!(out_of_bounds.x + out_of_bounds.w <= 1.0001);
        assert!(out_of_bounds.y + out_of_bounds.h <= 1.0001);
    }

    #[test]
    fn apply_edits_flips_crops_and_adjusts_pixels() {
        let mut src = RgbaImage::from_pixel(4, 2, Rgba([100, 50, 25, 255]));
        src.put_pixel(0, 0, Rgba([200, 0, 0, 255]));
        let edits = EditAdjustments {
            flip_h: true,
            invert: true,
            ..EditAdjustments::default()
        };
        let out = apply_edits(&src, &edits, true);
        // (0,0) flips to (3,0), then red (200,0,0) inverts to (55,255,255)
        assert_eq!(*out.get_pixel(3, 0), Rgba([55, 255, 255, 255]));
    }

    #[test]
    fn apply_edits_flips_before_cropping_horizontally() {
        let mut src = RgbaImage::from_pixel(4, 2, Rgba([0, 0, 255, 255]));
        for y in 0..2 {
            for x in 0..2 {
                src.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        let edits = EditAdjustments {
            flip_h: true,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 1.0,
            },
            ..EditAdjustments::default()
        };
        let out = apply_edits(&src, &edits, true);
        assert_eq!(out.dimensions(), (2, 2));
        // 水平翻转后蓝色位于左侧，裁剪左半部分应保留蓝色像素。
        assert_eq!(*out.get_pixel(0, 0), Rgba([0, 0, 255, 255]));
        assert_eq!(*out.get_pixel(1, 1), Rgba([0, 0, 255, 255]));
    }

    #[test]
    fn apply_edits_flips_before_cropping_vertically() {
        let mut src = RgbaImage::from_pixel(2, 4, Rgba([0, 0, 255, 255]));
        for y in 0..2 {
            for x in 0..2 {
                src.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            }
        }
        let edits = EditAdjustments {
            flip_v: true,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 0.5,
            },
            ..EditAdjustments::default()
        };
        let out = apply_edits(&src, &edits, true);
        assert_eq!(out.dimensions(), (2, 2));
        // 垂直翻转后蓝色位于上方，裁剪上半部分应保留蓝色像素。
        assert_eq!(*out.get_pixel(0, 0), Rgba([0, 0, 255, 255]));
        assert_eq!(*out.get_pixel(1, 1), Rgba([0, 0, 255, 255]));
    }

    #[test]
    fn atomic_save_preserves_existing_file_on_encode_failure() {
        let dir = std::env::temp_dir().join(format!("viewrs-atomic-fail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let dest = dir.join("existing.png");
        fs::write(&dest, b"original-bytes").expect("seed dest");

        let err = write_file_atomically(&dest, |writer| {
            std::io::Write::write_all(writer, b"partial-encoded-bytes")
                .map_err(|e| e.to_string())?;
            Err("simulated encode failure".to_owned())
        })
        .expect_err("encode failure must propagate");
        assert!(err.contains("simulated encode failure"));
        assert_eq!(fs::read(&dest).expect("read dest"), b"original-bytes");
        let leftovers = fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(|entry| entry.ok())
            .count();
        assert_eq!(leftovers, 1, "temp file must be removed on failure");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_export_path_never_overwrites_existing_file() {
        let dir = std::env::temp_dir().join(format!("viewrs-export-uniq-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let src = dir.join("photo.png");
        fs::write(&src, b"dummy").expect("write");

        let settings = ExportSettings {
            format: ExportFormat::Png,
            output_dir: Some(dir.clone()),
            ..ExportSettings::default()
        };
        let p1 = unique_export_path(&src, &settings, false);
        assert_eq!(p1.file_name().and_then(|s| s.to_str()), Some("photo_2.png"));

        let p2 = unique_export_path(&src, &settings, true);
        assert_eq!(
            p2.file_name().and_then(|s| s.to_str()),
            Some("photo_edited.png")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_export_skips_corrupt_file_and_records_failure() {
        let dir = std::env::temp_dir().join(format!("viewrs-batch-export-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let out_dir = dir.join("out");
        fs::create_dir_all(&out_dir).expect("mkdir out");

        let first = dir.join("first.png");
        let second = dir.join("second.png");
        let corrupt = dir.join("corrupt.png");
        let pixel = RgbaImage::from_pixel(8, 6, Rgba([10, 20, 30, 255]));
        pixel.save(&first).expect("save first");
        pixel.save(&second).expect("save second");
        fs::write(&corrupt, b"not a valid image").expect("write corrupt");

        let settings = ExportSettings {
            format: ExportFormat::Png,
            output_dir: Some(out_dir.clone()),
            ..ExportSettings::default()
        };
        let targets = vec![(first, None), (corrupt.clone(), None), (second, None)];
        let result =
            batch_export(&targets, &settings, false).expect("batch export partial success");

        assert_eq!(result.exported_count, 2);
        assert_eq!(result.failures.len(), 1);
        assert_eq!(result.failures[0].0, corrupt);
        assert_eq!(result.last_path, out_dir.join("second.png"));
        assert!(out_dir.join("first.png").exists());
        assert!(out_dir.join("second.png").exists());
        assert_eq!(
            fs::read_dir(&out_dir).expect("read out dir").count(),
            2,
            "only valid images should be exported"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn encodes_png_jpeg_webp_and_ico_files() {
        let dir = std::env::temp_dir().join(format!("viewrs-encode-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let src = RgbaImage::from_pixel(32, 24, Rgba([30, 120, 220, 255]));

        for fmt in [
            ExportFormat::Png,
            ExportFormat::Jpeg,
            ExportFormat::Webp,
            ExportFormat::Ico,
        ] {
            let dest = dir.join(format!("out.{}", fmt.extension()));
            let settings = ExportSettings {
                format: fmt,
                jpeg_quality: 85,
                resize: ResizePreset::Original,
                output_dir: Some(dir.clone()),
            };
            encode_image_to_path(&src, &dest, &settings).expect("encode image");
            assert!(fs::metadata(&dest).expect("meta").len() > 0);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
