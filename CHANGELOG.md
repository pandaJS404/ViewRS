# Changelog / 更新日志

All notable changes to ViewRS are documented in this file.

## [Unreleased]

### 新增功能
- **可选 HEIC / HEIF 静态图支持**：使用 `--features heic` 构建即可查看、复制、打印与转换 iPhone 照片；基于纯 Rust 的 `heifer`，不依赖 `libheif` 或系统扩展，默认构建不受影响（#15）

## [v0.2.37] - 2026-12-28

### 新增功能
- **图片排序方式配置（#24）**：新增 `设置 → 浏览与播放 → 浏览与缩放 → 排序方式`，采用清爽的单列下拉菜单与独立 `↑ / ↓` 升降序切换，支持 **名称（自然序，默认）/ 修改日期 / 创建日期 / 大小 / 扩展名**，切换后无需重新扫盘即可对当前目录原地重排并保持当前图片不变；默认名称与扩展名排序保持零额外磁盘 `stat`，时间/大小排序仅单次读取元数据并以自然序稳定兜底

### 体验与可靠性提升
- **更新检查与下载双源回退**：新增 Cloudflare 边缘缓存镜像源（`https://dl.942159879.xyz`）优先检测与下载（5 分钟边缘缓存 + WAF 限流），不可达或校验失败时自动回退至 GitHub Releases，并严格保持受信任 HTTPS 域名白名单与 SHA-256 强制校验
- **爱发电赞助入口**：仓库与各语言 README 新增 `.github/FUNDING.yml` 与低调的爱发电赞助链接

### 修复
- **修复窄窗口下顶栏与底栏元素重叠（#30）**：为顶/底栏增加溢出裁剪与渐进隐藏策略，窗口收窄时保持控件清晰不互压
- **支持拖拽左上角应用图标移动窗口（#33）**：将左上角图标提取至外层顶栏并保留至最小窗口宽度，支持直接按住图标拖动窗口
- **修复 macOS Clippy 警告**：移除 `open_with_system_chooser` 中多余的 `return` 语句

## [v0.2.36] - 2026-12-27

### 新增功能
- **原生 4 语言实时切换（i18n）**：内置 **简体中文 / 繁體中文 / English / 日本語** 及 **跟随系统** 自动识别（`设置 → 外观与显示 → 语言`），无需重启即时生效；「关于」页简介固定保持中文主位、英文辅位
- **精简画布右键菜单**：顶部集成 4 个高频图标快捷按钮（复制图片、左转 90°、右转 90°、适应 / 1:1 切换），下方提供无边框贴图、全屏、图片信息、编辑、**打开方式…**、转换格式、打印、在资源管理器/访达中显示、重命名、移入回收站与设置入口
- **原生系统「打开方式」**：右键点击 **打开方式…** 或按快捷键 `Alt+E`（macOS 为 `⌥E`），直接唤起系统原生程序列表打开当前图片，无需在设置中手动配置路径（#22）
- **记住窗口位置与尺寸 & 启动窗口模式**：新增 `设置 → 外观与显示 → 启动窗口`，支持 **记住上次 / 默认 / 最大化 / 全屏**；多屏拔屏后自动校验并回退居中显示（#22）
- **自由拖动图片开关**：新增 `设置 → 浏览与播放 → 自由拖动图片`；关闭后未放大超出窗口的图片会锁定居中、防止误拖（#22、#23）
- **鼠标中键行为配置**：新增 `设置 → 浏览与播放 → 鼠标中键`，可选 **无（默认） / 1:1 切换 / 关闭窗口**（#22）
- **「快捷键」设置页签**：集中展示全部快捷键与鼠标手势（含打开方式、右键菜单、中键操作），自动适配 macOS（`⌘ ⌥ ⇧ ⌫`）与 Windows/Linux 键帽符号

### 体验与性能提升
- **视图模式快捷键调整**：`1` 适应窗口 / `2` 实际尺寸 1:1 / `3` 无边框贴图（兼容 `Ctrl/Cmd` 组合键）
- **仿 macOS 弹性缩略图栏**：支持自定义显示数量（`5 / 7 / 9 / 11 / 15` 张），采用无边框悬浮轨道与临界阻尼弹簧滑动动画
- **大图快速切换更跟手**：未命中高清缓存时 0ms 使用缩略图同帧占位，连按快翻自动防抖避免排队卡顿
- **动效与交互克制优化**：悬浮栏/翻页按钮/信息浮层加入柔和非对称淡入淡出，双击与按钮缩放支持光标锚定过渡，并遵循系统减少动态效果设置

### 修复
- **修复重命名等弹窗内按左右方向键或快捷键误触发画布切图的问题**（Fixes #21）
- **修复全屏或最大化状态下进入无边框贴图时窗口位置异常及无法恢复的问题**：自动还原并加工作区越界居中兜底
- **统一全屏与窗口下的工具栏/翻页按钮隐藏逻辑**：严格遵循用户在设置中的「常驻 / 自动隐藏 / 隐藏」选项

## [v0.2.35] - 2026-12-27

### 修复与体验优化
- **修复 Windows 默认关联后 Everything / 资源管理器不显示图片缩略图**：为 `ViewRS.Image.<ext>` 挂接 Windows 系统内置图片缩略图提供程序（`IThumbnailProvider`）并补齐 `PerceivedType=image`（老用户升级后在「设置 → 默认应用」点击一次「应用」即可恢复缩略图）
- **修复操作栏自动隐藏后卡死无法恢复的问题**：`2秒 / 3秒 / 5秒` 自动隐藏期间不再拦截鼠标移动，任意晃动鼠标即可立即唤醒工具栏
- **优化「工具栏显示 → 不显示」恢复体验**：鼠标移至窗口顶部边缘可自动临时呼出顶栏（方便点设置、最小化或关闭），按 `Esc` 可一键恢复常驻工具栏

## [v0.2.34] - 2026-12-27

### 性能提升
- **数万文件超大目录秒开（错峰异步加载）**：打开单张图片时直接解码首图，不再等待整个目录扫描完成；同目录文件枚举与自然序排序移至后台异步执行并无缝补全列表与预读
- **目录扫描与排序大幅提速**：优先按文件名过滤扩展名，直接复用系统目录项属性消除数万次额外磁盘查询与路径规范化，自然序排序改为零堆分配切片比对，数万文件目录扫描耗时从秒级降至百毫秒级

### 修复
- 修复 macOS CI Clippy 下的 `unused_mut` 编译警告

## [v0.2.33] - 2026-12-27

### 新增与交互体验
- 新增「窗口置顶」（`Ctrl+T`）与「无边框贴图模式」（快捷键 `2` 或三态点击 `1:1` 按钮）：根据当前窗口大小自动贴合图片比例、隐藏顶/底栏并支持直接拖拽画面移动窗口，切图与旋转自动重新贴合，按 `Esc` 一键退出并恢复原窗口
- 新增触控板双指捏合缩放与顺滑像素级滚轮翻图（Windows 11 精密触控板与 macOS 触控板原生支持）
- 新增可自定义的「工具栏位置（顶部 / 底部）」、「工具栏显示（不显示 / 2秒 / 3秒 / 5秒 / 常驻）」、「左右切换按钮（不显示 / 2秒 / 3秒 / 5秒 / 常驻）」以及「鼠标滚轮行为（缩放 · Ctrl 切图 / 切图 · Ctrl 缩放）」
- 新增 `F2` 快捷键就地重命名当前图片
- 顶部栏收紧为更紧凑的 40px；底部工具栏直接整合进单底栏并保留进度条，不多占画面高度
- 应用内更新卡片直接内嵌至「设置 → 关于与更新」，不再单独弹窗；补充中英双语简介与 GitHub Issues 问题反馈直达入口

### 修复与格式兼容
- 修复 macOS 在 Finder 双击图片或通过 `open` 命令启动时停留在空状态页的问题（同时支持冷启动与运行中再次双击切图）
- 修复含 `<text>` 文字节点的 SVG / SVGZ 矢量图无法渲染中英文字体的问题
- 放宽超高分辨率大图的解码像素与内存上限（支持最高 65536×65536 / 2 GiB），修复上亿像素超大图打开失败的问题
- 修复内嵌非 RGBA PNG 的 `.ico` 图标、无文件头魔数的 `.tga` 图片以及改后缀伪装 `.jxl` 的文件解码失败的问题；单张解码失败时展示清晰错误提示而非空状态页
- 修复 Windows 属性页中软件描述多余的 `Minimalist` 字样

### 开源协议
- 项目正式切换为标准 OSI **MIT License**

## [v0.2.32] - 2026-12-26

### 修复
- 超清大图放大及 macOS Retina 屏浏览时自动切换完整原图，文字与细节清晰不发糊，切走后自动释放内存
- 修复 macOS 顶栏图标与窗口红黄绿按钮重叠的问题

### 新增与优化
- 新增「自动检查更新」设置项，开启后在启动 1 分钟后静默检查，不拖慢开图速度
- 最小缩放比例下限降至 2%，上万像素超大图也能完整适配窗口
- 优化更新说明排版，直接展示面向用户的精炼中文内容

## [v0.2.31] - 2026-12-26

### 性能提升
- 大图与缩略图全面启用 SIMD 硬件加速缩放，高清照片打开明显提速
- 切图改为后台异步解码与零延迟双线程预读，连续快速翻图不再卡顿
- 减少磁盘重复读取与多余像素转换，日常浏览更省资源

### 优化
- 应用内更新新增实时下载进度条，升级重启后展示简洁更新说明
- 精简设置中心与各弹窗里的冗余提示文案，界面更干净

## [v0.2.30] - 2026-12-25

### Improved
- **VSync-locked dual-layer image transitions (`src/app.rs`)**:
  - Replaced the fixed `16ms` timer loop with `window.request_animation_frame()` so transitions run at native monitor refresh rate (60/120/144Hz) starting from the exact first painted frame.
  - Added outgoing-image snapshot rendering (`TransitionPrev`) with automatic GPU texture cleanup on completion, delivering smooth slide-out + slide-in (`260ms`, quartic ease-out, adaptive `180–420px` distance), cross-fade (`220ms`), and zoom (`240ms`) transitions.
- **Default Apps UX (`src/app.rs`)**:
  - Clicking **「应用」** now automatically opens Windows Settings → Default Apps → ViewRS when any selected format requires OS confirmation (Windows 11 `UserChoiceLatest` protection).
  - Turned each format row's current handler label into a clickable button (`照片 · 去切换 ›`) that jumps directly to system Default Apps without toggling the row switch.

## [v0.2.29] - 2026-12-25

### Added
- **Redesigned 2-pane Settings dialog with local persistence (`src/settings.rs`, `src/app.rs`)**:
  - Sidebar navigation (`外观与显示`, `浏览与播放`, `默认应用`, `关于与更新`) with iOS/macOS-style Cell Groups and automatic persistence to `%APPDATA%\ViewRS\settings.ini` (macOS/Linux config dirs).
  - Configurable **幻灯片切换间隔** (`1–10s`), **首尾循环翻图**, **滚轮缩放步进** (`10%–25%`), **切图过渡动画** (`淡入` / `滑动` / `缩放` / `无`), **动图自动播放**, **左右切换按钮自动隐藏时长** (`2s/3s/5s/常驻`), **全屏工具栏自动隐藏时长**, and **编辑保存覆盖原图** (default off).
- **24-hour disk cache & Cell+Switch UI for Default Apps (`src/associations.rs`, `src/app.rs`)**:
  - Each supported format is rendered as an individual Cell with color-coded icon badge, live current handler, and toggle switch; results are cached on disk (`associations_cache.tsv`) for 24 hours for instant reopening across restarts.
- **Double-click filename to rename & Trash confirmation (`src/app.rs`)**:
  - Double-clicking the top-left filename opens an in-app Rename dialog with full `EntityInputHandler` Chinese IME support while locking the original file extension.
  - `Delete` / Trash button now prompts a confirmation dialog before moving files to the system Recycle Bin.
- **Navigation & Editing ergonomics (`src/app.rs`, `src/editor.rs`, `assets/icons/chevron-*.svg`)**:
  - Added auto-hiding floating `<` / `>` stage navigation buttons (reappear on mouse move).
  - Added `Ctrl/Cmd + scroll wheel` for previous/next image switching (plain wheel remains cursor-anchored zoom).
  - Added direct **「保存」** in both Crop/Edit (preserves original format; respects overwrite setting) and Format Converter (always saves into the current folder).

### Fixed
- **Windows Maximize / Restore toggle (`src/app.rs`)**: Removed `top-bar` mouse-down propagation blocking and delegated Windows `Min`/`Max`/`Close`/drag regions natively to `gpui_platform_windows`, restoring proper maximize ↔ restore and Windows 11 Snap Layouts.
- **Modal background lock (`src/app.rs`)**: Blocked background canvas wheel zoom and double-click bleed-through while any modal dialog is open.
- **Filmstrip active-item tracking & faster thumbnails (`src/app.rs`, `src/decoder.rs`)**: Switched filmstrip to an adaptive centered sliding window with wheel flipping, removed `缓冲` status text, and decoded `160px` thumbnails in a single pass via `decode_file_with_limit`.
- **Format display & Info panel close (`src/decoder.rs`, `src/app.rs`)**: Displayed `.jpg` files as `JPG` (and `.tif` as `TIF`) when matching actual content; added `×` close button and click-outside dismissal to the `I` image info overlay.

## [v0.2.28] - 2026-12-25

### Changed
- **Unified Settings dialog with Cell Group layout (`src/app.rs`)**:
  - Consolidated appearance/display toggles (**主题**, **透明底纹**, **底部缩略图栏**), **默认应用** (per-format file associations), and **关于与更新** into one clean Cell Group Settings dialog (`Ctrl/Cmd+,` or top-bar gear icon).
  - Decluttered the top bar (removed redundant `主题` and `透明底纹` buttons while preserving `L` and `T` shortcuts), removed the out-of-place update footer from the `I` image info overlay, and simplified the empty-state footer to a single `设置` entry.
- **Format Converter icon (`assets/icons/convert.svg`, `src/assets.rs`, `src/app.rs`)**:
  - Replaced the misleading `download.svg` icon on the **转换格式** button with a bidirectional convert (`⇄`) icon (`convert.svg`).

## [v0.2.27] - 2026-12-25

### Added
- **Per-format default app / file association settings (`src/associations.rs`, `src/app.rs`, `assets/icons/settings.svg`)**:
  - Accessible via the top-bar settings icon, `Ctrl/Cmd+,`, or the empty-state footer (`默认应用`).
  - Lists **only** the image formats supported by the current build (`scanner::supported_extensions()`), displaying each extension's current system default app (supports Windows 11 `UserChoiceLatest` & `UserChoice`, Linux `xdg-mime`, and macOS guidance).
  - Supports per-extension toggles, `常用` / `全选` / `清空` / `刷新` quick actions, per-user `HKCU` `RegisteredApplications` / `Capabilities\FileAssociations` registration (zero admin required, immediate default for unlocked types like `.jxl`/`.qoi`/`.tga`/`.pnm`), and a one-click **`系统默认应用…`** button jumping straight to Windows Settings → Default Apps → ViewRS.

## [v0.2.26] - 2026-12-21

### Fixed
- **Prevent duplicate per-user / per-machine Windows installs (`packaging/windows/ViewRS.iss`, `src/updater.rs`)**:
  - Removed `PrivilegesRequiredOverridesAllowed=dialog` from Inno Setup so `.exe` installs strictly per-user (`%LocalAppData%\Programs\ViewRS`), matching `ViewRS.wxs` (`InstallScope="perUser"`).
  - Passed `/CURRENTUSER` in `launch_windows_silent_installer` so built-in upgrades always update the single per-user installation without UAC prompts.

## [v0.2.25] - 2026-12-21

### Fixed
- **Windowed-mode top bar and bottom bar auto-hiding (`src/app.rs`)**:
  - Previously, `CHROME_IDLE_TIMEOUT` hid the custom titlebar (including window controls), toolbar, and bottom status bar after `2.6s` even in normal windowed mode, causing the entire chrome to vanish on the next repaint and reappear on mouse move.
  - Windowed mode now keeps the top bar and bottom bar permanently visible with stable stage insets; idle auto-hide is restricted strictly to fullscreen mode.

## [v0.2.24] - 2026-12-21

### Changed
- **Display proxy downsampling (`src/decoder.rs`, `src/cache.rs`, `src/app.rs`)**:
  - Large images (> `2048px` max edge) now decode to a crisp `2048px` display proxy (`DISPLAY_PROXY_MAX_EDGE = 2048`) for viewport viewing (`3844×2164` drops from `31.7 MB` to `9.0 MB` per image — **3.5× less RAM** and smaller D3D11 textures).
  - Original dimensions remain displayed accurately in the titlebar, status bar, and `I` info panel; **Copy**, **Print**, **Edit**, and **Format Convert** seamlessly load the full-resolution original with zero quality loss.
  - Tightened `ImageCache` budget to **`3 entries / 48 MiB`** (smooth `±1` neighbor flipping with dramatically lower memory footprint on large photo folders).

## [v0.2.23] - 2026-12-21

### Fixed
- **GPUI GPU texture atlas leak (`src/cache.rs`, `src/app.rs`)**:
  - Previously, `cx.drop_image(...)` was never called, leaving every viewed 4K image, rotation, animation frame, and editor preview permanently pinned in GPUI's D3D11 sprite atlas (`276+ MB` PrivateWS / `419+ MB` PrivateBytes after browsing a large photo folder).
  - Added an eviction queue to `ImageCache` and called `cx.drop_image(...)` immediately whenever switching images, rotating, replacing `editor_preview`, closing preview dialogs, or evicting cached entries.
  - Tightened `ImageCache` defaults to `4 entries / 96 MiB` (retains current + `±1` neighbor while strictly bounding RAM).

## [v0.2.22] - 2026-12-21

### Changed
- **Zero startup network activity (`src/app.rs`, `src/updater.rs`)**:
  - Removed automatic startup update check completely — updates are now checked **manually only** via the empty-state screen or `I` info panel, eliminating startup `curl.exe` subprocesses and network spikes.
  - Manual update checks now probe the un-rate-limited `github.com/.../releases/latest` redirect first (avoiding `403` stalls), and only call the REST API for release notes when a newer tag exists.
- **Lazy metadata loading & delayed preload (`src/metadata.rs`, `src/app.rs`)**:
  - Split `ImageMetadata::basic_from_path` (cheap `stat` only, zero extra file reads) from `load_details` (EXIF / GPS / AI / XMP), which runs **only** when the user opens the `I` info overlay.
  - Delayed background neighbor preloading by `500 ms` with generation cancellation so opening a large photo folder or rapidly flipping images stays snappy with lower CPU spikes.

## [v0.2.21] - 2026-12-21

### Changed
- **Format Converter dialog polish (`src/app.rs`)**:
  - Renamed `导出` labels consistently to **`转换格式`** (`转换格式 · …`, `批量转换 (X / Y)`, `范围`, `格式`, `尺寸`, `保存到`, `转换`).
  - Added a **`复制`** button to the Format Converter dialog footer (applies active resize / editor changes and copies the image directly to clipboard).
  - Default target format now picks a different format automatically (`PNG` → `JPEG`, others → `PNG`).

## [v0.2.20] - 2026-12-21

### Changed
- **Minimal dialog copy**: Removed explanatory titles, hints, and footer prose across the Editor (`编辑`), Export (`导出`), and Print dialogs for a cleaner, Apple/native-style interface.
- **Editor default Copy action**: Added **`复制`** as the default primary button in the Editor dialog footer (copies the edited/cropped image directly to the clipboard), alongside `另存为` and `导出…`.

## [v0.2.19] - 2026-12-21

### Fixed
- **Update checker HTTP 403 rate-limit fallback (`src/updater.rs`)**: Automatically falls back to the un-rate-limited `github.com/.../releases/latest` web redirect when `api.github.com` returns `403` (common on shared proxy IPs), deriving the latest tag and verified `.sha256` download URLs reliably.

## [v0.2.18] - 2026-12-21

### Added
- **Lightweight image editor & visual drag crop (`Ctrl/Cmd+E`, `src/editor.rs`)**:
  - Interactive dual-pane editor with real-time downscaled preview (`900px` max edge for zero lag on 4K images).
  - Visual drag-to-crop stage with dimmed mask outside the crop box, **move & redraw** support, aspect ratio locks (`自由` / `1:1` / `4:3` / `16:9` / `3:4` / `9:16`), and live output pixel size display.
  - Horizontal/vertical flips, 90° CW/CCW rotation, brightness / contrast / saturation steppers (`-100..=100`), grayscale (alpha-preserving), invert, and one-click reset.
  - Non-destructive save: quick save as `_edited.png` copy or hand off directly to the Export / Format Converter dialog.
- **Batch format converter & resizer (`Ctrl/Cmd+S`, `src/editor.rs`)**:
  - Supports **Current / All / Custom** selection with scrollable file picker and `‹ 1 / N ›` live preview.
  - Converts to `PNG`, `JPEG` (quality presets `75`/`85`/`90`/`95`/`100`, alpha composited over white), lossless `WebP`, `BMP`, `TIFF`, `ICO` (auto-capped to `256px`), `QOI`, and `TGA` with zero new dependencies.
  - Aspect-preserving resize presets (`原尺寸` / `75%` / `50%` / `25%` / `≤3840` / `≤1920` / `≤1080`, never upscaling `MaxEdge`) and original/custom output folder with automatic anti-overwrite renaming.
- **New embedded Lucide icons**: Added `assets/icons/crop.svg` and `assets/icons/download.svg` (`23` embedded SVG icons total).

## [v0.2.17] - 2026-12-21

### Changed
- **Major memory optimization (single-buffer architecture)**:
  - Dropped duplicate `rgba: Arc<RgbaImage>` from `DecodedImage` and `AnimationFrame` (`src/decoder.rs`), keeping only a single premultiplied BGRA8 `RenderImage` buffer (**8B/px → 4B/px**, cutting pixel memory in half). Rotation operates directly on BGRA bytes losslessly; RGBA conversion happens on demand only for clipboard copy and printing.
  - Replaced `rgba.clone()` in `build_render_image` with in-place ownership conversion (`build_render_image_owned`), eliminating transient full-image allocation peaks during decoding.
  - Tightened `ImageCache` limits from `12 entries / 512 MiB / PRELOAD_RADIUS = 2` to **`6 entries / 128 MiB / PRELOAD_RADIUS = 1`**, and skipped background preloading for files larger than `20 MiB`.
  - Made the filmstrip **lazy-loaded**: when `show_filmstrip` is collapsed (default), ViewRS no longer decodes folder thumbnails in the background until the user opens the filmstrip (`G` or toggle button).
- **Updated benchmark methodology**: Re-measured against Windows 11 Photos using Task Manager's exact **Active Private Working Set (`PrivateWS`)** metric across both standard JPEG (`32.5 MB` vs `138.9 MB`, **4.3× less**) and a 3-image 4K RGBA PNG folder (`116.0 MB` vs `173.3 MB`, **33% less**).

## [v0.2.16] - 2026-12-21

### Fixed
- **Free image dragging (`src/viewer.rs`, `src/app.rs`)**:
  - Unlocked free panning in `Viewport::pan_by` at any zoom level (including default FitWindow and single-axis fit), keeping a `48px` minimum grab margin inside the viewport so images can never be dragged completely off-screen, while continuing to re-center strictly to `(0, 0)` when zooming back out.
  - Added `.on_mouse_up_out` so releasing the mouse outside the window never leaves drag state stuck, ignored drag starts behind modal dialogs, and added `grab` / `grabbing` cursor feedback.
- **Broadened AI metadata detection (`src/metadata.rs`)**:
  - Added `flate2` zlib decompression (8 MiB cap) for PNG **`zTXt`** and **compressed `iTXt`** chunks.
  - Added **EXIF `UserComment`** (`UNICODE\0` UTF-16BE/LE, `ASCII\0\0\0`, raw UTF-8), **`ImageDescription`**, **`Software`** (displayed in `I` info overlay), and **XMP `<dc:description>`** scanning to support JPEG / WebP / TIFF / PNG `eXIf` AI images.
  - Added recognition for **SwarmUI**, **InvokeAI**, **DreamStudio**, **Midjourney**, and embedded A1111 parameters inside any text chunk alongside Automatic1111 / Forge / NovelAI / ComfyUI.

## [v0.2.15] - 2026-12-21

### Added
- **Built-in update checker & one-click Windows silent upgrade (`src/updater.rs`)**:
  - Zero new Cargo dependencies: checks GitHub Releases API via system `curl`, compares SemVer tags, parses release JSON, and verifies downloaded installers against `.sha256` with a pure-Rust FIPS 180-4 SHA-256 implementation.
  - Performs a silent background check on startup (2s delay) and exposes manual **"检查更新"** buttons in both the empty-state screen and the `I` info overlay footer, plus a top-bar **`更新 vX.Y.Z`** pill when a newer version is available.
  - On Windows, clicking **"立即更新并重启"** downloads and verifies `setup.exe`, invokes Inno Setup with `/VERYSILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /NORESTART /AUTOUPDATE`, closes cleanly, upgrades in place, and relaunches the new version automatically (`CloseApplications=yes` + `/AUTOUPDATE` relaunch hook in `packaging/windows/ViewRS.iss`).
  - On macOS and Linux, displays the update notes and opens the corresponding Release download page safely.

### Changed
- **Windows installer**: Registered `.svg`, `.svgz`, and `.jxl` in `SupportedTypes` alongside default format support.

## [v0.2.14] - 2026-12-20

### Fixed
- **Windows printing**: Replaced invalid `Start-Process -LiteralPath` with `-FilePath $env:VIEWRS_PRINT_PATH -Verb Print`, forced UTF-8 console/output encoding to prevent garbled stderr on Chinese Windows, and added automatic fallback to `mspaint.exe /p`.
- **Bottom-right zoom controls**: Stopped mouse-down propagation on `bottom-status-bar`, zoom buttons, `top-bar`, `filmstrip`, `info-overlay`, and `toast-pill` so rapid clicks never trigger double-click fit toggle on the canvas; locked zoom percentage button width to `56px` and refreshed `viewport_size = self.stage_size(window)` before zooming.
- **Toast lifecycle**: Added monotonic `toast_seq` with async auto-dismiss timers (`2.8s` info, `4.5s` error), click-to-dismiss, and single-line truncation (`96` chars max, `560px` max width).
- **`gpui 0.3.0` & Rust 2024 compatibility**:
  - Renamed reserved `gen` identifiers to `generation` in `src/app.rs`.
  - Migrated `.font_semibold()` / `.font_medium()` to `.font_weight(FontWeight::SEMIBOLD / MEDIUM)`.
  - Fixed `render_info_overlay` mismatched return type (`Div` vs `Stateful<Div>`) using `AnyElement`.
  - Added explicit `&ExternalPaths` parameter type on `.on_drop`.
  - Replaced unsupported `"secondary-*"` keybindings in `src/actions.rs` with compile-time `sec!()` macro (`cmd-*` on macOS, `ctrl-*` on Windows/Linux).
  - Fixed temporary value lifetime error (`E0716`) in `src/print.rs` unit tests.
- **Lint & docs hygiene**: Cleared all `cargo clippy --all-targets` warnings, formatted codebase with `cargo fmt`, ignored `/dist` and `*.zip` in `.gitignore`, and aligned icon count (`23`) and printing docs in `README.md` and `THIRD_PARTY_NOTICES.md`.

### Changed
- **Default image formats**: Enabled pure-Rust `svg` (`resvg`) and `jxl` (`jxl-oxide`) Cargo features by default so Release builds support `.svg`, `.svgz`, and `.jxl` out of the box (`avif` remains optional via `--features avif`).
- **Top-left brand logo**: Replaced text `ViewRS` with the embedded transparent-background Rust-gear + mountain-sun icon (`20×20`, hover tooltip `ViewRS`).

### Added
- **Animated GIF / WebP playback**: Multi-frame decoding with browser-standard delay normalization, memory/frame-count caps (`300` frames / `256 MiB`), `Space` play/pause hotkey, bottom-bar frame counter toggle (`1/N`), and rotation-preserving animation playback.
- **AI generation metadata viewer**: Zero-dependency PNG `tEXt` and uncompressed `iTXt` parser supporting Stable Diffusion / Forge (`parameters`), NovelAI (`Comment` / `Description`), and ComfyUI (`prompt` / `workflow`), shown inside the scrollable `I` info overlay with one-click prompt copy.
- **EXIF GPS & one-click map link**: Extracts `GPSLatitude` / `GPSLongitude` / `GPSAltitude` from EXIF, displays formatted decimal coordinates and altitude inside the `I` info overlay, and opens the location in OpenStreetMap safely without shell interpolation.
- **Cross-platform installers & optimizations**:
  - Windows Inno Setup `.exe` (`ChineseSimplified.isl`) and WiX v3.14 `.msi` (zh-CN UI) installers, with GUI subsystem (`windows_subsystem = "windows"`) to suppress empty console windows on release builds.
  - macOS Apple Silicon (`arm64`) and Intel (`x64`) `.dmg` bundles (`ViewRS.app` with generated `.icns` and ad-hoc codesign).
  - Linux `x64` `.deb` package with `.desktop` entry, icon, and runtime `Depends`/`Recommends` declarations compatible with Ubuntu 22.04/24.04 & Debian.
  - Replaced legacy Windows WIA print wizard with a built-in modern Chinese dual-pane **Print Preview & Batch Printing Dialog** featuring real OS printer selection, **Current / All / Custom** range selection, live page navigation (`‹ 1 / N ›`), per-page **Auto** / Portrait / Landscape orientation, `A4`/`A3`/`Letter` paper sizes, `Contain` (default, no cropping)/`Cover` fit modes, `Normal`/`Narrow`/`None` margins, `1–99` copies, and single-job multi-page output via `.NET PrintDocument` (`HasMorePages`) / CUPS `lp`.
- **Repository open-source setup**: Added multi-language READMEs (`README.md`, `README.en.md`, `README.ja.md`), GitHub Actions CI & Release workflows, Dependabot config, `.gitattributes`, bilingual Issue/PR templates, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, and `CHANGELOG.md`.
- **Cleanup**: Removed unused `assets/icons/gallery-horizontal.svg` and `assets/icons/scan.svg` icons (`21` embedded SVG icons total); dropped nightly-only options from `rustfmt.toml`; upgraded GitHub Actions to `checkout@v7`, `upload-artifact@v7`, and `download-artifact@v8`.

## [v0.2.13] - 2026-12-20

### Added
- Full icon-based top bar and bottom status bar with 23 embedded Lucide 24×24 SVG icons (`src/assets.rs`).
- Dedicated `ThumbnailCache` + `ThumbnailLoader` (`160px` max edge) decoding thumbnails outward from the active index.
- Full-width `40px` bottom status bar with thumbnail toggle, image metadata, progress bar, and zoom controls.
- Distinct `actual-size.svg` icon separating Fit/1:1 toggle from fullscreen maximize/minimize.
- `SimpleTooltip` bilingual/Chinese shortcut tooltips across all 20+ icon buttons.
- Final transparent-background Scheme B app icon (`assets/icon.png` 512×512 RGBA and 7-frame `assets/icon.ico`: 16/24/32/48/64/128/256) embedded via `build.rs` + `winresource`.

### Changed
- `fit_zoom` fills available stage edge-to-edge without the previous `0.94` padding margin.
- Fullscreen enforces pure `#000000` canvas with zero top/bottom insets in both themes.
- Filmstrip defaults to collapsed (`show_filmstrip = false`) on startup.
- Empty state top bar hides redundant filename/percentage placeholders and distinguishes primary (`打开图片…`) vs secondary (`打开文件夹…`) buttons.

### Fixed
- Fixed blank Windows window control icons by applying explicit `.text_color(...)` and `.flex_shrink_0()` on `svg()`.
- Fixed misplaced unit tests inside `enum FitMode` in `src/viewer.rs`.
