//! 图片文件属性、EXIF 元数据（含 GPS）与多格式 AI 生成参数解析模块。
//!
//! 支持 PNG（`tEXt` / `zTXt` / 压缩及未压缩 `iTXt`）、JPEG / WebP / TIFF（EXIF `UserComment` / `ImageDescription`）
//! 以及 XMP `<dc:description>` 中的常见 AI 绘图元数据。

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::Command;

use exif::{Exif, In, Reader, Tag, Value};
use flate2::read::ZlibDecoder;

use crate::raw_preview;

/// 解压 PNG `zTXt` / 压缩 `iTXt` 的单块最大字节上限（8 MiB，防压缩炸弹）。
const MAX_DECOMPRESSED_TEXT_BYTES: u64 = 8 * 1024 * 1024;

/// EXIF GPS 地理坐标与可选海拔信息。
#[derive(Clone, Debug, PartialEq)]
pub struct GpsInfo {
    /// 十进制纬度（北纬为正，南纬为负）。
    pub latitude: f64,
    /// 十进制经度（东经为正，西经为负）。
    pub longitude: f64,
    /// 海拔高度（米），若存在。
    pub altitude_m: Option<f64>,
}

impl GpsInfo {
    /// 格式化为人类可读的坐标文本（例如 `39.90420° N, 116.40740° E`）。
    #[must_use]
    pub fn formatted_coords(&self) -> String {
        let lat_dir = if self.latitude >= 0.0 { 'N' } else { 'S' };
        let lon_dir = if self.longitude >= 0.0 { 'E' } else { 'W' };
        format!(
            "{:.5}° {lat_dir}, {:.5}° {lon_dir}",
            self.latitude.abs(),
            self.longitude.abs()
        )
    }

    /// 构造免登录 OpenStreetMap 地图链接。
    #[must_use]
    pub fn map_url(&self) -> String {
        format!(
            "https://www.openstreetmap.org/?mlat={:.6}&mlon={:.6}#map=16/{:.6}/{:.6}",
            self.latitude, self.longitude, self.latitude, self.longitude
        )
    }
}

/// 从 PNG `tEXt` / `iTXt` 块解析出的 AI 绘图生成元数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiMetadata {
    /// 识别出的来源标签（如 `Stable Diffusion`、`NovelAI`、`ComfyUI`）。
    pub source: String,
    /// 正向提示词。
    pub prompt: Option<String>,
    /// 反向提示词。
    pub negative_prompt: Option<String>,
    /// 生成参数摘要（Steps / Sampler / CFG / Seed / Model 等）。
    pub params: Option<String>,
}

/// 供右上角轻量信息浮层展示的结构化元数据。
#[derive(Clone, Debug, Default)]
pub struct ImageMetadata {
    /// 文件名。
    pub file_name: String,
    /// 图片宽度（像素）。
    pub width: u32,
    /// 图片高度（像素）。
    pub height: u32,
    /// 可读的文件大小字符串（如 `2.45 MB`）。
    pub file_size: String,
    /// 图片格式标签。
    pub format_label: String,
    /// 相机型号（EXIF `Model`）。
    pub camera: Option<String>,
    /// 镜头型号（EXIF `LensModel`）。
    pub lens: Option<String>,
    /// 光圈值（EXIF `FNumber`，如 `f/2.8`）。
    pub aperture: Option<String>,
    /// 快门速度（EXIF `ExposureTime`，如 `1/250 s`）。
    pub shutter_speed: Option<String>,
    /// 感光度（EXIF `PhotographicSensitivity`，如 `ISO 400`）。
    pub iso: Option<String>,
    /// 拍摄时间（EXIF `DateTimeOriginal`）。
    pub taken_at: Option<String>,
    /// 原始方向说明（EXIF `Orientation`）。
    pub orientation: Option<String>,
    /// 软件名称（EXIF `Software`）。
    pub software: Option<String>,
    /// GPS 地理坐标（若存在）。
    pub gps: Option<GpsInfo>,
    /// AI 绘图生成元数据（若存在）。
    pub ai: Option<AiMetadata>,
    /// 是否已完成 EXIF / GPS / AI 详情解析（按需懒加载，避免打开图片时重复读盘）。
    pub details_loaded: bool,
}

impl ImageMetadata {
    /// 轻量构建基础元数据（仅 `stat` 文件大小，不读取文件内容、不解析 EXIF/AI）。
    #[must_use]
    pub fn basic_from_path(path: &Path, width: u32, height: u32, format_label: &str) -> Self {
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名")
            .to_owned();

        let file_size = fs::metadata(path)
            .map(|m| format_file_size(m.len()))
            .unwrap_or_else(|_| "未知".to_owned());

        Self {
            file_name,
            width,
            height,
            file_size,
            format_label: format_label.to_owned(),
            details_loaded: false,
            ..Self::default()
        }
    }

    /// 按需读取 EXIF、GPS 与 AI 绘图生成元数据（仅在展开 `I` 信息面板时调用）。
    pub fn load_details(&mut self, path: &Path) {
        if self.details_loaded {
            return;
        }
        self.details_loaded = true;

        if let Some(exif) = read_exif(path) {
            self.camera = exif_text(&exif, Tag::Model);
            self.lens = exif_text(&exif, Tag::LensModel);
            self.aperture = exif_text(&exif, Tag::FNumber).map(|v| format!("f/{v}"));
            self.shutter_speed = exif_text(&exif, Tag::ExposureTime).map(|v| format!("{v} s"));
            self.iso = exif_text(&exif, Tag::PhotographicSensitivity).map(|v| format!("ISO {v}"));
            self.taken_at = exif_text(&exif, Tag::DateTimeOriginal);
            self.orientation = exif
                .get_field(Tag::Orientation, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .map(|code| orientation_label(code as u16).to_owned());
            self.software = exif_text(&exif, Tag::Software);
            self.gps = extract_gps(&exif);
            self.ai = extract_exif_ai_metadata(&exif, self.software.as_deref());
        }

        // 限制只读文件前 4 MiB 扫描 PNG/XMP AI 元数据，避免对 1.9 GB 超大 TIFF 执行整文件 fs::read 吃爆内存。
        if let Ok(bytes) = read_file_prefix(path, 4 * 1024 * 1024) {
            let is_png = self.format_label.eq_ignore_ascii_case("PNG")
                || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                || path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            if self.ai.is_none() && is_png {
                self.ai = parse_png_ai_metadata(&bytes);
            }
            if self.ai.is_none() {
                self.ai = parse_xmp_ai_metadata(&bytes);
            }
        }
    }

    /// 从文件路径与解码结果构建完整元数据。
    #[allow(dead_code)]
    #[must_use]
    pub fn from_path(path: &Path, width: u32, height: u32, format_label: &str) -> Self {
        let mut meta = Self::basic_from_path(path, width, height, format_label);
        meta.load_details(path);
        meta
    }
}

/// 在系统默认浏览器中安全打开 HTTPS 地图链接（无 shell 字符串拼接）。
pub fn open_map_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("仅允许打开 HTTPS 地图链接".to_owned());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开浏览器：{err}"))
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开浏览器：{err}"))
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开浏览器：{err}"))
    }
}

fn extract_gps(exif: &Exif) -> Option<GpsInfo> {
    let lat_vals = exif_rationals(exif, Tag::GPSLatitude)?;
    let lon_vals = exif_rationals(exif, Tag::GPSLongitude)?;
    let lat_ref = exif_text(exif, Tag::GPSLatitudeRef).unwrap_or_default();
    let lon_ref = exif_text(exif, Tag::GPSLongitudeRef).unwrap_or_default();

    let mut lat = dms_to_decimal(lat_vals)?;
    let mut lon = dms_to_decimal(lon_vals)?;
    if lat_ref.to_ascii_uppercase().starts_with('S') {
        lat = -lat;
    }
    if lon_ref.to_ascii_uppercase().starts_with('W') {
        lon = -lon;
    }
    if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 {
        return None;
    }

    let altitude_m = exif
        .get_field(Tag::GPSAltitude, In::PRIMARY)
        .and_then(|f| match &f.value {
            Value::Rational(v) => v.first().and_then(|r| {
                if r.denom == 0 {
                    None
                } else {
                    Some(f64::from(r.num) / f64::from(r.denom))
                }
            }),
            _ => None,
        })
        .map(|alt| {
            let below = exif
                .get_field(Tag::GPSAltitudeRef, In::PRIMARY)
                .and_then(|f| match &f.value {
                    Value::Byte(v) => v.first().copied(),
                    _ => f.value.get_uint(0).map(|x| x as u8),
                })
                .is_some_and(|r| r == 1);
            if below { -alt } else { alt }
        });

    Some(GpsInfo {
        latitude: lat,
        longitude: lon,
        altitude_m,
    })
}

fn exif_rationals(exif: &Exif, tag: Tag) -> Option<[f64; 3]> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let Value::Rational(ref list) = field.value else {
        return None;
    };
    if list.len() < 3 {
        return None;
    }
    let mut out = [0.0_f64; 3];
    for (dst, r) in out.iter_mut().zip(list.iter().take(3)) {
        if r.denom == 0 {
            return None;
        }
        *dst = f64::from(r.num) / f64::from(r.denom);
    }
    Some(out)
}

fn dms_to_decimal([deg, min, sec]: [f64; 3]) -> Option<f64> {
    let val = deg + min / 60.0 + sec / 3600.0;
    val.is_finite().then_some(val)
}

/// 从 PNG 字节流中读取 `tEXt`、`zTXt` 与 `iTXt`（含压缩）块并解析常见 AI 绘图元数据。
#[must_use]
pub fn parse_png_ai_metadata(bytes: &[u8]) -> Option<AiMetadata> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[..8] != PNG_SIG {
        return None;
    }

    let mut texts: Vec<(String, String)> = Vec::new();
    let mut pos = 8usize;
    while pos.saturating_add(12) <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let chunk_type = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            break;
        };
        let Some(next_pos) = data_end.checked_add(4) else {
            break;
        };
        if next_pos > bytes.len() {
            break;
        }
        let data = &bytes[data_start..data_end];
        if chunk_type == b"tEXt" {
            if let Some(pair) = decode_png_text(data) {
                texts.push(pair);
            }
        } else if chunk_type == b"zTXt" {
            if let Some(pair) = decode_png_ztxt(data) {
                texts.push(pair);
            }
        } else if chunk_type == b"iTXt" {
            if let Some(pair) = decode_png_itxt(data) {
                texts.push(pair);
            }
        } else if chunk_type == b"IEND" {
            break;
        }
        pos = next_pos;
    }

    interpret_ai_texts(&texts)
}

fn inflate_zlib(compressed: &[u8]) -> Option<Vec<u8>> {
    let decoder = ZlibDecoder::new(compressed);
    let mut out = Vec::new();
    decoder
        .take(MAX_DECOMPRESSED_TEXT_BYTES)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

fn decode_png_text(data: &[u8]) -> Option<(String, String)> {
    let nul = data.iter().position(|&b| b == 0)?;
    let keyword = String::from_utf8_lossy(&data[..nul]).into_owned();
    let text = String::from_utf8_lossy(&data[nul + 1..]).trim().to_owned();
    (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text))
}

fn decode_png_ztxt(data: &[u8]) -> Option<(String, String)> {
    let nul = data.iter().position(|&b| b == 0)?;
    let keyword = String::from_utf8_lossy(&data[..nul]).into_owned();
    // compression_method (1B) + zlib stream
    let rest = data.get(nul + 1..)?;
    let compression_method = *rest.first()?;
    if compression_method != 0 {
        return None;
    }
    let inflated = inflate_zlib(rest.get(1..)?)?;
    let text = String::from_utf8_lossy(&inflated).trim().to_owned();
    (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text))
}

fn decode_png_itxt(data: &[u8]) -> Option<(String, String)> {
    let kw_end = data.iter().position(|&b| b == 0)?;
    let keyword = String::from_utf8_lossy(&data[..kw_end]).into_owned();
    // compression_flag (1B) + compression_method (1B)
    let rest = data.get(kw_end + 1..)?;
    if rest.len() < 2 {
        return None;
    }
    let compression_flag = rest[0];
    let compression_method = rest[1];
    let after_flags = rest.get(2..)?;
    // language_tag\0translated_keyword\0text
    let lang_end = after_flags.iter().position(|&b| b == 0)?;
    let after_lang = after_flags.get(lang_end + 1..)?;
    let trans_end = after_lang.iter().position(|&b| b == 0)?;
    let text_bytes = after_lang.get(trans_end + 1..)?;
    let owned;
    let decoded_slice = if compression_flag == 1 && compression_method == 0 {
        owned = inflate_zlib(text_bytes)?;
        owned.as_slice()
    } else if compression_flag == 0 {
        text_bytes
    } else {
        return None;
    };
    let text = String::from_utf8_lossy(decoded_slice).trim().to_owned();
    (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text))
}

/// 从 EXIF `UserComment` / `ImageDescription` 提取 AI 绘图元数据（覆盖 JPEG / WebP / PNG `eXIf` / TIFF）。
fn extract_exif_ai_metadata(exif: &Exif, software: Option<&str>) -> Option<AiMetadata> {
    let mut texts: Vec<(String, String)> = Vec::new();
    if let Some(sw) = software {
        texts.push(("Software".to_owned(), sw.to_owned()));
    }
    if let Some(field) = exif.get_field(Tag::UserComment, In::PRIMARY)
        && let Some(decoded) = decode_exif_user_comment(&field.value)
    {
        texts.push(("UserComment".to_owned(), decoded));
    }
    if let Some(desc) = exif_text(exif, Tag::ImageDescription) {
        texts.push(("Description".to_owned(), desc));
    }
    interpret_ai_texts(&texts)
}

/// 解码 EXIF `UserComment` 字节流（支持 `UNICODE\0` UTF-16BE/LE、`ASCII\0\0\0` 与原始 UTF-8）。
#[must_use]
pub fn decode_exif_user_comment(value: &Value) -> Option<String> {
    let Value::Undefined(bytes, _) = value else {
        return None;
    };
    if bytes.is_empty() {
        return None;
    }
    let text = if bytes.starts_with(b"UNICODE\0") {
        decode_utf16_auto(&bytes[8..])
    } else if bytes.len() >= 8
        && matches!(
            &bytes[..8],
            b"ASCII\0\0\0" | b"JIS\0\0\0\0\0" | b"\0\0\0\0\0\0\0\0"
        )
    {
        String::from_utf8_lossy(&bytes[8..]).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    let trimmed = text.trim_matches('\0').trim().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn decode_utf16_auto(bytes: &[u8]) -> String {
    if bytes.len() < 2 {
        return String::new();
    }
    let use_be = if bytes.starts_with(&[0xfe, 0xff]) {
        true
    } else if bytes.starts_with(&[0xff, 0xfe]) {
        false
    } else {
        // 统计偶数/奇数位置零字节数判断端序（ASCII 文本在 UTF-16 中每字符含一个 0x00）
        let even_zeros = bytes.iter().step_by(2).filter(|&&b| b == 0).count();
        let odd_zeros = bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        even_zeros >= odd_zeros
    };
    let start = if bytes.starts_with(&[0xfe, 0xff]) || bytes.starts_with(&[0xff, 0xfe]) {
        2
    } else {
        0
    };
    let mut units = Vec::with_capacity((bytes.len() - start) / 2);
    for pair in bytes[start..].as_chunks::<2>().0 {
        let code = if use_be {
            u16::from_be_bytes([pair[0], pair[1]])
        } else {
            u16::from_le_bytes([pair[0], pair[1]])
        };
        if code == 0 {
            continue;
        }
        units.push(code);
    }
    String::from_utf16_lossy(&units)
}

/// 从原始字节流中的 XMP `<dc:description>` 提取潜在 AI 提示词（覆盖 WebP / JPEG / PNG）。
fn parse_xmp_ai_metadata(bytes: &[u8]) -> Option<AiMetadata> {
    const MAX_SCAN: usize = 512 * 1024;
    let slice = if bytes.len() > MAX_SCAN {
        // XMP 通常位于文件头部或尾部，首尾各检查 256 KiB
        let head = &bytes[..MAX_SCAN / 2];
        let tail = &bytes[bytes.len() - MAX_SCAN / 2..];
        return parse_xmp_slice(head).or_else(|| parse_xmp_slice(tail));
    } else {
        bytes
    };
    parse_xmp_slice(slice)
}

fn parse_xmp_slice(bytes: &[u8]) -> Option<AiMetadata> {
    let text = String::from_utf8_lossy(bytes);
    let desc_start = text.find("<dc:description>")?;
    let after = &text[desc_start..];
    let li_start = after.find("<rdf:li")?;
    let tag_end = after[li_start..].find('>')?;
    let content_start = li_start + tag_end + 1;
    let content_end = after[content_start..].find("</rdf:li>")?;
    let raw = unescape_xml(&after[content_start..content_start + content_end]);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    interpret_ai_texts(&[("Description".to_owned(), trimmed.to_owned())])
}

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn interpret_ai_texts(texts: &[(String, String)]) -> Option<AiMetadata> {
    if texts.is_empty() {
        return None;
    }

    // 1. Automatic1111 / Forge / reForge / SD.Next
    if let Some((_, raw)) = texts
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("parameters"))
    {
        return Some(parse_a1111_parameters(raw));
    }

    // 2. SwarmUI (`sui_image_params` / `generation_data`)
    if let Some((_, raw)) = texts.iter().find(|(k, _)| {
        k.eq_ignore_ascii_case("sui_image_params") || k.eq_ignore_ascii_case("generation_data")
    }) {
        let prompt = extract_json_string(raw, "prompt");
        let negative_prompt = extract_json_string(raw, "negativeprompt")
            .or_else(|| extract_json_string(raw, "negative_prompt"));
        let model = extract_json_string(raw, "model");
        let mut param_parts = Vec::new();
        if let Some(m) = model {
            param_parts.push(format!("Model: {m}"));
        }
        if let Some(steps) = extract_json_scalar(raw, "steps") {
            param_parts.push(format!("Steps: {steps}"));
        }
        if let Some(cfg) =
            extract_json_scalar(raw, "cfgscale").or_else(|| extract_json_scalar(raw, "cfg"))
        {
            param_parts.push(format!("CFG: {cfg}"));
        }
        if let Some(seed) = extract_json_scalar(raw, "seed") {
            param_parts.push(format!("Seed: {seed}"));
        }
        return Some(AiMetadata {
            source: "SwarmUI".to_owned(),
            prompt: prompt.or_else(|| Some(raw.to_owned())),
            negative_prompt,
            params: (!param_parts.is_empty()).then(|| param_parts.join(" · ")),
        });
    }

    // 3. InvokeAI (`invokeai_metadata` / `sd-metadata`)
    if let Some((_, raw)) = texts.iter().find(|(k, _)| {
        k.eq_ignore_ascii_case("invokeai_metadata") || k.eq_ignore_ascii_case("sd-metadata")
    }) {
        let prompt = extract_json_string(raw, "positive_prompt")
            .or_else(|| extract_json_string(raw, "prompt"));
        let negative_prompt = extract_json_string(raw, "negative_prompt");
        let mut param_parts = Vec::new();
        if let Some(steps) = extract_json_scalar(raw, "steps") {
            param_parts.push(format!("Steps: {steps}"));
        }
        if let Some(cfg) = extract_json_scalar(raw, "cfg_scale") {
            param_parts.push(format!("CFG: {cfg}"));
        }
        if let Some(seed) = extract_json_scalar(raw, "seed") {
            param_parts.push(format!("Seed: {seed}"));
        }
        return Some(AiMetadata {
            source: "InvokeAI".to_owned(),
            prompt,
            negative_prompt,
            params: (!param_parts.is_empty()).then(|| param_parts.join(" · ")),
        });
    }

    // 4. NovelAI (`Comment` JSON or `Description`)
    let software = texts
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("software"))
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let software_lower = software.to_ascii_lowercase();
    if let Some((_, comment)) = texts
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("comment"))
        && (software_lower.contains("novelai")
            || comment.contains("\"prompt\"")
            || comment.contains("\"uc\""))
    {
        let prompt = extract_json_string(comment, "prompt").or_else(|| {
            texts
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("description"))
                .map(|(_, v)| v.clone())
        });
        let negative_prompt = extract_json_string(comment, "uc");
        let mut param_parts = Vec::new();
        if let Some(steps) = extract_json_scalar(comment, "steps") {
            param_parts.push(format!("Steps: {steps}"));
        }
        if let Some(sampler) = extract_json_string(comment, "sampler") {
            param_parts.push(format!("Sampler: {sampler}"));
        }
        if let Some(scale) = extract_json_scalar(comment, "scale") {
            param_parts.push(format!("CFG: {scale}"));
        }
        if let Some(seed) = extract_json_scalar(comment, "seed") {
            param_parts.push(format!("Seed: {seed}"));
        }
        let source = if software_lower.contains("novelai") {
            "NovelAI"
        } else {
            "AI 生成"
        };
        return Some(AiMetadata {
            source: source.to_owned(),
            prompt,
            negative_prompt,
            params: (!param_parts.is_empty()).then(|| param_parts.join(" · ")),
        });
    }

    // 5. ComfyUI (`prompt` JSON graph)
    if let Some((_, comfy_raw)) = texts.iter().find(|(k, _)| k.eq_ignore_ascii_case("prompt"))
        && comfy_raw.trim_start().starts_with('{')
    {
        let extracted = extract_all_json_strings(comfy_raw, "text");
        let prompt = extracted.first().cloned();
        let negative_prompt = extracted.get(1).cloned();
        let model = extract_json_string(comfy_raw, "ckpt_name")
            .or_else(|| extract_json_string(comfy_raw, "unet_name"));
        let mut param_parts = Vec::new();
        if let Some(m) = model {
            param_parts.push(format!("Model: {m}"));
        }
        if let Some(steps) = extract_json_scalar(comfy_raw, "steps") {
            param_parts.push(format!("Steps: {steps}"));
        }
        if let Some(cfg) = extract_json_scalar(comfy_raw, "cfg") {
            param_parts.push(format!("CFG: {cfg}"));
        }
        if let Some(seed) = extract_json_scalar(comfy_raw, "seed") {
            param_parts.push(format!("Seed: {seed}"));
        }
        return Some(AiMetadata {
            source: "ComfyUI".to_owned(),
            prompt,
            negative_prompt,
            params: (!param_parts.is_empty()).then(|| param_parts.join(" · ")),
        });
    }

    // 6. ComfyUI fallback (`workflow` only)
    if texts
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("workflow") && v.trim_start().starts_with('{'))
    {
        return Some(AiMetadata {
            source: "ComfyUI".to_owned(),
            prompt: None,
            negative_prompt: None,
            params: Some("包含 Workflow 节点图".to_owned()),
        });
    }

    // 7. DreamStudio (`Dream`)
    if let Some((_, raw)) = texts.iter().find(|(k, _)| k.eq_ignore_ascii_case("dream")) {
        return Some(AiMetadata {
            source: "DreamStudio".to_owned(),
            prompt: Some(raw.to_owned()),
            negative_prompt: None,
            params: None,
        });
    }

    // 8. 任意文本块（如 EXIF `UserComment` / `Description` / `Comment`）中内嵌 A1111 格式
    for (_, raw) in texts {
        if raw.contains("Negative prompt:")
            || (raw.contains("Steps:") && (raw.contains("Sampler:") || raw.contains("Seed:")))
        {
            return Some(parse_a1111_parameters(raw));
        }
    }

    // 9. Midjourney / 通用 AI 提示词启发式匹配
    for (k, raw) in texts {
        if k.eq_ignore_ascii_case("software") {
            continue;
        }
        let lower = raw.to_ascii_lowercase();
        if lower.contains("--ar ")
            || lower.contains("--v ")
            || lower.contains("--niji ")
            || lower.contains("job id:")
        {
            return Some(AiMetadata {
                source: "Midjourney".to_owned(),
                prompt: Some(raw.to_owned()),
                negative_prompt: None,
                params: None,
            });
        }
        if k.eq_ignore_ascii_case("description")
            && (software_lower.contains("novelai")
                || software_lower.contains("midjourney")
                || software_lower.contains("comfyui")
                || software_lower.contains("stable diffusion")
                || software_lower.contains("flux")
                || software_lower.contains("jimeng")
                || software_lower.contains("liblib")
                || software_lower.contains("firefly")
                || software_lower.contains("dall")
                || software_lower.contains("imagen"))
        {
            return Some(AiMetadata {
                source: if software.is_empty() {
                    "AI 生成".to_owned()
                } else {
                    software.to_owned()
                },
                prompt: Some(raw.to_owned()),
                negative_prompt: None,
                params: None,
            });
        }
    }

    None
}

fn parse_a1111_parameters(raw: &str) -> AiMetadata {
    let trimmed = raw.trim();
    let (before_steps, params) = if let Some(idx) = trimmed.rfind("\nSteps:") {
        (
            trimmed[..idx].trim(),
            Some(trimmed[idx + 1..].trim().to_owned()),
        )
    } else if trimmed.starts_with("Steps:") {
        ("", Some(trimmed.to_owned()))
    } else {
        (trimmed, None)
    };

    let (prompt, negative_prompt) = if let Some(neg_idx) = before_steps.find("Negative prompt:") {
        let pos = before_steps[..neg_idx].trim();
        let neg = before_steps[neg_idx + "Negative prompt:".len()..].trim();
        (
            (!pos.is_empty()).then(|| pos.to_owned()),
            (!neg.is_empty()).then(|| neg.to_owned()),
        )
    } else {
        (
            (!before_steps.is_empty()).then(|| before_steps.to_owned()),
            None,
        )
    };

    AiMetadata {
        source: "Stable Diffusion".to_owned(),
        prompt,
        negative_prompt,
        params,
    }
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    extract_all_json_strings(json, key).into_iter().next()
}

fn extract_all_json_strings(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let mut results = Vec::new();
    let mut search_from = 0usize;

    while let Some(rel) = json[search_from..].find(&needle) {
        let after_key = search_from + rel + needle.len();
        let rest = json[after_key..].trim_start();
        let Some(after_colon) = rest.strip_prefix(':') else {
            search_from = after_key;
            continue;
        };
        let val_start = after_colon.trim_start();
        if let Some(quoted) = val_start.strip_prefix('"')
            && let Some((parsed, consumed)) = parse_json_string_body(quoted)
        {
            let trimmed = parsed.trim();
            if !trimmed.is_empty() {
                results.push(trimmed.to_owned());
            }
            search_from = after_key + (json[after_key..].len() - quoted.len()) + consumed;
        } else {
            search_from = after_key;
        }
        if results.len() >= 4 {
            break;
        }
    }

    results
}

fn parse_json_string_body(s: &str) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Some((out, idx + 1)),
            '\\' => {
                let (_, esc) = chars.next()?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut hex = String::with_capacity(4);
                        for _ in 0..4 {
                            hex.push(chars.next()?.1);
                        }
                        if let Ok(code) = u32::from_str_radix(&hex, 16)
                            && let Some(decoded) = char::from_u32(code)
                        {
                            out.push(decoded);
                        }
                    }
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
    None
}

fn extract_json_scalar(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = json[idx + needle.len()..].trim_start().strip_prefix(':')?;
    let val = rest.trim_start();
    if val.starts_with('"') || val.starts_with('{') || val.starts_with('[') {
        return None;
    }
    let end = val.find([',', '}', ']', '\n', '\r']).unwrap_or(val.len());
    let token = val[..end].trim();
    (!token.is_empty()).then(|| token.to_owned())
}

fn read_file_prefix(path: &Path, max_bytes: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let file = File::open(path)?;
    let cap = file
        .metadata()
        .map(|m| m.len().min(max_bytes) as usize)
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(cap);
    file.take(max_bytes).read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_exif(path: &Path) -> Option<Exif> {
    // 超过 64 MiB 的超大文件（尤其是百兆/GB 级 TIFF，kamadak-exif 会对 TIFF 执行 read_to_end）
    // 改为仅读取前 2 MiB 头部解析 EXIF，避免打开信息面板时瞬间吃爆数 GB 内存。
    let file = File::open(path).ok()?;
    let file_len = file.metadata().ok().map_or(0, |m| m.len());
    let container_exif = if file_len > 64 * 1024 * 1024 {
        let prefix = read_file_prefix(path, 2 * 1024 * 1024).ok()?;
        let mut cursor = std::io::Cursor::new(prefix);
        Reader::new().read_from_container(&mut cursor).ok()
    } else {
        let mut reader = BufReader::new(file);
        Reader::new().read_from_container(&mut reader).ok()
    };
    if container_exif.is_some() {
        return container_exif;
    }
    // 相机 RAW 兜底：RAF / CR3 等容器 kamadak-exif 无法直接解析时，
    // 改读内嵌 JPEG 预览图自身的 EXIF（相机 / 镜头 / 拍摄参数多在其中）。
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if raw_preview::is_raw_extension(ext) && file_len <= 256 * 1024 * 1024 {
        let bytes = fs::read(path).ok()?;
        let preview = raw_preview::find_embedded_jpegs(&bytes)
            .into_iter()
            .next()?;
        let mut cursor = std::io::Cursor::new(&bytes[preview.start..preview.end]);
        return Reader::new().read_from_container(&mut cursor).ok();
    }
    None
}

fn exif_text(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let value = field.display_value().to_string();
    let trimmed = value.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// 将 EXIF `Orientation` 数值转换为简洁的中文说明。
#[must_use]
pub fn orientation_label(code: u16) -> &'static str {
    match code {
        1 => "正常 (1)",
        2 => "水平镜像 (2)",
        3 => "旋转 180° (3)",
        4 => "垂直镜像 (4)",
        5 => "镜像并顺时针 90° (5)",
        6 => "顺时针 90° (6)",
        7 => "镜像并逆时针 90° (7)",
        8 => "逆时针 90° (8)",
        _ => "未知方向",
    }
}

/// 将字节数格式化为简洁可读的字符串。
#[must_use]
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let size = bytes as f64;
    if size >= GB {
        format!("{:.2} GB", size / GB)
    } else if size >= MB {
        format!("{:.2} MB", size / MB)
    } else if size >= KB {
        format!("{:.1} KB", size / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_png_with_text(chunk_type: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(chunk_type);
        out.extend_from_slice(data);
        out.extend_from_slice(&0u32.to_be_bytes()); // dummy CRC (parser ignores CRC)
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(b"IEND");
        out.extend_from_slice(&0u32.to_be_bytes());
        out
    }

    #[test]
    fn parses_a1111_png_text_chunk() {
        let payload = b"parameters\0masterpiece, alpine lake\nNegative prompt: blurry, lowres\nSteps: 28, Sampler: DPM++ 2M, CFG scale: 7, Seed: 42";
        let png = make_png_with_text(b"tEXt", payload);
        let ai = parse_png_ai_metadata(&png).expect("should parse A1111 metadata");
        assert_eq!(ai.source, "Stable Diffusion");
        assert_eq!(ai.prompt.as_deref(), Some("masterpiece, alpine lake"));
        assert_eq!(ai.negative_prompt.as_deref(), Some("blurry, lowres"));
        assert!(ai.params.as_deref().unwrap_or("").contains("Steps: 28"));
    }

    #[test]
    fn parses_novelai_itxt_chunk() {
        let json = r#"{"prompt":"1girl, sunset","uc":"bad hands","steps":23,"sampler":"k_euler","scale":6,"seed":99}"#;
        let mut payload = b"Comment\0\0\0\0\0".to_vec();
        payload.extend_from_slice(json.as_bytes());
        let png = make_png_with_text(b"iTXt", &payload);
        let ai = parse_png_ai_metadata(&png).expect("should parse NovelAI metadata");
        assert_eq!(ai.prompt.as_deref(), Some("1girl, sunset"));
        assert_eq!(ai.negative_prompt.as_deref(), Some("bad hands"));
        assert_eq!(
            ai.params.as_deref(),
            Some("Steps: 23 · Sampler: k_euler · CFG: 6 · Seed: 99")
        );
    }

    #[test]
    fn formats_gps_coords_and_map_url() {
        let gps = GpsInfo {
            latitude: 39.9042,
            longitude: 116.4074,
            altitude_m: Some(43.5),
        };
        assert_eq!(gps.formatted_coords(), "39.90420° N, 116.40740° E");
        assert!(
            gps.map_url()
                .starts_with("https://www.openstreetmap.org/?mlat=39.904200&mlon=116.407400")
        );

        let south_west = GpsInfo {
            latitude: -33.8688,
            longitude: -70.6693,
            altitude_m: None,
        };
        assert_eq!(south_west.formatted_coords(), "33.86880° S, 70.66930° W");
        assert!(open_map_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn parses_compressed_png_ztxt_and_itxt_chunks() {
        use flate2::Compression;
        use flate2::write::ZlibEncoder;
        use std::io::Write;

        let text = "cyberpunk street\nNegative prompt: blurry\nSteps: 20, Sampler: Euler, Seed: 7";
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(text.as_bytes()).expect("zlib write");
        let compressed = enc.finish().expect("zlib finish");

        let mut ztxt_payload = b"parameters\0\0".to_vec();
        ztxt_payload.extend_from_slice(&compressed);
        let ztxt_png = make_png_with_text(b"zTXt", &ztxt_payload);
        let ai = parse_png_ai_metadata(&ztxt_png).expect("parse compressed zTXt");
        assert_eq!(ai.source, "Stable Diffusion");
        assert_eq!(ai.prompt.as_deref(), Some("cyberpunk street"));
        assert_eq!(ai.negative_prompt.as_deref(), Some("blurry"));

        let mut itxt_payload = b"parameters\0\x01\0\0\0".to_vec();
        itxt_payload.extend_from_slice(&compressed);
        let itxt_png = make_png_with_text(b"iTXt", &itxt_payload);
        let ai2 = parse_png_ai_metadata(&itxt_png).expect("parse compressed iTXt");
        assert_eq!(ai2.prompt.as_deref(), Some("cyberpunk street"));
    }

    #[test]
    fn decodes_exif_user_comment_and_midjourney_text() {
        let mut utf16 = b"UNICODE\0".to_vec();
        for ch in "aurora lake\nNegative prompt: fog\nSteps: 30, Seed: 123".encode_utf16() {
            utf16.extend_from_slice(&ch.to_be_bytes());
        }
        let decoded = decode_exif_user_comment(&Value::Undefined(utf16, 0))
            .expect("decode utf16 user comment");
        let ai = interpret_ai_texts(&[("UserComment".to_owned(), decoded)])
            .expect("parse a1111 in user comment");
        assert_eq!(ai.source, "Stable Diffusion");
        assert_eq!(ai.prompt.as_deref(), Some("aurora lake"));

        let mj = interpret_ai_texts(&[(
            "Description".to_owned(),
            "minimalist mountain cabin --ar 16:9 --v 6.1".to_owned(),
        )])
        .expect("parse midjourney description");
        assert_eq!(mj.source, "Midjourney");
    }
}
