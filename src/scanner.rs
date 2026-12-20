//! 目录扫描与自然序排序模块。
//!
//! 扫描指定图片所在目录中的全部受支持图片，并按人类直觉的自然顺序排序
//! （例如 `img2.png` 排在 `img10.png` 之前）。

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 默认启用的光栅图片扩展名（小写，不含前导点）。
const BASE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "ico", "qoi", "pnm", "ppm", "pgm",
    "pbm", "tga",
];

/// 判断文件路径是否具有当前构建配置所支持的图片扩展名。
#[must_use]
#[cfg_attr(
    not(any(feature = "svg", feature = "jxl", feature = "avif")),
    allow(clippy::needless_bool)
)]
pub fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    if BASE_EXTENSIONS.contains(&lower.as_str()) {
        return true;
    }
    #[cfg(feature = "svg")]
    if lower == "svg" || lower == "svgz" {
        return true;
    }
    #[cfg(feature = "jxl")]
    if lower == "jxl" {
        return true;
    }
    #[cfg(feature = "avif")]
    if lower == "avif" {
        return true;
    }
    false
}

/// 返回用于系统文件选择框的受支持扩展名切片。
#[must_use]
#[allow(unused_mut)]
pub fn supported_extensions() -> Vec<&'static str> {
    let mut exts: Vec<&'static str> = BASE_EXTENSIONS.to_vec();
    #[cfg(feature = "svg")]
    {
        exts.push("svg");
        exts.push("svgz");
    }
    #[cfg(feature = "jxl")]
    {
        exts.push("jxl");
    }
    #[cfg(feature = "avif")]
    {
        exts.push("avif");
    }
    exts
}

/// 扫描 `target_path` 所在目录（或其自身，若为目录）中的全部受支持图片，
/// 并按自然序返回列表与 `target_path` 对应的索引。
pub fn scan_directory(target_path: &Path) -> io::Result<(Vec<PathBuf>, usize)> {
    let dir = if target_path.is_dir() {
        target_path
    } else {
        target_path.parent().unwrap_or_else(|| Path::new("."))
    };

    let mut entries: Vec<PathBuf> = Vec::new();
    for entry_result in fs::read_dir(dir)? {
        let Ok(entry) = entry_result else {
            continue;
        };
        let path = entry.path();
        if path.is_file() && is_supported_image(&path) {
            entries.push(path);
        }
    }

    entries.sort_by(|a, b| {
        let name_a = a.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        let name_b = b.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        natural_cmp(name_a, name_b)
    });

    if entries.is_empty() && target_path.is_file() {
        return Ok((vec![target_path.to_path_buf()], 0));
    }

    let target_canonical = fs::canonicalize(target_path).ok();
    let index = entries
        .iter()
        .position(|p| {
            if p == target_path {
                return true;
            }
            if let (Some(target), Ok(candidate)) = (&target_canonical, fs::canonicalize(p)) {
                return target == &candidate;
            }
            false
        })
        .unwrap_or(0);

    Ok((entries, index))
}

/// 对两个字符串进行大小写不敏感的自然序比较（如 `page2` < `page10`）。
#[must_use]
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let mut a = left.chars().peekable();
    let mut b = right.chars().peekable();

    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let num_a = take_digits(&mut a);
                let num_b = take_digits(&mut b);
                let trimmed_a = num_a.trim_start_matches('0');
                let trimmed_b = num_b.trim_start_matches('0');

                let cmp = trimmed_a
                    .len()
                    .cmp(&trimmed_b.len())
                    .then_with(|| trimmed_a.cmp(trimmed_b))
                    .then_with(|| num_a.len().cmp(&num_b.len()));
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
            (Some(ca), Some(cb)) => {
                let cmp = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
                if cmp != Ordering::Equal {
                    return cmp;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn take_digits(iter: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(&ch) = iter.peek() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            iter.next();
        } else {
            break;
        }
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_sorts_numbers_numerically() {
        let mut names = vec![
            "img10.png",
            "img2.png",
            "img1.png",
            "img002.png",
            "IMG20.jpg",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            vec![
                "img1.png",
                "img2.png",
                "img002.png",
                "img10.png",
                "IMG20.jpg"
            ]
        );
    }

    #[test]
    fn recognizes_base_image_extensions() {
        assert!(is_supported_image(Path::new("photo.JPEG")));
        assert!(is_supported_image(Path::new("icon.webp")));
        assert!(!is_supported_image(Path::new("notes.txt")));
        assert!(!is_supported_image(Path::new("no_extension")));
    }
}
