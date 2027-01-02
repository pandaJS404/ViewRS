<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="88" height="88" />
  <h1>ViewRS</h1>
  <p><strong>A Fast, Minimalist, GPU-Accelerated Cross-Platform Image Viewer</strong></p>
  <p>Built with Rust &amp; <a href="https://github.com/zed-industries/gpui">GPUI</a> · Ultra-long &amp; gigapixel ready · OS-native OCR · Windows Photos shortcuts</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <strong>English</strong> ·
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
    <a href="#download--quick-start"><strong>Download</strong></a> ·
    <a href="#screenshots">Screenshots</a> ·
    <a href="#why-viewrs">Benchmarks</a> ·
    <a href="#supported-formats">Formats</a> ·
    <a href="#features">Features</a> ·
    <a href="#keyboard-shortcuts">Shortcuts</a> ·
    <a href="#faq">FAQ</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero-en.webp" alt="ViewRS" width="100%" />
</p>

> **ViewRS** is an open-source image viewer built to stay fast, calm, and distraction-free — matte Gemini-inspired dual themes (flat solid surfaces, `1px` borders, zero blur overhead), zero ads, zero cloud lock-in, and zero startup network traffic. Designed for instant everyday browsing, ultra-long &amp; gigapixel images, OS-native Live Text OCR, frameless pinning, EXIF/AI metadata, light editing, batch conversion, and multi-page printing.

---

## Download & Quick Start

**Install on Windows via WinGet (available now)**:

```powershell
winget install pandaJS404.ViewRS
```

Or download an installer / portable archive from [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases/latest):

<table>
  <thead>
    <tr>
      <th align="left" width="220">Platform</th>
      <th align="left" width="420">Recommended Installer</th>
      <th align="left" width="280">Portable Archive</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows (x64)</strong></td>
      <td><code>ViewRS-v*-windows-x64-setup.exe</code> (no admin required)<br /><code>ViewRS-v*-windows-x64.msi</code> (standard MSI)</td>
      <td><code>ViewRS-v*-windows-x64.zip</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Apple Silicon)</strong></td>
      <td><code>ViewRS-v*-macos-arm64.dmg</code> (drag to Applications)</td>
      <td><code>ViewRS-v*-macos-arm64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Intel)</strong></td>
      <td><code>ViewRS-v*-macos-x64.dmg</code> (drag to Applications)</td>
      <td><code>ViewRS-v*-macos-x64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>Linux (x64)</strong></td>
      <td><code>ViewRS-v*-linux-x64.deb</code> (Debian / Ubuntu)</td>
      <td><code>ViewRS-v*-linux-x64.tar.gz</code></td>
    </tr>
  </tbody>
</table>

> [!TIP]
> **First-launch note (Windows release code-signing certificate via SignPath Foundation is pending approval)**:
> - **Windows (SmartScreen)**: Click **More info → Run anyway** (all release files include `.sha256` checksums).
> - **macOS (Gatekeeper)**: Right-click `ViewRS.app` → **Open**, or run once in Terminal: `xattr -cr /Applications/ViewRS.app`.

<details>
<summary><b>More: Portable mode, SHA-256 verification &amp; CLI launch</b></summary>

- **Portable Mode**: Extract the `.zip` archive and create an empty `portable` file (or `data/settings.ini`) next to `viewrs.exe` to store all settings in `<exe_dir>/data/` (automatically falls back to the OS config dir if read-only).
- **CLI Launch**:
  ```powershell
  .\viewrs.exe "C:\Pictures\album"
  ```
  ```bash
  ./viewrs ~/Pictures/album
  ```
- **SHA-256 Verification**:
  ```powershell
  Get-FileHash .\ViewRS-*-windows-x64* -Algorithm SHA256
  ```
  ```bash
  sha256sum -c ViewRS-*.sha256
  ```
</details>

---

## Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="Dark Theme" />
      <br /><sub><b>Dark Theme (default)</b> — <code>#131314</code> canvas for distraction-free viewing</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="Light Theme" />
      <br /><sub><b>Light Theme (<kbd>L</kbd>)</b> — <code>#F8F9FA</code> canvas for crisp daylight browsing</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-filmstrip-exif.webp" alt="Filmstrip and EXIF Info Overlay" />
      <br /><sub><b>Filmstrip (<kbd>G</kbd>) + EXIF / GPS / AI Overlay (<kbd>I</kbd>)</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-print-preview.webp" alt="Built-in Print Preview and Batch Printing" />
      <br /><sub><b>Print Preview &amp; Single Multi-Page Batch Print (<kbd>Ctrl</kbd>+<kbd>P</kbd>)</b></sub>
    </td>
  </tr>
</table>

---

## Why ViewRS

<p align="center">
  <img src="docs/promo/compare-en.webp" alt="ViewRS vs Windows 11 Photos Comparison" width="640" />
</p>

<table>
  <thead>
    <tr>
      <th align="left" width="300">Metric (lower is better)</th>
      <th align="left" width="280">ViewRS</th>
      <th align="left" width="180">Windows 11 Photos</th>
      <th align="left" width="160">Difference</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Installer / Binary Size</strong></td>
      <td><strong>~7 MB</strong> installer · <strong>20.94 MB</strong> binary</td>
      <td>881.2 MB</td>
      <td><strong>42.1× smaller</strong></td>
    </tr>
    <tr>
      <td><strong>Window Ready Time (median)</strong></td>
      <td><strong>124 ms</strong> (124–125 ms)</td>
      <td>348 ms</td>
      <td><strong>2.8× faster</strong></td>
    </tr>
    <tr>
      <td><strong>Private WS RAM — JPEG</strong></td>
      <td><strong>30.3 MB</strong> (1 process)</td>
      <td>142.0 MB (2 processes)</td>
      <td><strong>4.7× less</strong></td>
    </tr>
    <tr>
      <td><strong>Private WS RAM — 4K PNG Folder</strong></td>
      <td><strong>50.6 MB</strong> (1 process)</td>
      <td>184.7 MB (2 processes)</td>
      <td><strong>3.7× less</strong></td>
    </tr>
    <tr>
      <td><strong>Total Working Set — JPEG</strong></td>
      <td><strong>63.0 MB</strong></td>
      <td>350.4 MB</td>
      <td><strong>5.6× less</strong></td>
    </tr>
  </tbody>
</table>

<details>
<summary><b>Full Feature Comparison: ViewRS vs Windows 11 Photos (23 dimensions)</b></summary>

<br />

<table>
  <thead>
    <tr>
      <th align="left" width="340">Feature</th>
      <th align="left" width="380">ViewRS</th>
      <th align="left" width="200">Windows 11 Photos</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Common raster formats</strong> (JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA)</td>
      <td>✅ Built-in</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>SVG / SVGZ &amp; JPEG XL (<code>.jxl</code>)</strong></td>
      <td>✅ Built-in (<code>resvg</code> / <code>jxl-oxide</code>)</td>
      <td>⚠️ Partial / extension</td>
    </tr>
    <tr>
      <td><strong>AVIF (royalty-free)</strong></td>
      <td>✅ OS-native zero-dep (Win AV1 Extension / macOS 13+)</td>
      <td>⚠️ Extension required</td>
    </tr>
    <tr>
      <td><strong>Camera RAW embedded preview</strong> (24 RAW formats)</td>
      <td>✅ Largest embedded JPEG, instant open (often full-size)</td>
      <td>⚠️ Extension required</td>
    </tr>
    <tr>
      <td><strong>HEIC / HEIF / LIVP / Video playback &amp; editing</strong></td>
      <td>❌ Not supported (HEIC uses patent-encumbered HEVC/H.265; royalty-free AVIF/JXL built-in)</td>
      <td>✅ (some require paid extensions)</td>
    </tr>
    <tr>
      <td><strong>Embedded ICC color management (Display P3 / Adobe RGB → sRGB)</strong></td>
      <td>✅ Pure-Rust ICC v2/v4 automatic conversion</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>Ultra-long vertical / web screenshots (up to <code>262,144px</code>)</strong></td>
      <td>✅ Compressed strip tiling + instant off-screen GPU eviction</td>
      <td>⚠️ Basic scaling</td>
    </tr>
    <tr>
      <td><strong>Gigapixel / huge uncompressed TIFF (e.g., 1.9 GB scrolls)</strong></td>
      <td>✅ Streaming row-skip + JPEG DCT scaled decode, OOM-safe</td>
      <td>⚠️ Sluggish or fails</td>
    </tr>
    <tr>
      <td><strong>HiDPI true 1:1 &amp; zoom sharpening (Windows / Retina)</strong></td>
      <td>✅ Physical pixel-exact <code>1:1</code> + SIMD <code>CatmullRom</code> viewport pass</td>
      <td>⚠️ Basic scaling</td>
    </tr>
    <tr>
      <td><strong>OS-native Live Text OCR (<kbd>O</kbd>)</strong></td>
      <td>✅ In-place drag/word/line select &amp; copy (zero bundled models)</td>
      <td>✅ (Windows only)</td>
    </tr>
    <tr>
      <td><strong>Windows Explorer thumbnail provider (optional DLL)</strong></td>
      <td>✅ JXL/SVGZ/TGA/PNM/QOI/ICO/large TIFF (non-destructive)</td>
      <td>❌</td>
    </tr>
    <tr>
      <td><strong>Animated GIF / WebP / APNG controls</strong></td>
      <td>✅ <kbd>Space</kbd> pause/resume + frame counter</td>
      <td>⚠️ Basic playback</td>
    </tr>
    <tr>
      <td><strong>Free pan / cursor zoom / strict centering / natural-order scan</strong></td>
      <td>✅</td>
      <td>⚠️ No natural-order guarantee</td>
    </tr>
    <tr>
      <td><strong>Transparency checkerboard / Dual theme</strong></td>
      <td>✅ (<kbd>T</kbd> / <kbd>L</kbd>)</td>
      <td>❌</td>
    </tr>
    <tr>
      <td><strong>EXIF metadata / GPS map link / AI generation params</strong></td>
      <td>✅ (lazy-loaded + OpenStreetMap + SD/ComfyUI/C2PA copy)</td>
      <td>⚠️ Basic EXIF only</td>
    </tr>
    <tr>
      <td><strong>Light editor (crop / flip / rotate / color / grayscale / invert)</strong></td>
      <td>✅ (<kbd>Ctrl</kbd>+<kbd>E</kbd>, non-destructive copy)</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>Batch format converter &amp; resizer (8 formats)</strong></td>
      <td>✅ (<kbd>Ctrl</kbd>+<kbd>S</kbd>)</td>
      <td>❌ Single save-as only</td>
    </tr>
    <tr>
      <td><strong>Print preview &amp; single multi-page batch job</strong></td>
      <td>✅ (<kbd>Ctrl</kbd>+<kbd>P</kbd>)</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>Set as desktop / lock screen wallpaper</strong></td>
      <td>✅ (Windows desktop + lock screen / macOS &amp; Linux desktop)</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>Markup / AI erase / background blur</strong></td>
      <td>❌</td>
      <td>✅</td>
    </tr>
    <tr>
      <td><strong>Frameless Pin / Immersive slideshow / Recycle Bin</strong></td>
      <td>✅ (<kbd>3</kbd> Pin / <kbd>F6</kbd> Slideshow / <kbd>Delete</kbd>)</td>
      <td>⚠️ No pin mode</td>
    </tr>
    <tr>
      <td><strong>Cross-platform (Windows / macOS / Linux)</strong></td>
      <td>✅</td>
      <td>❌ Windows only</td>
    </tr>
    <tr>
      <td><strong>Zero ads, zero cloud lock-in, zero startup network traffic</strong></td>
      <td>✅</td>
      <td>❌</td>
    </tr>
  </tbody>
</table>
</details>

---

## Supported Formats

Supports **43 file extensions** with magic-byte container detection (resistant to misnamed extensions):

<table>
  <thead>
    <tr>
      <th align="left" width="140">Category</th>
      <th align="left" width="440">Extensions</th>
      <th align="left" width="260">Backend &amp; Notes</th>
      <th align="center" width="80">EXIF</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Common Raster</strong></td>
      <td><kbd>.jpg</kbd> <kbd>.jpeg</kbd> <kbd>.png</kbd> <kbd>.webp</kbd> <kbd>.bmp</kbd> <kbd>.tif</kbd> <kbd>.tiff</kbd> <kbd>.ico</kbd></td>
      <td>Built-in; pure-Rust ICC color management, JPEG DCT scaled decode &amp; huge TIFF streaming</td>
      <td align="center">✅</td>
    </tr>
    <tr>
      <td><strong>Animated</strong></td>
      <td><kbd>.gif</kbd> <kbd>.webp</kbd> <kbd>.png</kbd> <em>(APNG)</em></td>
      <td>Built-in; <kbd>Space</kbd> pause/resume, frame counter &amp; rotation-safe playback</td>
      <td align="center">—</td>
    </tr>
    <tr>
      <td><strong>Modern &amp; Vector</strong></td>
      <td><kbd>.avif</kbd> <kbd>.jxl</kbd> <kbd>.svg</kbd> <kbd>.svgz</kbd></td>
      <td>Built-in JXL &amp; SVG; OS-native zero-dep AVIF (Windows WIC / macOS 13+ ImageIO)</td>
      <td align="center">✅</td>
    </tr>
    <tr>
      <td><strong>Classic &amp; Niche</strong></td>
      <td><kbd>.qoi</kbd> <kbd>.tga</kbd> <kbd>.pnm</kbd> <kbd>.ppm</kbd> <kbd>.pgm</kbd> <kbd>.pbm</kbd></td>
      <td>Built-in; optional Windows Explorer thumbnail provider supported</td>
      <td align="center">—</td>
    </tr>
    <tr>
      <td><strong>Camera RAW</strong><br /><em>(24 formats)</em></td>
      <td>
        <strong>Canon</strong> <kbd>.cr2</kbd> <kbd>.cr3</kbd> <kbd>.crw</kbd><br />
        <strong>Nikon</strong> <kbd>.nef</kbd> <kbd>.nrw</kbd><br />
        <strong>Sony</strong> <kbd>.arw</kbd> <kbd>.sr2</kbd> <kbd>.srf</kbd><br />
        <strong>Fuji / OM / Panasonic</strong> <kbd>.raf</kbd> <kbd>.orf</kbd> <kbd>.rw2</kbd><br />
        <strong>Universal / Others</strong> <kbd>.dng</kbd> <kbd>.pef</kbd> <kbd>.srw</kbd> <kbd>.x3f</kbd> <kbd>.mrw</kbd> <kbd>.erf</kbd> <kbd>.kdc</kbd> <kbd>.dcr</kbd> <kbd>.iiq</kbd> <kbd>.3fr</kbd> <kbd>.rwl</kbd> <kbd>.gpr</kbd> <kbd>.raw</kbd>
      </td>
      <td>Built-in (extracts largest embedded JPEG preview; Canon/Nikon/newer Sony/DNG are usually full-size)</td>
      <td align="center">✅</td>
    </tr>
  </tbody>
</table>

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>⚡ Instant Startup &amp; Tight Memory Reclamation</strong><br />
      <sub>Native Rust + GPUI GPU rendering, <code>fast_image_resize</code> SIMD <code>2048px</code> display proxy, <code>3-entry / 32 MiB</code> rotation-aware LRU, and sliding-window thumbnails that stay flat across 200+ 4K flips.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🖼️ Ultra-Long, Gigapixel &amp; True HiDPI 1:1</strong><br />
      <sub>Up to <code>262,144px</code> compressed strip tiling, <code>2048×2048</code> 2D tile grids, streaming disk reads for 1.9 GB uncompressed TIFFs, physical pixel-exact <code>1:1</code>, and SIMD <code>CatmullRom</code> zoom sharpening.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>📌 Frameless Pin &amp; Immersive Slideshow</strong><br />
      <sub>Press <kbd>3</kbd> for Frameless Pin (aspect-locked window, top-zone hover HUD with title, scroll-to-resize, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Scroll</kbd> opacity, auto Always-on-Top); press <kbd>F6</kbd> for pure-black fullscreen slideshow.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🔍 OS-Native Live Text OCR</strong><br />
      <sub>Zero bundled ML models (Windows WinRT / macOS Vision / Linux Tesseract). Press <kbd>O</kbd> for in-place character drag selection, double-click word, triple-click line, and tilted text support.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🎨 Pure-Rust ICC Color &amp; Multi-Frame Animations</strong><br />
      <sub>Built-in zero-dep ICC v2/v4 RGB color manager converts Display P3 / Adobe RGB to sRGB accurately; full GIF / WebP / APNG animation playback with <kbd>Space</kbd> pause/resume.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>📷 EXIF · GPS Map · AI Generation Metadata</strong><br />
      <sub>Press <kbd>I</kbd> for lazy-loaded camera &amp; exposure info, one-click OpenStreetMap GPS links, and auto-parsed Stable Diffusion / ComfyUI / NovelAI / Midjourney / C2PA / AIGC prompts.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>✂️ Light Editor, Batch Convert &amp; Multi-Page Print</strong><br />
      <sub>Interactive 8-handle visual crop, flip, and color adjustments (non-destructive by default); 8-format batch converter &amp; resizer; WYSIWYG print preview sending one multi-page print job.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🌍 5 Languages, Portable Mode &amp; Silent Updates</strong><br />
      <sub>Live switching across 简体中文 / 繁體中文 / English / 日本語 / Русский, UI font scaling, Set as Wallpaper, admin-free file associations &amp; thumbnail DLL, and SHA-256 verified updates.</sub>
    </td>
  </tr>
</table>

---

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

---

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
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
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

---

## FAQ

<details>
<summary><b>Why is HEIC / HEIF (<code>.heic</code> / <code>.heif</code>) not built in?</b></summary>

HEIC/HEIF relies on **HEVC (H.265)**, which is encumbered by commercial patent pools:
- Windows does not include a free built-in HEVC decoder (Microsoft Store HEVC Video Extensions are paid).
- As a lightweight MIT-licensed open-source project, ViewRS avoids bundling patent-encumbered third-party C/C++ decoders.
- For modern royalty-free formats, ViewRS supports **AVIF** and **JPEG XL (`.jxl`)** out of the box.
</details>

<details>
<summary><b>Why do Debug builds on Windows log <code>0x887A002D</code>?</b></summary>

`gpui_renderer_d3d11` probes the optional Windows Graphics Tools debug layer only in Debug builds and gracefully falls back to normal GPU rendering. Use **Release builds** (`cargo run --release`) for clean logs.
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

## Code Signing Policy

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **Committers and reviewers**: Only the repository maintainer (`pandaJS404`) has access to trigger builds and approve signing requests. All Windows release binaries are built directly from this public repository via GitHub Actions.
- **Privacy policy**: ViewRS runs locally and does not transfer any user images or personal data to third parties. Network access occurs only when checking for updates (GitHub Releases / fallback update mirror).

---

<div align="center">
  <p>
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="TESTING.md">Testing</a> ·
    <a href="CONTRIBUTING.md">Contributing</a> ·
    <a href="SECURITY.md">Security</a> ·
    <a href="THIRD_PARTY_NOTICES.md">Third-Party Notices</a> ·
    <a href="LICENSE">MIT License</a>
  </p>
  <p>
    Report issues in <a href="https://github.com/pandaJS404/ViewRS/issues">Issues</a>, or support development on <a href="https://afdian.com/a/viewRS">Afdian</a>
  </p>
</div>
