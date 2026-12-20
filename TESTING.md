# ViewRS v0.2.14 验收与检查指南

本文档覆盖 **ViewRS v0.2.14** 的本地静态检查命令、核心模块源码审查要点、Windows 实机验收清单（Checklist）、问题反馈最小模板以及推送 GitHub 前的合规与体积核对项。

---

## 1. 代码静态检查与单元测试

在项目根目录（含 `Cargo.toml`）依次执行以下命令：

```powershell
# 1) 快速类型检查（不生成最终可执行文件）
cargo check

# 2) 运行全部单元测试（含 print.rs / viewer.rs / cache.rs 等）
cargo test

# 3) 运行单元测试并打印 stdout / 调试信息
cargo test -- --nocapture

# 4) Clippy 静态审查（覆盖主程序、测试与所有目标）
cargo clippy --all-targets

# 5) 检查代码格式是否符合 rustfmt.toml
cargo fmt --check

# 6) 构建 Release 可执行文件（已内置 thin LTO / strip / panic=abort）
cargo build --release
```

### 快速关键词检查（PowerShell）

确保代码零 `unsafe`、零 `catch_unwind`、无旧参数 `-LiteralPath`、无禁用旧文案「连廊」：

```powershell
Select-String -Path "src\*.rs" -Pattern "unsafe\s*\{|catch_unwind|LiteralPath|连廊"
```

如需一并排查潜在 panic 点（如生产代码中的 `.unwrap(`）：

```powershell
Select-String -Path "src\*.rs" -Pattern "unwrap\("
```

> 理想结果：第一条关键词检查应为 **0 命中**；`unwrap(` 如出现，应确认仅位于 `#[cfg(test)]` 单元测试块内。

---

## 2. 关键模块源码审查要点

| 文件 | 重点审查位置与约束 |
| --- | --- |
| `src/app.rs` | - **顶栏左上角图标**：`id("app-logo")` 使用 `img("app-icon.png").w(px(20.0)).h(px(20.0)).flex_shrink_0()`，悬停 Tooltip 显示 `ViewRS`，无纯文字 `ViewRS`。<br>- **事件防冒泡**：`top-bar`、`bottom-status-bar`、`filmstrip`、`info-overlay`、`toast-pill` 以及三个缩放按钮（`zoom-out-btn` / `zoom-toggle-btn` / `zoom-in-btn`）均应绑定 `.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())`，防止连点 `−` / `+` 透传触发 `viewrs-root` 双击 `toggle_fit_actual()`。<br>- **底栏三段稳定布局**：`left_group` 为 `flex_1 min_w_0`；`center_group` 为 `flex_shrink_0`（`status_label` 带 `min_w(px(48.0)).whitespace_nowrap()`）；`right_group` 为 `flex_1 min_w(px(120.0))`，内部缩放子组显式 `flex_shrink_0()`，百分比按钮锁定 `w(px(56.0)).overflow_hidden().whitespace_nowrap()` 且 `minus.svg` / `plus.svg` 带 `flex_shrink_0()`。<br>- **实时画布尺寸**：`set_fit_window`、`set_actual_size`、`toggle_fit_actual`、`zoom_center` 调用前均刷新 `self.viewport_size = self.stage_size(window)`。<br>- **Toast 自动消失**：`toast_seq: u64` 递增防串扰；`show_toast` 使用 `cx.spawn` + `cx.background_executor().timer(...)`（普通 `2800ms`、错误 `4500ms`）；支持点击气泡调用 `clear_toast` 关闭；`sanitize_toast_message` 清洗为单行（最多 96 字符）并限制 `max_w(px(560.0)).truncate()`。<br>- **默认状态**：`show_filmstrip` 初始值为 `false`。 |
| `src/print.rs` | - `build_windows_print_command` 必须使用 `-FilePath $env:VIEWRS_PRINT_PATH -Verb Print`（**严禁** `-LiteralPath`），并前置 `[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8;` 防止中文 Windows stderr GBK 乱码。<br>- 所有外部命令通过 `.env(...)` 或 `.arg(...)` 传参，零 shell 字符串拼接。<br>- PowerShell 失败时回退 `build_windows_mspaint_print_command`（`mspaint.exe /p <path>`）。<br>- 错误文本经 `first_line_error` 提取首行并截断（最多 120 字符）。 |
| `src/assets.rs` | - `ICON_ENTRIES` 通过 `include_bytes!` 内嵌全部 21 个 Lucide 24×24 SVG 与 `("app-icon.png", include_bytes!("../assets/icon.png"))`。<br>- Windows 单文件 `.exe` 独立运行不依赖外部 `assets/` 目录。 |
| `build.rs` | - 仅在 `cfg(windows)` 构建时调用 `winresource` 将 `assets/icon.ico`（16/24/32/48/64/128/256 七帧 32-bit 透明底）嵌入 `viewrs.exe`；macOS / Linux 自动忽略。 |
| `Cargo.toml` | - `gpui = "=0.3.0"` 与 `gpui_platform = "=0.3.0"` 精确锁定版本。<br>- 按 **MITNC-1.0** 规范仅填写 `license-file = "LICENSE"`，**不填写** `license` 字段。<br>- `[profile.release]` 已配置 `opt-level = 3`、`lto = "thin"`、`codegen-units = 1`、`strip = "symbols"`、`panic = "abort"`。 |
| `LICENSE` | - 推送公开仓库前核对是否为 MITNC-1.0 官方原文完整拷贝（无擅自删改段落）。 |

---

## 3. v0.2.14 实机验收清单（Windows）

### 本次核心修复验收

- [ ] **顶栏左上角图标**：深色与浅色主题下均显示清晰的透明底方案 B（Rust 齿轮 + 双色山日）小图标（`20×20`），无纯文字 `ViewRS`，悬停时出现 `ViewRS` Tooltip，与右侧工具栏图标垂直居中对齐。
- [ ] **任务栏图标与透明底**：任务栏及 Alt+Tab 中图标为 100% 透明底（无黑框/白毛边），在米色、浅色与深色任务栏上均锐利醒目。
- [ ] **右下角缩放控件稳定性**：
  - [ ] 从 `10%` → `29%` → `64%` → `100%` → `1000%` 切换时，`−` 与 `+` 按钮位置纹丝不动，无左右跳动。
  - [ ] 连续快速点击 `+` 或 `−`（模拟双击速度）时，倍率按步进平滑变化，**不会**突然跳回 `100%` 或 `FitWindow`。
  - [ ] 点击百分比按钮在 `100%` 与适应窗口之间准确切换。
  - [ ] 缩放后窄窗口与宽窗口下，底栏左/中/右三段不互相挤压抖动。
- [ ] **Toast 自动消失与截断**：
  - [ ] 普通提示（如旋转、复制、切换幻灯片）约 **2.8 秒**后自动消失，无需晃动鼠标或按 `Esc`。
  - [ ] 错误提示约 **4.5 秒**后自动消失；连续触发新提示时不会被旧定时器提前误清。
  - [ ] 点击底部提示气泡可立即关闭；按 `Esc` 也可关闭当前可见提示。
  - [ ] 触发长/多行报错时，气泡保持单行截断（最大宽度 `560px`），不会撑成半屏大黑块。
- [ ] **Windows 原生打印**：
  - [ ] 普通英文路径图片（`.png` / `.jpg`）点击打印或 `Ctrl+P` 可正常唤起系统打印对话框或通过 `mspaint.exe /p` 回退发送，无 `-LiteralPath` 参数错误。
  - [ ] 包含**中文与空格**路径的图片打印正常。
  - [ ] 即使打印失败，Toast 报错也为可读 UTF-8 中文单行文本，无 `` 乱码菱形问号。

### 回归检查项

- [ ] 启动打开单图或多图目录时，底部缩略图条默认**收起**（`show_filmstrip = false`），按 `G` 或点击左下角图标可正常展开/收起。
- [ ] 顶栏与底栏所有图标按钮悬停均显示中文 Tooltip 及对应快捷键。
- [ ] 顶栏 `1:1 / 适应窗口` 使用独立 `actual-size.svg` 图标，与最右侧 `maximize.svg` 全屏图标一眼可辨。
- [ ] 非全屏状态下右上角窗口三键（最小化 `—` / 最大化 `□` / 关闭 `×`）在深色与浅色主题下均清晰居中，点击响应正确。
- [ ] 空状态左上角无重复文件名/百分比，主次按钮（实心 `打开图片…` / 线框 `打开文件夹…`）层次清晰。
- [ ] 放大后拖拽偏离中心，再连续缩小至宽高 ≤ 视口时，图片逐轴严格归零居中，不歪向一侧。
- [ ] 按 `R` / `Shift+R` 旋转后宽高交换正确，自动满框适应居中。
- [ ] 按 `F11` 进入全屏后背景为纯黑 `#000000`，画面四边零额外边距；按 `Esc` / `F11` 正常退出。

### Windows 任务栏旧图标缓存刷新步骤

如升级后任务栏仍显示旧版图标（Windows Explorer 缓存所致），可在 PowerShell / CMD 中执行：

```powershell
taskkill /f /im explorer.exe
del /a /q "$env:LOCALAPPDATA\IconCache.db"
del /a /q "$env:LOCALAPPDATA\Microsoft\Windows\Explorer\iconcache_*.db"
start explorer.exe
```

> 若仍未刷新，请取消固定旧的 `viewrs.exe` 快捷方式，再从新版 `target\release\viewrs.exe` 重新打开并固定。

---

## 4. 问题反馈最小模板

如在本机编译或实机运行时遇到异常，贴出以下 **3 项**即可快速定位：

1. **命令输出的第一条错误**：例如 `cargo test` 或 `cargo build --release` 输出中第一条 `error[E...]` 及其上下文行。
2. **实机截图**：包含出错窗口（深色或浅色主题均可）或异常气泡/控制台报错截图。
3. **最小复现步骤**：例如「打开含中文路径的 PNG → 放大到 200% → 连点 `−` 5 次 → 出现……」。

---

## 5. 推送 GitHub 前核对

- [ ] **核对 `LICENSE`**：确认根目录 `LICENSE` 为 **MITNC-1.0** 官方原文，`Cargo.toml` 保留 `license-file = "LICENSE"` 且未误加 `license = "..."`。
- [ ] **核对打包产物**：确认未将 `target/`、临时截图或旧版 `.zip` 提交进仓库（检查 `.gitignore`）。
- [ ] **Release 体积优化提示**：`Cargo.toml` 的 `[profile.release]` 已默认启用 `opt-level = 3`、`lto = "thin"`、`codegen-units = 1`、`strip = "symbols"`、`panic = "abort"`；如追求极致小体积（会略微拉长编译时间），可按需将 `lto = "thin"` 调整为 `lto = "fat"` 或把 `opt-level` 改为 `"z"`。另外 `assets/icon.png` 当前为 512×512（约 154 KB），如需进一步减小 `.exe` 体积，可单独导出 64×64 或 128×128 版供顶栏 `app-logo` 内嵌使用，而保留 `assets/icon.ico` 七帧供 Windows 外壳图标。
