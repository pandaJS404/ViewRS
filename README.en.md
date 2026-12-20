<div align="center">
  <img src="assets/icon.png" alt="ViewRS Icon" width="96" height="96" />
  <h1>ViewRS</h1>
  <p>A minimalist, cross-platform, GPU-accelerated image viewer built with Rust and <a href="https://github.com/zed-industries/gpui">GPUI</a>.</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <strong>English</strong> ·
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

ViewRS features a clean, matte Gemini-inspired dual theme (flat solid surfaces, subtle `1px` borders, no glass blur overhead), Simplified Chinese UI, and full compatibility with **Windows Photo Viewer / Windows Photos** shortcuts.

## Key Features

- **Matte Dual Theme**: Press `L` to toggle dark/light theme and `T` to toggle transparency checkerboard background.
- **Integrated Single-Row Titlebar**: Transparent titlebar merged into the `52px` top toolbar. Reserves `76px` for macOS traffic lights, renders crisp SVG window controls on Windows/Linux (`#E81123` close hover), enables drag/double-click only on empty spacer space, and switches to pure `#000000` edge-to-edge fullscreen (`F11` / `F`).
- **Icon-First Chrome with Tooltips**: 23 embedded Lucide 24×24 wireframe SVG icons and a transparent-background app icon (`gpui::AssetSource`, zero external file dependencies), all paired with shortcut tooltips.
- **Folder-Aware Opening**: Opening or dropping a single image or folder automatically scans all supported images in natural order (e.g., `img2.png < img10.png`).
- **Filmstrip (`G`) & Background Workers**: Filmstrip starts collapsed (`show_filmstrip = false`) to keep the canvas unobstructed. Dedicated `ThumbnailLoader` decodes thumbnails (`160px` max edge) outward from the active index; `Preloader` decodes ±2 neighbor full-size images into a rotation-aware LRU cache (12 entries / 512 MiB cap).
- **Edge-to-Edge Fit & Strict Centering**: Fits the image cleanly against available stage space; zooming back down after panning re-centers strictly to `(0, 0)` per axis.
- **Multi-Format Decoding & EXIF**: Supports JPEG, PNG, WebP, GIF, BMP, TIFF, ICO, QOI, PNM, and TGA out of the box with automatic EXIF orientation correction. Optional Cargo features enable `svg` (`resvg`), `jxl` (`jxl-oxide`), and `avif`. Metadata overlay (`I` / `Alt+Enter`) displays camera, lens, aperture, shutter speed, ISO, capture time, and orientation via `kamadak-exif`.
- **Safe Cross-Platform Printing (`Ctrl/Cmd+P`)**: Executed on a background thread with zero shell string interpolation. Windows uses `Start-Process -FilePath $env:VIEWRS_PRINT_PATH -Verb Print` with automatic `mspaint.exe /p` fallback; macOS tries `lp --` and falls back to Preview; Linux tries `lp --` then `lpr --`. Rotated or non-native images are exported to a temporary PNG for WYSIWYG output.
- **Clipboard, Trash & Slideshow**: Copy image pixels (`Ctrl/Cmd+C`), move to Recycle Bin / Trash (`Delete`), run 3-second slideshows (`F5`), and auto-dismissing single-line toast notifications (`2.8s` info / `4.5s` error, click or `Esc` to dismiss).
- **Auto-Hiding Chrome**: Top and bottom bars fade out after `2.6s` of inactivity (kept visible during slideshow or while info overlay is open).

## Keyboard Shortcuts

On macOS, `Ctrl` maps to `Cmd` automatically at compile time (`sec!()`).

| Category | Shortcut | Action |
| --- | --- | --- |
| Navigation | `Left` / `Right` (`PageUp` / `PageDown`, `A` / `D`) | Previous / Next image |
| Navigation | `Home` / `End` | First / Last image |
| Zoom | `Ctrl` + `+` / `=` (or `+` / `=`, scroll up) | Zoom in |
| Zoom | `Ctrl` + `-` (or `-`, scroll down) | Zoom out |
| Zoom | `Ctrl` + `0` (or `0`) | Fit window |
| Zoom | `Ctrl` + `1` (or `1`) | 1:1 actual size |
| Zoom | Double-click image | Toggle Fit ↔ 1:1 |
| Rotate | `Ctrl` + `R` (or `R`) | Rotate 90° clockwise |
| Rotate | `Ctrl` + `Shift` + `R` (or `Shift` + `R`) | Rotate 90° counter-clockwise |
| View & Playback | `F11` (or `F`) | Toggle fullscreen |
| View & Playback | `F5` | Toggle slideshow (3s interval) |
| View & Playback | `Esc` | Exit slideshow → fullscreen → info overlay → toast |
| File & Info | `Alt` + `Enter` (or `I`) | Toggle EXIF info overlay |
| File & Info | `Ctrl` + `O` | Open image (loads full folder) |
| File & Info | `Ctrl` + `Shift` + `O` | Open folder |
| File & Info | `Ctrl` + `C` | Copy image to clipboard |
| File & Info | `Ctrl` + `P` | Print current image |
| File & Info | `Delete` | Move to Recycle Bin / Trash |
| Appearance | `G` / `T` / `L` | Toggle filmstrip / checkerboard / dark-light theme |

## Building from Source

### System Prerequisites

- **Windows**: Visual Studio Build Tools 2022 ("Desktop development with C++" + Windows 10/11 SDK)
- **macOS**: `xcode-select --install`
- **Linux (Ubuntu / Debian)**:
  ```bash
  sudo apt install -y build-essential pkg-config clang cmake \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libfontconfig1-dev libfreetype6-dev libvulkan-dev libasound2-dev
  ```

### Build & Run

```bash
rustup update stable
cargo run --release
cargo run --release -- "C:\Pictures\album"

# Optional format decoders
cargo build --release --features "svg,jxl,avif"
```

### Checks & Tests

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

> [!TIP]
> On Windows machines without the optional **Graphics Tools** capability installed, **Debug builds** may log `0x887A002D` (`DXGI_ERROR_SDK_COMPONENT_MISSING`) while probing DirectX debug layers. This is harmless and does not occur in **Release builds**.

## Zero-Build Web Preview

Open [`preview/viewrs-preview.html`](preview/viewrs-preview.html) in any modern browser to preview the dual theme, folder drag-and-drop, shortcuts, and slideshow interaction.

## Documentation

- [Changelog](CHANGELOG.md)
- [Testing & Verification Guide](TESTING.md)
- [Contributing Guide](CONTRIBUTING.md)
- [Security Policy](SECURITY.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Third-Party Notices](THIRD_PARTY_NOTICES.md)

## License

- Original source code is licensed under **`MITNC-1.0` (`LicenseRef-MITNC-1.0`)**. See [`LICENSE`](LICENSE).
- Before public distribution, verify and replace `LICENSE` with the verbatim text from [`the-shop/mitnc`](https://github.com/the-shop/mitnc) while keeping `Copyright (c) 2026 ViewRS Contributors`.
- Upstream dependency licenses and clean-room references are documented in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
