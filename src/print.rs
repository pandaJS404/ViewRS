//! 跨平台现代图片打印模块（零 `unsafe`，防命令注入）。
//!
//! - 提供统一的打印参数模型（`PrintSettings`）、打印机列表枚举（`list_printers`）
//!   以及所见即所得的纸张排版合成（`render_print_page_image`），同时驱动内置打印预览弹窗
//!   与实际打印输出，彻底避免 Windows 11 经典 WIA 向导横图裁切、英文按钮与样式陈旧问题。
//! - 所有外部命令均通过环境变量或直接 argv 传递参数，严禁拼接 shell 字符串。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use image::{Rgba, RgbaImage, imageops};
use thiserror::Error;

use crate::decoder::DecodedImage;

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

    /// 返回对应的 .NET `PaperKind` 名称或 CUPS media 名称。
    #[cfg(target_os = "windows")]
    #[must_use]
    pub const fn dotnet_paper_name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "Letter",
        }
    }

    /// 返回对应的 CUPS media 名称。
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[must_use]
    pub const fn cups_media(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "Letter",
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

    /// 返回简洁中文标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Portrait => "纵向",
            Self::Landscape => "横向",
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
    /// 返回简洁中文标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Contain => "完整适合",
            Self::Cover => "填充页面",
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

    /// 返回简洁中文标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "正常",
            Self::Narrow => "窄",
            Self::None => "无",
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
            copies: 1,
        }
    }
}

impl PrintSettings {
    /// 生成面向批量/单图通用的智能默认设置（默认方向「自动」、完整适合不裁切）。
    #[must_use]
    pub fn with_default_printer(default_printer: Option<String>) -> Self {
        Self {
            printer: default_printer,
            ..Self::default()
        }
    }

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
            let scale = (cw / iw).max(ch / ih);
            let scaled_w = (iw * scale).round().max(cw) as u32;
            let scaled_h = (ih * scale).round().max(ch) as u32;
            let resized = imageops::resize(src, scaled_w, scaled_h, imageops::FilterType::Lanczos3);
            let crop_x = (scaled_w.saturating_sub(content_w)) / 2;
            let crop_y = (scaled_h.saturating_sub(content_h)) / 2;
            let cropped = imageops::crop_imm(&resized, crop_x, crop_y, content_w, content_h);
            imageops::overlay(
                &mut page,
                &cropped.to_image(),
                i64::from(margin_x),
                i64::from(margin_y),
            );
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

/// 构造唯一临时打印文件路径（位于系统临时目录）。
pub fn make_temp_print_path() -> PathBuf {
    let seq = TEMP_PRINT_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    std::env::temp_dir().join(format!("viewrs-print-{pid}-{seq}.png"))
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

/// 构造 `lp` 打印命令（使用 `--` 终止选项解析，防止 `-` 开头文件名被误认作参数）。
#[allow(dead_code)]
pub fn build_lp_command(path: &Path) -> Command {
    let mut cmd = Command::new("lp");
    cmd.arg("--").arg(path);
    cmd
}

/// 构造 `lpr` 打印命令（使用 `--` 终止选项解析）。
#[allow(dead_code)]
pub fn build_lpr_command(path: &Path) -> Command {
    let mut cmd = Command::new("lpr");
    cmd.arg("--").arg(path);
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
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// 批量按 `PrintSettings` 合成高清整页并发送为单个多页打印作业（阻塞调用，应在后台线程执行）。
pub fn print_images_with_settings(
    images: &[std::sync::Arc<DecodedImage>],
    settings: &PrintSettings,
) -> Result<String, PrintError> {
    if images.is_empty() {
        return Err(PrintError::NoImage);
    }

    let mut prepared: Vec<(PathBuf, bool)> = Vec::with_capacity(images.len());
    for image in images {
        let resolved = settings
            .orientation
            .resolve_for_image(image.width, image.height);
        let landscape = resolved == PrintOrientation::Landscape;
        let rgba = image.to_rgba_image();
        let page = render_print_page_image(&rgba, settings);
        let temp_path = make_temp_print_path();
        if let Err(err) = page.save(&temp_path) {
            for (p, _) in &prepared {
                let _ = std::fs::remove_file(p);
            }
            return Err(PrintError::TempFileWrite(err.to_string()));
        }
        prepared.push((temp_path, landscape));
    }

    let result = dispatch_prepared_pages(&prepared, settings);
    #[cfg(not(target_os = "macos"))]
    for (p, _) in &prepared {
        let _ = std::fs::remove_file(p);
    }
    #[cfg(target_os = "macos")]
    if result.as_ref().is_ok_and(|msg| !msg.contains("预览")) {
        for (p, _) in &prepared {
            let _ = std::fs::remove_file(p);
        }
    }
    result
}

#[cfg(target_os = "windows")]
fn dispatch_prepared_pages(
    pages: &[(PathBuf, bool)],
    settings: &PrintSettings,
) -> Result<String, PrintError> {
    let manifest_path = std::env::temp_dir().join(format!(
        "viewrs-print-manifest-{}-{}.txt",
        std::process::id(),
        TEMP_PRINT_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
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
        let target = settings.printer.as_deref().unwrap_or("默认打印机");
        Ok(if pages.len() == 1 {
            format!("已发送打印任务至「{target}」")
        } else {
            format!("已发送 {} 页批量打印任务至「{target}」", pages.len())
        })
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

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn dispatch_prepared_pages(
    pages: &[(PathBuf, bool)],
    settings: &PrintSettings,
) -> Result<String, PrintError> {
    let mut cmd = Command::new("lp");
    if let Some(ref printer) = settings.printer
        && !printer.trim().is_empty()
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
    cmd.arg("--");
    for (p, _) in pages {
        cmd.arg(p);
    }

    match cmd.output() {
        Ok(output) if output.status.success() => {
            let target = settings.printer.as_deref().unwrap_or("默认打印机");
            Ok(if pages.len() == 1 {
                format!("已发送打印任务至「{target}」")
            } else {
                format!("已发送 {} 页批量打印任务至「{target}」", pages.len())
            })
        }
        Ok(output) => {
            #[cfg(target_os = "macos")]
            {
                let stderr = String::from_utf8_lossy(&output.stderr);
                log::warn!(
                    "macOS lp 打印失败，回退至预览：{}",
                    first_line_error(&stderr)
                );
                let mut open_cmd = Command::new("open");
                open_cmd.args(["-a", "Preview"]);
                for (p, _) in pages {
                    open_cmd.arg(p);
                }
                let _ = open_cmd.spawn();
                return Ok("未能直连打印机，已在「预览」中打开排版结果".to_owned());
            }
            #[cfg(target_os = "linux")]
            {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let detail = if stderr.trim().is_empty() {
                    format!("lp 退出码 {}", output.status)
                } else {
                    first_line_error(&stderr)
                };
                let mut lpr_cmd = Command::new("lpr");
                lpr_cmd.arg("--");
                for (p, _) in pages {
                    lpr_cmd.arg(p);
                }
                match lpr_cmd.output() {
                    Ok(lpr_out) if lpr_out.status.success() => {
                        Ok(format!("已发送 {} 页到系统打印队列（lpr）", pages.len()))
                    }
                    _ => Err(PrintError::CommandFailed(detail)),
                }
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(target_os = "macos")]
            {
                let mut open_cmd = Command::new("open");
                open_cmd.args(["-a", "Preview"]);
                for (p, _) in pages {
                    open_cmd.arg(p);
                }
                let _ = open_cmd.spawn();
                Ok("未检测到 lp 服务，已在「预览」中打开排版结果".to_owned())
            }
            #[cfg(target_os = "linux")]
            {
                Err(PrintError::CommandUnavailable(
                    "未检测到 lp/lpr 打印服务，请先安装 CUPS".to_owned(),
                ))
            }
        }
        Err(err) => Err(PrintError::CommandFailed(err.to_string())),
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn dispatch_prepared_pages(
    _pages: &[(PathBuf, bool)],
    _settings: &PrintSettings,
) -> Result<String, PrintError> {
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
        let auto = PrintSettings::with_default_printer(None);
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
    fn lp_and_lpr_commands_terminate_flags_with_double_dash() {
        let dash_file = Path::new("-dangerous.png");
        let lp_cmd = build_lp_command(dash_file);
        let lp_args: Vec<&OsStr> = lp_cmd.get_args().collect();
        assert_eq!(lp_args, vec![OsStr::new("--"), dash_file.as_os_str()]);

        let lpr_cmd = build_lpr_command(dash_file);
        let lpr_args: Vec<&OsStr> = lpr_cmd.get_args().collect();
        assert_eq!(lpr_args, vec![OsStr::new("--"), dash_file.as_os_str()]);
    }

    #[test]
    fn print_error_messages_are_clear_chinese() {
        let err =
            PrintError::CommandUnavailable("未检测到 lp/lpr 打印服务，请先安装 CUPS".to_owned());
        assert!(err.to_string().contains("CUPS"));
        assert_eq!(PrintError::NoImage.to_string(), "当前没有可打印的图片");
    }
}
