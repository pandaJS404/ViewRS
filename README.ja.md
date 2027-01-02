<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>高速・ミニマル・GPU アクセラレーション対応のクロスプラットフォーム画像ビューアー</strong></p>
  <p>Rust &amp; <a href="https://github.com/zed-industries/gpui">GPUI</a> 製 · 超長画像・億画素級対応 · OS ネイティブ OCR · Windows フォト互換</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <a href="README.en.md">English</a> ·
    <strong>日本語</strong>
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
</div>

<p align="center">
  <img src="docs/promo/hero-en.webp" alt="ViewRS" width="100%" />
</p>

---

**ViewRS** は、フラットで落ち着いたマット調のデュアルテーマ（ブラー負荷なし、`1px` ボーダー）と一体型タイトルバーを備えた軽量・省メモリな画像ビューアーです。超長縦画像の圧縮分割タイリング、億画素級／大容量 TIFF のストリーミングデコード、HiDPI 真 `1:1` 描画・拡大シャープ化、OS ネイティブ OCR テキスト認識、没入型フルスクリーンスライドショーに対応しています。

## ダウンロードとクイックスタート

- **Windows（WinGet、利用可能）**：
  ```powershell
  winget install pandaJS404.ViewRS
  ```

1. または [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases) からインストーラーまたはアーカイブをダウンロード：
   - **Windows (x64)**：`ViewRS-v*-windows-x64-setup.exe` / `ViewRS-v*-windows-x64.msi` / `ViewRS-v*-windows-x64.zip`（ポータブル版）
   - **macOS (Apple Silicon / Intel)**：`ViewRS-v*-macos-arm64.dmg` / `ViewRS-v*-macos-x64.dmg`（`ViewRS.app` を Applications にドラッグ） / `.tar.gz`
   - **Linux (x64)**：`ViewRS-v*-linux-x64.deb` / `.tar.gz`
2. インストールまたは展開して `viewrs` を起動します。

> [!TIP]
> **初回起動時のセキュリティ警告について（Windows 向け正規コード署名証明書は SignPath Foundation にて審査・発行待ちです）**：
> - **Windows（SmartScreen「Windows によって PC が保護されました」）**：**「詳細情報」→「実行」**をクリックしてください（全リリースに `.sha256` チェックサムを同梱しています）。
> - **macOS（Gatekeeper「壊れている」/「開発元を検証できない」）**：`ViewRS.app` を右クリック → **「開く」**。それでも起動できない場合はターミナルで一度実行してください：
>   ```bash
>   xattr -cr /Applications/ViewRS.app
>   ```

## スクリーンショット

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="ダークテーマ" />
      <br /><sub><b>ダークテーマ（デフォルト）</b> — <code>#131314</code></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="ライトテーマ" />
      <br /><sub><b>ライトテーマ（<code>L</code> キー）</b> — <code>#F8F9FA</code></sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/screenshot-filmstrip-exif.webp" alt="サムネイル欄と EXIF 情報" width="100%" />
  <br /><sub><b>フィルムストリップ（<code>G</code>）＋ EXIF 情報オーバーレイ（<code>I</code> / <code>Alt+Enter</code>）</b></sub>
</p>

<p align="center">
  <img src="docs/images/screenshot-print-preview.webp" alt="内蔵印刷プレビューと一括印刷ダイアログ" width="100%" />
  <br /><sub><b>印刷プレビュー＆一括印刷（<code>Ctrl/Cmd+P</code>）</b> — 現在の画像 / すべて / 個別選択・自動向き・リアルタイムプレビュー・単一複数ページジョブ対応</sub>
</p>

## 実測パフォーマンス（vs Windows 11 フォト）

<p align="center">
  <img src="docs/promo/compare-en.webp" alt="ViewRS vs Windows 11 フォト 比較" width="640" />
</p>

| 指標（低いほど優秀） | ViewRS `v0.2.26` | Windows 11 フォト | 比較 |
| --- | --- | --- | --- |
| **容量（配布 / 展開後）** | **~7 MB** インストーラー（`v0.2.37` Win `7.28 MB` / macOS `8.53 MB`）· **20.94 MB** 単一バイナリ | 881.2 MB | **42.1× 小さい** |
| **起動時間（5 回中央値）** | **124 ms**（124–125 ms） | 348 ms（333–348 ms） | **2.8× 高速** |
| **専用メモリ `PrivateWS`（JPEG）** | **30.3 MB**（1 プロセス） | 142.0 MB（2 プロセス） | **4.7× 省メモリ** |
| **専用メモリ `PrivateWS`（4K PNG）** | **50.6 MB**（1 プロセス） | 184.7 MB（2 プロセス） | **3.7× 省メモリ** |
| **専用メモリ `PrivateWS`（16 枚 3844×2164 JPG）** | **59.8 MB**（1 プロセス・2048px 表示プロキシ） | 186.6 MB（2 プロセス） | **3.1× 省メモリ** |

### Windows 11 フォトとの機能比較

| 機能 | ViewRS | Windows 11 フォト |
| --- | --- | --- |
| **基本フォーマット**（JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA） | ✅ 標準内蔵 | ✅ |
| **SVG / SVGZ・JPEG XL（`.jxl`）** | ✅ 標準内蔵 | ⚠️ 一部拡張が必要 |
| **AVIF（ロイヤリティフリー）** | ✅ OS ネイティブ標準（Win AV1 拡張 / macOS 13+） | ⚠️ 拡張が必要 |
| **カメラ RAW 内蔵プレビュー**（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2 など） | ✅ 最大の内蔵 JPEG を抽出して即表示（多くはフルサイズ） | ⚠️ 拡張が必要 |
| **HEIC / HEIF / LIVP / 動画再生・編集** | ❌ 未対応（HEIC/HEIF の HEVC/H.265 は特許ライセンス制約があるため未内蔵。ロイヤリティフリーの AVIF・JXL に対応） | ✅（一部有料拡張が必要） |
| **埋め込み ICC カラーマネジメント（Display P3 / Adobe RGB → sRGB）** | ✅ 純 Rust 製 ICC v2/v4 自動変換 | ✅ |
| **超長縦画像 / 長尺スクショ（最大 `262,144px`）** | ✅ 圧縮分割タイリング + 画面外 GPU 即時解放 | ⚠️ 基本拡大のみ |
| **億画素級 / 大容量非圧縮 TIFF（例：1.9 GB 絵巻）** | ✅ ストリーミング間引き + JPEG DCT 縮退デコード | ⚠️ 重い・開けない場合あり |
| **HiDPI 真 1:1・拡大シャープ化（Windows / Retina）** | ✅ 物理ピクセル等倍 + SIMD `CatmullRom` 補間 | ⚠️ 基本拡大 |
| **OS ネイティブ OCR テキスト認識（`O`）** | ✅ 画像上でドラッグ選択・単語選択・コピー（追加モデル不要） | ✅（Windows のみ） |
| **Windows エクスプローラー用サムネイル拡張（任意 DLL）** | ✅ JXL/SVGZ/TGA/PNM/QOI/ICO/大容量 TIFF（既存上書きなし） | ❌ |
| **アニメーション制御（GIF / WebP / APNG）** | ✅ `Space` 一時停止・進捗表示 | ⚠️ 基本再生のみ |
| **没入型フルスクリーンスライドショー（`F6`）** | ✅ 自動全画面 + 純黒背景 + `Space` 一時停止 | ✅ |
| **透明市松模様 / ダーク・ライトテーマ** | ✅（`T` / `L`） | ❌ |
| **EXIF 情報 / GPS 地図リンク** | ✅（`I` 遅延読込・OpenStreetMap） | ⚠️ 場所表示のみ |
| **AI 生成メタデータ（SD / ComfyUI / NovelAI / MJ 等）** | ✅ 自動解析・コピー | ❌ |
| **軽量編集（切り抜き / 反転 / 回転 / 調色）** | ✅（`Ctrl+E` コピー保存） | ✅ |
| **一括フォーマット変換＆リサイズ（8 形式）** | ✅（`Ctrl+S`） | ❌ 単一保存のみ |
| **印刷プレビュー＆一括複数ページ印刷** | ✅（`Ctrl+P`） | ✅ |
| **デスクトップ／ロック画面の壁紙設定** | ✅（Windows デスクトップ＋ロック画面 / macOS・Linux デスクトップ、非対応形式は自動変換） | ✅ |
| **手書き注釈 / AI 消去 / 背景ぼかし** | ❌ | ✅ |
| **クロスプラットフォーム（Windows / macOS / Linux）** | ✅ | ❌ Windows のみ |
| **広告なし・クラウド強制なし・起動時通信ゼロ** | ✅ | ❌ |

## 主な機能

- **表示モード＆フレームレスピン留め（`3`）**：「設定 → 閲覧と再生 → 表示モード」で **選択を記憶（既定）** / **ウィンドウに合わせる** / **1:1** / **フレームレス** を選択可能。フレームレス時は画像比率にぴったり合わせて表示し、上部ホバーでタイトル付き操作バー表示、ホイールでウィンドウ拡大縮小、`Ctrl+Shift+ホイール` で透明度調整、コンパクト右クリックメニュー、自動最前面トグルに対応します。

- **フォルダ自動スキャン**：単一画像の起動やドロップでも同じフォルダ内の画像を自然順（`img2.png < img10.png`）で自動読み込み。
- **エッジツーエッジ表示と厳密中央揃え**：画面に余白なくフィットさせ、パン後に縮小すると各軸を厳密に `(0, 0)` へ戻します。
- **省メモリ設計・HiDPI 真 1:1・超長画像タイリング**：`fast_image_resize` SIMD による `2048px` 表示プロキシ、`3 枚 / 32 MiB` 回転状態付き LRU キャッシュ、方向別先読み（±1 枚）を搭載。Windows 高 DPI や macOS Retina で `1:1` を物理ピクセル等倍で描画し、`105%` 超の拡大静止時はバックグラウンド SIMD `CatmullRom` 補間でシャープに表示します。最大 `262,144px` の超長縦画像も圧縮分割タイリングで鮮明・省メモリ表示に対応。
- **没入型フルスクリーンスライドショー（`F6`）と再読み込み（`F5`）**：`F6` で自動フルスクリーン＋純黒背景＋UI 自動非表示の標準スライドショーを開始（設定で切替間隔 `1–10s` と自動フルスクリーンを変更可能）。マウス移動で下部にミニマル操作カプセルを表示し、`Space` で一時停止／再開、`← / →` で手動送り＆タイマーリセット、`Esc` / `F6` で終了して元のウィンドウ状態に自動復帰します。`F5` / `Ctrl/Cmd+R` または右クリック「再読み込み」で現在の画像とフォルダを再スキャンします（ウィンドウ復帰時の自動変更検知にも対応）。
- **OS ネイティブ OCR テキスト認識（`O`）**：外部モデル不要（Windows WinRT `OcrEngine` / macOS Apple Vision / Linux `tesseract`）。`O` キー・右下スキャンアイコン・右クリックから画像上で直接文字をドラッグ選択・ダブルクリック単語選択・`Ctrl/Cmd+A` 全選択・`Ctrl/Cmd+C` コピー可能。
- **マルチフォーマット対応**：JPEG / PNG / WebP / GIF / BMP / TIFF / ICO / QOI / PNM / TGA / **SVG**（`resvg`）/ **JPEG XL**（`jxl-oxide`）を標準内蔵（EXIF 向き補正対応）。**AVIF** は Windows WIC（無料 AV1 拡張）/ macOS 13+ ImageIO による OS ネイティブデコードに対応（追加依存なし）。**カメラ RAW**（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2 など）は内蔵の最大 JPEG プレビューを抽出して表示（デモザイクなし）。
- **アニメーション再生（`Space`）＆純 Rust ICC カラー管理**：GIF / WebP / APNG アニメーションのフレーム再生・一時停止、下部バーのフレーム進捗表示（`1/N`）、回転後も再生継続に対応。Display P3 / Adobe RGB などの ICC v2/v4 プロファイルを sRGB へ自動変換します。
- **EXIF・GPS 地図リンク・AI 生成メタデータ（`I` / `Alt+Enter`）**：遅延読み込みでカメラ情報のほか、**GPS 座標／高度** と **地図を開く ↗** ボタン（OpenStreetMap）、PNG `tEXt` / `zTXt` / `iTXt`・EXIF `UserComment`・XMP の **AI プロンプト情報**（SD / Forge / NovelAI / ComfyUI / SwarmUI / Midjourney 等）とコピーボタンを表示。
- **内蔵モダン印刷プレビュー＆一括印刷（`Ctrl/Cmd+P`）**：実プリンター一覧、**現在の画像 / すべて / 個別選択**の一括印刷とページ送りプレビュー（`‹ 1 / N ›`）、**自動（ページ単位で最適向き）/ 縦 / 横**、`A4` / `A3` / `Letter`、フィット（既定・切り抜きなし）/ ページ充填、余白、部数に対応。単一の複数ページ印刷ジョブとして `.NET PrintDocument` / CUPS `lp` へ送信。
- **63 種の統一 Lucide SVG アイコンとツールチップ**：外部ファイル依存なしで単一バイナリとして動作。ウィンドウ／全画面共通でツールバー自動非表示と復帰方式（マウスのみ／マウス・キーボード）を設定可能。
- **軽量編集＆ドラッグ切り抜き（`Ctrl/Cmd+E`）**：ドラッグで切り抜き範囲を作成・移動（`自由`/`1:1`/`4:3`/`16:9`/`3:4`/`9:16`）、反転、90° 回転、明るさ/コントラスト/彩度、グレースケール、色反転に対応（常にコピー保存）。
- **一括フォーマット変換＆リサイズ（`Ctrl/Cmd+S`）**：`PNG` / `JPEG`（品質 `75–100`）/ `WebP` / `BMP` / `TIFF` / `ICO` / `QOI` / `TGA` への一括変換とサイズ変更（上書き防止自動リネーム）。
- **設定センター＆形式ごとの既定アプリ（`Ctrl/Cmd+,`）**：左右 2 ペイン＋Cell Group の設定画面で、**5 言語リアルタイム切替（简体中文 / 繁體中文 / English / 日本語 / Русский）**・**UI 文字サイズ（小 / 中 / 大）**・**並び順**（名前 / 更新日時 / 作成日時 / サイズ / 拡張子）・**起動ウィンドウ**・**画像の自由ドラッグ**・**`Esc` でアプリ終了**・**マウス中クリック**・スライドショー間隔＆フルスクリーン切替・ループ切替・ズーム刻み・切替トランジション・**ショートカット一覧タブ**・24 時間ディスクキャッシュ付き既定アプリ設定をローカル保存（実行ファイルと同階層に `portable` または `data/settings.ini` を置くとポータブルモード有効化、書き込み不可時はシステム設定フォルダへ自動フォールバック）。Windows では管理者権限不要で **エクスプローラー用サムネイル拡張（`viewrs_thumb.dll`）** もワンクリックで切替可能。
- **コンパクトな右クリックメニュー・壁紙設定・「別のアプリで開く」（`Alt+E` / `⌥E`）**：上部に 4 つのアイコンボタン（コピー・左回転・右回転・フィット / 1:1 切替）を配置し、左右/上下反転・フレームレス・全画面・画像情報・OCR・編集・OS ネイティブのアプリ選択画面・**壁紙に設定**（Windows デスクトップ＋ロック画面 / macOS・Linux デスクトップ）・変換・印刷・フォルダ表示・名前変更・ゴミ箱・設定へ素早くアクセス可能。
- **弾性フィルムストリップ**：表示枚数（`5 / 7 / 9 / 11 / 15` 枚）をカスタマイズ可能。フレームレス軌道＋臨界減衰スプリングアニメーションに対応し、高速切替時は 0ms サムネイルプレースホルダーで応答します。
- **名前変更・削除確認・操作性**：左上のファイル名ダブルクリックで拡張子維持のまま名前変更（IME 対応）、`Delete` 時の確認ダイアログ、`Ctrl+ホイール` での画像切替、自動非表示の左右切替ボタンに対応。
- **自動／手動アップデート確認＆Windows ワンクリックサイレント更新**：起動 60 秒後に 24 時間間隔でサイレント確認（設定で無効化可能）。GitHub Releases を優先し、到達不可やタイムアウト時のみ自動で Cloudflare エッジキャッシュ（`dl.942159879.xyz`）へフォールバック。リアルタイム進捗バー付きダウンロード・**SHA-256** 検証・自動再起動、および更新後の変更点ポップアップに対応。
- **スライドショー / コピー / ゴミ箱 / 自動消去トースト**：`F6` スライドショー、`F5` 再読み込み、`Ctrl/Cmd+C`、`Delete`、自動消去トースト（通常 `2.8s` / エラー `4.5s`）。

> [!TIP]
> アプリ内 UI は **简体中文 / 繁體中文 / English / 日本語 / Русский** の 5 言語に対応しています（システム言語の自動検出＋「設定 → 外観と表示 → 言語」から再起動なしで即座に切替可能）。

## ショートカット

macOS では <kbd>Ctrl</kbd> が自動的に <kbd>Cmd</kbd> へマッピングされます。

<table>
  <thead>
    <tr>
      <th align="left" width="420">ショートカット / マウス操作</th>
      <th align="left" width="500">操作</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><kbd>←</kbd> <kbd>→</kbd> · <kbd>PageUp</kbd> <kbd>PageDown</kbd> · <kbd>A</kbd> <kbd>D</kbd> · <kbd>Home</kbd> <kbd>End</kbd> · マウスサイドボタン</td>
      <td>前 / 次 / 最初 / 最後の画像（拡大時は <kbd>↑</kbd> <kbd>↓</kbd> でパン移動）</td>
    </tr>
    <tr>
      <td><kbd>+</kbd> / <kbd>-</kbd> · <kbd>1</kbd> / <kbd>2</kbd> / <kbd>3</kbd> · ホイール · ダブルクリック</td>
      <td>拡大 / 縮小 / フィット / <code>1:1</code> / フレームレス</td>
    </tr>
    <tr>
      <td><kbd>R</kbd> / <kbd>Shift</kbd>+<kbd>R</kbd> · <kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>Shift</kbd>+<kbd>V</kbd></td>
      <td>時計回り・反時計回り <code>90°</code> · 左右・上下反転</td>
    </tr>
    <tr>
      <td><kbd>F11</kbd> / <kbd>F</kbd> · <kbd>F5</kbd> · <kbd>F6</kbd> · <kbd>Space</kbd> · <kbd>Esc</kbd></td>
      <td>フルスクリーン · 再読み込み · スライドショー · 一時停止 · モード終了（設定で終了可）</td>
    </tr>
    <tr>
      <td><kbd>O</kbd> · <kbd>Ctrl</kbd>+<kbd>A</kbd></td>
      <td>OS ネイティブ OCR テキスト認識 · 認識テキスト全選択</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>O</kbd> / <kbd>Shift</kbd>+<kbd>O</kbd> / <kbd>W</kbd> / <kbd>C</kbd> / <kbd>E</kbd> / <kbd>S</kbd> / <kbd>P</kbd> / <kbd>T</kbd> / <kbd>,</kbd></td>
      <td>開く / フォルダ / 閉じる / コピー / 編集 / 変換 / 印刷 / 最前面固定 / 設定</td>
    </tr>
    <tr>
      <td><kbd>Alt</kbd>+<kbd>E</kbd> · <kbd>F2</kbd> · <kbd>Delete</kbd></td>
      <td>別のアプリで開く · 名前変更 · ゴミ箱（<kbd>Enter</kbd> 確認対応）</td>
    </tr>
    <tr>
      <td><kbd>I</kbd>（<kbd>Ctrl</kbd>+<kbd>I</kbd> / <kbd>Alt</kbd>+<kbd>Enter</kbd>）· <kbd>G</kbd> · <kbd>H</kbd> · <kbd>T</kbd> · <kbd>L</kbd></td>
      <td>EXIF 情報 · サムネイル欄 · ツールバー · チェック柄 · テーマ</td>
    </tr>
  </tbody>
</table>

## ビルド方法

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
cargo run --release # SVG / JXL 内蔵、AVIF は OS ネイティブデコード対応
```

Linux（Ubuntu / Debian）の事前パッケージは [`README.en.md`](README.en.md) を参照してください。

## Star History

<p align="center">
  <a href="https://www.star-history.com/#pandaJS404/ViewRS&Date">
    <img src="docs/images/star-history.png" alt="ViewRS Star History" width="640" />
  </a>
</p>

## 関連ドキュメント

- [変更履歴](CHANGELOG.md) · [テストガイド](TESTING.md) · [コントリビューション](CONTRIBUTING.md) · [セキュリティ](SECURITY.md) · [行動規範](CODE_OF_CONDUCT.md) · [サードパーティライセンス](THIRD_PARTY_NOTICES.md)
- ViewRS がお役に立ちましたら、[Afdian（愛発電）](https://afdian.com/a/viewRS) でのご支援も励みになります。

## ライセンス

- オリジナルソースコードは **MIT License** です。詳細は [`LICENSE`](LICENSE) を参照してください。

## コード署名ポリシー（Code Signing Policy）

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **ビルドと承認ロール**：ビルドのトリガーおよび署名リクエストの承認権限は、リポジトリのメンテナー（`pandaJS404`）のみが保持します。すべての Windows バイナリは GitHub Actions 上でこの公開リポジトリから直接ビルドされます。
- **プライバシーポリシー**：ViewRS はローカルで動作し、ユーザーの画像や個人データを第三者へ送信することはありません。通信が発生するのはアップデート確認時（GitHub Releases / 予備ミラー）のみです。
