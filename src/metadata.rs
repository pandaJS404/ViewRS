//! 图片文件属性、EXIF 元数据（含 GPS）、PNG AI 生成参数解析模块。

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::process::Command;

use exif::{Exif, In, Reader, Tag, Value};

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
    /// GPS 地理坐标（若存在）。
    pub gps: Option<GpsInfo>,
    /// AI 绘图生成元数据（若存在）。
    pub ai: Option<AiMetadata>,
}

impl ImageMetadata {
    /// 从文件路径与解码结果构建完整元数据。
    #[must_use]
    pub fn from_path(path: &Path, width: u32, height: u32, format_label: &str) -> Self {
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名")
            .to_owned();

        let file_size = fs::metadata(path)
            .map(|m| format_file_size(m.len()))
            .unwrap_or_else(|_| "未知".to_owned());

        let mut meta = Self {
            file_name,
            width,
            height,
            file_size,
            format_label: format_label.to_owned(),
            ..Self::default()
        };

        if let Some(exif) = read_exif(path) {
            meta.camera = exif_text(&exif, Tag::Model);
            meta.lens = exif_text(&exif, Tag::LensModel);
            meta.aperture = exif_text(&exif, Tag::FNumber).map(|v| format!("f/{v}"));
            meta.shutter_speed = exif_text(&exif, Tag::ExposureTime).map(|v| format!("{v} s"));
            meta.iso = exif_text(&exif, Tag::PhotographicSensitivity).map(|v| format!("ISO {v}"));
            meta.taken_at = exif_text(&exif, Tag::DateTimeOriginal);
            meta.orientation = exif
                .get_field(Tag::Orientation, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .map(|code| orientation_label(code as u16).to_owned());
            meta.gps = extract_gps(&exif);
        }

        let is_png = format_label.eq_ignore_ascii_case("PNG")
            || path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if is_png && let Ok(bytes) = fs::read(path) {
            meta.ai = parse_png_ai_metadata(&bytes);
        }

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

/// 从 PNG 字节流中读取 `tEXt` 与未压缩 `iTXt` 块并解析常见 AI 绘图元数据。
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

fn decode_png_text(data: &[u8]) -> Option<(String, String)> {
    let nul = data.iter().position(|&b| b == 0)?;
    let keyword = String::from_utf8_lossy(&data[..nul]).into_owned();
    let text = String::from_utf8_lossy(&data[nul + 1..]).trim().to_owned();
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
    if compression_flag != 0 {
        return None;
    }
    let after_flags = rest.get(2..)?;
    // language_tag\0translated_keyword\0text
    let lang_end = after_flags.iter().position(|&b| b == 0)?;
    let after_lang = after_flags.get(lang_end + 1..)?;
    let trans_end = after_lang.iter().position(|&b| b == 0)?;
    let text_bytes = after_lang.get(trans_end + 1..)?;
    let text = String::from_utf8_lossy(text_bytes).trim().to_owned();
    (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text))
}

fn interpret_ai_texts(texts: &[(String, String)]) -> Option<AiMetadata> {
    if texts.is_empty() {
        return None;
    }

    // 1. Automatic1111 / Forge / SD.Next
    if let Some((_, raw)) = texts
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("parameters"))
    {
        return Some(parse_a1111_parameters(raw));
    }

    // 2. NovelAI (`Comment` JSON or `Description`)
    let software = texts
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("software"))
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    if let Some((_, comment)) = texts
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("comment"))
        && (software.to_ascii_lowercase().contains("novelai")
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
        let source = if software.to_ascii_lowercase().contains("novelai") {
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

    // 3. ComfyUI (`prompt` JSON graph)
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

    // 4. ComfyUI fallback (`workflow` only)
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

fn read_exif(path: &Path) -> Option<Exif> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    Reader::new().read_from_container(&mut reader).ok()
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
}
