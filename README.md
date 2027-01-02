<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>极简、跨平台、GPU 加速的桌面图片查看器</strong></p>
  <p>基于 Rust 与 <a href="https://github.com/zed-industries/gpui">GPUI</a> 构建 · 亿级像素与超长图直开 · 系统原生 OCR · 兼容 Windows 照片快捷键</p>

  <p>
    <strong>简体中文</strong> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <a href="README.en.md">English</a> ·
    <a href="README.ja.md">日本語</a>
  </p>

  <p>
    <a href="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml"><img src="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/v/release/pandaJS404/ViewRS?display_name=tag&color=1A73E8" alt="Release" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/downloads/pandaJS404/ViewRS/total?color=1A73E8" alt="Downloads" /></a>
    <img src="https://img.shields.io/badge/Rust-2024%20edition-orange?logo=rust&logoColor=white" alt="Rust 2024" />
    <img src="https://img.shields.io/badge/GPUI-0.3.0-1A73E8" alt="GPUI 0.3.0" />
    <img src="https://img.shields.io/badge/Rust-Safe%20Core-2E7D32" alt="Safe Rust Core" />
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="License MIT" /></a>
  </p>

  <p>
    <a href="#下载与快速上手"><strong>快速下载</strong></a> •
    <a href="#界面预览">界面预览</a> •
    <a href="#为什么选择-viewrs">性能对比</a> •
    <a href="#支持的图片格式">格式支持</a> •
    <a href="#核心特性">核心特性</a> •
    <a href="#快捷键速查">快捷键</a> •
    <a href="#从源码构建">源码构建</a> •
    <a href="#常见问题faq">FAQ</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero.webp" alt="ViewRS" width="100%" />
</p>

---

**ViewRS** 是一款专注于「打开即看、轻量克制、丝滑顺手」的开源图片查看器。采用哑光纯色 Gemini 极简双主题（零玻璃模糊开销、`1px` 细边框），将系统标题栏与单行工具栏融为一体，并在后台自动完成目录扫描、缩略图渲染与邻近原图预加载。

- 面对日常照片：秒开、省内存、零广告、启动零网络请求；
- 面对超长条漫 / 亿级像素 / 1.9 GB 古籍长卷：流式跳行下采样、压缩分段切片与高分屏真 `1:1` 视口锐化；
- 面对日常办公：系统原生 OCR 实况文本、全屏沉浸幻灯片、EXIF / GPS / AI 参数解析、轻量裁剪、批量转码与单作业多页打印。

> 如果你厌倦了启动缓慢、广告冗余或功能臃肿的看图软件，ViewRS 提供了一套干净、原生、跨平台的替代方案。

## 下载与快速上手

### 方式一：包管理器一键安装（推荐）

- **Windows（WinGet，现已正式可用）**：
  ```powershell
  winget install pandaJS404.ViewRS
  ```

### 方式二：下载预编译发行包

1. 前往 [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases) 下载对应平台的安装包或便携包：

   | 平台 | 推荐安装包 | 绿色便携包 |
   | --- | --- | --- |
   | **Windows (x64)** | `ViewRS-v*-windows-x64-setup.exe`（安装向导）<br />`ViewRS-v*-windows-x64.msi`（标准 MSI） | `ViewRS-v*-windows-x64.zip` |
   | **macOS (Apple Silicon)** | `ViewRS-v*-macos-arm64.dmg`（拖入 Applications） | `ViewRS-v*-macos-arm64.tar.gz` |
   | **macOS (Intel)** | `ViewRS-v*-macos-x64.dmg`（拖入 Applications） | `ViewRS-v*-macos-x64.tar.gz` |
   | **Linux (x64)** | `ViewRS-v*-linux-x64.deb`（Debian / Ubuntu） | `ViewRS-v*-linux-x64.tar.gz` |

2. （可选）校验 SHA-256 完整性：
   ```powershell
   # Windows PowerShell
   Get-FileHash .\ViewRS-*-windows-x64* -Algorithm SHA256
   Get-Content .\ViewRS-*-windows-x64*.sha256
   ```
   ```bash
   # macOS / Linux
   sha256sum -c ViewRS-*.sha256
   ```
3. **安装说明**：
   - **Windows**：双击 `setup.exe` 或 `.msi` 即可安装（固定安装到当前用户目录 `%LocalAppData%\Programs\ViewRS`，无需管理员权限，自动避免双份安装，并注册快捷方式与「打开方式」）；若下载的是 `.zip` 绿色便携包，解压后直接运行 `viewrs.exe`，在同目录新建空文件 `portable`（或 `data/settings.ini`）即可将配置存放在 `<exe_dir>/data/`（若目录只读则自动安全回退至系统配置目录）。
   - **macOS**：打开 `.dmg`，将 `ViewRS.app` 拖入 `Applications` 即可。
   - **Linux**：运行 `sudo apt install ./ViewRS-*-linux-x64.deb`（自动注册应用菜单图标与文件关联）。

> [!TIP]
> **首次启动安全提示（Windows 正式代码签名证书由 SignPath Foundation 审核签发中）**：
> - **Windows（SmartScreen 提示「已保护你的电脑」）**：点击 **「更多信息」→「仍要运行」**（所有发布包均附 `.sha256` 校验文件供核验）。
> - **macOS（提示「已损坏」或「无法验证开发者」）**：右键 `ViewRS.app` → **「打开」**；若仍拦截，在终端执行一次：
>   ```bash
>   xattr -cr /Applications/ViewRS.app
>   ```

### 方式三：常用启动方式

- **双击打开**：进入空状态界面后，点击「打开图片…」/「打开文件夹…」，或直接拖入任意图片/文件夹。
- **命令行打开指定图片或目录**：
  ```powershell
  # Windows
  .\viewrs.exe "C:\Pictures\album"
  .\viewrs.exe "C:\Pictures\album\cover.jpg"
  ```
  ```bash
  # macOS / Linux
  ./viewrs ~/Pictures/album
  ```
- **Windows 设为默认看图程序**：右键任意 `.jpg` / `.png` → **打开方式** → **选择其他应用** → 选中 `viewrs.exe` 并勾选 **始终使用此应用打开**。

## 界面预览

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="深色主题" />
      <br /><sub><b>深色主题（默认）</b> — 画布 <code>#131314</code>，护眼耐看，适合暗光与修图审片</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="浅色主题" />
      <br /><sub><b>浅色主题（按 <code>L</code> 切换）</b> — 画布 <code>#F8F9FA</code>，清爽通透，适合日常浏览</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/screenshot-filmstrip-exif.webp" alt="缩略图栏与 EXIF 信息浮层" width="100%" />
  <br /><sub><b>缩略图栏（<code>G</code>）+ 图片信息浮层（<code>I</code> / <code>Alt+Enter</code>）</b> — 后台全量辐射解码缩略图，默认收起不挡画面</sub>
</p>

<p align="center">
  <img src="docs/images/screenshot-print-preview.webp" alt="内置现代中文打印预览与批量打印对话框" width="100%" />
  <br /><sub><b>打印预览与批量打印（<code>Ctrl/Cmd+P</code>）</b> — 支持当前 / 全部 / 自选范围、自动方向、实时预览与单作业多页输出</sub>
</p>

## 为什么选择 ViewRS

<p align="center">
  <img src="docs/promo/compare.webp" alt="ViewRS 与 Windows 11 照片实测性能对比" width="640" />
</p>

| 实测指标（数值越低越好） | ViewRS `v0.2.26` | Windows 11 照片 | 优势 |
| --- | --- | --- | --- |
| **体积（下载 / 安装后）** | **~7 MB** 安装包（`v0.2.37` Win `7.28 MB` / macOS `8.53 MB`）· **20.94 MB** 单文件（含 SVG/JXL/OCR/AVIF 与 63 图标） | 881.2 MB | **小 42.1×**（节省 97.6%） |
| **窗口就绪耗时（5 轮中位数）** | **124 ms**（124–125 ms） | 348 ms（333–348 ms） | **快 2.8×**（节省 64.4%） |
| **专用内存 `PrivateWS`（标准 JPEG）** | **30.3 MB**（1 进程） | 142.0 MB（2 进程） | **省 4.7×**（降低 78.7%） |
| **专用内存 `PrivateWS`（4K PNG 目录）** | **50.6 MB**（1 进程） | 184.7 MB（2 进程） | **省 3.7×**（降低 72.6%） |
| **专用内存 `PrivateWS`（16 张 3844×2164 JPG 目录）** | **59.8 MB**（1 进程，2048px 显示代理） | 186.6 MB（2 进程） | **省 3.1×**（降低 68.0%） |
| **总工作集 `TotalWS`（标准 JPEG）** | **63.0 MB** | 350.4 MB | **省 5.6×**（降低 82.0%） |

### 功能对比：ViewRS vs Windows 11 照片

| 功能维度 | ViewRS | Windows 11 照片 |
| --- | --- | --- |
| **基础光栅格式**（JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA） | ✅ 原生内置 | ✅ |
| **SVG / SVGZ 与 JPEG XL（`.jxl`）** | ✅ 默认内置（`resvg` / `jxl-oxide`） | ⚠️ 部分需扩展或不支持 |
| **AVIF（免版税标准）** | ✅ 系统原生零依赖（Win 免费 AV1 扩展 / macOS 13+） | ⚠️ 需系统扩展 |
| **相机 RAW 内嵌预览**（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2 等） | ✅ 提取最大内嵌 JPEG 秒开（多为全尺寸） | ⚠️ 需扩展 |
| **HEIC / HEIF / LIVP / 视频播放与剪辑** | ❌ 暂未支持（HEIC/HEIF 底层 HEVC/H.265 含商业专利授权限制；已内置免版税 AVIF/JXL） | ✅（部分需付费扩展） |
| **内嵌 ICC 色彩管理（Display P3 / Adobe RGB → sRGB）** | ✅ 纯 Rust ICC v2/v4 自动转换，不发灰不偏色 | ✅ |
| **超长条漫 / 网页长截图（最高 `262,144px`）** | ✅ 压缩分段切片 + 离屏显存回收（原宽 1:1 锐利） | ⚠️ 仅基础缩放 |
| **亿级像素 / 超大未压缩 TIFF（如 1.9 GB 古籍长卷）** | ✅ 流式跳行下采样 + JPEG DCT 缩解，防 OOM | ⚠️ 易卡顿或打开失败 |
| **高分屏真 1:1 与放大锐化（Windows HiDPI / Retina）** | ✅ 物理像素点对点 + SIMD `CatmullRom` 视口锐化 | ⚠️ 基础缩放 |
| **系统原生 OCR 实况文本（`O`）** | ✅ 原位划选 / 词行选择 / 复制（零外部模型） | ✅（仅 Windows） |
| **Windows 资源管理器缩略图补全（可选 DLL）** | ✅ JXL/SVGZ/TGA/PNM/QOI/ICO/超大 TIFF（不覆盖第三方） | ❌ |
| **动图播放控制（GIF / WebP / APNG）** | ✅ `Space` 暂停/继续 + 帧进度 | ⚠️ 仅基础播放 |
| **自由拖拽平移 / 光标缩放 / 严格居中 / 自然序翻图** | ✅ | ⚠️ 无严格自然序保证 |
| **透明棋盘格背景 / 深浅双主题** | ✅（`T` / `L`） | ❌ |
| **EXIF 拍摄参数** | ✅（`I` 按需延迟加载） | ✅ |
| **EXIF GPS 坐标 + 一键打开地图** | ✅（OpenStreetMap） | ⚠️ 仅地点显示 |
| **AI 生成参数解析（SD / ComfyUI / NovelAI / MJ 等）** | ✅ 自动解析 + 一键复制 | ❌ |
| **轻量编辑（裁剪 / 翻转 / 旋转 / 调色 / 灰度 / 反色）** | ✅（`Ctrl+E` 另存副本，无损原图） | ✅ |
| **批量格式转换与缩放（8 种格式，防覆盖）** | ✅（`Ctrl+S`） | ❌ 仅单张另存 |
| **打印预览 & 批量单作业多页打印** | ✅（`Ctrl+P`） | ✅ |
| **设为桌面 / 锁屏壁纸** | ✅（Windows 桌面+锁屏 / macOS & Linux 桌面，非原生格式自动转码） | ✅ |
| **涂鸦标注 / AI 消除 / 背景虚化** | ❌ | ✅ |
| **标准沉浸式幻灯片 / 复制 / 回收站** | ✅（`F6` 全屏黑底 + `Space` 暂停 / `Ctrl+C` / `Delete`） | ✅ |
| **跨平台支持（Windows / macOS / Linux）** | ✅ | ❌ 仅 Windows |
| **零广告、零云盘绑定、启动零网络请求** | ✅ | ❌ |

| 维度 | ViewRS 的做法 |
| --- | --- |
| **启动与渲染** | 原生 Rust + GPUI GPU 渲染（Direct3D 11 / Metal / Vulkan），零浏览器内核开销 |
| **界面与专注度** | 一体化单层顶栏 + 通栏 `40px` 底栏，窗口与全屏统一支持工具栏自动隐藏（常驻 / 2–5s / 隐藏）及唤醒方式配置，小窗口自动紧凑隐藏，全屏与幻灯片模式强制纯黑 |
| **翻图速度与低内存** | SIMD（AVX2 / SSE4.1 / NEON）高速 `2048px` 显示代理 + 超长图压缩分段切片 + 异步非阻塞解码 + 方向预读（±1 张）+ `3 张 / 32 MiB` 旋转感知 LRU 缓存 |
| **操作习惯** | 完整兼容 Windows 图片查看器 / Windows 照片（Photos）标准快捷键，macOS 自动映射 `Cmd` |
| **安全性** | 核心业务代码零 `unsafe`（仅 `src/win32_window.rs` 隔离少量 Win32 窗口 FFI）、零 `catch_unwind`、打印与系统调用严禁 shell 字符串拼接 |
| **分发体积** | 63 个统一规范 Lucide SVG 与透明底应用图标编译内嵌，单文件 `.exe` 解压即用，零外部资源目录依赖 |

## 支持的图片格式

共支持 **43 种图片扩展名**，全部通过文件头魔数自动识别（防后缀名伪装）：

| 分类 | 扩展名 | 启用方式与特性 | EXIF 方向 |
| --- | --- | --- | :---: |
| **常用光栅** | <kbd>.jpg</kbd> <kbd>.jpeg</kbd> <kbd>.png</kbd> <kbd>.webp</kbd> <kbd>.bmp</kbd> <kbd>.tif</kbd> <kbd>.tiff</kbd> <kbd>.ico</kbd> | 默认内置；含纯 Rust ICC 色彩管理、JPEG DCT 缩解与超大 TIFF 流式解码 | ✅ |
| **多帧动图** | <kbd>.gif</kbd> <kbd>.webp</kbd> <kbd>.png</kbd> *(APNG)* | 默认内置；支持 `Space` 暂停/继续、帧进度显示与旋转后继续播放 | — |
| **现代与矢量** | <kbd>.avif</kbd> <kbd>.jxl</kbd> <kbd>.svg</kbd> <kbd>.svgz</kbd> | JXL（`jxl-oxide`）/ SVG（`resvg`）默认内置；AVIF 走系统原生零依赖（Win WIC / macOS 13+） | ✅ |
| **传统与专业** | <kbd>.qoi</kbd> <kbd>.tga</kbd> <kbd>.pnm</kbd> <kbd>.ppm</kbd> <kbd>.pgm</kbd> <kbd>.pbm</kbd> | 默认内置；Windows 支持可选资源管理器缩略图补全 | — |
| **相机 RAW** *(24 种)* | **佳能** <kbd>.cr2</kbd> <kbd>.cr3</kbd> <kbd>.crw</kbd><br />**尼康** <kbd>.nef</kbd> <kbd>.nrw</kbd><br />**索尼** <kbd>.arw</kbd> <kbd>.sr2</kbd> <kbd>.srf</kbd><br />**富士 / OM / 松下** <kbd>.raf</kbd> <kbd>.orf</kbd> <kbd>.rw2</kbd><br />**通用 / 其他** <kbd>.dng</kbd> <kbd>.pef</kbd> <kbd>.srw</kbd> <kbd>.x3f</kbd> <kbd>.mrw</kbd> <kbd>.erf</kbd> <kbd>.kdc</kbd> <kbd>.dcr</kbd> <kbd>.iiq</kbd> <kbd>.3fr</kbd> <kbd>.rwl</kbd> <kbd>.gpr</kbd> <kbd>.raw</kbd> | 默认内置（提取容器内最大内嵌 JPEG 预览图秒开，不做去马赛克；佳能 / 尼康 / 索尼新机型 / DNG 多为全尺寸，富士 / OM / 松下等为 1616–4416px 级） | ✅ |

## 核心特性

- **显示模式与无边框贴图（`3`）**：在「设置 → 浏览与播放 → 显示模式」中选择 **记住选择（默认）** / **适应窗口** / **1:1** / **无边框贴图**；无边框贴图支持紧贴图片比例去白边、鼠标移入顶部浮现精简悬浮栏（含文件名）、滚轮等比缩放窗口、`Ctrl+Shift+滚轮` 调节窗口透明度、精简右键菜单与默认置顶开关。

- **打开即加载整个文件夹**：无论双击、命令行传参、拖放单图 / 文件夹还是对话框选择，均自动扫描同目录全部受支持图片，并按自然序排列（如 `img2.png < img10.png`）。
- **100% 满框等比适配与严格居中**：打开或旋转后无多余留白自动贴满可用画布；放大拖拽偏离中心后，连续缩小回窗口范围内时逐轴严格归零居中。
- **缩放、高分屏真 1:1 与超长图分段切片**：支持光标为中心滚轮缩放（`0.5%`–`1000%`）、左键拖拽平移、双击 `适应 ↔ 1:1` 切换、顺/逆时针 `90°` 旋转；Windows 125%/150%/200% 与 macOS Retina 屏下 `1:1` 严格按物理屏幕像素点对点渲染，放大 `> 105%` 静止时启用后台 SIMD `CatmullRom` 视口锐化；单边最高支持 `262,144px` 超长条漫/长截图压缩分段切片与离屏显存即时回收。
- **缩略图栏（`G`）与悬浮左右翻图**：缩略图栏默认收起，展开后自动以当前图为居中滑动窗口跟随视角并支持滚轮翻图；画布两侧提供可自动收起的 `<` / `>` 切换按钮（鼠标移入显现，隐藏时长可在设置中配置），并支持 `Ctrl/Cmd + 滚轮` 快捷切图与 VSync 满帧双层过渡动画（`淡入` / `滑动` / `缩放` / `无`，旧图滑出 + 新图滑入）。
- **动图多帧播放（`Space`）与纯 Rust ICC 色彩管理**：自动识别 **GIF / WebP / APNG** 动图并循环播放（遵循浏览器延迟归一化与内存/帧数上限保护），支持 `Space` 或点击底栏播放按钮随时暂停/继续并实时显示帧进度，旋转后仍保持动图播放；内置零依赖纯 Rust ICC v2/v4 RGB 色彩管理，自动将 Display P3 / Adobe RGB 等广色域配置文件精准转换至 sRGB。
- **EXIF 信息、GPS 地图与 AI 元数据浮层（`I` / `Alt+Enter`）**：按需延迟加载，通过 `kamadak-exif` 展示文件名、分辨率、体积、格式、相机、镜头、光圈、快门、ISO、拍摄时间与原始方向；检测到 **EXIF GPS** 时展示十进制坐标/海拔并提供 **一键「在地图中打开 ↗」**（OpenStreetMap）；检测到 **AI 生成参数**（PNG `tEXt` / `zTXt` / 压缩及未压缩 `iTXt`、EXIF `UserComment` / `ImageDescription` / `Software`、XMP `<dc:description>`：Stable Diffusion / Forge / NovelAI / ComfyUI / SwarmUI / InvokeAI / DreamStudio / Midjourney）时自动解析正向/反向提示词与生成参数，支持 **一键复制完整提示词**。
- **内置现代中文打印预览 & 批量打印（`Ctrl/Cmd+P`）**：采用与双主题一致的双栏打印对话框，自动读取系统真实打印机列表；支持 **单张 / 全部 / 自选批量打印** 与右侧 **实时翻页预览（`‹ 1 / N ›`）**；支持 **自动（每页按宽高比匹配）/ 纵向 / 横向**、**A4 / A3 / Letter**、**完整适合（默认不裁切）/ 填充页面**、**页边距（正常 / 窄 / 无）** 与 **份数**。多张图片合并为**单个多页打印作业**（`Microsoft Print to PDF` 只弹一次保存框即可导出多页 PDF），由 Windows `.NET PrintDocument` 或 macOS / Linux CUPS `lp` 无黑框精准输出。
- **标准沉浸式幻灯片（`F6`）、刷新、重命名、剪贴板与回收站**：按 `F6` 或点击播放按钮进入标准全屏沉浸放映（默认自动全屏、纯黑画布、隐藏顶/底栏与缩略图条，可在「设置 → 浏览与播放 → 幻灯片」调整间隔 `1–10s` 与是否自动全屏）；播放中鼠标移动自动在底部浮现极简控制胶囊（上一张 / 暂停或继续 / 下一张 / 进度 / 退出），支持 `Space` 暂停/继续、`← / →` 手动切图并重置倒计时、`Esc` 或 `F6` 一键退出并自动恢复原窗口状态；按 `F5` / `Ctrl/Cmd+R` 或右键「刷新」可强制重载当前图并重扫目录（切回窗口也会自动检测当前图文件变化并静默重载）；双击左上角文件名或按 `F2` 可就地重命名（支持中文输入法，锁定原格式）；`Ctrl/Cmd+C` 复制图像或选中文字；`Delete` 经二次确认（支持 `Enter` 确认）后安全移入系统回收站。
- **跨平台系统原生 OCR 实况文本（`O`）**：零外部深度学习模型、零体积暴涨（Windows 原生 WinRT `OcrEngine` / macOS Apple Vision / Linux `tesseract`），按 `O`、点击底部右下角扫描图标或右键菜单即可原位提取文字；采用仿 macOS 实况文本三层轻蒙层与 I-beam 光标，支持自由按字符划选、双击选词、三击选行、`Ctrl/Cmd+A` 全选、`Ctrl/Cmd+C` 或悬浮 `[复制]` 胶囊复制，以及右键切换按行/单行合并与识别语言。
- **内置轻量编辑与可视化裁剪（`Ctrl/Cmd+E`）**：支持在预览图上**直接拖拽框选/移动裁剪框**（`自由` / `1:1` / `4:3` / `16:9` / `3:4` / `9:16` 比例锁定与实时尺寸提示）、水平/垂直翻转、90° 旋转、亮度/对比度/饱和度、灰度与反色，支持一键「复制」与按原格式「保存」（默认原路径存副本，可在设置中开启覆盖原图）。
- **批量格式转换与缩放（`Ctrl/Cmd+S`）**：支持 `当前` / `全部` / `自选` 范围一键转换为 `PNG` / `JPEG`（质量预设 `75–100`）/ `WebP` / `BMP` / `TIFF` / `ICO` / `QOI` / `TGA`，支持百分比与限长缩放、直接「保存」到当前路径、自定义输出目录与自动防覆盖重命名。
- **左右分栏 Cell Group 设置中心（`Ctrl/Cmd+,`）**：整合「外观与显示」「浏览与播放」「默认应用」「快捷键」「关于与更新」五大分区，全部偏好自动持久化到本地 `settings.ini`（绿色便携版在程序目录放 `portable` 文件或 `data/settings.ini` 即可开启便携存储，不可写时自动回退系统配置目录）；支持 **简体中文 / 繁體中文 / English / 日本語 / Русский** 5 语言实时切换（跟随系统自动识别）、**图片排序方式**（单列下拉 + `↑ / ↓` 切换，支持名称自然序 / 修改日期 / 创建日期 / 大小 / 扩展名，切换即时原地重排）、**界面文字大小（小 / 中 / 大）**、**工具栏隐藏与唤醒方式**（常驻 / 2–5s / 隐藏；仅鼠标 / 鼠标或键盘）、「启动窗口」（记住上次 / 默认 / 最大化 / 全屏，多屏拔屏自动居中兜底）、「自由拖动图片」、「按 `Esc` 退出应用」与「鼠标中键」（无 / 1:1 切换 / 关闭窗口）配置；「默认应用」针对当前构建支持的格式逐项提供彩色图标 + 开关配置，带 **24 小时本地磁盘缓存**，Windows 仅写 `HKCU`（零管理员权限）并支持一键开关 **Windows 资源管理器缩略图扩展（`viewrs_thumb.dll`）**（在系统文件夹直接预览 `.jxl` / `.svgz` / `.tga` / `.pnm` / `.qoi` / `.ico` 与超大 TIFF）。
- **精简画布右键菜单、设为壁纸与系统原生「打开方式」（`Alt+E` / `⌥E`）**：右键顶部集成 4 个高频图标快捷按钮（复制图片、左转 90°、右转 90°、适应 / 1:1 切换），下方提供水平/垂直翻转、无边框贴图、全屏、图片信息、OCR、编辑、打开方式（直接唤起系统原生程序列表）、**设为壁纸**（Windows 桌面+锁屏 / macOS & Linux 桌面，非原生格式自动转码 PNG）、转换格式、打印、在资源管理器/访达中显示、重命名、移入回收站与设置。
- **仿 macOS 弹性缩略图栏**：支持在设置中自定义显示数量（`5 / 7 / 9 / 11 / 15` 张），采用无边框悬浮轨道与临界阻尼弹簧滑动动画；切图未命中高清缓存时 0ms 使用缩略图同帧占位。
- **自动/手动检查更新 & Windows 一键静默升级**：默认开启自动检查更新（启动 60 秒后执行、24 小时节流，可在设置中关闭）；优先直连 GitHub Releases 检查与下载，不可达或超时时自动回退至 Cloudflare 边缘缓存源（`dl.942159879.xyz`）；下载内置实时进度条并严格限制受信任 HTTPS 域名与强制校验 **SHA-256**，Windows 支持一键静默覆盖安装并自动重启（升级后首次启动弹出简洁更新说明），macOS / Linux 一键跳转下载页。
- **自动消失提示气泡（Toast）**：普通提示 `2.8s`、错误提示 `4.5s` 自动消失，支持点击气泡或按 `Esc` 立即关闭，多行超长报错自动清洗为单行截断。
- **全按钮中文 Tooltip**：顶栏、窗口三键与底栏全部 20+ 图标按钮均附中文名称与快捷键提示。

### 双主题色板

<table>
  <thead>
    <tr>
      <th align="left" width="240">角色</th>
      <th align="left" width="340">深色主题（默认）</th>
      <th align="left" width="340">浅色主题</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td>画布背景</td>
      <td><img src="docs/images/swatches/131314.svg" width="14" height="14" align="absmiddle" alt="#131314" /> <code>#131314</code></td>
      <td><img src="docs/images/swatches/f8f9fa.svg" width="14" height="14" align="absmiddle" alt="#F8F9FA" /> <code>#F8F9FA</code></td>
    </tr>
    <tr>
      <td>悬浮栏 / 状态栏</td>
      <td><img src="docs/images/swatches/1e1f20.svg" width="14" height="14" align="absmiddle" alt="#1E1F20" /> <code>#1E1F20</code></td>
      <td><img src="docs/images/swatches/ffffff.svg" width="14" height="14" align="absmiddle" alt="#FFFFFF" /> <code>#FFFFFF</code></td>
    </tr>
    <tr>
      <td>1px 细边框</td>
      <td><img src="docs/images/swatches/2f3133.svg" width="14" height="14" align="absmiddle" alt="#2F3133" /> <code>#2F3133</code></td>
      <td><img src="docs/images/swatches/dadce0.svg" width="14" height="14" align="absmiddle" alt="#DADCE0" /> <code>#DADCE0</code></td>
    </tr>
    <tr>
      <td>悬停背景</td>
      <td><img src="docs/images/swatches/2b2d30.svg" width="14" height="14" align="absmiddle" alt="#2B2D30" /> <code>#2B2D30</code></td>
      <td><img src="docs/images/swatches/f0f4f9.svg" width="14" height="14" align="absmiddle" alt="#F0F4F9" /> <code>#F0F4F9</code></td>
    </tr>
    <tr>
      <td>主文字</td>
      <td><img src="docs/images/swatches/e3e3e3.svg" width="14" height="14" align="absmiddle" alt="#E3E3E3" /> <code>#E3E3E3</code></td>
      <td><img src="docs/images/swatches/1f1f1f.svg" width="14" height="14" align="absmiddle" alt="#1F1F1F" /> <code>#1F1F1F</code></td>
    </tr>
    <tr>
      <td>次文字</td>
      <td><img src="docs/images/swatches/9aa0a6.svg" width="14" height="14" align="absmiddle" alt="#9AA0A6" /> <code>#9AA0A6</code></td>
      <td><img src="docs/images/swatches/5f6368.svg" width="14" height="14" align="absmiddle" alt="#5F6368" /> <code>#5F6368</code></td>
    </tr>
    <tr>
      <td>强调色</td>
      <td><img src="docs/images/swatches/8ab4f8.svg" width="14" height="14" align="absmiddle" alt="#8AB4F8" /> <code>#8AB4F8</code></td>
      <td><img src="docs/images/swatches/1a73e8.svg" width="14" height="14" align="absmiddle" alt="#1A73E8" /> <code>#1A73E8</code></td>
    </tr>
  </tbody>
</table>

## 快捷键速查

在 macOS 上，<kbd>Ctrl</kbd> 自动映射为 <kbd>Cmd</kbd>。

<table>
  <thead>
    <tr>
      <th align="left" width="400">快捷键 / 鼠标手势</th>
      <th align="left" width="520">功能</th>
    </tr>
  </thead>
  <tbody>
    <tr><td colspan="2"><strong>浏览、缩放与旋转</strong></td></tr>
    <tr>
      <td><kbd>←</kbd> <kbd>→</kbd> · <kbd>PageUp</kbd> <kbd>PageDown</kbd> · <kbd>A</kbd> <kbd>D</kbd> · <kbd>Ctrl</kbd>+<kbd>滚轮</kbd> · 鼠标侧键</td>
      <td>上一张 / 下一张</td>
    </tr>
    <tr>
      <td><kbd>Home</kbd> / <kbd>End</kbd></td>
      <td>跳到第一张 / 最后一张</td>
    </tr>
    <tr>
      <td>放大后 <kbd>↑</kbd> <kbd>↓</kbd> <kbd>←</kbd> <kbd>→</kbd> · 左键拖拽</td>
      <td>平滑平移画布</td>
    </tr>
    <tr>
      <td><kbd>+</kbd> / <kbd>-</kbd>（或 <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>-</kbd>、滚轮）</td>
      <td>放大 / 缩小</td>
    </tr>
    <tr>
      <td><kbd>1</kbd> / <kbd>2</kbd> / 双击图片</td>
      <td>适应窗口 / <code>1:1</code> 实际尺寸 / <code>适应 ↔ 1:1</code> 切换</td>
    </tr>
    <tr>
      <td><kbd>3</kbd>（或 <kbd>Ctrl</kbd>+<kbd>3</kbd>）</td>
      <td>无边框贴图模式（滚轮缩放窗口、<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>滚轮</kbd> 调透明度、<kbd>Esc</kbd> 退出）</td>
    </tr>
    <tr>
      <td><kbd>R</kbd> / <kbd>Shift</kbd>+<kbd>R</kbd></td>
      <td>顺时针 / 逆时针旋转 <code>90°</code></td>
    </tr>
    <tr>
      <td><kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>Shift</kbd>+<kbd>V</kbd></td>
      <td>水平 / 垂直翻转</td>
    </tr>
    <tr><td colspan="2"><strong>视图、播放与外观</strong></td></tr>
    <tr>
      <td><kbd>F11</kbd> / <kbd>F</kbd></td>
      <td>切换沉浸式纯黑全屏</td>
    </tr>
    <tr>
      <td><kbd>F6</kbd></td>
      <td>开始 / 退出沉浸式幻灯片（默认全屏，间隔可在设置中调整）</td>
    </tr>
    <tr>
      <td><kbd>Space</kbd></td>
      <td>暂停 / 继续幻灯片（非幻灯片模式：播放 / 暂停 GIF・WebP・APNG 动图）</td>
    </tr>
    <tr>
      <td><kbd>F5</kbd> / <kbd>Ctrl</kbd>+<kbd>R</kbd></td>
      <td>刷新当前图片并重扫目录（保留缩放与平移位置）</td>
    </tr>
    <tr>
      <td><kbd>G</kbd> · <kbd>H</kbd> · <kbd>T</kbd> · <kbd>L</kbd></td>
      <td>缩略图栏 · 显示/隐藏工具栏 · 透明棋盘格 · 深浅双主题</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>T</kbd></td>
      <td>切换窗口置顶</td>
    </tr>
    <tr>
      <td><kbd>Esc</kbd></td>
      <td>逐层退出幻灯片 → 弹窗/菜单 → OCR → 贴图 → 全屏 → 信息 → 恢复工具栏（设置可开启退出应用）</td>
    </tr>
    <tr>
      <td>右键画布 / 中键画布</td>
      <td>精简右键菜单 / 中键快捷操作（设置可配）</td>
    </tr>
    <tr><td colspan="2"><strong>文件、OCR 与工具</strong></td></tr>
    <tr>
      <td><kbd>I</kbd> / <kbd>Ctrl</kbd>+<kbd>I</kbd> / <kbd>Alt</kbd>+<kbd>Enter</kbd></td>
      <td>切换 EXIF / GPS / AI 图片信息浮层</td>
    </tr>
    <tr>
      <td><kbd>O</kbd> / <kbd>Ctrl</kbd>+<kbd>A</kbd></td>
      <td>识别文字（系统原生 OCR 实况文本）/ 实况文本全选</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>O</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd></td>
      <td>打开图片 / 打开文件夹</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>W</kbd></td>
      <td>关闭当前图片回到启动页（空页再按退出窗口）</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>C</kbd></td>
      <td>复制当前图片（OCR 有选区时复制选中文字）</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>E</kbd> / <kbd>Alt</kbd>+<kbd>E</kbd></td>
      <td>轻量编辑与裁剪 / 系统原生「打开方式…」（macOS 为 <kbd>⌥</kbd>+<kbd>E</kbd>）</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>S</kbd> / <kbd>Ctrl</kbd>+<kbd>P</kbd></td>
      <td>批量格式转换与缩放 / 打印预览与批量打印</td>
    </tr>
    <tr>
      <td><kbd>F2</kbd> / 双击左上角文件名</td>
      <td>原地重命名（锁定原格式）</td>
    </tr>
    <tr>
      <td><kbd>Delete</kbd></td>
      <td>移入系统回收站（二次确认，支持 <kbd>Enter</kbd> 确认）</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>,</kbd></td>
      <td>打开设置中心</td>
    </tr>
  </tbody>
</table>

## 从源码构建

### 系统依赖

- **Rust**：Stable 工具链（`edition = "2024"`），建议先执行 `rustup update stable`。
- **Windows**：安装 Visual Studio Build Tools 2022（勾选「使用 C++ 的桌面开发」与 Windows 10/11 SDK）。
- **macOS**：`xcode-select --install`
- **Linux（Ubuntu / Debian）**：
  ```bash
  sudo apt install -y build-essential pkg-config clang cmake \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libfontconfig1-dev libfreetype6-dev libvulkan-dev libasound2-dev
  ```

### 编译与运行

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS

# 构建并运行 Release 版本（启用 thin LTO、strip 与 panic=abort）
cargo run --release

# 启动时直接打开文件夹或图片
cargo run --release -- "C:\Pictures\album"

# 完整构建（SVG / JPEG XL 已内置，AVIF 默认走系统原生解码）
cargo build --release
```

### 本地开发检查

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 架构概览

```mermaid
flowchart LR
    Input["命令行 / 拖放 / 对话框"] --> Scanner["scanner.rs<br/>自然序扫描目录"]
    Scanner --> App["app/<br/>GPUI 主视图与交互"]
    App --> Cache["cache.rs<br/>3 张 / 32 MiB LRU 缓存"]
    App --> Preloader["Preloader 线程<br/>零延迟 ±1 方向预读"]
    App --> Thumbs["ThumbnailLoader 线程<br/>按需 160px SIMD 缩略图"]
    Preloader --> Decoder["decoder.rs<br/>SIMD 缩放 / 代理 / 分段切片 / 锐化"]
    Thumbs --> Decoder
    Cache --> Decoder
    App --> Viewer["viewer.rs<br/>HiDPI 1:1 / 居中 / 自由平移"]
    App --> Ocr["ocr.rs<br/>跨平台系统原生 OCR"]
    App --> Meta["metadata.rs<br/>EXIF / GPS / AI 参数"]
    App --> Editor["editor.rs<br/>轻量编辑 / 格式转换"]
    App --> Print["print.rs<br/>无 shell 拼接原生打印"]
    App --> Updater["updater.rs<br/>双源检查 / SHA-256 升级"]
```

```text
ViewRS/
├── assets/               # 应用图标（svg/png/ico）与 63 个内嵌 Lucide SVG 图标
├── crates/viewrs-thumb/  # Windows 可选资源管理器缩略图扩展 DLL（JXL/SVGZ/TGA/PNM/QOI/ICO/超大 TIFF）
├── docs/images/          # README 实机截图（WebP）与 Star History 曲线图
├── src/
│   ├── main.rs           # 应用入口与一体化标题栏配置
│   ├── app/              # 主视图与交互控制器（主题/组件/工具栏/幻灯片/OCR 实况文本/视口输入/设置/编辑/导出/打印/渲染）
│   ├── actions.rs        # 动作定义与跨平台快捷键（cmd/ctrl 自动映射）
│   ├── assets.rs         # GPUI EmbeddedAssets 静态资源提供器
│   ├── associations.rs   # 系统默认应用关联与 Windows 缩略图扩展注册管理
│   ├── cache.rs          # 旋转感知 LRU 缓存、缩略图缓存、纹理回收与后台加载队列
│   ├── decoder.rs        # 多格式解码、2048px 代理、超长图分段切片、CatmullRom 视口锐化、EXIF 纠偏与动图
│   ├── editor.rs         # 轻量编辑、拖拽裁剪与批量格式转换
│   ├── i18n/             # 5 语言国际化字典（zh-CN/zh-TW/en-US/ja-JP/ru-RU）与系统区域检测
│   ├── icc.rs            # 纯 Rust ICC v2/v4 RGB 色彩配置转 sRGB 转换器
│   ├── metadata.rs       # EXIF、GPS、C2PA/AIGC 与 AI 生成元数据按需提取
│   ├── ocr.rs            # 跨平台系统原生 OCR（WinRT / Apple Vision / Tesseract）
│   ├── print.rs          # 跨平台原生打印与批量多页输出模块
│   ├── raw_preview.rs    # 24 种相机 RAW 容器内嵌 JPEG 预览图提取
│   ├── scanner.rs        # 目录扫描与多字段排序（名称/日期/大小/扩展名）
│   ├── settings.rs       # 用户偏好持久化（settings.ini）与便携模式探测
│   ├── single_instance.rs# 跨平台单实例运行协调模块
│   ├── updater.rs        # 双源更新检查（GitHub 优先 + CF 镜像兜底）、SHA-256 校验与 Windows 静默升级
│   ├── viewer.rs         # 视口缩放、居中与自由平移数学模型
│   ├── wallpaper.rs      # 跨平台桌面/锁屏壁纸设置（自动转码非原生格式）
│   └── win32_window.rs   # Windows 隔离 Win32 窗口定位/置顶/透明度/DWM FFI
├── build.rs              # Windows 构建时嵌入 exe 图标与版本信息
└── TESTING.md            # 静态检查、审查要点与实机验收清单
```

## 常见问题（FAQ）

<details>
<summary><b>Debug 模式启动时提示 <code>0x887A002D</code> 怎么办？</b></summary>

这是 `gpui_renderer_d3d11` 在 Debug 构建下探测 Windows「图形工具（Graphics Tools）」调试层时产生的无害提示（`DXGI_ERROR_SDK_COMPONENT_MISSING`），随后会自动禁用调试层并正常使用 GPU 渲染。
- **推荐使用 Release 构建**（`cargo run --release` 或下载 Releases 里的预编译包），不会出现该日志。
- 若确需在 Debug 模式启用 DirectX 调试层，可在管理员 PowerShell 中运行：
  `Add-WindowsCapability -Online -Name Tools.Graphics.DirectX~~~~0.0.1.0`
</details>

<details>
<summary><b>升级后 Windows 任务栏仍显示旧图标怎么办？</b></summary>

这是 Windows Explorer 图标缓存所致，可运行以下命令刷新：
```powershell
taskkill /f /im explorer.exe
del /a /q "$env:LOCALAPPDATA\IconCache.db"
del /a /q "$env:LOCALAPPDATA\Microsoft\Windows\Explorer\iconcache_*.db"
start explorer.exe
```
若仍未更新，请取消固定旧的快捷方式，重新从新版 `viewrs.exe` 打开并固定。
</details>

<details>
<summary><b>为什么 <code>cargo build</code> 拉取 crates.io 索引很慢或卡住？</b></summary>

部分网络环境下 Cargo 的 HTTP/2 多路复用会导致稀疏索引卡顿。可临时关闭多路复用后重试：
```powershell
$env:CARGO_HTTP_MULTIPLEXING = "false"
cargo build --release
```
</details>

<details>
<summary><b>为什么暂未内置 HEIC / HEIF（<code>.heic</code> / <code>.heif</code>）解码？</b></summary>

HEIC / HEIF 底层采用 **HEVC（H.265）** 编码，涉及多个商业专利池授权限制：
- Windows 系统未预装免费解码器（Microsoft Store 官方「HEVC 视频扩展」需付费购买）；
- 作为 MIT 开源且坚持纯 Rust 轻量分发的软件，ViewRS 不打包带专利许可争议的第三方 C/C++ 解码库，避免给用户与分发带来合规风险。
- 现代免版税高压缩格式方面，ViewRS 已完整支持 **AVIF** 与 **JPEG XL（`.jxl`）**。
</details>

<details>
<summary><b>为什么 Windows 上打不开 <code>.avif</code> 或透明 AVIF 显示黑底？</b></summary>

ViewRS 在 Windows 上通过系统原生 WIC 调用微软商店免费的 **AV1 Video Extension** 解码 `.avif`（零额外体积与依赖）。
- 若提示未检测到系统 AVIF 解码器，请在 Microsoft Store 免费安装 **AV1 Video Extension**（Windows 11 大多已预装）。
- 当前微软系统扩展暂不解析 AVIF 的辅助 Alpha 透明通道，因此带透明通道的 AVIF 在 Windows 上会显示黑底（不透明 AVIF 与放大锐化均正常）。
</details>

## Star History

<p align="center">
  <a href="https://www.star-history.com/#pandaJS404/ViewRS&Date">
    <img src="docs/images/star-history.png" alt="ViewRS Star History" width="640" />
  </a>
</p>

## 相关文档与参与贡献

- [更新日志（CHANGELOG.md）](CHANGELOG.md)
- [验收与测试指南（TESTING.md）](TESTING.md)
- [贡献指南（CONTRIBUTING.md）](CONTRIBUTING.md)
- [安全政策（SECURITY.md）](SECURITY.md)
- [行为准则（CODE_OF_CONDUCT.md）](CODE_OF_CONDUCT.md)
- [第三方组件声明（THIRD_PARTY_NOTICES.md）](THIRD_PARTY_NOTICES.md)

欢迎通过 [Issues](https://github.com/pandaJS404/ViewRS/issues) 提交 bug 反馈与功能建议，或在 [Discussions](https://github.com/pandaJS404/ViewRS/discussions) 参与交流。

如果 ViewRS 对你有帮助，欢迎在 [爱发电（Afdian）](https://afdian.com/a/viewRS) 支持持续维护（微信 / 支付宝）。

## 开源协议

- 原创源码采用 **MIT License**，详见 [`LICENSE`](LICENSE)。
- 第三方依赖库及 Clean-Room 参考项目协议详见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。

## 代码签名政策（Code Signing Policy）

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **构建与审批角色（Team roles）**：仅仓库维护者与审批者（`pandaJS404` / SignPath 审核员）拥有提交构建与审批签名的权限；所有发布产物均通过 GitHub Actions 从本公开仓库源码自动构建。
- **隐私声明（Privacy policy）**：本程序默认完全离线运行，不会向任何第三方传输你的图片或个人数据。仅在你主动点击「检查更新」或开启自动检查更新时，向 GitHub Releases / 更新镜像发起版本元数据请求。
