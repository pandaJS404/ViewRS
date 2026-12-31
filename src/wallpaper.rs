//! 跨平台设置桌面壁纸与锁屏壁纸（零 `unsafe`、零 shell 字符串拼接、零新增依赖）。
//!
//! - **Windows**：
//!   - 桌面壁纸：通过隐藏 PowerShell 调用 `SystemParametersInfoW(SPI_SETDESKWALLPAPER)`（路径经环境变量传递）。
//!   - 锁屏壁纸：通过 WinRT `Windows.System.UserProfile.LockScreen::SetImageFileAsync` 设置。
//!   - 非原生壁纸格式（如 `jxl` / `svg` / `webp` / `avif` / RAW）会自动转码为持久化 PNG 后再设置。
//! - **macOS**：
//!   - 桌面壁纸：通过 `osascript`（`on run argv` 参数传递）调用 Finder 设置桌面图片。
//!   - 锁屏壁纸：返回明确提示（macOS 仅允许在系统设置中更改锁屏壁纸）。
//! - **Linux**：
//!   - 桌面壁纸：依次适配 GNOME / Unity / Cinnamon（`gsettings`）、KDE Plasma（`plasma-apply-wallpaperimage`）与 `feh`。
//!   - 锁屏壁纸：适配 GNOME（`gsettings org.gnome.desktop.screensaver`），其余环境返回明确提示。

use std::fs;
use std::path::{Path, PathBuf};

use crate::decoder;
use crate::settings;

/// 壁纸应用目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallpaperTarget {
    /// 桌面壁纸。
    Desktop,
    /// 锁屏壁纸。
    LockScreen,
}

/// 壁纸设置失败原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WallpaperError {
    /// 当前操作系统或桌面环境不支持该操作（如 macOS 锁屏壁纸）。
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Unsupported,
    /// 其他执行错误描述。
    Message(String),
}

/// 返回持久化壁纸转码缓存目录（与 `settings.ini` 同目录）。
#[must_use]
fn wallpaper_cache_dir() -> Option<PathBuf> {
    settings::settings_file_path().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// 判断给定路径扩展名是否被目标平台壁纸 API 原生支持（无需转码为 PNG）。
#[must_use]
fn is_native_wallpaper_format(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if cfg!(target_os = "windows") {
        matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp")
    } else if cfg!(target_os = "macos") {
        matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff" | "gif"
        )
    } else {
        matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp")
    }
}

/// 剥离 Windows 扩展长度前缀 `\\?\`，避免部分系统壁纸接口无法识别。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn clean_windows_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
}

/// 将任意受支持图片转换为目标平台可持久引用的壁纸文件路径（原生格式零拷贝直用）。
fn prepare_wallpaper_file(path: &Path, target: WallpaperTarget) -> Result<PathBuf, WallpaperError> {
    if !path.is_file() {
        return Err(WallpaperError::Message("图片文件不存在".to_owned()));
    }
    if is_native_wallpaper_format(path) {
        return Ok(path.to_path_buf());
    }
    let dir = wallpaper_cache_dir()
        .ok_or_else(|| WallpaperError::Message("无法定位用户配置目录".to_owned()))?;
    fs::create_dir_all(&dir).map_err(|e| WallpaperError::Message(e.to_string()))?;

    let filename = match target {
        WallpaperTarget::Desktop => "wallpaper_desktop.png",
        WallpaperTarget::LockScreen => "wallpaper_lockscreen.png",
    };
    let dest = dir.join(filename);
    let tmp = dir.join(format!(".{filename}.{}.tmp", std::process::id()));

    let decoded = decoder::decode_file_full(path)
        .map_err(|e| WallpaperError::Message(format!("解码图片失败：{e}")))?;
    let rgba = decoded.to_rgba_image();
    rgba.save_with_format(&tmp, image::ImageFormat::Png)
        .map_err(|e| {
            let _ = fs::remove_file(&tmp);
            WallpaperError::Message(format!("转码 PNG 失败：{e}"))
        })?;
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(WallpaperError::Message(format!("写入壁纸缓存失败：{err}")));
    }
    Ok(dest)
}

/// 将指定图片设为桌面壁纸或锁屏壁纸（建议在后台线程调用）。
pub fn set_wallpaper(path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
    let resolved = prepare_wallpaper_file(path, target)?;

    #[cfg(target_os = "windows")]
    {
        set_wallpaper_windows(&resolved, target)
    }
    #[cfg(target_os = "macos")]
    {
        set_wallpaper_macos(&resolved, target)
    }
    #[cfg(target_os = "linux")]
    {
        set_wallpaper_linux(&resolved, target)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = resolved;
        Err(WallpaperError::Unsupported)
    }
}

#[cfg(target_os = "windows")]
fn set_wallpaper_windows(path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let clean = clean_windows_path(path);

    let script = match target {
        WallpaperTarget::Desktop => {
            r#"
$ErrorActionPreference = 'Stop'
Add-Type -Namespace ViewRsWallpaper -Name NativeApi -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode, SetLastError = true)] public static extern bool SystemParametersInfoW(int uAction, int uParam, string lpvParam, int fuWinIni);'
$ok = [ViewRsWallpaper.NativeApi]::SystemParametersInfoW(0x0014, 0, $env:VIEWRS_WALLPAPER_PATH, 0x03)
if (-not $ok) { throw 'SystemParametersInfoW returned false' }
"#
        }
        WallpaperTarget::LockScreen => {
            r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$null = [Windows.System.UserProfile.LockScreen, Windows.System.UserProfile, ContentType = WindowsRuntime]
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
  $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
})[0]
$asTaskAction = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
  $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction'
})[0]
$opFile = [Windows.Storage.StorageFile]::GetFileFromPathAsync($env:VIEWRS_WALLPAPER_PATH)
$taskFile = $asTaskGeneric.MakeGenericMethod([Windows.Storage.StorageFile]).Invoke($null, @($opFile))
$taskFile.Wait()
$file = $taskFile.Result
$opSet = [Windows.System.UserProfile.LockScreen]::SetImageFileAsync($file)
$taskSet = $asTaskAction.Invoke($null, @($opSet))
$taskSet.Wait()
"#
        }
    };

    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .env("VIEWRS_WALLPAPER_PATH", clean)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| WallpaperError::Message(e.to_string()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("system error");
        return Err(WallpaperError::Message(first.to_owned()));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn set_wallpaper_macos(path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
    use std::process::Command;

    if target == WallpaperTarget::LockScreen {
        return Err(WallpaperError::Unsupported);
    }
    let path_str = path
        .to_str()
        .ok_or_else(|| WallpaperError::Message("Invalid UTF-8 path".to_owned()))?;
    let output = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Finder\" to set desktop picture to (POSIX file (item 1 of argv) as alias)",
            "-e",
            "end run",
            "--",
            path_str,
        ])
        .output()
        .map_err(|e| WallpaperError::Message(e.to_string()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("osascript error");
        return Err(WallpaperError::Message(first.to_owned()));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn path_to_file_uri(path: &Path) -> Result<String, WallpaperError> {
    let raw = path
        .to_str()
        .ok_or_else(|| WallpaperError::Message("Invalid UTF-8 path".to_owned()))?;
    let mut uri = String::from("file://");
    for byte in raw.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                uri.push(*byte as char);
            }
            b => {
                uri.push('%');
                uri.push_str(&format!("{b:02X}"));
            }
        }
    }
    Ok(uri)
}

#[cfg(target_os = "linux")]
fn set_wallpaper_linux(path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
    use std::process::Command;

    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let uri = path_to_file_uri(path)?;

    match target {
        WallpaperTarget::LockScreen => {
            if desktop.contains("gnome") || desktop.contains("unity") || desktop.contains("ubuntu")
            {
                let status = Command::new("gsettings")
                    .args(["set", "org.gnome.desktop.screensaver", "picture-uri", &uri])
                    .status()
                    .map_err(|e| WallpaperError::Message(e.to_string()))?;
                if status.success() {
                    return Ok(());
                }
                return Err(WallpaperError::Message("gsettings failed".to_owned()));
            }
            Err(WallpaperError::Unsupported)
        }
        WallpaperTarget::Desktop => {
            if desktop.contains("kde")
                && Command::new("plasma-apply-wallpaperimage")
                    .arg(path)
                    .status()
                    .is_ok_and(|s| s.success())
            {
                return Ok(());
            }
            if (desktop.contains("gnome")
                || desktop.contains("unity")
                || desktop.contains("ubuntu")
                || desktop.contains("cinnamon"))
                && Command::new("gsettings")
                    .args(["set", "org.gnome.desktop.background", "picture-uri", &uri])
                    .status()
                    .is_ok_and(|s| s.success())
            {
                let _ = Command::new("gsettings")
                    .args([
                        "set",
                        "org.gnome.desktop.background",
                        "picture-uri-dark",
                        &uri,
                    ])
                    .status();
                return Ok(());
            }
            if Command::new("feh")
                .args(["--bg-fill"])
                .arg(path)
                .status()
                .is_ok_and(|s| s.success())
            {
                return Ok(());
            }
            Err(WallpaperError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_wallpaper_format_matches_platform_expectations() {
        assert!(is_native_wallpaper_format(Path::new("photo.jpg")));
        assert!(is_native_wallpaper_format(Path::new("photo.PNG")));
        assert!(!is_native_wallpaper_format(Path::new("vector.svg")));
        assert!(!is_native_wallpaper_format(Path::new("nextgen.jxl")));
        assert!(!is_native_wallpaper_format(Path::new("camera.cr3")));
    }

    #[test]
    fn clean_windows_path_strips_extended_prefix() {
        assert_eq!(
            clean_windows_path(Path::new(r"\\?\D:\Pictures\wall.jpg")),
            r"D:\Pictures\wall.jpg"
        );
        assert_eq!(
            clean_windows_path(Path::new(r"D:\Pictures\wall.jpg")),
            r"D:\Pictures\wall.jpg"
        );
    }
}
