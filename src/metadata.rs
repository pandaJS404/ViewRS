//! 图片文件属性、EXIF 元数据（含 GPS）与多格式 AI 生成参数解析模块。
//!
//! 支持 PNG（`tEXt` / `zTXt` / 压缩及未压缩 `iTXt`）、JPEG / WebP / TIFF（EXIF `UserComment` / `ImageDescription`）
//! 以及 XMP `<dc:description>` 中的常见 AI 绘图元数据。

use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;

use exif::{Exif, In, Reader, Tag, Value};
use flate2::read::ZlibDecoder;

use crate::raw_preview;

/// 解压 PNG `zTXt` / 压缩 `iTXt` 的累计字节上限（8 MiB，跨所有文本块防压缩炸弹）。
const MAX_DECOMPRESSED_TEXT_BYTES: usize = 8 * 1024 * 1024;
/// PNG 文本块最大解析数量，防止海量小文本块拖慢解析。
const MAX_PNG_TEXT_CHUNKS: usize = 64;
/// 非 PNG 文件 XMP 扫描时首部读取字节数（256 KiB）。
const XMP_HEAD_BYTES: usize = 256 * 1024;
/// 非 PNG 文件 XMP 扫描时尾部读取字节数（256 KiB）。
const XMP_TAIL_BYTES: usize = 256 * 1024;
/// PNG 元数据扫描最大读取字节数（16 MiB），避免打开超大 PNG 时整文件读入内存。
const MAX_PNG_METADATA_BYTES: usize = 16 * 1024 * 1024;
/// 非 PNG 文件 C2PA / AIGC 溯源扫描时首部读取字节数（4 MiB）。
const MAX_PROVENANCE_PREFIX_BYTES: usize = 4 * 1024 * 1024;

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

/// AI 溯源元数据展示字段类型（便于 UI 按 4 语言本地化标签）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiFieldKind {
    Model,
    Type,
    Service,
    Time,
}

/// 从 PNG `tEXt` / `iTXt` / C2PA 块解析出的 AI 绘图生成元数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiMetadata {
    /// 识别出的来源标签（如 `Stable Diffusion`、`NovelAI`、`ComfyUI`、`C2PA`）。
    pub source: String,
    /// 正向提示词。
    pub prompt: Option<String>,
    /// 反向提示词。
    pub negative_prompt: Option<String>,
    /// 生成参数摘要（Steps / Sampler / CFG / Seed / Model 等）。
    pub params: Option<String>,
    /// 结构化对齐展示字段（目前用于 C2PA 溯源信息：模型 / 类型 / 服务 / 时间）。
    pub details: Vec<(AiFieldKind, String)>,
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
    /// 图片格式标签（按扩展名或解码器传入）。
    pub format_label: String,
    /// 通过文件头魔数检测出的真实图片格式（与 `format_label` 不一致时用于提示）。
    pub actual_format: Option<String>,
    /// 文件最后修改时间（UTC 格式字符串）。
    pub modified_at: Option<String>,
    /// 色彩模型与色深说明（如 `RGBA · 8-bit (32 bpp)`）。
    pub color_info: Option<String>,
    /// 色彩空间说明（如 `sRGB`、`Display P3`、`Adobe RGB`）。
    pub color_space: Option<String>,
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
    /// 焦距（EXIF `FocalLength` / `FocalLengthIn35mmFilm`）。
    pub focal_length: Option<String>,
    /// 曝光补偿（EXIF `ExposureBiasValue`）。
    pub exposure_bias: Option<String>,
    /// 白平衡（EXIF `WhiteBalance`）。
    pub white_balance: Option<String>,
    /// 闪光灯状态（EXIF `Flash`）。
    pub flash: Option<String>,
    /// 测光模式（EXIF `MeteringMode`）。
    pub metering_mode: Option<String>,
    /// 分辨率密度（EXIF `XResolution` / `YResolution`）。
    pub dpi: Option<String>,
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
    /// 轻量构建基础元数据（仅 `stat` 文件大小与修改时间，不读取文件内容、不解析 EXIF/AI）。
    #[must_use]
    pub fn basic_from_path(path: &Path, width: u32, height: u32, format_label: &str) -> Self {
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名")
            .to_owned();

        let (file_size, modified_at) = match fs::metadata(path) {
            Ok(m) => {
                let sz = format_file_size(m.len());
                let mtime = m.modified().ok().and_then(format_system_time_utc);
                (sz, mtime)
            }
            Err(_) => ("未知".to_owned(), None),
        };

        Self {
            file_name,
            width,
            height,
            file_size,
            format_label: format_label.to_owned(),
            modified_at,
            details_loaded: false,
            ..Self::default()
        }
    }

    /// 按需读取真实格式、色彩/色深、EXIF、GPS 与 AI 绘图生成元数据（仅在展开 `I` 信息面板时调用）。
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
            self.focal_length = extract_focal_length(&exif);
            self.exposure_bias = extract_exposure_bias(&exif);
            self.white_balance = exif
                .get_field(Tag::WhiteBalance, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .and_then(|v| match v {
                    0 => Some("Auto".to_owned()),
                    1 => Some("Manual".to_owned()),
                    _ => None,
                });
            self.flash = exif
                .get_field(Tag::Flash, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .map(|v| {
                    if (v & 0x01) != 0 {
                        "Fired".to_owned()
                    } else {
                        "Off".to_owned()
                    }
                });
            self.metering_mode = exif
                .get_field(Tag::MeteringMode, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .and_then(metering_mode_label)
                .map(str::to_owned);
            self.dpi = extract_dpi(&exif);
            self.color_space = exif
                .get_field(Tag::ColorSpace, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .and_then(|v| match v {
                    1 => Some("sRGB".to_owned()),
                    2 => Some("Adobe RGB".to_owned()),
                    0xffff => Some("Uncalibrated".to_owned()),
                    _ => None,
                });
            self.color_info = extract_exif_color_info(&exif);
            self.taken_at = exif_text(&exif, Tag::DateTimeOriginal);
            self.orientation = exif
                .get_field(Tag::Orientation, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
                .map(|code| orientation_label(code as u16).to_owned());
            self.software = exif_text(&exif, Tag::Software);
            self.gps = extract_gps(&exif);
            self.ai = extract_exif_ai_metadata(&exif, self.software.as_deref());
        }

        let Some((head, tail)) = read_head_tail(path) else {
            return;
        };

        self.actual_format = detect_actual_format(&head).map(str::to_owned);
        if let Some(info) = parse_header_color_info(&head)
            && self.color_info.is_none()
        {
            self.color_info = Some(info);
        }
        if self.color_space.is_none() {
            self.color_space = parse_header_color_space(&head);
        }

        let is_png = self.actual_format.as_deref() == Some("PNG")
            || self.format_label.eq_ignore_ascii_case("PNG")
            || head.starts_with(b"\x89PNG\r\n\x1a\n")
            || path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let mut provenance_prefix: Option<Vec<u8>> = None;
        if self.ai.is_none() && is_png {
            if tail.is_none() {
                // 文件 ≤ 512 KiB，已完整读入 `head`。
                self.ai = parse_png_ai_metadata(&head);
            } else if let Ok(png_bytes) = read_file_prefix(path, MAX_PNG_METADATA_BYTES as u64) {
                self.ai = parse_png_ai_metadata(&png_bytes);
                provenance_prefix = Some(png_bytes);
            }
        }
        if self.ai.is_none() {
            self.ai = parse_xmp_slice(&head).or_else(|| tail.as_deref().and_then(parse_xmp_slice));
        }
        // 非 PNG 大文件：C2PA / AIGC 可能位于首部 256 KiB 之后，按上游 4 MiB 前缀读取，
        // 同时保留尾部 256 KiB 扫描，避免漏掉放在文件尾部的溯源记录。
        if self.ai.is_none()
            && !is_png
            && tail.is_some()
            && let Ok(prefix) = read_file_prefix(path, MAX_PROVENANCE_PREFIX_BYTES as u64)
        {
            provenance_prefix = Some(prefix);
        }
        let provenance_head = provenance_prefix.as_deref().unwrap_or(&head);
        if self.ai.is_none() {
            self.ai = parse_c2pa_ai_metadata(provenance_head)
                .or_else(|| tail.as_deref().and_then(parse_c2pa_ai_metadata));
        }
        if self.ai.is_none() {
            self.ai = parse_aigc_bytes_metadata(provenance_head)
                .or_else(|| tail.as_deref().and_then(parse_aigc_bytes_metadata));
        }
        if self.ai.is_none() {
            self.ai = parse_xmp_iptc_ai_metadata(provenance_head)
                .or_else(|| tail.as_deref().and_then(parse_xmp_iptc_ai_metadata));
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
    if !url.starts_with("https://") || url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err("仅允许打开合法的 HTTPS 地图链接".to_owned());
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
    let mut remaining_budget = MAX_DECOMPRESSED_TEXT_BYTES;
    let mut seen_chunks = 0usize;
    let mut pos = 8usize;
    while pos.saturating_add(12) <= bytes.len() {
        if seen_chunks >= MAX_PNG_TEXT_CHUNKS || remaining_budget == 0 {
            break;
        }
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
        let pair = if chunk_type == b"tEXt" {
            seen_chunks += 1;
            if data.len() > remaining_budget {
                remaining_budget = 0;
                None
            } else {
                remaining_budget -= data.len();
                decode_png_text(data)
            }
        } else if chunk_type == b"zTXt" {
            seen_chunks += 1;
            let (pair, consumed) = decode_png_ztxt(data, remaining_budget);
            remaining_budget = remaining_budget.saturating_sub(consumed);
            pair
        } else if chunk_type == b"iTXt" {
            seen_chunks += 1;
            let (pair, consumed) = decode_png_itxt(data, remaining_budget);
            remaining_budget = remaining_budget.saturating_sub(consumed);
            pair
        } else if chunk_type == b"IEND" {
            break;
        } else {
            None
        };
        if let Some((keyword, text)) = pair {
            texts.push((keyword, text));
        }
        pos = next_pos;
    }

    interpret_ai_texts(&texts)
}

fn inflate_zlib(compressed: &[u8], max_bytes: usize) -> (Vec<u8>, bool) {
    if max_bytes == 0 {
        return (Vec::new(), false);
    }
    let decoder = ZlibDecoder::new(compressed);
    let mut out = Vec::new();
    // 多读 1 字节用于判断解压结果是否超出剩余预算，避免把截断的文本交给解析器。
    let mut limited = decoder.take(max_bytes.saturating_add(1) as u64);
    let read_ok = limited.read_to_end(&mut out).is_ok();
    let within_limit = read_ok && out.len() <= max_bytes;
    (out, within_limit)
}

fn decode_png_text(data: &[u8]) -> Option<(String, String)> {
    let nul = data.iter().position(|&b| b == 0)?;
    let keyword = String::from_utf8_lossy(&data[..nul]).into_owned();
    let text = String::from_utf8_lossy(&data[nul + 1..]).trim().to_owned();
    (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text))
}

fn decode_png_ztxt(data: &[u8], max_bytes: usize) -> (Option<(String, String)>, usize) {
    let Some(nul) = data.iter().position(|&b| b == 0) else {
        return (None, 0);
    };
    let keyword = String::from_utf8_lossy(&data[..nul]).into_owned();
    // compression_method (1B) + zlib stream
    let Some(rest) = data.get(nul + 1..) else {
        return (None, 0);
    };
    let Some(&compression_method) = rest.first() else {
        return (None, 0);
    };
    if compression_method != 0 {
        return (None, 0);
    }
    let Some(compressed) = rest.get(1..) else {
        return (None, 0);
    };
    let (inflated, ok) = inflate_zlib(compressed, max_bytes);
    let consumed = inflated.len();
    if !ok {
        return (None, consumed);
    }
    let text = String::from_utf8_lossy(&inflated).trim().to_owned();
    let pair = (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text));
    (pair, consumed)
}

fn decode_png_itxt(data: &[u8], max_bytes: usize) -> (Option<(String, String)>, usize) {
    let Some(kw_end) = data.iter().position(|&b| b == 0) else {
        return (None, 0);
    };
    let keyword = String::from_utf8_lossy(&data[..kw_end]).into_owned();
    // compression_flag (1B) + compression_method (1B)
    let Some(rest) = data.get(kw_end + 1..) else {
        return (None, 0);
    };
    if rest.len() < 2 {
        return (None, 0);
    }
    let compression_flag = rest[0];
    let compression_method = rest[1];
    let Some(after_flags) = rest.get(2..) else {
        return (None, 0);
    };
    // language_tag\0translated_keyword\0text
    let Some(lang_end) = after_flags.iter().position(|&b| b == 0) else {
        return (None, 0);
    };
    let Some(after_lang) = after_flags.get(lang_end + 1..) else {
        return (None, 0);
    };
    let Some(trans_end) = after_lang.iter().position(|&b| b == 0) else {
        return (None, 0);
    };
    let Some(text_bytes) = after_lang.get(trans_end + 1..) else {
        return (None, 0);
    };
    let owned;
    let (decoded_slice, consumed) = if compression_flag == 1 && compression_method == 0 {
        let (inflated, ok) = inflate_zlib(text_bytes, max_bytes);
        let len = inflated.len();
        if !ok {
            return (None, len);
        }
        owned = inflated;
        (owned.as_slice(), len)
    } else if compression_flag == 0 {
        if text_bytes.len() > max_bytes {
            return (None, text_bytes.len());
        }
        (text_bytes, text_bytes.len())
    } else {
        return (None, 0);
    };
    let text = String::from_utf8_lossy(decoded_slice).trim().to_owned();
    let pair = (!keyword.is_empty() && !text.is_empty()).then_some((keyword, text));
    (pair, consumed)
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

/// 读取文件首部与尾部各至多 256 KiB（文件 ≤ 512 KiB 时完整读入首部，尾部为 `None`）。
/// 这样扫描 XMP 时无需将数 GB 的非 PNG 文件整体读入内存。
fn read_head_tail(path: &Path) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let max_whole = (XMP_HEAD_BYTES + XMP_TAIL_BYTES) as u64;
    if len <= max_whole {
        let mut bytes = Vec::with_capacity(len as usize);
        file.take(max_whole).read_to_end(&mut bytes).ok()?;
        return Some((bytes, None));
    }
    let mut head = vec![0u8; XMP_HEAD_BYTES];
    file.read_exact(&mut head).ok()?;
    file.seek(SeekFrom::End(-(XMP_TAIL_BYTES as i64))).ok()?;
    let mut tail = vec![0u8; XMP_TAIL_BYTES];
    file.read_exact(&mut tail).ok()?;
    Some((head, Some(tail)))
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

/// 轻量零依赖 C2PA / JUMBF 溯源元数据解析（通吃 PNG `caBX`、JPEG `APP11`、WebP、AVIF/HEIC）。
///
/// 仅提取标准声明字段（生成器、模型名/版本、IPTC 数字来源类型与创建时间），不执行联网验签。
fn parse_c2pa_ai_metadata(bytes: &[u8]) -> Option<AiMetadata> {
    if !contains_bytes(bytes, b"jumdc2pa")
        && !contains_bytes(bytes, b"c2pa.claim")
        && !contains_bytes(bytes, b"c2pa.actions")
    {
        return None;
    }

    let agent_slice = find_bytes(bytes, b"softwareAgent").map(|i| &bytes[i..]);
    let agent_name = agent_slice
        .and_then(|s| cbor_text_after_key(s, b"name", 128))
        .filter(|s| !s.is_empty());
    let agent_version = agent_slice
        .and_then(|s| cbor_text_after_key(s, b"version", 64))
        .filter(|s| !s.is_empty());
    let claim_gen = find_bytes(bytes, b"claim_generator_info")
        .and_then(|i| cbor_text_after_key(&bytes[i..], b"name", 160))
        .filter(|s| !s.is_empty());
    let digital_source = find_bytes(bytes, b"digitalSourceType")
        .and_then(|i| cbor_text_after_key(&bytes[i..], b"digitalSourceType", 256));
    let description = find_bytes(bytes, b"c2pa.created")
        .and_then(|i| cbor_text_after_key(&bytes[i..], b"description", 192))
        .filter(|s| !s.is_empty());
    let when = find_bytes(bytes, b"c2pa.created")
        .and_then(|i| cbor_text_after_key(&bytes[i..], b"when", 128))
        .filter(|s| s.len() >= 10);

    let agent_label = match (agent_name, agent_version) {
        (Some(n), Some(v)) => Some(format!("{n} {v}")),
        (Some(n), None) => Some(n),
        (None, _) => None,
    };

    let mut details = Vec::new();
    if let Some(ref model) = agent_label {
        details.push((AiFieldKind::Model, model.clone()));
    } else if let Some(ref desc) = description {
        details.push((AiFieldKind::Model, desc.clone()));
    }
    if let Some(ds) = digital_source.as_deref()
        && let Some(label) = digital_source_type_label(ds)
    {
        details.push((AiFieldKind::Type, label.to_owned()));
    }
    if let Some(gen_name) = claim_gen.as_deref()
        && agent_label.as_deref() != Some(gen_name)
    {
        details.push((AiFieldKind::Service, gen_name.to_owned()));
    }
    if let Some(ts) = when {
        details.push((AiFieldKind::Time, format_c2pa_timestamp(&ts)));
    }

    Some(AiMetadata {
        source: "C2PA".to_owned(),
        prompt: None,
        negative_prompt: None,
        params: None,
        details,
    })
}

/// 将 IPTC `DigitalSourceType` URI/枚举值映射为与 UI 本地化一致的内部类型标签。
fn digital_source_type_label(ds: &str) -> Option<&'static str> {
    let lower = ds.to_ascii_lowercase();
    if lower.contains("compositewithtrainedalgorithmicmedia")
        || lower.contains("compositewithalgorithmicmedia")
    {
        Some("AI 合成媒体")
    } else if lower.contains("trainedalgorithmicmedia") {
        Some("AI 生成媒体")
    } else if lower.contains("algorithmicallyenhanced") {
        Some("AI 增强媒体")
    } else if lower.contains("algorithmicmedia") {
        Some("算法生成媒体")
    } else {
        None
    }
}

fn is_google_ai_credit(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("made with google ai")
        || lower.contains("edited with google ai")
        || lower.contains("google generative ai")
}

/// 在限定字节范围内定位 XMP XML 片段（`<x:xmpmeta` 或 `<rdf:RDF`），避免对整块二进制做无谓解码。
fn extract_xmp_packet_str(bytes: &[u8]) -> Option<String> {
    const MAX_XMP_PACKET_BYTES: usize = 256 * 1024;
    let (start, end_tag): (usize, &[u8]) = if let Some(i) = find_bytes(bytes, b"<x:xmpmeta") {
        (i, b"</x:xmpmeta>")
    } else {
        let i = find_bytes(bytes, b"<rdf:RDF")?;
        (i, b"</rdf:RDF>")
    };
    let window_end = bytes.len().min(start + MAX_XMP_PACKET_BYTES);
    let window = &bytes[start..window_end];
    let slice = match find_bytes(window, end_tag) {
        Some(rel_end) => &window[..rel_end + end_tag.len()],
        None => window,
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

/// 从 XMP XML 片段中提取指定属性/元素的值，兼容三种常见 RDF/XML 写法：
/// 1. 属性写法：`photoshop:Credit="Made with Google AI"`
/// 2. `rdf:resource` 写法：`<Iptc4xmpExt:DigitalSourceType rdf:resource="..."/>`
/// 3. 元素文本写法：`<photoshop:Credit>Made with Google AI</photoshop:Credit>`
fn extract_xmp_property(xmp: &str, name_suffix: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(rel) = xmp[search_from..].find(name_suffix) {
        let match_start = search_from + rel;
        let after_name = match_start + name_suffix.len();
        search_from = after_name;

        let Some(next_byte) = xmp.as_bytes().get(after_name).copied() else {
            break;
        };
        if !matches!(next_byte, b'=' | b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n') {
            continue;
        }

        let rest = xmp[after_name..].trim_start();
        // 1) 属性写法：`prop="value"` 或 `prop='value'`
        if let Some(after_eq) = rest.strip_prefix('=') {
            let val_part = after_eq.trim_start();
            if let Some(val) = parse_xml_quoted_value(val_part) {
                return Some(val);
            }
            continue;
        }

        // 2) 元素写法：确认该匹配位于开始标签 `<...>` 中，而不是结束标签 `</...>`
        let before = &xmp[..match_start];
        let Some(lt_pos) = before.rfind('<') else {
            continue;
        };
        let between = &before[lt_pos + 1..];
        if between.starts_with('/') || between.contains('>') {
            continue;
        }
        let Some(gt_rel) = xmp[after_name..].find('>') else {
            continue;
        };
        let tag_tail = &xmp[after_name..after_name + gt_rel];
        // 2a) `rdf:resource="..."`
        if let Some(res_idx) = tag_tail.find("rdf:resource") {
            let after_res = tag_tail[res_idx + "rdf:resource".len()..].trim_start();
            if let Some(after_eq) = after_res.strip_prefix('=')
                && let Some(val) = parse_xml_quoted_value(after_eq.trim_start())
            {
                return Some(val);
            }
        }
        if tag_tail.trim_end().ends_with('/') {
            continue;
        }
        // 2b) 元素文本内容 `<prop>value</prop>`
        let content_start = after_name + gt_rel + 1;
        let Some(close_rel) = xmp[content_start..].find("</") else {
            continue;
        };
        let inner = &xmp[content_start..content_start + close_rel];
        if inner.contains('<') {
            continue;
        }
        let cleaned = unescape_xml(inner).trim().to_owned();
        if !cleaned.is_empty() && !cleaned.chars().any(char::is_control) {
            return Some(cleaned);
        }
    }
    None
}

fn parse_xml_quoted_value(s: &str) -> Option<String> {
    let quote = s.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &s[1..];
    let end = inner.find(quote)?;
    let cleaned = unescape_xml(&inner[..end]).trim().to_owned();
    (!cleaned.is_empty() && !cleaned.chars().any(char::is_control)).then_some(cleaned)
}

/// 扫描二进制 IPTC-IIM Credit（Dataset 2:110，标记 `0x1c 0x02 0x6e` + 2 字节大端长度），
/// 仅命中已知 Google AI 署名文本时返回，避免随机图像字节误匹配。
fn extract_iptc_iim_google_ai_credit(bytes: &[u8]) -> Option<String> {
    const TAG: &[u8; 3] = &[0x1c, 0x02, 0x6e];
    let mut offset = 0usize;
    while let Some(rel) = find_bytes(&bytes[offset..], TAG) {
        let pos = offset + rel;
        offset = pos + TAG.len();
        if pos + 5 > bytes.len() {
            break;
        }
        let len = u16::from_be_bytes([bytes[pos + 3], bytes[pos + 4]]) as usize;
        if len == 0 || len > 256 || pos + 5 + len > bytes.len() {
            continue;
        }
        if let Ok(raw) = std::str::from_utf8(&bytes[pos + 5..pos + 5 + len]) {
            let trimmed = raw.trim();
            if !trimmed.is_empty()
                && !trimmed.chars().any(char::is_control)
                && is_google_ai_credit(trimmed)
            {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

/// XMP / IPTC AI 溯源兜底解析（当图片剥离了 C2PA JUMBF 但保留了 IPTC `DigitalSourceType` 或
/// `photoshop:Credit="Made with Google AI"` / IPTC-IIM Credit 时触发）。
fn parse_xmp_iptc_ai_metadata(bytes: &[u8]) -> Option<AiMetadata> {
    let xmp = extract_xmp_packet_str(bytes);
    let digital_source = xmp
        .as_deref()
        .and_then(|s| extract_xmp_property(s, ":DigitalSourceType"));
    let type_label = digital_source
        .as_deref()
        .and_then(digital_source_type_label);

    let xmp_credit = xmp
        .as_deref()
        .and_then(|s| extract_xmp_property(s, "photoshop:Credit"));
    let iptc_credit = if xmp_credit.is_none() {
        extract_iptc_iim_google_ai_credit(bytes)
    } else {
        None
    };
    let credit = xmp_credit.or(iptc_credit);
    let google_ai = credit.as_deref().is_some_and(is_google_ai_credit);

    if type_label.is_none() && !google_ai {
        return None;
    }

    let creator_tool = xmp
        .as_deref()
        .and_then(|s| extract_xmp_property(s, "xmp:CreatorTool"));
    let create_date = xmp.as_deref().and_then(|s| {
        extract_xmp_property(s, "xmp:CreateDate")
            .or_else(|| extract_xmp_property(s, "photoshop:DateCreated"))
    });

    let mut details = Vec::new();
    let effective_type = type_label.or_else(|| {
        if google_ai {
            let is_edited = credit
                .as_deref()
                .is_some_and(|c| c.to_ascii_lowercase().contains("edited with google ai"));
            Some(if is_edited {
                "AI 增强媒体"
            } else {
                "AI 生成媒体"
            })
        } else {
            None
        }
    });
    if let Some(t) = effective_type {
        details.push((AiFieldKind::Type, t.to_owned()));
    }
    if let Some(ref c) = credit {
        details.push((AiFieldKind::Service, c.clone()));
    } else if let Some(ref tool) = creator_tool {
        details.push((AiFieldKind::Service, tool.clone()));
    }
    if let Some(ref dt) = create_date {
        details.push((AiFieldKind::Time, format_c2pa_timestamp(dt)));
    }

    let source = if google_ai
        || creator_tool.as_deref().is_some_and(|t| {
            let l = t.to_ascii_lowercase();
            l.contains("google") || l.contains("imagen") || l.contains("gemini")
        }) {
        "Google AI"
    } else {
        "XMP / IPTC"
    };

    Some(AiMetadata {
        source: source.to_owned(),
        prompt: None,
        negative_prompt: None,
        params: None,
        details,
    })
}

/// 将 ISO 8601 时间戳（如 `2026-05-07T00:00:00Z`）整理为简洁日期或日期时间。
fn format_c2pa_timestamp(raw: &str) -> String {
    if let Some((date, time_part)) = raw.split_once('T') {
        let time_clean = time_part
            .trim_end_matches('Z')
            .split('+')
            .next()
            .unwrap_or(time_part);
        if time_clean.starts_with("00:00:00") {
            return date.to_owned();
        }
        let hhmm: String = time_clean.chars().take(5).collect();
        if hhmm.chars().count() == 5 {
            return format!("{date} {hhmm}");
        }
        return date.to_owned();
    }
    raw.to_owned()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    find_bytes(haystack, needle).is_some()
}

/// 在限定窗口内查找 CBOR 键名并解码其紧随其后的 UTF-8 文本值（支持短串、`0x78` u8 长度与 `0x79` u16 长度）。
fn cbor_text_after_key(bytes: &[u8], key: &[u8], max_window: usize) -> Option<String> {
    let window = &bytes[..bytes.len().min(max_window)];
    let idx = find_bytes(window, key)?;
    let mut pos = idx + key.len();
    // 可选跳过 CBOR Tag 0（RFC 3339 时间戳 `0xc0`）
    if window.get(pos) == Some(&0xc0) {
        pos += 1;
    }
    let header = *window.get(pos)?;
    if (header >> 5) != 3 {
        return None;
    }
    let additional = header & 0x1f;
    let (str_len, data_start) = match additional {
        0..=23 => (usize::from(additional), pos + 1),
        24 => {
            let len = usize::from(*window.get(pos + 1)?);
            (len, pos + 2)
        }
        25 => {
            let hi = usize::from(*window.get(pos + 1)?);
            let lo = usize::from(*window.get(pos + 2)?);
            ((hi << 8) | lo, pos + 3)
        }
        _ => return None,
    };
    let end = data_start.checked_add(str_len)?;
    let raw = window.get(data_start..end)?;
    let text = std::str::from_utf8(raw).ok()?.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_owned())
}

/// 解析国标 GB 45438-2025 `AIGC` JSON 隐式标识（覆盖豆包 / 即梦 / Seedream / 通义千问 / 混元 / 可灵等）。
fn parse_aigc_json_str(raw: &str) -> Option<AiMetadata> {
    let trimmed = raw.trim();
    if !trimmed.contains("\"ContentProducer\"") && !trimmed.contains("\"contentproducer\"") {
        return None;
    }
    let label = extract_json_string(trimmed, "Label")
        .or_else(|| extract_json_string(trimmed, "label"))
        .or_else(|| {
            // 兼容未加引号的 `"Label": 1` 数值写法
            let lower = trimmed.to_ascii_lowercase();
            let idx = lower.find("\"label\"")?;
            let rest = lower[idx + 7..]
                .trim_start()
                .strip_prefix(':')?
                .trim_start();
            let digit = rest.chars().next()?;
            digit.is_ascii_digit().then(|| digit.to_string())
        });
    let producer = extract_json_string(trimmed, "ContentProducer")
        .or_else(|| extract_json_string(trimmed, "contentproducer"))
        .or_else(|| extract_json_string(trimmed, "content_producer"));
    let propagator = extract_json_string(trimmed, "ContentPropagator")
        .or_else(|| extract_json_string(trimmed, "contentpropagator"))
        .or_else(|| extract_json_string(trimmed, "content_propagator"));

    let mut details = Vec::new();
    let type_label = match label.as_deref() {
        Some("1") => Some("AI 生成媒体"),
        Some("2") => Some("AI 合成媒体"),
        Some("3") => Some("AI 增强媒体"),
        _ => Some("AI 生成媒体"),
    };
    if let Some(t) = type_label {
        details.push((AiFieldKind::Type, t.to_owned()));
    }
    if let Some(p) = producer.as_deref().filter(|s| !s.is_empty()) {
        details.push((AiFieldKind::Service, p.to_owned()));
    } else if let Some(prop) = propagator.as_deref().filter(|s| !s.is_empty()) {
        details.push((AiFieldKind::Service, prop.to_owned()));
    }

    Some(AiMetadata {
        source: "AIGC".to_owned(),
        prompt: None,
        negative_prompt: None,
        params: None,
        details,
    })
}

/// 从原始字节流（JPEG APP / XMP `<TC260:AIGC>` / WebP / PNG 头部）中扫描国标 `AIGC` JSON 对象。
fn parse_aigc_bytes_metadata(bytes: &[u8]) -> Option<AiMetadata> {
    // 1) 优先匹配 XMP `<TC260:AIGC>...</TC260:AIGC>`（或任意命名空间 `:AIGC>`），兼容 `&quot;` 转义
    if let Some(tag_end) = find_bytes(bytes, b":AIGC>").or_else(|| find_bytes(bytes, b":aigc>")) {
        let start = tag_end + 6;
        let tail = &bytes[start..bytes.len().min(start + 4096)];
        if let Some(close) = find_bytes(tail, b"</")
            && let Ok(inner) = std::str::from_utf8(&tail[..close])
        {
            let unescaped = unescape_xml(inner);
            if let Some(ai) = parse_aigc_json_str(&unescaped) {
                return Some(ai);
            }
        }
    }

    // 2) 回退：直接扫描未转义的 JSON（或带 `&quot;` 的 JSON）
    if let Some(idx) = find_bytes(bytes, b"\"ContentProducer\"")
        .or_else(|| find_bytes(bytes, b"\"content_producer\""))
    {
        let start = bytes[..idx].iter().rposition(|&b| b == b'{')?;
        let tail = &bytes[start..bytes.len().min(start + 2048)];
        let end = tail.iter().position(|&b| b == b'}')?;
        let json = std::str::from_utf8(&tail[..=end]).ok()?;
        return parse_aigc_json_str(json);
    }

    if let Some(idx) = find_bytes(bytes, b"&quot;ContentProducer&quot;") {
        let start = bytes[..idx].iter().rposition(|&b| b == b'{')?;
        let tail = &bytes[start..bytes.len().min(start + 4096)];
        let end = tail.iter().position(|&b| b == b'}')?;
        let raw = std::str::from_utf8(&tail[..=end]).ok()?;
        let unescaped = unescape_xml(raw);
        return parse_aigc_json_str(&unescaped);
    }

    None
}

fn interpret_ai_texts(texts: &[(String, String)]) -> Option<AiMetadata> {
    if texts.is_empty() {
        return None;
    }

    // 0. 国标 GB 45438-2025 `AIGC` JSON（PNG `tEXt`/`iTXt` 键名 `AIGC` 或 EXIF/XMP JSON）
    if let Some((_, raw)) = texts.iter().find(|(k, v)| {
        k.eq_ignore_ascii_case("AIGC")
            || v.contains("\"ContentProducer\"")
            || v.contains("\"content_producer\"")
    }) && let Some(ai) = parse_aigc_json_str(raw)
    {
        return Some(ai);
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
            details: Vec::new(),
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
            details: Vec::new(),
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
            details: Vec::new(),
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
            details: Vec::new(),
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
            details: Vec::new(),
        });
    }

    // 7. DreamStudio (`Dream`)
    if let Some((_, raw)) = texts.iter().find(|(k, _)| k.eq_ignore_ascii_case("dream")) {
        return Some(AiMetadata {
            source: "DreamStudio".to_owned(),
            prompt: Some(raw.to_owned()),
            negative_prompt: None,
            params: None,
            details: Vec::new(),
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
                details: Vec::new(),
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
                details: Vec::new(),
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
        details: Vec::new(),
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

fn format_system_time_utc(time: std::time::SystemTime) -> Option<String> {
    let secs = time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    // Howard Hinnant's civil_from_days algorithm (UTC).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    Some(format!(
        "{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02} UTC"
    ))
}

fn metering_mode_label(code: u32) -> Option<&'static str> {
    match code {
        1 => Some("Average"),
        2 => Some("Center-weighted"),
        3 => Some("Spot"),
        4 => Some("Multi-spot"),
        5 => Some("Pattern"),
        6 => Some("Partial"),
        _ => None,
    }
}

fn extract_focal_length(exif: &exif::Exif) -> Option<String> {
    let focal = exif
        .get_field(Tag::FocalLength, In::PRIMARY)
        .and_then(|f| match &f.value {
            exif::Value::Rational(v) if !v.is_empty() && v[0].denom != 0 => {
                Some(v[0].num as f64 / v[0].denom as f64)
            }
            _ => None,
        });
    let eq35 = exif
        .get_field(Tag::FocalLengthIn35mmFilm, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0));
    match (focal, eq35) {
        (Some(mm), Some(e)) if e > 0 => Some(format!("{mm:.1} mm (35mm: {e} mm)")),
        (Some(mm), _) => Some(format!("{mm:.1} mm")),
        (None, Some(e)) if e > 0 => Some(format!("{e} mm (35mm)")),
        _ => None,
    }
}

fn extract_exposure_bias(exif: &exif::Exif) -> Option<String> {
    let field = exif.get_field(Tag::ExposureBiasValue, In::PRIMARY)?;
    match &field.value {
        exif::Value::SRational(v) if !v.is_empty() && v[0].denom != 0 => {
            let ev = v[0].num as f64 / v[0].denom as f64;
            if ev.abs() < 0.005 {
                Some("0 EV".to_owned())
            } else {
                Some(format!("{ev:+.1} EV"))
            }
        }
        _ => None,
    }
}

fn extract_dpi(exif: &exif::Exif) -> Option<String> {
    let read_rat = |tag: Tag| -> Option<f64> {
        exif.get_field(tag, In::PRIMARY)
            .and_then(|f| match &f.value {
                exif::Value::Rational(v) if !v.is_empty() && v[0].denom != 0 => {
                    Some(v[0].num as f64 / v[0].denom as f64)
                }
                _ => None,
            })
    };
    let x = read_rat(Tag::XResolution)?;
    let y = read_rat(Tag::YResolution).unwrap_or(x);
    if !x.is_finite() || !y.is_finite() || x <= 0.0 || y <= 0.0 {
        return None;
    }
    let unit = exif
        .get_field(Tag::ResolutionUnit, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0));
    let (xd, yd) = if unit == Some(3) {
        (x * 2.54, y * 2.54)
    } else {
        (x, y)
    };
    let xr = xd.round() as u32;
    let yr = yd.round() as u32;
    if xr == 0 || yr == 0 || xr > 100_000 || yr > 100_000 {
        return None;
    }
    if xr == yr {
        Some(format!("{xr} dpi"))
    } else {
        Some(format!("{xr} × {yr} dpi"))
    }
}

fn extract_exif_color_info(exif: &exif::Exif) -> Option<String> {
    let bps = exif
        .get_field(Tag::BitsPerSample, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))?;
    let spp = exif
        .get_field(Tag::SamplesPerPixel, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1);
    if !(1..=64).contains(&bps) || !(1..=16).contains(&spp) {
        return None;
    }
    let model = exif
        .get_field(Tag::PhotometricInterpretation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .and_then(|p| match p {
            0 | 1 => Some("Grayscale"),
            2 => Some(if spp >= 4 { "RGBA" } else { "RGB" }),
            3 => Some("Indexed"),
            5 => Some("CMYK"),
            6 => Some("YCbCr"),
            _ => None,
        })
        .unwrap_or(match spp {
            1 => "Grayscale",
            3 => "RGB",
            4 => "RGBA",
            _ => "Color",
        });
    Some(format!(
        "{model} · {bps}-bit ({} bpp)",
        bps.saturating_mul(spp)
    ))
}

fn detect_actual_format(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("PNG");
    }
    if head.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("JPEG");
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some("GIF");
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some("WebP");
    }
    if head.starts_with(b"BM") {
        return Some("BMP");
    }
    if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") {
        return Some("TIFF");
    }
    if head.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("ICO");
    }
    if head.starts_with(b"qoif") {
        return Some("QOI");
    }
    if head.starts_with(&[0xff, 0x0a])
        || head.starts_with(&[
            0x00, 0x00, 0x00, 0x0c, b'J', b'X', b'L', b' ', 0x0d, 0x0a, 0x87, 0x0a,
        ])
    {
        return Some("JXL");
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        let brand = &head[8..12];
        if brand == b"avif" || brand == b"avis" {
            return Some("AVIF");
        }
        if matches!(
            brand,
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
        ) {
            return Some("HEIC");
        }
    }
    if head.len() >= 2 && head[0] == b'P' && matches!(head[1], b'1'..=b'7') {
        return Some("PNM");
    }
    let trim_start = head
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(head.len());
    let sample = &head[trim_start..head.len().min(trim_start + 512)];
    if sample.starts_with(b"<svg")
        || sample.starts_with(b"<?xml") && sample.windows(4).any(|w| w == b"<svg")
    {
        return Some("SVG");
    }
    None
}

fn parse_header_color_info(head: &[u8]) -> Option<String> {
    // PNG IHDR
    if head.len() >= 26 && head.starts_with(b"\x89PNG\r\n\x1a\n") && &head[12..16] == b"IHDR" {
        let bit_depth = head[24];
        let color_type = head[25];
        if !matches!(bit_depth, 1 | 2 | 4 | 8 | 16) {
            return None;
        }
        let (model, channels): (&str, u16) = match color_type {
            0 => ("Grayscale", 1),
            2 => ("RGB", 3),
            3 => ("Indexed", 1),
            4 => ("Grayscale+A", 2),
            6 => ("RGBA", 4),
            _ => return None,
        };
        let bpp = u16::from(bit_depth) * channels;
        return Some(format!("{model} · {bit_depth}-bit ({bpp} bpp)"));
    }

    // JPEG SOF0..SOF15
    if head.starts_with(&[0xff, 0xd8]) {
        let mut i = 2usize;
        while i + 9 < head.len() {
            if head[i] != 0xff {
                i += 1;
                continue;
            }
            while i < head.len() && head[i] == 0xff {
                i += 1;
            }
            if i >= head.len() {
                break;
            }
            let marker = head[i];
            i += 1;
            if matches!(marker, 0xd8 | 0xd9 | 0x01 | 0xd0..=0xd7) {
                continue;
            }
            if i + 2 > head.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([head[i], head[i + 1]]) as usize;
            if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                if i + 8 <= head.len() {
                    let precision = head[i + 2];
                    let components = head[i + 7];
                    if !(1..=32).contains(&precision) || !(1..=16).contains(&components) {
                        return None;
                    }
                    let model = match components {
                        1 => "Grayscale",
                        3 => "YCbCr",
                        4 => "CMYK",
                        _ => "Color",
                    };
                    let bpp = u16::from(precision) * u16::from(components);
                    return Some(format!("{model} · {precision}-bit ({bpp} bpp)"));
                }
                break;
            }
            if seg_len < 2 {
                break;
            }
            i = i.saturating_add(seg_len);
        }
        return None;
    }

    // GIF
    if head.len() >= 11 && (head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a")) {
        let packed = head[10];
        let color_res = ((packed >> 4) & 0x07) + 1;
        return Some(format!("Indexed · {color_res}-bit"));
    }

    // BMP
    if head.len() >= 30 && head.starts_with(b"BM") {
        let bpp = u16::from_le_bytes([head[28], head[29]]);
        if bpp > 0 {
            let model = match bpp {
                1 | 4 | 8 => "Indexed",
                16 | 24 => "RGB",
                32 => "RGBA",
                _ => "Color",
            };
            return Some(format!("{model} · {bpp} bpp"));
        }
    }

    // WebP
    if head.len() >= 21 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        let chunk = &head[12..16];
        if chunk == b"VP8X" {
            let has_alpha = (head[20] & 0x10) != 0;
            return Some(if has_alpha {
                "RGBA · 8-bit (32 bpp)".to_owned()
            } else {
                "RGB · 8-bit (24 bpp)".to_owned()
            });
        }
        if chunk == b"VP8L" && head.len() >= 25 {
            let has_alpha = (head[24] & 0x10) != 0;
            return Some(if has_alpha {
                "RGBA · 8-bit (32 bpp)".to_owned()
            } else {
                "RGB · 8-bit (24 bpp)".to_owned()
            });
        }
        if chunk == b"VP8 " {
            return Some("YCbCr · 8-bit (24 bpp)".to_owned());
        }
    }

    // QOI
    if head.len() >= 14 && head.starts_with(b"qoif") {
        let channels = head[12];
        return Some(match channels {
            3 => "RGB · 8-bit (24 bpp)".to_owned(),
            4 => "RGBA · 8-bit (32 bpp)".to_owned(),
            _ => return None,
        });
    }

    // SVG
    if detect_actual_format(head) == Some("SVG") {
        return Some("Vector (RGBA)".to_owned());
    }

    None
}

fn parse_header_color_space(head: &[u8]) -> Option<String> {
    if head.len() >= 14 && head.starts_with(b"qoif") {
        return match head[13] {
            0 => Some("sRGB".to_owned()),
            1 => Some("Linear".to_owned()),
            _ => None,
        };
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        let limit = head.len().min(65_536);
        let slice = &head[..limit];
        if slice.windows(4).any(|w| w == b"sRGB") {
            return Some("sRGB".to_owned());
        }
        if let Some(name) = sniff_icc_profile_name(slice) {
            return Some(name);
        }
    }
    if head.starts_with(&[0xff, 0xd8]) {
        let limit = head.len().min(65_536);
        let slice = &head[..limit];
        if slice.windows(12).any(|w| w == b"ICC_PROFILE\0")
            && let Some(name) = sniff_icc_profile_name(slice)
        {
            return Some(name);
        }
    }
    None
}

fn sniff_icc_profile_name(bytes: &[u8]) -> Option<String> {
    const KNOWN: &[(&[u8], &str)] = &[
        (b"Display P3", "Display P3"),
        (b"Adobe RGB", "Adobe RGB"),
        (b"ProPhoto RGB", "ProPhoto RGB"),
        (b"Rec. 2020", "Rec. 2020"),
        (b"sRGB IEC61966", "sRGB"),
    ];
    for (needle, label) in KNOWN {
        if bytes.windows(needle.len()).any(|w| w == *needle) {
            return Some((*label).to_owned());
        }
    }
    None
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
    fn png_text_chunk_cap_stops_parsing_cleanly() {
        use flate2::Compression;
        use flate2::write::ZlibEncoder;
        use std::io::Write;

        let text = b"alpine lake\nNegative prompt: blur\nSteps: 20, Sampler: Euler, Seed: 7";
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(text).expect("zlib write");
        let compressed = enc.finish().expect("zlib finish");
        let mut ztxt_payload = b"parameters\0\0".to_vec();
        ztxt_payload.extend_from_slice(&compressed);

        let build = |filler_count: usize, final_type: &[u8; 4], final_data: &[u8]| {
            let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
            for _ in 0..filler_count {
                let filler = b"Note\0filler";
                out.extend_from_slice(&(filler.len() as u32).to_be_bytes());
                out.extend_from_slice(b"tEXt");
                out.extend_from_slice(filler);
                out.extend_from_slice(&0u32.to_be_bytes());
            }
            out.extend_from_slice(&(final_data.len() as u32).to_be_bytes());
            out.extend_from_slice(final_type);
            out.extend_from_slice(final_data);
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(b"IEND");
            out.extend_from_slice(&0u32.to_be_bytes());
            out
        };

        // 第 64 个文本块（索引 63）仍在上限内，应被解析。
        let within_cap = build(MAX_PNG_TEXT_CHUNKS - 1, b"zTXt", &ztxt_payload);
        let ai = parse_png_ai_metadata(&within_cap).expect("parse metadata at chunk cap");
        assert_eq!(ai.prompt.as_deref(), Some("alpine lake"));

        // 超过 64 个文本块后停止解析：第 65 个块即使含有效元数据也被忽略。
        let over_cap = build(MAX_PNG_TEXT_CHUNKS, b"zTXt", &ztxt_payload);
        assert!(parse_png_ai_metadata(&over_cap).is_none());
    }

    #[test]
    fn head_and_tail_xmp_extraction_skips_large_middle() {
        let dir = std::env::temp_dir().join(format!("viewrs-meta-large-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");

        let xmp = |prompt: &str| {
            format!(
                r#"<x:xmpmeta><rdf:Description><dc:description><rdf:Alt><rdf:li xml:lang="x-default">{prompt} --ar 16:9 --v 6.1</rdf:li></rdf:Alt></dc:description></rdf:Description></x:xmpmeta>"#
            )
        };
        let middle = vec![0u8; 4 * 1024 * 1024];

        // 头部含 XMP，中部 4 MiB 无关数据。
        let head_path = dir.join("head.tiff");
        {
            use std::io::Write as _;
            let mut file = File::create(&head_path).expect("create head file");
            file.write_all(xmp("head prompt").as_bytes())
                .expect("write head");
            file.write_all(&middle).expect("write middle");
            file.flush().expect("flush head file");
        }
        let (head, tail) = read_head_tail(&head_path).expect("read head/tail");
        assert_eq!(head.len(), XMP_HEAD_BYTES);
        assert_eq!(tail.expect("large file has tail").len(), XMP_TAIL_BYTES);

        let mut head_meta = ImageMetadata {
            format_label: "TIFF".to_owned(),
            ..ImageMetadata::default()
        };
        head_meta.load_details(&head_path);
        let head_ai = head_meta.ai.expect("XMP in file head");
        assert_eq!(head_ai.source, "Midjourney");
        assert!(
            head_ai
                .prompt
                .as_deref()
                .is_some_and(|p| p.contains("head prompt"))
        );

        // 尾部含 XMP，中部同样为 4 MiB 无关数据。
        let tail_path = dir.join("tail.tiff");
        {
            use std::io::Write as _;
            let mut file = File::create(&tail_path).expect("create tail file");
            file.write_all(&middle).expect("write middle");
            file.write_all(xmp("tail prompt").as_bytes())
                .expect("write tail");
            file.flush().expect("flush tail file");
        }
        let mut tail_meta = ImageMetadata {
            format_label: "TIFF".to_owned(),
            ..ImageMetadata::default()
        };
        tail_meta.load_details(&tail_path);
        let tail_ai = tail_meta.ai.expect("XMP in file tail");
        assert_eq!(tail_ai.source, "Midjourney");
        assert!(
            tail_ai
                .prompt
                .as_deref()
                .is_some_and(|p| p.contains("tail prompt"))
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn provenance_beyond_head_window_is_detected_for_non_png_files() {
        let dir =
            std::env::temp_dir().join(format!("viewrs-meta-provenance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");

        // 溯源记录放在 600 KiB 偏移处，且文件尾部 2 MiB 为无关数据，
        // 确保仅靠 256 KiB 首尾窗口无法命中，必须依赖 4 MiB 前缀扫描。
        let prefix_padding = vec![0u8; 600 * 1024];
        let suffix_padding = vec![0u8; 2 * 1024 * 1024];

        let c2pa_path = dir.join("provenance-c2pa.jpg");
        {
            use std::io::Write as _;
            let mut file = File::create(&c2pa_path).expect("create c2pa file");
            file.write_all(&prefix_padding).expect("write padding");
            let mut payload = Vec::new();
            payload.extend_from_slice(b"jumdc2pa\0");
            payload.extend_from_slice(b"c2pa.actions.v2");
            payload.extend_from_slice(b"factionlc2pa.createddwhen\xc0t2026-05-07T00:00:00Z");
            payload.extend_from_slice(b"msoftwareAgent\xa2dnameigpt-imagegversiongpre-2.0");
            payload.extend_from_slice(
                b"qdigitalSourceTypexFhttp://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia",
            );
            file.write_all(&payload).expect("write c2pa");
            file.write_all(&suffix_padding).expect("write suffix");
            file.flush().expect("flush c2pa file");
        }
        let mut c2pa_meta = ImageMetadata {
            format_label: "JPEG".to_owned(),
            ..ImageMetadata::default()
        };
        c2pa_meta.load_details(&c2pa_path);
        let c2pa_ai = c2pa_meta.ai.expect("C2PA beyond 256 KiB head");
        assert_eq!(c2pa_ai.source, "C2PA");
        assert_eq!(
            c2pa_ai.details,
            vec![
                (AiFieldKind::Model, "gpt-image pre-2.0".to_owned()),
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Time, "2026-05-07".to_owned()),
            ]
        );

        let aigc_path = dir.join("provenance-aigc.jpg");
        let raw = r#"{"Label":"1","ContentProducer":"ByteDance Doubao"}"#;
        {
            use std::io::Write as _;
            let mut file = File::create(&aigc_path).expect("create aigc file");
            file.write_all(&prefix_padding).expect("write padding");
            file.write_all(raw.as_bytes()).expect("write aigc");
            file.write_all(&suffix_padding).expect("write suffix");
            file.flush().expect("flush aigc file");
        }
        let mut aigc_meta = ImageMetadata {
            format_label: "JPEG".to_owned(),
            ..ImageMetadata::default()
        };
        aigc_meta.load_details(&aigc_path);
        let aigc_ai = aigc_meta.ai.expect("AIGC beyond 256 KiB head");
        assert_eq!(aigc_ai.source, "AIGC");
        assert_eq!(
            aigc_ai.details,
            vec![
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Service, "ByteDance Doubao".to_owned()),
            ]
        );

        let _ = fs::remove_dir_all(&dir);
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

    #[test]
    fn parses_c2pa_jumbf_provenance_across_formats() {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"jumdc2pa\0");
        payload.extend_from_slice(b"c2pa.actions.v2");
        payload.extend_from_slice(b"factionlc2pa.createddwhen\xc0t2026-05-07T00:00:00Z");
        payload.extend_from_slice(b"msoftwareAgent\xa2dnameigpt-imagegversiongpre-2.0");
        payload.extend_from_slice(
            b"qdigitalSourceTypexFhttp://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia",
        );
        payload.extend_from_slice(b"tclaim_generator_info\xa1dnamex\x18OpenAI Media Service API");

        let ai = parse_c2pa_ai_metadata(&payload).expect("parse C2PA provenance");
        assert_eq!(ai.source, "C2PA");
        assert!(ai.prompt.is_none());
        assert!(ai.params.is_none());
        assert_eq!(
            ai.details,
            vec![
                (AiFieldKind::Model, "gpt-image pre-2.0".to_owned()),
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Service, "OpenAI Media Service API".to_owned()),
                (AiFieldKind::Time, "2026-05-07".to_owned()),
            ]
        );
    }

    #[test]
    fn parses_google_gemini_c2pa_description() {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"jumdc2pa\0");
        payload.extend_from_slice(
            b"tclaim_generator_info\xa1dnamex\"Google C2PA Core Generator Library",
        );
        payload.extend_from_slice(
            b"factionlc2pa.createdkdescriptionx Created by Google Generative AI.",
        );
        payload.extend_from_slice(
            b"qdigitalSourceTypexFhttp://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia",
        );

        let ai = parse_c2pa_ai_metadata(&payload).expect("parse Gemini C2PA");
        assert_eq!(ai.source, "C2PA");
        assert_eq!(
            ai.details,
            vec![
                (
                    AiFieldKind::Model,
                    "Created by Google Generative AI.".to_owned()
                ),
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (
                    AiFieldKind::Service,
                    "Google C2PA Core Generator Library".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn parses_gb45438_aigc_json_metadata() {
        let raw = r#"{"Label":"1","ContentProducer":"ByteDance Doubao","ProduceID":"abc123","ContentPropagator":"ByteDance","PropagateID":"xyz789"}"#;
        let ai = parse_aigc_bytes_metadata(raw.as_bytes()).expect("parse AIGC JSON");
        assert_eq!(ai.source, "AIGC");
        assert_eq!(
            ai.details,
            vec![
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Service, "ByteDance Doubao".to_owned()),
            ]
        );

        let xmp = br#"<rdf:Description xmlns:TC260="http://www.tc260.org.cn/ns/AIGC/1.0/"><TC260:AIGC>{&quot;Label&quot;:&quot;1&quot;,&quot;ContentProducer&quot;:&quot;doubao&quot;,&quot;ProduceID&quot;:&quot;6d3c14c3&quot;}</TC260:AIGC></rdf:Description>"#;
        let ai2 = parse_aigc_bytes_metadata(xmp).expect("parse XML-escaped TC260:AIGC");
        assert_eq!(ai2.source, "AIGC");
        assert_eq!(
            ai2.details,
            vec![
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Service, "doubao".to_owned()),
            ]
        );
    }

    #[test]
    fn parses_xmp_and_iptc_ai_metadata_fallback() {
        // 1) Google AI XMP 属性写法（C2PA 被剥离，仅剩 XMP）
        let google_xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
            <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
                <rdf:Description
                    xmlns:iptcExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/"
                    xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/"
                    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
                    iptcExt:DigitalSourceType="http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia"
                    photoshop:Credit="Made with Google AI"
                    xmp:CreateDate="2026-05-07T08:30:00Z"/>
            </rdf:RDF>
        </x:xmpmeta>"#;
        let ai = parse_xmp_iptc_ai_metadata(google_xmp).expect("parse Google AI XMP");
        assert_eq!(ai.source, "Google AI");
        assert_eq!(
            ai.details,
            vec![
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Service, "Made with Google AI".to_owned()),
                (AiFieldKind::Time, "2026-05-07 08:30".to_owned()),
            ]
        );

        // 2) 通用 IPTC DigitalSourceType `rdf:resource` 写法
        let firefly_xmp = br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
                <Iptc4xmpExt:DigitalSourceType rdf:resource="http://cv.iptc.org/newscodes/digitalsourcetype/compositeWithTrainedAlgorithmicMedia"/>
                <xmp:CreatorTool>Adobe Firefly</xmp:CreatorTool>
            </rdf:Description>
        </rdf:RDF>"#;
        let ai2 = parse_xmp_iptc_ai_metadata(firefly_xmp).expect("parse IPTC rdf:resource XMP");
        assert_eq!(ai2.source, "XMP / IPTC");
        assert_eq!(
            ai2.details,
            vec![
                (AiFieldKind::Type, "AI 合成媒体".to_owned()),
                (AiFieldKind::Service, "Adobe Firefly".to_owned()),
            ]
        );

        // 3) 二进制 IPTC-IIM 2:110 Credit（无 XMP、无 C2PA）
        let credit = b"Made with Google AI";
        let mut iptc_blob = vec![0x00, 0x1c, 0x02, 0x6e];
        iptc_blob.extend_from_slice(&(credit.len() as u16).to_be_bytes());
        iptc_blob.extend_from_slice(credit);
        let ai3 = parse_xmp_iptc_ai_metadata(&iptc_blob).expect("parse IPTC-IIM Credit");
        assert_eq!(ai3.source, "Google AI");
        assert_eq!(
            ai3.details,
            vec![
                (AiFieldKind::Type, "AI 生成媒体".to_owned()),
                (AiFieldKind::Service, "Made with Google AI".to_owned()),
            ]
        );

        // 4) 普通相机照片的 IPTC digitalCapture 不应误报为 AI
        let camera_xmp = br#"<x:xmpmeta><rdf:RDF><rdf:Description
            iptcExt:DigitalSourceType="http://cv.iptc.org/newscodes/digitalsourcetype/digitalCapture"
            photoshop:Credit="Reuters"
            xmp:CreatorTool="Adobe Lightroom"/></rdf:RDF></x:xmpmeta>"#;
        assert!(parse_xmp_iptc_ai_metadata(camera_xmp).is_none());
    }

    #[test]
    fn detects_actual_format_and_header_color_info() {
        // Minimal PNG IHDR: 16x16, 8-bit, RGBA (color_type=6)
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&16u32.to_be_bytes());
        png.extend_from_slice(&16u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(detect_actual_format(&png), Some("PNG"));
        assert_eq!(
            parse_header_color_info(&png).as_deref(),
            Some("RGBA · 8-bit (32 bpp)")
        );

        // Minimal JPEG SOF0: 8-bit, 3 components (YCbCr)
        let jpg = [
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 8, 0x00, 0x10, 0x00, 0x10, 3,
        ];
        assert_eq!(detect_actual_format(&jpg), Some("JPEG"));
        assert_eq!(
            parse_header_color_info(&jpg).as_deref(),
            Some("YCbCr · 8-bit (24 bpp)")
        );

        // QOI header: RGBA, sRGB
        let mut qoi = Vec::new();
        qoi.extend_from_slice(b"qoif");
        qoi.extend_from_slice(&10u32.to_be_bytes());
        qoi.extend_from_slice(&10u32.to_be_bytes());
        qoi.push(4);
        qoi.push(0);
        assert_eq!(detect_actual_format(&qoi), Some("QOI"));
        assert_eq!(
            parse_header_color_info(&qoi).as_deref(),
            Some("RGBA · 8-bit (32 bpp)")
        );
        assert_eq!(parse_header_color_space(&qoi).as_deref(), Some("sRGB"));

        // SVG & JXL
        assert_eq!(
            detect_actual_format(br#"<svg xmlns="http://www.w3.org/2000/svg">"#),
            Some("SVG")
        );
        assert_eq!(detect_actual_format(&[0xff, 0x0a, 0x00, 0x00]), Some("JXL"));
        assert!(format_system_time_utc(std::time::UNIX_EPOCH).is_some());
    }

    #[test]
    fn format_c2pa_timestamp_handles_multibyte_utf8_and_open_map_url_guards() {
        assert_eq!(format_c2pa_timestamp("2026-05-07T00:00:00Z"), "2026-05-07");
        assert_eq!(
            format_c2pa_timestamp("2026-05-07T14:28:39+08:00"),
            "2026-05-07 14:28"
        );
        // 含非 ASCII 多字节字符（原 `&time_clean[..5]` 会触发字符边界 panic）
        assert_eq!(format_c2pa_timestamp("2026-05-07T你好"), "2026-05-07");
        assert_eq!(
            format_c2pa_timestamp("2026-05-07T你好世界啊测试"),
            "2026-05-07 你好世界啊"
        );

        assert!(open_map_url("http://example.com").is_err());
        assert!(open_map_url("https://example.com/a b").is_err());
        assert!(open_map_url("https://example.com/\nfoo").is_err());
    }
}
