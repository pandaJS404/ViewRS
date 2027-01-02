<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="88" height="88" />
  <h1>ViewRS</h1>
  <p><strong>极简、跨平台、GPU 加速的桌面图片查看器</strong></p>
  <p>基于 Rust 与 <a href="https://github.com/zed-industries/gpui">GPUI</a> 构建 · 亿级像素与超长图直开 · 系统原生 OCR · 兼容 Windows 照片快捷键</p>

  <p>
    <strong>简体中文</strong> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <a href="README.en.md">English</a> ·
    <a href="README.ja.md">日本語</a> ·
    <a href="README.ru.md">Русский</a>
  </p>

  <p>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/v/release/pandaJS404/ViewRS?style=flat&display_name=tag&color=1A73E8" alt="Release" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/downloads/pandaJS404/ViewRS/total?style=flat&color=1A73E8" alt="Downloads" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml"><img src="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-5F6368?style=flat" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2E7D32?style=flat" alt="License MIT" /></a>
  </p>

  <p>
    <a href="#下载与快速上手"><strong>快速安装</strong></a> ·
    <a href="#界面预览">界面预览</a> ·
    <a href="#为什么选择-viewrs">性能对比</a> ·
    <a href="#支持的图片格式">格式支持</a> ·
    <a href="#核心特性">核心特性</a> ·
    <a href="#快捷键速查">快捷键</a> ·
    <a href="#常见问题faq">FAQ</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero.webp" alt="ViewRS" width="100%" />
</p>

> **ViewRS** 专注于「打开即看、轻量克制、丝滑顺手」——采用哑光纯色 Gemini 极简双主题（零玻璃模糊开销、`1px` 细边框），启动零广告、零云盘绑定、零后台联网；兼顾日常秒开省内存、超长条漫/亿级像素直开，以及原生 OCR、EXIF/AI 参数、无边框贴图、裁剪转码与批量打印。

---

## 下载与快速上手

**Windows 一键安装（WinGet，现已正式可用）**：

```powershell
winget install pandaJS404.ViewRS
```

或前往 [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases/latest) 下载对应平台安装包 / 绿色便携包：

<table>
  <thead>
    <tr>
      <th align="left" width="220">平台</th>
      <th align="left" width="420">推荐安装包</th>
      <th align="left" width="280">绿色便携包</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows (x64)</strong></td>
      <td><code>ViewRS-v*-windows-x64-setup.exe</code>（免管理员安装）<br /><code>ViewRS-v*-windows-x64.msi</code>（标准 MSI）</td>
      <td><code>ViewRS-v*-windows-x64.zip</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Apple Silicon)</strong></td>
      <td><code>ViewRS-v*-macos-arm64.dmg</code>（拖入 Applications）</td>
      <td><code>ViewRS-v*-macos-arm64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Intel)</strong></td>
      <td><code>ViewRS-v*-macos-x64.dmg</code>（拖入 Applications）</td>
      <td><code>ViewRS-v*-macos-x64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>Linux (x64)</strong></td>
      <td><code>ViewRS-v*-linux-x64.deb</code>（Debian / Ubuntu）</td>
      <td><code>ViewRS-v*-linux-x64.tar.gz</code></td>
    </tr>
  </tbody>
</table>

> [!TIP]
> **首次启动安全提示（Windows 正式代码签名证书正由 SignPath Foundation 审核签发中）**：
> - **Windows（SmartScreen 提示）**：点击 **「更多信息」→「仍要运行」**（所有发布包均附 `.sha256` 校验文件）。
> - **macOS（Gatekeeper 拦截）**：右键 `ViewRS.app` → **「打开」**；若仍拦截，在终端执行一次 `xattr -cr /Applications/ViewRS.app`。

<details>
<summary><b>展开查看：便携模式、SHA-256 校验与命令行启动</b></summary>

- **绿色便携模式**：解压 `.zip` 后，在 `viewrs.exe` 同目录新建空文件 `portable`（或 `data/settings.ini`），即可将全部配置存入 `<exe_dir>/data/`（若目录只读则自动安全回退至系统配置目录）。
- **命令行打开**：
  ```powershell
  # Windows
  .\viewrs.exe "C:\Pictures\album"
  .\viewrs.exe "C:\Pictures\album\cover.jpg"
  ```
  ```bash
  # macOS / Linux
  ./viewrs ~/Pictures/album
  ```
- **校验 SHA-256 完整性**：
  ```powershell
  # Windows PowerShell
  Get-FileHash .\ViewRS-*-windows-x64* -Algorithm SHA256
  Get-Content .\ViewRS-*-windows-x64*.sha256
  ```
  ```bash
  # macOS / Linux
  sha256sum -c ViewRS-*.sha256
  ```
</details>

---

## 界面预览

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="深色主题" />
      <br /><sub><b>深色主题（默认）</b> — 画布 <code>#131314</code>，护眼耐看</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="浅色主题" />
      <br /><sub><b>浅色主题（<kbd>L</kbd> 切换）</b> — 画布 <code>#F8F9FA</code>，清爽通透</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-filmstrip-exif.webp" alt="缩略图栏与 EXIF 信息浮层" />
      <br /><sub><b>缩略图栏（<kbd>G</kbd>）+ EXIF / GPS / AI 浮层（<kbd>I</kbd>）</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-print-preview.webp" alt="内置打印预览与批量打印" />
      <br /><sub><b>打印预览与单作业多页批量打印（<kbd>Ctrl</kbd>+<kbd>P</kbd>）</b></sub>
    </td>
  </tr>
</table>

---

## 为什么选择 ViewRS

<p align="center">
  <img src="docs/promo/compare.webp" alt="ViewRS 与 Windows 11 照片实测性能对比" width="640" />
</p>

<table>
  <thead>
    <tr>
      <th align="left" width="300">实测指标（越低越好）</th>
      <th align="left" width="280">ViewRS</th>
      <th align="left" width="180">Windows 11 照片</th>
      <th align="left" width="160">优势</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>安装包 / 单文件体积</strong></td>
      <td><strong>~7 MB</strong> 安装包 · <strong>20.94 MB</strong> 单文件</td>
      <td>881.2 MB</td>
      <td><strong>小 42.1×</strong></td>
    </tr>
    <tr>
      <td><strong>窗口就绪耗时（中位数）</strong></td>
      <td><strong>124 ms</strong>（124–125 ms）</td>
      <td>348 ms</td>
      <td><strong>快 2.8×</strong></td>
    </tr>
    <tr>
      <td><strong>专用内存（标准 JPEG）</strong></td>
      <td><strong>30.3 MB</strong>（1 进程）</td>
      <td>142.0 MB（2 进程）</td>
      <td><strong>省 4.7×</strong></td>
    </tr>
    <tr>
      <td><strong>专用内存（4K PNG 目录）</strong></td>
      <td><strong>50.6 MB</strong>（1 进程）</td>
      <td>184.7 MB（2 进程）</td>
      <td><strong>省 3.7×</strong></td>
    </tr>
    <tr>
      <td><strong>总工作集 <code>TotalWS</code>（JPEG）</strong></td>
      <td><strong>63.0 MB</strong></td>
      <td>350.4 MB</td>
      <td><strong>省 5.6×</strong></td>
    </tr>
  </tbody>
</table>

<details>
<summary><b>展开查看完整功能对比：ViewRS vs Windows 11 照片（23 项维度）</b></summary>

<br />

<table>
  <thead>
    <tr>
      <th align="left" width="340">功能维度</th>
      <th align="left" width="380">ViewRS</th>
      <th align="left" width="200">Windows 11 照片</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>基础光栅格式</strong>（JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA）</td>
      <td>✅ 原生内置</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>SVG / SVGZ 与 JPEG XL（<code>.jxl</code>）</strong></td>
      <td>✅ 默认内置（<code>resvg</code> / <code>jxl-oxide</code>）</td>
      <td>⚠️ 部分需扩展或不支持</td>
    </tr>
    <tr>
      <td><strong>AVIF（免版税标准）</strong></td>
      <td>✅ 系统原生零依赖（Win 免费 AV1 扩展 / macOS 13+）</td>
      <td>⚠️ 需系统扩展</td>
    </tr>
    <tr>
      <td><strong>相机 RAW 内嵌预览</strong>（24 种 RAW）</td>
      <td>✅ 提取最大内嵌 JPEG 秒开（多为全尺寸）</td>
      <td>⚠️ 需扩展</td>
    </tr>
    <tr>
      <td><strong>HEIC / HEIF / LIVP / 视频播放与剪辑</strong></td>
      <td>❌ 暂未支持（HEIC 底层 HEVC/H.265 含商业专利授权限制；已内置免版税 AVIF/JXL）</td>
      <td>✅（部分需付费扩展）</td>
    </tr>
    <tr>
      <td><strong>内嵌 ICC 色彩管理（Display P3 / Adobe RGB → sRGB）</strong></td>
      <td>✅ 纯 Rust ICC v2/v4 自动转换，不发灰不偏色</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>超长条漫 / 网页长截图（最高 <code>262,144px</code>）</strong></td>
      <td>✅ 压缩分段切片 + 离屏显存回收（原宽 1:1 锐利）</td>
      <td>⚠️ 仅基础缩放</td>
    </tr>
    <tr>
      <td><strong>亿级像素 / 超大未压缩 TIFF（如 1.9 GB 古籍长卷）</strong></td>
      <td>✅ 流式跳行下采样 + JPEG DCT 缩解，防 OOM</td>
      <td>⚠️ 易卡顿或打开失败</td>
    </tr>
    <tr>
      <td><strong>高分屏真 1:1 与放大锐化（Windows HiDPI / Retina）</strong></td>
      <td>✅ 物理像素点对点 + SIMD <code>CatmullRom</code> 视口锐化</td>
      <td>⚠️ 基础缩放</td>
    </tr>
    <tr>
      <td><strong>系统原生 OCR 实况文本（<kbd>O</kbd>）</strong></td>
      <td>✅ 原位划选 / 词行选择 / 复制（零外部模型）</td>
      <td>✅（仅 Windows）</td>
    </tr>
    <tr>
      <td><strong>Windows 资源管理器缩略图补全（可选 DLL）</strong></td>
      <td>✅ JXL/SVGZ/TGA/PNM/QOI/ICO/超大 TIFF（不覆盖第三方）</td>
      <td>❌</td>
    </tr>
    <tr>
      <td><strong>动图播放控制（GIF / WebP / APNG）</strong></td>
      <td>✅ <kbd>Space</kbd> 暂停/继续 + 帧进度</td>
      <td>⚠️ 仅基础播放</td>
    </tr>
    <tr>
      <td><strong>自由拖拽平移 / 光标缩放 / 严格居中 / 自然序翻图</strong></td>
      <td>✅</td>
      <td>⚠️ 无严格自然序保证</td>
    </tr>
    <tr>
      <td><strong>透明棋盘格背景 / 深浅双主题</strong></td>
      <td>✅（<kbd>T</kbd> / <kbd>L</kbd>）</td>
      <td>❌</td>
    </tr>
    <tr>
      <td><strong>EXIF 拍摄参数 / GPS 地图 / AI 生成参数</strong></td>
      <td>✅（按需懒加载 + OpenStreetMap + SD/ComfyUI/C2PA 一键复制）</td>
      <td>⚠️ 仅基础 EXIF</td>
    </tr>
    <tr>
      <td><strong>轻量编辑（裁剪 / 翻转 / 旋转 / 调色 / 灰度 / 反色）</strong></td>
      <td>✅（<kbd>Ctrl</kbd>+<kbd>E</kbd> 另存副本，无损原图）</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>批量格式转换与缩放（8 种格式，防覆盖）</strong></td>
      <td>✅（<kbd>Ctrl</kbd>+<kbd>S</kbd>）</td>
      <td>❌ 仅单张另存</td>
    </tr>
    <tr>
      <td><strong>打印预览 &amp; 批量单作业多页打印</strong></td>
      <td>✅（<kbd>Ctrl</kbd>+<kbd>P</kbd>）</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>设为桌面 / 锁屏壁纸</strong></td>
      <td>✅（Windows 桌面+锁屏 / macOS &amp; Linux 桌面，自动转码）</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>涂鸦标注 / AI 消除 / 背景虚化</strong></td>
      <td>❌</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>无边框贴图 / 沉浸幻灯片 / 回收站</strong></td>
      <td>✅（<kbd>3</kbd> 贴图 / <kbd>F6</kbd> 纯黑幻灯片 / <kbd>Delete</kbd> 二次确认）</td>
      <td>⚠️ 无贴图模式</td>
    </tr>
    <tr>
      <td><strong>跨平台支持（Windows / macOS / Linux）</strong></td>
      <td>✅</td>
      <td>❌ 仅 Windows</td>
    </tr>
    <tr>
      <td><strong>零广告、零云盘绑定、启动零网络请求</strong></td>
      <td>✅</td>
      <td>❌</td>
    </tr>
  </tbody>
</table>
</details>

---

## 支持的图片格式

共支持 **43 种图片扩展名**，全部通过文件头魔数自动识别（防后缀名伪装）：

<table>
  <thead>
    <tr>
      <th align="left" width="140">分类</th>
      <th align="left" width="440">扩展名</th>
      <th align="left" width="260">启用方式与特性</th>
      <th align="center" width="80">EXIF 方向</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>常用光栅</strong></td>
      <td><kbd>.jpg</kbd> <kbd>.jpeg</kbd> <kbd>.png</kbd> <kbd>.webp</kbd> <kbd>.bmp</kbd> <kbd>.tif</kbd> <kbd>.tiff</kbd> <kbd>.ico</kbd></td>
      <td>默认内置；含纯 Rust ICC 色彩管理、JPEG DCT 缩解与超大 TIFF 流式解码</td>
      <td align="center">✅</td>
    </tr>
    <tr>
      <td><strong>多帧动图</strong></td>
      <td><kbd>.gif</kbd> <kbd>.webp</kbd> <kbd>.png</kbd> <em>(APNG)</em></td>
      <td>默认内置；<kbd>Space</kbd> 暂停/继续、帧进度显示与旋转后保持播放</td>
      <td align="center">—</td>
    </tr>
    <tr>
      <td><strong>现代与矢量</strong></td>
      <td><kbd>.avif</kbd> <kbd>.jxl</kbd> <kbd>.svg</kbd> <kbd>.svgz</kbd></td>
      <td>JXL / SVG 默认内置；AVIF 走系统原生零依赖（Win WIC / macOS 13+）</td>
      <td align="center">✅</td>
    </tr>
    <tr>
      <td><strong>传统与专业</strong></td>
      <td><kbd>.qoi</kbd> <kbd>.tga</kbd> <kbd>.pnm</kbd> <kbd>.ppm</kbd> <kbd>.pgm</kbd> <kbd>.pbm</kbd></td>
      <td>默认内置；Windows 支持可选资源管理器缩略图补全</td>
      <td align="center">—</td>
    </tr>
    <tr>
      <td><strong>相机 RAW</strong><br /><em>(24 种)</em></td>
      <td>
        <strong>佳能</strong> <kbd>.cr2</kbd> <kbd>.cr3</kbd> <kbd>.crw</kbd><br />
        <strong>尼康</strong> <kbd>.nef</kbd> <kbd>.nrw</kbd><br />
        <strong>索尼</strong> <kbd>.arw</kbd> <kbd>.sr2</kbd> <kbd>.srf</kbd><br />
        <strong>富士 / OM / 松下</strong> <kbd>.raf</kbd> <kbd>.orf</kbd> <kbd>.rw2</kbd><br />
        <strong>通用 / 其他</strong> <kbd>.dng</kbd> <kbd>.pef</kbd> <kbd>.srw</kbd> <kbd>.x3f</kbd> <kbd>.mrw</kbd> <kbd>.erf</kbd> <kbd>.kdc</kbd> <kbd>.dcr</kbd> <kbd>.iiq</kbd> <kbd>.3fr</kbd> <kbd>.rwl</kbd> <kbd>.gpr</kbd> <kbd>.raw</kbd>
      </td>
      <td>默认内置（提取容器内最大内嵌 JPEG 预览图秒开；佳能/尼康/索尼新机型/DNG 多为全尺寸）</td>
      <td align="center">✅</td>
    </tr>
  </tbody>
</table>

---

## 核心特性

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>⚡ 秒开、低内存与精准回收</strong><br />
      <sub>原生 Rust + GPUI GPU 渲染，<code>fast_image_resize</code> SIMD <code>2048px</code> 显示代理 + <code>3 张 / 32 MiB</code> 旋转感知 LRU + 滑动窗口缩略图，连翻 200+ 张 4K 图内存稳控并自动回落。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🖼️ 超长图、亿级像素与真 1:1 锐化</strong><br />
      <sub>单边最高 <code>262,144px</code> 压缩分段切片与 <code>2048×2048</code> 二维瓦片网格；支持 1.9 GB 未压缩 TIFF 磁盘流式视口直读；HiDPI / Retina 下物理像素 <code>1:1</code> 与 SIMD <code>CatmullRom</code> 放大锐化。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>📌 无边框贴图与沉浸式幻灯片</strong><br />
      <sub>按 <kbd>3</kbd> 进入无边框贴图（紧贴图片比例、顶部悬停精简控制栏、滚轮等比缩放、<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>滚轮</kbd> 调透明度、默认置顶开关）；按 <kbd>F6</kbd> 开启纯黑全屏幻灯片。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🔍 跨平台系统原生 OCR 实况文本</strong><br />
      <sub>零外挂神经网络模型（Windows WinRT / macOS Vision / Linux Tesseract），按 <kbd>O</kbd> 原位划选字符、双击选词、三击选行、一键复制并支持斜向文字贴合框选。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🎨 纯 Rust ICC 色彩管理与多帧动图</strong><br />
      <sub>内置零依赖 ICC v2/v4 RGB 色彩配置转换器，Display P3 / Adobe RGB 自动转 sRGB 不发灰；完整支持 GIF / WebP / APNG 动图播放与 <kbd>Space</kbd> 暂停控制。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>📷 EXIF · GPS 地图 · AI 生成参数</strong><br />
      <sub>按 <kbd>I</kbd> 懒加载相机/镜头/曝光参数、GPS 一键打开 OpenStreetMap，并自动解析 SD / ComfyUI / NovelAI / Midjourney / C2PA / 国标 AIGC 提示词与溯源信息。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>✂️ 轻量编辑、批量转码与多页打印</strong><br />
      <sub>可视化 8 向拖拽裁剪、翻转、调色（默认无损存副本）；8 格式批量转换缩放防覆盖；内置所见即所得打印预览，多图合并为单个多页打印作业。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🌍 5 语言、便携模式与静默升级</strong><br />
      <sub>支持简中 / 繁中 / English / 日本語 / Русский 实时切换、字号调节、右键设为桌面/锁屏壁纸、免管理员文件关联与缩略图 DLL、双源 SHA-256 强制校验静默更新。</sub>
    </td>
  </tr>
</table>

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

---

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

---

## 从源码构建

- **Rust**：Stable 工具链（`edition = "2024"`），建议先执行 `rustup update stable`。
- **Windows**：Visual Studio Build Tools 2022（勾选「使用 C++ 的桌面开发」与 Windows 10/11 SDK）。
- **macOS**：`xcode-select --install`
- **Linux（Ubuntu / Debian）**：
  ```bash
  sudo apt install -y build-essential pkg-config clang cmake \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libfontconfig1-dev libfreetype6-dev libvulkan-dev libasound2-dev
  ```

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS

# 构建并运行 Release 版本（SVG / JXL 已内置，AVIF 默认走系统原生解码）
cargo run --release

# 本地开发检查
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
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

<details>
<summary><b>查看完整项目目录结构</b></summary>

```text
ViewRS/
├── assets/               # 应用图标（svg/png/ico）与 63 个内嵌 Lucide SVG 图标
├── crates/viewrs-thumb/  # Windows 可选资源管理器缩略图扩展 DLL（JXL/SVGZ/TGA/PNM/QOI/ICO/超大 TIFF）
├── docs/images/          # README 实机截图（WebP）、色板 SVG 与 Star History 曲线图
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
</details>

---

## 常见问题（FAQ）

<details>
<summary><b>为什么暂未内置 HEIC / HEIF（<code>.heic</code> / <code>.heif</code>）解码？</b></summary>

HEIC / HEIF 底层采用 **HEVC（H.265）** 编码，涉及多个商业专利池授权限制：
- Windows 系统未预装免费解码器（Microsoft Store 官方「HEVC 视频扩展」需付费购买）；
- 作为 MIT 开源且坚持纯 Rust 轻量分发的软件，ViewRS 不打包带专利许可争议的第三方 C/C++ 解码库，避免给用户与分发带来合规风险；
- 现代免版税高压缩格式方面，ViewRS 已完整支持 **AVIF** 与 **JPEG XL（`.jxl`）**。
</details>

<details>
<summary><b>为什么 Windows 上打不开 <code>.avif</code> 或透明 AVIF 显示黑底？</b></summary>

ViewRS 在 Windows 上通过系统原生 WIC 调用微软商店免费的 **AV1 Video Extension** 解码 `.avif`（零额外体积与依赖）。
- 若提示未检测到系统 AVIF 解码器，请在 Microsoft Store 免费安装 **AV1 Video Extension**（Windows 11 大多已预装）。
- 当前微软系统扩展暂不解析 AVIF 的辅助 Alpha 透明通道，因此带透明通道的 AVIF 在 Windows 上会显示黑底（不透明 AVIF 与放大锐化均正常）。
</details>

<details>
<summary><b>Debug 模式启动时提示 <code>0x887A002D</code> 怎么办？</b></summary>

这是 `gpui_renderer_d3d11` 在 Debug 构建下探测 Windows「图形工具」调试层产生的无害日志，随后会自动回退正常 GPU 渲染。**推荐使用 Release 构建**（`cargo run --release`），不会出现该日志。
</details>

<details>
<summary><b>升级后 Windows 任务栏仍显示旧图标怎么办？</b></summary>

这是 Windows Explorer 图标缓存所致，运行以下命令刷新：
```powershell
taskkill /f /im explorer.exe
del /a /q "$env:LOCALAPPDATA\IconCache.db"
del /a /q "$env:LOCALAPPDATA\Microsoft\Windows\Explorer\iconcache_*.db"
start explorer.exe
```
</details>

<details>
<summary><b>为什么 <code>cargo build</code> 拉取 crates.io 索引很慢或卡住？</b></summary>

临时关闭 Cargo HTTP/2 多路复用即可：
```powershell
$env:CARGO_HTTP_MULTIPLEXING = "false"
cargo build --release
```
</details>

---

## Star History

<p align="center">
  <a href="https://www.star-history.com/#pandaJS404/ViewRS&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/star-history-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="docs/images/star-history.png" />
      <img src="docs/images/star-history.png" alt="ViewRS Star History" width="640" />
    </picture>
  </a>
</p>

## 代码签名与隐私政策（Code Signing Policy）

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **构建与审批角色（Team roles）**：仅仓库维护者与审批者（`pandaJS404` / SignPath 审核员）拥有提交构建与审批签名的权限；所有发布产物均通过 GitHub Actions 从本公开仓库源码自动构建。
- **隐私声明（Privacy policy）**：本程序默认完全离线运行，不会向任何第三方传输你的图片或个人数据；仅在你主动点击「检查更新」或开启自动检查更新时，向 GitHub Releases / 更新镜像发起版本元数据请求。

---

<div align="center">
  <p>
    <a href="CHANGELOG.md">更新日志</a> ·
    <a href="TESTING.md">测试指南</a> ·
    <a href="CONTRIBUTING.md">贡献指南</a> ·
    <a href="SECURITY.md">安全政策</a> ·
    <a href="THIRD_PARTY_NOTICES.md">第三方声明</a> ·
    <a href="LICENSE">MIT License</a>
  </p>
  <p>
    欢迎通过 <a href="https://github.com/pandaJS404/ViewRS/issues">Issues</a> 反馈问题，或通过 <a href="https://afdian.com/a/viewRS">爱发电（Afdian）</a> 支持 ViewRS 持续维护
  </p>
</div>
