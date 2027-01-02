<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="88" height="88" />
  <h1>ViewRS</h1>
  <p><strong>高速・ミニマル・GPU アクセラレーション対応のクロスプラットフォーム画像ビューアー</strong></p>
  <p>Rust &amp; <a href="https://github.com/zed-industries/gpui">GPUI</a> 製 · 超長画像・億画素級対応 · OS ネイティブ OCR · Windows フォト互換</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <a href="README.en.md">English</a> ·
    <strong>日本語</strong> ·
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
    <a href="#ダウンロードとクイックスタート"><strong>インストール</strong></a> ·
    <a href="#スクリーンショット">スクリーンショット</a> ·
    <a href="#実測パフォーマンスvs-windows-11-フォト">パフォーマンス</a> ·
    <a href="#主な機能">主な機能</a> ·
    <a href="#ショートカット">ショートカット</a> ·
    <a href="#ビルド方法">ビルド</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero-en.webp" alt="ViewRS" width="100%" />
</p>

> **ViewRS** は、フラットで落ち着いたマット調のデュアルテーマ（ブラー負荷なし、`1px` ボーダー）を備えた軽量・省メモリな画像ビューアーです。広告なし・クラウド強制なし・起動時通信ゼロ。超長縦画像の圧縮分割タイリング、億画素級／大容量 TIFF のストリーミングデコード、純 Rust ICC カラー管理、OS ネイティブ OCR、フレームレスピン留めに対応します。

---

## ダウンロードとクイックスタート

**Windows（WinGet、利用可能）**：

```powershell
winget install pandaJS404.ViewRS
```

または [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases/latest) からインストーラー／ポータブル版をダウンロード：

<table>
  <thead>
    <tr>
      <th align="left" width="220">プラットフォーム</th>
      <th align="left" width="420">推奨インストーラー</th>
      <th align="left" width="280">ポータブル版</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows (x64)</strong></td>
      <td><code>ViewRS-v*-windows-x64-setup.exe</code>（管理者権限不要）<br /><code>ViewRS-v*-windows-x64.msi</code></td>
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
> **初回起動時のセキュリティ警告について（Windows コード署名証明書は SignPath Foundation にて審査中）**：
> - **Windows（SmartScreen）**：**「詳細情報」→「実行」**をクリック（全リリースに `.sha256` 同梱）。
> - **macOS（Gatekeeper）**：`ViewRS.app` を右クリック → **「開く」**、またはターミナルで `xattr -cr /Applications/ViewRS.app` を実行。
> - **ポータブルモード**：`.zip` 展開後、`viewrs.exe` と同階層に `portable` または `data/settings.ini` を置くと `<exe_dir>/data/` に設定保存します。

---

## スクリーンショット

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="ダークテーマ" />
      <br /><sub><b>ダークテーマ（既定）</b> — <code>#131314</code></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="ライトテーマ" />
      <br /><sub><b>ライトテーマ（<kbd>L</kbd>）</b> — <code>#F8F9FA</code></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-filmstrip-exif.webp" alt="サムネイル欄と EXIF 情報" />
      <br /><sub><b>フィルムストリップ（<kbd>G</kbd>）＋ EXIF / GPS / AI（<kbd>I</kbd>）</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-print-preview.webp" alt="内蔵印刷プレビューと一括印刷" />
      <br /><sub><b>印刷プレビュー＆一括複数ページ印刷（<kbd>Ctrl</kbd>+<kbd>P</kbd>）</b></sub>
    </td>
  </tr>
</table>

---

## 実測パフォーマンス（vs Windows 11 フォト）

<p align="center">
  <img src="docs/promo/compare-en.webp" alt="ViewRS vs Windows 11 フォト 比較" width="640" />
</p>

<table>
  <thead>
    <tr>
      <th align="left" width="300">指標（低いほど優秀）</th>
      <th align="left" width="280">ViewRS</th>
      <th align="left" width="180">Windows 11 フォト</th>
      <th align="left" width="160">比較</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>インストーラー / 単一バイナリ</strong></td>
      <td><strong>~7 MB</strong> · <strong>20.94 MB</strong></td>
      <td>881.2 MB</td>
      <td><strong>42.1× 小さい</strong></td>
    </tr>
    <tr>
      <td><strong>起動時間（中央値）</strong></td>
      <td><strong>124 ms</strong>（124–125 ms）</td>
      <td>348 ms</td>
      <td><strong>2.8× 高速</strong></td>
    </tr>
    <tr>
      <td><strong>専用メモリ（JPEG）</strong></td>
      <td><strong>30.3 MB</strong>（1 プロセス）</td>
      <td>142.0 MB（2 プロセス）</td>
      <td><strong>4.7× 省メモリ</strong></td>
    </tr>
    <tr>
      <td><strong>専用メモリ（4K PNG）</strong></td>
      <td><strong>50.6 MB</strong>（1 プロセス）</td>
      <td>184.7 MB（2 プロセス）</td>
      <td><strong>3.7× 省メモリ</strong></td>
    </tr>
  </tbody>
</table>

> **対応形式**：43 種の拡張子に対応（JPG/PNG/WebP/GIF/APNG/BMP/TIFF/ICO/QOI/PNM/TGA/SVG/SVGZ/JXL、OS ネイティブ AVIF、24 種のカメラ RAW 内蔵プレビュー）。HEIC/HEIF は HEVC/H.265 の特許ライセンス制約のため未内蔵です。

---

## 主な機能

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>⚡ 即時起動＆省メモリ設計</strong><br />
      <sub>Rust + GPUI GPU 描画、SIMD <code>2048px</code> 表示プロキシ、<code>3 枚 / 32 MiB</code> 回転感知 LRU、スライドウィンドウサムネイルにより 4K 高速連送りでもメモリ増大を抑制します。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🖼️ 超長画像・億画素級・HiDPI 真 1:1</strong><br />
      <sub>最大 <code>262,144px</code> 圧縮分割タイリング、1.9 GB 非圧縮 TIFF のストリーミング直読、物理ピクセル等倍 <code>1:1</code>、SIMD <code>CatmullRom</code> 拡大シャープ化に対応。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>📌 フレームレス＆没入型スライドショー</strong><br />
      <sub><kbd>3</kbd> でフレームレスピン留め（上部ホバーバー、ホイールでウィンドウ拡縮、<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>ホイール</kbd> 透明度、自動最前面）。<kbd>F6</kbd> で純黒全画面スライドショー。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🔍 OS ネイティブ OCR テキスト認識</strong><br />
      <sub>追加モデル不要（Windows WinRT / macOS Vision / Linux Tesseract）。<kbd>O</kbd> で画像上の文字を直接ドラッグ選択・単語選択・コピー可能。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🎨 純 Rust ICC カラー管理＆アニメーション</strong><br />
      <sub>ICC v2/v4 RGB 変換で Display P3 / Adobe RGB を sRGB へ正確に描画。GIF / WebP / APNG アニメーションの <kbd>Space</kbd> 一時停止・進捗表示に対応。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>📷 EXIF・GPS 地図・AI 生成メタデータ</strong><br />
      <sub><kbd>I</kbd> で撮影情報・OpenStreetMap 地図リンクを表示し、SD / ComfyUI / NovelAI / Midjourney / C2PA / AIGC プロンプトを自動解析。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>✂️ 軽量編集・一括変換・複数ページ印刷</strong><br />
      <sub>8 方向ドラッグ切り抜き・反転・調色（既定でコピー保存）、8 形式一括変換リサイズ、単一複数ページジョブ対応の印刷プレビューを内蔵。</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🌍 5 言語 UI・壁紙設定・サイレント更新</strong><br />
      <sub>简中 / 繁中 / English / 日本語 / Русский 即時切替、UI 文字サイズ、デスクトップ／ロック画面の壁紙設定、管理者不要の関連付け、SHA-256 検証付き更新に対応。</sub>
    </td>
  </tr>
</table>

---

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

---

## ビルド方法

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
```

Linux（Ubuntu / Debian）の事前パッケージは [`README.en.md`](README.en.md) を参照してください。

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

## コード署名ポリシー（Code Signing Policy）

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **ビルドと承認ロール**：ビルドのトリガーおよび署名リクエストの承認権限は、リポジトリのメンテナー（`pandaJS404`）のみが保持します。すべての Windows バイナリは GitHub Actions 上でこの公開リポジトリから直接ビルドされます。
- **プライバシーポリシー**：ViewRS はローカルで動作し、ユーザーの画像や個人データを第三者へ送信することはありません。通信が発生するのはアップデート確認時（GitHub Releases / 予備ミラー）のみです。

---

<div align="center">
  <p>
    <a href="CHANGELOG.md">変更履歴</a> ·
    <a href="TESTING.md">テストガイド</a> ·
    <a href="CONTRIBUTING.md">コントリビューション</a> ·
    <a href="SECURITY.md">セキュリティ</a> ·
    <a href="THIRD_PARTY_NOTICES.md">サードパーティライセンス</a> ·
    <a href="LICENSE">MIT License</a>
  </p>
  <p>
    不具合報告・要望は <a href="https://github.com/pandaJS404/ViewRS/issues">Issues</a> へ。ご支援は <a href="https://afdian.com/a/viewRS">Afdian（愛発電）</a> にて受け付けています
  </p>
</div>
