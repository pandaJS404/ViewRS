<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>高速・ミニマル・GPU アクセラレーション対応のクロスプラットフォーム画像ビューアー</strong></p>
  <p>Rust &amp; <a href="https://github.com/zed-industries/gpui">GPUI</a> 製 · <code>unsafe</code> ゼロ · 単一バイナリ内蔵リソース · Windows フォト標準ショートカット互換</p>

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
    <img src="https://img.shields.io/badge/unsafe-0-2E7D32" alt="Zero Unsafe" />
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="License MIT" /></a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero-en.png" alt="ViewRS" width="100%" />
</p>

---

**ViewRS** は、フラットで落ち着いたマット調のデュアルテーマ（ブラー負荷なし、`1px` ボーダー）と一体型タイトルバーを備えた軽量画像ビューアーです。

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
  <img src="docs/images/benchmark-vs-photos.webp" alt="ViewRS v0.2.26 vs Windows 11 フォト 実測比較" width="100%" />
</p>

| 指標（低いほど優秀） | ViewRS `v0.2.26` | Windows 11 フォト | 比較 |
| --- | --- | --- | --- |
| **インストール容量** | **16.51 MB**（単一バイナリ） | 881.2 MB | **53.4× 小さい** |
| **起動時間（5 回中央値）** | **124 ms**（124–125 ms） | 348 ms（333–348 ms） | **2.8× 高速** |
| **専用メモリ `PrivateWS`（JPEG）** | **30.3 MB**（1 プロセス） | 142.0 MB（2 プロセス） | **4.7× 省メモリ** |
| **専用メモリ `PrivateWS`（4K PNG）** | **50.6 MB**（1 プロセス） | 184.7 MB（2 プロセス） | **3.7× 省メモリ** |
| **専用メモリ `PrivateWS`（16 枚 3844×2164 JPG）** | **59.8 MB**（1 プロセス・2048px 表示プロキシ） | 186.6 MB（2 プロセス） | **3.1× 省メモリ** |

### Windows 11 フォトとの機能比較

| 機能 | ViewRS（`v0.2.26`） | Windows 11 フォト |
| --- | --- | --- |
| **基本フォーマット**（JPG/PNG/WebP/GIF/BMP/TIFF/ICO/QOI/PNM/TGA） | ✅ 標準内蔵 | ✅ |
| **SVG / SVGZ・JPEG XL（`.jxl`）** | ✅ 標準内蔵 | ⚠️ 一部拡張が必要 |
| **AVIF** | ⚠️ オプション（`--features avif`） | ⚠️ 拡張が必要 |
| **HEIC / HEIF（静止画）** | ⚠️ オプション（`--features heic`） | ⚠️ 拡張が必要 |
| **LIVP / RAW / 動画再生・編集** | ❌ 未対応 | ✅（一部拡張が必要） |
| **アニメーション制御（GIF / WebP）** | ✅ `Space` 一時停止・進捗表示 | ⚠️ 基本再生のみ |
| **透明市松模様 / ダーク・ライトテーマ** | ✅（`T` / `L`） | ❌ |
| **EXIF 情報 / GPS 地図リンク** | ✅（`I` 遅延読込・OpenStreetMap） | ⚠️ 場所表示のみ |
| **AI 生成メタデータ（SD / ComfyUI / NovelAI / MJ 等）** | ✅ 自動解析・コピー | ❌ |
| **軽量編集（切り抜き / 反転 / 回転 / 調色）** | ✅（`Ctrl+E` コピー保存） | ✅ |
| **一括フォーマット変換＆リサイズ（8 形式）** | ✅（`Ctrl+S`） | ❌ 単一保存のみ |
| **印刷プレビュー＆一括複数ページ印刷** | ✅（`Ctrl+P`） | ✅ |
| **手書き注釈 / AI 消去 / 背景ぼかし / 壁紙設定** | ❌ | ✅ |
| **クロスプラットフォーム（Windows / macOS / Linux）** | ✅ | ❌ Windows のみ |
| **広告なし・クラウド強制なし・起動時通信ゼロ** | ✅ | ❌ |

## 主な機能

- **フォルダ自動スキャン**：単一画像の起動やドロップでも同じフォルダ内の画像を自然順（`img2.png < img10.png`）で自動読み込み。
- **エッジツーエッジ表示と厳密中央揃え**：画面に余白なくフィットさせ、パン後に縮小すると各軸を厳密に `(0, 0)` へ戻します。
- **省メモリ設計＆超高速デコード先読み**：`fast_image_resize` SIMD（AVX2 / SSE4.1 / NEON）による `2048px` 表示プロキシ（縮小後回転・RGB→BGRA 直接変換）、非同期ノンブロッキングデコード、ゼロ遅延 2 スレッド方向別先読み（前後 ±2 枚）、`5 枚 / 64 MiB` 回転状態付き LRU キャッシュ。
- **マルチフォーマット対応**：JPEG / PNG / WebP / GIF / BMP / TIFF / ICO / QOI / PNM / TGA / **SVG**（`resvg`）/ **JPEG XL**（`jxl-oxide`）を標準内蔵（EXIF 向き補正対応）。任意の Cargo feature で `avif` / `heic` に対応。
- **アニメーション再生（`Space`）**：GIF / WebP アニメーションのフレーム再生・一時停止、下部バーのフレーム進捗表示（`1/N`）、回転後も再生継続に対応。
- **EXIF・GPS 地図リンク・AI 生成メタデータ（`I` / `Alt+Enter`）**：遅延読み込みでカメラ情報のほか、**GPS 座標／高度** と **地図を開く ↗** ボタン（OpenStreetMap）、PNG `tEXt` / `zTXt` / `iTXt`・EXIF `UserComment`・XMP の **AI プロンプト情報**（SD / Forge / NovelAI / ComfyUI / SwarmUI / Midjourney 等）とコピーボタンを表示。
- **内蔵モダン印刷プレビュー＆一括印刷（`Ctrl/Cmd+P`）**：実プリンター一覧、**現在の画像 / すべて / 個別選択**の一括印刷とページ送りプレビュー（`‹ 1 / N ›`）、**自動（ページ単位で最適向き）/ 縦 / 横**、`A4` / `A3` / `Letter`、フィット（既定・切り抜きなし）/ ページ充填、余白、部数に対応。単一の複数ページ印刷ジョブとして `.NET PrintDocument` / CUPS `lp` へ送信。
- **25 種の内蔵 SVG アイコンとツールチップ**：外部ファイル依存なしで単一バイナリとして動作。ウィンドウモードでは上下バーを常時表示し、全画面時のみ自動非表示。
- **軽量編集＆ドラッグ切り抜き（`Ctrl/Cmd+E`）**：ドラッグで切り抜き範囲を作成・移動（`自由`/`1:1`/`4:3`/`16:9`/`3:4`/`9:16`）、反転、90° 回転、明るさ/コントラスト/彩度、グレースケール、色反転に対応（常にコピー保存）。
- **一括フォーマット変換＆リサイズ（`Ctrl/Cmd+S`）**：`PNG` / `JPEG`（品質 `75–100`）/ `WebP` / `BMP` / `TIFF` / `ICO` / `QOI` / `TGA` への一括変換とサイズ変更（上書き防止自動リネーム）。
- **設定センター＆形式ごとの既定アプリ（`Ctrl/Cmd+,`）**：左右 2 ペイン＋Cell Group の設定画面で、**4 言語リアルタイム切替（システム自動 / 简体中文 / 繁體中文 / English / 日本語）**・**並び順**（1 列ドロップダウン＋`↑ / ↓` 切替：名前 / 更新日時 / 作成日時 / サイズ / 拡張子、即時再ソート対応）・**起動ウィンドウ**（前回を記憶 / 標準 / 最大化 / 全画面）・**画像の自由ドラッグ**・**マウス中クリック**（なし / 1:1 切替 / ウィンドウを閉じる）・スライドショー間隔・ループ切替・ズーム刻み・切替トランジション・**ショートカット一覧タブ**・24 時間ディスクキャッシュ付き既定アプリ設定をローカル保存。
- **コンパクトな右クリックメニュー＆「別のアプリで開く」（`Alt+E` / `⌥E`）**：上部に 4 つのアイコンボタン（コピー・左回転・右回転・フィット / 1:1 切替）を配置し、フレームレス・全画面・画像情報・編集・OS ネイティブのアプリ選択画面・変換・印刷・フォルダ表示・名前変更・ゴミ箱・設定へ素早くアクセス可能。
- **弾性フィルムストリップ**：表示枚数（`5 / 7 / 9 / 11 / 15` 枚）をカスタマイズ可能。フレームレス軌道＋臨界減衰スプリングアニメーションに対応し、高速切替時は 0ms サムネイルプレースホルダーで応答します。
- **名前変更・削除確認・操作性**：左上のファイル名ダブルクリックで拡張子維持のまま名前変更（IME 対応）、`Delete` 時の確認ダイアログ、`Ctrl+ホイール` での画像切替、自動非表示の左右切替ボタンに対応。
- **自動／手動アップデート確認＆Windows ワンクリックサイレント更新**：起動 60 秒後に 24 時間間隔でサイレント確認（設定で無効化可能）。Cloudflare エッジキャッシュ（`dl.942159879.xyz`）を優先し、失敗時は自動で GitHub Releases へフォールバック。リアルタイム進捗バー付きダウンロード・**SHA-256** 検証・自動再起動、および更新後の変更点ポップアップに対応。
- **スライドショー / コピー / ゴミ箱 / 自動消去トースト**：`F5` 3 秒スライドショー、`Ctrl/Cmd+C`、`Delete`、自動消去トースト（通常 `2.8s` / エラー `4.5s`）。

> [!TIP]
> アプリ内 UI は **简体中文 / 繁體中文 / English / 日本語** の 4 言語に対応しています（システム言語の自動検出＋「設定 → 外観と表示 → 言語」から再起動なしで即座に切替可能）。

## ダウンロードとクイックスタート

1. [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases) からインストーラーまたはアーカイブをダウンロード：
   - **Windows (x64)**：`ViewRS-v*-windows-x64-setup.exe` / `ViewRS-v*-windows-x64.msi` / `ViewRS-v*-windows-x64.zip`（ポータブル版）
   - **macOS (Apple Silicon / Intel)**：`ViewRS-v*-macos-arm64.dmg` / `ViewRS-v*-macos-x64.dmg`（`ViewRS.app` を Applications にドラッグ） / `.tar.gz`
   - **Linux (x64)**：`ViewRS-v*-linux-x64.deb` / `.tar.gz`
2. インストールまたは展開して `viewrs` を起動します。

> [!TIP]
> **初回起動時のセキュリティ警告について（オープンソースのため商用コード署名は未付与です）**：
> - **Windows（SmartScreen「Windows によって PC が保護されました」）**：**「詳細情報」→「実行」**をクリックしてください（全リリースに `.sha256` チェックサムを同梱しています）。
> - **macOS（Gatekeeper「壊れている」/「開発元を検証できない」）**：`ViewRS.app` を右クリック → **「開く」**。それでも起動できない場合はターミナルで一度実行してください：
>   ```bash
>   xattr -cr /Applications/ViewRS.app
>   ```

## ショートカット

macOS では `Ctrl` が自動的に `Cmd` へマッピングされます。

| 分類 | ショートカット | 操作 |
| --- | --- | --- |
| 移動 | `Left` / `Right`（`PageUp` / `PageDown`、`A` / `D`） | 前 / 次の画像 |
| 移動 | `Home` / `End` | 最初 / 最後の画像 |
| ズーム | `Ctrl` + `+` / `=`、`Ctrl` + `-`、`Ctrl` + `1` / `2` / `3`、ダブルクリック | 拡大 / 縮小 / フィット / 1:1 / フレームレス |
| 回転 | `R` / `Ctrl+R`、`Shift+R` / `Ctrl+Shift+R` | 時計回り / 反時計回り 90° |
| 表示 | `F11` / `F`、`F5`、`Space`、`Esc` | フルスクリーン / スライドショー / 動図再生 / モード終了・閉じる（アプリ終了ではない） |
| ファイル | `Ctrl+O`、`Ctrl+Shift+O`、`Ctrl+C`、`Ctrl+E`、`Alt+E`、`Ctrl+S`、`Ctrl+P`、`Ctrl+,`、`F2`、`Delete` | 開く / フォルダ / コピー / 編集 / 別のアプリで開く / 変換 / 印刷 / 設定 / 名前変更 / ゴミ箱 |
| マウス | 右クリック / 中クリック（設定可） | 右クリックメニュー / 中クリック操作（既定：なし） |
| 外観 | `I`（`Alt+Enter`）、`G`、`T`、`L` | EXIF 情報 / サムネイル欄 / チェック柄 / テーマ |

## ビルド方法

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
cargo build --release --features avif
cargo build --release --features heic
```

Linux（Ubuntu / Debian）の事前パッケージは [`README.en.md`](README.en.md) を参照してください。

## 関連ドキュメント

- [変更履歴](CHANGELOG.md) · [テストガイド](TESTING.md) · [コントリビューション](CONTRIBUTING.md) · [セキュリティ](SECURITY.md) · [行動規範](CODE_OF_CONDUCT.md) · [サードパーティライセンス](THIRD_PARTY_NOTICES.md)
- ViewRS がお役に立ちましたら、[Afdian（愛発電）](https://afdian.com/a/viewRS) でのご支援も励みになります。

## ライセンス

- オリジナルソースコードは **MIT License** です。詳細は [`LICENSE`](LICENSE) を参照してください。
