<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>A Fast, Minimalist, GPU-Accelerated Cross-Platform Image Viewer</strong></p>
  <p>Built with Rust &amp; <a href="https://github.com/zed-industries/gpui">GPUI</a> · Ultra-long &amp; gigapixel ready · OS-native OCR · Windows Photos shortcuts</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <strong>English</strong> ·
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
    <a href="#download--quick-start"><strong>Download</strong></a> •
    <a href="#screenshots">Screenshots</a> •
    <a href="#why-viewrs">Benchmarks</a> •
    <a href="#supported-formats">Formats</a> •
    <a href="#features">Features</a> •
    <a href="#keyboard-shortcuts">Shortcuts</a> •
    <a href="#building-from-source">Build</a> •
    <a href="#faq">FAQ</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero-en.webp" alt="ViewRS" width="100%" />
</p>

---

**ViewRS** is an open-source image viewer built to stay fast, calm, and distraction-free. It pairs a matte Gemini-inspired dual theme (flat solid surfaces, `1px` borders, zero blur overhead) with an integrated single-row titlebar, streaming decode &amp; ultra-long strip tiling, HiDPI pixel-exact `1:1` zoom sharpening, OS-native Live Text OCR, immersive fullscreen slideshow, and muscle-memory **Windows Photo Viewer / Windows Photos** shortcuts.

## Download & Quick Start

### Option 1: Package Manager (Windows WinGet — Available Now)

```powershell
winget install pandaJS404.ViewRS
```

### Option 2: Prebuilt Releases

1. Download an installer or portable archive from [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases):

   | Platform | Installer | Portable Archive |
   | --- | --- | --- |
   | **Windows (x64)** | `ViewRS-v*-windows-x64-setup.exe` (Setup wizard)<br />`ViewRS-v*-windows-x64.msi` (Standard MSI) | `ViewRS-v*-windows-x64.zip` |
   | **macOS (Apple Silicon)** | `ViewRS-v*-macos-arm64.dmg` (`ViewRS.app`) | `ViewRS-v*-macos-arm64.tar.gz` |
   | **macOS (Intel)** | `ViewRS-v*-macos-x64.dmg` (`ViewRS.app`) | `ViewRS-v*-macos-x64.tar.gz` |
   | **Linux (x64)** | `ViewRS-v*-linux-x64.deb` (Debian / Ubuntu) | `ViewRS-v*-linux-x64.tar.gz` |

2. *(Optional)* Verify SHA-256 checksums using the accompanying `.sha256` files.
3. **Install & Launch**:
   - **Windows**: Run `setup.exe` or `.msi` (strictly per-user `%LocalAppData%\Programs\ViewRS`, no admin required, prevents duplicate installs, registers shortcuts and "Open with" menu), or extract `.zip` and launch `viewrs.exe` (create an empty `portable` file or `data/settings.ini` next to `viewrs.exe` to store settings in `<exe_dir>/data/`, with automatic fallback if read-only).
   - **macOS**: Open the `.dmg` and drag `ViewRS.app` into `Applications`.
   - **Linux**: Run `sudo apt install ./ViewRS-*-linux-x64.deb`.

> [!TIP]
> **First-launch note (Windows release code-signing certificate via SignPath Foundation is pending approval)**:
> - **Windows (SmartScreen "Windows protected your PC")**: Click **More info → Run anyway**. Every release includes `.sha256` checksum files for verification.
> - **macOS (Gatekeeper "damaged" or "unverified developer")**: Right-click `ViewRS.app` → **Open**, or run once in Terminal:
>   ```bash
>   xattr -cr /Applications/ViewRS.app
>   ```

## Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="Dark Theme" />
      <br /><sub><b>Dark Theme (default)</b> — <code>#131314</code> canvas for distraction-free viewing</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="Light Theme" />
      <br /><sub><b>Light Theme (press <code>L</code>)</b> — <code>#F8F9FA</code> canvas for crisp daylight browsing</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/screenshot-filmstrip-exif.webp" alt="Filmstrip and EXIF Info Overlay" width="100%" />
  <br /><sub><b>Filmstrip (<code>G</code>) + EXIF Info Overlay (<code>I</code> / <code>Alt+Enter</code>)</b> — collapsed by default so photos fill the stage</sub>
</p>

<p align="center">
  <img src="docs/images/screenshot-print-preview.webp" alt="Built-in Print Preview and Batch Printing Dialog" width="100%" />
  <br /><sub><b>Print Preview &amp; Batch Printing (<code>Ctrl/Cmd+P</code>)</b> — Current / All / Custom selection, Auto per-page orientation, live preview, and single multi-page jobs</sub>
</p>

## Why ViewRS

<p align="center">
  <img src="docs/promo/compare-en.webp" alt="ViewRS vs Windows 11 Photos Comparison" width="640" />
</p>

| Metric (lower is better) | ViewRS `v0.2.26` | Windows 11 Photos | Difference |
| --- | --- | --- | --- |
| **Size (Download / Installed)** | **~7 MB** installer (`v0.2.37` Win `7.28 MB` / macOS `8.53 MB`) · **20.94 MB** single binary (incl. SVG/JXL/OCR/AVIF & 63 icons) | 881.2 MB | **42.1× smaller** (-97.6%) |
| **Window Ready Time (median of 5)** | **124 ms** (124–125 ms) | 348 ms (333–348 ms) | **2.8× faster** (-64.4%) |
| **Private WS RAM — JPEG** | **30.3 MB** (1 process) | 142.0 MB (2 processes) | **4.7× less** (-78.7%) |
| **Private WS RAM — 4K PNG Folder** | **50.6 MB** (1 process) | 184.7 MB (2 processes) | **3.7× less** (-72.6%) |
| **Private WS RAM — 16× 3844×2164 JPG Folder** | **59.8 MB** (1 process, 2048px proxy) | 186.6 MB (2 processes) | **3.1× less** (-68.0%) |
| **Total Working Set — JPEG** | **63.0 MB** | 350.4 MB | **5.6× less** (-82.0%) |

### Feature Comparison: ViewRS vs Windows 11 Photos

| Feature | ViewRS | Windows 11 Photos |
| --- | --- | --- |
| **Common raster formats** (JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA) | ✅ Built-in | ✅ |
| **SVG / SVGZ & JPEG XL (`.jxl`)** | ✅ Built-in (`resvg` / `jxl-oxide`) | ⚠️ Partial / extension required |
| **AVIF (royalty-free)** | ✅ OS-native zero-dep (Win AV1 Extension / macOS 13+) | ⚠️ Extension required |
| **Camera RAW embedded preview** (CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2, etc.) | ✅ Largest embedded JPEG, instant open (often full-size) | ⚠️ Extension required |
| **HEIC / HEIF / LIVP / Video playback & editing** | ❌ Not supported (HEIC/HEIF relies on patent-encumbered HEVC/H.265; royalty-free AVIF & JXL are built-in) | ✅ (some require paid extensions) |
| **Embedded ICC color management (Display P3 / Adobe RGB → sRGB)** | ✅ Pure-Rust ICC v2/v4 automatic conversion | ✅ |
| **Ultra-long vertical / web screenshots (up to `262,144px`)** | ✅ Compressed strip tiling + instant off-screen GPU eviction | ⚠️ Basic scaling |
| **Gigapixel / huge uncompressed TIFF (e.g., 1.9 GB scrolls)** | ✅ Streaming row-skip + JPEG DCT scaled decode, OOM-safe | ⚠️ Sluggish or fails to open |
| **HiDPI true 1:1 & zoom sharpening (Windows / Retina)** | ✅ Physical pixel-exact `1:1` + SIMD `CatmullRom` viewport pass | ⚠️ Basic scaling |
| **OS-native Live Text OCR (`O`)** | ✅ In-place drag/word/line select & copy (zero bundled models) | ✅ (Windows only) |
| **Windows Explorer thumbnail provider (optional DLL)** | ✅ JXL/SVGZ/TGA/PNM/QOI/ICO/large TIFF (non-destructive) | ❌ |
| **Animated GIF / WebP / APNG controls** | ✅ `Space` pause/resume + frame counter | ⚠️ Basic playback only |
| **Free pan / cursor zoom / strict centering / natural-order folder scan** | ✅ | ⚠️ No natural-order guarantee |
| **Transparency checkerboard / Dual theme** | ✅ (`T` / `L`) | ❌ |
| **EXIF shooting metadata** | ✅ (`I`, lazy-loaded) | ✅ |
| **EXIF GPS coordinates + One-click Map link** | ✅ (OpenStreetMap) | ⚠️ Location label only |
| **AI generation metadata (SD / ComfyUI / NovelAI / MJ, etc.)** | ✅ Auto-parsed + copy | ❌ |
| **Light editor (crop / flip / rotate / color / grayscale / invert)** | ✅ (`Ctrl+E`, non-destructive copy) | ✅ |
| **Batch format converter & resizer (8 formats)** | ✅ (`Ctrl+S`) | ❌ Single save-as only |
| **Print preview & single multi-page batch job** | ✅ (`Ctrl+P`) | ✅ |
| **Set as desktop / lock screen wallpaper** | ✅ (Windows desktop + lock screen / macOS & Linux desktop; auto-transcodes non-native formats) | ✅ |
| **Markup / AI erase / background blur** | ❌ | ✅ |
| **Immersive slideshow / Clipboard copy / Recycle Bin** | ✅ (`F6` fullscreen + `Space` pause / `Ctrl+C` / `Delete`) | ✅ |
| **Cross-platform (Windows / macOS / Linux)** | ✅ | ❌ Windows only |
| **Zero ads, zero cloud lock-in, zero startup network traffic** | ✅ | ❌ |

| Aspect | Approach |
| --- | --- |
| **Rendering** | Native Rust + GPUI GPU acceleration (Direct3D 11 / Metal / Vulkan), no webview bloat |
| **Chrome** | Integrated `52px` titlebar + `40px` status bar; unified auto-hide (Persistent / 2–5s / Hidden) & wake-mode settings in windowed & fullscreen modes; pure `#000000` fullscreen & slideshow canvas |
| **Responsiveness & Memory** | SIMD (`fast_image_resize` AVX2/SSE4.1/NEON) `2048px` display proxy + ultra-long strip tiling + async non-blocking decode + directional `Preloader` (±1 neighbor) + `3 entries / 32 MiB` rotation-aware LRU cache |
| **Shortcuts** | Full compatibility with Windows Photo Viewer / Windows Photos (`Ctrl` maps to `Cmd` on macOS) |
| **Safety** | Safe Rust core (minimal isolated Win32 window FFI in `src/win32_window.rs` only), zero `catch_unwind`, zero shell string interpolation in print & OS commands |
| **Portability** | All 63 unified Lucide SVG icons and the transparent app icon are embedded in the single binary |

## Supported Formats

Supports **43 file extensions** with magic-byte container detection (resistant to misnamed extensions):

| Category | Extensions | Backend & Notes | EXIF Orientation |
| --- | --- | --- | :---: |
| **Common Raster** | <kbd>.jpg</kbd> <kbd>.jpeg</kbd> <kbd>.png</kbd> <kbd>.webp</kbd> <kbd>.bmp</kbd> <kbd>.tif</kbd> <kbd>.tiff</kbd> <kbd>.ico</kbd> | Built-in; includes pure-Rust ICC color management, JPEG DCT scaled decode, and huge TIFF streaming | ✅ |
| **Animated** | <kbd>.gif</kbd> <kbd>.webp</kbd> <kbd>.png</kbd> *(APNG)* | Built-in; `Space` pause/resume, frame progress, stays animated after rotation | — |
| **Modern & Vector** | <kbd>.avif</kbd> <kbd>.jxl</kbd> <kbd>.svg</kbd> <kbd>.svgz</kbd> | Built-in JXL (`jxl-oxide`) & SVG (`resvg`); OS-native zero-dep AVIF (Windows WIC / macOS 13+ ImageIO) | ✅ |
| **Classic & Niche** | <kbd>.qoi</kbd> <kbd>.tga</kbd> <kbd>.pnm</kbd> <kbd>.ppm</kbd> <kbd>.pgm</kbd> <kbd>.pbm</kbd> | Built-in; optional Windows Explorer thumbnail provider supported | — |
| **Camera RAW** *(24)* | **Canon** <kbd>.cr2</kbd> <kbd>.cr3</kbd> <kbd>.crw</kbd><br />**Nikon** <kbd>.nef</kbd> <kbd>.nrw</kbd><br />**Sony** <kbd>.arw</kbd> <kbd>.sr2</kbd> <kbd>.srf</kbd><br />**Fuji / OM / Panasonic** <kbd>.raf</kbd> <kbd>.orf</kbd> <kbd>.rw2</kbd><br />**Universal / Others** <kbd>.dng</kbd> <kbd>.pef</kbd> <kbd>.srw</kbd> <kbd>.x3f</kbd> <kbd>.mrw</kbd> <kbd>.erf</kbd> <kbd>.kdc</kbd> <kbd>.dcr</kbd> <kbd>.iiq</kbd> <kbd>.3fr</kbd> <kbd>.rwl</kbd> <kbd>.gpr</kbd> <kbd>.raw</kbd> | Built-in (extracts largest embedded JPEG preview without demosaicing; Canon / Nikon / newer Sony / DNG are usually full-size, Fujifilm / OM / Panasonic are 1616–4416px class) | ✅ |

## Features

- **Display Mode & Frameless Pin (`3`)**: In **Settings → Browsing & Playback → Display Mode**, choose **Remember Choice (default)**, **Fit Window**, **1:1**, or **Frameless Pin**. Frameless Pin tight-fits the window to the image aspect ratio with zero white borders, reveals a top-zone hover HUD with filename, supports scroll-to-resize, `Ctrl+Shift+Scroll` window opacity, a compact context menu, and an auto Always-on-Top toggle.

- **Folder-Aware Opening**: Opening or dropping a single image or folder scans all supported images in natural order (e.g., `img2.png < img10.png`).
- **Edge-to-Edge Fit & Strict Centering**: Fits images cleanly without wasted margins; zooming back out after panning strictly re-centers to `(0, 0)` per axis.
- **HiDPI True 1:1 Zoom, Ultra-Long Strip Tiling & Sharpening**: Cursor-anchored scroll zoom (`0.5%`–`1000%`), left-drag panning, double-click Fit ↔ 1:1 toggle, and CW/CCW `90°` rotation. On Windows 125%/150%/200% and macOS Retina displays, `1:1` maps strictly to physical screen pixels; zooming past `105%` engages a background SIMD `CatmullRom` viewport sharpening pass. Ultra-long vertical/horizontal images (up to `262,144px` per edge) automatically slice into compressed strips with instant off-screen GPU eviction.
- **Filmstrip (`G`), Floating Prev/Next & VSync Transitions**: Centered sliding-window filmstrip with wheel navigation, auto-hiding `<` / `>` stage buttons (appear on mouse move, configurable timeout), `Ctrl/Cmd + wheel` flipping, and VSync-locked dual-layer image transitions (`Fade` / `Slide` / `Zoom` / `None`).
- **Animated GIF / WebP / APNG Playback (`Space`) & Pure-Rust ICC Color Management**: Decodes animated GIF, WebP, and APNG frames with browser-standard delay normalization and safe frame/memory caps. Toggle playback with `Space` or the bottom-bar frame counter button (`1/N`); animations stay animated even after rotation. Built-in pure-Rust ICC v2/v4 RGB color management accurately converts Display P3 / Adobe RGB profiles to sRGB.
- **EXIF, GPS Map & AI Metadata Overlay (`I` / `Alt+Enter`)**: Lazy-loaded on demand; displays file info, camera, lens, aperture, shutter speed, ISO, capture time, and orientation via `kamadak-exif`. Shows **GPS coordinates & altitude** with a one-click **"Open in Map ↗"** button (OpenStreetMap). Parses **AI generation metadata** from PNG `tEXt` / `zTXt` / `iTXt` (including compressed chunks), EXIF `UserComment` / `ImageDescription` / `Software`, and XMP `<dc:description>` (Stable Diffusion / Forge / NovelAI / ComfyUI / SwarmUI / InvokeAI / DreamStudio / Midjourney) with a one-click prompt copy button.
- **Built-in Modern Print Preview & Batch Printing (`Ctrl/Cmd+P`)**: Dual-pane matte print dialog matching the active theme. Lists real OS printers, supports **Current / All / Custom selection** batch printing with live page navigation (`‹ 1 / N ›`), **Auto** per-page orientation / Portrait / Landscape, `A4` / `A3` / `Letter`, **Contain** (default, never crops charts/text) / Cover, `Normal` / `Narrow` / `None` margins, and `1–99` copies. Sends all selected pages as a **single multi-page print job** via `.NET PrintDocument` (Windows) or CUPS `lp` (macOS/Linux).
- **Immersive Slideshow (`F6`), Refresh (`F5`), Rename, Clipboard & Trash**: Press `F6` or click Play for standard immersive slideshow playback (auto-fullscreen by default, pure-black canvas, hidden chrome & filmstrip; configurable interval `1–10s` and fullscreen toggle in **Settings → Browsing & Playback → Slideshow**). Moving the mouse reveals a minimal bottom floating control pill (Prev / Pause-Resume / Next / Progress / Exit); press `Space` to pause/resume, `← / →` to step and reset the countdown, or `Esc` / `F6` to exit and automatically restore the previous window state. Press `F5` / `Ctrl/Cmd+R` or use context-menu Refresh to reload the current image and rescan the folder (focusing the window also auto-detects external edits to the current image). Double-click the filename or press `F2` to rename in-place; `Ctrl/Cmd+C` copies the image or selected OCR text; `Delete` moves to Trash with an `Enter`-confirmable dialog.
- **OS-Native Live Text OCR (`O`)**: Zero bundled ML models (Windows WinRT `OcrEngine` / macOS Apple Vision / Linux `tesseract`). Press `O`, click the bottom-right scan icon, or use the context menu for macOS Live Text-style in-place text selection (I-beam cursor, character-level drag highlight, double-click word, triple-click line, `Ctrl/Cmd+A` select all, `Ctrl/Cmd+C` or floating Copy pill, and right-click options for single-line join and OCR language switching).
- **Built-in Light Editor & Visual Drag Crop (`Ctrl/Cmd+E`)**: Real-time preview with interactive drag-to-crop / move box (`Free` / `1:1` / `4:3` / `16:9` / `3:4` / `9:16`), horizontal/vertical flips, 90° rotation, brightness/contrast/saturation, grayscale (alpha-preserving), and invert. Supports one-click Copy and native-format Save (non-destructive copy by default; optional overwrite toggle in Settings).
- **Batch Format Converter & Resizer (`Ctrl/Cmd+S`)**: Convert `Current / All / Custom` selections to `PNG`, `JPEG` (quality `75–100`), lossless `WebP`, `BMP`, `TIFF`, `ICO`, `QOI`, or `TGA` with aspect-preserving resize presets, direct "Save" to the current folder, Copy, and automatic anti-overwrite renaming.
- **2-Pane Cell Group Settings Center (`Ctrl/Cmd+,`)**: Persists preferences locally (`settings.ini`; supports portable mode via `<exe_dir>/portable` or `<exe_dir>/data/settings.ini` with automatic fallback if read-only) across Appearance, Browsing & Playback, Default Apps (per-supported-format icon + switch cells with a **24-hour disk cache**, per-user Windows `HKCU` registration, and a one-click **Windows Explorer Thumbnail Provider (`viewrs_thumb.dll`)** toggle for `.jxl` / `.svgz` / `.tga` / `.pnm` / `.qoi` / `.ico` & huge TIFF previews), **Shortcuts**, and About & Updates. Includes **5-language live UI switching** (System Auto / 简体中文 / 繁體中文 / English / 日本語 / Русский), **UI Font Size** (Small / Normal / Large), **Sort Order**, **Toolbar Auto-Hide & Wake Mode**, **Startup Window**, **Free Image Drag**, **Esc to Quit** toggle, and **Middle Click** action.
- **Compact Context Menu, Set as Wallpaper & Native "Open With" (`Alt+E` / `⌥E`)**: Right-click the canvas for 4 top quick-action icon buttons (Copy, Rotate Left, Rotate Right, Fit / 1:1 Toggle) plus Flip H/V, Frameless Pin, Fullscreen, Info, OCR, Edit, **Open With…** (invokes the OS native app chooser), **Set as Wallpaper** (Desktop & Lock Screen on Windows; Desktop on macOS/Linux, with automatic PNG transcoding for non-native formats), Convert, Print, Reveal in Explorer/Finder, Rename, Trash, and Settings.
- **Configurable Spring Filmstrip**: Customizable thumbnail count (`5 / 7 / 9 / 11 / 15`) with a frameless floating track and critically-damped spring motion; uses a 0ms thumbnail placeholder when switching to uncached high-res images.
- **Auto/Manual Update Checker & Windows Silent Upgrade**: Checks for updates 60 seconds after launch with a 24-hour throttle (configurable in Settings). Prefers GitHub Releases first and falls back automatically to the Cloudflare edge-cached mirror (`dl.942159879.xyz`) when unreachable. Displays a live inline download progress bar, enforces trusted HTTPS hosts and **SHA-256** verification before running any binary, performs one-click silent in-place upgrades with automatic relaunch on Windows, and shows a clean post-update changelog on first launch.
- **Auto-Dismissing Toasts**: `2.8s` for info, `4.5s` for errors, click or press `Esc` to dismiss, sanitized single-line truncation.
- **Complete Shortcut Tooltips**: Every top-bar, window-control, and status-bar icon button includes a descriptive tooltip with shortcut hints.

> [!TIP]
> The app UI supports **简体中文**, **繁體中文**, **English**, **日本語**, and **Русский** out of the box (with automatic system locale detection and instant live switching in **Settings → Appearance → Language**).

## Keyboard Shortcuts

On macOS, <kbd>Ctrl</kbd> automatically maps to <kbd>Cmd</kbd>.

<table>
  <thead>
    <tr>
      <th align="left" width="400">Shortcut / Gesture</th>
      <th align="left" width="520">Action</th>
    </tr>
  </thead>
  <tbody>
    <tr><td colspan="2"><strong>Navigation, Zoom &amp; Rotation</strong></td></tr>
    <tr>
      <td><kbd>←</kbd> <kbd>→</kbd> · <kbd>PageUp</kbd> <kbd>PageDown</kbd> · <kbd>A</kbd> <kbd>D</kbd> · <kbd>Ctrl</kbd>+<kbd>Scroll</kbd> · Mouse Back/Forward</td>
      <td>Previous / Next image</td>
    </tr>
    <tr>
      <td><kbd>Home</kbd> / <kbd>End</kbd></td>
      <td>First / Last image</td>
    </tr>
    <tr>
      <td><kbd>↑</kbd> <kbd>↓</kbd> <kbd>←</kbd> <kbd>→</kbd> (when zoomed) · Left-drag</td>
      <td>Smoothly pan canvas</td>
    </tr>
    <tr>
      <td><kbd>+</kbd> / <kbd>-</kbd> (or <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>-</kbd>, Scroll)</td>
      <td>Zoom in / out</td>
    </tr>
    <tr>
      <td><kbd>1</kbd> / <kbd>2</kbd> / Double-click image</td>
      <td>Fit window / <code>1:1</code> actual size / Toggle <code>Fit ↔ 1:1</code></td>
    </tr>
    <tr>
      <td><kbd>3</kbd> (or <kbd>Ctrl</kbd>+<kbd>3</kbd>)</td>
      <td>Frameless Pin mode (scroll to resize, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Scroll</kbd> opacity, <kbd>Esc</kbd> to exit)</td>
    </tr>
    <tr>
      <td><kbd>R</kbd> / <kbd>Shift</kbd>+<kbd>R</kbd></td>
      <td>Rotate <code>90°</code> CW / CCW</td>
    </tr>
    <tr>
      <td><kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>Shift</kbd>+<kbd>V</kbd></td>
      <td>Flip horizontal / vertical</td>
    </tr>
    <tr><td colspan="2"><strong>View, Playback &amp; Appearance</strong></td></tr>
    <tr>
      <td><kbd>F11</kbd> / <kbd>F</kbd></td>
      <td>Toggle pure-black fullscreen</td>
    </tr>
    <tr>
      <td><kbd>F6</kbd></td>
      <td>Start / exit immersive slideshow (auto-fullscreen by default; configurable in Settings)</td>
    </tr>
    <tr>
      <td><kbd>Space</kbd></td>
      <td>Pause / resume slideshow (or play / pause animated GIF · WebP · APNG)</td>
    </tr>
    <tr>
      <td><kbd>F5</kbd> / <kbd>Ctrl</kbd>+<kbd>R</kbd></td>
      <td>Reload current image &amp; rescan folder (keeps zoom/pan)</td>
    </tr>
    <tr>
      <td><kbd>G</kbd> · <kbd>H</kbd> · <kbd>T</kbd> · <kbd>L</kbd></td>
      <td>Filmstrip · Toggle toolbar · Checkerboard · Dark/Light theme</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>T</kbd></td>
      <td>Toggle Always on Top</td>
    </tr>
    <tr>
      <td><kbd>Esc</kbd></td>
      <td>Exit slideshow → dialog/menu → OCR → pin → fullscreen → info → restore toolbar (optional quit toggle in Settings)</td>
    </tr>
    <tr>
      <td>Right-click / Middle-click</td>
      <td>Compact context menu / Configurable middle-click action</td>
    </tr>
    <tr><td colspan="2"><strong>Files, OCR &amp; Tools</strong></td></tr>
    <tr>
      <td><kbd>I</kbd> / <kbd>Ctrl</kbd>+<kbd>I</kbd> / <kbd>Alt</kbd>+<kbd>Enter</kbd></td>
      <td>Toggle EXIF / GPS / AI info overlay</td>
    </tr>
    <tr>
      <td><kbd>O</kbd> / <kbd>Ctrl</kbd>+<kbd>A</kbd></td>
      <td>Recognize text (OS-native Live Text OCR) / Select all recognized text</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>O</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd></td>
      <td>Open image / Open folder</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>W</kbd></td>
      <td>Close current image to welcome screen (press again to close window)</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>C</kbd></td>
      <td>Copy image (or selected OCR text) to clipboard</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>E</kbd> / <kbd>Alt</kbd>+<kbd>E</kbd></td>
      <td>Light editor &amp; crop / Native "Open With…" chooser (macOS: <kbd>⌥</kbd>+<kbd>E</kbd>)</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>S</kbd> / <kbd>Ctrl</kbd>+<kbd>P</kbd></td>
      <td>Batch format conversion &amp; resize / Print preview &amp; batch printing</td>
    </tr>
    <tr>
      <td><kbd>F2</kbd> / Double-click filename</td>
      <td>Rename image in-place (preserves extension)</td>
    </tr>
    <tr>
      <td><kbd>Delete</kbd></td>
      <td>Move to Recycle Bin / Trash (confirmable with <kbd>Enter</kbd>)</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>,</kbd></td>
      <td>Open Settings center</td>
    </tr>
  </tbody>
</table>

## Building from Source

- **Rust**: Stable toolchain (`edition = "2024"`). Run `rustup update stable`.
- **Windows**: Visual Studio Build Tools 2022 ("Desktop development with C++" + Windows 10/11 SDK).
- **macOS**: `xcode-select --install`
- **Linux (Ubuntu / Debian)**:
  ```bash
  sudo apt install -y build-essential pkg-config clang cmake \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libfontconfig1-dev libfreetype6-dev libvulkan-dev libasound2-dev
  ```

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS

cargo run --release
cargo run --release # SVG & JXL built-in; AVIF uses OS-native decoding

# Checks
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Architecture

```mermaid
flowchart LR
    Input["CLI / Drop / Dialog"] --> Scanner["scanner.rs<br/>Natural-Order Scan"]
    Scanner --> App["app/<br/>GPUI View & Controller"]
    App --> Cache["cache.rs<br/>3-entry / 32 MiB LRU"]
    App --> Preloader["Preloader Thread<br/>Zero-Delay ±1 Directional"]
    App --> Thumbs["ThumbnailLoader Thread<br/>Lazy 160px SIMD Thumbnails"]
    Preloader --> Decoder["decoder.rs<br/>SIMD / Proxy / Strips / CatmullRom"]
    Thumbs --> Decoder
    Cache --> Decoder
    App --> Viewer["viewer.rs<br/>HiDPI 1:1 / Center / Free Pan"]
    App --> Ocr["ocr.rs<br/>OS-Native Live Text OCR"]
    App --> Meta["metadata.rs<br/>EXIF / GPS / AI"]
    App --> Editor["editor.rs<br/>Light Edit / Convert"]
    App --> Print["print.rs<br/>No-Shell Native Print"]
    App --> Updater["updater.rs<br/>Dual-Source / SHA-256"]
```

## FAQ

<details>
<summary><b>Why is HEIC / HEIF (<code>.heic</code> / <code>.heif</code>) not built in?</b></summary>

HEIC/HEIF relies on **HEVC (H.265)**, which is encumbered by commercial patent pools:
- Windows does not include a free built-in HEVC decoder (the Microsoft Store HEVC Video Extensions are paid).
- As a lightweight MIT-licensed open-source project, ViewRS avoids bundling patent-encumbered third-party C/C++ decoders.
- For modern royalty-free formats, ViewRS supports **AVIF** and **JPEG XL (`.jxl`)** out of the box.
</details>

<details>
<summary><b>Why do Debug builds on Windows log <code>0x887A002D</code>?</b></summary>

`gpui_renderer_d3d11` probes the optional Windows **Graphics Tools** debug layer only in Debug builds. If not installed, Windows returns `DXGI_ERROR_SDK_COMPONENT_MISSING` (`0x887A002D`) and GPUI gracefully falls back to normal GPU rendering. Use **Release builds** (no message), or install Graphics Tools via `Add-WindowsCapability -Online -Name Tools.Graphics.DirectX~~~~0.0.1.0`.
</details>

<details>
<summary><b>Cargo hangs at "Updating crates.io index"</b></summary>

Disable HTTP/2 multiplexing temporarily:
```powershell
$env:CARGO_HTTP_MULTIPLEXING = "false"
cargo build --release
```
</details>

<details>
<summary><b>How do I refresh a cached Windows taskbar icon after upgrading?</b></summary>

```powershell
taskkill /f /im explorer.exe
del /a /q "$env:LOCALAPPDATA\IconCache.db"
del /a /q "$env:LOCALAPPDATA\Microsoft\Windows\Explorer\iconcache_*.db"
start explorer.exe
```
</details>

## Star History

<p align="center">
  <a href="https://www.star-history.com/#pandaJS404/ViewRS&Date">
    <img src="docs/images/star-history.png" alt="ViewRS Star History" width="640" />
  </a>
</p>

## Documentation & Community

- [Changelog](CHANGELOG.md) · [Testing Guide](TESTING.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Third-Party Notices](THIRD_PARTY_NOTICES.md)
- Report bugs or suggest features in [Issues](https://github.com/pandaJS404/ViewRS/issues), or chat in [Discussions](https://github.com/pandaJS404/ViewRS/discussions).
- If you find ViewRS helpful, you can support ongoing development on [Afdian (爱发电)](https://afdian.com/a/viewRS).

## License

- Original source code is licensed under the **MIT License**. See [`LICENSE`](LICENSE).
- Upstream dependency licenses and clean-room references are documented in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

## Code Signing Policy

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **Committers and reviewers**: Only the repository maintainer (`pandaJS404`) has access to trigger builds and approve signing requests. All Windows release binaries are built directly from this public repository via GitHub Actions.
- **Privacy policy**: ViewRS runs locally and does not transfer any user images or personal data to third parties. Network access occurs only when checking for updates (GitHub Releases / fallback update mirror).
