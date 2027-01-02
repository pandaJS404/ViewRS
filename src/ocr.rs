//! 跨平台系统原生 OCR 文字识别（零外部深度学习模型、零 `unsafe`）。
//!
//! - **Windows 10/11**：直接调用系统内置 WinRT `Windows.Media.Ocr.OcrEngine`，内存像素直传，不落盘、不闪黑框。
//! - **macOS 12+**：通过参数数组调用系统自带 Swift + Apple Vision（`VNRecognizeTextRequest`）。
//! - **Linux**：按需探测本机 `tesseract` 命令（不打包模型，未安装时给出清晰安装提示）。

use image::RgbaImage;

/// 单个可用的系统 OCR 识别语言选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrLanguage {
    /// BCP-47 语言标签（如 `"zh-Hans-CN"`、`"en-US"`、`"ja"`）。
    pub tag: String,
    /// 面向用户展示的本地化语言名称（如 `"中文(简体)"`、`"English (United States)"`）。
    pub display_name: String,
}

/// 单个字符在原图中的归一化位置框（`0.0..=1.0`，供实况文本字符级划选与蓝色选中蒙版使用）。
#[derive(Clone, Debug, PartialEq)]
pub struct OcrGlyph {
    /// 对应字符（英文单词间的自然空格也会保留为一个占缝隙宽度的 `' '`）。
    pub ch: char,
    /// 左边缘归一化坐标（`0.0..=1.0`）。
    pub x: f32,
    /// 上边缘归一化坐标（`0.0..=1.0`）。
    pub y: f32,
    /// 归一化宽度（`0.0..=1.0`）。
    pub w: f32,
    /// 归一化高度（`0.0..=1.0`）。
    pub h: f32,
}

/// 单行 OCR 识别结果及其在原图中的归一化位置框与字符级坐标（`0.0..=1.0`，左上角原点）。
#[derive(Clone, Debug, PartialEq)]
pub struct OcrLineBox {
    /// 清洗后的该行文本。
    pub text: String,
    /// 左边缘归一化坐标（`0.0..=1.0`）。
    pub x: f32,
    /// 上边缘归一化坐标（`0.0..=1.0`）。
    pub y: f32,
    /// 归一化宽度（`0.0..=1.0`）。
    pub w: f32,
    /// 归一化高度（`0.0..=1.0`）。
    pub h: f32,
    /// 文字行倾斜角（屏幕坐标顺时针为正，单位：度；水平为 `0.0`）。
    pub angle_deg: f32,
    /// `true` 表示 `x/y/w/h` 位于绕图片中心拉直后的坐标系（Windows WinRT OCR 行为），
    /// 需绕整张图片中心旋转回原图；`false` 表示位于原图坐标系绕行中心旋转。
    pub pivot_image_center: bool,
    /// 该行内按阅读顺序排列的字符级坐标（供类输入框的自由字符划选与高亮蒙版使用）。
    pub glyphs: Vec<OcrGlyph>,
}

/// 一次 OCR 识别的结构化结果（含每行文本与原位归一化坐标框）。
#[derive(Clone, Debug, PartialEq)]
pub struct OcrOutput {
    /// 清洗后的非空识别行列表。
    pub lines: Vec<OcrLineBox>,
    /// 本次识别实际使用的语言标签（若有）。
    pub language_tag: Option<String>,
}

/// 列出当前系统已安装的原生 OCR 语言包（Windows 枚举 WinRT 语言包，其他平台返回自动列表）。
#[must_use]
pub fn available_languages() -> Vec<OcrLanguage> {
    #[cfg(target_os = "windows")]
    {
        available_languages_windows()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

/// 对已应用当前旋转方向的 `RgbaImage` 执行系统原生 OCR 文字识别。
///
/// `language_tag` 为 `None` 时自动跟随系统首选语言。
pub fn recognize_rgba(image: &RgbaImage, language_tag: Option<&str>) -> Result<OcrOutput, String> {
    if image.width() == 0 || image.height() == 0 {
        return Err("图片尺寸无效，无法识别文字".to_owned());
    }

    #[cfg(target_os = "windows")]
    {
        recognize_windows(image, language_tag)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = language_tag;
        recognize_macos(image)
    }
    #[cfg(target_os = "linux")]
    {
        recognize_linux(image, language_tag)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (image, language_tag);
        Err("当前系统暂不支持原生 OCR".to_owned())
    }
}

/// 清洗 Windows OCR 在中日韩（CJK）字符与全角标点之间插入的多余空格，同时保留英文单词间正常空格。
#[must_use]
pub fn clean_cjk_line_spaces(input: &str) -> String {
    let chars: Vec<char> = input.trim().chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            // 折叠连续空白，并在两侧任一侧为 CJK 字符或中文标点时省略空格。
            let prev = out.chars().last();
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            let next = chars.get(i).copied();
            if let (Some(p), Some(n)) = (prev, next)
                && !is_cjk_or_fullwidth(p)
                && !is_cjk_or_fullwidth(n)
            {
                out.push(' ');
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// 将多行 OCR 文本拼接为剪贴板字符串；`single_line = true` 时按中英文边界智能合并为单行（适合复制折行段落或长链接）。
#[must_use]
pub fn join_ocr_lines(lines: &[String], single_line: bool) -> String {
    if !single_line {
        return lines.join("\n");
    }
    let mut out = String::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let (Some(prev_last), Some(next_first)) = (out.chars().last(), trimmed.chars().next())
            && !is_cjk_or_fullwidth(prev_last)
            && !is_cjk_or_fullwidth(next_first)
            && prev_last != '-'
            && prev_last != '/'
        {
            out.push(' ');
        }
        out.push_str(trimmed);
    }
    out
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
#[inline]
fn char_visual_weight(c: char) -> f32 {
    if is_cjk_or_fullwidth(c) {
        2.0
    } else if c.is_whitespace()
        || matches!(
            c,
            'i' | 'l' | 'I' | '1' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | '`'
        )
    {
        0.55
    } else if matches!(c, 'm' | 'w' | 'M' | 'W') {
        1.35
    } else {
        1.0
    }
}

/// 按字符视觉权重将一段文本均匀细分到给定矩形 `(x, y, w, h)` 内的字符级坐标。
#[cfg(any(target_os = "windows", target_os = "macos", test))]
#[must_use]
pub fn build_glyphs_for_span(text: &str, x: f32, y: f32, w: f32, h: f32) -> Vec<OcrGlyph> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let total_weight: f32 = chars
        .iter()
        .map(|&c| char_visual_weight(c))
        .sum::<f32>()
        .max(0.001);
    let mut cursor_x = x;
    let mut out = Vec::with_capacity(chars.len());
    for ch in chars {
        let gw = (w * (char_visual_weight(ch) / total_weight)).max(0.0005);
        out.push(OcrGlyph {
            ch,
            x: cursor_x,
            y,
            w: gw,
            h,
        });
        cursor_x += gw;
    }
    out
}

/// 将词级框 `(text, x, y, w, h)` 列表合成为带精准词间空格的连续字符级坐标序列。
#[cfg(any(target_os = "windows", test))]
fn build_glyphs_from_words(
    words: &[(String, f32, f32, f32, f32)],
    line_y: f32,
    line_h: f32,
) -> Vec<OcrGlyph> {
    let mut glyphs: Vec<OcrGlyph> = Vec::new();
    for (word_text, wx, wy, ww, wh) in words {
        let trimmed = word_text.trim();
        if trimmed.is_empty() {
            continue;
        }
        // 在两个非 CJK 词之间补一个真实空格 glyph，覆盖两词之间的视觉间隙。
        if let (Some(prev), Some(next_first)) = (glyphs.last(), trimmed.chars().next())
            && !is_cjk_or_fullwidth(prev.ch)
            && !is_cjk_or_fullwidth(next_first)
        {
            let gap_x = prev.x + prev.w;
            let gap_w = (*wx - gap_x).max(0.001);
            glyphs.push(OcrGlyph {
                ch: ' ',
                x: gap_x,
                y: line_y,
                w: gap_w,
                h: line_h,
            });
        }
        glyphs.extend(build_glyphs_for_span(trimmed, *wx, *wy, *ww, *wh));
    }
    glyphs
}

#[inline]
fn is_cjk_or_fullwidth(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F // CJK 标点与符号
        | 0x3040..=0x30FF // 平假名 / 片假名
        | 0x3400..=0x4DBF // CJK 扩展 A
        | 0x4E00..=0x9FFF // CJK 统一表意文字
        | 0xF900..=0xFAFF // CJK 兼容汉字
        | 0xFF00..=0xFFEF // 全角 ASCII / 标点
    )
}

#[cfg(any(target_os = "windows", test))]
fn resize_if_exceeds(image: &RgbaImage, max_edge: u32) -> std::borrow::Cow<'_, RgbaImage> {
    use image::imageops::FilterType;

    let limit = max_edge.max(1);
    let (w, h) = (image.width(), image.height());
    let longest = w.max(h);
    if longest <= limit {
        return std::borrow::Cow::Borrowed(image);
    }
    let scale = limit as f32 / longest as f32;
    let new_w = ((w as f32 * scale).round() as u32).max(1);
    let new_h = ((h as f32 * scale).round() as u32).max(1);
    std::borrow::Cow::Owned(image::imageops::resize(
        image,
        new_w,
        new_h,
        FilterType::Triangle,
    ))
}

#[cfg(target_os = "windows")]
fn available_languages_windows() -> Vec<OcrLanguage> {
    use windows::Media::Ocr::OcrEngine;

    let Ok(list) = OcrEngine::AvailableRecognizerLanguages() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for lang in list {
        let Ok(tag) = lang.LanguageTag() else {
            continue;
        };
        let display_name = lang
            .DisplayName()
            .map(|s| s.to_string_lossy())
            .unwrap_or_else(|_| tag.to_string_lossy());
        out.push(OcrLanguage {
            tag: tag.to_string_lossy(),
            display_name,
        });
    }
    out
}

#[cfg(target_os = "windows")]
fn recognize_windows(image: &RgbaImage, language_tag: Option<&str>) -> Result<OcrOutput, String> {
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::core::HSTRING;

    let max_dim = OcrEngine::MaxImageDimension()
        .unwrap_or(2600)
        .clamp(512, 2600);
    let work = resize_if_exceeds(image, max_dim);
    let (w, h) = (work.width(), work.height());

    // 将直通 RGBA8 转为 WinRT `BitmapPixelFormat::Bgra8` 字节流（零 unsafe）。
    let mut bgra = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in work.as_raw().as_chunks::<4>().0 {
        bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }

    let writer = DataWriter::new().map_err(|e| format!("初始化 OCR 缓冲失败：{e}"))?;
    writer
        .WriteBytes(&bgra)
        .map_err(|e| format!("写入 OCR 图像数据失败：{e}"))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| format!("获取 OCR 图像缓冲失败：{e}"))?;

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        i32::try_from(w).map_err(|_| "图片宽度超出 OCR 限制".to_owned())?,
        i32::try_from(h).map_err(|_| "图片高度超出 OCR 限制".to_owned())?,
    )
    .map_err(|e| format!("创建 WinRT 位图失败：{e}"))?;

    let (engine, used_tag) = if let Some(tag) = language_tag.filter(|t| !t.is_empty()) {
        let lang = Language::CreateLanguage(&HSTRING::from(tag))
            .map_err(|e| format!("无效的 OCR 语言标签 {tag}：{e}"))?;
        let eng = OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| {
            format!("未找到系统 OCR 语言包（{tag}），请在 Windows「设置 → 时间和语言」中安装")
        })?;
        (eng, Some(tag.to_owned()))
    } else {
        let eng = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
            "当前系统未安装可用的 Windows OCR 语言包，请在「设置 → 时间和语言 → 语言」中安装"
                .to_owned()
        })?;
        let detected = eng
            .RecognizerLanguage()
            .ok()
            .and_then(|l| l.LanguageTag().ok())
            .map(|s| s.to_string_lossy());
        (eng, detected)
    };

    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("启动系统 OCR 失败：{e}"))?
        .join()
        .map_err(|e| format!("系统 OCR 识别失败：{e}"))?;

    let text_angle_deg = result
        .TextAngle()
        .ok()
        .and_then(|r| r.Value().ok())
        .map(|deg| deg as f32)
        .filter(|deg| deg.is_finite() && deg.abs() <= 45.0)
        .unwrap_or(0.0);

    let mut lines = Vec::new();
    let inv_w = 1.0_f32 / (w.max(1) as f32);
    let inv_h = 1.0_f32 / (h.max(1) as f32);
    if let Ok(ocr_lines) = result.Lines() {
        for line in ocr_lines {
            let Ok(text) = line.Text() else {
                continue;
            };
            let cleaned = clean_cjk_line_spaces(&text.to_string_lossy());
            if cleaned.is_empty() {
                continue;
            }
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_x = 0.0_f32;
            let mut max_y = 0.0_f32;
            let mut raw_words: Vec<(String, f32, f32, f32, f32)> = Vec::new();
            if let Ok(words) = line.Words() {
                for word in words {
                    let Ok(rect) = word.BoundingRect() else {
                        continue;
                    };
                    min_x = min_x.min(rect.X);
                    min_y = min_y.min(rect.Y);
                    max_x = max_x.max(rect.X + rect.Width);
                    max_y = max_y.max(rect.Y + rect.Height);
                    if let Ok(wtext) = word.Text() {
                        let wt = wtext.to_string_lossy();
                        if !wt.trim().is_empty() {
                            raw_words.push((
                                wt,
                                (rect.X * inv_w).clamp(0.0, 1.0),
                                (rect.Y * inv_h).clamp(0.0, 1.0),
                                (rect.Width * inv_w).clamp(0.002, 1.0),
                                (rect.Height * inv_h).clamp(0.002, 1.0),
                            ));
                        }
                    }
                }
            }
            let (nx, ny, nw, nh) = if min_x.is_finite() && max_x > min_x && max_y > min_y {
                (
                    (min_x * inv_w).clamp(0.0, 1.0),
                    (min_y * inv_h).clamp(0.0, 1.0),
                    ((max_x - min_x) * inv_w).clamp(0.005, 1.0),
                    ((max_y - min_y) * inv_h).clamp(0.005, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };
            let glyphs = if !raw_words.is_empty() {
                build_glyphs_from_words(&raw_words, ny, nh)
            } else {
                build_glyphs_for_span(&cleaned, nx, ny, nw, nh)
            };
            lines.push(OcrLineBox {
                text: cleaned,
                x: nx,
                y: ny,
                w: nw,
                h: nh,
                angle_deg: text_angle_deg,
                pivot_image_center: true,
                glyphs,
            });
        }
    }

    Ok(OcrOutput {
        lines,
        language_tag: used_tag,
    })
}

/// 在本进程独占的 `0o700` 临时子目录中以 `create_new` + `0o600` 写入 OCR 临时 PNG，
/// 防止多用户系统 `/tmp` 下的符号链接覆盖竞争。
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn write_ocr_temp_png(
    image: &RgbaImage,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    use std::io::{BufWriter, Write};
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};

    static OCR_TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = OCR_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir =
        std::env::temp_dir().join(format!("viewrs-ocr-{}-{nanos}-{seq}", std::process::id()));
    let mut dir_builder = std::fs::DirBuilder::new();
    dir_builder.mode(0o700);
    dir_builder
        .create(&temp_dir)
        .map_err(|e| format!("创建 OCR 临时目录失败：{e}"))?;
    let temp_path = temp_dir.join("input.png");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp_path)
        .map_err(|e| {
            let _ = std::fs::remove_dir_all(&temp_dir);
            format!("创建 OCR 临时图失败：{e}")
        })?;
    let mut writer = BufWriter::new(file);
    if let Err(e) = image
        .write_to(&mut writer, image::ImageFormat::Png)
        .map_err(|e| e.to_string())
        .and_then(|()| writer.flush().map_err(|e| e.to_string()))
    {
        drop(writer);
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(format!("保存 OCR 临时图失败：{e}"));
    }
    Ok((temp_dir, temp_path))
}

#[cfg(target_os = "macos")]
fn recognize_macos(image: &RgbaImage) -> Result<OcrOutput, String> {
    use std::process::Command;

    let (temp_dir, temp_path) = write_ocr_temp_png(image)?;

    const SWIFT_SCRIPT: &str = r#"
import Foundation
import Vision
import AppKit

let path = CommandLine.arguments[1]
guard let nsImage = NSImage(contentsOfFile: path),
      let cgImage = nsImage.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    fputs("Failed to load image\n", stderr)
    exit(1)
}
let req = VNRecognizeTextRequest()
req.recognitionLevel = .accurate
req.usesLanguageCorrection = true
if #available(macOS 13.0, *) {
    req.automaticallyDetectsLanguage = true
} else {
    req.recognitionLanguages = ["zh-Hans", "zh-Hant", "en-US", "ja-JP"]
}
let handler = VNImageRequestHandler(cgImage: cgImage, options: [:])
do {
    try handler.perform([req])
    for obs in req.results ?? [] {
        if let candidate = obs.topCandidates(1).first {
            let b = obs.boundingBox
            let topY = 1.0 - b.origin.y - b.size.height
            let dx = obs.topRight.x - obs.topLeft.x
            let dy = (1.0 - obs.topRight.y) - (1.0 - obs.topLeft.y)
            let angleDeg = atan2(dy, dx) * 180.0 / .pi
            let safeText = candidate.string.replacingOccurrences(of: "\t", with: " ")
            print("\(b.origin.x)\t\(topY)\t\(b.size.width)\t\(b.size.height)\t\(angleDeg)\t\(safeText)")
        }
    }
} catch {
    fputs("\(error.localizedDescription)\n", stderr)
    exit(1)
}
"#;

    let path_str = temp_path.to_str().ok_or_else(|| {
        let _ = std::fs::remove_dir_all(&temp_dir);
        "临时路径无效".to_owned()
    })?;
    let output = Command::new("/usr/bin/swift")
        .args(["-e", SWIFT_SCRIPT, path_str])
        .output();
    let _ = std::fs::remove_dir_all(&temp_dir);

    let output = output.map_err(|e| format!("调用 macOS Vision OCR 失败：{e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            "macOS Vision OCR 返回失败（需要 macOS 12+ 与 Swift 运行环境）".to_owned()
        } else {
            stderr
        });
    }
    let lines = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|raw_line| {
            let mut parts = raw_line.splitn(6, '\t');
            let x = parts.next()?.parse::<f32>().ok()?.clamp(0.0, 1.0);
            let y = parts.next()?.parse::<f32>().ok()?.clamp(0.0, 1.0);
            let w = parts.next()?.parse::<f32>().ok()?.clamp(0.005, 1.0);
            let h = parts.next()?.parse::<f32>().ok()?.clamp(0.005, 1.0);
            let angle_deg = parts
                .next()?
                .parse::<f32>()
                .ok()
                .filter(|d| d.is_finite() && d.abs() <= 45.0)
                .unwrap_or(0.0);
            let text = clean_cjk_line_spaces(parts.next()?);
            if text.is_empty() {
                return None;
            }
            let glyphs = build_glyphs_for_span(&text, x, y, w, h);
            Some(OcrLineBox {
                text,
                x,
                y,
                w,
                h,
                angle_deg,
                pivot_image_center: false,
                glyphs,
            })
        })
        .collect();
    Ok(OcrOutput {
        lines,
        language_tag: Some("auto".to_owned()),
    })
}

#[cfg(target_os = "linux")]
fn recognize_linux(image: &RgbaImage, language_tag: Option<&str>) -> Result<OcrOutput, String> {
    use std::process::Command;

    let (temp_dir, temp_path) = write_ocr_temp_png(image)?;

    let path_str = temp_path.to_str().ok_or_else(|| {
        let _ = std::fs::remove_dir_all(&temp_dir);
        "临时路径无效".to_owned()
    })?;
    let lang = language_tag.unwrap_or("chi_sim+eng");
    let mut output = Command::new("tesseract")
        .args([path_str, "stdout", "--psm", "3", "-l", lang])
        .output();
    if let Ok(ref out) = output
        && !out.status.success()
        && language_tag.is_none()
    {
        output = Command::new("tesseract")
            .args([path_str, "stdout", "--psm", "3"])
            .output();
    }
    let _ = std::fs::remove_dir_all(&temp_dir);

    let output = output.map_err(|_| {
        "未检测到 tesseract 命令。请先安装：sudo apt install tesseract-ocr tesseract-ocr-chi-sim"
            .to_owned()
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            "tesseract 识别失败".to_owned()
        } else {
            stderr
        });
    }
    let lines = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(clean_cjk_line_spaces)
        .filter(|l| !l.is_empty())
        .map(|text| OcrLineBox {
            text,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            angle_deg: 0.0,
            pivot_image_center: false,
            glyphs: Vec::new(),
        })
        .collect();
    Ok(OcrOutput {
        lines,
        language_tag: Some(lang.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_cjk_spaces_while_preserving_latin_words() {
        assert_eq!(
            clean_cjk_line_spaces("图 片 查 看 器 ViewRS 0.2.38 发布"),
            "图片查看器ViewRS 0.2.38发布"
        );
        assert_eq!(
            clean_cjk_line_spaces("Hello   World   123"),
            "Hello World 123"
        );
        assert_eq!(
            clean_cjk_line_spaces("  今 天 ， 天 气 真 好 ！ "),
            "今天，天气真好！"
        );
    }

    #[test]
    fn joins_lines_for_multiline_and_single_line_copy() {
        let lines = vec![
            "第一行中文".to_owned(),
            "第二行接续".to_owned(),
            "Hello".to_owned(),
            "World".to_owned(),
        ];
        assert_eq!(
            join_ocr_lines(&lines, false),
            "第一行中文\n第二行接续\nHello\nWorld"
        );
        assert_eq!(
            join_ocr_lines(&lines, true),
            "第一行中文第二行接续Hello World"
        );
    }

    #[test]
    fn resizes_oversized_images_within_ocr_limit() {
        let img = RgbaImage::new(4000, 2000);
        let resized = resize_if_exceeds(&img, 2000);
        assert_eq!((resized.width(), resized.height()), (2000, 1000));
    }

    #[test]
    fn builds_monotonic_glyphs_with_word_spaces() {
        let words = vec![
            ("img1".to_owned(), 0.1, 0.2, 0.1, 0.05),
            ("img2".to_owned(), 0.25, 0.2, 0.1, 0.05),
        ];
        let glyphs = build_glyphs_from_words(&words, 0.2, 0.05);
        let text: String = glyphs.iter().map(|g| g.ch).collect();
        assert_eq!(text, "img1 img2");
        assert!(glyphs.windows(2).all(|w| w[1].x >= w[0].x));
    }
}
