<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="88" height="88" />
  <h1>ViewRS</h1>
  <p><strong>極簡、跨平台、GPU 加速的桌面圖片檢視器</strong></p>
  <p>基於 Rust 與 <a href="https://github.com/zed-industries/gpui">GPUI</a> 建構 · 億級像素與超長圖直開 · 系統原生 OCR · 相容 Windows 相片快捷鍵</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <strong>繁體中文</strong> ·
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
    <a href="#下載與快速上手"><strong>快速安裝</strong></a> ·
    <a href="#介面預覽">介面預覽</a> ·
    <a href="#為什麼選擇-viewrs">實測對比</a> ·
    <a href="#核心特色">核心特色</a> ·
    <a href="#快捷鍵速查">快捷鍵</a> ·
    <a href="#從原始碼建置">原始碼建置</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero.webp" alt="ViewRS" width="100%" />
</p>

> **ViewRS** 專注於「打開即看、輕量克制、流暢順手」——採用霧面純色 Gemini 極簡雙主題（零玻璃模糊開銷、`1px` 細邊框），零廣告、零雲端綁定、啟動零網路連線；支援超長條漫/億級像素直開、純 Rust ICC 色彩管理、系統原生 OCR、無邊框貼圖、EXIF/AI 中繼資料、輕量編輯、批次轉檔與多頁列印。

---

## 下載與快速上手

**Windows 一鍵安裝（WinGet，現已正式可用）**：

```powershell
winget install pandaJS404.ViewRS
```

或前往 [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases/latest) 下載對應平台安裝包 / 綠色攜帶版：

<table>
  <thead>
    <tr>
      <th align="left" width="220">平台</th>
      <th align="left" width="420">推薦安裝包</th>
      <th align="left" width="280">綠色攜帶版</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows (x64)</strong></td>
      <td><code>ViewRS-v*-windows-x64-setup.exe</code>（免管理員）<br /><code>ViewRS-v*-windows-x64.msi</code></td>
      <td><code>ViewRS-v*-windows-x64.zip</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Apple Silicon)</strong></td>
      <td><code>ViewRS-v*-macos-arm64.dmg</code></td>
      <td><code>ViewRS-v*-macos-arm64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Intel)</strong></td>
      <td><code>ViewRS-v*-macos-x64.dmg</code></td>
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
> **首次啟動安全提示（Windows 正式程式碼簽章憑證正由 SignPath Foundation 審核簽發中）**：
> - **Windows（SmartScreen）**：點選 **「其他資訊」→「仍要執行」**（各版本均附 `.sha256` 校驗檔）。
> - **macOS（Gatekeeper）**：右鍵 `ViewRS.app` → **「打開」**，或於終端機執行 `xattr -cr /Applications/ViewRS.app`。
> - **攜帶模式**：解壓 `.zip` 後於程式目錄放 `portable` 空檔或 `data/settings.ini`，設定即存於 `<exe_dir>/data/`（唯讀時自動回退系統目錄）。

---

## 介面預覽

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="深色主題" />
      <br /><sub><b>深色主題（預設）</b> — 畫布 <code>#131314</code></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="淺色主題" />
      <br /><sub><b>淺色主題（<kbd>L</kbd> 切換）</b> — 畫布 <code>#F8F9FA</code></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-filmstrip-exif.webp" alt="縮圖列與 EXIF 資訊浮層" />
      <br /><sub><b>縮圖列（<kbd>G</kbd>）+ EXIF / GPS / AI 浮層（<kbd>I</kbd>）</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-print-preview.webp" alt="列印預覽與批次列印" />
      <br /><sub><b>列印預覽與單作業多頁批次列印（<kbd>Ctrl</kbd>+<kbd>P</kbd>）</b></sub>
    </td>
  </tr>
</table>

---

## 為什麼選擇 ViewRS

<p align="center">
  <img src="docs/promo/compare.webp" alt="ViewRS 與 Windows 11 相片實測效能對比" width="640" />
</p>

<table>
  <thead>
    <tr>
      <th align="left" width="300">實測指標（越低越好）</th>
      <th align="left" width="280">ViewRS</th>
      <th align="left" width="180">Windows 11 相片</th>
      <th align="left" width="160">優勢</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>安裝檔 / 單檔體積</strong></td>
      <td><strong>~7 MB</strong> 安裝檔 · <strong>20.94 MB</strong> 單檔</td>
      <td>881.2 MB</td>
      <td><strong>小 42.1×</strong></td>
    </tr>
    <tr>
      <td><strong>視窗就緒耗時（中位數）</strong></td>
      <td><strong>124 ms</strong>（124–125 ms）</td>
      <td>348 ms</td>
      <td><strong>快 2.8×</strong></td>
    </tr>
    <tr>
      <td><strong>專用記憶體（標準 JPEG）</strong></td>
      <td><strong>30.3 MB</strong>（1 程序）</td>
      <td>142.0 MB（2 程序）</td>
      <td><strong>省 4.7×</strong></td>
    </tr>
    <tr>
      <td><strong>專用記憶體（4K PNG 目錄）</strong></td>
      <td><strong>50.6 MB</strong>（1 程序）</td>
      <td>184.7 MB（2 程序）</td>
      <td><strong>省 3.7×</strong></td>
    </tr>
  </tbody>
</table>

> **格式支援**：原生內建 **43 種圖片副檔名**（JPG/PNG/WebP/GIF/APNG/BMP/TIFF/ICO/QOI/PNM/TGA/SVG/SVGZ/JXL、系統原生免版稅 AVIF 與 24 種相機 RAW 內嵌預覽）。HEIC/HEIF 因底層 HEVC/H.265 含商業專利授權限制未內建。

---

## 核心特色

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>⚡ 秒開、低記憶體與精準回收</strong><br />
      <sub>原生 Rust + GPUI GPU 渲染，SIMD <code>2048px</code> 顯示代理 + <code>3 張 / 32 MiB</code> 旋轉感知 LRU 與滑動視窗縮圖，連翻數百張 4K 圖依然輕快。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🖼️ 超長圖、億級像素與真 1:1 銳化</strong><br />
      <sub>單邊最高 <code>262,144px</code> 壓縮分段切片、1.9 GB 未壓縮 TIFF 串流直讀、HiDPI / Retina 物理像素 <code>1:1</code> 與 SIMD <code>CatmullRom</code> 放大銳化。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>📌 無邊框貼圖與沉浸投影片</strong><br />
      <sub>按 <kbd>3</kbd> 進入無邊框貼圖（頂部懸浮欄、滾輪縮放視窗、<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>滾輪</kbd> 調透明度、預設置頂開關）；按 <kbd>F6</kbd> 進入純黑全螢幕投影片。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🔍 系統原生 OCR 實況文字</strong><br />
      <sub>零外掛模型（Windows WinRT / macOS Vision / Linux Tesseract），按 <kbd>O</kbd> 原位劃選字詞、雙擊選詞、三擊選行與一鍵複製。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🎨 純 Rust ICC 色彩與多幀動圖</strong><br />
      <sub>內建 ICC v2/v4 RGB 轉換器（Display P3 / Adobe RGB 自動轉 sRGB）；完整支援 GIF / WebP / APNG 動圖播放與 <kbd>Space</kbd> 暫停控制。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>📷 EXIF · GPS 地圖 · AI 生成參數</strong><br />
      <sub>按 <kbd>I</kbd> 懶載入拍攝資訊、一鍵開啟 OpenStreetMap，並自動解析 SD / ComfyUI / NovelAI / Midjourney / C2PA / AIGC 提示詞。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>✂️ 輕量編輯、批次轉檔與多頁列印</strong><br />
      <sub>視覺化 8 向拖曳裁切、翻轉、調色（預設存副本無損原圖）；8 格式批次轉檔防覆蓋；所見即所得列印預覽與單作業多頁輸出。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🌍 5 語言、設為桌布與靜默升級</strong><br />
      <sub>內建简中 / 繁中 / English / 日本語 / Русский 即時切換、介面字體大小、右鍵設為桌面/鎖定畫面桌布、免管理員檔案關聯與 SHA-256 校驗更新。</sub>
    </td>
  </tr>
</table>

---

## 快捷鍵速查

在 macOS 上 <kbd>Ctrl</kbd> 自動對應為 <kbd>Cmd</kbd>。

<table>
  <thead>
    <tr>
      <th align="left" width="420">快捷鍵 / 滑鼠手勢</th>
      <th align="left" width="500">功能</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><kbd>←</kbd> <kbd>→</kbd> · <kbd>PageUp</kbd> <kbd>PageDown</kbd> · <kbd>A</kbd> <kbd>D</kbd> · <kbd>Ctrl</kbd>+<kbd>滾輪</kbd> · 滑鼠側鍵</td>
      <td>上一張 / 下一張（放大後 <kbd>↑</kbd> <kbd>↓</kbd> 平滑平移）</td>
    </tr>
    <tr>
      <td><kbd>+</kbd> / <kbd>-</kbd> · <kbd>1</kbd> / <kbd>2</kbd> / <kbd>3</kbd> · 滾輪 · 雙擊圖片</td>
      <td>放大 / 縮小 / 適應視窗 / <code>1:1</code> / 無邊框貼圖</td>
    </tr>
    <tr>
      <td><kbd>R</kbd> / <kbd>Shift</kbd>+<kbd>R</kbd> · <kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>Shift</kbd>+<kbd>V</kbd></td>
      <td>順/逆時針旋轉 <code>90°</code> · 水平與垂直翻轉</td>
    </tr>
    <tr>
      <td><kbd>F11</kbd> / <kbd>F</kbd> · <kbd>F5</kbd> · <kbd>F6</kbd> · <kbd>Space</kbd> · <kbd>Esc</kbd></td>
      <td>全螢幕 · 重新整理 · 投影片 · 暫停/繼續投影片或動圖 · 逐層退出（設定可開啟退出程式）</td>
    </tr>
    <tr>
      <td><kbd>O</kbd> · <kbd>Ctrl</kbd>+<kbd>A</kbd></td>
      <td>系統原生 OCR 實況文字 · 實況文字全選</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>O</kbd> / <kbd>Shift</kbd>+<kbd>O</kbd> / <kbd>W</kbd> / <kbd>C</kbd> / <kbd>E</kbd> / <kbd>S</kbd> / <kbd>P</kbd> / <kbd>T</kbd> / <kbd>,</kbd></td>
      <td>開啟 / 資料夾 / 關閉圖片 / 複製 / 編輯 / 轉檔 / 列印 / 置頂 / 設定</td>
    </tr>
    <tr>
      <td><kbd>Alt</kbd>+<kbd>E</kbd> · <kbd>F2</kbd> / 雙擊檔名 · <kbd>Delete</kbd></td>
      <td>開啟方式 · 重新命名 · 移至回收筒（支援 <kbd>Enter</kbd> 確認）</td>
    </tr>
    <tr>
      <td><kbd>I</kbd>（<kbd>Ctrl</kbd>+<kbd>I</kbd> / <kbd>Alt</kbd>+<kbd>Enter</kbd>）· <kbd>G</kbd> · <kbd>H</kbd> · <kbd>T</kbd> · <kbd>L</kbd></td>
      <td>圖片資訊 · 縮圖列 · 工具列 · 棋盤格 · 深淺雙主題</td>
    </tr>
  </tbody>
</table>

---

## 從原始碼建置

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
```

完整系統相依套件說明請參考 [README.md](README.md) 或 [README.en.md](README.en.md)。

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

## 程式碼簽章政策（Code Signing Policy）

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **建置與核准角色**：僅專案維護者（`pandaJS404`）有權觸發建置與核准簽章要求；所有 Windows 發行檔案皆由 GitHub Actions 直接從本公開儲存庫原始碼建置。
- **隱私權聲明**：ViewRS 完全於本機離線運作，不會將任何使用者圖片或個人資料傳送給第三方；僅在檢查更新時連線至 GitHub Releases / 備援更新鏡像。

---

<div align="center">
  <p>
    <a href="CHANGELOG.md">更新日誌</a> ·
    <a href="TESTING.md">測試指南</a> ·
    <a href="CONTRIBUTING.md">貢獻指南</a> ·
    <a href="SECURITY.md">安全政策</a> ·
    <a href="THIRD_PARTY_NOTICES.md">第三方聲明</a> ·
    <a href="LICENSE">MIT License</a>
  </p>
  <p>
    歡迎於 <a href="https://github.com/pandaJS404/ViewRS/issues">Issues</a> 回報問題，或在 <a href="https://afdian.com/a/viewRS">愛發電（Afdian）</a> 支持持續維護
  </p>
</div>
