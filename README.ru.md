<div align="center">
  <img src="assets/icon.png" alt="ViewRS Logo" width="88" height="88" />
  <h1>ViewRS</h1>
  <p><strong>Быстрый минималистичный кроссплатформенный просмотрщик изображений с GPU-ускорением</strong></p>
  <p>Написан на Rust и <a href="https://github.com/zed-industries/gpui">GPUI</a> · Сверхдлинные и гигапиксельные изображения · Системный OCR · Горячие клавиши Windows Фото</p>

  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README.zh-TW.md">繁體中文</a> ·
    <a href="README.en.md">English</a> ·
    <a href="README.ja.md">日本語</a> ·
    <strong>Русский</strong>
  </p>

  <p>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/v/release/pandaJS404/ViewRS?style=flat&display_name=tag&color=1A73E8" alt="Release" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/releases"><img src="https://img.shields.io/github/downloads/pandaJS404/ViewRS/total?style=flat&color=1A73E8" alt="Downloads" /></a>
    <a href="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml"><img src="https://github.com/pandaJS404/ViewRS/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-5F6368?style=flat" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2E7D32?style=flat" alt="License MIT" /></a>
  </p>

  <p>
    <a href="#установка-и-быстрый-старт"><strong>Установка</strong></a> ·
    <a href="#скриншоты">Скриншоты</a> ·
    <a href="#производительность">Производительность</a> ·
    <a href="#поддерживаемые-форматы">Форматы</a> ·
    <a href="#возможности">Возможности</a> ·
    <a href="#горячие-клавиши">Клавиши</a> ·
    <a href="#сборка-из-исходников">Сборка</a>
  </p>
</div>

<p align="center">
  <img src="docs/promo/hero-en.webp" alt="ViewRS" width="100%" />
</p>

> **ViewRS** — открытый просмотрщик изображений, созданный быть мгновенным, лёгким и ненавязчивым: матовые тёмная и светлая темы (границы `1px`, без тяжёлого размытия), без рекламы, без привязки к облакам и без сетевых запросов при запуске. Поддерживает сверхдлинные и гигапиксельные изображения, ICC-профили на чистом Rust, системный OCR, безрамочное закрепление поверх окон, метаданные EXIF/AI, обрезку, пакетную конвертацию и печать.

---

## Установка и быстрый старт

**Установка на Windows через WinGet (доступно сейчас)**:

```powershell
winget install pandaJS404.ViewRS
```

Или скачайте установщик / портативный архив в [**GitHub Releases**](https://github.com/pandaJS404/ViewRS/releases/latest):

<table>
  <thead>
    <tr>
      <th align="left" width="220">Платформа</th>
      <th align="left" width="420">Рекомендуемый установщик</th>
      <th align="left" width="280">Портативный архив</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Windows (x64)</strong></td>
      <td><code>ViewRS-v*-windows-x64-setup.exe</code> (без прав администратора)<br /><code>ViewRS-v*-windows-x64.msi</code></td>
      <td><code>ViewRS-v*-windows-x64.zip</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Apple Silicon)</strong></td>
      <td><code>ViewRS-v*-macos-arm64.dmg</code> (перетащите в Applications)</td>
      <td><code>ViewRS-v*-macos-arm64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>macOS (Intel)</strong></td>
      <td><code>ViewRS-v*-macos-x64.dmg</code> (перетащите в Applications)</td>
      <td><code>ViewRS-v*-macos-x64.tar.gz</code></td>
    </tr>
    <tr>
      <td><strong>Linux (x64)</strong></td>
      <td><code>ViewRS-v*-linux-x64.deb</code> (Debian / Ubuntu)</td>
      <td><code>ViewRS-v*-linux-x64.tar.gz</code></td>
    </tr>
  </tbody>
</table>

> [!TIP]
> **Первый запуск (сертификат подписи кода Windows от SignPath Foundation находится на рассмотрении)**:
> - **Windows (SmartScreen)**: нажмите **«Подробнее» → «Выполнить в любом случае»** (все релизы сопровождаются файлами `.sha256`).
> - **macOS (Gatekeeper)**: ПКМ по `ViewRS.app` → **«Открыть»**, или выполните один раз в терминале: `xattr -cr /Applications/ViewRS.app`.
> - **Портативный режим**: создайте пустой файл `portable` (или `data/settings.ini`) рядом с `viewrs.exe`, чтобы хранить настройки в `<exe_dir>/data/`.

---

## Скриншоты

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-dark.webp" alt="Тёмная тема" />
      <br /><sub><b>Тёмная тема (по умолчанию)</b> — холст <code>#131314</code></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-light.webp" alt="Светлая тема" />
      <br /><sub><b>Светлая тема (<kbd>L</kbd>)</b> — холст <code>#F8F9FA</code></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-filmstrip-exif.webp" alt="Лента миниатюр и EXIF" />
      <br /><sub><b>Лента миниатюр (<kbd>G</kbd>) + EXIF / GPS / AI (<kbd>I</kbd>)</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/screenshot-print-preview.webp" alt="Предпросмотр и пакетная печать" />
      <br /><sub><b>Предпросмотр и пакетная многостраничная печать (<kbd>Ctrl</kbd>+<kbd>P</kbd>)</b></sub>
    </td>
  </tr>
</table>

---

## Производительность

<p align="center">
  <img src="docs/promo/compare-en.webp" alt="Сравнение ViewRS и Windows 11 Фото" width="640" />
</p>

<table>
  <thead>
    <tr>
      <th align="left" width="300">Показатель (меньше — лучше)</th>
      <th align="left" width="280">ViewRS</th>
      <th align="left" width="180">Windows 11 Фото</th>
      <th align="left" width="160">Преимущество</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Установщик / Бинарный файл</strong></td>
      <td><strong>~7 MB</strong> · <strong>20.94 MB</strong></td>
      <td>881.2 MB</td>
      <td><strong>в 42.1× меньше</strong></td>
    </tr>
    <tr>
      <td><strong>Открытие окна (медиана)</strong></td>
      <td><strong>124 мс</strong> (124–125 мс)</td>
      <td>348 мс</td>
      <td><strong>в 2.8× быстрее</strong></td>
    </tr>
    <tr>
      <td><strong>Память PrivateWS (JPEG)</strong></td>
      <td><strong>30.3 MB</strong> (1 процесс)</td>
      <td>142.0 MB (2 процесса)</td>
      <td><strong>в 4.7× меньше</strong></td>
    </tr>
    <tr>
      <td><strong>Память PrivateWS (папка 4K PNG)</strong></td>
      <td><strong>50.6 MB</strong> (1 процесс)</td>
      <td>184.7 MB (2 процесса)</td>
      <td><strong>в 3.7× меньше</strong></td>
    </tr>
  </tbody>
</table>

---

## Поддерживаемые форматы

Поддерживается **43 расширения** с определением реального формата по сигнатуре файла (Magic Bytes):

<table>
  <thead>
    <tr>
      <th align="left" width="150">Категория</th>
      <th align="left" width="430">Расширения</th>
      <th align="left" width="260">Особенности</th>
      <th align="center" width="80">EXIF</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>Основные растровые</strong></td>
      <td><kbd>.jpg</kbd> <kbd>.jpeg</kbd> <kbd>.png</kbd> <kbd>.webp</kbd> <kbd>.bmp</kbd> <kbd>.tif</kbd> <kbd>.tiff</kbd> <kbd>.ico</kbd></td>
      <td>Встроено; ICC v2/v4 на чистом Rust, DCT-масштабирование JPEG и потоковый TIFF</td>
      <td align="center">✅</td>
    </tr>
    <tr>
      <td><strong>Анимация</strong></td>
      <td><kbd>.gif</kbd> <kbd>.webp</kbd> <kbd>.png</kbd> <em>(APNG)</em></td>
      <td>Встроено; пауза по <kbd>Space</kbd>, счётчик кадров, сохранение анимации при повороте</td>
      <td align="center">—</td>
    </tr>
    <tr>
      <td><strong>Современные и вектор</strong></td>
      <td><kbd>.avif</kbd> <kbd>.jxl</kbd> <kbd>.svg</kbd> <kbd>.svgz</kbd></td>
      <td>Встроенные JXL и SVG; нативный AVIF без зависимостей (Windows WIC / macOS 13+)</td>
      <td align="center">✅</td>
    </tr>
    <tr>
      <td><strong>Классические</strong></td>
      <td><kbd>.qoi</kbd> <kbd>.tga</kbd> <kbd>.pnm</kbd> <kbd>.ppm</kbd> <kbd>.pgm</kbd> <kbd>.pbm</kbd></td>
      <td>Встроено; опциональное расширение миниатюр для Проводника Windows</td>
      <td align="center">—</td>
    </tr>
    <tr>
      <td><strong>Камерные RAW</strong><br /><em>(24 формата)</em></td>
      <td>
        <strong>Canon</strong> <kbd>.cr2</kbd> <kbd>.cr3</kbd> <kbd>.crw</kbd><br />
        <strong>Nikon</strong> <kbd>.nef</kbd> <kbd>.nrw</kbd><br />
        <strong>Sony</strong> <kbd>.arw</kbd> <kbd>.sr2</kbd> <kbd>.srf</kbd><br />
        <strong>Fuji / OM / Panasonic</strong> <kbd>.raf</kbd> <kbd>.orf</kbd> <kbd>.rw2</kbd><br />
        <strong>Прочие</strong> <kbd>.dng</kbd> <kbd>.pef</kbd> <kbd>.srw</kbd> <kbd>.x3f</kbd> <kbd>.mrw</kbd> <kbd>.erf</kbd> <kbd>.kdc</kbd> <kbd>.dcr</kbd> <kbd>.iiq</kbd> <kbd>.3fr</kbd> <kbd>.rwl</kbd> <kbd>.gpr</kbd> <kbd>.raw</kbd>
      </td>
      <td>Встроено (мгновенное извлечение наибольшего встроенного JPEG-превью)</td>
      <td align="center">✅</td>
    </tr>
  </tbody>
</table>

> **Почему нет встроенного HEIC / HEIF?** Формат HEIC использует кодек **HEVC (H.265)**, обременённый коммерческими патентами (в Windows требуется платное расширение). Как лёгкий MIT-проект, ViewRS не включает запатентованные C/C++-декодеры и поддерживает свободные **AVIF** и **JPEG XL**.

---

## Возможности

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>⚡ Мгновенный запуск и контроль памяти</strong><br />
      <sub>Нативный Rust + GPUI, SIMD-прокси <code>2048px</code>, LRU-кэш <code>3 кадра / 32 MiB</code> и скользящее окно миниатюр — память не утекает даже при быстром пролистывании 200+ фото в 4K.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🖼️ Сверхдлинные, гигапиксельные и HiDPI 1:1</strong><br />
      <sub>Сжатые полосы до <code>262,144px</code>, 2D-тайлы <code>2048×2048</code>, потоковое чтение несжатых TIFF до 1.9 ГБ, попиксельный <code>1:1</code> на HiDPI/Retina и SIMD-резкость <code>CatmullRom</code>.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>📌 Безрамочный режим и слайд-шоу</strong><br />
      <sub>Клавиша <kbd>3</kbd> — окно без рамок по пропорциям фото (верхняя панель при наведении, масштаб окна колесом, прозрачность <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Колесо</kbd>, поверх окон). <kbd>F6</kbd> — полноэкранное слайд-шоу.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🔍 Системный OCR прямо на изображении</strong><br />
      <sub>Без встроенных нейросетей (Windows WinRT / macOS Vision / Linux Tesseract). По нажатию <kbd>O</kbd> можно выделять текст посимвольно, словами или строками и копировать его.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🎨 Управление цветом ICC и анимация</strong><br />
      <sub>Встроенный конвертер ICC v2/v4 (Display P3 / Adobe RGB → sRGB) на чистом Rust и плавное воспроизведение GIF / WebP / APNG с паузой по <kbd>Space</kbd>.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>📷 EXIF · GPS-карта · Метаданные ИИ</strong><br />
      <sub>По клавише <kbd>I</kbd> отображаются параметры съёмки, ссылка на OpenStreetMap по GPS и промпты Stable Diffusion / ComfyUI / NovelAI / Midjourney / C2PA / AIGC.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>✂️ Редактор, пакетная конвертация и печать</strong><br />
      <sub>Визуальная обрезка, отражение, цветокоррекция (сохранение копии по умолчанию), пакетная конвертация в 8 форматов и многостраничная печать одним заданием.</sub>
    </td>
    <td width="50%" valign="top">
      <strong>🌍 5 языков, обои и тихие обновления</strong><br />
      <sub>Переключение на лету (简体中文 / 繁體中文 / English / 日本語 / Русский), установка обоев рабочего стола и экрана блокировки, ассоциации файлов без прав администратора и проверка SHA-256 при обновлении.</sub>
    </td>
  </tr>
</table>

---

## Горячие клавиши

На macOS клавиша <kbd>Ctrl</kbd> автоматически заменяется на <kbd>Cmd</kbd>.

<table>
  <thead>
    <tr>
      <th align="left" width="420">Клавиши / Жесты</th>
      <th align="left" width="500">Действие</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><kbd>←</kbd> <kbd>→</kbd> · <kbd>PageUp</kbd> <kbd>PageDown</kbd> · <kbd>A</kbd> <kbd>D</kbd> · <kbd>Ctrl</kbd>+<kbd>Колесо</kbd> · Боковые кнопки мыши</td>
      <td>Предыдущее / следующее изображение (при увеличении <kbd>↑</kbd> <kbd>↓</kbd> — панорамирование)</td>
    </tr>
    <tr>
      <td><kbd>+</kbd> / <kbd>-</kbd> · <kbd>1</kbd> / <kbd>2</kbd> / <kbd>3</kbd> · Колесо · Двойной клик</td>
      <td>Масштаб / Вписать в окно / <code>1:1</code> / Безрамочное закрепление</td>
    </tr>
    <tr>
      <td><kbd>R</kbd> / <kbd>Shift</kbd>+<kbd>R</kbd> · <kbd>Shift</kbd>+<kbd>H</kbd> / <kbd>Shift</kbd>+<kbd>V</kbd></td>
      <td>Поворот на <code>90°</code> по / против часовой · Отражение по горизонтали / вертикали</td>
    </tr>
    <tr>
      <td><kbd>F11</kbd> / <kbd>F</kbd> · <kbd>F5</kbd> · <kbd>F6</kbd> · <kbd>Space</kbd> · <kbd>Esc</kbd></td>
      <td>Полный экран · Обновить · Слайд-шоу · Пауза · Выход из режимов (в настройках можно включить выход из приложения)</td>
    </tr>
    <tr>
      <td><kbd>O</kbd> · <kbd>Ctrl</kbd>+<kbd>A</kbd></td>
      <td>Распознавание текста (OCR) · Выделить весь распознанный текст</td>
    </tr>
    <tr>
      <td><kbd>Ctrl</kbd>+<kbd>O</kbd> / <kbd>Shift</kbd>+<kbd>O</kbd> / <kbd>W</kbd> / <kbd>C</kbd> / <kbd>E</kbd> / <kbd>S</kbd> / <kbd>P</kbd> / <kbd>T</kbd> / <kbd>,</kbd></td>
      <td>Открыть / Папка / Закрыть фото / Копировать / Редактор / Конвертация / Печать / Поверх окон / Настройки</td>
    </tr>
    <tr>
      <td><kbd>Alt</kbd>+<kbd>E</kbd> · <kbd>F2</kbd> / Двойной клик по имени · <kbd>Delete</kbd></td>
      <td>Открыть с помощью · Переименовать · Переместить в корзину (подтверждение по <kbd>Enter</kbd>)</td>
    </tr>
    <tr>
      <td><kbd>I</kbd> (<kbd>Ctrl</kbd>+<kbd>I</kbd> / <kbd>Alt</kbd>+<kbd>Enter</kbd>) · <kbd>G</kbd> · <kbd>H</kbd> · <kbd>T</kbd> · <kbd>L</kbd></td>
      <td>Сведения EXIF · Миниатюры · Панель инструментов · Шахматный фон · Тёмная / светлая тема</td>
    </tr>
  </tbody>
</table>

---

## Сборка из исходников

```bash
git clone https://github.com/pandaJS404/ViewRS.git
cd ViewRS
rustup update stable
cargo run --release
```

Список системных зависимостей для Linux (Ubuntu / Debian) указан в [`README.en.md`](README.en.md).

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

## Политика подписи кода (Code Signing Policy)

- Free code signing on Windows provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).
- **Сборка и утверждение**: доступ к запуску сборок и одобрению подписи имеет только мейнтейнер репозитория (`pandaJS404`). Все релизные бинарные файлы Windows собираются через GitHub Actions напрямую из этого открытого репозитория.
- **Конфиденциальность**: ViewRS работает локально и не передаёт изображения или личные данные третьим лицам. Сетевые запросы выполняются только при проверке обновлений (GitHub Releases / резервное зеркало).

---

<div align="center">
  <p>
    <a href="CHANGELOG.md">История изменений</a> ·
    <a href="TESTING.md">Тестирование</a> ·
    <a href="CONTRIBUTING.md">Участие в разработке</a> ·
    <a href="SECURITY.md">Безопасность</a> ·
    <a href="THIRD_PARTY_NOTICES.md">Сторонние лицензии</a> ·
    <a href="LICENSE">MIT License</a>
  </p>
  <p>
    Сообщайте об ошибках в <a href="https://github.com/pandaJS404/ViewRS/issues">Issues</a> · Поддержать проект: <a href="https://afdian.com/a/viewRS">Afdian</a>
  </p>
</div>
