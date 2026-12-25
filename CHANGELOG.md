# Changelog / 更新日志

All notable changes to ViewRS are documented in this file.

## [v0.2.31] - 2026-12-26

### Performance
- **SIMD-accelerated decoding & proxy resizing (`src/decoder.rs`, `Cargo.toml`)**:
  - Replaced single-threaded scalar `image::imageops::resize` with `fast_image_resize` (AVX2 / SSE4.1 / NEON SIMD) for both `2048px` display proxies and `160px` filmstrip thumbnails.
  - Applied EXIF orientation **after** downscaling instead of on full-resolution originals, cutting rotation work by ~9× on high-MP photos.
  - Parsed EXIF orientation directly from in-memory bytes (eliminating the second disk open/read) and added a direct `RGB8 → BGRA8` zero-premultiply fast path for opaque photos.
- **Async non-blocking browsing & zero-delay dual-thread preloading (`src/cache.rs`, `src/app.rs`)**:
  - Cache-hit image switches stay instant (`< 0.1ms`), while cache-miss switches decode asynchronously on background threads with generation-based stale cancellation so rapid key/wheel flipping never freezes the UI.
  - Removed the `500ms` preload delay and upgraded `Preloader` to 2 parallel worker threads with directional priority (`+1, +2, -1, -2` forward / `-1, -2, +1, +2` backward), in-flight deduplication, and `5 entries / 64 MiB` LRU cache.

### Improved
- **In-app update progress bar & What's New dialog (`src/updater.rs`, `src/app.rs`)**:
  - Added live inline download progress bar (`MB / total MB` + `%` + verification stage) inside the Update dialog.
  - Automatically fetches matching `CHANGELOG.md` notes when GitHub API is rate-limited, and shows a one-time「已更新至 vX.Y.Z」changelog dialog after upgrading and relaunching.
- **Cleaner minimalist UI copy (`src/app.rs`)**:
  - Removed redundant secondary labels and explanatory subtitles across the empty state, Settings tabs, Default Apps list, and Update/What's New dialogs.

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
