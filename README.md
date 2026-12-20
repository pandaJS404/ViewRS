<div align="center">
  <img src="assets/icon.png" alt="ViewRS Icon" width="96" height="96" />
  <h1>ViewRS</h1>
  <p>极简、跨平台、GPU 加速的图片查看器，基于 Rust 与 <a href="https://github.com/zed-industries/gpui">GPUI</a> 构建。</p>

  <p>
    <strong>简体中文</strong> ·
    <a href="README.en.md">English</a> ·
    <a href="README.ja.md">日本語</a>
  </p>

  <p>
    <a href="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml"><img src="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/v/release/pandaJS404/ViewRS?include_prereleases&label=version" alt="Version" /></a>
    <img src="https://img.shields.io/badge/Rust-2024%20edition-orange?logo=rust" alt="Rust 2024" />
    <img src="https://img.shields.io/badge/GPUI-0.3.0-blue" alt="GPUI 0.3.0" />
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MITNC--1.0-green" alt="License MITNC-1.0" /></a>
  </p>
</div>

---

ViewRS 界面全简体中文，采用克制的 Gemini 极简哑光双主题（无玻璃光晕、哑光纯色、1px 细边框），完整兼容 **Windows 图片查看器 / Windows 照片（Photos）** 标准快捷键。

## 核心特性

- **Gemini 极简哑光双主题**：按 `L` 一键切换深浅主题，按 `T` 切换透明背景棋盘格。
- **单层一体化标题栏**：`TitlebarOptions` 开启 `appears_transparent: true`，将系统标题栏与 `52px` 顶部工具栏合二为一。macOS 左侧预留 `76px` 交通灯安全区；Windows / Linux 右侧内置几何居中的最小化 / 最大化 / 关闭三键（关闭悬停 `#E81123`）；仅中间空白区启用拖拽与双击最大化；全屏（`F11` / `F`）时自动纯黑零占位。
- **全图标化顶栏与通栏底栏**：内嵌 23 个 Lucide 24×24 线框 SVG 图标与透明底应用图标（零外部路径依赖），所有图标按钮均配有中文 Tooltip 与快捷键提示。
- **打开即加载整个文件夹**：命令行传参、拖放单图 / 文件夹、打开文件或文件夹都会自动扫描同目录全部受支持图片，按自然序排列（如 `img2.png < img10.png`）。
- **缩略图栏（`G`）与全量后台队列**：默认收起以保持画面干净满框；按 `G` 或点击底部左下角图标展开。独立 `ThumbnailLoader` 从当前索引向两侧辐射加载全部缩略图（最长边 `160px`），`Preloader` 在后台提前解码前后各 2 张原图，配合旋转感知 LRU 缓存（上限 12 张 / 512 MiB）。
- **100% 满框等比适配与严格居中**：打开或旋转后无多余留白自动贴满可用画布；放大拖拽后缩回窗口尺寸内时逐轴严格归零居中。
- **多格式解码与 EXIF**：默认支持 JPEG、PNG、WebP、GIF、BMP、TIFF、ICO、QOI、PNM、TGA（自动 EXIF 方向纠偏）；通过 Cargo 可选 feature 支持 `svg`（`resvg`）、`jxl`（`jxl-oxide`）、`avif`；内置 `kamadak-exif` 解析相机、镜头、光圈、快门、ISO、拍摄时间与方向。
- **跨平台原生打印（`Ctrl/Cmd+P`）**：后台线程执行零阻塞，严禁 shell 拼接防命令注入。Windows 通过环境变量调用 `Start-Process -FilePath $env:VIEWRS_PRINT_PATH -Verb Print`（失败自动回退 `mspaint.exe /p`）；macOS 优先 `lp --`（无默认打印机回退「预览」）；Linux 优先 `lp --` 并回退 `lpr --`。旋转或非原生格式图片会自动导出临时 PNG 确保所见即所得。
- **剪贴板、回收站与幻灯片**：`Ctrl/Cmd+C` 复制图片像素；`Delete` 移入系统回收站 / 废纸篓；`F5` 每 3 秒自动播放幻灯片；底部 Toast 支持定时自动消失（普通 `2.8s` / 错误 `4.5s`）、点击关闭与单行截断。
- **静置自动淡出**：鼠标静置 `2.6s` 自动隐藏顶栏与底栏（幻灯片播放或信息浮层打开时保持可见）。

### 双主题色板

| 角色 | 深色主题（默认） | 浅色主题 |
| --- | --- | --- |
| 画布背景 | `#131314` | `#F8F9FA` |
| 悬浮栏 / 状态栏 | `#1E1F20` | `#FFFFFF` |
| 1px 细边框 | `#2F3133` | `#DADCE0` |
| 悬停背景 | `#2B2D30` | `#F0F4F9` |
| 主文字 | `#E3E3E3` | `#1F1F1F` |
| 次文字 | `#9AA0A6` | `#5F6368` |
| 强调色 | `#8AB4F8` | `#1A73E8` |

## 快捷键一览

在 macOS 上，`Ctrl` 自动映射为 `Cmd`。

| 分类 | 快捷键 | 功能 |
| --- | --- | --- |
| 翻图与跳转 | `Left` / `Right`（或 `PageUp` / `PageDown`、`A` / `D`） | 上一张 / 下一张 |
| 翻图与跳转 | `Home` / `End` | 跳到第一张 / 最后一张 |
| 缩放 | `Ctrl` + `+` / `=`（或单按 `+` / `=`、滚轮上） | 放大 |
| 缩放 | `Ctrl` + `-`（或单按 `-`、滚轮下） | 缩小 |
| 缩放 | `Ctrl` + `0`（或单按 `0`） | 适应窗口 |
| 缩放 | `Ctrl` + `1`（或单按 `1`） | 1:1 实际尺寸 |
| 缩放 | 双击图片 | 适应窗口 ↔ 1:1 切换 |
| 旋转 | `Ctrl` + `R`（或单按 `R`） | 顺时针旋转 90° |
| 旋转 | `Ctrl` + `Shift` + `R`（或 `Shift` + `R`） | 逆时针旋转 90° |
| 查看与播放 | `F11`（或 `F`） | 切换全屏 |
| 查看与播放 | `F5` | 幻灯片播放 / 暂停（每 3 秒） |
| 查看与播放 | `Esc` | 退出幻灯片 → 全屏 → 信息浮层 → 提示 |
| 文件与信息 | `Alt` + `Enter`（或 `I`） | 切换 EXIF 图片信息浮层 |
| 文件与信息 | `Ctrl` + `O` | 打开图片（自动加载同文件夹全部图片） |
| 文件与信息 | `Ctrl` + `Shift` + `O` | 打开文件夹 |
| 文件与信息 | `Ctrl` + `C` | 复制图片到剪贴板 |
| 文件与信息 | `Ctrl` + `P` | 打印当前图片（所见即所得） |
| 文件与信息 | `Delete` | 移入系统回收站 / 废纸篓 |
| 外观 | `G` / `T` / `L` | 切换缩略图栏 / 透明棋盘格 / 深浅双主题 |

## 安装与构建

### 环境依赖

- **Windows**：Visual Studio Build Tools 2022（「使用 C++ 的桌面开发」与 Windows 10/11 SDK）
- **macOS**：`xcode-select --install`
- **Linux（Ubuntu / Debian）**：
  ```bash
  sudo apt install -y build-essential pkg-config clang cmake \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libfontconfig1-dev libfreetype6-dev libvulkan-dev libasound2-dev
  ```

### 从源码构建

```bash
rustup update stable
cargo run --release
cargo run --release -- "C:\Pictures\album"

# 可选：启用 SVG / JPEG XL / AVIF 解码
cargo build --release --features "svg,jxl,avif"
```

### 开发与验收检查

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

> [!TIP]
> 在未安装 Windows「图形工具」可选功能时，**Debug 构建**可能会打印 `0x887A002D`（`DXGI_ERROR_SDK_COMPONENT_MISSING`），这是 `gpui_renderer_d3d11` 探测调试层产生的无害日志，**Release 构建不会出现**。

## 零构建浏览器预览

直接用现代浏览器打开 [`preview/viewrs-preview.html`](preview/viewrs-preview.html) 即可体验与原生端一致的双主题界面、文件夹拖放读取、快捷键与幻灯片交互。

## 项目结构

```text
ViewRS/
├── assets/          # 应用图标（svg/png/ico）与 23 个内嵌 Lucide SVG 图标
├── preview/         # 零构建 HTML 交互预览原型
├── src/
│   ├── main.rs      # 应用入口与窗口/标题栏配置
│   ├── app.rs       # 主视图、布局、主题、Tooltip、Toast 与交互控制器
│   ├── actions.rs   # 动作定义与跨平台快捷键绑定（cmd/ctrl 自动映射）
│   ├── assets.rs    # GPUI EmbeddedAssets 静态资源提供器
│   ├── cache.rs     # 旋转感知 LRU 主图缓存、缩略图缓存与后台加载队列
│   ├── decoder.rs   # 多格式解码、EXIF 方向纠偏、旋转与缩略图生成
│   ├── metadata.rs  # EXIF 与文件元数据解析
│   ├── print.rs     # 跨平台无 shell 拼接原生打印模块
│   ├── scanner.rs   # 目录扫描与自然序排序
│   └── viewer.rs    # 视口缩放、居中与平移边界数学模型
├── build.rs         # Windows 构建时自动嵌入 exe 图标与版本信息
└── TESTING.md       # 静态检查命令、审查要点与 Windows 实机验收清单
```

## 相关文档

- [更新日志（CHANGELOG.md）](CHANGELOG.md)
- [验收与测试指南（TESTING.md）](TESTING.md)
- [贡献指南（CONTRIBUTING.md）](CONTRIBUTING.md)
- [安全政策（SECURITY.md）](SECURITY.md)
- [行为准则（CODE_OF_CONDUCT.md）](CODE_OF_CONDUCT.md)
- [第三方组件声明（THIRD_PARTY_NOTICES.md）](THIRD_PARTY_NOTICES.md)

## 开源协议

- 原创源码采用 **`MITNC-1.0`（SPDX: `LicenseRef-MITNC-1.0`）**，详见 [`LICENSE`](LICENSE)。
- 公开发布前建议与 [`the-shop/mitnc`](https://github.com/the-shop/mitnc) 官方原文核对替换（保留 `Copyright (c) 2026 ViewRS Contributors`）。
- 第三方依赖与参考项目协议见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。
