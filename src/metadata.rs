//! 图片文件属性与基础 EXIF 元数据提取模块。

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use exif::{Exif, In, Reader, Tag};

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
        }

        meta
    }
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
