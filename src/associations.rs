//! 系统文件关联与默认打开方式管理（仅限 ViewRS 当前构建支持的格式）。
//!
//! - **Windows**：严格遵循操作系统规范，仅在 `HKCU` 下注册 `RegisteredApplications`、
//!   `Capabilities\FileAssociations`、`ViewRS.Image.<ext>` 与 `OpenWithProgids`（零管理员权限、
//!   不伪造或绕过 Windows `UserChoice` 哈希）。对尚未被系统锁定的扩展名立即生效；对已绑定其他
//!   程序的扩展名可一键直达 Windows「设置 → 默认应用 → ViewRS」逐项确认。
//! - **Linux**：通过 `xdg-mime` 按扩展名对应的 MIME 类型读写当前用户默认打开方式。
//! - **macOS**：展示支持格式列表并引导在访达中设置默认打开方式。

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::raw_preview;
use crate::scanner;
use crate::settings;

/// 默认应用探测结果的磁盘缓存有效期（24 小时）。
pub const ASSOC_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// 单个受支持扩展名的当前系统关联状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionStatus {
    /// 小写扩展名（不含前导点，例如 `"jpg"`）。
    pub ext: &'static str,
    /// 面向用户的格式简称（例如 `"JPEG"`、`"JPEG XL"`）。
    pub format_label: &'static str,
    /// ViewRS 是否已在当前用户的格式关联清单中注册该类型。
    pub registered: bool,
    /// 当前系统默认打开方式是否已经是 ViewRS。
    pub is_default: bool,
    /// 当前系统默认打开程序名称（例如 `"ViewRS"`、`"照片"`、`"未设置"`）。
    pub current_handler: String,
}

/// 应用关联配置后的结果汇总。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyReport {
    /// 本次注册为 ViewRS 支持关联的扩展名数量。
    pub registered_count: usize,
    /// 本次取消关联的扩展名数量。
    pub unregistered_count: usize,
    /// 无需系统弹窗即已直接成为默认打开方式的扩展名数量。
    pub immediate_default_count: usize,
    /// 当前被其他程序锁定、需在系统「默认应用」中确认的扩展名数量。
    pub needs_os_confirm_count: usize,
}

/// 返回「常用格式」预设（仅包含当前构建确实支持的扩展名）。
#[must_use]
pub fn common_extensions() -> BTreeSet<String> {
    const COMMON: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "svg", "jxl"];
    let supported = scanner::supported_extensions();
    COMMON
        .iter()
        .filter(|ext| supported.contains(ext))
        .map(|ext| (*ext).to_owned())
        .collect()
}

/// 返回全部受支持扩展名的集合。
#[must_use]
pub fn all_supported_extensions() -> BTreeSet<String> {
    scanner::supported_extensions()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// 相机 RAW 扩展名到格式标签映射（静态字符串，与 `RAW_EXTENSIONS` 一一对应）。
fn raw_format_label(ext: &str) -> &'static str {
    match ext {
        "cr2" => "CR2",
        "cr3" => "CR3",
        "crw" => "CRW",
        "nef" => "NEF",
        "nrw" => "NRW",
        "arw" => "ARW",
        "sr2" => "SR2",
        "srf" => "SRF",
        "dng" => "DNG",
        "raf" => "RAF",
        "orf" => "ORF",
        "rw2" => "RW2",
        "pef" => "PEF",
        "srw" => "SRW",
        "x3f" => "X3F",
        "mrw" => "MRW",
        "erf" => "ERF",
        "kdc" => "KDC",
        "dcr" => "DCR",
        "iiq" => "IIQ",
        "3fr" => "3FR",
        "rwl" => "RWL",
        "gpr" => "GPR",
        _ => "RAW",
    }
}

/// 扩展名到面向用户的格式名称映射。
#[must_use]
pub fn format_label_for(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "JPEG",
        "png" => "PNG",
        "webp" => "WebP",
        "gif" => "GIF",
        "bmp" => "BMP",
        "tif" | "tiff" => "TIFF",
        "ico" => "ICO",
        "qoi" => "QOI",
        "pnm" | "ppm" | "pgm" | "pbm" => "PNM",
        "tga" => "TGA",
        "svg" | "svgz" => "SVG",
        "jxl" => "JPEG XL",
        "avif" => "AVIF",
        // 相机 RAW：标签直接用扩展名大写（CR3 / NEF / ARW / DNG 等）。
        ext if raw_preview::is_raw_extension(ext) => raw_format_label(ext),
        _ => "图像",
    }
}

/// 扩展名到标准 MIME 类型映射（主要用于 Linux `xdg-mime`）。
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[must_use]
pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "ico" => "image/vnd.microsoft.icon",
        "qoi" => "image/qoi",
        "pnm" => "image/x-portable-anymap",
        "ppm" => "image/x-portable-pixmap",
        "pgm" => "image/x-portable-graymap",
        "pbm" => "image/x-portable-bitmap",
        "tga" => "image/x-tga",
        "svg" => "image/svg+xml",
        "svgz" => "image/svg+xml-compressed",
        "jxl" => "image/jxl",
        "avif" => "image/avif",
        // 相机 RAW 的 freedesktop 标准 MIME 类型（Linux xdg-mime 用）。
        "cr2" => "image/x-canon-cr2",
        "cr3" => "image/x-canon-cr3",
        "crw" => "image/x-canon-crw",
        "nef" => "image/x-nikon-nef",
        "nrw" => "image/x-nikon-nrw",
        "arw" | "sr2" | "srf" => "image/x-sony-arw",
        "dng" => "image/x-adobe-dng",
        "raf" => "image/x-fuji-raf",
        "orf" => "image/x-olympus-orf",
        "rw2" => "image/x-panasonic-rw2",
        "pef" => "image/x-pentax-pef",
        "srw" => "image/x-samsung-srw",
        "x3f" => "image/x-sigma-x3f",
        "mrw" => "image/x-minolta-mrw",
        "erf" => "image/x-epson-erf",
        "kdc" => "image/x-kodak-kdc",
        "dcr" => "image/x-kodak-dcr",
        "iiq" => "image/x-phaseone-iiq",
        "3fr" => "image/x-hasselblad-3fr",
        "rwl" => "image/x-leica-rwl",
        "gpr" => "image/x-gopro-gpr",
        "raw" => "image/x-panasonic-raw",
        _ => "application/octet-stream",
    }
}

/// 过滤输入集合，只保留当前构建受支持的扩展名，防止写入任意未支持类型。
#[must_use]
pub fn filter_supported(selected: &BTreeSet<String>) -> BTreeSet<String> {
    let supported = all_supported_extensions();
    selected
        .iter()
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| supported.contains(ext))
        .collect()
}

/// 返回默认应用探测缓存文件路径（与 `settings.ini` 同目录）。
#[must_use]
pub fn cache_file_path() -> Option<PathBuf> {
    settings::settings_file_path()
        .and_then(|p| p.parent().map(|d| d.join("associations_cache.tsv")))
}

/// 读取本地 24 小时磁盘缓存；若不存在、已过期或格式不匹配则返回 `None`。
#[must_use]
pub fn load_cached_associations(max_age: Duration) -> Option<Vec<ExtensionStatus>> {
    let path = cache_file_path()?;
    let content = fs::read_to_string(path).ok()?;
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    parse_cache_content(
        &content,
        now_secs,
        max_age,
        &scanner::supported_extensions(),
    )
}

/// 将默认应用探测结果写入本地磁盘缓存（附带当前 Unix 时间戳）。
pub fn save_cached_associations(items: &[ExtensionStatus]) {
    let Some(path) = cache_file_path() else {
        return;
    };
    let Ok(now_secs) = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
    else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, format_cache_content(now_secs, items));
}

fn format_cache_content(timestamp_secs: u64, items: &[ExtensionStatus]) -> String {
    let mut out = format!("TS\t{timestamp_secs}\n");
    for item in items {
        let reg = if item.registered { "1" } else { "0" };
        let def = if item.is_default { "1" } else { "0" };
        let clean_handler = item.current_handler.replace(['\t', '\r', '\n'], " ");
        out.push_str(&format!("{}\t{reg}\t{def}\t{clean_handler}\n", item.ext));
    }
    out
}

fn parse_cache_content(
    content: &str,
    now_secs: u64,
    max_age: Duration,
    supported: &[&'static str],
) -> Option<Vec<ExtensionStatus>> {
    let mut lines = content.lines();
    let header = lines.next()?.trim();
    let ts_str = header.strip_prefix("TS\t")?;
    let ts_secs = ts_str.trim().parse::<u64>().ok()?;
    let age_secs = now_secs.saturating_sub(ts_secs);
    if age_secs >= max_age.as_secs() {
        return None;
    }
    let body: String = lines.collect::<Vec<_>>().join("\n");
    if body.trim().is_empty() {
        return None;
    }
    Some(parse_windows_inspect_output(&body, supported))
}

/// 读取当前系统对全部受支持图片扩展名的默认打开方式与 ViewRS 注册状态。
pub fn inspect_associations() -> Result<Vec<ExtensionStatus>, String> {
    #[cfg(target_os = "windows")]
    {
        inspect_windows()
    }
    #[cfg(target_os = "linux")]
    {
        Ok(inspect_linux())
    }
    #[cfg(target_os = "macos")]
    {
        Ok(inspect_macos())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Ok(scanner::supported_extensions()
            .into_iter()
            .map(|ext| ExtensionStatus {
                ext,
                format_label: format_label_for(ext),
                registered: false,
                is_default: false,
                current_handler: "未检测".to_owned(),
            })
            .collect())
    }
}

/// 按用户勾选的扩展名集合应用系统关联配置（仅允许受支持类型）。
pub fn apply_associations(selected: &BTreeSet<String>) -> Result<ApplyReport, String> {
    let valid_selected = filter_supported(selected);
    #[cfg(target_os = "windows")]
    {
        apply_windows(&valid_selected)
    }
    #[cfg(target_os = "linux")]
    {
        apply_linux(&valid_selected)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = valid_selected;
        Err(
            "macOS 请在访达中右键目标类型图片 → 显示简介 → 打开方式 → 选择 ViewRS → 全部更改"
                .to_owned(),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = valid_selected;
        Err("当前系统暂不支持自动写入默认应用配置".to_owned())
    }
}

/// 打开系统「默认应用」设置页面（Windows 11 直达 ViewRS 专属按格式设置页）。
pub fn open_system_default_apps() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32.exe")
            .args([
                "url.dll,FileProtocolHandler",
                "ms-settings:defaultapps?registeredAppUser=ViewRS",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开系统默认应用设置：{err}"))
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("/System/Applications/System Settings.app")
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开系统设置：{err}"))
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg("settings://default-apps")
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开系统默认应用设置：{err}"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Err("当前系统暂不支持直接打开默认应用设置".to_owned())
    }
}

/// 解析 Windows PowerShell 探测脚本输出（每行 `ext\tregistered\tis_default\thandler`）。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn parse_windows_inspect_output(raw: &str, supported: &[&'static str]) -> Vec<ExtensionStatus> {
    let mut map = std::collections::HashMap::<String, (bool, bool, String)>::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(4, '\t');
        let Some(ext) = parts.next() else { continue };
        let Some(reg) = parts.next() else { continue };
        let Some(is_def) = parts.next() else { continue };
        let handler = parts.next().unwrap_or("未设置").trim().to_owned();
        map.insert(
            ext.trim().to_ascii_lowercase(),
            (
                reg.trim() == "1",
                is_def.trim() == "1",
                if handler.is_empty() {
                    "未设置".to_owned()
                } else {
                    handler
                },
            ),
        );
    }

    supported
        .iter()
        .map(|&ext| {
            let (registered, is_default, current_handler) = map
                .get(ext)
                .cloned()
                .unwrap_or_else(|| (false, false, "未设置".to_owned()));
            ExtensionStatus {
                ext,
                format_label: format_label_for(ext),
                registered,
                is_default,
                current_handler,
            }
        })
        .collect()
}

/// 解析 Windows PowerShell 应用脚本输出（`registered\tunregistered\timmediate\tneeds_confirm`）。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn parse_windows_apply_output(raw: &str) -> Result<ApplyReport, String> {
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("RESULT\t") {
            let nums: Vec<usize> = rest
                .split('\t')
                .filter_map(|s| s.trim().parse::<usize>().ok())
                .collect();
            if nums.len() == 4 {
                return Ok(ApplyReport {
                    registered_count: nums[0],
                    unregistered_count: nums[1],
                    immediate_default_count: nums[2],
                    needs_os_confirm_count: nums[3],
                });
            }
        }
    }
    Err("写入注册表完成但未返回状态摘要".to_owned())
}

#[cfg(target_os = "windows")]
fn run_powershell_hidden(script: &str, envs: &[(&str, String)]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ])
    .creation_flags(CREATE_NO_WINDOW);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let output = cmd
        .output()
        .map_err(|err| format!("调用 PowerShell 失败：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("未知错误");
        return Err(format!("系统关联操作失败：{first}"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(target_os = "windows")]
fn inspect_windows() -> Result<Vec<ExtensionStatus>, String> {
    let supported = scanner::supported_extensions();
    let exts_csv = supported.join(",");
    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$exts = ($env:VIEWRS_ASSOC_EXTS -split ',') | Where-Object { $_ -ne '' }
$capPath = 'HKCU:\Software\ViewRS\Capabilities\FileAssociations'
$capProps = if (Test-Path $capPath) { Get-ItemProperty $capPath -ErrorAction SilentlyContinue } else { $null }

function Resolve-HandlerName([string]$progId) {
  if ([string]::IsNullOrWhiteSpace($progId)) { return '未设置' }
  if ($progId -like 'ViewRS.*' -or $progId -eq 'Applications\viewrs.exe') { return 'ViewRS' }
  if ($progId -match 'Microsoft\.Windows\.Photos' -or $progId -eq 'AppX4mntx4h978m1v9gtzv0ewksfd6pmwsre' -or $progId -eq 'PhotoViewer.FileAssoc.Tiff') { return '照片' }
  if ($progId -like 'MSEdge*') { return 'Edge' }
  if ($progId -like 'Chrome*') { return 'Chrome' }
  if ($progId -like 'Firefox*') { return 'Firefox' }
  if ($progId -like 'Paint.*' -or $progId -like 'PBrush*') { return '画图' }
  if ($progId -like 'Photoshop.*') { return 'Photoshop' }
  if ($progId -like 'Honeyview*' -or $progId -like 'BandiView*') { return 'BandiView' }
  if ($progId -like 'ImageGlass*') { return 'ImageGlass' }
  if ($progId -like 'IrfanView*') { return 'IrfanView' }

  foreach ($root in @('HKCU:\Software\Classes', 'HKLM:\Software\Classes')) {
    $appKey = Join-Path $root "$progId\Application"
    if (Test-Path $appKey) {
      $an = (Get-ItemProperty $appKey -ErrorAction SilentlyContinue).ApplicationName
      if ($an -and -not $an.StartsWith('@')) { return $an }
      if ($an -and $an -match 'Microsoft\.Windows\.Photos') { return '照片' }
    }
    $cmdKey = Join-Path $root "$progId\shell\open\command"
    if (Test-Path $cmdKey) {
      $cmd = (Get-ItemProperty $cmdKey -ErrorAction SilentlyContinue).'(default)'
      if ($cmd) {
        if ($cmd -match 'viewrs\.exe') { return 'ViewRS' }
        if ($cmd -match 'Microsoft\.Windows\.Photos') { return '照片' }
        if ($cmd -match '([^\\/"''\s]+)\.exe') {
          $exe = $matches[1]
          switch -Regex ($exe) {
            '^msedge$' { return 'Edge' }
            '^chrome$' { return 'Chrome' }
            '^mspaint$' { return '画图' }
            '^Photos$' { return '照片' }
            '^viewrs$' { return 'ViewRS' }
            default { return $exe }
          }
        }
      }
    }
  }
  if ($progId -like 'AppX*') { return 'Windows 应用' }
  return $progId
}

foreach ($ext in $exts) {
  $dot = ".$ext"
  $reg = 0
  if ($capProps -and ($capProps.PSObject.Properties.Name -contains $dot)) {
    $val = $capProps.$dot
    if ($val -like 'ViewRS.*') { $reg = 1 }
  }
  $progId = ''
  $ucl = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$dot\UserChoiceLatest\ProgId"
  if (Test-Path $ucl) {
    $progId = (Get-ItemProperty $ucl -ErrorAction SilentlyContinue).ProgId
  }
  if (-not $progId) {
    $uc = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$dot\UserChoice"
    if (Test-Path $uc) {
      $progId = (Get-ItemProperty $uc -ErrorAction SilentlyContinue).ProgId
    }
  }
  if (-not $progId) {
    $hkcuExt = "HKCU:\Software\Classes\$dot"
    if (Test-Path $hkcuExt) {
      $progId = (Get-ItemProperty $hkcuExt -ErrorAction SilentlyContinue).'(default)'
    }
  }
  if (-not $progId) {
    $hklmExt = "HKLM:\Software\Classes\$dot"
    if (Test-Path $hklmExt) {
      $progId = (Get-ItemProperty $hklmExt -ErrorAction SilentlyContinue).'(default)'
    }
  }
  $handler = Resolve-HandlerName $progId
  $isDef = if ($handler -eq 'ViewRS') { 1 } else { 0 }
  Write-Output "$ext`t$reg`t$isDef`t$handler"
}
"#;
    let out = run_powershell_hidden(script, &[("VIEWRS_ASSOC_EXTS", exts_csv)])?;
    Ok(parse_windows_inspect_output(&out, &supported))
}

#[cfg(target_os = "windows")]
fn apply_windows(selected: &BTreeSet<String>) -> Result<ApplyReport, String> {
    let exe_path = std::env::current_exe()
        .map_err(|err| format!("无法获取当前程序路径：{err}"))?
        .to_string_lossy()
        .into_owned();
    let all_csv = scanner::supported_extensions().join(",");
    let sel_csv = selected.iter().cloned().collect::<Vec<_>>().join(",");

    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$exe = $env:VIEWRS_ASSOC_EXE
$allExts = ($env:VIEWRS_ASSOC_ALL -split ',') | Where-Object { $_ -ne '' }
$selSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
foreach ($s in ($env:VIEWRS_ASSOC_SELECTED -split ',')) {
  if ($s -ne '') { [void]$selSet.Add($s) }
}

$capRoot = 'HKCU:\Software\ViewRS\Capabilities'
$capAssoc = Join-Path $capRoot 'FileAssociations'
New-Item -Path $capAssoc -Force | Out-Null
Set-ItemProperty -Path $capRoot -Name 'ApplicationName' -Value 'ViewRS'
Set-ItemProperty -Path $capRoot -Name 'ApplicationDescription' -Value '极简跨平台 GPU 加速图片查看器'
New-Item -Path 'HKCU:\Software\RegisteredApplications' -Force | Out-Null
Set-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name 'ViewRS' -Value 'Software\ViewRS\Capabilities'

$appCmdPath = 'HKCU:\Software\Classes\Applications\viewrs.exe\shell\open\command'
$appTypesPath = 'HKCU:\Software\Classes\Applications\viewrs.exe\SupportedTypes'
New-Item -Path $appCmdPath -Force | Out-Null
New-Item -Path $appTypesPath -Force | Out-Null
Set-ItemProperty -Path 'HKCU:\Software\Classes\Applications\viewrs.exe' -Name 'FriendlyAppName' -Value 'ViewRS'
Set-ItemProperty -Path $appCmdPath -Name '(default)' -Value "`"$exe`" `"%1`""

$regCount = 0
$unregCount = 0
$immDefCount = 0
$confirmCount = 0

foreach ($ext in $allExts) {
  $dot = ".$ext"
  $progId = "ViewRS.Image.$ext"
  $progKey = "HKCU:\Software\Classes\$progId"
  $openWith = "HKCU:\Software\Classes\$dot\OpenWithProgids"
  $extKey = "HKCU:\Software\Classes\$dot"

  if ($selSet.Contains($ext)) {
    $regCount++
    New-Item -Path (Join-Path $progKey 'DefaultIcon') -Force | Out-Null
    New-Item -Path (Join-Path $progKey 'shell\open\command') -Force | Out-Null
    Set-ItemProperty -Path $progKey -Name '(default)' -Value ("ViewRS " + $ext.ToUpperInvariant() + " 图像")
    $slug = switch ($ext.ToLowerInvariant()) {
      'jpg'  { 'jpg' }
      'jpeg' { 'jpg' }
      'png'  { 'png' }
      'webp' { 'webp' }
      'gif'  { 'gif' }
      'svg'  { 'svg' }
      'svgz' { 'svg' }
      'jxl'  { 'jxl' }
      'avif' { 'avif' }
      'tif'  { 'tiff' }
      'tiff' { 'tiff' }
      default { 'default' }
    }
    $resId = switch ($slug) {
      'jpg'  { 101 }
      'png'  { 102 }
      'webp' { 103 }
      'gif'  { 104 }
      'svg'  { 105 }
      'jxl'  { 106 }
      'avif' { 107 }
      'tiff' { 108 }
      default { 0 }
    }
    $exeDir = Split-Path -Parent $exe
    $portableIco = Join-Path (Join-Path $exeDir 'icons') "$slug.ico"
    $userIco = if ($env:APPDATA) { Join-Path (Join-Path (Join-Path $env:APPDATA 'ViewRS') 'icons') "$slug.ico" } else { '' }
    if (Test-Path $portableIco -PathType Leaf) {
      $iconVal = "`"$portableIco`",0"
    } elseif ($userIco -and (Test-Path $userIco -PathType Leaf)) {
      $iconVal = "`"$userIco`",0"
    } elseif ($resId -gt 0) {
      $iconVal = "`"$exe`",-$resId"
    } else {
      $iconVal = "`"$exe`",0"
    }
    Set-ItemProperty -Path (Join-Path $progKey 'DefaultIcon') -Name '(default)' -Value $iconVal
    Set-ItemProperty -Path (Join-Path $progKey 'shell\open\command') -Name '(default)' -Value "`"$exe`" `"%1`""
    if ($ext -ne 'svg' -and $ext -ne 'svgz') {
      $thumbKey = Join-Path $progKey 'ShellEx\{e357fccd-a995-4576-b01f-234630154e96}'
      New-Item -Path $thumbKey -Force | Out-Null
      Set-ItemProperty -Path $thumbKey -Name '(default)' -Value '{C7657C4A-9F68-40fa-A4DF-96BC08EB3551}'
    }

    Set-ItemProperty -Path $capAssoc -Name $dot -Value $progId
    New-Item -Path $openWith -Force | Out-Null
    Set-ItemProperty -Path $openWith -Name $progId -Value ''
    Set-ItemProperty -Path $appTypesPath -Name $dot -Value ''
    New-Item -Path $extKey -Force | Out-Null
    $curPerceived = (Get-ItemProperty -Path $extKey -Name 'PerceivedType' -ErrorAction SilentlyContinue).PerceivedType
    if (-not $curPerceived) {
      Set-ItemProperty -Path $extKey -Name 'PerceivedType' -Value 'image'
    }

    $ucProg = ''
    $ucl = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$dot\UserChoiceLatest\ProgId"
    if (Test-Path $ucl) { $ucProg = (Get-ItemProperty $ucl -ErrorAction SilentlyContinue).ProgId }
    if (-not $ucProg) {
      $uc = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$dot\UserChoice"
      if (Test-Path $uc) { $ucProg = (Get-ItemProperty $uc -ErrorAction SilentlyContinue).ProgId }
    }
    if (-not $ucProg) {
      New-Item -Path $extKey -Force | Out-Null
      Set-ItemProperty -Path $extKey -Name '(default)' -Value $progId
      $immDefCount++
    } elseif ($ucProg -like 'ViewRS.*' -or $ucProg -eq 'Applications\viewrs.exe') {
      $immDefCount++
    } else {
      $confirmCount++
    }
  } else {
    $unregCount++
    Remove-ItemProperty -Path $capAssoc -Name $dot -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path $openWith -Name $progId -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path $appTypesPath -Name $dot -ErrorAction SilentlyContinue
    if (Test-Path $extKey) {
      $cur = (Get-ItemProperty $extKey -ErrorAction SilentlyContinue).'(default)'
      if ($cur -eq $progId) {
        Remove-ItemProperty -Path $extKey -Name '(default)' -ErrorAction SilentlyContinue
      }
    }
    Remove-Item -Path $progKey -Recurse -Force -ErrorAction SilentlyContinue
  }
}

try {
  Add-Type -Namespace ViewRsShell -Name NativeNotify -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int wEventId, uint uFlags, System.IntPtr dwItem1, System.IntPtr dwItem2);' -ErrorAction SilentlyContinue
  [ViewRsShell.NativeNotify]::SHChangeNotify(0x08000000, 0, [System.IntPtr]::Zero, [System.IntPtr]::Zero)
} catch {}

Write-Output "RESULT`t$regCount`t$unregCount`t$immDefCount`t$confirmCount"
"#;

    let out = run_powershell_hidden(
        script,
        &[
            ("VIEWRS_ASSOC_EXE", exe_path),
            ("VIEWRS_ASSOC_ALL", all_csv),
            ("VIEWRS_ASSOC_SELECTED", sel_csv),
        ],
    )?;
    parse_windows_apply_output(&out)
}

#[cfg(target_os = "linux")]
fn inspect_linux() -> Vec<ExtensionStatus> {
    scanner::supported_extensions()
        .into_iter()
        .map(|ext| {
            let mime = mime_for_ext(ext);
            let handler = Command::new("xdg-mime")
                .args(["query", "default", mime])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                .filter(|s| !s.is_empty());
            let is_default = handler
                .as_deref()
                .is_some_and(|h| h.to_ascii_lowercase().contains("viewrs"));
            let current_handler = if is_default {
                "ViewRS".to_owned()
            } else {
                handler
                    .map(|h| h.trim_end_matches(".desktop").to_owned())
                    .unwrap_or_else(|| "未设置".to_owned())
            };
            ExtensionStatus {
                ext,
                format_label: format_label_for(ext),
                registered: is_default,
                is_default,
                current_handler,
            }
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn apply_linux(selected: &BTreeSet<String>) -> Result<ApplyReport, String> {
    let mut reg_count = 0usize;
    let mut mimes = BTreeSet::new();
    for ext in selected {
        mimes.insert(mime_for_ext(ext));
        reg_count += 1;
    }
    for mime in mimes {
        let status = Command::new("xdg-mime")
            .args(["default", "viewrs.desktop", mime])
            .status()
            .map_err(|err| format!("调用 xdg-mime 失败：{err}"))?;
        if !status.success() {
            return Err(format!("xdg-mime 设置 {mime} 失败"));
        }
    }
    let total = scanner::supported_extensions().len();
    Ok(ApplyReport {
        registered_count: reg_count,
        unregistered_count: total.saturating_sub(reg_count),
        immediate_default_count: reg_count,
        needs_os_confirm_count: 0,
    })
}

#[cfg(target_os = "macos")]
fn inspect_macos() -> Vec<ExtensionStatus> {
    scanner::supported_extensions()
        .into_iter()
        .map(|ext| ExtensionStatus {
            ext,
            format_label: format_label_for(ext),
            registered: false,
            is_default: false,
            current_handler: "请在访达设置".to_owned(),
        })
        .collect()
}

/// Windows 资源管理器缩略图格式分组定义。
#[cfg(any(target_os = "windows", test))]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone, Copy)]
pub struct ThumbFormatGroup {
    pub id: &'static str,
    pub label: &'static str,
    pub exts: &'static [&'static str],
}

/// 扩展与专业格式（系统默认无缩略图或大图易失败，推荐开启）。
#[cfg(any(target_os = "windows", test))]
pub const THUMB_EXTENDED_GROUPS: &[ThumbFormatGroup] = &[
    ThumbFormatGroup {
        id: "jxl",
        label: "JXL",
        exts: &["jxl"],
    },
    ThumbFormatGroup {
        id: "svg",
        label: "SVG",
        exts: &["svg"],
    },
    ThumbFormatGroup {
        id: "svgz",
        label: "SVGZ",
        exts: &["svgz"],
    },
    ThumbFormatGroup {
        id: "tiff",
        label: "TIFF",
        exts: &["tif", "tiff"],
    },
    ThumbFormatGroup {
        id: "ico",
        label: "ICO",
        exts: &["ico"],
    },
    ThumbFormatGroup {
        id: "tga",
        label: "TGA",
        exts: &["tga"],
    },
    ThumbFormatGroup {
        id: "pnm",
        label: "PNM",
        exts: &["pnm", "ppm", "pgm", "pbm"],
    },
    ThumbFormatGroup {
        id: "qoi",
        label: "QOI",
        exts: &["qoi"],
    },
    // 相机 RAW：缩略图扩展提取内嵌 JPEG 预览图（系统默认多无此能力）。
    ThumbFormatGroup {
        id: "raw",
        label: "RAW",
        exts: raw_preview::RAW_EXTENSIONS,
    },
];

/// 系统常见格式（可选使用 ViewRS 接管系统原生缩略图）。
#[cfg(any(target_os = "windows", test))]
pub const THUMB_COMMON_GROUPS: &[ThumbFormatGroup] = &[
    ThumbFormatGroup {
        id: "jpg",
        label: "JPG",
        exts: &["jpg", "jpeg"],
    },
    ThumbFormatGroup {
        id: "png",
        label: "PNG",
        exts: &["png"],
    },
    ThumbFormatGroup {
        id: "webp",
        label: "WebP",
        exts: &["webp"],
    },
    ThumbFormatGroup {
        id: "gif",
        label: "GIF",
        exts: &["gif"],
    },
    ThumbFormatGroup {
        id: "bmp",
        label: "BMP",
        exts: &["bmp"],
    },
];

/// 返回缩略图扩展支持的全部扩展名集合。
#[cfg(any(target_os = "windows", test))]
#[must_use]
pub fn all_thumbnail_extensions() -> BTreeSet<String> {
    THUMB_EXTENDED_GROUPS
        .iter()
        .chain(THUMB_COMMON_GROUPS.iter())
        .flat_map(|g| g.exts.iter().map(|ext| (*ext).to_owned()))
        .collect()
}

/// 返回推荐开启的缩略图扩展名集合（仅扩展与专业格式）。
#[cfg(any(target_os = "windows", test))]
#[must_use]
pub fn recommended_thumbnail_extensions() -> BTreeSet<String> {
    THUMB_EXTENDED_GROUPS
        .iter()
        .flat_map(|g| g.exts.iter().map(|ext| (*ext).to_owned()))
        .collect()
}

/// ViewRS Windows 资源管理器缩略图扩展 DLL 文件名与 CLSID。
#[cfg(target_os = "windows")]
pub const THUMB_PROVIDER_DLL_NAME: &str = "viewrs_thumb.dll";
#[cfg(target_os = "windows")]
const THUMB_PROVIDER_CLSID: &str = "{6C8F4B2A-9D1E-4A3F-B7C5-8E2D1F0A9B34}";

/// 查找可用的 `viewrs_thumb.dll`（优先当前 `viewrs.exe` 同级目录）。
#[cfg(target_os = "windows")]
#[must_use]
pub fn thumbnail_provider_dll_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(THUMB_PROVIDER_DLL_NAME);
        if sibling.is_file() {
            return Some(sibling);
        }
        // 本地开发运行 target\release\viewrs.exe 时兼容独立构建的扩展 DLL。
        if let Some(root) = dir.parent().and_then(|p| p.parent()) {
            let dev_dll = root
                .join("crates")
                .join("viewrs-thumb")
                .join("target")
                .join("release")
                .join(THUMB_PROVIDER_DLL_NAME);
            if dev_dll.is_file() {
                return Some(dev_dll);
            }
        }
    }
    None
}

/// 静默刷新已注册的 `ViewRS.Image.*` 的 `DefaultIcon`（供版本升级后自动切换双层格式图标，不改动未选格式或 `UserChoice`）。
#[cfg(target_os = "windows")]
pub fn refresh_existing_default_icons() -> Result<(), String> {
    let exe_path = std::env::current_exe()
        .map_err(|err| format!("无法获取当前程序路径：{err}"))?
        .to_string_lossy()
        .into_owned();
    let all_csv = scanner::supported_extensions().join(",");
    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$exe = $env:VIEWRS_ASSOC_EXE
$allExts = ($env:VIEWRS_ASSOC_ALL -split ',') | Where-Object { $_ -ne '' }
$exeDir = Split-Path -Parent $exe
$changed = $false
foreach ($ext in $allExts) {
  $progKey = "HKCU:\Software\Classes\ViewRS.Image.$ext"
  if (-not (Test-Path $progKey)) { continue }
  $slug = switch ($ext.ToLowerInvariant()) {
    'jpg'  { 'jpg' }
    'jpeg' { 'jpg' }
    'png'  { 'png' }
    'webp' { 'webp' }
    'gif'  { 'gif' }
    'svg'  { 'svg' }
    'svgz' { 'svg' }
    'jxl'  { 'jxl' }
    'avif' { 'avif' }
    'tif'  { 'tiff' }
    'tiff' { 'tiff' }
    default { 'default' }
  }
  $resId = switch ($slug) {
    'jpg'  { 101 }
    'png'  { 102 }
    'webp' { 103 }
    'gif'  { 104 }
    'svg'  { 105 }
    'jxl'  { 106 }
    'avif' { 107 }
    'tiff' { 108 }
    default { 0 }
  }
  $portableIco = Join-Path (Join-Path $exeDir 'icons') "$slug.ico"
  $userIco = if ($env:APPDATA) { Join-Path (Join-Path (Join-Path $env:APPDATA 'ViewRS') 'icons') "$slug.ico" } else { '' }
  if (Test-Path $portableIco -PathType Leaf) {
    $iconVal = "`"$portableIco`",0"
  } elseif ($userIco -and (Test-Path $userIco -PathType Leaf)) {
    $iconVal = "`"$userIco`",0"
  } elseif ($resId -gt 0) {
    $iconVal = "`"$exe`",-$resId"
  } else {
    $iconVal = "`"$exe`",0"
  }
  $iconSubKey = "HKEY_CURRENT_USER\Software\Classes\ViewRS.Image.$ext\DefaultIcon"
  $cur = (Get-ItemProperty -Path (Join-Path $progKey 'DefaultIcon') -Name '(default)' -ErrorAction SilentlyContinue).'(default)'
  if ($cur -ne $iconVal) {
    [Microsoft.Win32.Registry]::SetValue($iconSubKey, '', $iconVal)
    $changed = $true
  }
}
if ($changed) {
  try {
    Add-Type -Namespace ViewRsIconNotify -Name NativeNotify -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int wEventId, uint uFlags, System.IntPtr dwItem1, System.IntPtr dwItem2);' -ErrorAction SilentlyContinue
    [ViewRsIconNotify.NativeNotify]::SHChangeNotify(0x08000000, 0, [System.IntPtr]::Zero, [System.IntPtr]::Zero)
  } catch {}
}
"#;
    let _ = run_powershell_hidden(
        script,
        &[
            ("VIEWRS_ASSOC_EXE", exe_path),
            ("VIEWRS_ASSOC_ALL", all_csv),
        ],
    )?;
    Ok(())
}

/// 批量查询当前 `HKCU` 下已指向 ViewRS 缩略图扩展的扩展名集合。
#[cfg(target_os = "windows")]
#[must_use]
pub fn inspect_thumbnail_provider_extensions() -> BTreeSet<String> {
    let all_csv = all_thumbnail_extensions()
        .into_iter()
        .collect::<Vec<_>>()
        .join(",");
    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$clsid = $env:VIEWRS_THUMB_CLSID
$inproc = "HKCU:\Software\Classes\CLSID\$clsid\InprocServer32"
if (-not (Test-Path $inproc)) { exit 0 }
$exts = ($env:VIEWRS_THUMB_ALL -split ',') | Where-Object { $_ -ne '' }
foreach ($ext in $exts) {
  $k = "HKCU:\Software\Classes\.$ext\ShellEx\{e357fccd-a995-4576-b01f-234630154e96}"
  if (Test-Path $k) {
    $v = (Get-ItemProperty -Path $k -ErrorAction SilentlyContinue).'(default)'
    if ($v -and $v.Equals($clsid, [System.StringComparison]::OrdinalIgnoreCase)) {
      Write-Output $ext
    }
  }
}
"#;
    let Ok(out) = run_powershell_hidden(
        script,
        &[
            ("VIEWRS_THUMB_CLSID", THUMB_PROVIDER_CLSID.to_owned()),
            ("VIEWRS_THUMB_ALL", all_csv),
        ],
    ) else {
        return BTreeSet::new();
    };
    out.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// 按用户勾选的扩展名集合增量注册或注销 ViewRS Windows 资源管理器缩略图扩展（免管理员权限）。
///
/// 仅清理归属本 DLL 的键值，不会误删其他第三方缩略图处理器。
#[cfg(target_os = "windows")]
pub fn apply_thumbnail_provider_extensions(selected: &BTreeSet<String>) -> Result<(), String> {
    let all_exts = all_thumbnail_extensions();
    let valid_selected: BTreeSet<String> = selected
        .iter()
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|s| all_exts.contains(s))
        .collect();

    let dll_str = if !valid_selected.is_empty() {
        let dll = thumbnail_provider_dll_path()
            .ok_or_else(|| format!("未找到同级目录的 {THUMB_PROVIDER_DLL_NAME}"))?;
        dll.to_str()
            .ok_or_else(|| "缩略图扩展路径包含无效字符".to_owned())?
            .to_owned()
    } else {
        String::new()
    };

    let all_csv = all_exts.into_iter().collect::<Vec<_>>().join(",");
    let sel_csv = valid_selected.into_iter().collect::<Vec<_>>().join(",");

    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$clsid = $env:VIEWRS_THUMB_CLSID
$dll = $env:VIEWRS_THUMB_DLL
$allExts = ($env:VIEWRS_THUMB_ALL -split ',') | Where-Object { $_ -ne '' }
$selSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
foreach ($s in ($env:VIEWRS_THUMB_SELECTED -split ',')) {
  if ($s -ne '') { [void]$selSet.Add($s) }
}

$clsidKey = "HKCU:\Software\Classes\CLSID\$clsid"
$inprocKey = Join-Path $clsidKey 'InprocServer32'
$changed = $false
if ($selSet.Count -gt 0) {
  if (-not (Test-Path $inprocKey)) {
    [void](New-Item -Path $inprocKey -Force)
  }
  $curDesc = (Get-ItemProperty -Path $clsidKey -Name '(default)' -ErrorAction SilentlyContinue).'(default)'
  if ($curDesc -ne 'ViewRS Thumbnail Provider') {
    [Microsoft.Win32.Registry]::SetValue("HKEY_CURRENT_USER\Software\Classes\CLSID\$clsid", '', 'ViewRS Thumbnail Provider')
    $changed = $true
  }
  $curDll = (Get-ItemProperty -Path $inprocKey -Name '(default)' -ErrorAction SilentlyContinue).'(default)'
  if ($curDll -ne $dll) {
    [Microsoft.Win32.Registry]::SetValue("HKEY_CURRENT_USER\Software\Classes\CLSID\$clsid\InprocServer32", '', $dll)
    [Microsoft.Win32.Registry]::SetValue("HKEY_CURRENT_USER\Software\Classes\CLSID\$clsid\InprocServer32", 'ThreadingModel', 'Apartment')
    $changed = $true
  }
}

foreach ($ext in $allExts) {
  $subKey = "Software\Classes\.$ext\ShellEx\{e357fccd-a995-4576-b01f-234630154e96}"
  $extKey = "HKCU:\$subKey"
  if ($selSet.Contains($ext)) {
    $cur = if (Test-Path $extKey) { (Get-ItemProperty -Path $extKey -ErrorAction SilentlyContinue).'(default)' } else { $null }
    if (-not ($cur -and $cur.Equals($clsid, [System.StringComparison]::OrdinalIgnoreCase))) {
      [Microsoft.Win32.Registry]::SetValue("HKEY_CURRENT_USER\$subKey", '', $clsid)
      $changed = $true
    }
  } else {
    if (Test-Path $extKey) {
      $cur = (Get-ItemProperty -Path $extKey -ErrorAction SilentlyContinue).'(default)'
      if ($cur -and $cur.Equals($clsid, [System.StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -Path $extKey -Recurse -Force -ErrorAction SilentlyContinue
        $changed = $true
      }
    }
  }
}

if ($selSet.Count -eq 0 -and (Test-Path $clsidKey)) {
  Remove-Item -Path $clsidKey -Recurse -Force -ErrorAction SilentlyContinue
  $changed = $true
}

if ($changed) {
  try {
    Add-Type -Namespace ViewRsThumbNotify -Name NativeNotify -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int wEventId, uint uFlags, System.IntPtr dwItem1, System.IntPtr dwItem2);' -ErrorAction SilentlyContinue
    [ViewRsThumbNotify.NativeNotify]::SHChangeNotify(0x08000000, 0, [System.IntPtr]::Zero, [System.IntPtr]::Zero)
  } catch {}
}
"#;

    let _ = run_powershell_hidden(
        script,
        &[
            ("VIEWRS_THUMB_CLSID", THUMB_PROVIDER_CLSID.to_owned()),
            ("VIEWRS_THUMB_DLL", dll_str),
            ("VIEWRS_THUMB_ALL", all_csv),
            ("VIEWRS_THUMB_SELECTED", sel_csv),
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_supported_strips_unknown_and_normalizes_extensions() {
        let mut input = BTreeSet::new();
        input.insert(".JPG".to_owned());
        input.insert("png".to_owned());
        input.insert("exe".to_owned());
        input.insert("mp4".to_owned());
        input.insert("heic".to_owned());

        let filtered = filter_supported(&input);
        assert!(filtered.contains("jpg"));
        assert!(filtered.contains("png"));
        assert!(!filtered.contains("exe"));
        assert!(!filtered.contains("mp4"));
        assert!(!filtered.contains("heic"));
    }

    #[test]
    fn common_extensions_is_subset_of_supported() {
        let supported = all_supported_extensions();
        let common = common_extensions();
        assert!(!common.is_empty());
        assert!(common.is_subset(&supported));
    }

    #[test]
    fn thumbnail_format_groups_cover_extended_and_common_without_overlap() {
        let extended = recommended_thumbnail_extensions();
        let all = all_thumbnail_extensions();
        assert!(extended.contains("jxl"));
        assert!(extended.contains("svg"));
        assert!(extended.contains("tiff"));
        // 相机 RAW 归入推荐开启的扩展分组（内嵌预览图缩略图）。
        assert!(extended.contains("cr3"));
        assert!(extended.contains("nef"));
        assert!(extended.contains("dng"));
        assert!(!extended.contains("jpg"));
        assert!(all.contains("jpg"));
        assert!(all.contains("png"));
        assert!(all.contains("webp"));
        assert!(all.contains("gif"));
        assert!(all.contains("bmp"));
        assert_eq!(all.len(), 18 + raw_preview::RAW_EXTENSIONS.len());
    }

    #[test]
    fn parses_windows_inspect_and_apply_outputs() {
        let raw = "jpg\t1\t0\t照片\npng\t1\t1\tViewRS\njxl\t0\t0\t未设置\n";
        let rows = parse_windows_inspect_output(raw, &["jpg", "png", "jxl"]);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].registered && !rows[0].is_default && rows[0].current_handler == "照片");
        assert!(rows[1].registered && rows[1].is_default && rows[1].current_handler == "ViewRS");
        assert!(!rows[2].registered && !rows[2].is_default && rows[2].current_handler == "未设置");

        let report = parse_windows_apply_output("some log\nRESULT\t8\t10\t3\t5\n")
            .expect("should parse RESULT line");
        assert_eq!(
            report,
            ApplyReport {
                registered_count: 8,
                unregistered_count: 10,
                immediate_default_count: 3,
                needs_os_confirm_count: 5,
            }
        );
    }

    #[test]
    fn disk_cache_roundtrip_and_24h_expiry() {
        let items = vec![
            ExtensionStatus {
                ext: "jpg",
                format_label: "JPEG",
                registered: true,
                is_default: false,
                current_handler: "照片".to_owned(),
            },
            ExtensionStatus {
                ext: "png",
                format_label: "PNG",
                registered: true,
                is_default: true,
                current_handler: "ViewRS".to_owned(),
            },
        ];
        let raw = format_cache_content(1_000_000, &items);
        let fresh = parse_cache_content(&raw, 1_000_000 + 3600, ASSOC_CACHE_TTL, &["jpg", "png"]);
        assert_eq!(fresh, Some(items));
        let expired = parse_cache_content(
            &raw,
            1_000_000 + ASSOC_CACHE_TTL.as_secs() + 1,
            ASSOC_CACHE_TTL,
            &["jpg", "png"],
        );
        assert!(expired.is_none());
    }
}
