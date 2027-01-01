# ViewRS 验收与检查指南

本文档覆盖 **ViewRS** 的本地静态检查命令、核心模块源码审查要点、实机验收清单（Checklist）以及推送 GitHub 前的合规与体积核对项。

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
| `src/app/` | - **顶栏左上角图标**（`toolbar.rs`）：`id("app-logo")` 使用 `img("app-icon.png").w(px(20.0)).h(px(20.0)).flex_shrink_0()`，悬停 Tooltip 显示 `ViewRS`，无纯文字 `ViewRS`。<br>- **窗口栏显隐策略**（`toolbar.rs` / `viewport_input.rs`）：顶栏、底栏与左右切图按钮的显隐逻辑统一由设置驱动，支持 `不显示 / 2秒 / 3秒 / 5秒 / 常驻`。<br>- **事件防冒泡**（`toolbar.rs` / `render.rs`）：`top-bar`、`bottom-status-bar`、`filmstrip`、`info-overlay`、`toast-pill` 以及三个缩放按钮（`zoom-out-btn` / `zoom-toggle-btn` / `zoom-in-btn`）均应绑定 `.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())`。<br>- **GPU 纹理回收**（`mod.rs` / `editor_dialog.rs` / `export_dialog.rs` / `print_dialog.rs`）：切换图片、旋转、替换 `editor_preview`、关闭预览对话框及缓存驱逐时均调用 `cx.drop_image(...)`，避免 D3D11 `SpriteAtlas` 泄漏。<br>- **默认状态**（`mod.rs` / `settings_dialog.rs`）：`show_filmstrip` 初始值为 `false`；自动检查更新按 24 小时节流并在启动 1 分钟后静默触发。 |
| `src/decoder.rs` | - 默认启用 `svg` / `jxl` 纯 Rust 解码；`avif` 在 Windows/macOS 上默认走系统原生零 `unsafe` 解码（WinRT `BitmapDecoder` / ImageIO，无需额外 C 依赖）；常规大图通过 `fast_image_resize` SIMD 缩放到 `DISPLAY_PROXY_MAX_EDGE = 2048` 显示代理（最大 GPU 纹理面积 `36 MP`），复制/打印/编辑/转换通过 `decode_file_full` 读取原图。<br>- 超大未压缩 TIFF 走零整文件读入的流式跳行下采样；超长图（单边最高 `262,144px`）启用压缩分段切片与离屏 GPU 纹理即时回收；放大 `> 105%` 静止时启用后台 SIMD `CatmullRom` 视口锐化。<br>- GIF / WebP 动图受帧数（`300`）与内存（`128 MiB`）上限保护。<br>- 相机 RAW（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2 等）由 `src/raw_preview.rs` 提取容器内最大内嵌 JPEG 预览图（排除无损 JPEG 传感器数据流），复用 JPEG 管线并按容器 IFD0 / CR3 `CMT1` / 预览 EXIF 方向纠偏；Windows 缩略图扩展含同步副本。 |
| `src/cache.rs` | - `ImageCache` 默认上限 **`3 张 / 32 MiB`**，通过 `drain_evicted()` 输出待释放纹理。<br>- `Preloader` 单线程按浏览方向预读前后 `±1` 张（带 48 MP 头预检、去重与过期取消）；`ThumbnailLoader` 仅在展开缩略图栏时启动。 |
| `src/ocr.rs` | - 零外部深度学习模型、零 `unsafe`：Windows 调用 WinRT `OcrEngine`，macOS 调用 `/usr/bin/swift` Apple Vision，Linux 探测本机 `tesseract`。 |
| `src/associations.rs` | - Windows 仅写 `HKCU`（零管理员权限），24 小时磁盘缓存；`viewrs_thumb.dll` 注册/注销函数严格以 `#[cfg(target_os = "windows")]` 隔离，确保非 Windows CI 零警告。 |
| `src/metadata.rs` | - `ImageMetadata::basic_from_path` 仅执行轻量 `stat`；EXIF / GPS / AI 参数在打开 `I` 浮层时由 `load_details` 按需解析。<br>- 压缩 PNG `zTXt` / `iTXt` 解压带 `8 MiB` 上限；GPS 地图链接严格限定 `https://`。 |
| `src/editor.rs` | - 支持可视化拖拽裁剪、翻转、旋转、基础调色、灰度、反色（均另存副本）及 8 种格式批量转换与缩放；输出路径自动防覆盖（`_2`、`_3`）。 |
| `src/print.rs` | - 内置双栏打印预览与单作业多页批量打印（Windows `.NET PrintDocument` / macOS & Linux CUPS `lp`）；所有外部命令通过 `.env(...)` 或 `.arg(...)` 传参，零 shell 字符串拼接，严禁 `-LiteralPath`。 |
| `src/updater.rs` | - 双源回退：优先请求 GitHub Releases，不可达或超时时自动回退至 Cloudflare 边缘缓存镜像 `https://dl.942159879.xyz/latest.json`。<br>- 强制校验 SHA-256 与受信任 `https://` 域名白名单；Windows 静默升级保留原自定义安装目录。 |
| `src/assets.rs` | - `ICON_ENTRIES` 通过 `include_bytes!` 内嵌全部 **36** 个 Lucide 24×24 SVG 与 `("app-icon.png", include_bytes!("../assets/icon.png"))`。 |
| `packaging/windows/ViewRS.iss` | - 固定 `PrivilegesRequired=lowest`（**禁止**加回 `PrivilegesRequiredOverridesAllowed=dialog`），与 `ViewRS.wxs`（`InstallScope="perUser"`）保持一致，防止出现管理员/当前用户双份安装。 |
| `build.rs` | - 仅在 `cfg(windows)` 构建时调用 `winresource` 将 `assets/icon.ico`（七帧 32-bit 透明底）嵌入 `viewrs.exe`。 |
| `Cargo.toml` | - `gpui = "=0.3.0"` 与 `gpui_platform = "=0.3.0"` 精确锁定版本；`default = ["svg", "jxl"]`。<br>- `license = "MIT"` 与根目录 `LICENSE` 保持一致。 |
| `LICENSE` | - 标准 OSI **MIT License** 原文。 |

---

## 3. 实机验收清单（Windows）

### 近期核心变更验收

- [ ] **标准沉浸式幻灯片（`F5`）**：默认自动进入全屏纯黑画布并隐藏主界面；鼠标移动唤出底部哑光极简控制胶囊；`Space` 暂停/继续；`← / →` 手动切图并重置倒计时；`Esc` / `F5` 自动退出全屏并恢复原窗口状态。
- [ ] **系统原生 OCR 实况文本（`O`）**：底部栏右下角扫描图标与右键菜单可用；进入后呈现三层轻蒙层，支持字符级自由划选、双击选词、三击选行、`Ctrl+A` 全选、`Ctrl+C` 或悬浮 `[复制]` 胶囊复制。
- [ ] **超长图与 HiDPI 清晰度**：打开 `800×128000` 超长 PNG 不报 `Image size exceeds limit`，`100%` 下清晰且内存稳定；高分屏（125%/150%/200%）下 `1:1` 为物理屏幕像素点对点，放大 `> 105%` 静止后文字边缘锐利。
- [ ] **Windows 资源管理器缩略图开关**：在「设置 → 默认应用」可免管理员权限开启/关闭 `viewrs_thumb.dll`（不覆盖第三方缩略图处理器）。
- [ ] **工具栏与小窗口自适应**：窗口与全屏统一遵循「常驻 / 2–5s / 隐藏」及唤醒方式配置；小窗口自动紧凑隐藏工具栏。
- [ ] **单一当前用户安装**：静默安装 `ViewRS-v*-windows-x64-setup.exe`（不带额外参数）仅更新 `%LocalAppData%\Programs\ViewRS\viewrs.exe`，不再创建 `Program Files` 副本。
- [ ] **双源检查更新**：优先直连 GitHub Releases，不可达时回退 Cloudflare 边缘缓存镜像 `dl.942159879.xyz`。
- [ ] **内存控制与高清输出**：连续翻图无纹理内存持续增长；复制（`Ctrl+C`）、打印（`Ctrl+P`）、编辑（`Ctrl+E`）与转换格式（`Ctrl+S`）均输出原始分辨率。
- [ ] **编辑与转换格式**：`Ctrl+E` 拖拽裁剪、比例锁定、调色后点默认「复制」可将编辑结果写入剪贴板；`Ctrl+S` 批量转换格式与缩放防覆盖且支持「复制」。
- [ ] **打印预览与批量打印**：`Ctrl+P` 弹出双栏中文预览对话框，支持当前/全部/自选、自动方向与单作业多页输出。
- [ ] **AI 元数据与 GPS 地图**：打开含 AI 参数的 PNG（含压缩 `zTXt`/`iTXt`）或 JPG/WebP，按 `I` 正常展示并可一键复制；含 GPS 的照片显示坐标与 OpenStreetMap 外链。
- [ ] **自由拖动**：适应窗口尺寸下也可按住左键自由拖动画布（保留边缘抓手）。

### 回归检查项

- [ ] 启动打开单图或多图目录时，底部缩略图条默认**收起**（`show_filmstrip = false`），按 `G` 或点击左下角图标可正常展开/收起。
- [ ] 顶栏与底栏所有图标按钮悬停均显示中文 Tooltip 及对应快捷键。
- [ ] 顶栏 `1:1 / 适应窗口` 使用独立 `actual-size.svg` 图标，与最右侧 `maximize.svg` 全屏图标一眼可辨；连续点击只在 `1:1` 与适应窗口之间切换，不进入无边框贴图。
- [ ] 工具栏「无边框贴图」独立按钮（`frameless.svg`）可进入贴图模式，`Esc` / `3` 退出；窗口过窄时按钮自动隐藏，右键菜单与快捷键 `3` 仍可用。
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

- [ ] **核对 `LICENSE`**：确认根目录 `LICENSE` 为标准 **MIT License**，`Cargo.toml` 为 `license = "MIT"`。
- [ ] **核对打包产物**：确认未将 `target/`、临时截图或旧版 `.zip` 提交进仓库（检查 `.gitignore`）。
- [ ] **Release 体积优化提示**：`Cargo.toml` 的 `[profile.release]` 已默认启用 `opt-level = 3`、`lto = "thin"`、`codegen-units = 1`、`strip = "symbols"`、`panic = "abort"`；如追求极致小体积（会略微拉长编译时间），可按需将 `lto = "thin"` 调整为 `lto = "fat"` 或把 `opt-level` 改为 `"z"`。另外 `assets/icon.png` 当前为 512×512（约 154 KB），如需进一步减小 `.exe` 体积，可单独导出 64×64 或 128×128 版供顶栏 `app-logo` 内嵌使用，而保留 `assets/icon.ico` 七帧供 Windows 外壳图标。
