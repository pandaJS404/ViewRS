//! 跨平台原生图片打印模块（零 `unsafe`，防命令注入）。
//!
//! 所有外部命令均通过 `std::process::Command::new(program).arg(...)` 传递参数，
//! 严禁拼接 shell 字符串。若用户对图片执行了旋转，或原文件格式并非系统原生可打印格式，
//! 会先将当前可见像素编码为系统临时目录中的 PNG 文件，确保「所见即所得」。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use thiserror::Error;

use crate::decoder::DecodedImage;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Windows 原生「打印图片」向导脚本（通过 `$env:VIEWRS_PRINT_PATH` 传参，零字符串拼接）。
///
/// 不依赖图片扩展名的 `shell\print\command` 注册表项（Windows 11 默认关联为 UWP 照片时，
/// `Start-Process -Verb Print` 会返回退出码 0 却不弹出任何对话框）。
const WINDOWS_WIA_PRINT_SCRIPT: &str = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $v = New-Object -ComObject WIA.Vector; $v.Add($env:VIEWRS_PRINT_PATH); $d = New-Object -ComObject WIA.CommonDialog; $null = $d.ShowPhotoPrintingWizard($v)";

static TEMP_PRINT_SEQ: AtomicU64 = AtomicU64::new(0);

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

/// 判断文件扩展名是否通常可被系统打印服务直接识别。
pub fn is_natively_printable_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tif" | "tiff"
    )
}

/// 准备实际传递给系统打印命令的文件路径。
///
/// 未旋转（`rotation_turns % 4 == 0`）且原格式系统原生支持时直接返回原路径；
/// 否则将当前可见的 RGBA 像素保存为临时 PNG 文件再打印，保证旋转角度所见即所得。
pub fn prepare_print_path(
    source_path: &Path,
    image: &DecodedImage,
    rotation_turns: u8,
) -> Result<(PathBuf, bool), PrintError> {
    if rotation_turns.is_multiple_of(4) && is_natively_printable_extension(source_path) {
        return Ok((source_path.to_path_buf(), false));
    }

    let temp_path = make_temp_print_path();
    image
        .rgba
        .save(&temp_path)
        .map_err(|err| PrintError::TempFileWrite(err.to_string()))?;
    Ok((temp_path, true))
}

/// 构造 Windows 原生「打印图片」向导命令（通过环境变量传递路径，杜绝单引号或特殊字符注入）。
#[allow(dead_code)]
pub fn build_windows_print_command(path: &Path) -> Command {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-STA",
        "-WindowStyle",
        "Hidden",
        "-Command",
        WINDOWS_WIA_PRINT_SCRIPT,
    ])
    .env("VIEWRS_PRINT_PATH", path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// 构造 Windows 画图兜底打印命令（当目标扩展名未注册 Print 动词时回退）。
#[allow(dead_code)]
pub fn build_windows_mspaint_print_command(path: &Path) -> Command {
    let mut cmd = Command::new("mspaint.exe");
    cmd.arg("/p").arg(path);
    cmd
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

/// 构造 macOS「预览」兜底命令，便于在无默认打印机时由用户在系统界面完成打印。
#[allow(dead_code)]
pub fn build_macos_preview_command(path: &Path) -> Command {
    let mut cmd = Command::new("open");
    cmd.args(["-a", "Preview"]).arg(path);
    cmd
}

/// 将指定图片发送到系统打印服务或原生打印向导（阻塞调用，应在后台线程执行）。
///
/// 返回面向用户的简体中文状态文案。
pub fn print_image(
    source_path: &Path,
    image: &DecodedImage,
    rotation_turns: u8,
) -> Result<String, PrintError> {
    let (target_path, _is_temp) = prepare_print_path(source_path, image, rotation_turns)?;
    dispatch_to_system_print(&target_path)
}

#[cfg(target_os = "windows")]
fn dispatch_to_system_print(path: &Path) -> Result<String, PrintError> {
    use std::process::Stdio;
    let mut cmd = build_windows_print_command(path);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let ps_err = match cmd.spawn() {
        Ok(mut child) => {
            // ShowPhotoPrintingWizard 是模态窗口，正常会保持存活直到用户关闭打印对话框。
            // 短暂等待以捕获 COM / 参数异常导致的立即退出。
            std::thread::sleep(std::time::Duration::from_millis(400));
            match child.try_wait() {
                Ok(None) => {
                    return Ok("已打开 Windows 打印图片向导".to_owned());
                }
                Ok(Some(status)) if status.success() => {
                    return Ok("已打开 Windows 打印图片向导".to_owned());
                }
                Ok(Some(status)) => {
                    let mut stderr = String::new();
                    if let Some(mut err_pipe) = child.stderr.take() {
                        use std::io::Read;
                        let mut buf = Vec::new();
                        let _ = err_pipe.read_to_end(&mut buf);
                        stderr = String::from_utf8_lossy(&buf).into_owned();
                    }
                    let detail = if stderr.trim().is_empty() {
                        format!("退出码 {status}")
                    } else {
                        first_line_error(&stderr)
                    };
                    log::warn!(
                        "WIA ShowPhotoPrintingWizard 打印失败，尝试回退 mspaint.exe /p：{detail}"
                    );
                    detail
                }
                Err(err) => {
                    log::warn!("检查打印向导状态失败，尝试回退 mspaint.exe /p：{err}");
                    err.to_string()
                }
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            log::warn!("未检测到 PowerShell，尝试回退 mspaint.exe /p");
            "未检测到 PowerShell".to_owned()
        }
        Err(err) => {
            log::warn!("启动 PowerShell 打印向导出错，尝试回退 mspaint.exe /p：{err}");
            err.to_string()
        }
    };

    match build_windows_mspaint_print_command(path).spawn() {
        Ok(_) => Ok("已通过系统画图发送打印任务".to_owned()),
        Err(_) => Err(PrintError::CommandFailed(ps_err)),
    }
}

#[cfg(target_os = "macos")]
fn dispatch_to_system_print(path: &Path) -> Result<String, PrintError> {
    // 优先打开系统「预览」供用户确认布局与打印机，避免误按 Cmd+P 直接静默出纸。
    let preview_output = build_macos_preview_command(path)
        .output()
        .map_err(|err| PrintError::CommandFailed(format!("无法打开「预览」：{err}")))?;

    if preview_output.status.success() {
        Ok("已在「预览」中打开，请按 Cmd+P 确认打印".to_owned())
    } else {
        let stderr = String::from_utf8_lossy(&preview_output.stderr);
        let preview_err = if stderr.trim().is_empty() {
            "打开「预览」失败".to_owned()
        } else {
            first_line_error(&stderr)
        };
        log::warn!("macOS 打开「预览」失败，尝试回退 lp：{preview_err}");
        match build_lp_command(path).output() {
            Ok(output) if output.status.success() => Ok("已发送到系统打印队列（lp）".to_owned()),
            Ok(output) => {
                let lp_err = String::from_utf8_lossy(&output.stderr);
                Err(PrintError::CommandFailed(if lp_err.trim().is_empty() {
                    preview_err
                } else {
                    first_line_error(&lp_err)
                }))
            }
            Err(_) => Err(PrintError::CommandFailed(preview_err)),
        }
    }
}

#[cfg(target_os = "linux")]
fn dispatch_to_system_print(path: &Path) -> Result<String, PrintError> {
    let mut lp_missing = false;
    match build_lp_command(path).output() {
        Ok(output) if output.status.success() => {
            return Ok("已发送到系统打印队列（lp）".to_owned());
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            if !stderr.is_empty() {
                log::warn!("lp 打印失败，尝试回退 lpr：{stderr}");
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            lp_missing = true;
        }
        Err(err) => {
            log::warn!("执行 lp 出错，尝试回退 lpr：{err}");
        }
    }

    match build_lpr_command(path).output() {
        Ok(output) if output.status.success() => Ok("已发送到系统打印队列（lpr）".to_owned()),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(PrintError::CommandFailed(if stderr.trim().is_empty() {
                format!("lpr 退出码 {}", output.status)
            } else {
                first_line_error(&stderr)
            }))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && lp_missing => Err(
            PrintError::CommandUnavailable("未检测到 lp/lpr 打印服务，请先安装 CUPS".to_owned()),
        ),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            Err(PrintError::CommandUnavailable(
                "lp 打印失败且未检测到 lpr，请检查 CUPS 配置与默认打印机".to_owned(),
            ))
        }
        Err(err) => Err(PrintError::CommandFailed(err.to_string())),
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn dispatch_to_system_print(_path: &Path) -> Result<String, PrintError> {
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
    fn detects_natively_printable_extensions() {
        assert!(is_natively_printable_extension(Path::new("photo.JPG")));
        assert!(is_natively_printable_extension(Path::new("image.png")));
        assert!(is_natively_printable_extension(Path::new("scan.tiff")));
        assert!(!is_natively_printable_extension(Path::new("banner.webp")));
        assert!(!is_natively_printable_extension(Path::new("icon.ico")));
        assert!(!is_natively_printable_extension(Path::new("noext")));
    }

    #[test]
    fn windows_command_uses_env_var_without_interpolation() {
        let hostile = Path::new(r"C:\tmp\a'b;$(evil).png");
        let cmd = build_windows_print_command(hostile);
        let args: Vec<&OsStr> = cmd.get_args().collect();
        assert_eq!(args.len(), 7);
        assert_eq!(args[0], OsStr::new("-NoProfile"));
        assert_eq!(args[1], OsStr::new("-NonInteractive"));
        assert_eq!(args[2], OsStr::new("-STA"));
        assert_eq!(args[3], OsStr::new("-WindowStyle"));
        assert_eq!(args[4], OsStr::new("Hidden"));
        assert_eq!(args[5], OsStr::new("-Command"));
        assert_eq!(args[6], OsStr::new(WINDOWS_WIA_PRINT_SCRIPT));
        let envs: Vec<(&OsStr, Option<&OsStr>)> = cmd.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("VIEWRS_PRINT_PATH"), Some(hostile.as_os_str()))));
    }

    #[test]
    fn windows_mspaint_fallback_passes_path_as_direct_arg() {
        let sample = Path::new(r"C:\tmp\中文 图片.png");
        let cmd = build_windows_mspaint_print_command(sample);
        let args: Vec<&OsStr> = cmd.get_args().collect();
        assert_eq!(args, vec![OsStr::new("/p"), sample.as_os_str()]);
    }

    #[test]
    fn first_line_error_trims_and_truncates() {
        assert_eq!(
            first_line_error(
                "
  第一行报错  
第二行详情
"
            ),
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
