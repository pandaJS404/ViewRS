//! ViewRS 快捷键与鼠标手势集中定义表（单一事实来源，4 语言内置，防文案与行为漂移）。

use crate::i18n::Locale;

/// 单个键帽或分隔符定义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyToken {
    /// 删除键（macOS `⌫`，Windows/Linux `Del`）。
    Delete,
    /// 组合键文本（如 `"{SEC}+O"`、`"{SEC}+{SHIFT}+O"`）。
    Combo(&'static str),
    /// 固定按键文本（如 `"←"`、`"F5"`、`"Space"`）。
    Literal(&'static str),
    /// 本地化手势/按键文本（zh-CN, zh-TW, en-US, ja-JP）。
    Localized(&'static str, &'static str, &'static str, &'static str),
    /// 同操作备选按键之间的 `/` 分隔符。
    Slash,
}

impl KeyToken {
    /// 解析为当前平台与当前语言的展示文本；`Slash` 返回 `None` 交由渲染层显示弱化分隔符。
    #[must_use]
    pub(super) fn resolve(self, locale: Locale) -> Option<String> {
        let sec = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        let shift = if cfg!(target_os = "macos") {
            "⇧"
        } else {
            "Shift"
        };
        let alt = if cfg!(target_os = "macos") {
            "⌥"
        } else {
            "Alt"
        };
        let del = if cfg!(target_os = "macos") {
            "⌫"
        } else {
            "Del"
        };

        let replace_mods = |tpl: &str| {
            tpl.replace("{SEC}", sec)
                .replace("{SHIFT}", shift)
                .replace("{ALT}", alt)
                .replace("{DEL}", del)
        };

        match self {
            Self::Delete => Some(del.to_owned()),
            Self::Combo(tpl) => Some(replace_mods(tpl)),
            Self::Literal(s) => Some((*s).to_owned()),
            Self::Localized(cn, tw, en, ja) => Some(replace_mods(locale.pick(cn, tw, en, ja))),
            Self::Slash => None,
        }
    }
}

/// 单条快捷键或鼠标手势条目。
#[derive(Clone, Copy, Debug)]
pub(super) struct ShortcutEntry {
    pub(super) label_cn: &'static str,
    pub(super) label_tw: &'static str,
    pub(super) label_en: &'static str,
    pub(super) label_ja: &'static str,
    pub(super) tokens: &'static [KeyToken],
}

impl ShortcutEntry {
    #[must_use]
    pub(super) const fn label(self, locale: Locale) -> &'static str {
        locale.pick(self.label_cn, self.label_tw, self.label_en, self.label_ja)
    }
}

/// 快捷键分组。
#[derive(Clone, Copy, Debug)]
pub(super) struct ShortcutGroup {
    pub(super) title_cn: &'static str,
    pub(super) title_tw: &'static str,
    pub(super) title_en: &'static str,
    pub(super) title_ja: &'static str,
    pub(super) entries: &'static [ShortcutEntry],
}

impl ShortcutGroup {
    #[must_use]
    pub(super) const fn title(self, locale: Locale) -> &'static str {
        locale.pick(self.title_cn, self.title_tw, self.title_en, self.title_ja)
    }
}

/// 键帽推荐等宽字体（对齐各平台原生等宽族）。
pub(super) const KEYCAP_MONO_FONT: &str = if cfg!(target_os = "macos") {
    "SF Mono"
} else if cfg!(target_os = "windows") {
    "Consolas"
} else {
    "monospace"
};

use KeyToken::{Combo, Delete, Literal, Localized, Slash};

/// 全应用快捷键与鼠标操作静态总表（与 `src/actions.rs` 保持同步）。
pub(super) const SHORTCUT_GROUPS: &[ShortcutGroup] = &[
    ShortcutGroup {
        title_cn: "浏览导航",
        title_tw: "瀏覽導覽",
        title_en: "Navigation",
        title_ja: "ナビゲーション",
        entries: &[
            ShortcutEntry {
                label_cn: "上一张",
                label_tw: "上一張",
                label_en: "Previous Image",
                label_ja: "前の画像",
                tokens: &[Literal("←"), Slash, Literal("A"), Slash, Literal("PgUp")],
            },
            ShortcutEntry {
                label_cn: "下一张",
                label_tw: "下一張",
                label_en: "Next Image",
                label_ja: "次の画像",
                tokens: &[Literal("→"), Slash, Literal("D"), Slash, Literal("PgDn")],
            },
            ShortcutEntry {
                label_cn: "第一张 / 最后一张",
                label_tw: "第一張 / 最後一張",
                label_en: "First / Last Image",
                label_ja: "最初 / 最後の画像",
                tokens: &[Literal("Home"), Slash, Literal("End")],
            },
            ShortcutEntry {
                label_cn: "刷新当前图与目录",
                label_tw: "重新整理目前圖片與目錄",
                label_en: "Reload Image & Folder",
                label_ja: "画像とフォルダを再読み込み",
                tokens: &[Literal("F5"), Slash, Combo("{SEC}+R")],
            },
            ShortcutEntry {
                label_cn: "开始 / 退出幻灯片",
                label_tw: "開始 / 退出投影片",
                label_en: "Start / Exit Slideshow",
                label_ja: "スライドショー開始 / 終了",
                tokens: &[Literal("F6")],
            },
            ShortcutEntry {
                label_cn: "暂停 / 继续幻灯片或动图",
                label_tw: "暫停 / 繼續投影片或動圖",
                label_en: "Pause / Resume Slideshow or Animation",
                label_ja: "スライドショー / 動画像の一時停止",
                tokens: &[Literal("Space")],
            },
        ],
    },
    ShortcutGroup {
        title_cn: "缩放与旋转",
        title_tw: "縮放與旋轉",
        title_en: "Zoom & Rotate",
        title_ja: "ズームと回転",
        entries: &[
            ShortcutEntry {
                label_cn: "适应窗口",
                label_tw: "適應視窗",
                label_en: "Fit to Window",
                label_ja: "ウィンドウに合わせる",
                tokens: &[Literal("1"), Slash, Combo("{SEC}+1")],
            },
            ShortcutEntry {
                label_cn: "1:1 实际尺寸",
                label_tw: "1:1 實際尺寸",
                label_en: "Actual Size (1:1)",
                label_ja: "実寸表示 (1:1)",
                tokens: &[Literal("2"), Slash, Combo("{SEC}+2")],
            },
            ShortcutEntry {
                label_cn: "无边框贴图",
                label_tw: "無邊框貼圖",
                label_en: "Frameless Fit",
                label_ja: "フレームレス表示",
                tokens: &[Literal("3"), Slash, Combo("{SEC}+3")],
            },
            ShortcutEntry {
                label_cn: "放大 / 缩小",
                label_tw: "放大 / 縮小",
                label_en: "Zoom In / Out",
                label_ja: "拡大 / 縮小",
                tokens: &[Literal("+"), Slash, Literal("-")],
            },
            ShortcutEntry {
                label_cn: "顺时针 / 逆时针旋转",
                label_tw: "順時針 / 逆時針旋轉",
                label_en: "Rotate CW / CCW",
                label_ja: "右回転 / 左回転",
                tokens: &[Literal("R"), Slash, Combo("{SHIFT}+R")],
            },
            ShortcutEntry {
                label_cn: "全屏",
                label_tw: "全螢幕",
                label_en: "Fullscreen",
                label_ja: "フルスクリーン",
                tokens: &[Literal("F"), Slash, Literal("F11")],
            },
        ],
    },
    ShortcutGroup {
        title_cn: "文件与信息",
        title_tw: "檔案與資訊",
        title_en: "File & Info",
        title_ja: "ファイルと情報",
        entries: &[
            ShortcutEntry {
                label_cn: "打开图片",
                label_tw: "開啟圖片",
                label_en: "Open Image",
                label_ja: "画像を開く",
                tokens: &[Combo("{SEC}+O")],
            },
            ShortcutEntry {
                label_cn: "打开文件夹",
                label_tw: "開啟資料夾",
                label_en: "Open Folder",
                label_ja: "フォルダを開く",
                tokens: &[Combo("{SEC}+{SHIFT}+O")],
            },
            ShortcutEntry {
                label_cn: "复制图片",
                label_tw: "複製圖片",
                label_en: "Copy Image",
                label_ja: "画像をコピー",
                tokens: &[Combo("{SEC}+C")],
            },
            ShortcutEntry {
                label_cn: "复制文件路径",
                label_tw: "複製檔案路徑",
                label_en: "Copy File Path",
                label_ja: "ファイルパスをコピー",
                tokens: &[Combo("{SEC}+{SHIFT}+C")],
            },
            ShortcutEntry {
                label_cn: "识别文字 (OCR)",
                label_tw: "辨識文字 (OCR)",
                label_en: "Recognize Text (OCR)",
                label_ja: "文字認識 (OCR)",
                tokens: &[Literal("O")],
            },
            ShortcutEntry {
                label_cn: "编辑",
                label_tw: "編輯",
                label_en: "Edit",
                label_ja: "編集",
                tokens: &[Combo("{SEC}+E")],
            },
            ShortcutEntry {
                label_cn: "打开方式",
                label_tw: "開啟方式",
                label_en: "Open With",
                label_ja: "別のアプリで開く",
                tokens: &[Combo("{ALT}+E")],
            },
            ShortcutEntry {
                label_cn: "转换格式",
                label_tw: "轉換格式",
                label_en: "Convert Format",
                label_ja: "形式変換",
                tokens: &[Combo("{SEC}+S")],
            },
            ShortcutEntry {
                label_cn: "打印",
                label_tw: "列印",
                label_en: "Print",
                label_ja: "印刷",
                tokens: &[Combo("{SEC}+P")],
            },
            ShortcutEntry {
                label_cn: "重命名",
                label_tw: "重新命名",
                label_en: "Rename",
                label_ja: "名前を変更",
                tokens: &[Literal("F2")],
            },
            ShortcutEntry {
                label_cn: "删除",
                label_tw: "刪除",
                label_en: "Delete",
                label_ja: "ゴミ箱へ移動",
                tokens: &[Delete],
            },
            ShortcutEntry {
                label_cn: "信息",
                label_tw: "資訊",
                label_en: "Image Info",
                label_ja: "画像情報",
                tokens: &[Literal("I"), Slash, Combo("{ALT}+Enter")],
            },
            ShortcutEntry {
                label_cn: "缩略图",
                label_tw: "縮圖",
                label_en: "Filmstrip",
                label_ja: "サムネイル",
                tokens: &[Literal("G")],
            },
            ShortcutEntry {
                label_cn: "显示 / 隐藏工具栏",
                label_tw: "顯示 / 隱藏工具列",
                label_en: "Show / Hide Toolbar",
                label_ja: "ツールバー表示切替",
                tokens: &[Literal("H")],
            },
            ShortcutEntry {
                label_cn: "关闭窗口 / 退出应用",
                label_tw: "關閉視窗 / 退出程式",
                label_en: "Close Window / Quit",
                label_ja: "ウィンドウを閉じる / 終了",
                tokens: &[Combo("{SEC}+W"), Slash, Combo("{SEC}+Q")],
            },
            ShortcutEntry {
                label_cn: "透明底纹",
                label_tw: "透明底紋",
                label_en: "Checkerboard",
                label_ja: "透明グリッド",
                tokens: &[Literal("T")],
            },
            ShortcutEntry {
                label_cn: "深 / 浅主题",
                label_tw: "深 / 淺主題",
                label_en: "Dark / Light Theme",
                label_ja: "ダーク / ライト",
                tokens: &[Literal("L")],
            },
            ShortcutEntry {
                label_cn: "窗口置顶",
                label_tw: "視窗置頂",
                label_en: "Always on Top",
                label_ja: "最前面に表示",
                tokens: &[Combo("{SEC}+T")],
            },
            ShortcutEntry {
                label_cn: "设置",
                label_tw: "設定",
                label_en: "Settings",
                label_ja: "設定",
                tokens: &[Combo("{SEC}+,")],
            },
            ShortcutEntry {
                label_cn: "关闭浮层 / 退出当前模式",
                label_tw: "關閉浮層 / 退出目前模式",
                label_en: "Dismiss / Exit Mode",
                label_ja: "閉じる / モード終了",
                tokens: &[Literal("Esc")],
            },
        ],
    },
    ShortcutGroup {
        title_cn: "鼠标操作",
        title_tw: "滑鼠操作",
        title_en: "Mouse & Trackpad",
        title_ja: "マウス・トラックパッド",
        entries: &[
            ShortcutEntry {
                label_cn: "切换适应 / 1:1",
                label_tw: "切換適應 / 1:1",
                label_en: "Toggle Fit / 1:1",
                label_ja: "フィット / 1:1 切替",
                tokens: &[Localized(
                    "双击画布",
                    "雙擊畫布",
                    "Double-click",
                    "ダブルクリック",
                )],
            },
            ShortcutEntry {
                label_cn: "缩放 / 切图",
                label_tw: "縮放 / 切圖",
                label_en: "Zoom / Navigate",
                label_ja: "ズーム / 画像切替",
                tokens: &[
                    Localized("滚轮", "滾輪", "Wheel", "ホイール"),
                    Slash,
                    Localized("{SEC}+滚轮", "{SEC}+滾輪", "{SEC}+Wheel", "{SEC}+ホイール"),
                ],
            },
            ShortcutEntry {
                label_cn: "平移图片",
                label_tw: "平移圖片",
                label_en: "Pan Image",
                label_ja: "画像を移動",
                tokens: &[Localized("左键拖拽", "左鍵拖曳", "Left Drag", "左ドラッグ")],
            },
            ShortcutEntry {
                label_cn: "平滑缩放",
                label_tw: "平滑縮放",
                label_en: "Pinch to Zoom",
                label_ja: "ピンチズーム",
                tokens: &[Localized(
                    "触控板捏合",
                    "觸控板捏合",
                    "Trackpad Pinch",
                    "ピンチ操作",
                )],
            },
            ShortcutEntry {
                label_cn: "快速重命名",
                label_tw: "快速重新命名",
                label_en: "Quick Rename",
                label_ja: "名前を素早く変更",
                tokens: &[Localized(
                    "双击顶栏文件名",
                    "雙擊頂欄檔名",
                    "Double-click Filename",
                    "ファイル名をダブルクリック",
                )],
            },
            ShortcutEntry {
                label_cn: "右键菜单",
                label_tw: "右鍵選單",
                label_en: "Context Menu",
                label_ja: "コンテキストメニュー",
                tokens: &[Localized(
                    "右键画布",
                    "右鍵畫布",
                    "Right-click",
                    "右クリック",
                )],
            },
            ShortcutEntry {
                label_cn: "中键快捷操作（可配置）",
                label_tw: "中鍵快捷操作（可設定）",
                label_en: "Middle Click (Configurable)",
                label_ja: "中クリック（設定可）",
                tokens: &[Localized(
                    "中键画布",
                    "中鍵畫布",
                    "Middle-click",
                    "中クリック",
                )],
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_groups_are_complete_and_resolve_cleanly() {
        assert_eq!(SHORTCUT_GROUPS.len(), 4);
        let locales = [Locale::ZhCn, Locale::ZhTw, Locale::EnUs, Locale::JaJp];
        for group in SHORTCUT_GROUPS {
            for loc in locales {
                assert!(!group.title(loc).is_empty());
                assert!(!group.entries.is_empty());
                for entry in group.entries {
                    assert!(!entry.label(loc).is_empty());
                    assert!(entry.tokens.iter().any(|t| t.resolve(loc).is_some()));
                    for token in entry.tokens {
                        if let Some(text) = token.resolve(loc) {
                            assert!(!text.contains("{SEC}"));
                            assert!(!text.contains("{SHIFT}"));
                            assert!(!text.contains("{ALT}"));
                            assert!(!text.contains("{DEL}"));
                        }
                    }
                }
            }
        }
    }
}
