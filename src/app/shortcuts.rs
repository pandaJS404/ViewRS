//! ViewRS 快捷键与鼠标手势集中定义表（单一事实来源，4 语言内置，防文案与行为漂移）。

use crate::i18n::{Locale, TextKey};

/// 单个键帽或分隔符定义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyToken {
    /// 删除键（macOS `⌫`，Windows/Linux `Del`）。
    Delete,
    /// 组合键文本（如 `"{SEC}+O"`、`"{SEC}+{SHIFT}+O"`）。
    Combo(&'static str),
    /// 固定按键文本（如 `"←"`、`"F5"`、`"Space"`）。
    Literal(&'static str),
    /// 本地化手势/按键文本键。
    Localized(TextKey),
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
            Self::Localized(key) => Some(replace_mods(locale.t(key))),
            Self::Slash => None,
        }
    }
}

/// 单条快捷键或鼠标手势条目。
#[derive(Clone, Copy, Debug)]
pub(super) struct ShortcutEntry {
    pub(super) label: TextKey,
    pub(super) tokens: &'static [KeyToken],
}

impl ShortcutEntry {
    #[must_use]
    pub(super) const fn label(self, locale: Locale) -> &'static str {
        locale.t(self.label)
    }
}

/// 快捷键分组。
#[derive(Clone, Copy, Debug)]
pub(super) struct ShortcutGroup {
    pub(super) title: TextKey,
    pub(super) entries: &'static [ShortcutEntry],
}

impl ShortcutGroup {
    #[must_use]
    pub(super) const fn title(self, locale: Locale) -> &'static str {
        locale.t(self.title)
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
        title: TextKey::ShortcutGroupNavigation,
        entries: &[
            ShortcutEntry {
                label: TextKey::ShortcutPreviousImage,
                tokens: &[Literal("←"), Slash, Literal("A"), Slash, Literal("PgUp")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutNextImage,
                tokens: &[Literal("→"), Slash, Literal("D"), Slash, Literal("PgDn")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutFirstLastImage,
                tokens: &[Literal("Home"), Slash, Literal("End")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutReloadImageFolder,
                tokens: &[Literal("F5"), Slash, Combo("{SEC}+R")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutStartExitSlideshow,
                tokens: &[Literal("F6")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutPauseResumeSlideshow,
                tokens: &[Literal("Space")],
            },
        ],
    },
    ShortcutGroup {
        title: TextKey::ShortcutGroupZoomRotate,
        entries: &[
            ShortcutEntry {
                label: TextKey::CommonFitToWindow,
                tokens: &[Literal("1"), Slash, Combo("{SEC}+1")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutActualSize,
                tokens: &[Literal("2"), Slash, Combo("{SEC}+2")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutFramelessFit,
                tokens: &[Literal("3"), Slash, Combo("{SEC}+3")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutZoomInOut,
                tokens: &[Literal("+"), Slash, Literal("-")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutRotateCwCcw,
                tokens: &[Literal("R"), Slash, Combo("{SHIFT}+R")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutFlipHorizontalVertical,
                tokens: &[Combo("{SHIFT}+H"), Slash, Combo("{SHIFT}+V")],
            },
            ShortcutEntry {
                label: TextKey::CommonFullscreen,
                tokens: &[Literal("F"), Slash, Literal("F11")],
            },
        ],
    },
    ShortcutGroup {
        title: TextKey::ShortcutGroupFileInfo,
        entries: &[
            ShortcutEntry {
                label: TextKey::CommonOpenImage,
                tokens: &[Combo("{SEC}+O")],
            },
            ShortcutEntry {
                label: TextKey::CommonOpenFolder,
                tokens: &[Combo("{SEC}+{SHIFT}+O")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutCopyImage,
                tokens: &[Combo("{SEC}+C")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutCopyFilePath,
                tokens: &[Combo("{SEC}+{SHIFT}+C")],
            },
            ShortcutEntry {
                label: TextKey::OcrRecognizeText,
                tokens: &[Literal("O")],
            },
            ShortcutEntry {
                label: TextKey::CommonEdit,
                tokens: &[Combo("{SEC}+E")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutOpenWith,
                tokens: &[Combo("{ALT}+E")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutConvertFormat,
                tokens: &[Combo("{SEC}+S")],
            },
            ShortcutEntry {
                label: TextKey::CommonPrint,
                tokens: &[Combo("{SEC}+P")],
            },
            ShortcutEntry {
                label: TextKey::CommonRename,
                tokens: &[Literal("F2")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutDelete,
                tokens: &[Delete],
            },
            ShortcutEntry {
                label: TextKey::ShortcutImageInfo,
                tokens: &[
                    Literal("I"),
                    Slash,
                    Combo("{SEC}+I"),
                    Slash,
                    Combo("{ALT}+Enter"),
                ],
            },
            ShortcutEntry {
                label: TextKey::CommonFilmstrip,
                tokens: &[Literal("G")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutShowHideToolbar,
                tokens: &[Literal("H")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutCloseQuit,
                tokens: &[Combo("{SEC}+W"), Slash, Combo("{SEC}+Q")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutCheckerboard,
                tokens: &[Literal("T")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutDarkLightTheme,
                tokens: &[Literal("L")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutAlwaysOnTop,
                tokens: &[Combo("{SEC}+T")],
            },
            ShortcutEntry {
                label: TextKey::CommonSettings,
                tokens: &[Combo("{SEC}+,")],
            },
            ShortcutEntry {
                label: TextKey::ShortcutDismissExitMode,
                tokens: &[Literal("Esc")],
            },
        ],
    },
    ShortcutGroup {
        title: TextKey::ShortcutGroupMouseTrackpad,
        entries: &[
            ShortcutEntry {
                label: TextKey::ShortcutToggleFitActual,
                tokens: &[Localized(TextKey::ShortcutTokenDoubleClick)],
            },
            ShortcutEntry {
                label: TextKey::ShortcutZoomNavigate,
                tokens: &[
                    Localized(TextKey::ShortcutTokenWheel),
                    Slash,
                    Localized(TextKey::ShortcutTokenModWheel),
                ],
            },
            ShortcutEntry {
                label: TextKey::ShortcutPanImage,
                tokens: &[Localized(TextKey::ShortcutTokenLeftDrag)],
            },
            ShortcutEntry {
                label: TextKey::ShortcutPinchToZoom,
                tokens: &[Localized(TextKey::ShortcutTokenTrackpadPinch)],
            },
            ShortcutEntry {
                label: TextKey::ShortcutQuickRename,
                tokens: &[Localized(TextKey::ShortcutTokenDoubleClickFilename)],
            },
            ShortcutEntry {
                label: TextKey::ShortcutContextMenu,
                tokens: &[Localized(TextKey::ShortcutTokenRightClick)],
            },
            ShortcutEntry {
                label: TextKey::ShortcutMiddleClickConfigurable,
                tokens: &[Localized(TextKey::ShortcutTokenMiddleClick)],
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
        let locales = [
            Locale::ZhCn,
            Locale::ZhTw,
            Locale::EnUs,
            Locale::JaJp,
            Locale::RuRu,
        ];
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
