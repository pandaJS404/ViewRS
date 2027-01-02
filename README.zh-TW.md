<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>極簡、跨平台、GPU 加速的桌面圖片檢視器</strong></p>
  <p>基於 Rust 與 <a href="https://github.com/zed-industries/gpui">GPUI</a> 建構 · 億級像素與超長圖直開 · 系統原生 OCR · 相容 Windows 相片快捷鍵</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <strong>繁體中文</strong> ·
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
    <a href="https://github.com/pandaJS404/ViewRS/releases/latest"><strong>快速下載</strong></a> •
    <a href="#介面預覽">介面預覽</a> •
    <a href="#為什麼選擇-viewrs">實測對比</a> •
    <a href="#核心特色">核心特色</a> •
    <a href="#快捷鍵速查">快捷鍵</a> •
    <a href="#從原始碼建置">原始碼建置</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero.webp" alt="ViewRS" width="100%" />
</p>

---

**ViewRS** 是一款專注於「打開即看、輕量克制、流暢順手」的開源圖片檢視器。採用霧面純色 Gemini 極簡雙主題（零玻璃模糊開銷、`1px` 細邊框），將系統標題列與單行工具列融為一體，支援超長圖壓縮分段切片、億級像素串流解碼、高分屏真 `1:1` 銳化、系統原生 OCR 實況文字、標準全螢幕投影片，以及完整日常編輯、轉檔與列印體驗。

## 下載與首次啟動說明

- **Windows（WinGet，現已正式可用）**：
  ```powershell
  winget install pandaJS404.ViewRS
  ```
- 或前往 [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases) 下載對應平台安裝包（Windows `setup.exe` / `.msi` / `.zip`、macOS `.dmg` / `.tar.gz`、Linux `.deb` / `.tar.gz`）。

> [!TIP]
> **首次啟動安全提示（Windows 正式程式碼簽章憑證正由 SignPath Foundation 審核簽發中）**：
> - **Windows（SmartScreen 提示「已保護您的電腦」）**：點選 **「其他資訊」→「仍要執行」**（各版本均附 `.sha256` 校驗檔）。
> - **macOS（提示「已損毀」或「無法驗證開發者」）**：對 `ViewRS.app` 按右鍵 → **「打開」**；若仍被攔截，請在終端機執行一次：
>   ```bash
>   xattr -cr /Applications/ViewRS.app
>   ```

## 介面預覽

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="深色主題" />
      <br /><sub><b>深色主題（預設）</b> — 畫布 <code>#131314</code></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="淺色主題" />
      <br /><sub><b>淺色主題（按 <code>L</code> 切換）</b> — 畫布 <code>#F8F9FA</code></sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/screenshot-filmstrip-exif.webp" alt="縮圖列與 EXIF 資訊浮層" width="100%" />
  <br /><sub><b>縮圖列（<code>G</code>）+ 圖片資訊浮層（<code>I</code> / <code>Alt+Enter</code>）</b></sub>
</p>

<p align="center">
  <img src="docs/images/screenshot-print-preview.webp" alt="內建現代列印預覽與批次列印" width="100%" />
  <br /><sub><b>列印預覽與批次列印（<code>Ctrl/Cmd+P</code>）</b></sub>
</p>

## 為什麼選擇 ViewRS

<p align="center">
  <img src="docs/promo/compare.webp" alt="ViewRS 與 Windows 11 相片實測效能對比" width="640" />
</p>

| 實測指標（數值越低越好） | ViewRS `v0.2.26` | Windows 11 相片 | 優勢 |
| --- | --- | --- | --- |
| **體積（下載 / 安裝後）** | **~7 MB** 安裝檔（`v0.2.37` Win `7.28 MB` / macOS `8.53 MB`）· **20.94 MB** 單檔（含 SVG/JXL/OCR/AVIF） | 881.2 MB | **小 42.1×**（-97.6%） |
| **視窗就緒耗時（5 輪中位數）** | **124 ms**（124–125 ms） | 348 ms（333–348 ms） | **快 2.8×**（-64.4%） |
| **專用記憶體 `PrivateWS`（標準 JPEG）** | **30.3 MB**（1 程序） | 142.0 MB（2 程序） | **省 4.7×**（-78.7%） |
| **專用記憶體 `PrivateWS`（4K PNG 目錄）** | **50.6 MB**（1 程序） | 184.7 MB（2 程序） | **省 3.7×**（-72.6%） |
| **專用記憶體 `PrivateWS`（16 張 3844×2164 JPG）** | **59.8 MB**（1 程序，2048px 顯示代理） | 186.6 MB（2 程序） | **省 3.1×**（-68.0%） |

### 功能對比：ViewRS vs Windows 11 相片

| 功能維度 | ViewRS | Windows 11 相片 |
| --- | --- | --- |
| **常見點陣格式**（JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA） | ✅ 原生內建 | ✅ |
| **SVG / SVGZ 與 JPEG XL（副檔名 `.jxl`）** | ✅ 預設內建 | ⚠️ 需擴充或不支援 |
| **AVIF（免版稅標準）** | ✅ 系統原生零相依（Win 免費 AV1 擴充 / macOS 13+） | ⚠️ 需系統擴充 |
| **相機 RAW 內嵌預覽**（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2 等） | ✅ 提取最大內嵌 JPEG 秒開（多為全尺寸） | ⚠️ 需擴充 |
| **HEIC / HEIF / LIVP / 影片播放** | ❌ 暫未支援（HEIC/HEIF 底層 HEVC/H.265 含商業專利授權限制；已內建免版稅 AVIF/JXL） | ✅（部分需付費擴充） |
| **內嵌 ICC 色彩管理（Display P3 / Adobe RGB → sRGB）** | ✅ 純 Rust ICC v2/v4 自動轉換 | ✅ |
| **超長條漫 / 網頁長截圖（最高 `262,144px`）** | ✅ 壓縮分段切片 + 離屏顯存即時回收 | ⚠️ 僅基礎縮放 |
| **億級像素 / 超大未壓縮 TIFF（如 1.9 GB 長卷）** | ✅ 串流跳列下採樣 + JPEG DCT 縮解，防 OOM | ⚠️ 易卡頓或開啟失敗 |
| **高分屏真 1:1 與放大銳化（Windows HiDPI / Retina）** | ✅ 物理像素點對點 + SIMD `CatmullRom` 視口銳化 | ⚠️ 基礎縮放 |
| **系統原生 OCR 實況文字（`O`）** | ✅ 原位劃選 / 詞行選取 / 複製（零外部模型） | ✅（僅 Windows） |
| **Windows 檔案總管縮圖補全（可選 DLL）** | ✅ JXL/SVGZ/TGA/PNM/QOI/ICO/超大 TIFF（不覆蓋第三方） | ❌ |
| **動圖播放控制（GIF / WebP / APNG）** | ✅ `Space` 暫停/繼續 + 影格進度 | ⚠️ 僅基礎播放 |
| **標準沉浸式投影片（`F6`）** | ✅ 全螢幕純黑 + `Space` 暫停 + 極簡控制膠囊 | ✅ |
| **EXIF / GPS 地圖連結 / AI 生成參數解析與複製** | ✅（SD / ComfyUI / NovelAI / MJ 等） | ❌ |
| **輕量編輯（裁切 / 翻轉 / 旋轉 / 調色 / 灰階 / 反色）** | ✅（`Ctrl+E`，可選存副本或覆蓋原圖） | ✅ |
| **批次格式轉換與縮放（8 種格式）** | ✅（`Ctrl+S`） | ❌ 僅單張另存 |
| **列印預覽 & 單作業多頁批次列印** | ✅（`Ctrl+P`） | ✅ |
| **設為桌面 / 鎖定畫面桌布** | ✅（Windows 桌面+鎖定畫面 / macOS & Linux 桌面，非原生格式自動轉檔） | ✅ |
| **跨平台（Windows / macOS / Linux）** | ✅ | ❌ 僅 Windows |
| **零廣告、零雲端綁定、啟動零網路連線** | ✅ | ❌ |

## 核心特色

- **顯示模式與無邊框貼圖（`3`）**：在「設定 → 瀏覽與播放 → 顯示模式」選擇 **記住選擇（預設）** / **適應視窗** / **1:1** / **無邊框貼圖**；無邊框貼圖支援滑鼠移入頂部浮現精簡懸浮列（含檔名）、滾輪等比縮放視窗、`Ctrl+Shift+滾輪` 調透明度、精簡右鍵選單與預設置頂開關。

- **開啟即掃描整個資料夾 & 高分屏真 1:1 / 超長圖分段切片**：自然序排列（`img2.png < img10.png`），採用 `fast_image_resize` SIMD 縮放、非同步不阻塞解碼、`3 張 / 32 MiB` LRU 快取與方向預載（±1 張）；Windows 125%/150%/200% 與 macOS Retina 屏下 `1:1` 嚴格對齊物理螢幕像素，放大 `> 105%` 靜止時啟用後台 SIMD `CatmullRom` 視口銳化；單邊最高支援 `262,144px` 超長條漫/長截圖壓縮分段切片與離屏顯存即時回收。
- **標準沉浸式投影片（`F6`）與重新整理（`F5`）**：按 `F6` 進入全螢幕純黑沉浸放映（預設自動全螢幕並隱藏工具列與縮圖列，可於「設定 → 瀏覽與播放 → 投影片」調整間隔 `1–10s` 與全螢幕開關）；滑鼠移動於底部浮現極簡控制膠囊，支援 `Space` 暫停/繼續、`← / →` 手動切圖重置計時、`Esc` / `F6` 一鍵退出並自動恢復原視窗狀態。按 `F5` / `Ctrl/Cmd+R` 或右鍵「重新整理」可重載目前圖片並重掃目錄（切回視窗亦會自動偵測外部變更）。
- **跨平台系統原生 OCR 實況文字（`O`）**：零外部模型（Windows WinRT `OcrEngine` / macOS Apple Vision / Linux `tesseract`），按 `O`、點擊底部右下角掃描圖示或右鍵即可原位自由劃選字詞、雙擊選詞、三擊選行、`Ctrl/Cmd+A` 全選與 `Ctrl/Cmd+C` 複製。
- **左右分欄 Cell Group 設定中心（`Ctrl/Cmd+,`）**：整合「外觀與顯示」「瀏覽與播放」「預設應用程式」「快速鍵」「關於與更新」五大分區，支援 **简体中文 / 繁體中文 / English / 日本語 / Русский** 5 語言即時切換、**介面文字大小（小 / 中 / 大）**、**圖片排序方式**（名稱自然序 / 修改日期 / 建立日期 / 大小 / 副檔名）、**工具列自動隱藏與喚醒方式**、**啟動視窗**、**自由拖曳圖片**、**按 `Esc` 退出應用程式** 與 **滑鼠中鍵**；所有偏好自動儲存至本機 `settings.ini`（綠色攜帶版於程式目錄放 `portable` 檔案或 `data/settings.ini` 即可啟用攜帶模式，唯讀時自動回退系統目錄）。「預設應用程式」提供逐項圖示 + 開關設定、**24 小時磁碟快取**，以及 Windows 免管理員權限一鍵開關 **檔案總管縮圖擴充（`viewrs_thumb.dll`）**（直接預覽 `.jxl` / `.svgz` / `.tga` / `.pnm` / `.qoi` / `.ico` 與超大 TIFF）。
- **精簡右鍵選單、設為桌布與系統原生「開啟方式」（`Alt+E` / `⌥E`）**：右鍵頂部整合 4 個快捷圖示按鈕（複製、左轉 90°、右轉 90°、適應 / 1:1 切換），下方提供水平/垂直翻轉、無邊框貼圖、全螢幕、資訊、OCR、編輯、開啟方式（呼叫系統原生程式清單）、**設為桌布**（Windows 桌面+鎖定畫面 / macOS & Linux 桌面）、轉檔、列印、在檔案總管/Finder 中顯示、重新命名、移至資源回收筒與設定。
- **仿 macOS 彈性縮圖列**：可自訂顯示數量（`5 / 7 / 9 / 11 / 15` 張），採用無邊框懸浮軌道與臨界阻尼彈簧滑動動畫，快翻時以 0ms 縮圖佔位。
- **雙擊檔名重新命名 & 刪除二次確認**：雙擊左上角檔名即可重新命名（支援中文輸入法、鎖定原副檔名）；按 `Delete` 或回收筒按鈕會先跳出二次確認視窗。
- **輕量裁切編輯（`Ctrl+E`）& 批次轉檔（`Ctrl+S`）**：支援視覺化拖曳裁切、一鍵「複製」與直接「儲存」至目前路徑，可在設定中決定是否覆蓋原圖。
- **EXIF / GPS / AI 中繼資料（`I`）& 批次列印（`Ctrl+P`）**：按需延遲載入；自動/手動檢查更新優先直連 GitHub Releases，不可達時自動回退至 Cloudflare 邊緣快取源（`dl.942159879.xyz`），內建即時下載進度條、SHA-256 驗證、Windows 靜默升級與升級後更新說明。

> [!TIP]
> 介面已內建 **简体中文 / 繁體中文 / English / 日本語 / Русский** 5 語言即時切換，預設自動跟隨系統語言，亦可於「設定 → 外觀與顯示 → 語言」手動切換。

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

## 從原始碼建置

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
cargo run --release # SVG / JXL 內建，AVIF 預設走系統原生解碼
```

完整系統相依套件說明請參考 [README.md](README.md) 或 [README.en.md](README.en.md)。

## Star History

<p align="center">
  <a href="https://www.star-history.com/#pandaJS404/ViewRS&Date">
    <img src="docs/images/star-history.png" alt="ViewRS Star History" width="640" />
  </a>
</p>

## 相關文件與授權

- [更新日誌](CHANGELOG.md) · [測試指南](TESTING.md) · [貢獻指南](CONTRIBUTING.md) · [安全政策](SECURITY.md) · [行為準則](CODE_OF_CONDUCT.md) · [第三方聲明](THIRD_PARTY_NOTICES.md)
- 如果 ViewRS 對你有幫助，歡迎在 [愛發電（Afdian）](https://afdian.com/a/viewRS) 支持持續維護。
- 原創原始碼採用 **MIT License**，詳見 [`LICENSE`](LICENSE)。

## 程式碼簽章政策（Code Signing Policy）

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **建置與核准角色**：僅專案維護者（`pandaJS404`）有權觸發建置與核准簽章要求；所有 Windows 發行檔案皆由 GitHub Actions 直接從本公開儲存庫原始碼建置。
- **隱私權聲明**：ViewRS 完全於本機離線運作，不會將任何使用者圖片或個人資料傳送給第三方。僅在檢查更新時連線至 GitHub Releases / 備援更新鏡像。
