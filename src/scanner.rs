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

/// 判断扩展名字符串（不含前导点）是否为受支持的图片格式（零堆分配）。
#[inline]
fn is_supported_ext_str(ext: &str) -> bool {
    if BASE_EXTENSIONS.iter().any(|&e| ext.eq_ignore_ascii_case(e)) {
        return true;
    }
    #[cfg(feature = "svg")]
    if ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz") {
        return true;
    }
    #[cfg(feature = "jxl")]
    if ext.eq_ignore_ascii_case("jxl") {
        return true;
    }
    #[cfg(feature = "avif")]
    if ext.eq_ignore_ascii_case("avif") {
        return true;
    }
    #[cfg(feature = "heic")]
    if ext.eq_ignore_ascii_case("heic") || ext.eq_ignore_ascii_case("heif") {
        return true;
    }
    false
}

/// 判断文件路径是否具有当前构建配置所支持的图片扩展名。
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    is_supported_ext_str(ext)
}

/// 直接基于目录项文件名判断是否具有受支持的图片扩展名（避免为非图片文件构造 `PathBuf`）。
#[inline]
fn has_supported_image_name(file_name: &std::ffi::OsStr) -> bool {
    let Some(name) = file_name.to_str() else {
        return Path::new(file_name)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(is_supported_ext_str);
    };
    let Some(dot) = name.rfind('.') else {
        return false;
    };
    is_supported_ext_str(&name[dot + 1..])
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
    #[cfg(feature = "heic")]
    {
        exts.push("heic");
        exts.push("heif");
    }
    exts
}

/// 扫描 `target_path` 所在目录（或其自身，若为目录）中的全部受支持图片，
/// 并按自然序返回列表与 `target_path` 对应的索引。
///
/// 针对数万文件超大目录做了关键热路径优化：
/// 1. 先按文件名后缀过滤（零堆分配、不构造非图片 `PathBuf`）；
/// 2. 直接读取 `DirEntry::file_type()`（Windows `FindNextFileW` 已附带属性），避免数万次额外磁盘 `stat`；
/// 3. 同目录定位目标索引优先按文件名直接比对，避免数万次 `fs::canonicalize` 内核调用；
/// 4. 零堆分配自然序切片比对 + `sort_unstable_by`。
pub fn scan_directory(target_path: &Path) -> io::Result<(Vec<PathBuf>, usize)> {
    let target_is_dir = target_path.is_dir();
    let dir = if target_is_dir {
        target_path
    } else {
        target_path.parent().unwrap_or_else(|| Path::new("."))
    };

    let mut entries: Vec<PathBuf> = Vec::new();
    for entry_result in fs::read_dir(dir)? {
        let Ok(entry) = entry_result else {
            continue;
        };
        if !has_supported_image_name(&entry.file_name()) {
            continue;
        }
        let is_file = match entry.file_type() {
            Ok(ft) if ft.is_file() => true,
            Ok(ft) if ft.is_symlink() => entry.path().is_file(),
            _ => false,
        };
        if is_file {
            entries.push(entry.path());
        }
    }

    entries.sort_unstable_by(|a, b| {
        let name_a = a.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        let name_b = b.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        natural_cmp(name_a, name_b)
    });

    if entries.is_empty() && !target_is_dir && target_path.is_file() {
        return Ok((vec![target_path.to_path_buf()], 0));
    }

    if target_is_dir {
        return Ok((entries, 0));
    }

    let index = find_target_index(&entries, target_path).unwrap_or(0);
    Ok((entries, index))
}

/// 在同目录扫描结果中零系统调用定位目标文件索引（仅在极少数符号链接场景回退 `canonicalize`）。
fn find_target_index(entries: &[PathBuf], target_path: &Path) -> Option<usize> {
    if let Some(target_name) = target_path.file_name() {
        if let Some(idx) = entries
            .iter()
            .position(|p| p.file_name() == Some(target_name))
        {
            return Some(idx);
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        if let Some(target_str) = target_name.to_str()
            && let Some(idx) = entries.iter().position(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(target_str))
            })
        {
            return Some(idx);
        }
    }

    if let Some(idx) = entries.iter().position(|p| p == target_path) {
        return Some(idx);
    }
    let target_canonical = fs::canonicalize(target_path).ok()?;
    entries
        .iter()
        .position(|p| fs::canonicalize(p).is_ok_and(|c| c == target_canonical))
}

/// 对两个字符串进行大小写不敏感的零堆分配自然序比较（如 `page2` < `page10`）。
#[must_use]
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let lb = left.as_bytes();
    let rb = right.as_bytes();
    let mut i = 0;
    let mut j = 0;

    while i < lb.len() && j < rb.len() {
        let a = lb[i];
        let b = rb[j];
        if a.is_ascii_digit() && b.is_ascii_digit() {
            let start_a = i;
            while i < lb.len() && lb[i].is_ascii_digit() {
                i += 1;
            }
            let start_b = j;
            while j < rb.len() && rb[j].is_ascii_digit() {
                j += 1;
            }
            let num_a = &lb[start_a..i];
            let num_b = &rb[start_b..j];
            let trim_a = trim_leading_ascii_zeros(num_a);
            let trim_b = trim_leading_ascii_zeros(num_b);

            let cmp = trim_a
                .len()
                .cmp(&trim_b.len())
                .then_with(|| trim_a.cmp(trim_b))
                .then_with(|| num_a.len().cmp(&num_b.len()));
            if cmp != Ordering::Equal {
                return cmp;
            }
            continue;
        }

        if a.is_ascii() && b.is_ascii() {
            let cmp = a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase());
            if cmp != Ordering::Equal {
                return cmp;
            }
            i += 1;
            j += 1;
            continue;
        }

        // 非 ASCII UTF-8 字符按 Unicode 标量值比较
        let Some(ca) = left[i..].chars().next() else {
            break;
        };
        let Some(cb) = right[j..].chars().next() else {
            break;
        };
        let cmp = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
        if cmp != Ordering::Equal {
            return cmp;
        }
        i += ca.len_utf8();
        j += cb.len_utf8();
    }

    (lb.len() - i).cmp(&(rb.len() - j))
}

#[inline]
fn trim_leading_ascii_zeros(digits: &[u8]) -> &[u8] {
    let first_non_zero = digits
        .iter()
        .position(|&b| b != b'0')
        .unwrap_or(digits.len());
    &digits[first_non_zero..]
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

    #[test]
    fn natural_cmp_handles_unicode_and_large_numbers_without_alloc() {
        let mut names = vec!["图10.png", "图2.png", "图1.png", "图100.png"];
        names.sort_unstable_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, vec!["图1.png", "图2.png", "图10.png", "图100.png"]);
    }

    #[test]
    fn scan_directory_locates_target_by_filename_fast() {
        let dir = std::env::temp_dir().join(format!("viewrs-scan-fast-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(dir.join("a1.png"), b"").expect("write a1");
        fs::write(dir.join("a10.png"), b"").expect("write a10");
        fs::write(dir.join("a2.png"), b"").expect("write a2");
        fs::write(dir.join("readme.txt"), b"").expect("write txt");

        let (files, idx) = scan_directory(&dir.join("a10.png")).expect("scan dir");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(files.len(), 3);
        assert_eq!(idx, 2);
    }
}
