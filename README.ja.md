<div align="center">
  <img src="assets/icon.png" alt="ViewRS Icon" width="96" height="96" />
  <h1>ViewRS</h1>
  <p>Rust と <a href="https://github.com/zed-industries/gpui">GPUI</a> で構築された、ミニマルでクロスプラットフォームな GPU アクセラレーション画像ビューアー。</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.en.md">English</a> ·
    <strong>日本語</strong>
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

ViewRS は、落ち着いたマット調のデュアルテーマ（フラットカラー、`1px` ボーダー、ブラー負荷なし）、簡体字中国語 UI、および **Windows フォトビューアー / Windows フォト** 標準ショートカット互換を備えた軽量画像ビューアーです。

## 主な機能

- **マット調デュアルテーマ**：`L` キーでダーク / ライトテーマを切り替え、`T` キーで透過チェック柄背景を切り替えます。
- **一体型タイトルバー**：`52px` ツールバーと OS タイトルバーを統合。macOS の信号ボタン領域、Windows / Linux の SVG ウィンドウ操作ボタン（閉じるホバー `#E81123`）、空白領域のドラッグ・ダブルクリック最大化、および完全黒背景フルスクリーン（`F11` / `F`）に対応。
- **23 種の内蔵 SVG アイコンとツールチップ**：Lucide 24×24 仕様のアイコンと透過アプリアイコンをバイナリに埋め込み、外部ファイル依存ゼロ。
- **フォルダ自動スキャン**：単一画像の起動・ドラッグ＆ドロップでも同じフォルダ内の対応画像を自然順（例: `img2.png < img10.png`）で一括読み込み。
- **フィルムストリップ（`G`）とバックグラウンド読み込み**：起動時は非表示でスッキリ全画面表示。`ThumbnailLoader` が現在位置から外側へ向けて全サムネイル（長辺 `160px`）をデコードし、`Preloader` が前後 2 枚のフルサイズ画像を回転状態付き LRU キャッシュ（最大 12 枚 / 512 MiB）へ先読みします。
- **マルチフォーマット対応と EXIF**：JPEG / PNG / WebP / GIF / BMP / TIFF / ICO / QOI / PNM / TGA（EXIF 向き自動補正）に標準対応。任意の Cargo feature で `svg`（`resvg`）、`jxl`（`jxl-oxide`）、`avif` を有効化可能。`kamadak-exif` による情報オーバーレイ（`I` / `Alt+Enter`）付き。
- **安全なクロスプラットフォーム印刷（`Ctrl/Cmd+P`）**：シェル文字列結合を行わず、バックグラウンドスレッドで実行。Windows は `Start-Process -FilePath $env:VIEWRS_PRINT_PATH -Verb Print`（失敗時 `mspaint.exe /p` フォールバック）、macOS は `lp --` / プレビュー、Linux は `lp --` / `lpr --`。
- **クリップボード・ゴミ箱・スライドショー**：`Ctrl/Cmd+C` コピー、`Delete` ゴミ箱移動、`F5` 3 秒スライドショー、自動消去トースト（通常 `2.8s` / エラー `4.5s`）。

## 主なショートカット

macOS では `Ctrl` がコンパイル時に `Cmd` へ自動マッピングされます。

| 分類 | ショートカット | 操作 |
| --- | --- | --- |
| 移動 | `Left` / `Right`（`PageUp` / `PageDown`、`A` / `D`） | 前 / 次の画像 |
| 移動 | `Home` / `End` | 最初 / 最後の画像 |
| ズーム | `Ctrl` + `+` / `=`、`Ctrl` + `-`、`Ctrl` + `0` / `1` | 拡大 / 縮小 / ウィンドウに合わせる / 1:1 |
| 回転 | `R` / `Ctrl+R`、`Shift+R` / `Ctrl+Shift+R` | 時計回り / 反時計回り 90° |
| 表示 | `F11` / `F`、`F5`、`Esc` | フルスクリーン / スライドショー / 閉じる |
| ファイル | `Ctrl+O`、`Ctrl+Shift+O`、`Ctrl+C`、`Ctrl+P`、`Delete` | 開く / フォルダ / コピー / 印刷 / ゴミ箱 |
| 外観 | `I`（`Alt+Enter`）、`G`、`T`、`L` | EXIF 情報 / サムネイル欄 / チェック柄 / テーマ |

## ビルド方法

```bash
rustup update stable
cargo run --release
cargo build --release --features "svg,jxl,avif"
```

Linux（Ubuntu / Debian）では事前に `README.en.md` / `README.md` に記載の開発パッケージをインストールしてください。

## 関連ドキュメント

- [変更履歴（CHANGELOG.md）](CHANGELOG.md)
- [テスト・検証ガイド（TESTING.md）](TESTING.md)
- [コントリビューションガイド（CONTRIBUTING.md）](CONTRIBUTING.md)
- [セキュリティポリシー（SECURITY.md）](SECURITY.md)
- [行動規範（CODE_OF_CONDUCT.md）](CODE_OF_CONDUCT.md)
- [サードパーティライセンス（THIRD_PARTY_NOTICES.md）](THIRD_PARTY_NOTICES.md)

## ライセンス

- オリジナルソースコードは **`MITNC-1.0`（SPDX: `LicenseRef-MITNC-1.0`）** です。詳細は [`LICENSE`](LICENSE) を参照してください。
- 依存クレートおよび参照プロジェクトのライセンスは [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) をご覧ください。
