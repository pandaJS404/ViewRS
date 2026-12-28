<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>極簡、跨平台、GPU 加速的桌面圖片檢視器</strong></p>
  <p>基於 Rust 與 <a href="https://github.com/zed-industries/gpui">GPUI</a> 建構 · 零 <code>unsafe</code> · 單檔內嵌資源 · 相容 Windows 相片標準快捷鍵</p>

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
    <img src="https://img.shields.io/badge/unsafe-0-2E7D32" alt="Zero Unsafe" />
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
  <img src="docs/promo/hero.png" alt="ViewRS" width="100%" />
</p>

---

**ViewRS** 是一款專注於「打開即看、輕量克制、流暢順手」的開源圖片檢視器。採用霧面純色 Gemini 極簡雙主題（零玻璃模糊開銷、`1px` 細邊框），將系統標題列與 `52px` 單行工具列融為一體，提供高效能 GPU 渲染與完整日常看圖、編輯、轉檔與列印體驗。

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
  <img src="docs/images/benchmark-vs-photos.webp" alt="ViewRS v0.2.26 與 Windows 11 相片實測效能對比" width="100%" />
</p>

| 實測指標（數值越低越好） | ViewRS `v0.2.26` | Windows 11 相片 | 優勢 |
| --- | --- | --- | --- |
| **安裝體積** | **16.51 MB**（單檔，含 SVG/JXL） | 881.2 MB | **小 53.4×**（-98.1%） |
| **視窗就緒耗時（5 輪中位數）** | **124 ms**（124–125 ms） | 348 ms（333–348 ms） | **快 2.8×**（-64.4%） |
| **專用記憶體 `PrivateWS`（標準 JPEG）** | **30.3 MB**（1 程序） | 142.0 MB（2 程序） | **省 4.7×**（-78.7%） |
| **專用記憶體 `PrivateWS`（4K PNG 目錄）** | **50.6 MB**（1 程序） | 184.7 MB（2 程序） | **省 3.7×**（-72.6%） |
| **專用記憶體 `PrivateWS`（16 張 3844×2164 JPG）** | **59.8 MB**（1 程序，2048px 顯示代理） | 186.6 MB（2 程序） | **省 3.1×**（-68.0%） |

### 功能對比：ViewRS vs Windows 11 相片

| 功能維度 | ViewRS | Windows 11 相片 |
| --- | --- | --- |
| **常見點陣格式**（JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA） | ✅ 原生內建 | ✅ |
| **SVG / SVGZ 與 JPEG XL（`.jxl`）** | ✅ 預設內建 | ⚠️ 需擴充或不支援 |
| **AVIF** | ⚠️ 可選編譯（`--features avif`） | ⚠️ 需系統擴充 |
| **HEIC / HEIF（靜態圖）** | ⚠️ 可選編譯（`--features heic`） | ⚠️ 需系統擴充 |
| **LIVP / RAW / 影片播放** | ❌ 暫未支援 | ✅（部分需擴充） |
| **動圖播放控制（GIF / WebP）** | ✅ `Space` 暫停/繼續 + 影格進度 | ⚠️ 僅基礎播放 |
| **EXIF / GPS 地圖連結 / AI 生成參數解析與複製** | ✅（SD / ComfyUI / NovelAI / MJ 等） | ❌ |
| **輕量編輯（裁切 / 翻轉 / 旋轉 / 調色 / 灰階 / 反色）** | ✅（`Ctrl+E`，可選存副本或覆蓋原圖） | ✅ |
| **批次格式轉換與縮放（8 種格式）** | ✅（`Ctrl+S`） | ❌ 僅單張另存 |
| **列印預覽 & 單作業多頁批次列印** | ✅（`Ctrl+P`） | ✅ |
| **跨平台（Windows / macOS / Linux）** | ✅ | ❌ 僅 Windows |
| **零廣告、零雲端綁定、啟動零網路連線** | ✅ | ❌ |

## 核心特色

- **開啟即掃描整個資料夾 & 超高速 SIMD 解碼**：自然序排列（`img2.png < img10.png`），採用 `fast_image_resize` SIMD 縮放、非同步不阻塞解碼與零延遲雙執行緒方向預載（±2 張，`5 張 / 64 MiB` LRU 快取）；縮圖列自動置中跟隨，支援 `Ctrl/Cmd + 滾輪` 切圖與 VSync 滿幀雙層過渡動畫（`淡入` / `滑動` / `縮放` / `無`）。
- **左右分欄 Cell Group 設定中心（`Ctrl/Cmd+,`）**：整合「外觀與顯示」「瀏覽與播放」「預設應用程式」「快速鍵」「關於與更新」五大分區，支援 **简体中文 / 繁體中文 / English / 日本語** 4 語言即時切換（跟隨系統自動偵測）、**圖片排序方式**（單欄下拉選單 + `↑ / ↓` 切換，支援名稱自然序 / 修改日期 / 建立日期 / 大小 / 副檔名，切換即時原地重排）、**啟動視窗**（記住上次 / 預設 / 最大化 / 全螢幕）、**自由拖曳圖片** 與 **滑鼠中鍵**（無 / 1:1 切換 / 關閉視窗）；所有偏好自動儲存至本機 `settings.ini`。「預設應用程式」提供逐項圖示 + 開關設定與 **24 小時磁碟快取**。
- **精簡右鍵選單與系統原生「開啟方式」（`Alt+E` / `⌥E`）**：右鍵頂部整合 4 個快捷圖示按鈕（複製、左轉 90°、右轉 90°、適應 / 1:1 切換），下方提供無邊框貼圖、全螢幕、資訊、編輯、開啟方式（呼叫系統原生程式清單）、轉檔、列印、在檔案總管/Finder 中顯示、重新命名、移至資源回收筒與設定。
- **仿 macOS 彈性縮圖列**：可自訂顯示數量（`5 / 7 / 9 / 11 / 15` 張），採用無邊框懸浮軌道與臨界阻尼彈簧滑動動畫，快翻時以 0ms 縮圖佔位。
- **雙擊檔名重新命名 & 刪除二次確認**：雙擊左上角檔名即可重新命名（支援中文輸入法、鎖定原副檔名）；按 `Delete` 或回收筒按鈕會先跳出二次確認視窗。
- **輕量裁切編輯（`Ctrl+E`）& 批次轉檔（`Ctrl+S`）**：支援視覺化拖曳裁切、一鍵「複製」與直接「儲存」至目前路徑，可在設定中決定是否覆蓋原圖。
- **EXIF / GPS / AI 中繼資料（`I`）& 批次列印（`Ctrl+P`）**：按需延遲載入；自動/手動檢查更新優先透過 Cloudflare 邊緣快取源（`dl.942159879.xyz`）並自動回退 GitHub Releases，內建即時下載進度條、SHA-256 驗證、Windows 靜默升級與升級後更新說明。

> [!TIP]
> 介面已內建 **简体中文 / 繁體中文 / English / 日本語** 4 語言即時切換，預設自動跟隨系統語言，亦可於「設定 → 外觀與顯示 → 語言」手動切換。

## 下載與首次啟動說明

前往 [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases) 下載對應平台安裝包（Windows `setup.exe` / `.msi` / `.zip`、macOS `.dmg` / `.tar.gz`、Linux `.deb` / `.tar.gz`）。

> [!TIP]
> **首次啟動安全提示（開源專案暫未購買商業程式碼簽章憑證）**：
> - **Windows（SmartScreen 提示「已保護您的電腦」）**：點選 **「其他資訊」→「仍要執行」**（各版本均附 `.sha256` 校驗檔）。
> - **macOS（提示「已損毀」或「無法驗證開發者」）**：對 `ViewRS.app` 按右鍵 → **「打開」**；若仍被攔截，請在終端機執行一次：
>   ```bash
>   xattr -cr /Applications/ViewRS.app
>   ```

## 快捷鍵速查

在 macOS 上 `Ctrl` 自動對應為 `Cmd`。

| 分類 | 快捷鍵 | 功能 |
| --- | --- | --- |
| **翻圖** | `Left` / `Right`、`PageUp` / `PageDown`、`A` / `D`、`Ctrl+滾輪` | 上一張 / 下一張 |
| **縮放** | `Ctrl` + `+` / `-` / `1` / `2` / `3`、滾輪、雙擊圖片 | 放大 / 縮小 / 適應視窗 / 1:1 / 無邊框貼圖 |
| **旋轉** | `R` / `Ctrl+R`、`Shift+R` / `Ctrl+Shift+R` | 順時針 / 逆時針旋轉 90° |
| **檢視** | `F11` / `F`、`F5`、`Space`、`Esc` | 全螢幕 / 投影片 / 動圖播放 / 關閉浮層或退出目前模式（不退出程式） |
| **檔案** | `Ctrl+O`、`Ctrl+Shift+O`、`Ctrl+C`、`Ctrl+E`、`Alt+E`、`Ctrl+S`、`Ctrl+P`、`Ctrl+,`、`F2`、`Delete` | 開啟 / 資料夾 / 複製 / 編輯 / 開啟方式 / 轉檔 / 列印 / 設定 / 重新命名 / 回收筒 |
| **滑鼠** | 右鍵畫布 / 中鍵畫布（可設定） | 精簡右鍵選單 / 中鍵快捷操作（預設無） |
| **外觀** | `I`（`Alt+Enter`）、`G`、`T`、`L`、雙擊左上角檔名 | 圖片資訊 / 縮圖列 / 棋盤格 / 主題 / 重新命名 |

## 從原始碼建置

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
cargo build --release --features avif
cargo build --release --features heic
```

完整系統相依套件說明請參考 [README.md](README.md) 或 [README.en.md](README.en.md)。

## 相關文件與授權

- [更新日誌](CHANGELOG.md) · [測試指南](TESTING.md) · [貢獻指南](CONTRIBUTING.md) · [安全政策](SECURITY.md) · [行為準則](CODE_OF_CONDUCT.md) · [第三方聲明](THIRD_PARTY_NOTICES.md)
- 如果 ViewRS 對你有幫助，歡迎在 [愛發電（Afdian）](https://afdian.com/a/viewRS) 支持持續維護。
- 原創原始碼採用 **MIT License**，詳見 [`LICENSE`](LICENSE)。
