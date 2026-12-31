//! ViewRS 轻量零依赖多语言支持（简体中文 / 繁體中文 / English / 日本語 / Русский + 跟随系统）。
//!
//! 所有文案查表均为编译期 `&'static str` 零堆分配；系统语言检测通过 `LazyLock` 仅执行一次，
//! 切换语言时立即生效无需重启。

mod en_us;
mod ja_jp;
mod keys;
mod ru_ru;
mod zh_cn;
mod zh_tw;

use std::env;
use std::sync::LazyLock;

pub use keys::TextKey;

/// 用户在设置中选择的语言偏好（持久化至 `settings.ini`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LanguagePref {
    /// 自动跟随操作系统语言。
    #[default]
    Auto,
    /// 简体中文。
    ZhCn,
    /// 繁體中文。
    ZhTw,
    /// English。
    EnUs,
    /// 日本語。
    JaJp,
    /// Русский。
    RuRu,
}

impl LanguagePref {
    /// 全部可选语言项。
    pub const ALL: &'static [Self] = &[
        Self::Auto,
        Self::ZhCn,
        Self::ZhTw,
        Self::EnUs,
        Self::JaJp,
        Self::RuRu,
    ];

    /// 序列化为 `settings.ini` 配置值。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::EnUs => "en-US",
            Self::JaJp => "ja-JP",
            Self::RuRu => "ru-RU",
        }
    }

    /// 从 `settings.ini` 配置值解析。
    #[must_use]
    pub fn from_key(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" => Some(Self::Auto),
            "zh-cn" | "zh_cn" | "zh-hans" | "zh" => Some(Self::ZhCn),
            "zh-tw" | "zh_tw" | "zh-hk" | "zh-hant" => Some(Self::ZhTw),
            "en" | "en-us" | "en_us" => Some(Self::EnUs),
            "ja" | "ja-jp" | "ja_jp" => Some(Self::JaJp),
            "ru" | "ru-ru" | "ru_ru" => Some(Self::RuRu),
            _ => None,
        }
    }

    /// 返回设置页芯片展示名称（各具体语言始终使用母语自称，防止误切后找不到回切入口）。
    #[must_use]
    pub const fn chip_label(self, active: Locale) -> &'static str {
        match self {
            Self::Auto => active.t(TextKey::CommonFollowSystem),
            Self::ZhCn => "简体中文",
            Self::ZhTw => "繁體中文",
            Self::EnUs => "English",
            Self::JaJp => "日本語",
            Self::RuRu => "Русский",
        }
    }
}

/// 当前生效的界面语言。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    /// 简体中文。
    #[default]
    ZhCn,
    /// 繁體中文。
    ZhTw,
    /// English。
    EnUs,
    /// 日本語。
    JaJp,
    /// Русский。
    RuRu,
}

/// 本地化缺失时回退到英文规范文案。
#[must_use]
const fn localized_or_english(key: TextKey, localized: Option<&'static str>) -> &'static str {
    match localized {
        Some(text) => text,
        None => en_us::lookup(key),
    }
}

/// 俄语名词复数形式选择（如 `1 изображение` / `2 изображения` / `5 изображений`）。
#[must_use]
pub const fn ru_plural<'a>(n: usize, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let mod100 = n % 100;
    if matches!(mod100, 11..=14) {
        many
    } else {
        match n % 10 {
            1 => one,
            2..=4 => few,
            _ => many,
        }
    }
}

impl Locale {
    /// 将用户偏好解析为实际生效语言。
    #[must_use]
    pub fn resolve(pref: LanguagePref) -> Self {
        match pref {
            LanguagePref::Auto => detect_system_locale(),
            LanguagePref::ZhCn => Self::ZhCn,
            LanguagePref::ZhTw => Self::ZhTw,
            LanguagePref::EnUs => Self::EnUs,
            LanguagePref::JaJp => Self::JaJp,
            LanguagePref::RuRu => Self::RuRu,
        }
    }

    /// 按当前语言查表返回静态文案（零分配）；当前语言缺失时回退英文。
    #[must_use]
    pub const fn t(self, key: TextKey) -> &'static str {
        let localized = match self {
            Self::EnUs => return en_us::lookup(key),
            Self::ZhCn => zh_cn::lookup(key),
            Self::ZhTw => zh_tw::lookup(key),
            Self::JaJp => ja_jp::lookup(key),
            Self::RuRu => ru_ru::lookup(key),
        };
        localized_or_english(key, localized)
    }

    /// 格式化秒数短标签（如 `3秒` / `3s` / `3秒`）。
    #[must_use]
    pub fn secs_label(self, secs: u64) -> String {
        match self {
            Self::ZhCn | Self::ZhTw | Self::JaJp => format!("{secs}秒"),
            Self::EnUs => format!("{secs}s"),
            Self::RuRu => format!("{secs}с"),
        }
    }

    /// 格式化张数短标签（如 `7张` / `7張` / `7` / `7枚`）。
    #[must_use]
    pub fn count_label(self, count: u8) -> String {
        match self {
            Self::ZhCn => format!("{count}张"),
            Self::ZhTw => format!("{count}張"),
            Self::EnUs => count.to_string(),
            Self::JaJp => format!("{count}枚"),
            Self::RuRu => count.to_string(),
        }
    }

    /// 打开方式失败提示（macOS 直接指定应用打开）。
    #[cfg(target_os = "macos")]
    #[must_use]
    pub fn fmt_open_with_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("打开方式失败：{err}"),
            Self::ZhTw => format!("開啟方式失敗：{err}"),
            Self::JaJp => format!("アプリで開けませんでした：{err}"),
            Self::RuRu => format!("Не удалось открыть в приложении: {err}"),
            _ => format!("Failed to open with app: {err}"),
        }
    }

    /// 无法打开系统「打开方式」对话框提示（非 macOS 平台原生对话框）。
    #[cfg(not(target_os = "macos"))]
    #[must_use]
    pub fn fmt_open_with_dialog_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("无法打开系统打开方式列表：{err}"),
            Self::ZhTw => format!("無法開啟系統開啟方式清單：{err}"),
            Self::JaJp => format!("システムのアプリ選択画面を開けませんでした：{err}"),
            Self::RuRu => format!("Не удалось открыть список приложений: {err}"),
            _ => format!("Failed to open system Open With dialog: {err}"),
        }
    }

    /// 无法在文件管理器中定位文件提示。
    #[must_use]
    pub fn fmt_reveal_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("无法打开所在文件夹：{err}"),
            Self::ZhTw => format!("無法開啟所在資料夾：{err}"),
            Self::JaJp => format!("フォルダを開けませんでした：{err}"),
            Self::RuRu => format!("Не удалось открыть папку: {err}"),
            _ => format!("Failed to reveal file: {err}"),
        }
    }

    /// OCR 语言菜单标签。
    #[must_use]
    pub fn fmt_ocr_language(self, lang: &str) -> String {
        match self {
            Self::ZhCn => format!("识别语言：{lang}"),
            Self::ZhTw => format!("辨識語言：{lang}"),
            Self::JaJp => format!("認識言語：{lang}"),
            Self::RuRu => format!("Язык OCR: {lang}"),
            _ => format!("OCR Language: {lang}"),
        }
    }

    /// 剪贴板不可用提示。
    #[must_use]
    pub fn fmt_clipboard_unavailable(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("剪贴板暂不可用：{err}"),
            Self::ZhTw => format!("剪貼簿暫不可用：{err}"),
            Self::JaJp => format!("クリップボードを利用できません：{err}"),
            Self::RuRu => format!("Буфер обмена недоступен: {err}"),
            _ => format!("Clipboard unavailable: {err}"),
        }
    }

    /// 复制失败提示。
    #[must_use]
    pub fn fmt_copy_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("复制失败：{err}"),
            Self::ZhTw => format!("複製失敗：{err}"),
            Self::JaJp => format!("コピー失敗：{err}"),
            Self::RuRu => format!("Не удалось скопировать: {err}"),
            _ => format!("Copy failed: {err}"),
        }
    }

    /// 覆盖保存成功提示。
    #[must_use]
    pub fn fmt_saved_overwritten(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("已覆盖保存：{name}"),
            Self::ZhTw => format!("已覆蓋儲存：{name}"),
            Self::JaJp => format!("上書き保存しました：{name}"),
            Self::RuRu => format!("Сохранено с перезаписью: {name}"),
            _ => format!("Saved (overwritten): {name}"),
        }
    }

    /// 保存成功提示。
    #[must_use]
    pub fn fmt_saved(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("已保存：{name}"),
            Self::ZhTw => format!("已儲存：{name}"),
            Self::JaJp => format!("保存しました：{name}"),
            Self::RuRu => format!("Сохранено: {name}"),
            _ => format!("Saved: {name}"),
        }
    }

    /// 单张图片保存到当前目录提示。
    #[must_use]
    pub fn fmt_saved_to_source_folder(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("已保存到当前目录：{name}"),
            Self::ZhTw => format!("已儲存至目前資料夾：{name}"),
            Self::JaJp => format!("元のフォルダに保存しました：{name}"),
            Self::RuRu => format!("Сохранено в исходную папку: {name}"),
            _ => format!("Saved to source folder: {name}"),
        }
    }

    /// 多张图片保存到当前目录提示。
    #[must_use]
    pub fn fmt_saved_images_to_source_folder(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("已保存 {count} 张图片到当前目录"),
            Self::ZhTw => format!("已儲存 {count} 張圖片至目前資料夾"),
            Self::JaJp => format!("{count} 枚の画像を元のフォルダに保存しました"),
            Self::RuRu => format!(
                "Сохранено в исходную папку: {count} {}",
                ru_plural(count, "изображение", "изображения", "изображений")
            ),
            _ => format!("Saved {count} images to source folder"),
        }
    }

    /// 单张图片转换成功提示。
    #[must_use]
    pub fn fmt_converted(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("已转换：{name}"),
            Self::ZhTw => format!("已轉換：{name}"),
            Self::JaJp => format!("変換しました：{name}"),
            Self::RuRu => format!("Конвертировано: {name}"),
            _ => format!("Converted: {name}"),
        }
    }

    /// 批量转换成功提示。
    #[must_use]
    pub fn fmt_batch_converted(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("已批量转换 {count} 张图片"),
            Self::ZhTw => format!("已批次轉換 {count} 張圖片"),
            Self::JaJp => format!("{count} 枚の画像を一括変換しました"),
            Self::RuRu => format!(
                "Конвертировано {count} {}",
                ru_plural(count, "изображение", "изображения", "изображений")
            ),
            _ => format!("Converted {count} images"),
        }
    }

    /// 已选数量 / 总数提示。
    #[must_use]
    pub fn fmt_selected_count(self, selected: usize, total: usize) -> String {
        match self {
            Self::ZhCn => format!("已选 {selected} / {total}"),
            Self::ZhTw => format!("已選 {selected} / {total}"),
            Self::JaJp => format!("{selected} / {total} 選択中"),
            Self::RuRu => format!("Выбрано {selected} / {total}"),
            _ => format!("Selected {selected} / {total}"),
        }
    }

    /// 带数量的提交按钮标签（如 `转换 (3 张)`）。
    #[must_use]
    pub fn fmt_submit_with_count(self, label: &str, count: usize) -> String {
        match self {
            Self::ZhCn => format!("{label} ({count} 张)"),
            Self::ZhTw => format!("{label} ({count} 張)"),
            Self::JaJp => format!("{label} ({count} 枚)"),
            Self::RuRu => format!("{label} ({count})"),
            _ => format!("{label} ({count})"),
        }
    }

    /// 已移入回收站提示。
    #[must_use]
    pub fn fmt_moved_to_trash(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("已移入回收站：{name}"),
            Self::ZhTw => format!("已移至資源回收筒：{name}"),
            Self::JaJp => format!("ゴミ箱へ移動しました：{name}"),
            Self::RuRu => format!("Перемещено в корзину: {name}"),
            _ => format!("Moved to Trash: {name}"),
        }
    }

    /// 移入回收站失败提示。
    #[must_use]
    pub fn fmt_move_to_trash_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("移入回收站失败：{err}"),
            Self::ZhTw => format!("移至資源回收筒失敗：{err}"),
            Self::JaJp => format!("ゴミ箱への移動に失敗：{err}"),
            Self::RuRu => format!("Не удалось переместить в корзину: {err}"),
            _ => format!("Failed to move to Trash: {err}"),
        }
    }

    /// 重命名失败提示。
    #[must_use]
    pub fn fmt_rename_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("重命名失败：{err}"),
            Self::ZhTw => format!("重新命名失敗：{err}"),
            Self::JaJp => format!("名前変更に失敗：{err}"),
            Self::RuRu => format!("Не удалось переименовать: {err}"),
            _ => format!("Rename failed: {err}"),
        }
    }

    /// 重命名成功提示。
    #[must_use]
    pub fn fmt_renamed_to(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("已重命名为：{name}"),
            Self::ZhTw => format!("已重新命名為：{name}"),
            Self::JaJp => format!("名前を変更しました：{name}"),
            Self::RuRu => format!("Переименовано в: {name}"),
            _ => format!("Renamed to: {name}"),
        }
    }

    /// 移入回收站确认提示。
    #[must_use]
    pub fn fmt_confirm_move_to_trash(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("将「{name}」移入回收站？"),
            Self::ZhTw => format!("將「{name}」移至資源回收筒？"),
            Self::JaJp => format!("「{name}」をゴミ箱へ移動しますか？"),
            Self::RuRu => format!("Переместить «{name}» в корзину?"),
            _ => format!("Move \"{name}\" to Trash?"),
        }
    }

    /// 扫描目录失败提示。
    #[must_use]
    pub fn fmt_scan_folder_failed(self, err: &impl std::fmt::Display) -> String {
        match self {
            Self::ZhCn => format!("扫描目录失败：{err}"),
            Self::ZhTw => format!("掃描資料夾失敗：{err}"),
            Self::JaJp => format!("フォルダのスキャンに失敗：{err}"),
            Self::RuRu => format!("Не удалось просканировать папку: {err}"),
            _ => format!("Failed to scan folder: {err}"),
        }
    }

    /// 幻灯片开始提示。
    #[must_use]
    pub fn fmt_slideshow_started(self, secs: u64) -> String {
        match self {
            Self::ZhCn => format!("幻灯片已开始 · 每 {secs} 秒切换"),
            Self::ZhTw => format!("投影片已開始 · 每 {secs} 秒切換"),
            Self::JaJp => format!("スライドショー開始 · {secs}秒ごと"),
            Self::RuRu => format!("Слайд-шоу началось · интервал {secs} с"),
            _ => format!("Slideshow started · Every {secs}s"),
        }
    }

    /// 已复制文本预览提示。
    #[must_use]
    pub fn fmt_copied_preview(self, preview: &str) -> String {
        match self {
            Self::ZhCn => format!("已复制：{preview}"),
            Self::ZhTw => format!("已複製：{preview}"),
            Self::JaJp => format!("コピーしました：{preview}"),
            Self::RuRu => format!("Скопировано: {preview}"),
            _ => format!("Copied: {preview}"),
        }
    }

    /// 已复制全部 OCR 行提示。
    #[must_use]
    pub fn fmt_copied_all_lines(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("已复制全部 {count} 行文字"),
            Self::ZhTw => format!("已複製全部 {count} 行文字"),
            Self::JaJp => format!("全 {count} 行をコピーしました"),
            Self::RuRu => format!("Скопировано строк: {count}"),
            _ => format!("Copied all {count} lines"),
        }
    }

    /// 批量打印对话框标题。
    #[must_use]
    pub fn fmt_batch_print_title(self, selected: usize, total: usize) -> String {
        match self {
            Self::ZhCn => format!("批量打印（已选 {selected} / {total} 张）"),
            Self::ZhTw => format!("批次列印（已選 {selected} / {total} 張）"),
            Self::JaJp => format!("一括印刷（{selected} / {total} 枚選択中）"),
            Self::RuRu => format!("Пакетная печать (выбрано {selected} / {total})"),
            _ => format!("Batch Print ({selected} / {total} selected)"),
        }
    }

    /// 打印份数标签。
    #[must_use]
    pub fn fmt_copies(self, copies: u8) -> String {
        match self {
            Self::ZhCn | Self::ZhTw => format!("{copies} 份"),
            Self::JaJp => format!("{copies} 部"),
            Self::RuRu => format!(
                "{copies} {}",
                ru_plural(usize::from(copies), "копия", "копии", "копий")
            ),
            _ => {
                if copies == 1 {
                    "1 copy".to_owned()
                } else {
                    format!("{copies} copies")
                }
            }
        }
    }

    /// 批量打印提交按钮标签。
    #[must_use]
    pub fn fmt_print_pages(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("打印 ({count} 页)"),
            Self::ZhTw => format!("列印 ({count} 頁)"),
            Self::JaJp => format!("印刷 ({count} ページ)"),
            Self::RuRu => format!("Печать ({count} стр.)"),
            _ => format!("Print ({count} pages)"),
        }
    }

    /// 已是最新版本提示。
    #[must_use]
    pub fn fmt_up_to_date(self, version: &str) -> String {
        match self {
            Self::ZhCn => format!("当前已是最新版本（v{version}）"),
            Self::ZhTw => format!("目前已是最新版本（v{version}）"),
            Self::JaJp => format!("最新バージョンです（v{version}）"),
            Self::RuRu => format!("Установлена последняя версия (v{version})"),
            _ => format!("Up to date (v{version})"),
        }
    }

    /// 已取消格式关联提示。
    #[must_use]
    pub fn fmt_unregistered_associations(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("已取消 {count} 项格式关联"),
            Self::ZhTw => format!("已取消 {count} 項格式關聯"),
            Self::JaJp => format!("{count} 件の関連付けを解除しました"),
            Self::RuRu => format!("Снято ассоциаций форматов: {count}"),
            _ => format!("Removed {count} file associations"),
        }
    }

    /// 部分格式关联已生效、部分需在系统设置中确认提示。
    #[must_use]
    pub fn fmt_associations_applied(self, immediate: usize, needs_confirm: usize) -> String {
        match self {
            Self::ZhCn => {
                format!("已生效 {immediate} 项，另有 {needs_confirm} 项需在系统设置中确认")
            }
            Self::ZhTw => {
                format!("已生效 {immediate} 項，另有 {needs_confirm} 項需在系統設定中確認")
            }
            Self::JaJp => {
                format!(
                    "{immediate} 件を適用しました。残り {needs_confirm} 件はシステム設定で確認してください"
                )
            }
            Self::RuRu => {
                format!(
                    "Применено {immediate}, ещё {needs_confirm} нужно подтвердить в системных настройках"
                )
            }
            _ => {
                format!(
                    "Applied {immediate}, {needs_confirm} more need confirmation in System Settings"
                )
            }
        }
    }

    /// 已将格式设为默认打开提示。
    #[must_use]
    pub fn fmt_associations_set_default(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("已将 {count} 项设为默认打开"),
            Self::ZhTw => format!("已將 {count} 項設為預設開啟"),
            Self::JaJp => format!("{count} 件を既定のアプリに設定しました"),
            Self::RuRu => format!("Назначено по умолчанию: {count}"),
            _ => format!("Set as default for {count} formats"),
        }
    }

    /// 已更新至指定版本提示。
    #[must_use]
    pub fn fmt_updated_to(self, version: &str) -> String {
        match self {
            Self::ZhCn | Self::ZhTw => format!("已更新至 v{version}"),
            Self::JaJp => format!("v{version} に更新されました"),
            Self::RuRu => format!("Обновлено до v{version}"),
            _ => format!("Updated to v{version}"),
        }
    }

    /// 已选格式数量提示。
    #[must_use]
    pub fn fmt_selected_formats(self, selected: usize, total: usize) -> String {
        match self {
            Self::ZhCn => format!("已选 {selected} / {total} 项格式"),
            Self::ZhTw => format!("已選 {selected} / {total} 項格式"),
            Self::JaJp => format!("{selected} / {total} 形式を選択中"),
            Self::RuRu => format!("Выбрано форматов: {selected} / {total}"),
            _ => format!("Selected {selected} / {total} formats"),
        }
    }

    /// 发现新版本提示。
    #[must_use]
    pub fn fmt_new_version(self, version: &str) -> String {
        match self {
            Self::ZhCn => format!("发现新版本 v{version}"),
            Self::ZhTw => format!("發現新版本 v{version}"),
            Self::JaJp => format!("新バージョン v{version} が利用可能"),
            Self::RuRu => format!("Доступна новая версия v{version}"),
            _ => format!("New Version v{version}"),
        }
    }

    /// 图片真实格式与扩展名不一致时的展示文本。
    #[must_use]
    pub fn fmt_format_with_extension(self, actual: &str, ext: &str) -> String {
        match self {
            Self::ZhCn => format!("{actual}（扩展名 {ext}）"),
            Self::ZhTw => format!("{actual}（副檔名 {ext}）"),
            Self::JaJp => format!("{actual}（拡張子 {ext}）"),
            Self::RuRu => format!("{actual} (расширение {ext})"),
            _ => format!("{actual} (ext: {ext})"),
        }
    }

    /// 设为壁纸失败提示。
    #[must_use]
    pub fn fmt_wallpaper_failed(self, err: &str) -> String {
        match self {
            Self::ZhCn => format!("设置壁纸失败：{err}"),
            Self::ZhTw => format!("設定桌布失敗：{err}"),
            Self::JaJp => format!("壁紙の設定に失敗しました：{err}"),
            Self::RuRu => format!("Не удалось установить обои: {err}"),
            _ => format!("Failed to set wallpaper: {err}"),
        }
    }

    /// 动图帧数展示文本。
    #[must_use]
    pub fn fmt_frames(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("{count} 帧"),
            Self::ZhTw => format!("{count} 幀"),
            Self::JaJp => format!("{count} フレーム"),
            Self::RuRu => format!("{count} {}", ru_plural(count, "кадр", "кадра", "кадров")),
            _ => format!("{count} frames"),
        }
    }
}

/// 将 BCP-47 / POSIX 区域标签解析为受支持的 `Locale`。
#[must_use]
pub fn parse_locale_tag(raw: &str) -> Option<Locale> {
    let cleaned = raw
        .trim()
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .replace('_', "-");
    if cleaned.is_empty() || cleaned == "c" || cleaned == "posix" {
        return None;
    }
    if cleaned.starts_with("zh-tw")
        || cleaned.starts_with("zh-hk")
        || cleaned.starts_with("zh-mo")
        || cleaned.starts_with("zh-hant")
    {
        return Some(Locale::ZhTw);
    }
    if cleaned.starts_with("zh") {
        return Some(Locale::ZhCn);
    }
    if cleaned.starts_with("ja") {
        return Some(Locale::JaJp);
    }
    if cleaned == "ru" || cleaned.starts_with("ru-") {
        return Some(Locale::RuRu);
    }
    Some(Locale::EnUs)
}

/// 检测操作系统首选语言（进程生命周期内仅执行一次并缓存）。
#[must_use]
pub fn detect_system_locale() -> Locale {
    static CACHED: LazyLock<Locale> = LazyLock::new(detect_system_locale_uncached);
    *CACHED
}

fn detect_system_locale_uncached() -> Locale {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = env::var(key)
            && let Some(loc) = parse_locale_tag(&val)
        {
            return loc;
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = Command::new("reg.exe")
            .args([
                "query",
                r"HKCU\Control Panel\International",
                "/v",
                "LocaleName",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if line.contains("LocaleName")
                    && let Some(tag) = line.split_whitespace().last()
                    && let Some(loc) = parse_locale_tag(tag)
                {
                    return loc;
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;

        if let Ok(output) = Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let trimmed = line
                    .trim()
                    .trim_matches(|c| c == '"' || c == ',' || c == '(' || c == ')');
                if !trimmed.is_empty()
                    && let Some(loc) = parse_locale_tag(trimmed)
                {
                    return loc;
                }
            }
        }
    }

    Locale::EnUs
}

#[cfg(test)]
mod tests {
    use super::keys::ALL;
    use super::{
        LanguagePref, Locale, en_us, ja_jp, localized_or_english, parse_locale_tag, ru_plural,
        ru_ru, zh_cn, zh_tw,
    };
    use std::collections::HashSet;

    #[test]
    fn parses_bcp47_and_posix_locale_tags() {
        assert_eq!(parse_locale_tag("zh-CN"), Some(Locale::ZhCn));
        assert_eq!(parse_locale_tag("zh_CN.UTF-8"), Some(Locale::ZhCn));
        assert_eq!(parse_locale_tag("zh-Hans-CN"), Some(Locale::ZhCn));
        assert_eq!(parse_locale_tag("zh-TW"), Some(Locale::ZhTw));
        assert_eq!(parse_locale_tag("zh-HK"), Some(Locale::ZhTw));
        assert_eq!(parse_locale_tag("zh-Hant-TW"), Some(Locale::ZhTw));
        assert_eq!(parse_locale_tag("ja-JP"), Some(Locale::JaJp));
        assert_eq!(parse_locale_tag("ja_JP.UTF-8"), Some(Locale::JaJp));
        assert_eq!(parse_locale_tag("ru"), Some(Locale::RuRu));
        assert_eq!(parse_locale_tag("ru-RU"), Some(Locale::RuRu));
        assert_eq!(parse_locale_tag("ru_RU.UTF-8"), Some(Locale::RuRu));
        assert_eq!(parse_locale_tag("ru-BY"), Some(Locale::RuRu));
        assert_eq!(parse_locale_tag("rue"), Some(Locale::EnUs));
        assert_eq!(parse_locale_tag("rue-UA"), Some(Locale::EnUs));
        assert_eq!(parse_locale_tag("en-US"), Some(Locale::EnUs));
        assert_eq!(parse_locale_tag("fr-FR"), Some(Locale::EnUs));
        assert_eq!(parse_locale_tag("C"), None);
        assert_eq!(parse_locale_tag("POSIX"), None);
    }

    #[test]
    fn language_pref_roundtrips_keys() {
        for &pref in LanguagePref::ALL {
            assert_eq!(LanguagePref::from_key(pref.as_key()), Some(pref));
        }
        assert_eq!(LanguagePref::from_key("unknown"), None);
        assert_eq!(LanguagePref::from_key("ru-RU"), Some(LanguagePref::RuRu));
        assert_eq!(LanguagePref::from_key("ru"), Some(LanguagePref::RuRu));
        assert_eq!(LanguagePref::RuRu.as_key(), "ru-RU");
    }

    #[test]
    fn russian_plural_handles_teens_and_zeros() {
        let plural = |n| ru_plural(n, "one", "few", "many");
        assert_eq!(plural(0), "many");
        assert_eq!(plural(1), "one");
        assert_eq!(plural(2), "few");
        assert_eq!(plural(4), "few");
        assert_eq!(plural(5), "many");
        assert_eq!(plural(11), "many");
        assert_eq!(plural(12), "many");
        assert_eq!(plural(14), "many");
        assert_eq!(plural(21), "one");
        assert_eq!(plural(22), "few");
        assert_eq!(plural(25), "many");
        assert_eq!(plural(101), "one");
        assert_eq!(plural(111), "many");
    }

    #[test]
    fn all_text_keys_resolve_in_every_locale() {
        for &key in ALL {
            assert!(
                !en_us::lookup(key).is_empty(),
                "empty en_us translation for {key:?}"
            );
            assert!(
                zh_cn::lookup(key).is_some_and(|text| !text.is_empty()),
                "missing zh_cn translation for {key:?}"
            );
            assert!(
                zh_tw::lookup(key).is_some_and(|text| !text.is_empty()),
                "missing zh_tw translation for {key:?}"
            );
            assert!(
                ja_jp::lookup(key).is_some_and(|text| !text.is_empty()),
                "missing ja_jp translation for {key:?}"
            );
            assert!(
                ru_ru::lookup(key).is_some_and(|text| !text.is_empty()),
                "missing ru_ru translation for {key:?}"
            );
        }
    }

    #[test]
    fn missing_localization_falls_back_to_english() {
        for &key in ALL {
            assert_eq!(localized_or_english(key, None), en_us::lookup(key));
        }
        let first = ALL[0];
        let custom: &'static str = "custom";
        assert_eq!(localized_or_english(first, Some(custom)), custom);
    }

    #[test]
    fn text_key_all_has_no_duplicates() {
        let mut seen = HashSet::new();
        for &key in ALL {
            assert!(seen.insert(key), "duplicate key in TextKey::ALL: {key:?}");
        }
        assert_eq!(seen.len(), ALL.len());
    }

    #[test]
    fn compact_labels_match_each_locale() {
        assert_eq!(Locale::ZhCn.secs_label(3), "3秒");
        assert_eq!(Locale::ZhTw.secs_label(3), "3秒");
        assert_eq!(Locale::EnUs.secs_label(3), "3s");
        assert_eq!(Locale::JaJp.secs_label(3), "3秒");

        assert_eq!(Locale::ZhCn.count_label(7), "7张");
        assert_eq!(Locale::ZhTw.count_label(7), "7張");
        assert_eq!(Locale::EnUs.count_label(7), "7");
        assert_eq!(Locale::JaJp.count_label(7), "7枚");

        assert_eq!(Locale::RuRu.secs_label(3), "3с");
        assert_eq!(Locale::RuRu.count_label(7), "7");
    }
}
