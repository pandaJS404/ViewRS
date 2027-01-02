# ViewRS 项目开发与发版规则（AGENTS.md）

本文件定义 ViewRS（Rust 2024 + GPUI 0.3.0，MIT License）的日常开发、更新维护与发版检查规范。所有协作开发与 AI 代理在修改代码、更新文档或执行发版时均须遵循。

---

## 一、日常开发与更新规则

### 1. 代码安全与质量红线
- **禁止**在生产代码中引入 `catch_unwind`、`.unwrap()`、`LiteralPath` 或 shell 字符串拼接（调用外部命令统一使用参数数组）；`unsafe` 仅允许严格隔离在 `src/win32_window.rs`（Windows 窗口定位/DWM FFI，且须逐处附 `// SAFETY:` 注释），其余业务代码严禁 `unsafe`。
- 每次改动合并前必须通过：
  - `cargo fmt --check`
  - `cargo clippy --all-targets --offline -- -D warnings`
  - `cargo test --offline`
- **跨平台测试注意**：`src/updater.rs` 等与平台/架构相关的单元测试必须覆盖 Windows x64、macOS arm64、macOS x64（`macos-15-intel` CI）与 Linux x64，避免仅在单平台通过。
- **Windows 环境注意**：
  - 本地验证时如需重建并重启应用，**仅允许**按精确路径操作工作区 `target\release\viewrs.exe`，严禁停止或覆盖用户已安装的 `AppData\Local\Programs\ViewRS\viewrs.exe`。
  - PowerShell 5.1 不支持 `&&` / `||`，请用 `;` 并检查 `$LASTEXITCODE`。
  - 通过 GitHub CLI 发布含反引号或中文的评论时，优先使用 UTF-8 无 BOM 文件与 `--body-file` / `-F body=@file`，避免 PowerShell 双引号转义吞字。

### 2. UI / 交互 / 文案 / 动效约定
- **动效规范**：涉及缩放、悬浮工具栏、缩略图条、侧栏、HUD 或幻灯片过渡时，必须遵循 `.agents/skills/viewrs-gpui-motion/SKILL.md`（手动切图、冷启动、双指捏合严禁加拖慢动画）。
- **弹窗布局规范**：所有模态弹窗统一采用三段式弹性骨架（Backdrop 加 `p_4`；Card 用 `w_full().max_w(...).h_full().max_h(...)`；Header/Footer 加 `flex_shrink_0` 保持常驻可见；Body 用 `flex_1().min_h_0().overflow_hidden()`），且严禁内外层嵌套双重 `overflow_y_scroll()`。
- **多语言同步（i18n）**：所有新增 UI 文案必须在 `src/i18n/keys.rs` 的 `TextKey` 中添加键，并同步补齐 `en_us.rs` / `zh_cn.rs` / `zh_tw.rs` / `ja_jp.rs` / `ru_ru.rs` 五语言文案；静态文案统一通过 `locale.t(TextKey::...)` 查表，动态格式化文案统一封装为 `src/i18n/mod.rs` 的 `Locale::fmt_*` 方法。
  - **例外**：`设置 → 关于与更新` 页的软件简介副标题保持**中文主位、英文辅位**固定显示，不随语言切换。
- **设置项持久化**：新增偏好项时同步更新 `AppSettings`、`Default`、`to_ini()`、`from_ini()`（未知/非法值安全回退默认值）及序列化单元测试。
- **性能保护**：目录扫描等热路径保持按需读取；默认名称/扩展名排序禁止触发额外磁盘 `stat`。
- **文档约束**：**不要**在各语言 README 中写冗长的硬件配置/跑分测试脚注。

### 3. 更新机制与 Cloudflare 镜像约束
- 应用更新采用双源回退：**优先请求 GitHub Releases**（短超时连接探测），不可达或超时时自动回退至 Cloudflare Worker 边缘缓存镜像 `https://dl.942159879.xyz/latest.json`（5 分钟缓存 + WAF 单 IP 限流），以节省 CF 免费额度。
- 严格保留受信任 HTTPS 主机白名单（`is_trusted_update_url`）与纯 Rust SHA-256 强制校验。
- 更新功能/默认行为（如自动检查频率、镜像地址）变更时，必须同步更新 5 份 README 与 `src/updater.rs` 顶部注释，避免文案与实现脱节。

### 4. 提交与操作边界
- **未经用户明确要求或确认，禁止擅自 `git commit`、`git push`、打 tag、发版或关闭 GitHub Issues。**
- 多项独立改动按功能分批提交，提交信息清晰说明影响范围与关联 Issue（如 `refs #24`）。
- 推送 GitHub 若遇默认 SSH 端口不稳定，使用：
  `ssh -o Hostname=ssh.github.com -o Port=443 -o StrictHostKeyChecking=accept-new`

---

## 二、发版前必查文档与版本号

每次发布新版本 `vx.y.z` 前，逐项检查并更新：

1. **`Cargo.toml`**：修改 `version = "x.y.z"`（应用标题、关于页、`CURRENT_VERSION` 与 Windows exe 版本信息均源于此）。
2. **`Cargo.lock`**：执行 `cargo check --offline` 或 `cargo test --offline` 同步 `viewrs` 包版本并一并提交。
3. **`CHANGELOG.md`**：在顶部新增 `## [vx.y.z] - YYYY-MM-DD` 章节。
   - 必须准确编写面向用户的中文条目——**应用内升级弹窗、Cloudflare `/latest.json` 镜像与 `.github/scripts/build_release_notes.py` 均直接解析此文件**。
4. **5 份语言 README**（有新功能、快捷键变更、设置项新增或行为调整时必须同步）：
   - `README.md`（简体中文，含项目结构目录说明）
   - `README.en.md`
   - `README.zh-TW.md`
   - `README.ja.md`
   - `README.ru.md`
5. **按需检查的辅助文档**：
   - `THIRD_PARTY_NOTICES.md`：新增或更换第三方依赖/许可证时更新。
   - `TESTING.md`：测试或验收流程变更时更新。
   - `src/app/shortcuts.rs`：新增/调整快捷键时更新（并核对 README 快捷键说明）。
   - `docs/images/`、`docs/promo/`：UI 有明显改版且旧截图失真时更新。
   - `CONTRIBUTING.md` / `SECURITY.md` / `LICENSE`：仅协作/安全策略变更时更新。

> *注：`packaging/windows/ViewRS.iss`、`packaging/windows/ViewRS.wxs`、`packaging/macos/package-dmg.sh` 与 `packaging/linux/package-deb.sh` 的版本号均由 `.github/workflows/release.yml` 根据 Git Tag 自动传入，无需手动修改。*

---

## 三、发版执行与发版后收尾清单

### 发版前验证与推送
- [ ] 通过 `cargo fmt --check`、静态安全检查、`cargo clippy --all-targets --offline -- -D warnings`、`cargo test --offline`。
- [ ] 重大改动或 UI 改动已完成本地 `cargo build --release --offline` 实机检查。
- [ ] 工作区无未追踪临时文件；改动与版本更新已提交并核对 `git log`。
- [ ] 创建带注释标签并推送：`git tag -a vx.y.z -m "Release vx.y.z"` && `git push origin main vx.y.z`。

### 自动构建核对（`.github/workflows/release.yml`）
- [ ] `windows-latest`、`ubuntu-latest`、`macos-15-intel`（含 `arm64` 交叉编译）全部成功。
- [ ] `Publish GitHub Release` 成功上传 **9 个安装包 + 9 个 `.sha256` 校验文件**（便携压缩包均已包含 `README.md` / `README.en.md` / `README.zh-TW.md` / `README.ja.md` / `README.ru.md`）。
- [ ] GitHub Release Notes 已由 `.github/scripts/build_release_notes.py` 自动填入：直接下载表、SmartScreen / macOS `xattr -cr` 首次启动提示、`.sha256` 说明及 `CHANGELOG.md` 对应中文更新内容。

### 发版后收尾
- [ ] 确认 `https://dl.942159879.xyz/latest.json`（5 分钟缓存刷新后）已返回新版本 `tag_name` 与有效更新说明，且安装包与 `.sha256` 可访问。
- [ ] 回复并关闭本版修复的 GitHub Issues（注明合入版本并提醒更新验证）。
- [ ] **Homebrew tap（`pandaJS404/homebrew-tap` 的 `Casks/viewrs.rb`）**：若仓库 Secret `HOMEBREW_TAP_TOKEN`（仅授权 `homebrew-tap` 的 `Contents: Read and write` Fine-grained PAT）已配置，`.github/workflows/release.yml` 会在 Release 发布成功后自动更新版本号与 `arm64`/`x64` SHA-256；未配置则需手动同步。
- [ ] **Winget（`microsoft/winget-pkgs` 的 `manifests/p/pandaJS404/ViewRS/<x.y.z>/`）**：每次发版后基于 `pandaJS404/winget-pkgs` fork 新建分支 `pandaJS404.ViewRS-<x.y.z>`，通过 GitHub API（免克隆超大仓库）上传 `version` / `installer` / `locale.en-US` / `locale.zh-CN` 4 个 YAML 清单并向 `microsoft/winget-pkgs` 提交版本更新 PR（更新 `PackageVersion`、`DisplayName`、`InstallerUrl`、**大写** `InstallerSha256`、`FileExtensions` 及中英文 `ReleaseNotes` / `ReleaseNotesUrl`）。
- [ ] **Scoop（`ScoopInstaller/Extras`）**：合并后同步检查/更新 `bucket/viewrs.json`（已配 `checkver`/`autoupdate`）。
- [ ] 如为重要版本，按需同步社区动态（小众软件 / 开源中国 / 酷安等）。
