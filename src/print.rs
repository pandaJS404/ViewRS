//! 跨平台现代图片打印模块（零 `unsafe`，防命令注入）。
//!
//! - 提供统一的打印参数模型（`PrintSettings`）、打印机列表枚举（`list_printers`）
//!   以及所见即所得的纸张排版合成（`render_print_page_image`），同时驱动内置打印预览弹窗
//!   与实际打印输出，彻底避免 Windows 11 经典 WIA 向导横图裁切、英文按钮与样式陈旧问题。
//! - 所有外部命令均通过环境变量或直接 argv 传递参数，严禁拼接 shell 字符串。

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use image::{ImageFormat, Rgba, RgbaImage, imageops};
use thiserror::Error;

use crate::decoder::Rotation;
use crate::i18n::{Locale, TextKey};

static TEMP_PRINT_SEQ: AtomicU64 = AtomicU64::new(0);

/// 打印纸张规格。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaperSize {
    #[default]
    A4,
    A3,
    Letter,
}

impl PaperSize {
    /// 返回全部可选纸张规格。
    pub const ALL: [Self; 3] = [Self::A4, Self::A3, Self::Letter];

    /// 返回面向用户的简洁中文标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "Letter",
        }
    }

    /// 返回纵向状态下的物理宽高（毫米）。
    #[must_use]
    pub const fn portrait_mm(self) -> (f32, f32) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::A3 => (297.0, 420.0),
            Self::Letter => (215.9, 279.4),
        }
    }

    /// 返回对应的 .NET `PaperKind` 名称（与用户可见标签一致）。
    #[cfg(target_os = "windows")]
    #[must_use]
    pub const fn dotnet_paper_name(self) -> &'static str {
        self.label()
    }

    /// 返回对应的 CUPS media 名称（与用户可见标签一致）。
    #[must_use]
    pub const fn cups_media(self) -> &'static str {
        self.label()
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::A4 => "a4",
            Self::A3 => "a3",
            Self::Letter => "letter",
        }
    }

    /// 从 `settings.ini` 键名解析纸张规格（未知值安全回退默认）。
    #[must_use]
    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "a3" => Self::A3,
            "letter" => Self::Letter,
            _ => Self::A4,
        }
    }
}

/// 打印纸张方向。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintOrientation {
    /// 自动按每张图片的宽高比匹配最佳方向（批量打印横竖混排强烈推荐）。
    #[default]
    Auto,
    Portrait,
    Landscape,
}

impl PrintOrientation {
    /// 返回全部可选方向选项。
    pub const ALL: [Self; 3] = [Self::Auto, Self::Portrait, Self::Landscape];

    /// 根据图片宽高比自动推荐最不易裁切的方向。
    #[must_use]
    pub const fn auto_for_image(width: u32, height: u32) -> Self {
        if width > height {
            Self::Landscape
        } else {
            Self::Portrait
        }
    }

    /// 解析为具体纸张方向（`Auto` 时按图片宽高比决定）。
    #[must_use]
    pub const fn resolve_for_image(self, width: u32, height: u32) -> Self {
        match self {
            Self::Auto => Self::auto_for_image(width, height),
            Self::Portrait => Self::Portrait,
            Self::Landscape => Self::Landscape,
        }
    }

    /// 按当前语言返回简洁标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Auto => locale.t(TextKey::CommonAuto),
            Self::Portrait => locale.t(TextKey::PrintPortrait),
            Self::Landscape => locale.t(TextKey::PrintLandscape),
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
        }
    }

    /// 从 `settings.ini` 键名解析方向（未知值安全回退默认）。
    #[must_use]
    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "portrait" => Self::Portrait,
            "landscape" => Self::Landscape,
            _ => Self::Auto,
        }
    }
}

/// 图片在纸张内容区内的适配模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintFit {
    /// 完整适合页面（默认，绝不裁切图表或文字）。
    #[default]
    Contain,
    /// 填充整个内容区（可能会裁切超出部分）。
    Cover,
}

impl PrintFit {
    /// 按当前语言返回简洁标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Contain => locale.t(TextKey::PrintFitPage),
            Self::Cover => locale.t(TextKey::PrintFillPage),
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Contain => "contain",
            Self::Cover => "cover",
        }
    }

    /// 从 `settings.ini` 键名解析适配模式（未知值安全回退默认）。
    #[must_use]
    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cover" => Self::Cover,
            _ => Self::Contain,
        }
    }
}

/// 纸张页边距预设。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintMargin {
    /// 正常边距（12 mm）。
    #[default]
    Normal,
    /// 窄边距（6 mm）。
    Narrow,
    /// 无边距（0 mm）。
    None,
}

impl PrintMargin {
    /// 返回全部可选页边距预设。
    pub const ALL: [Self; 3] = [Self::Normal, Self::Narrow, Self::None];

    /// 按当前语言返回简洁标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Normal => locale.t(TextKey::PrintMarginNormal),
            Self::Narrow => locale.t(TextKey::PrintMarginNarrow),
            Self::None => locale.t(TextKey::CommonNone),
        }
    }

    /// 返回四周边距毫米数。
    #[must_use]
    pub const fn mm(self) -> f32 {
        match self {
            Self::Normal => 12.0,
            Self::Narrow => 6.0,
            Self::None => 0.0,
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Narrow => "narrow",
            Self::None => "none",
        }
    }

    /// 从 `settings.ini` 键名解析页边距（未知值安全回退默认）。
    #[must_use]
    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "narrow" => Self::Narrow,
            "none" => Self::None,
            _ => Self::Normal,
        }
    }
}

/// 打印色彩模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintColorMode {
    /// 自动（保留原色，由打印机驱动决定）。
    #[default]
    Auto,
    /// 彩色打印。
    Color,
    /// 黑白灰度打印（排版阶段转为灰度，节省彩墨且所见即所得）。
    Grayscale,
}

impl PrintColorMode {
    /// 返回全部可选色彩模式。
    pub const ALL: [Self; 3] = [Self::Auto, Self::Color, Self::Grayscale];

    /// 按当前语言返回简洁标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Auto => locale.t(TextKey::CommonAuto),
            Self::Color => locale.t(TextKey::PrintColorModeColor),
            Self::Grayscale => locale.t(TextKey::PrintColorModeMono),
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Color => "color",
            Self::Grayscale => "gray",
        }
    }

    /// 从 `settings.ini` 键名解析色彩模式（未知值安全回退默认）。
    #[must_use]
    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "color" => Self::Color,
            "gray" | "grayscale" | "bw" => Self::Grayscale,
            _ => Self::Auto,
        }
    }
}

/// 双面打印模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintDuplex {
    /// 单面打印（默认）。
    #[default]
    Simplex,
    /// 双面长边翻转（适合纵向书籍/文档）。
    LongEdge,
    /// 双面短边翻转（适合横向翻页）。
    ShortEdge,
}

impl PrintDuplex {
    /// 返回全部可选双面模式。
    pub const ALL: [Self; 3] = [Self::Simplex, Self::LongEdge, Self::ShortEdge];

    /// 按当前语言返回简洁标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Simplex => locale.t(TextKey::PrintDuplexOneSided),
            Self::LongEdge => locale.t(TextKey::PrintDuplexLongEdge),
            Self::ShortEdge => locale.t(TextKey::PrintDuplexShortEdge),
        }
    }

    /// 返回 CUPS `sides=` 参数值。
    #[must_use]
    pub const fn cups_sides(self) -> &'static str {
        match self {
            Self::Simplex => "one-sided",
            Self::LongEdge => "two-sided-long-edge",
            Self::ShortEdge => "two-sided-short-edge",
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Simplex => "simplex",
            Self::LongEdge => "long",
            Self::ShortEdge => "short",
        }
    }

    /// 从 `settings.ini` 键名解析双面模式（未知值安全回退默认）。
    #[must_use]
    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "long" | "long-edge" => Self::LongEdge,
            "short" | "short-edge" => Self::ShortEdge,
            _ => Self::Simplex,
        }
    }
}

/// 完整打印设置（驱动内置打印预览与实际打印输出）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintSettings {
    /// 目标打印机名称；`None` 表示系统默认打印机。
    pub printer: Option<String>,
    /// 纸张方向。
    pub orientation: PrintOrientation,
    /// 纸张规格。
    pub paper: PaperSize,
    /// 图片适配方式。
    pub fit: PrintFit,
    /// 页边距预设。
    pub margin: PrintMargin,
    /// 色彩模式。
    pub color_mode: PrintColorMode,
    /// 双面打印模式。
    pub duplex: PrintDuplex,
    /// 打印份数（`1..=99`）。
    pub copies: u8,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            printer: None,
            orientation: PrintOrientation::Auto,
            paper: PaperSize::A4,
            fit: PrintFit::Contain,
            margin: PrintMargin::Normal,
            color_mode: PrintColorMode::Auto,
            duplex: PrintDuplex::Simplex,
            copies: 1,
        }
    }
}

impl PrintSettings {
    /// 返回应用指定图片解析方向后的纸张物理宽高（毫米）。
    #[must_use]
    pub const fn sheet_mm_for_image(&self, img_w: u32, img_h: u32) -> (f32, f32) {
        let (w, h) = self.paper.portrait_mm();
        match self.orientation.resolve_for_image(img_w, img_h) {
            PrintOrientation::Landscape => (h, w),
            PrintOrientation::Auto | PrintOrientation::Portrait => (w, h),
        }
    }
}

/// 预览或排版所需的归一化纸张与图片几何信息（单位：逻辑像素）。
#[derive(Clone, Copy, Debug)]
pub struct PreviewLayout {
    pub sheet_w: f32,
    pub sheet_h: f32,
    pub margin_px: f32,
    pub draw_x: f32,
    pub draw_y: f32,
    pub draw_w: f32,
    pub draw_h: f32,
}

/// 计算纸张及图片在指定预览区域内的等比居中排版。
#[must_use]
pub fn compute_preview_layout(
    img_w: u32,
    img_h: u32,
    settings: &PrintSettings,
    box_w: f32,
    box_h: f32,
) -> PreviewLayout {
    let (mm_w, mm_h) = settings.sheet_mm_for_image(img_w, img_h);
    let scale_sheet = (box_w / mm_w).min(box_h / mm_h).max(0.01);
    let sheet_w = mm_w * scale_sheet;
    let sheet_h = mm_h * scale_sheet;
    let margin_px = (settings.margin.mm() * scale_sheet)
        .min(sheet_w * 0.4)
        .min(sheet_h * 0.4);
    let content_w = (sheet_w - margin_px * 2.0).max(1.0);
    let content_h = (sheet_h - margin_px * 2.0).max(1.0);

    let iw = img_w.max(1) as f32;
    let ih = img_h.max(1) as f32;
    let img_scale = match settings.fit {
        PrintFit::Contain => (content_w / iw).min(content_h / ih),
        PrintFit::Cover => (content_w / iw).max(content_h / ih),
    };
    let draw_w = iw * img_scale;
    let draw_h = ih * img_scale;
    let draw_x = (content_w - draw_w) * 0.5;
    let draw_y = (content_h - draw_h) * 0.5;

    PreviewLayout {
        sheet_w,
        sheet_h,
        margin_px,
        draw_x,
        draw_y,
        draw_w,
        draw_h,
    }
}

/// 按所选纸张、方向、边距与适配方式合成一张白底高清整页打印图像。
///
/// 实际打印时直接将整页图像 1:1 铺满纸张输出，彻底避免驱动自行旋转或裁切。
#[must_use]
pub fn render_print_page_image(src: &RgbaImage, settings: &PrintSettings) -> RgbaImage {
    // 150 DPI 兼顾清晰度与快速渲染/极小内存占用（A4 约 1240×1754 px）
    const TARGET_DPI: f32 = 150.0;
    const MM_PER_INCH: f32 = 25.4;

    let (mm_w, mm_h) = settings.sheet_mm_for_image(src.width(), src.height());
    let sheet_w = ((mm_w / MM_PER_INCH) * TARGET_DPI).round().max(64.0) as u32;
    let sheet_h = ((mm_h / MM_PER_INCH) * TARGET_DPI).round().max(64.0) as u32;
    let margin_px = ((settings.margin.mm() / MM_PER_INCH) * TARGET_DPI)
        .round()
        .max(0.0) as u32;
    let margin_x = margin_px.min(sheet_w / 3);
    let margin_y = margin_px.min(sheet_h / 3);
    let content_w = (sheet_w.saturating_sub(margin_x * 2)).max(1);
    let content_h = (sheet_h.saturating_sub(margin_y * 2)).max(1);

    let mut page = RgbaImage::from_pixel(sheet_w, sheet_h, Rgba([255, 255, 255, 255]));
    let iw = src.width().max(1) as f32;
    let ih = src.height().max(1) as f32;
    let cw = content_w as f32;
    let ch = content_h as f32;

    match settings.fit {
        PrintFit::Contain => {
            let scale = (cw / iw).min(ch / ih);
            let target_w = (iw * scale).round().max(1.0) as u32;
            let target_h = (ih * scale).round().max(1.0) as u32;
            let resized = imageops::resize(src, target_w, target_h, imageops::FilterType::Lanczos3);
            let dst_x = margin_x + (content_w.saturating_sub(target_w)) / 2;
            let dst_y = margin_y + (content_h.saturating_sub(target_h)) / 2;
            imageops::overlay(&mut page, &resized, i64::from(dst_x), i64::from(dst_y));
        }
        PrintFit::Cover => {
            // 先按目标宽高比居中裁切源图，再直接缩放裁切区域到内容区大小，
            // 避免先放大整张全景图产生数百 MiB 的中间缓冲。
            let src_w = src.width().max(1);
            let src_h = src.height().max(1);
            let src_aspect = f64::from(src_w) / f64::from(src_h);
            let target_aspect = cw as f64 / ch as f64;
            let (crop_w, crop_h) = if src_aspect > target_aspect {
                let w = (f64::from(src_h) * target_aspect)
                    .round()
                    .clamp(1.0, f64::from(src_w)) as u32;
                (w, src_h)
            } else {
                let h = (f64::from(src_w) / target_aspect)
                    .round()
                    .clamp(1.0, f64::from(src_h)) as u32;
                (src_w, h)
            };
            let crop_x = (src_w - crop_w) / 2;
            let crop_y = (src_h - crop_h) / 2;
            let cropped = imageops::crop_imm(src, crop_x, crop_y, crop_w, crop_h).to_image();
            let resized = imageops::resize(
                &cropped,
                content_w,
                content_h,
                imageops::FilterType::Lanczos3,
            );
            imageops::overlay(
                &mut page,
                &resized,
                i64::from(margin_x),
                i64::from(margin_y),
            );
        }
    }

    if settings.color_mode == PrintColorMode::Grayscale {
        for pixel in page.pixels_mut() {
            let luma = (0.299 * f32::from(pixel[0])
                + 0.587 * f32::from(pixel[1])
                + 0.114 * f32::from(pixel[2]))
            .round()
            .clamp(0.0, 255.0) as u8;
            pixel[0] = luma;
            pixel[1] = luma;
            pixel[2] = luma;
        }
    }

    page
}

/// 枚举本机已安装的打印机名称及默认打印机。
pub fn list_printers() -> (Vec<String>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Drawing; [System.Drawing.Printing.PrinterSettings]::InstalledPrinters | ForEach-Object { $_ }; Write-Output '<<<DEFAULT>>>'; (New-Object System.Drawing.Printing.PrinterSettings).PrinterName";
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW);
        let Ok(output) = cmd.output() else {
            return (Vec::new(), None);
        };
        if !output.status.success() {
            return (Vec::new(), None);
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut printers = Vec::new();
        let mut default_printer = None;
        let mut in_default = false;
        for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if line == "<<<DEFAULT>>>" {
                in_default = true;
                continue;
            }
            if in_default {
                if default_printer.is_none() {
                    default_printer = Some(line.to_owned());
                }
            } else {
                printers.push(line.to_owned());
            }
        }
        if default_printer.is_none() {
            default_printer = printers.first().cloned();
        }
        (printers, default_printer)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let mut printers = Vec::new();
        let mut default_printer = None;
        if let Ok(output) = Command::new("lpstat").arg("-a").output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if let Some(name) = line.split_whitespace().next()
                    && !name.is_empty()
                {
                    printers.push(name.to_owned());
                }
            }
        }
        if let Ok(output) = Command::new("lpstat").arg("-d").output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(name) = text.split(':').nth(1).map(str::trim)
                && !name.is_empty()
            {
                default_printer = Some(name.to_owned());
            }
        }
        if default_printer.is_none() {
            default_printer = printers.first().cloned();
        }
        (printers, default_printer)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        (Vec::new(), None)
    }
}

/// 打印流程错误类型。
#[derive(Debug, Error)]
pub enum PrintError {
    /// 当前未打开任何图片。
    #[error("当前没有可打印的图片")]
    NoImage,

    /// 写入临时 PNG 文件失败。
    #[error("准备打印临时文件失败：{0}")]
    TempFileWrite(String),

    /// 未检测到系统打印命令。
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    #[error("{0}")]
    CommandUnavailable(String),

    /// 系统打印命令执行失败。
    #[error("系统打印失败：{0}")]
    CommandFailed(String),
}

/// 创建一个本进程独占的临时打印目录（`create_dir` 遇到已存在则换名重试）。
fn ensure_temp_print_dir() -> std::io::Result<PathBuf> {
    let mut last_err = None;
    for _ in 0..32 {
        let seq = TEMP_PRINT_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("viewrs-print-{pid}-{nanos}-{seq}"));
        let created = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = std::fs::DirBuilder::new();
                builder.mode(0o700);
                builder.create(&dir)
            }
            #[cfg(not(unix))]
            {
                std::fs::create_dir(&dir)
            }
        };
        match created {
            Ok(()) => return Ok(dir),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(err);
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "无法创建唯一的临时打印目录",
        )
    }))
}

fn next_temp_print_path_in(dir: &Path) -> PathBuf {
    let seq = TEMP_PRINT_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    dir.join(format!("viewrs-print-{pid}-{seq}.png"))
}

/// 构造唯一临时打印文件路径（位于每进程独立的系统临时子目录）。
#[cfg(test)]
pub fn make_temp_print_path() -> PathBuf {
    let dir = ensure_temp_print_dir().expect("创建临时打印目录");
    next_temp_print_path_in(&dir)
}

/// 以 `create_new` 在进程专属子目录内写入临时 PNG，避免覆盖 `/tmp` 中预置的符号链接。
fn write_temp_print_png(page: &RgbaImage, dir: &Path) -> Result<PathBuf, PrintError> {
    let path = next_temp_print_path_in(dir);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(&path)
        .map_err(|err| PrintError::TempFileWrite(err.to_string()))?;
    let mut writer = BufWriter::new(file);
    if let Err(err) = page.write_to(&mut writer, ImageFormat::Png) {
        drop(writer);
        let _ = std::fs::remove_file(&path);
        return Err(PrintError::TempFileWrite(err.to_string()));
    }
    if let Err(err) = writer.flush() {
        drop(writer);
        let _ = std::fs::remove_file(&path);
        return Err(PrintError::TempFileWrite(err.to_string()));
    }
    Ok(path)
}

/// 提取错误输出的首条有效非空行并做长度截断，避免多行 stderr 撑满界面提示。
pub fn first_line_error(raw: &str) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("未知打印错误");
    let mut chars = line.chars();
    let truncated: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

/// 内部打印结果：区分「已提交打印队列」与「在预览中打开」，用于决定是否保留临时文件。
enum PrintOutcome {
    /// 已成功提交打印作业（临时文件可安全删除）。
    Submitted(String),
    /// 已在「预览」中打开排版结果（临时文件需保留供用户查看）。
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    OpenedInPreview(String),
}

impl PrintOutcome {
    fn into_message(self) -> String {
        match self {
            Self::Submitted(message) | Self::OpenedInPreview(message) => message,
        }
    }
}

/// 根据打印结果清理临时 PNG 与专属目录：仅在失败或已提交打印队列时删除，预览打开时保留。
fn cleanup_temp_print_files(
    result: &Result<PrintOutcome, PrintError>,
    prepared: &[(PathBuf, bool)],
    temp_dir: &Path,
) {
    if matches!(result, Ok(PrintOutcome::OpenedInPreview(_))) {
        return;
    }
    for (path, _) in prepared {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_dir(temp_dir);
}

/// 构造成功提交打印作业后的提示文案。
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", target_os = "linux")),
    allow(dead_code)
)]
fn submitted_message(page_count: usize, settings: &PrintSettings) -> String {
    let target = settings.printer.as_deref().unwrap_or("默认打印机");
    if page_count == 1 {
        format!("已发送打印任务至「{target}」")
    } else {
        format!("已发送 {page_count} 页批量打印任务至「{target}」")
    }
}

/// 构造 `lp` 打印命令（使用 `--` 终止选项解析，防止 `-` 开头文件名被误认作参数）。
#[allow(dead_code)]
pub fn build_lp_command(pages: &[(PathBuf, bool)], settings: &PrintSettings) -> Command {
    let mut cmd = Command::new("lp");
    if let Some(printer) = settings
        .printer
        .as_deref()
        .filter(|name| !name.trim().is_empty())
    {
        cmd.arg("-d").arg(printer);
    }
    cmd.arg("-n").arg(settings.copies.clamp(1, 99).to_string());
    cmd.arg("-o")
        .arg(format!("media={}", settings.paper.cups_media()));
    if settings.orientation == PrintOrientation::Landscape {
        cmd.arg("-o").arg("orientation-requested=4");
    }
    cmd.arg("-o").arg("fit-to-page");
    match settings.color_mode {
        PrintColorMode::Auto => {}
        PrintColorMode::Color => {
            cmd.arg("-o").arg("print-color-mode=color");
        }
        PrintColorMode::Grayscale => {
            cmd.arg("-o").arg("print-color-mode=monochrome");
        }
    }
    if settings.duplex != PrintDuplex::Simplex {
        cmd.arg("-o")
            .arg(format!("sides={}", settings.duplex.cups_sides()));
    }
    cmd.arg("--");
    for (path, _) in pages {
        cmd.arg(path);
    }
    cmd
}

/// 构造 `lpr` 打印命令（同样传递打印机、份数、纸张与方向，使用 `--` 终止选项解析）。
#[allow(dead_code)]
pub fn build_lpr_command(pages: &[(PathBuf, bool)], settings: &PrintSettings) -> Command {
    let mut cmd = Command::new("lpr");
    if let Some(printer) = settings
        .printer
        .as_deref()
        .filter(|name| !name.trim().is_empty())
    {
        cmd.arg("-P").arg(printer);
    }
    cmd.arg("-#").arg(settings.copies.clamp(1, 99).to_string());
    cmd.arg("-o")
        .arg(format!("media={}", settings.paper.cups_media()));
    if settings.orientation == PrintOrientation::Landscape {
        cmd.arg("-o").arg("landscape");
    }
    cmd.arg("-o").arg("fit-to-page");
    match settings.color_mode {
        PrintColorMode::Auto => {}
        PrintColorMode::Color => {
            cmd.arg("-o").arg("print-color-mode=color");
        }
        PrintColorMode::Grayscale => {
            cmd.arg("-o").arg("print-color-mode=monochrome");
        }
    }
    if settings.duplex != PrintDuplex::Simplex {
        cmd.arg("-o")
            .arg(format!("sides={}", settings.duplex.cups_sides()));
    }
    cmd.arg("--");
    for (path, _) in pages {
        cmd.arg(path);
    }
    cmd
}

/// 构造单个已排版打印页面对应的清单行（格式：`0|path` 或 `1|path`）。
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub fn format_manifest_line(landscape: bool, path: &Path) -> String {
    let flag = if landscape { '1' } else { '0' };
    format!("{flag}|{}", path.to_string_lossy())
}

/// 构造 Windows `.NET PrintDocument` 多页批量静默打印命令（零字符串拼接，全部通过环境变量传参）。
#[cfg(target_os = "windows")]
fn build_dotnet_batch_print_command(manifest_path: &Path, settings: &PrintSettings) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$manifestPath = $env:VIEWRS_PRINT_MANIFEST
$printer = $env:VIEWRS_PRINT_PRINTER
$paperName = $env:VIEWRS_PRINT_PAPER
$copies = [int]$env:VIEWRS_PRINT_COPIES
$colorMode = $env:VIEWRS_PRINT_COLOR
$duplexMode = $env:VIEWRS_PRINT_DUPLEX

$lines = [System.IO.File]::ReadAllLines($manifestPath, [System.Text.Encoding]::UTF8) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
$pages = @()
foreach ($line in $lines) {
    $parts = $line.Split('|', 2)
    if ($parts.Length -eq 2) {
        $pages += [PSCustomObject]@{
            Landscape = ($parts[0] -eq '1')
            Path = $parts[1]
        }
    }
}
if ($pages.Count -eq 0) {
    throw "没有可打印的页面"
}

$doc = New-Object System.Drawing.Printing.PrintDocument
$doc.DocumentName = 'ViewRS'
if (-not [string]::IsNullOrWhiteSpace($printer)) {
    $doc.PrinterSettings.PrinterName = $printer
}
if (-not $doc.PrinterSettings.IsValid) {
    throw "所选打印机不可用：$printer"
}
if ($copies -gt 1) {
    $doc.PrinterSettings.Copies = [int16]$copies
}
if ($colorMode -eq 'gray') {
    $doc.DefaultPageSettings.Color = $false
} elseif ($colorMode -eq 'color') {
    $doc.DefaultPageSettings.Color = $true
}
if ($doc.PrinterSettings.CanDuplex) {
    switch ($duplexMode) {
        'long'  { $doc.PrinterSettings.Duplex = [System.Drawing.Printing.Duplex]::Vertical }
        'short' { $doc.PrinterSettings.Duplex = [System.Drawing.Printing.Duplex]::Horizontal }
        default { $doc.PrinterSettings.Duplex = [System.Drawing.Printing.Duplex]::Simplex }
    }
}
# 若驱动仅暴露 Custom/本地化纸张名（如照片机、热敏机或部分虚拟 PDF 驱动），
# 未命中标准 PaperKind 时平滑回退到打印机默认纸张，避免误伤导致无法打印。
foreach ($ps in $doc.PrinterSettings.PaperSizes) {
    if ($ps.Kind.ToString() -eq $paperName) {
        $doc.DefaultPageSettings.PaperSize = $ps
        break
    }
}
$doc.DefaultPageSettings.Landscape = $pages[0].Landscape
$doc.DefaultPageSettings.Margins = New-Object System.Drawing.Printing.Margins(0, 0, 0, 0)

$script:pageIdx = 0
$doc.add_QueryPageSettings({
    param($sender, $e)
    if ($script:pageIdx -lt $pages.Count) {
        $e.PageSettings.Landscape = $pages[$script:pageIdx].Landscape
        $e.PageSettings.Margins = New-Object System.Drawing.Printing.Margins(0, 0, 0, 0)
    }
})
$doc.add_PrintPage({
    param($sender, $e)
    $entry = $pages[$script:pageIdx]
    $img = [System.Drawing.Image]::FromFile($entry.Path)
    try {
        $e.Graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $e.Graphics.DrawImage($img, $e.PageBounds)
    } finally {
        $img.Dispose()
    }
    $script:pageIdx++
    $e.HasMorePages = ($script:pageIdx -lt $pages.Count)
})
$doc.Print()
"#;

    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
        .env("VIEWRS_PRINT_MANIFEST", manifest_path)
        .env(
            "VIEWRS_PRINT_PRINTER",
            settings.printer.as_deref().unwrap_or(""),
        )
        .env("VIEWRS_PRINT_PAPER", settings.paper.dotnet_paper_name())
        .env(
            "VIEWRS_PRINT_COPIES",
            settings.copies.clamp(1, 99).to_string(),
        )
        .env("VIEWRS_PRINT_COLOR", settings.color_mode.as_key())
        .env("VIEWRS_PRINT_DUPLEX", settings.duplex.as_key())
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// 逐张按完整原分辨率解码（含旋转）、排版并写入临时 PNG，然后一次性提交多页打印任务。
#[allow(dead_code)]
pub fn print_paths_with_settings(
    items: &[(PathBuf, u8)],
    settings: &PrintSettings,
) -> Result<String, PrintError> {
    if items.is_empty() {
        return Err(PrintError::NoImage);
    }

    let temp_dir =
        ensure_temp_print_dir().map_err(|err| PrintError::TempFileWrite(err.to_string()))?;

    let mut prepared: Vec<(PathBuf, bool)> = Vec::with_capacity(items.len());
    for (path, rotation_turns) in items {
        match prepare_print_page_from_path(path, *rotation_turns, settings, &temp_dir) {
            Ok(entry) => prepared.push(entry),
            Err(err) => {
                for (p, _) in &prepared {
                    let _ = std::fs::remove_file(p);
                }
                let _ = std::fs::remove_dir(&temp_dir);
                return Err(err);
            }
        }
    }

    let result = dispatch_prepared_pages(&prepared, settings, &temp_dir);
    cleanup_temp_print_files(&result, &prepared, &temp_dir);
    result.map(PrintOutcome::into_message)
}

fn prepare_print_page_from_path(
    path: &Path,
    rotation_turns: u8,
    settings: &PrintSettings,
    temp_dir: &Path,
) -> Result<(PathBuf, bool), PrintError> {
    let mut decoded = crate::decoder::decode_file_full(path).map_err(|err| {
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("图片");
        PrintError::CommandFailed(format!("读取「{name}」失败：{err}"))
    })?;
    match rotation_turns % 4 {
        1 => decoded = decoded.rotated(Rotation::Cw90),
        2 => {
            decoded = decoded.rotated(Rotation::Cw90);
            decoded = decoded.rotated(Rotation::Cw90);
        }
        3 => decoded = decoded.rotated(Rotation::Ccw90),
        _ => {}
    }
    let landscape = settings
        .orientation
        .resolve_for_image(decoded.width, decoded.height)
        == PrintOrientation::Landscape;
    let rgba = decoded.to_rgba_image();
    drop(decoded);
    let page = render_print_page_image(&rgba, settings);
    drop(rgba);
    let temp_path = write_temp_print_png(&page, temp_dir)?;
    Ok((temp_path, landscape))
}

#[cfg(target_os = "windows")]
fn dispatch_prepared_pages(
    pages: &[(PathBuf, bool)],
    settings: &PrintSettings,
    temp_dir: &Path,
) -> Result<PrintOutcome, PrintError> {
    let manifest_path = temp_dir.join("print-manifest.txt");
    let manifest_content = pages
        .iter()
        .map(|(path, landscape)| format_manifest_line(*landscape, path))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&manifest_path, manifest_content.as_bytes())
        .map_err(|err| PrintError::TempFileWrite(err.to_string()))?;

    let output = build_dotnet_batch_print_command(&manifest_path, settings)
        .output()
        .map_err(|err| PrintError::CommandFailed(format!("启动打印服务失败：{err}")));
    let _ = std::fs::remove_file(&manifest_path);

    let output = output?;
    if output.status.success() {
        Ok(PrintOutcome::Submitted(submitted_message(
            pages.len(),
            settings,
        )))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = if stderr.trim().is_empty() {
            format!("退出码 {}", output.status)
        } else {
            first_line_error(&stderr)
        };
        Err(PrintError::CommandFailed(detail))
    }
}

/// 依据页面已解析的方向标志生成 CUPS 打印设置（`Auto` 下按实际页面方向提交）。
#[allow(dead_code)]
fn resolved_cups_settings(settings: &PrintSettings, landscape: bool) -> PrintSettings {
    let mut resolved = settings.clone();
    resolved.orientation = if landscape {
        PrintOrientation::Landscape
    } else {
        PrintOrientation::Portrait
    };
    resolved
}

/// 将连续且方向相同的页面分组，供 CUPS 按方向分别提交。
#[allow(dead_code)]
fn group_pages_by_orientation(pages: &[(PathBuf, bool)]) -> Vec<&[(PathBuf, bool)]> {
    let mut groups = Vec::new();
    let mut start = 0usize;
    while start < pages.len() {
        let landscape = pages[start].1;
        let mut end = start + 1;
        while end < pages.len() && pages[end].1 == landscape {
            end += 1;
        }
        groups.push(&pages[start..end]);
        start = end;
    }
    groups
}

/// CUPS 单组页面分发结果：macOS 上 `lp` 失败时交由调用方统一打开剩余页面的预览。
#[cfg(any(target_os = "macos", target_os = "linux"))]
enum GroupOutcome {
    Submitted(PrintOutcome),
    #[cfg(target_os = "macos")]
    PreviewFallback,
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn dispatch_prepared_pages(
    pages: &[(PathBuf, bool)],
    settings: &PrintSettings,
    _temp_dir: &Path,
) -> Result<PrintOutcome, PrintError> {
    let groups = group_pages_by_orientation(pages);
    if groups.len() <= 1 {
        let landscape = pages.first().is_some_and(|(_, landscape)| *landscape);
        let group_settings = resolved_cups_settings(settings, landscape);
        return match dispatch_single_page_group(pages, &group_settings)? {
            GroupOutcome::Submitted(outcome) => Ok(outcome),
            #[cfg(target_os = "macos")]
            GroupOutcome::PreviewFallback => open_in_preview(pages),
        };
    }

    let mut group_start = 0usize;
    for group in &groups {
        let landscape = group.first().is_some_and(|(_, landscape)| *landscape);
        let group_settings = resolved_cups_settings(settings, landscape);
        match dispatch_single_page_group(group, &group_settings) {
            Ok(GroupOutcome::Submitted(_)) => {}
            #[cfg(target_os = "macos")]
            Ok(GroupOutcome::PreviewFallback) => {
                // 已提交成功的分组无需再预览，清理其临时文件后把当前及后续全部页面交给「预览」。
                for (path, _) in &pages[..group_start] {
                    let _ = std::fs::remove_file(path);
                }
                return open_in_preview(&pages[group_start..]);
            }
            Err(err) => {
                if group_start == 0 {
                    return Err(err);
                }
                let detail = match err {
                    PrintError::CommandFailed(detail) => detail,
                    other => other.to_string(),
                };
                return Err(PrintError::CommandFailed(format!(
                    "已提交前 {group_start} 页，但后续页面打印失败：{detail}"
                )));
            }
        }
        group_start += group.len();
    }
    Ok(PrintOutcome::Submitted(submitted_message(
        pages.len(),
        settings,
    )))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn dispatch_single_page_group(
    pages: &[(PathBuf, bool)],
    settings: &PrintSettings,
) -> Result<GroupOutcome, PrintError> {
    match build_lp_command(pages, settings).output() {
        Ok(output) if output.status.success() => Ok(GroupOutcome::Submitted(
            PrintOutcome::Submitted(submitted_message(pages.len(), settings)),
        )),
        Ok(output) => {
            #[cfg(target_os = "macos")]
            {
                let stderr = String::from_utf8_lossy(&output.stderr);
                log::warn!(
                    "macOS lp 打印失败，回退至预览：{}",
                    first_line_error(&stderr)
                );
                Ok(GroupOutcome::PreviewFallback)
            }
            #[cfg(target_os = "linux")]
            {
                let lp_detail = lp_failure_detail(&output);
                log::warn!("Linux lp 打印失败，回退至 lpr：{lp_detail}");
                fallback_to_lpr(pages, settings, lp_detail, false).map(GroupOutcome::Submitted)
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(target_os = "macos")]
            {
                log::warn!("未检测到 macOS lp 服务，回退至预览");
                Ok(GroupOutcome::PreviewFallback)
            }
            #[cfg(target_os = "linux")]
            {
                fallback_to_lpr(pages, settings, "未找到 lp 命令".to_owned(), true)
                    .map(GroupOutcome::Submitted)
            }
        }
        Err(err) => Err(PrintError::CommandFailed(err.to_string())),
    }
}

/// 使用 macOS 系统 `open -a Preview` 打开排版结果，并等待其退出状态。
#[cfg(target_os = "macos")]
fn open_in_preview(pages: &[(PathBuf, bool)]) -> Result<PrintOutcome, PrintError> {
    let mut open_cmd = Command::new("open");
    open_cmd.args(["-a", "Preview"]);
    for (p, _) in pages {
        open_cmd.arg(p);
    }
    match open_cmd.output() {
        Ok(output) if output.status.success() => Ok(PrintOutcome::OpenedInPreview(
            "未能直连打印机，已在「预览」中打开排版结果".to_owned(),
        )),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = if stderr.trim().is_empty() {
                format!("open -a Preview 退出码 {}", output.status)
            } else {
                first_line_error(&stderr)
            };
            Err(PrintError::CommandFailed(format!(
                "无法在「预览」中打开排版结果：{detail}"
            )))
        }
        Err(err) => Err(PrintError::CommandFailed(format!(
            "无法启动「预览」：{err}"
        ))),
    }
}

/// 提取 `lp` 失败时的可读错误详情。
#[cfg(target_os = "linux")]
fn lp_failure_detail(output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.trim().is_empty() {
        format!("lp 退出码 {}", output.status)
    } else {
        first_line_error(&stderr)
    }
}

/// `lp` 不可用或执行失败时回退到 `lpr`（传递相同的打印机/份数/纸张/方向设置）。
#[cfg(target_os = "linux")]
fn fallback_to_lpr(
    pages: &[(PathBuf, bool)],
    settings: &PrintSettings,
    lp_detail: String,
    lp_missing: bool,
) -> Result<PrintOutcome, PrintError> {
    match build_lpr_command(pages, settings).output() {
        Ok(output) if output.status.success() => Ok(PrintOutcome::Submitted(format!(
            "已发送 {} 页到系统打印队列（lpr）",
            pages.len()
        ))),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let lpr_detail = if stderr.trim().is_empty() {
                format!("lpr 退出码 {}", output.status)
            } else {
                first_line_error(&stderr)
            };
            Err(PrintError::CommandFailed(format!(
                "lp 失败（{lp_detail}）；lpr 失败（{lpr_detail}）"
            )))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if lp_missing {
                Err(PrintError::CommandUnavailable(
                    "未检测到 lp/lpr 打印服务，请先安装 CUPS".to_owned(),
                ))
            } else {
                Err(PrintError::CommandFailed(format!(
                    "lp 失败（{lp_detail}）；未找到 lpr 命令"
                )))
            }
        }
        Err(err) => Err(PrintError::CommandFailed(format!("启动 lpr 失败：{err}"))),
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn dispatch_prepared_pages(
    _pages: &[(PathBuf, bool)],
    _settings: &PrintSettings,
    _temp_dir: &Path,
) -> Result<PrintOutcome, PrintError> {
    Err(PrintError::CommandUnavailable(
        "当前操作系统暂不支持原生打印命令".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn temp_print_path_is_unique_png_in_temp_dir() {
        let a = make_temp_print_path();
        let b = make_temp_print_path();
        assert_ne!(a, b);
        assert!(a.starts_with(std::env::temp_dir()));
        let name = a.file_name().and_then(|s| s.to_str()).unwrap_or("");
        assert!(name.starts_with("viewrs-print-"));
        assert!(name.ends_with(".png"));
        for path in [&a, &b] {
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }

    #[test]
    fn auto_orientation_resolves_landscape_for_cups_pages() {
        let pages = vec![(PathBuf::from("landscape.png"), true)];
        let auto_settings = PrintSettings::default();
        assert_eq!(auto_settings.orientation, PrintOrientation::Auto);

        let resolved = resolved_cups_settings(&auto_settings, true);
        let lp_cmd = build_lp_command(&pages, &resolved);
        let lp_args: Vec<&OsStr> = lp_cmd.get_args().collect();
        assert!(
            lp_args.windows(2).any(|pair| {
                pair[0] == OsStr::new("-o") && pair[1] == OsStr::new("orientation-requested=4")
            }),
            "Auto + landscape page must request landscape CUPS orientation"
        );

        let resolved_portrait = resolved_cups_settings(&auto_settings, false);
        let lp_cmd_portrait = build_lp_command(&pages, &resolved_portrait);
        let lp_args: Vec<&OsStr> = lp_cmd_portrait.get_args().collect();
        assert!(!lp_args.windows(2).any(|pair| {
            pair[0] == OsStr::new("-o") && pair[1] == OsStr::new("orientation-requested=4")
        }));

        let mixed = vec![
            (PathBuf::from("a.png"), true),
            (PathBuf::from("b.png"), true),
            (PathBuf::from("c.png"), false),
            (PathBuf::from("d.png"), true),
        ];
        let groups = group_pages_by_orientation(&mixed);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].len(), 2);
        assert_eq!(groups[1].len(), 1);
        assert_eq!(groups[2].len(), 1);
    }

    #[test]
    fn auto_orientation_matches_image_aspect_ratio() {
        assert_eq!(
            PrintOrientation::auto_for_image(1920, 1080),
            PrintOrientation::Landscape
        );
        assert_eq!(
            PrintOrientation::auto_for_image(1080, 1920),
            PrintOrientation::Portrait
        );
        assert_eq!(
            PrintOrientation::auto_for_image(1000, 1000),
            PrintOrientation::Portrait
        );
    }

    #[test]
    fn preview_layout_contain_keeps_full_image_inside_margins() {
        let settings = PrintSettings {
            orientation: PrintOrientation::Landscape,
            paper: PaperSize::A4,
            fit: PrintFit::Contain,
            margin: PrintMargin::Normal,
            ..PrintSettings::default()
        };
        let layout = compute_preview_layout(1600, 900, &settings, 440.0, 380.0);
        assert!(layout.sheet_w > layout.sheet_h);
        let content_w = layout.sheet_w - layout.margin_px * 2.0;
        let content_h = layout.sheet_h - layout.margin_px * 2.0;
        assert!(layout.draw_w <= content_w + 0.01);
        assert!(layout.draw_h <= content_h + 0.01);
        assert!(layout.draw_x >= -0.01);
        assert!(layout.draw_y >= -0.01);
    }

    #[test]
    fn render_print_page_matches_orientation_and_white_background() {
        let src = RgbaImage::from_pixel(400, 200, Rgba([20, 100, 200, 255]));
        let auto = PrintSettings::default();
        let page = render_print_page_image(&src, &auto);
        assert!(page.width() > page.height());
        // Corner pixel inside normal margin should remain white
        assert_eq!(*page.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
        // Center pixel should be the painted image color
        assert_eq!(
            *page.get_pixel(page.width() / 2, page.height() / 2),
            Rgba([20, 100, 200, 255])
        );
    }

    #[test]
    fn manifest_line_encodes_orientation_and_utf8_path() {
        let p = Path::new(r"C:\tmp\中文 图片.png");
        assert_eq!(format_manifest_line(true, p), r"1|C:\tmp\中文 图片.png");
        assert_eq!(format_manifest_line(false, p), r"0|C:\tmp\中文 图片.png");
    }

    #[test]
    fn first_line_error_trims_and_truncates() {
        assert_eq!(
            first_line_error("\n  第一行报错  \n第二行详情\n"),
            "第一行报错"
        );
        let long = "错".repeat(150);
        let out = first_line_error(&long);
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), 121);
    }

    #[test]
    fn lp_and_lpr_commands_carry_settings_and_terminate_flags() {
        let pages = vec![
            (PathBuf::from("-dangerous.png"), true),
            (PathBuf::from("page2.png"), false),
        ];
        let settings = PrintSettings {
            printer: Some("My Printer".to_owned()),
            orientation: PrintOrientation::Landscape,
            paper: PaperSize::A3,
            copies: 3,
            ..PrintSettings::default()
        };

        let lp_cmd = build_lp_command(&pages, &settings);
        let lp_args: Vec<&OsStr> = lp_cmd.get_args().collect();
        assert_eq!(
            lp_args,
            vec![
                OsStr::new("-d"),
                OsStr::new("My Printer"),
                OsStr::new("-n"),
                OsStr::new("3"),
                OsStr::new("-o"),
                OsStr::new("media=A3"),
                OsStr::new("-o"),
                OsStr::new("orientation-requested=4"),
                OsStr::new("-o"),
                OsStr::new("fit-to-page"),
                OsStr::new("--"),
                pages[0].0.as_os_str(),
                pages[1].0.as_os_str(),
            ]
        );

        let lpr_cmd = build_lpr_command(&pages, &settings);
        let lpr_args: Vec<&OsStr> = lpr_cmd.get_args().collect();
        assert_eq!(
            lpr_args,
            vec![
                OsStr::new("-P"),
                OsStr::new("My Printer"),
                OsStr::new("-#"),
                OsStr::new("3"),
                OsStr::new("-o"),
                OsStr::new("media=A3"),
                OsStr::new("-o"),
                OsStr::new("landscape"),
                OsStr::new("-o"),
                OsStr::new("fit-to-page"),
                OsStr::new("--"),
                pages[0].0.as_os_str(),
                pages[1].0.as_os_str(),
            ]
        );

        // Default settings omit printer flags and use portrait paper.
        let plain = build_lpr_command(&pages[..1], &PrintSettings::default());
        let plain_args: Vec<&OsStr> = plain.get_args().collect();
        assert!(!plain_args.contains(&OsStr::new("-P")));
        assert!(plain_args.contains(&OsStr::new("media=A4")));
    }

    #[test]
    fn cover_panoramic_image_crops_center_and_fills_content_area() {
        // 极宽全景图：旧实现会先放大到约 44000×1100 的中间缓冲，新实现先裁切再缩放。
        // 左/中/右三等份使用不同颜色，验证 Cover 只保留居中的中间区域，两侧被裁掉。
        let left_color = Rgba([220, 40, 40, 255]);
        let center_color = Rgba([10, 120, 230, 255]);
        let right_color = Rgba([40, 190, 60, 255]);
        let (src_w, src_h) = (4000u32, 100u32);
        let mut src = RgbaImage::new(src_w, src_h);
        for y in 0..src_h {
            for x in 0..src_w {
                let color = if x < src_w / 3 {
                    left_color
                } else if x < (src_w / 3) * 2 {
                    center_color
                } else {
                    right_color
                };
                src.put_pixel(x, y, color);
            }
        }
        let settings = PrintSettings {
            orientation: PrintOrientation::Landscape,
            paper: PaperSize::A4,
            fit: PrintFit::Cover,
            margin: PrintMargin::Normal,
            ..PrintSettings::default()
        };
        let page = render_print_page_image(&src, &settings);
        assert!(page.width() < 3000 && page.height() < 2000);

        // 内容区四角与中心都应被图片颜色铺满（Cover 不应留白边）。
        let margin_px = ((settings.margin.mm() / 25.4) * 150.0).round() as u32;
        let margin_x = margin_px.min(page.width() / 3);
        let margin_y = margin_px.min(page.height() / 3);
        let content_w = (page.width() - margin_x * 2).max(1);
        let content_h = (page.height() - margin_y * 2).max(1);
        for (x, y) in [
            (margin_x + 1, margin_y + 1),
            (margin_x + content_w - 2, margin_y + 1),
            (margin_x + 1, margin_y + content_h - 2),
            (margin_x + content_w - 2, margin_y + content_h - 2),
            (margin_x + content_w / 2, margin_y + content_h / 2),
        ] {
            assert_eq!(*page.get_pixel(x, y), center_color, "pixel ({x},{y})");
        }
        // 两侧颜色必须被裁掉，整页都不应出现左右区域的颜色。
        assert!(
            page.pixels()
                .all(|pixel| *pixel != left_color && *pixel != right_color),
            "outer thirds should be cropped out by Cover"
        );
        // 页面边缘仍为白色页边距。
        assert_eq!(*page.get_pixel(0, 0), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn cleanup_temp_files_depends_on_outcome_not_message_text() {
        let make_files = || {
            let dir = ensure_temp_print_dir().expect("创建临时打印目录");
            let mut files = Vec::new();
            for _ in 0..2 {
                let path = next_temp_print_path_in(&dir);
                std::fs::write(&path, b"png").expect("write temp print file");
                files.push((path, false));
            }
            (dir, files)
        };

        // 成功提交到名为「预览」的打印机：必须清理临时文件与专属目录。
        let (submitted_dir, submitted) = make_files();
        let submitted_result = Ok(PrintOutcome::Submitted(
            "已发送打印任务至「预览」".to_owned(),
        ));
        cleanup_temp_print_files(&submitted_result, &submitted, &submitted_dir);
        for (path, _) in &submitted {
            assert!(!path.exists(), "submitted job should remove {path:?}");
        }
        assert!(
            !submitted_dir.exists(),
            "submitted job should remove {submitted_dir:?}"
        );

        // 失败的打印作业：必须清理临时文件与专属目录。
        let (failed_dir, failed) = make_files();
        let failed_result: Result<PrintOutcome, PrintError> =
            Err(PrintError::CommandFailed("失败".to_owned()));
        cleanup_temp_print_files(&failed_result, &failed, &failed_dir);
        for (path, _) in &failed {
            assert!(!path.exists(), "failed job should remove {path:?}");
        }
        assert!(
            !failed_dir.exists(),
            "failed job should remove {failed_dir:?}"
        );

        // 已在预览中打开：保留临时文件与专属目录供预览读取。
        let (preview_dir, preview) = make_files();
        let preview_result = Ok(PrintOutcome::OpenedInPreview(
            "已在「预览」中打开".to_owned(),
        ));
        cleanup_temp_print_files(&preview_result, &preview, &preview_dir);
        for (path, _) in &preview {
            assert!(path.exists(), "preview should keep {path:?}");
            let _ = std::fs::remove_file(path);
        }
        assert!(preview_dir.exists(), "preview should keep {preview_dir:?}");
        let _ = std::fs::remove_dir(&preview_dir);
    }

    #[test]
    fn print_error_messages_are_clear_chinese() {
        let err =
            PrintError::CommandUnavailable("未检测到 lp/lpr 打印服务，请先安装 CUPS".to_owned());
        assert!(err.to_string().contains("CUPS"));
        assert_eq!(PrintError::NoImage.to_string(), "当前没有可打印的图片");
    }

    #[test]
    fn grayscale_color_mode_desaturates_rendered_page_and_cups_passes_flags() {
        let src = RgbaImage::from_pixel(40, 40, Rgba([220, 60, 20, 255]));
        let settings = PrintSettings {
            color_mode: PrintColorMode::Grayscale,
            duplex: PrintDuplex::LongEdge,
            ..PrintSettings::default()
        };
        let page = render_print_page_image(&src, &settings);
        let center = page.get_pixel(page.width() / 2, page.height() / 2);
        assert_eq!(center[0], center[1]);
        assert_eq!(center[1], center[2]);
        assert!(center[0] > 80 && center[0] < 130);

        let pages = vec![(PathBuf::from("a.png"), false)];
        let lp = build_lp_command(&pages, &settings);
        let args: Vec<&OsStr> = lp.get_args().collect();
        assert!(args.contains(&OsStr::new("print-color-mode=monochrome")));
        assert!(args.contains(&OsStr::new("sides=two-sided-long-edge")));

        assert_eq!(PrintColorMode::from_key("bw"), PrintColorMode::Grayscale);
        assert_eq!(PrintColorMode::from_key("invalid"), PrintColorMode::Auto);
        assert_eq!(PrintDuplex::from_key("short"), PrintDuplex::ShortEdge);
        assert_eq!(PrintDuplex::from_key("invalid"), PrintDuplex::Simplex);
    }
}
