//! 内置自动更新检查与 Windows 一键静默升级模块（零新增 Cargo 依赖）。
//!
//! - 通过系统自带 `curl`（原生 TLS、零 shell 字符串拼接）优先请求 GitHub Releases，
//!   不可达或超时时自动回退至 Cloudflare 边缘缓存更新源（节省免费额度）。
//! - 内置纯 Rust FIPS 180-4 SHA-256 实现，升级包在启动前强制校验 `.sha256`。
//! - Windows 安装版通过 Inno Setup `/VERYSILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /NORESTART /CURRENTUSER /AUTOUPDATE`
//!   实现覆盖升级并自动重启；macOS / Linux 校验或引导打开对应 Release 下载页面。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::settings;

static UPDATE_DOWNLOAD_SEQ: AtomicU64 = AtomicU64::new(0);

/// GitHub 仓库标识。
pub const GITHUB_REPO: &str = "pandaJS404/ViewRS";
/// Cloudflare 边缘缓存更新源基地址（Worker 免费反代缓存 GitHub Releases，无 R2 费用风险）。
pub const CF_MIRROR_BASE: &str = "https://dl.942159879.xyz";
/// Cloudflare 边缘缓存最新版本元数据地址。
pub const CF_LATEST_JSON: &str = "https://dl.942159879.xyz/latest.json";
/// 允许下载更新元数据与安装包的 HTTPS 主机白名单。
const TRUSTED_UPDATE_HOSTS: &[&str] = &[
    "dl.942159879.xyz",
    "github.com",
    "api.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
];
/// 最新正式版 Release API 地址。
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/pandaJS404/ViewRS/releases/latest";
/// 最新 Release 网页地址。
pub const RELEASES_PAGE: &str = "https://github.com/pandaJS404/ViewRS/releases/latest";
/// GitHub Issues 问题反馈页面地址。
pub const REPO_PAGE: &str = "https://github.com/pandaJS404/ViewRS";
pub const ISSUES_PAGE: &str = "https://github.com/pandaJS404/ViewRS/issues";
/// 当前编译版本号（来自 `Cargo.toml`）。
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 内嵌的更新日志全文（用于升级重启后离线展示当前版本更新说明）。
const EMBEDDED_CHANGELOG: &str = include_str!("../CHANGELOG.md");

/// 实时下载与校验进度状态（供后台下载线程写入、UI 轮询渲染进度条）。
#[derive(Debug, Default)]
pub struct DownloadProgress {
    /// 已写入磁盘的字节数。
    pub downloaded_bytes: AtomicU64,
    /// 远端安装包总字节数（未知时为 `0`）。
    pub total_bytes: AtomicU64,
    /// 当前阶段：`0` 准备中、`1` 下载中、`2` 校验中、`3` 启动安装。
    pub stage: AtomicU8,
}

impl DownloadProgress {
    /// 读取当前进度快照 `(stage, downloaded_bytes, total_bytes)`。
    #[must_use]
    pub fn snapshot(&self) -> (u8, u64, u64) {
        (
            self.stage.load(Ordering::Relaxed),
            self.downloaded_bytes.load(Ordering::Relaxed),
            self.total_bytes.load(Ordering::Relaxed),
        )
    }
}

/// 语义化版本号（`major.minor.patch`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// 解析类似 `v0.2.15` 或 `0.2.15` 的版本号字符串。
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw
            .trim()
            .strip_prefix('v')
            .or_else(|| raw.trim().strip_prefix('V'))
            .unwrap_or(raw.trim());
        // 仅比较正式版 `X.Y.Z`（忽略 `+build`；预发布标签不作为正式更新推送）。
        // 必须先剥离 `+build` 元数据再检查 `-`，否则 `1.2.3+build-7` 会被误判为预发布。
        let core = trimmed.split('+').next()?;
        if core.contains('-') {
            return None;
        }
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next()?.parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

/// 单个 Release 附件信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateAsset {
    /// 文件名。
    pub name: String,
    /// HTTPS 下载地址。
    pub download_url: String,
}

/// 可用新版本的完整信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    /// 远端版本号（不带前导 `v`）。
    pub version: String,
    /// Release Tag 名称（如 `v0.2.15`）。
    pub tag_name: String,
    /// Release 更新日志正文。
    pub notes: String,
    /// Release 网页地址。
    pub release_url: String,
    /// 当前平台推荐安装包附件。
    pub installer_asset: Option<UpdateAsset>,
    /// 与 `installer_asset` 匹配的 `.sha256` 校验附件。
    pub sha256_asset: Option<UpdateAsset>,
}

impl UpdateInfo {
    /// 当前平台是否支持一键下载校验并静默升级。
    ///
    /// Windows 上仅对 Inno Setup 安装版（同目录含 `unins000.exe`）启用静默覆盖升级，
    /// 避免绿色便携版误触发 `setup.exe` 装到默认目录形成双份安装。
    #[must_use]
    pub fn can_auto_upgrade(&self) -> bool {
        cfg!(target_os = "windows")
            && is_windows_installed_copy()
            && self.installer_asset.is_some()
            && self.sha256_asset.is_some()
    }
}

/// 判断字符串是否可作为单个 URL 路径片段安全拼接（拒绝路径穿越与保留字符）。
fn is_safe_url_segment(seg: &str) -> bool {
    !seg.is_empty()
        && !seg.contains("..")
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
}

/// 判断给定目录是否为 Inno Setup 安装目录（检查是否存在 `unins000.exe`）。
#[must_use]
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn dir_has_inno_uninstaller(dir: &Path) -> bool {
    dir.join("unins000.exe").is_file()
}

/// 返回当前运行程序的 Inno Setup 安装目录；绿色便携版或非 Windows 返回 `None`。
#[cfg(target_os = "windows")]
#[must_use]
pub fn windows_installed_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    dir_has_inno_uninstaller(&dir).then_some(dir)
}

#[cfg(not(target_os = "windows"))]
#[must_use]
pub fn windows_installed_dir() -> Option<PathBuf> {
    None
}

/// 当前运行实例是否为 Windows 安装版（而非绿色便携版）。
#[must_use]
pub fn is_windows_installed_copy() -> bool {
    windows_installed_dir().is_some()
}

/// 构造 Inno Setup 静默覆盖升级参数（有明确安装目录时附加 `/DIR=...`，防止偏离原目录）。
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn build_inno_silent_args(install_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "/VERYSILENT".to_owned(),
        "/SUPPRESSMSGBOXES".to_owned(),
        "/CLOSEAPPLICATIONS".to_owned(),
        "/NORESTART".to_owned(),
        "/CURRENTUSER".to_owned(),
        "/AUTOUPDATE".to_owned(),
    ];
    if let Some(dir) = install_dir {
        args.push(format!("/DIR={}", dir.display()));
    }
    args
}

/// 校验更新链接必须为 `https://` 且命中受信任主机白名单（防止恶意重定向或伪造镜像）。
#[must_use]
pub fn is_trusted_update_url(url: &str) -> bool {
    if url.is_empty() || url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return false;
    }
    // 拒绝任何路径穿越片段（`/../`、`/..`、`\..` 等），即使主机在白名单内。
    if url.contains("/..") || url.contains("\\..") {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // 拒绝 userinfo（`https://github.com:x@evil.com/...` 会绕过主机白名单）。
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if host.is_empty() {
        return false;
    }
    if let Some(port) = port
        && (port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || !port.parse::<u16>().is_ok_and(|n| n > 0))
    {
        return false;
    }
    TRUSTED_UPDATE_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

/// 检查是否存在比 `CURRENT_VERSION` 更高的正式版本。
///
/// 策略（节省 Cloudflare 免费额度）：
/// 1. 优先请求 GitHub Releases（短超时重定向探测 + REST API / `CHANGELOG.md`）；
/// 2. 仅当 GitHub 不可达、超时或解析失败时，自动回退到 Cloudflare 边缘缓存源（`dl.942159879.xyz/latest.json`）。
pub fn check_for_updates() -> Result<Option<UpdateInfo>, String> {
    let current = SemVer::parse(CURRENT_VERSION).unwrap_or(SemVer {
        major: 0,
        minor: 0,
        patch: 0,
    });

    if let Ok(primary) = check_latest_via_web_redirect()
        && let Some(remote) = SemVer::parse(&primary.tag_name)
    {
        if remote <= current {
            return Ok(None);
        }
        if let Some(api_info) = curl_get_text(LATEST_RELEASE_API)
            .ok()
            .and_then(|body| parse_latest_release(&body))
            && api_info.tag_name == primary.tag_name
        {
            return Ok(Some(api_info));
        }
        let mut primary = primary;
        let raw_changelog_url = format!(
            "https://raw.githubusercontent.com/{GITHUB_REPO}/{}/CHANGELOG.md",
            primary.tag_name
        );
        if let Ok(md) = curl_get_text(&raw_changelog_url)
            && let Some(section) = extract_changelog_section(&md, &primary.tag_name)
        {
            primary.notes = section;
        }
        return Ok(Some(primary));
    }

    // 网页重定向探测失败时仍尝试 GitHub Release API，避免单点失败直接放弃检查；
    // 仅当 tag 可解析为合法 SemVer 时才采信，否则继续回退到 Cloudflare 镜像。
    if let Some(api_info) = curl_get_text(LATEST_RELEASE_API)
        .ok()
        .and_then(|body| parse_latest_release(&body))
        && let Some(remote) = SemVer::parse(&api_info.tag_name)
    {
        return Ok((remote > current).then_some(api_info));
    }

    let body = curl_get_text(CF_LATEST_JSON)?;
    let Some(cf_info) = parse_mirror_latest_json(&body) else {
        return Err("检查更新失败：未能解析更新信息".to_owned());
    };
    let Some(remote) = SemVer::parse(&cf_info.tag_name) else {
        return Ok(None);
    };
    Ok((remote > current).then_some(cf_info))
}

/// 解析 Cloudflare 镜像 `latest.json` 并构造当前平台附件直链。
#[must_use]
pub fn parse_mirror_latest_json(json_text: &str) -> Option<UpdateInfo> {
    let root = parse_json(json_text)?;
    let JsonValue::Object(map) = root else {
        return None;
    };
    let tag_name = get_str(&map, "tag_name")?.trim().to_owned();
    if !is_safe_url_segment(&tag_name) {
        return None;
    }
    SemVer::parse(&tag_name)?;
    let version = tag_name
        .strip_prefix('v')
        .or_else(|| tag_name.strip_prefix('V'))
        .unwrap_or(&tag_name)
        .to_owned();
    let notes = get_str(&map, "notes")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("暂无详细更新说明，可前往 Release 页面查看。")
        .to_owned();
    let release_url = get_str(&map, "release_url")
        .filter(|u| is_trusted_update_url(u))
        .unwrap_or(RELEASES_PAGE)
        .to_owned();
    let base_url = get_str(&map, "base_url")
        .filter(|u| is_trusted_update_url(u))
        .map_or_else(
            || format!("{CF_MIRROR_BASE}/releases/{tag_name}"),
            |u| u.trim_end_matches('/').to_owned(),
        );
    let (installer_name, sha_name) = platform_asset_names(&tag_name);
    let installer_url = format!("{base_url}/{installer_name}");
    let sha_url = format!("{base_url}/{sha_name}");
    if !is_trusted_update_url(&installer_url) || !is_trusted_update_url(&sha_url) {
        return None;
    }
    Some(UpdateInfo {
        version,
        tag_name,
        notes,
        release_url,
        installer_asset: Some(UpdateAsset {
            name: installer_name,
            download_url: installer_url,
        }),
        sha256_asset: Some(UpdateAsset {
            name: sha_name,
            download_url: sha_url,
        }),
    })
}

fn platform_asset_names(tag_name: &str) -> (String, String) {
    let installer_name = if cfg!(target_os = "windows") {
        format!("ViewRS-{tag_name}-windows-x64-setup.exe")
    } else if cfg!(target_os = "macos") {
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        format!("ViewRS-{tag_name}-macos-{arch}.dmg")
    } else {
        format!("ViewRS-{tag_name}-linux-x64.deb")
    };
    let sha_name = format!("{installer_name}.sha256");
    (installer_name, sha_name)
}

/// 从 `CHANGELOG.md` 文本中提取指定版本（如 `v0.2.30` 或 `0.2.30`）对应的更新条目。
#[must_use]
pub fn extract_changelog_section(changelog: &str, version_or_tag: &str) -> Option<String> {
    let ver = version_or_tag
        .trim()
        .strip_prefix('v')
        .or_else(|| version_or_tag.trim().strip_prefix('V'))
        .unwrap_or(version_or_tag.trim());
    if ver.is_empty() {
        return None;
    }
    let target_v = format!("## [v{ver}]");
    let target_plain = format!("## [{ver}]");
    let mut collecting = false;
    let mut lines = Vec::new();
    for line in changelog.lines() {
        let trimmed = line.trim();
        if !collecting {
            if trimmed.starts_with(&target_v) || trimmed.starts_with(&target_plain) {
                collecting = true;
            }
            continue;
        }
        if trimmed.starts_with("## [") {
            break;
        }
        lines.push(line);
    }
    let text = lines.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// 返回当前运行版本对应的离线更新说明（提取自内嵌 `CHANGELOG.md`）。
#[must_use]
pub fn current_version_changelog() -> String {
    extract_changelog_section(EMBEDDED_CHANGELOG, CURRENT_VERSION)
        .unwrap_or_else(|| format!("ViewRS 已升级至 v{CURRENT_VERSION}。"))
}

/// 将 Markdown 格式的更新日志清洗为面向普通用户的纯文本条目 `(是否为小标题, 文案)`。
#[must_use]
pub fn format_notes_for_ui(raw: &str) -> Vec<(bool, String)> {
    let mut result = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("<!--") {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("### ") {
            let clean = strip_inline_markdown(heading.trim());
            let mapped = match clean.to_ascii_lowercase().as_str() {
                "added" => "新增".to_owned(),
                "improved" => "优化".to_owned(),
                "fixed" => "修复".to_owned(),
                "performance" => "性能提升".to_owned(),
                "changed" => "调整".to_owned(),
                _ => clean,
            };
            if !mapped.is_empty() {
                result.push((true, mapped));
            }
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("## ") {
            let clean = strip_inline_markdown(heading.trim());
            if !clean.is_empty() {
                result.push((true, clean));
            }
            continue;
        }
        let bullet_body = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "));
        if let Some(body) = bullet_body {
            let clean = strip_inline_markdown(body.trim());
            if !clean.is_empty() {
                result.push((false, format!("• {clean}")));
            }
        } else {
            let clean = strip_inline_markdown(trimmed);
            if !clean.is_empty() {
                result.push((false, clean));
            }
        }
    }
    result
}

fn strip_inline_markdown(input: &str) -> String {
    input
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_owned()
}

/// 自动检查更新的最小间隔（24 小时），避免频繁启动打扰用户或消耗 GitHub API 额度。
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

fn last_auto_check_file_path() -> Option<PathBuf> {
    settings::settings_file_path().and_then(|p| p.parent().map(|d| d.join("last_update_check.txt")))
}

fn is_check_due(last_ts_secs: Option<u64>, now_secs: u64) -> bool {
    match last_ts_secs {
        None => true,
        Some(prev) if prev > now_secs => true,
        Some(prev) => now_secs.saturating_sub(prev) >= AUTO_CHECK_INTERVAL_SECS,
    }
}

/// 判断距离上次检查更新是否已满 24 小时。
#[must_use]
pub fn should_auto_check_now() -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let last = last_auto_check_file_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    is_check_due(last, now)
}

/// 记录本次检查更新时间戳（静默写盘，用于 24 小时节流）。
pub fn record_auto_check_now() {
    let Some(path) = last_auto_check_file_path() else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, now.to_string());
}

/// 检查是否刚从旧版本升级到当前版本，并持久化当前版本号。
///
/// 仅当本地已有记录且旧版本严格低于 `CURRENT_VERSION` 时返回 `Some(old_version)`；
/// 首次全新安装不会触发升级说明弹窗。
#[must_use]
pub fn consume_just_upgraded_version() -> Option<String> {
    let path = settings::settings_file_path()
        .and_then(|p| p.parent().map(|d| d.join("last_version.txt")))?;
    let previous = fs::read_to_string(&path).ok().map(|s| s.trim().to_owned());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&path, CURRENT_VERSION);

    let prev = previous.filter(|s| !s.is_empty())?;
    let prev_ver = SemVer::parse(&prev)?;
    let cur_ver = SemVer::parse(CURRENT_VERSION)?;
    (prev_ver < cur_ver).then_some(prev)
}

fn check_latest_via_web_redirect() -> Result<UpdateInfo, String> {
    let final_url = curl_effective_url(RELEASES_PAGE)?;
    let Some(tag_name) = extract_tag_from_release_url(&final_url) else {
        return Err("检查更新失败：未能解析最新版本号".to_owned());
    };
    Ok(build_fallback_update_info(&tag_name, &final_url))
}

/// 从 `https://github.com/owner/repo/releases/tag/vX.Y.Z` 提取 Tag 名称。
#[must_use]
pub fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let marker = "/releases/tag/";
    let idx = url.find(marker)?;
    let raw = url[idx + marker.len()..]
        .split(['?', '#', '/'])
        .next()?
        .trim();
    is_safe_url_segment(raw).then(|| raw.to_owned())
}

/// 在 GitHub API 限流时按仓库标准命名规则构造对应平台安装包与 `.sha256` 校验链接。
#[must_use]
pub fn build_fallback_update_info(tag_name: &str, release_url: &str) -> UpdateInfo {
    let version = tag_name
        .strip_prefix('v')
        .or_else(|| tag_name.strip_prefix('V'))
        .unwrap_or(tag_name)
        .to_owned();
    let base = format!("https://github.com/{GITHUB_REPO}/releases/download/{tag_name}");
    let (installer_name, sha_name) = platform_asset_names(tag_name);
    let safe_url = if is_trusted_update_url(release_url) {
        release_url.to_owned()
    } else {
        RELEASES_PAGE.to_owned()
    };
    UpdateInfo {
        version,
        tag_name: tag_name.to_owned(),
        notes: String::new(),
        release_url: safe_url,
        installer_asset: Some(UpdateAsset {
            download_url: format!("{base}/{installer_name}"),
            name: installer_name,
        }),
        sha256_asset: Some(UpdateAsset {
            download_url: format!("{base}/{sha_name}"),
            name: sha_name,
        }),
    }
}

/// 解析 GitHub `/releases/latest` JSON 响应并匹配当前平台附件。
#[must_use]
pub fn parse_latest_release(json_text: &str) -> Option<UpdateInfo> {
    let root = parse_json(json_text)?;
    let JsonValue::Object(map) = root else {
        return None;
    };
    let tag_name = get_str(&map, "tag_name")?.trim().to_owned();
    if !is_safe_url_segment(&tag_name) {
        return None;
    }
    let version = tag_name
        .strip_prefix('v')
        .or_else(|| tag_name.strip_prefix('V'))
        .unwrap_or(&tag_name)
        .to_owned();
    let notes = get_str(&map, "body")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("暂无详细更新说明，可前往 Release 页面查看。")
        .to_owned();
    let release_url = get_str(&map, "html_url")
        .filter(|u| is_trusted_update_url(u))
        .unwrap_or(RELEASES_PAGE)
        .to_owned();

    let mut assets = Vec::new();
    if let Some(JsonValue::Array(items)) = map.get("assets") {
        for item in items {
            let JsonValue::Object(asset_map) = item else {
                continue;
            };
            let (Some(name), Some(url)) = (
                get_str(asset_map, "name"),
                get_str(asset_map, "browser_download_url"),
            ) else {
                continue;
            };
            if url.starts_with("https://") && is_safe_url_segment(name) {
                assets.push(UpdateAsset {
                    name: name.to_owned(),
                    download_url: url.to_owned(),
                });
            }
        }
    }

    let (installer_asset, sha256_asset) = pick_platform_assets(&assets);
    Some(UpdateInfo {
        version,
        tag_name,
        notes,
        release_url,
        installer_asset,
        sha256_asset,
    })
}

fn pick_platform_assets(assets: &[UpdateAsset]) -> (Option<UpdateAsset>, Option<UpdateAsset>) {
    let installer = if cfg!(target_os = "windows") {
        assets
            .iter()
            .find(|a| a.name.ends_with("-windows-x64-setup.exe"))
    } else if cfg!(target_os = "macos") {
        let suffix = if cfg!(target_arch = "aarch64") {
            "-macos-arm64.dmg"
        } else {
            "-macos-x64.dmg"
        };
        assets.iter().find(|a| a.name.ends_with(suffix))
    } else {
        assets.iter().find(|a| a.name.ends_with("-linux-x64.deb"))
    }
    .cloned();

    let sha256 = installer.as_ref().and_then(|inst| {
        let expected_name = format!("{}.sha256", inst.name);
        assets.iter().find(|a| a.name == expected_name).cloned()
    });

    (installer, sha256)
}

/// 下载新版安装包与 `.sha256` 校验文件，完成 SHA-256 完整性验证，并实时更新 `progress`。
pub fn download_and_verify_update(
    info: &UpdateInfo,
    progress: &DownloadProgress,
) -> Result<PathBuf, String> {
    let installer = info
        .installer_asset
        .as_ref()
        .ok_or_else(|| "当前平台未找到对应安装包附件".to_owned())?;
    let sha_asset = info
        .sha256_asset
        .as_ref()
        .ok_or_else(|| "缺少 SHA-256 校验文件，已取消自动安装".to_owned())?;

    if !is_safe_url_segment(&info.tag_name)
        || !is_safe_url_segment(&installer.name)
        || !is_safe_url_segment(&sha_asset.name)
    {
        return Err("更新元数据包含不安全的路径片段，已拒绝下载".to_owned());
    }

    if !is_trusted_update_url(&installer.download_url)
        || !is_trusted_update_url(&sha_asset.download_url)
    {
        return Err("仅允许从受信任的 HTTPS 地址下载更新".to_owned());
    }

    progress.stage.store(0, Ordering::Relaxed);
    progress.downloaded_bytes.store(0, Ordering::Relaxed);
    progress.total_bytes.store(0, Ordering::Relaxed);

    let safe_name = sanitize_filename(&installer.name);
    let dest_dir = create_update_download_dir()?;
    let dest_path = dest_dir.join(safe_name);
    let _ = fs::remove_file(&dest_path);

    let github_sha_url = format!(
        "https://github.com/{GITHUB_REPO}/releases/download/{}/{}",
        info.tag_name, sha_asset.name
    );
    let cf_sha_fallback = format!(
        "{CF_MIRROR_BASE}/releases/{}/{}",
        info.tag_name, sha_asset.name
    );
    let github_installer_url = format!(
        "https://github.com/{GITHUB_REPO}/releases/download/{}/{}",
        info.tag_name, installer.name
    );
    let cf_installer_fallback = format!(
        "{CF_MIRROR_BASE}/releases/{}/{}",
        info.tag_name, installer.name
    );

    // 优先直接从 GitHub Releases 获取 `.sha256`（零 CF 流量且可跨源核验）；
    // 当 GitHub 不可达/超时（例如国内网络环境）时，回退至自有 Cloudflare 边缘缓存镜像，
    // 仍严格受 HTTPS 主机白名单与 `--proto =https --proto-redir =https` 约束。
    let expected_hash = match curl_get_text(&github_sha_url)
        .ok()
        .and_then(|text| parse_sha256_text(&text))
    {
        Some(hash) => hash,
        None => {
            if !is_trusted_update_url(&cf_sha_fallback) {
                return Err("仅允许从受信任的 HTTPS 地址下载更新".to_owned());
            }
            let sha_text = curl_get_text(&cf_sha_fallback)?;
            parse_sha256_text(&sha_text).ok_or_else(|| "SHA-256 校验文件格式无效".to_owned())?
        }
    };

    let mut download_url = if is_trusted_update_url(&github_installer_url) {
        github_installer_url.as_str()
    } else {
        installer.download_url.as_str()
    };
    if let Some(total) = curl_content_length(download_url) {
        progress.total_bytes.store(total, Ordering::Relaxed);
    }

    progress.stage.store(1, Ordering::Relaxed);
    if let Err(err) = curl_download_file(download_url, &dest_path, progress) {
        if download_url != cf_installer_fallback {
            download_url = cf_installer_fallback.as_str();
            progress.downloaded_bytes.store(0, Ordering::Relaxed);
            if let Some(total) = curl_content_length(download_url) {
                progress.total_bytes.store(total, Ordering::Relaxed);
            }
            curl_download_file(download_url, &dest_path, progress)?;
        } else {
            return Err(err);
        }
    }

    progress.stage.store(2, Ordering::Relaxed);
    if let Err(err) = ensure_regular_download_file(&dest_path) {
        let _ = fs::remove_file(&dest_path);
        return Err(err);
    }
    let actual_hash = sha256_file(&dest_path).map_err(|err| {
        let _ = fs::remove_file(&dest_path);
        format!("读取安装包失败：{err}")
    })?;
    if !actual_hash.eq_ignore_ascii_case(&expected_hash) {
        let _ = fs::remove_file(&dest_path);
        return Err(format!(
            "SHA-256 校验失败，已删除损坏文件（预期 {}…，实际 {}…）",
            &expected_hash[..8.min(expected_hash.len())],
            &actual_hash[..8.min(actual_hash.len())]
        ));
    }

    progress.stage.store(3, Ordering::Relaxed);
    Ok(dest_path)
}

const MAX_DOWNLOAD_DIR_ATTEMPTS: u32 = 8;

fn create_update_download_dir() -> Result<PathBuf, String> {
    if let Some(base) = settings::settings_file_path()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|parent| parent.join("updates"))
        && fs::create_dir_all(&base).is_ok()
        && let Ok(dir) = create_unique_run_dir(&base, "run-")
    {
        return Ok(dir);
    }
    let base = std::env::temp_dir();
    fs::create_dir_all(&base).map_err(|err| format!("无法创建临时下载目录：{err}"))?;
    create_unique_run_dir(&base, "viewrs-updates-run-")
        .map_err(|err| format!("无法创建临时下载目录：{err}"))
}

fn create_unique_run_dir(base: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    for _ in 0..MAX_DOWNLOAD_DIR_ATTEMPTS {
        let seq = UPDATE_DOWNLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let run_name = format!("{prefix}{}-{nanos}-{seq}", std::process::id());
        let dir = base.join(run_name);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "无法创建唯一的更新下载目录",
    ))
}

fn ensure_regular_download_file(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|err| format!("无法验证更新包文件：{err}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        let _ = fs::remove_file(path);
        return Err("更新包不是普通文件，已拒绝使用".to_owned());
    }
    Ok(())
}

/// 在 Windows 上启动 Inno Setup 静默覆盖安装并在完成后自动重启 ViewRS。
#[cfg(target_os = "windows")]
pub fn launch_windows_silent_installer(installer_path: &Path) -> Result<(), String> {
    ensure_regular_download_file(installer_path)?;
    let install_dir = windows_installed_dir();
    let args = build_inno_silent_args(install_dir.as_deref());
    Command::new(installer_path)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("启动静默安装程序失败：{err}"))
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub fn launch_windows_silent_installer(_installer_path: &Path) -> Result<(), String> {
    Err("仅 Windows 支持静默覆盖升级".to_owned())
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("viewrs-update.bin");
    let cleaned: String = base
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "viewrs-update.bin".to_owned()
    } else {
        cleaned
    }
}

/// 从 `.sha256` 文件文本中提取前 64 位十六进制摘要。
#[must_use]
pub fn parse_sha256_text(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?.trim();
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

/// 强制 curl 仅允许 HTTPS（含重定向）并限制最大重定向次数，防止降级或重定向循环。
const CURL_HTTPS_ONLY_ARGS: [&str; 6] = [
    "--proto",
    "=https",
    "--proto-redir",
    "=https",
    "--max-redirs",
    "5",
];
/// 文本类更新接口（Release JSON / CHANGELOG / SHA-256）最大响应体积（4 MiB）。
const MAX_UPDATE_TEXT_BYTES: usize = 4 * 1024 * 1024;
/// 更新安装包最大允许下载体积（256 MiB，防 chunked 无限流写满磁盘）。
const MAX_UPDATE_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;

fn curl_command() -> Command {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut cmd = Command::new(if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    });
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn curl_effective_url(url: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("仅允许 HTTPS 请求".to_owned());
    }
    let null_sink = if cfg!(target_os = "windows") {
        "NUL"
    } else {
        "/dev/null"
    };
    let ua = format!("ViewRS/{CURRENT_VERSION}");
    let output = curl_command()
        .args(CURL_HTTPS_ONLY_ARGS)
        .args([
            "-fsSL",
            "--connect-timeout",
            "4",
            "--max-time",
            "8",
            "-o",
            null_sink,
            "-w",
            "%{url_effective}",
            "-H",
            &format!("User-Agent: {ua}"),
            url,
        ])
        .output()
        .map_err(|err| format!("无法调用 curl 检查更新：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("网络请求失败");
        return Err(format!("检查更新失败：{msg}"));
    }
    let effective = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if is_trusted_update_url(&effective) {
        Ok(effective)
    } else {
        Err("检查更新失败：重定向地址不在受信任白名单内".to_owned())
    }
}

fn curl_get_text(url: &str) -> Result<String, String> {
    if !is_trusted_update_url(url) {
        return Err("仅允许请求受信任的 HTTPS 更新地址".to_owned());
    }
    let ua = format!("ViewRS/{CURRENT_VERSION} (+https://github.com/{GITHUB_REPO})");
    let max_size = MAX_UPDATE_TEXT_BYTES.to_string();
    let output = curl_command()
        .args(CURL_HTTPS_ONLY_ARGS)
        .args([
            "-fsSL",
            "--max-time",
            "12",
            "--max-filesize",
            &max_size,
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: {ua}"),
            url,
        ])
        .output()
        .map_err(|err| format!("无法调用 curl 检查更新：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("网络请求失败");
        return Err(format!("检查更新失败：{msg}"));
    }
    if output.stdout.len() > MAX_UPDATE_TEXT_BYTES {
        return Err("更新元数据体积超过安全上限".to_owned());
    }
    String::from_utf8(output.stdout).map_err(|_| "更新响应不是有效 UTF-8".to_owned())
}

fn curl_content_length(url: &str) -> Option<u64> {
    if !url.starts_with("https://") {
        return None;
    }
    let ua = format!("ViewRS/{CURRENT_VERSION}");
    let output = curl_command()
        .args(CURL_HTTPS_ONLY_ARGS)
        .args([
            "-fsSIL",
            "--max-time",
            "8",
            "-H",
            &format!("User-Agent: {ua}"),
            url,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let headers = String::from_utf8_lossy(&output.stdout);
    headers.lines().rev().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("content-length") {
            value.trim().parse::<u64>().ok().filter(|&n| n > 0)
        } else {
            None
        }
    })
}

fn curl_download_file(url: &str, dest: &Path, progress: &DownloadProgress) -> Result<(), String> {
    if !is_trusted_update_url(url) {
        return Err("仅允许从受信任的 HTTPS 地址下载".to_owned());
    }
    let ua = format!("ViewRS/{CURRENT_VERSION}");
    let max_size = MAX_UPDATE_INSTALLER_BYTES.to_string();
    let mut child = curl_command()
        .args(CURL_HTTPS_ONLY_ARGS)
        .args([
            "-fsSL",
            "--max-time",
            "180",
            "--max-filesize",
            &max_size,
            "-H",
            &format!("User-Agent: {ua}"),
            "-o",
        ])
        .arg(dest)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("无法调用 curl 下载安装包：{err}"))?;

    loop {
        if let Ok(meta) = fs::metadata(dest) {
            let len = meta.len();
            if len > MAX_UPDATE_INSTALLER_BYTES {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(dest);
                return Err("下载安装包体积超过安全上限（256 MiB），已中止".to_owned());
            }
            progress.downloaded_bytes.store(len, Ordering::Relaxed);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if let Ok(meta) = fs::metadata(dest) {
                    let len = meta.len();
                    if len > MAX_UPDATE_INSTALLER_BYTES {
                        let _ = fs::remove_file(dest);
                        return Err("下载安装包体积超过安全上限（256 MiB），已删除".to_owned());
                    }
                    progress.downloaded_bytes.store(len, Ordering::Relaxed);
                    if progress.total_bytes.load(Ordering::Relaxed) == 0 && len > 0 {
                        progress.total_bytes.store(len, Ordering::Relaxed);
                    }
                }
                if !status.success() {
                    let _ = fs::remove_file(dest);
                    let mut err_text = String::new();
                    if let Some(mut stderr) = child.stderr.take() {
                        let _ = std::io::Read::read_to_string(&mut stderr, &mut err_text);
                    }
                    let msg = err_text
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .unwrap_or("下载失败");
                    return Err(format!("下载更新失败：{msg}"));
                }
                return Ok(());
            }
            Ok(None) => thread::sleep(Duration::from_millis(80)),
            Err(err) => {
                let _ = child.kill();
                let _ = fs::remove_file(dest);
                return Err(format!("等待下载进程失败：{err}"));
            }
        }
    }
}

// -----------------------------------------------------------------------------
// 轻量零依赖 JSON 解析器（仅服务 GitHub Releases 响应）
// -----------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum JsonValue {
    Null,
    Bool,
    Number,
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

fn get_str<'a>(map: &'a BTreeMap<String, JsonValue>, key: &str) -> Option<&'a str> {
    match map.get(key) {
        Some(JsonValue::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

const MAX_JSON_DEPTH: usize = 64;

fn parse_json(input: &str) -> Option<JsonValue> {
    let mut parser = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
        depth: MAX_JSON_DEPTH,
    };
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return None;
    }
    Some(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonValue> {
        self.skip_ws();
        match self.peek()? {
            b'"' => self.parse_string().map(JsonValue::String),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.consume_literal(b"true", JsonValue::Bool),
            b'f' => self.consume_literal(b"false", JsonValue::Bool),
            b'n' => self.consume_literal(b"null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => None,
        }
    }

    fn consume_literal(&mut self, lit: &[u8], val: JsonValue) -> Option<JsonValue> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(val)
        } else {
            None
        }
    }

    fn parse_number(&mut self) -> Option<JsonValue> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
                self.pos += 1;
            } else {
                break;
            }
        }
        (self.pos > start).then_some(JsonValue::Number)
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = Vec::new();
        let mut result = String::new();
        while let Some(&b) = self.bytes.get(self.pos) {
            self.pos += 1;
            match b {
                b'"' => {
                    result.push_str(&String::from_utf8_lossy(&out));
                    return Some(result);
                }
                b'\\' => {
                    result.push_str(&String::from_utf8_lossy(&out));
                    out.clear();
                    let esc = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match esc {
                        b'"' => result.push('"'),
                        b'\\' => result.push('\\'),
                        b'/' => result.push('/'),
                        b'b' => result.push('\u{0008}'),
                        b'f' => result.push('\u{000c}'),
                        b'n' => result.push('\n'),
                        b'r' => result.push('\r'),
                        b't' => result.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xd800..=0xdbff).contains(&code)
                                && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                            {
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if (0xdc00..=0xdfff).contains(&low) {
                                    let combined = 0x10000
                                        + ((u32::from(code) - 0xd800) << 10)
                                        + (u32::from(low) - 0xdc00);
                                    if let Some(ch) = char::from_u32(combined) {
                                        result.push(ch);
                                    }
                                }
                            } else if let Some(ch) = char::from_u32(u32::from(code)) {
                                result.push(ch);
                            }
                        }
                        other => result.push(other as char),
                    }
                }
                other => out.push(other),
            }
        }
        None
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        let slice = self.bytes.get(self.pos..self.pos + 4)?;
        let s = std::str::from_utf8(slice).ok()?;
        let val = u16::from_str_radix(s, 16).ok()?;
        self.pos += 4;
        Some(val)
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        if self.depth == 0 {
            return None;
        }
        self.depth -= 1;
        let result = self.parse_array_inner();
        self.depth += 1;
        result
    }

    fn parse_array_inner(&mut self) -> Option<JsonValue> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonValue::Array(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_object(&mut self) -> Option<JsonValue> {
        if self.depth == 0 {
            return None;
        }
        self.depth -= 1;
        let result = self.parse_object_inner();
        self.depth += 1;
        result
    }

    fn parse_object_inner(&mut self) -> Option<JsonValue> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonValue::Object(map));
                }
                _ => return None,
            }
        }
    }
}

// -----------------------------------------------------------------------------
// 纯 Rust FIPS 180-4 SHA-256（零新增依赖）
// -----------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 初始状态（FIPS 180-4）。
const SHA256_IV: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// 流式 SHA-256 计算器，避免一次性读入整个安装包或复制整块数据。
struct Sha256Hasher {
    state: [u32; 8],
    block: [u8; 64],
    block_len: usize,
    total_len: u64,
}

impl Sha256Hasher {
    fn new() -> Self {
        Self {
            state: SHA256_IV,
            block: [0u8; 64],
            block_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.block_len > 0 {
            let take = (64 - self.block_len).min(data.len());
            self.block[self.block_len..self.block_len + take].copy_from_slice(&data[..take]);
            self.block_len += take;
            data = &data[take..];
            if self.block_len == 64 {
                let block = self.block;
                self.compress(&block);
                self.block_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.block_len = data.len();
        }
    }

    fn finalize(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.block[self.block_len] = 0x80;
        self.block_len += 1;
        if self.block_len > 56 {
            self.block[self.block_len..].fill(0);
            let block = self.block;
            self.compress(&block);
            self.block = [0u8; 64];
            self.block_len = 0;
        } else {
            self.block[self.block_len..56].fill(0);
        }
        self.block[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.block;
        self.compress(&block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{word:08x}");
        }
        hex
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let base = i * 4;
            *slot = u32::from_be_bytes([
                block[base],
                block[base + 1],
                block[base + 2],
                block[base + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(hh);
    }
}

/// 计算任意字节切片的小写十六进制 SHA-256 摘要。
#[allow(dead_code)]
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256Hasher::new();
    hasher.update(data);
    hasher.finalize()
}

/// 以固定 64 KiB 块流式计算文件的小写十六进制 SHA-256 摘要。
fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;

    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_semver_versions() {
        let v1 = SemVer::parse("v0.2.14").expect("parse v0.2.14");
        let v2 = SemVer::parse("0.2.15").expect("parse 0.2.15");
        let v3 = SemVer::parse("v1.0.0").expect("parse v1.0.0");
        assert!(v1 < v2);
        assert!(v2 < v3);
        assert!(SemVer::parse("v0.2.15-beta.1").is_none());
        assert!(SemVer::parse("invalid").is_none());
    }

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_sha256_checksum_file() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(
            parse_sha256_text(&format!(
                "{expected}  ViewRS-v0.2.15-windows-x64-setup.exe\n"
            )),
            Some(expected.to_owned())
        );
        assert!(parse_sha256_text("not-a-hash").is_none());
    }

    #[test]
    fn parses_github_release_json_and_picks_assets() {
        let sample = r####"{
            "tag_name": "v0.2.15",
            "html_url": "https://github.com/pandaJS404/ViewRS/releases/tag/v0.2.15",
            "body": "### Added\n- Auto updater\n- \"Safe\" SHA-256 check",
            "assets": [
                {
                    "name": "ViewRS-v0.2.15-windows-x64-setup.exe",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-windows-x64-setup.exe"
                },
                {
                    "name": "ViewRS-v0.2.15-windows-x64-setup.exe.sha256",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-windows-x64-setup.exe.sha256"
                },
                {
                    "name": "ViewRS-v0.2.15-macos-arm64.dmg",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-macos-arm64.dmg"
                },
                {
                    "name": "ViewRS-v0.2.15-macos-arm64.dmg.sha256",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-macos-arm64.dmg.sha256"
                },
                {
                    "name": "ViewRS-v0.2.15-macos-x64.dmg",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-macos-x64.dmg"
                },
                {
                    "name": "ViewRS-v0.2.15-macos-x64.dmg.sha256",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-macos-x64.dmg.sha256"
                },
                {
                    "name": "ViewRS-v0.2.15-linux-x64.deb",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-linux-x64.deb"
                },
                {
                    "name": "ViewRS-v0.2.15-linux-x64.deb.sha256",
                    "browser_download_url": "https://github.com/pandaJS404/ViewRS/releases/download/v0.2.15/ViewRS-v0.2.15-linux-x64.deb.sha256"
                },
                {
                    "name": "insecure.exe",
                    "browser_download_url": "http://example.com/insecure.exe"
                }
            ]
        }"####;
        let info = parse_latest_release(sample).expect("parse release json");
        assert_eq!(info.version, "0.2.15");
        assert!(info.notes.contains("\"Safe\""));
        let expected_installer = if cfg!(target_os = "windows") {
            "ViewRS-v0.2.15-windows-x64-setup.exe"
        } else if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
            "ViewRS-v0.2.15-macos-arm64.dmg"
        } else if cfg!(target_os = "macos") {
            "ViewRS-v0.2.15-macos-x64.dmg"
        } else {
            "ViewRS-v0.2.15-linux-x64.deb"
        };
        let installer = info.installer_asset.expect("installer");
        assert_eq!(installer.name, expected_installer);
        let sha = info.sha256_asset.expect("sha256");
        assert_eq!(sha.name, format!("{expected_installer}.sha256"));

        let untrusted =
            r#"{"tag_name":"v0.2.15","html_url":"https://evil.example/releases/tag/v0.2.15"}"#;
        let info =
            parse_latest_release(untrusted).expect("parse release json with untrusted html_url");
        assert_eq!(info.release_url, RELEASES_PAGE);
    }

    #[test]
    fn download_and_verify_update_rejects_unsafe_metadata_and_untrusted_urls() {
        let progress = DownloadProgress::default();

        let mut bad_tag = build_fallback_update_info("v0.2.36", RELEASES_PAGE);
        bad_tag.tag_name = "v0.2.36+../../evil".to_owned();
        let err = download_and_verify_update(&bad_tag, &progress).expect_err("reject unsafe tag");
        assert!(err.contains("不安全"));

        let mut bad_url = build_fallback_update_info("v0.2.36", RELEASES_PAGE);
        bad_url
            .sha256_asset
            .as_mut()
            .expect("sha asset")
            .download_url = "http://dl.942159879.xyz/releases/v0.2.36/checksum.sha256".to_owned();
        let err =
            download_and_verify_update(&bad_url, &progress).expect_err("reject untrusted url");
        assert!(err.contains("受信任"));
    }

    #[test]
    fn extracts_tag_from_redirect_and_builds_fallback_assets() {
        let url = "https://github.com/pandaJS404/ViewRS/releases/tag/v0.2.19?ref=test";
        let tag = extract_tag_from_release_url(url).expect("extract tag");
        assert_eq!(tag, "v0.2.19");
        assert!(extract_tag_from_release_url("https://github.com/pandaJS404/ViewRS").is_none());

        let fallback = build_fallback_update_info(&tag, url);
        assert_eq!(fallback.version, "0.2.19");
        let inst = fallback.installer_asset.expect("installer");
        let sha = fallback.sha256_asset.expect("sha256");
        assert!(
            inst.download_url
                .starts_with("https://github.com/pandaJS404/ViewRS/releases/download/v0.2.19/")
        );
        assert_eq!(sha.name, format!("{}.sha256", inst.name));
    }

    #[test]
    fn extracts_changelog_section_by_version() {
        let md = "# Changelog\n\n## [v0.2.30] - 2026-12-25\n\n- Added progress bar\n- Fixed slide\n\n## [v0.2.29] - 2026-12-24\n\n- Old note\n";
        let sec = extract_changelog_section(md, "v0.2.30").expect("extract v0.2.30");
        assert!(sec.contains("Added progress bar"));
        assert!(!sec.contains("Old note"));
        assert!(extract_changelog_section(md, "0.2.29").is_some());
        assert!(extract_changelog_section(md, "9.9.9").is_none());
        assert!(!current_version_changelog().trim().is_empty());

        let formatted = format_notes_for_ui("### Performance\n- **更快解码** (`src/decoder.rs`)\n");
        assert_eq!(
            formatted,
            vec![
                (true, "性能提升".to_owned()),
                (false, "• 更快解码 (src/decoder.rs)".to_owned()),
            ]
        );
    }

    #[test]
    fn auto_check_throttle_respects_24h_interval() {
        let now = 1_700_000_000u64;
        assert!(is_check_due(None, now));
        assert!(!is_check_due(Some(now - 60), now));
        assert!(!is_check_due(Some(now - AUTO_CHECK_INTERVAL_SECS + 1), now));
        assert!(is_check_due(Some(now - AUTO_CHECK_INTERVAL_SECS), now));
        // 时钟回拨时允许重新检查，防止永久卡死
        assert!(is_check_due(Some(now + 3600), now));
    }

    #[test]
    fn inno_silent_args_preserve_custom_install_dir() {
        let dir = Path::new("D:/Apps/ViewRS Portable Test");
        let args = build_inno_silent_args(Some(dir));
        assert!(args.iter().any(|a| a == "/AUTOUPDATE"));
        assert!(args.iter().any(|a| a == &format!("/DIR={}", dir.display())));
        let args_none = build_inno_silent_args(None);
        assert!(!args_none.iter().any(|a| a.starts_with("/DIR=")));

        let tmp = std::env::temp_dir().join(format!("viewrs-inno-check-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("create tmp dir");
        assert!(!dir_has_inno_uninstaller(&tmp));
        fs::write(tmp.join("unins000.exe"), b"").expect("write dummy uninstaller");
        assert!(dir_has_inno_uninstaller(&tmp));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_cf_mirror_latest_json_and_validates_hosts() {
        let sample = r####"{
            "tag_name": "v0.2.36",
            "version": "0.2.36",
            "notes": "### 新增\n- 加速更新",
            "release_url": "https://github.com/pandaJS404/ViewRS/releases/tag/v0.2.36",
            "base_url": "https://dl.942159879.xyz/releases/v0.2.36"
        }"####;
        let info = parse_mirror_latest_json(sample).expect("parse cf latest.json");
        assert_eq!(info.tag_name, "v0.2.36");
        assert_eq!(info.version, "0.2.36");
        let inst = info.installer_asset.expect("installer");
        assert!(
            inst.download_url
                .starts_with("https://dl.942159879.xyz/releases/v0.2.36/")
        );
        assert!(is_trusted_update_url(
            "https://dl.942159879.xyz/latest.json"
        ));
        assert!(is_trusted_update_url(
            "https://github.com/pandaJS404/ViewRS/releases/tag/v0.2.36"
        ));
        assert!(!is_trusted_update_url(
            "http://dl.942159879.xyz/latest.json"
        ));
        assert!(!is_trusted_update_url(
            "https://evil.example/dl.942159879.xyz/foo.exe"
        ));
        assert!(!is_trusted_update_url(
            "https://dl.942159879.xyz.evil.com/foo.exe"
        ));
    }

    #[test]
    fn trusted_url_rejects_userinfo_whitespace_and_invalid_ports() {
        assert!(is_trusted_update_url(
            "https://github.com/pandaJS404/ViewRS/releases/latest"
        ));
        assert!(is_trusted_update_url(
            "https://github.com:443/pandaJS404/ViewRS"
        ));
        // userinfo `@` bypass attempts
        assert!(!is_trusted_update_url(
            "https://github.com:x@evil.com/payload.exe"
        ));
        assert!(!is_trusted_update_url(
            "https://user@github.com/payload.exe"
        ));
        assert!(!is_trusted_update_url(
            "https://evil.com@github.com/payload.exe"
        ));
        // whitespace / control characters
        assert!(!is_trusted_update_url("https://github.com /payload.exe"));
        assert!(!is_trusted_update_url("https://github.com/pay\nload.exe"));
        assert!(!is_trusted_update_url("https://github.com/pay\tload.exe"));
        // invalid ports
        assert!(!is_trusted_update_url("https://github.com:abc/payload.exe"));
        assert!(!is_trusted_update_url("https://github.com:/payload.exe"));
        assert!(!is_trusted_update_url("https://github.com:0/payload.exe"));
        assert!(!is_trusted_update_url(
            "https://github.com:99999/payload.exe"
        ));
    }

    #[test]
    fn rejects_path_traversal_in_tag_and_asset_segments() {
        let evil = "v9.9.9+../../../../attacker/repo/releases/download/v1/x";
        assert!(!is_safe_url_segment(evil));
        assert!(!is_safe_url_segment(".."));
        assert!(!is_safe_url_segment("v1.0.0/../../x"));
        assert!(!is_safe_url_segment("v1.0.0\\..\\x"));
        assert!(!is_safe_url_segment("v1?x"));
        assert!(!is_safe_url_segment("v1#x"));
        assert!(!is_safe_url_segment("v1%2e"));
        assert!(!is_safe_url_segment("v1 x"));
        assert!(!is_safe_url_segment(""));
        assert!(is_safe_url_segment("v0.2.36+build.1"));
        assert!(is_safe_url_segment("ViewRS-v0.2.36-windows-x64-setup.exe"));

        let evil_url =
            format!("https://github.com/pandaJS404/ViewRS/releases/download/{evil}/ViewRS.exe");
        assert!(!is_trusted_update_url(&evil_url));
        assert!(!is_trusted_update_url(
            "https://github.com/pandaJS404/ViewRS/\\..\\evil"
        ));

        let mirror_json = format!(r#"{{"tag_name":"{evil}","notes":"x"}}"#);
        assert!(parse_mirror_latest_json(&mirror_json).is_none());
        let release_json = format!(r#"{{"tag_name":"{evil}"}}"#);
        assert!(parse_latest_release(&release_json).is_none());

        let tag_url = format!("https://github.com/pandaJS404/ViewRS/releases/tag/{evil}");
        assert!(extract_tag_from_release_url(&tag_url).is_none());
    }

    #[test]
    fn semver_strips_build_metadata_before_prerelease_check() {
        assert_eq!(
            SemVer::parse("v1.2.3+build-7"),
            Some(SemVer {
                major: 1,
                minor: 2,
                patch: 3,
            })
        );
        assert_eq!(
            SemVer::parse("1.2.3+exp.sha.5114f85"),
            Some(SemVer {
                major: 1,
                minor: 2,
                patch: 3,
            })
        );
        assert!(SemVer::parse("v1.2.3-beta+build-7").is_none());
    }

    #[test]
    fn parse_json_rejects_excessive_nesting() {
        let nested = format!("{}{}", "[".repeat(100), "]".repeat(100));
        assert!(parse_json(&nested).is_none());
        let at_limit = format!(
            "{}{}",
            "[".repeat(MAX_JSON_DEPTH),
            "]".repeat(MAX_JSON_DEPTH)
        );
        assert!(parse_json(&at_limit).is_some());
        let over_limit = format!(
            "{}{}",
            "[".repeat(MAX_JSON_DEPTH + 1),
            "]".repeat(MAX_JSON_DEPTH + 1)
        );
        assert!(parse_json(&over_limit).is_none());
    }

    #[test]
    fn parse_json_rejects_trailing_garbage() {
        assert!(parse_json(r#"{"tag_name":"v1.2.3"}"#).is_some());
        assert!(parse_json("{\"tag_name\":\"v1.2.3\"}  \n\t").is_some());
        assert!(parse_json(r#"{"tag_name":"v1.2.3"} trailing"#).is_none());
        assert!(parse_json(r#"{"tag_name":"v1.2.3"}{"extra":1}"#).is_none());
        assert!(parse_latest_release(r#"{"tag_name":"v1.2.3"}{"tag_name":"v9.9.9"}"#).is_none());
    }

    #[test]
    fn sha256_matches_nist_block_boundary_vectors_and_fragmented_updates() {
        // NIST 已知答案：55 字节与 56 字节 'a' 分别落在单块填充上限与需要额外压缩块的两侧。
        let a55 = vec![b'a'; 55];
        assert_eq!(
            sha256_hex(&a55),
            "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"
        );
        let a56 = vec![b'a'; 56];
        assert_eq!(
            sha256_hex(&a56),
            "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"
        );

        // 分片 update() 跨越 64 字节块边界时，结果必须与一次性计算一致。
        let data: Vec<u8> = (0..200).map(|i| ((i * 17 + 3) % 251) as u8).collect();
        let expected = sha256_hex(&data);
        for chunk_size in [1usize, 7, 13, 63, 64, 65, 128] {
            let mut hasher = Sha256Hasher::new();
            for chunk in data.chunks(chunk_size) {
                hasher.update(chunk);
            }
            assert_eq!(
                hasher.finalize(),
                expected,
                "chunk size {chunk_size} mismatch"
            );
        }

        // 手工切分：跨块边界前后各一段碎片，再补尾块。
        let mut hasher = Sha256Hasher::new();
        for piece in [
            &data[..55],
            &data[55..56],
            &data[56..64],
            &data[64..65],
            &data[65..],
        ] {
            hasher.update(piece);
        }
        assert_eq!(hasher.finalize(), expected);
    }

    #[test]
    fn streaming_sha256_file_matches_known_vectors_across_chunks() {
        let path = std::env::temp_dir().join(format!(
            "viewrs-sha256-stream-{}-{}.bin",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));

        // 跨越多个 64 KiB 读取块与填充边界，并对照 NIST 100 万个 'a' 的已知摘要。
        let million_a = vec![b'a'; 1_000_000];
        std::fs::write(&path, &million_a).expect("write million-a file");
        let streamed = sha256_file(&path).expect("hash million-a file");
        assert_eq!(
            streamed,
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
        assert_eq!(streamed, sha256_hex(&million_a));

        for size in [0usize, 55, 56, 64, 65, 65_536, 65_537, 131_073] {
            let data: Vec<u8> = (0..size).map(|i| ((i * 31 + 7) % 251) as u8).collect();
            std::fs::write(&path, &data).expect("write patterned file");
            assert_eq!(
                sha256_file(&path).expect("hash patterned file"),
                sha256_hex(&data),
                "size {size} mismatch"
            );
        }
        let _ = std::fs::remove_file(&path);
    }
}
