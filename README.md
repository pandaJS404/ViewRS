# ViewRS v0.2.14

> 验收检查命令、关键模块审查要点与 Windows 实机测试清单见 [TESTING.md](TESTING.md)。

极简、跨平台（Windows / macOS / Linux）的 GPU 加速图片查看器，基于 Rust 与 Zed 独立拆分的 [GPUI](https://github.com/zed-industries/gpui) 框架构建，界面全简体中文，采用干净克制的 Gemini 极简扁平双主题（无玻璃光晕、哑光纯色、1px 细边框），**完整兼容 Windows 图片查看器 / Windows 照片（Photos）标准快捷键**。

## v0.2.14 核心功能

- **Gemini 极简哑光双主题**：
  - 深色主题（默认，护眼耐看）：画布 `#131314`、悬浮栏 `#1E1F20`、1px 边框 `#2F3133`、悬停 `#2B2D30`、主文字 `#E3E3E3`、次文字 `#9AA0A6`、强调色 `#8AB4F8`。
  - 浅色主题：画布 `#F8F9FA`、悬浮栏 `#FFFFFF`、1px 边框 `#DADCE0`、悬停 `#F0F4F9`、主文字 `#1F1F1F`、次文字 `#5F6368`、强调色 `#1A73E8`。
  - 按 `L` 一键切换深浅主题，按 `T` 切换透明背景棋盘格。
- **单层一体化标题栏（Gemini Desktop 风格）**：`TitlebarOptions` 开启 `appears_transparent: true`，将系统标题栏与 `52px` 顶部工具栏合二为一，彻底消除冗余双顶栏。macOS 非全屏时左侧预留 `76px` 安全区避让红黄绿交通灯（`traffic_light_position` 居中对齐）；Windows / Linux 非全屏时右侧紧接 `1px` 分隔线与最小化/最大化/关闭三键（`WindowControlArea::{Min, Max, Close}`，关闭悬停 `#E81123`）；仅中间空白区启用 `WindowControlArea::Drag`（可拖动、双击最大化），杜绝按钮误触发；全屏（`F11`/`F`）时自动隐藏窗口控制与交通灯留白。
- **单行一体化顶栏 + 底部极简信息胶囊**：
  - 52px 单行悬浮顶栏，左侧为透明底应用图标（悬停显示 `ViewRS` Tooltip）| 文件名 · 分辨率 · 缩放比例（`tabular-nums`，不再与底部状态栏重复堆放序号）；右侧以 `1px` 短竖线分为「文件与播放」、「画面控制」、「实用与窗口」3 组，等高 32px，画布与顶栏之间留有舒适呼吸边距。
  - 底部极简进度条直观指示当前位置（如 `3 / 24`），后台缓冲或加载多图时顺带显示 `已缓冲 5 / 24` / `正在加载 5 / 24…`，完成后回归静默进度。
  - 鼠标静置 2.6 秒自动淡出悬浮栏（幻灯片播放或信息浮层打开时保持可见），把画面完全让给图片。
- **打开即加载整个文件夹**：无论命令行传参、拖放单张图片、拖放文件夹、`rfd` 打开单图还是「打开文件夹」（`Ctrl+Shift+O` / `Cmd+Shift+O`），都会自动扫描目标文件夹内全部受支持图片并按自然序排列（如 `img2.png < img10.png`）。
- **幻灯片播放（`F5`）**：每 3 秒自动切换下一张，按 `F5` 或 `Esc` 停止。
- **后台预加载与旋转感知 LRU 缓存**：工作线程提前解码前后各 2 张，缓存按 `(路径, 旋转状态)` 追踪并带容量上限。
- **多格式解码与 EXIF**：默认通过 `image` 支持 JPEG、PNG、WebP、GIF、BMP、TIFF、ICO、QOI、PNM、TGA（自动 EXIF 方向纠偏）；预留 `svg`（`resvg`）、`jxl`（`jxl-oxide`）、`avif` 可选 feature；`kamadak-exif` 解析相机、镜头、光圈、快门、ISO、拍摄时间与方向。
- **缩略图栏（Filmstrip，`G`）**：默认收起以保持画面干净满框；按 `G` 或点击底部栏左下角缩略图按钮展开，图片数量 `>= 2` 时居中显示在状态栏上方，当前项 2px 强调色高亮，支持点击切换。
- **跨平台原生打印（`Ctrl/Cmd+P`）**：后台线程执行零阻塞，`src/print.rs` 严禁 shell 拼接防注入；Windows 通过 PowerShell 环境变量调用 `Start-Process -FilePath $env:VIEWRS_PRINT_PATH -Verb Print`（失败时自动回退 `mspaint.exe /p`），macOS 优先 `lp --`（无默认打印机回退「预览」），Linux 优先 `lp --` 并回退 `lpr --`。旋转后的图片会自动写入临时 PNG 保证所见即所得。
- **剪贴板与回收站**：`Ctrl+C` / `Cmd+C` 通过 `arboard` 复制图片；`Delete` 通过 `trash` 移入系统回收站 / 废纸篓并自动切到下一张。

## 零构建交互预览原型

双击用现代浏览器打开 `preview/viewrs-preview.html` 即可直接体验：
- 采用与原生端一致的 **Gemini 极简哑光双主题**（纯色悬浮面、1px 细边框、柔和圆角、零滤镜开销）。
- 提供 **「打开文件夹」按钮**（`webkitdirectory`）与**拖放文件夹递归读取**（`webkitGetAsEntry`），自动按自然序排序并显示底部进度条与 `正在加载 X / N…`。
- 完整支持下方全部 Windows 照片标准快捷键、`Ctrl/Cmd+P` 打印（`window.print()`）、`F5` 3 秒幻灯片播放与 `Delete` 4 秒可撤销 Toast。

## 完整快捷键表（兼容 Windows 图片查看器 / Windows 照片）

macOS 上 `secondary` 自动映射为 `Cmd`。

| 分类 | 快捷键 | 功能 |
| --- | --- | --- |
| 翻图与跳转 | `Left` / `Right`（或 `PageUp` / `PageDown`、`A` / `D`） | 上一张 / 下一张 |
| 翻图与跳转 | `Home` / `End` | 跳到第一张 / 最后一张 |
| 缩放 | `Ctrl` + `+` / `=`（或单按 `+` / `=`、滚轮上、小键盘 `+`） | 放大 |
| 缩放 | `Ctrl` + `-`（或单按 `-`、滚轮下、小键盘 `-`） | 缩小 |
| 缩放 | `Ctrl` + `0`（或单按 `0`） | 适应窗口 |
| 缩放 | `Ctrl` + `1`（或单按 `1`） | 1:1 实际尺寸 |
| 缩放 | 双击图片 | 适应窗口 ↔ 1:1 切换 |
| 旋转 | `Ctrl` + `R`（或单按 `R`） | 顺时针旋转 90° |
| 旋转 | `Ctrl` + `Shift` + `R`（或 `Shift` + `R`） | 逆时针旋转 90° |
| 查看与播放 | `F11`（或 `F`） | 全屏切换 |
| 查看与播放 | `F5` | 幻灯片播放 / 暂停（每 3 秒） |
| 查看与播放 | `Esc` | 优先退出幻灯片 / 全屏，再关闭信息浮层 |
| 文件与信息 | `Alt` + `Enter`（或 `I`） | 切换图片属性 / EXIF 信息浮层 |
| 文件与信息 | `Ctrl` + `O` | 打开文件（自动加载同文件夹全部图片） |
| 文件与信息 | `Ctrl` + `Shift` + `O` | 打开文件夹并加载全部图片 |
| 文件与信息 | `Ctrl` + `C` | 复制图片到剪贴板 |
| 文件与信息 | `Ctrl` + `P` | 打印当前图片（所见即所得：旋转后自动导出临时 PNG 再打印） |
| 文件与信息 | `Delete` | 移入回收站（预览版含 4 秒撤销） |
| 外观 | `G` / `T` / `L` | 切换缩略图栏 / 透明棋盘格 / 深浅双主题 |

## 系统依赖与构建指南

```bash
rustup update stable
cargo run --release
cargo run --release -- "C:\Pictures\album"
cargo build --release --features "svg,jxl,avif"
```

- **Windows**：安装 Visual Studio Build Tools 2022（「使用 C++ 的桌面开发」与 Windows 10/11 SDK）。
- **macOS**：`xcode-select --install`
- **Linux（Ubuntu / Debian）**：`sudo apt install -y build-essential pkg-config clang cmake libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libfontconfig1-dev libfreetype6-dev libvulkan-dev libasound2-dev`

## 协议说明

- 原创源码采用 **`MITNC-1.0`（SPDX: `LicenseRef-MITNC-1.0`）**，详见 [`LICENSE`](./LICENSE)。
- 公开发布前建议与 [`the-shop/mitnc`](https://github.com/the-shop/mitnc) 原文核对替换（保留 `Copyright (c) 2026 ViewRS Contributors`）。
- 第三方依赖库及参考项目协议见 [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md)。

## v0.2.13 更新说明

- **全图标化顶栏与底栏**：移除顶部文字按钮与底部文字开关，内置 23 个 Lucide 24×24 线框 SVG 图标（`assets/icons/`，通过 `gpui::AssetSource` 编译内嵌，零外部路径依赖），并新增顶部打印图标按钮（`Ctrl/Cmd+P`）。
- **窗口三键几何居中修复**：彻底移除 `—`、`□`、`×` Unicode 字符，改用精确 `viewBox="0 0 24 24"`、`stroke-width="1.5"` 居中的 `minus.svg` / `square.svg` / `x.svg`（`14×14px`，`44px` 等宽通高 Flex 居中）。
- **全量缩略图后台队列**：新增独立 `ThumbnailCache` + `ThumbnailLoader`（最长边 `160px`），从当前索引向两侧辐射加载文件夹内全部图片并自动刷新 UI，彻底解决第 4 张及后续缩略图长期灰色占位问题。
- **文案统一**：全面统一为自然简洁的「缩略图」。
- **应用图标（Windows exe / 任务栏 / Alt+Tab）**：内置 Gemini 极简哑光风矢量源 `assets/app-icon.svg`、`assets/icon.png`（512×512）及多尺寸 `assets/icon.ico`（16/32/48/64/128/256），由 `build.rs` 配合 `winresource` 在 Windows 构建时自动嵌入（macOS / Linux 零额外依赖）。

## v0.2.13 更新说明

- **通栏极简底部状态栏（`40px`）**：取消孤立悬浮圆角胶囊，改为与 `52px` 顶栏呼应的满宽贴底 `40px` 哑光状态栏（`1px` 顶部淡色分割线）。左侧为纯 SVG 缩略图开关（`images.svg`）与 `格式 · 宽 × 高 · 文件大小`，中间为 `1 / N`（或 `缓冲 X / N`）与 `3px` 蓝色进度条，右侧为 `−` / 百分比（点击切换适应↔1:1）/ `+` 缩放控件；缩略图条位于状态栏正上方。
- **100% 满框等比适配**：将 `src/viewer.rs` 中 `fit_zoom` 的 `0.94` 留白移除，并清零舞台多余 `padding`，横图/竖图打开即严丝合缝贴满可用宽高。同时修复了 `src/viewer.rs` 中误置在枚举体内的两个单元测试位置。
- **全屏沉浸式纯黑零占位**：浅色与深色模式下进入全屏（`F11` / `F`）一律强制纯黑背景 `#000000`，并将 `top_inset` 与 `bottom_inset` 清零，顶栏、缩略图条与底部状态栏均作为 `absolute` 覆盖层按需浮出，不再挤出白条或白边。

## v0.2.13 更新说明

- **修复窗口三键变空白**：`window_control_button` 此前仅在外层 `div` 设置了 `text_color`，未直接给 `svg()` 设置 `.text_color(rgb(palette.text_primary))` 与 `.flex_shrink_0()`，导致 GPUI 渲染 `<svg stroke="currentColor">` 时未继承颜色而不可见。现已与正常显示的 13 个工具栏 SVG 图标完全统一模板并显式固定 `44×52px` 尺寸。
- **空状态顶栏去重**：未打开图片时顶栏左侧仅保留品牌词 `ViewRS`，移除重复的文件名占位、竖分隔线与 `100%`。
- **空状态按钮主次区分**：主按钮「打开图片…」改为柔和 Gemini 蓝填充（深色 `#8AB4F8` 底 + `#131314` 深字，浅色 `#1A73E8` 底 + 白字），次按钮「打开文件夹…」保留哑光描边底，并显式 `flex items_center justify_center` 保证中文垂直居中。

## v0.2.13 更新说明

- **区分 `1:1 / 适应` 与 `全屏` 图标**：新增矢量 `assets/icons/actual-size.svg`（圆角矩形框内几何 `1:1` 线条，零字体依赖），替换顶栏中间组易与 `maximize.svg` 混淆的 `scan.svg`，`全屏` 继续保留四角展开/收起框（`maximize.svg` / `minimize.svg`）；预览页同步更新。

## v0.2.13 更新说明

- **默认不展开缩略图条**：`src/app.rs` 与 `preview/viewrs-preview.html` 的 `show_filmstrip` / `showFilmstrip` 初始值均改为 `false`，打开图片时画面默认 100% 干净满框；按 `G` 或点击底部左下角缩略图按钮即可展开/收起。
- **全按钮中文 Tooltip（附快捷键）**：基于 `gpui 0.3.0` 的 `StatefulInteractiveElement::tooltip` 新增极简哑光 `SimpleTooltip` 组件（深色 `#282A2C` 底 + `#E3E3E3` 字 + `1px #3C4043` 边框；浅色 `#1F1F1F` 底 + 白字，`6px` 圆角），完整覆盖顶栏、窗口三键与底部缩放/缩略图全部 20 个图标按钮；预览页同步完善 `title` / `aria-label`。

## v0.2.13 更新说明

- **新版应用图标（方案一：深色 V 形光圈）**：重绘无水印纯矢量 `assets/app-icon.svg`（透明背景 Windows 11 风格圆角矩形、哑光 `#1E1F20` → `#131314` 纵向微渐变、`#2F3133` 细边框与光圈环、居中 `#8AB4F8` / `#E3E3E3` 几何 V 形双翼与中心棱镜光点），同步渲染 `assets/icon.png`（512×512 RGBA）与包含 **16 / 24 / 32 / 48 / 64 / 128 / 256** 共 7 帧的 `assets/icon.ico`，保留 `build.rs` + `winresource = "0.1"` Windows 自动嵌入机制。

## v0.2.13 更新说明

- **透明底经典应用图标（适配 Windows 任务栏）**：去除黑色圆角矩形底板，整张画布 100% 透明；主体（平滑圆弧四角取景框 + 太阳 + 双山峰）放大至约 86% 占比，配色升级为高对比柔和蓝渐变 `#4C8DF6` → `#1A73E8`，重新生成 `assets/app-icon.svg`、`assets/icon.png`（512×512 RGBA 透明底）与包含 **16 / 24 / 32 / 48 / 64 / 128 / 256** 共 7 帧 32-bit 透明底的 `assets/icon.ico`。
- 完整保留 `v0.2.10` 的全部功能与修复（默认收起缩略图条、全按钮中文 Tooltip、右下角 `52px` 固定缩放宽度、三段稳定底栏、`actual-size.svg`、窗口三键显式着色、`build.rs` + `winresource` 集成）。

## v0.2.13 更新说明

- **最终应用图标（方案 B：Rust 齿轮 + 双色山日）**：基于高清 RGBA 原图精细清理隐藏底色、紧致裁切并居中缩放至约 90% 占比，导出 `assets/icon.png`（512×512 透明底）与包含 **16 / 24 / 32 / 48 / 64 / 128 / 256** 共 7 帧 32-bit 透明底的 `assets/icon.ico`。齿轮外围与内部天空 100% 透明，保留左侧雪山高光三角形，在浅米色与深色任务栏上均无白边、无锯齿。
- 完整保留 `v0.2.10` / `v0.2.12` 的全部功能与修复，及 `build.rs` + `winresource = "0.1"` Windows 自动图标嵌入。

## v0.2.14 更新说明
- **修复 Windows 打印命令报错**：`src/print.rs` 将 `Start-Process -LiteralPath` 修正为合法的 `-FilePath`（仍通过环境变量 `$env:VIEWRS_PRINT_PATH` 传参，零 shell 拼接），前置 `[Console]::OutputEncoding` / `$OutputEncoding` UTF-8 编码避免中文系统 stderr 乱码，并在 `Start-Process` 失败时自动回退至 `mspaint.exe /p`。
- **修复右下角缩放控件抖动与连点跳变**：`src/app.rs` 为 `bottom-status-bar` 及缩放按钮、顶栏、缩略图条、信息浮层补齐 `stop_propagation`，彻底阻止连续点击 `−` / `+` 冒泡触发根节点双击 `toggle_fit_actual`；`zoom-out-btn` / `zoom-toggle-btn` / `zoom-in-btn` 全部显式 `flex_shrink_0()`，百分比按钮锁定 `56px` 宽度并单行居中，`right_group` 去掉冗余 `flex_shrink_0()` 并设 `min_w(px(120.0))`；缩放前实时刷新 `viewport_size = self.stage_size(window)`。
- **修复 Toast 提示永久驻留**：`src/app.rs` 新增递增 `toast_seq` + `cx.spawn` 异步定时器自动清理（普通提示 `2.8s`，错误提示 `4.5s`），支持点击气泡立即关闭，并对多行超长 stderr 清洗为单行（最多 96 字符，限制 `max_w(px(560.0))`）。
- **顶栏左上角替换为应用图标**：移除左上角纯文字 `ViewRS`，改为内嵌透明底方案 B（Rust 齿轮 + 双色山日）小图标（`20×20` 居中，悬停显示 `ViewRS` Tooltip），零外部文件路径依赖。
