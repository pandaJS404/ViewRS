<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="96" height="96" />
  <h1>ViewRS</h1>
  <p><strong>高速・ミニマル・GPU アクセラレーション対応のクロスプラットフォーム画像ビューアー</strong></p>
  <p>Rust &amp; <a href="https://github.com/zed-industries/gpui">GPUI</a> 製 · <code>unsafe</code> ゼロ · 単一バイナリ内蔵リソース · Windows フォト標準ショートカット互換</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.en.md">English</a> ·
    <strong>日本語</strong>
  </p>

  <p>
    <a href="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml"><img src="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/v/release/pandaJS404/ViewRS?include_prereleases&label=release&color=blue" alt="Release" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/downloads/pandaJS404/ViewRS/total?label=downloads&color=brightgreen" alt="Downloads" /></a>
    <img src="https://img.shields.io/badge/Rust-2024%20edition-orange?logo=rust" alt="Rust 2024" />
    <img src="https://img.shields.io/badge/GPUI-0.3.0-1A73E8" alt="GPUI 0.3.0" />
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MITNC--1.0-green" alt="License MITNC-1.0" /></a>
  </p>
</div>

<p align="center">
  <img src="docs/images/screenshot-dark.webp" alt="ViewRS ダークテーマ" width="100%" />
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
  <img src="docs/images/benchmark-vs-photos.webp" alt="ViewRS v0.2.17 vs Windows 11 フォト 実測比較" width="100%" />
</p>

| 指標（低いほど優秀） | ViewRS `v0.2.17` | Windows 11 フォト | 比較 |
| --- | --- | --- | --- |
| **インストール容量** | **16.08 MB**（単一バイナリ） | 881.2 MB | **54.8× 小さい** |
| **起動時間（5 回中央値）** | **148 ms**（128–154 ms） | 329 ms（317–466 ms） | **2.2× 高速** |
| **専用メモリ `PrivateWS`（JPEG）** | **32.5 MB**（1 プロセス） | 138.9 MB（2 プロセス） | **4.3× 省メモリ** |
| **専用メモリ `PrivateWS`（4K PNG）** | **116.0 MB**（1 プロセス） | 173.3 MB（2 プロセス） | **33.1% 削減** |

## 主な機能

- **フォルダ自動スキャン**：単一画像の起動やドロップでも同じフォルダ内の画像を自然順（`img2.png < img10.png`）で自動読み込み。
- **エッジツーエッジ表示と厳密中央揃え**：画面に余白なくフィットさせ、パン後に縮小すると各軸を厳密に `(0, 0)` へ戻します。
- **バックグラウンド先読み＆キャッシュ**：`Preloader`（前後 ±2 枚）＋ `ThumbnailLoader`（全 `160px` サムネイル）＋ 回転状態付き LRU キャッシュ（最大 12 枚 / 512 MiB）。
- **マルチフォーマット対応**：JPEG / PNG / WebP / GIF / BMP / TIFF / ICO / QOI / PNM / TGA / **SVG**（`resvg`）/ **JPEG XL**（`jxl-oxide`）を標準内蔵（EXIF 向き補正対応）。任意の Cargo feature で `avif` に対応。
- **アニメーション再生（`Space`）**：GIF / WebP アニメーションのフレーム再生・一時停止、下部バーのフレーム進捗表示（`1/N`）、回転後も再生継続に対応。
- **EXIF・GPS 地図リンク・AI 生成メタデータ（`I` / `Alt+Enter`）**：カメラ情報のほか、**GPS 座標／高度** と **地図を開く ↗** ボタン（OpenStreetMap）、PNG `tEXt` / `iTXt` の **AI プロンプト情報**（Stable Diffusion / NovelAI / ComfyUI）とコピーボタンを表示。
- **内蔵モダン印刷プレビュー＆一括印刷（`Ctrl/Cmd+P`）**：実プリンター一覧、**現在の画像 / すべて / 個別選択**の一括印刷とページ送りプレビュー（`‹ 1 / N ›`）、**自動（ページ単位で最適向き）/ 縦 / 横**、`A4` / `A3` / `Letter`、フィット（既定・切り抜きなし）/ ページ充填、余白、部数に対応。単一の複数ページ印刷ジョブとして `.NET PrintDocument` / CUPS `lp` へ送信。
- **21 種の内蔵 SVG アイコンとツールチップ**：外部ファイル依存なしで単一バイナリとして動作。
- **軽量編集＆ドラッグ切り抜き（`Ctrl/Cmd+E`）**：ドラッグで切り抜き範囲を作成・移動（`自由`/`1:1`/`4:3`/`16:9`/`3:4`/`9:16`）、反転、90° 回転、明るさ/コントラスト/彩度、グレースケール、色反転に対応（常にコピー保存）。
- **一括フォーマット変換＆リサイズ（`Ctrl/Cmd+S`）**：`PNG` / `JPEG`（品質 `75–100`）/ `WebP` / `BMP` / `TIFF` / `ICO` / `QOI` / `TGA` への一括変換とサイズ変更（上書き防止自動リネーム）。
- **内蔵アップデート確認＆Windows ワンクリックサイレント更新**：起動 2 秒後に GitHub Releases をバックグラウンド確認（空画面や `I` 情報パネルから手動確認も可能）。新バージョン検出時は **SHA-256** 検証のうえ、Windows では自動再起動付きでサイレント上書き更新（macOS / Linux はダウンロードページを開く）。
- **スライドショー / コピー / ゴミ箱 / 自動消去トースト**：`F5` 3 秒スライドショー、`Ctrl/Cmd+C`、`Delete`、自動消去トースト（通常 `2.8s` / エラー `4.5s`）。

> [!NOTE]
> 現在のアプリ内 UI 表記は簡体字中国語です。多言語化の PR も歓迎します。

## ダウンロードとクイックスタート

1. [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases) からインストーラーまたはアーカイブをダウンロード：
   - **Windows (x64)**：`ViewRS-v*-windows-x64-setup.exe` / `ViewRS-v*-windows-x64.msi` / `ViewRS-v*-windows-x64.zip`（ポータブル版）
   - **macOS (Apple Silicon / Intel)**：`ViewRS-v*-macos-arm64.dmg` / `ViewRS-v*-macos-x64.dmg`（`ViewRS.app` を Applications にドラッグ） / `.tar.gz`
   - **Linux (x64)**：`ViewRS-v*-linux-x64.deb` / `.tar.gz`
2. インストールまたは展開して `viewrs` を起動します（macOS の初回起動時に警告が出た場合は右クリック → **開く**）。

## ショートカット

macOS では `Ctrl` が自動的に `Cmd` へマッピングされます。

| 分類 | ショートカット | 操作 |
| --- | --- | --- |
| 移動 | `Left` / `Right`（`PageUp` / `PageDown`、`A` / `D`） | 前 / 次の画像 |
| 移動 | `Home` / `End` | 最初 / 最後の画像 |
| ズーム | `Ctrl` + `+` / `=`、`Ctrl` + `-`、`Ctrl` + `0` / `1`、ダブルクリック | 拡大 / 縮小 / フィット / 1:1 |
| 回転 | `R` / `Ctrl+R`、`Shift+R` / `Ctrl+Shift+R` | 時計回り / 反時計回り 90° |
| 表示 | `F11` / `F`、`F5`、`Space`、`Esc` | フルスクリーン / スライドショー / 動図再生 / 閉じる |
| ファイル | `Ctrl+O`、`Ctrl+Shift+O`、`Ctrl+C`、`Ctrl+E`、`Ctrl+S`、`Ctrl+P`、`Delete` | 開く / フォルダ / コピー / 編集 / 変換 / 印刷 / ゴミ箱 |
| 外観 | `I`（`Alt+Enter`）、`G`、`T`、`L` | EXIF 情報 / サムネイル欄 / チェック柄 / テーマ |

## ビルド方法

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
cargo build --release --features avif
```

Linux（Ubuntu / Debian）の事前パッケージは [`README.en.md`](README.en.md) を参照してください。

## 関連ドキュメント

- [変更履歴](CHANGELOG.md) · [テストガイド](TESTING.md) · [コントリビューション](CONTRIBUTING.md) · [セキュリティ](SECURITY.md) · [行動規範](CODE_OF_CONDUCT.md) · [サードパーティライセンス](THIRD_PARTY_NOTICES.md)

## ライセンス

- オリジナルソースコードは **`MITNC-1.0`（SPDX: `LicenseRef-MITNC-1.0`）** です。詳細は [`LICENSE`](LICENSE) を参照してください。
