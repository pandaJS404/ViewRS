//! 设置中心「外观与显示」及「浏览与播放」标签页。

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, FontWeight, InteractiveElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px, rgb, svg,
};

use super::ViewRsApp;
use super::theme::{ThemeMode, ThemePalette};
use super::widgets::{settings_cell_divider, settings_switch_pill};
use crate::i18n::{LanguagePref, TextKey};
use crate::settings::{
    FILMSTRIP_COUNT_OPTIONS, ImageOpenZoom, MiddleClickAction, NAV_BUTTONS_HIDE_OPTIONS,
    NAV_BUTTONS_OFF, SLIDESHOW_INTERVAL_OPTIONS, StartupWindowMode, TOOLBAR_HIDE_OFF,
    TOOLBAR_HIDE_OPTIONS, ToolbarPosition, ToolbarWakeMode, TransitionMode, WHEEL_ZOOM_OPTIONS,
    WheelAction,
};

impl ViewRsApp {
    pub(super) fn render_settings_appearance_tab(
        &self,
        mut content: Stateful<Div>,
        palette: ThemePalette,
        primary_fg: u32,
        is_dark: bool,
        theme_icon: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let locale = self.locale();
        let switch_pill =
            |id: &'static str,
             on: bool,
             on_toggle: fn(&mut ViewRsApp, &mut Window, &mut Context<ViewRsApp>)| {
                settings_switch_pill(id, on, palette, primary_fg, on_toggle, cx)
            };
        let cell_divider = || settings_cell_divider(palette);

        // Language chips (always show native autonyms so users can always switch back)
        let mut lang_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1();
        for (i, &pref) in LanguagePref::ALL.iter().enumerate() {
            let selected = self.settings.language == pref;
            lang_chips = lang_chips.child(
                div()
                    .id(("settings-lang", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2()
                    .whitespace_nowrap()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.language = pref;
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(pref.chip_label(locale)),
            );
        }

        // Toolbar hide chips (unified for windowed & fullscreen)
        let mut toolbar_hide_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1p5();
        for (i, &secs) in TOOLBAR_HIDE_OPTIONS.iter().enumerate() {
            let selected = self.settings.toolbar_hide_secs == secs;
            let label = if secs == TOOLBAR_HIDE_OFF {
                locale.t(TextKey::CommonHide).to_owned()
            } else if secs == 0 {
                locale.t(TextKey::CommonAlways).to_owned()
            } else {
                locale.secs_label(secs)
            };
            toolbar_hide_chips = toolbar_hide_chips.child(
                div()
                    .id(("settings-toolbarhide", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.toolbar_hide_secs = secs;
                        if secs == TOOLBAR_HIDE_OFF {
                            this.chrome_visible = false;
                            this.peeking_top_bar = false;
                        } else {
                            this.peeking_top_bar = false;
                            this.chrome_visible = true;
                            if secs > 0 {
                                this.wake_chrome(cx);
                            }
                        }
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        // Nav buttons hide chips
        let mut nav_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1p5();
        for (i, &secs) in NAV_BUTTONS_HIDE_OPTIONS.iter().enumerate() {
            let selected = self.settings.nav_buttons_hide_secs == secs;
            let label = if secs == NAV_BUTTONS_OFF {
                locale.t(TextKey::CommonHide).to_owned()
            } else if secs == 0 {
                locale.t(TextKey::CommonAlways).to_owned()
            } else {
                locale.secs_label(secs)
            };
            nav_chips = nav_chips.child(
                div()
                    .id(("settings-navhide", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.nav_buttons_hide_secs = secs;
                        this.nav_buttons_visible = secs == 0;
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .px_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette.text_muted))
                        .child(locale.t(TextKey::SettingsSectionAppearance)),
                )
                .child(
                    div()
                        .rounded_xl()
                        .flex_shrink_0()
                        .bg(rgb(palette.surface_bg))
                        .border_1()
                        .border_color(rgb(palette.border_color))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .flex_shrink_0()
                                        .child(
                                            svg()
                                                .path("icons/globe.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsLanguage)),
                                        ),
                                )
                                .child(lang_chips),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path(theme_icon)
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsTheme)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(palette.text_muted))
                                                .child("L"),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .p(px(2.0))
                                        .rounded_lg()
                                        .bg(rgb(palette.canvas_bg))
                                        .border_1()
                                        .border_color(rgb(palette.border_color))
                                        .child(
                                            div()
                                                .id("settings-theme-dark")
                                                .min_h(px(24.0))
                                                .py_0p5()
                                                .px_3()
                                                .rounded_md()
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .bg(rgb(if is_dark {
                                                    palette.active_bg
                                                } else {
                                                    palette.canvas_bg
                                                }))
                                                .text_xs()
                                                .font_weight(if is_dark {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(rgb(if is_dark {
                                                    palette.accent
                                                } else {
                                                    palette.text_muted
                                                }))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.theme = ThemeMode::Dark;
                                                    this.persist_settings();
                                                    cx.notify();
                                                }))
                                                .child(locale.t(TextKey::SettingsThemeDark)),
                                        )
                                        .child(
                                            div()
                                                .id("settings-theme-light")
                                                .min_h(px(24.0))
                                                .py_0p5()
                                                .px_3()
                                                .rounded_md()
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .bg(rgb(if !is_dark {
                                                    palette.active_bg
                                                } else {
                                                    palette.canvas_bg
                                                }))
                                                .text_xs()
                                                .font_weight(if !is_dark {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(rgb(if !is_dark {
                                                    palette.accent
                                                } else {
                                                    palette.text_muted
                                                }))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.theme = ThemeMode::Light;
                                                    this.persist_settings();
                                                    cx.notify();
                                                }))
                                                .child(locale.t(TextKey::SettingsThemeLight)),
                                        ),
                                ),
                        )
                        .child(cell_divider())
                        .child({
                            let cur_font = self.settings.ui_font_scale;
                            let mut font_seg = div()
                                .p(px(2.0))
                                .rounded_lg()
                                .bg(rgb(palette.canvas_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .flex()
                                .flex_wrap()
                                .gap(px(2.0));
                            for (i, scale) in
                                crate::settings::UiFontScale::ALL.into_iter().enumerate()
                            {
                                let active = cur_font == scale;
                                font_seg = font_seg.child(
                                    div()
                                        .id(("settings-font-scale", i))
                                        .min_h(px(26.0))
                                        .px_3()
                                        .py_0p5()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(rgb(if active {
                                            palette.active_bg
                                        } else {
                                            palette.canvas_bg
                                        }))
                                        .text_xs()
                                        .font_weight(if active {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(rgb(if active {
                                            palette.accent
                                        } else {
                                            palette.text_muted
                                        }))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.settings.ui_font_scale = scale;
                                            window.set_rem_size(px(scale.rem_size_px()));
                                            this.persist_settings();
                                            cx.notify();
                                        }))
                                        .child(scale.label(locale)),
                                );
                            }
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/type.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsTextSize)),
                                        ),
                                )
                                .child(font_seg)
                        })
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/grid-2x2.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsTransparencyGrid)),
                                        ),
                                )
                                .child(switch_pill(
                                    "settings-checker-toggle",
                                    self.show_checkerboard,
                                    |this, _, cx| {
                                        this.show_checkerboard = !this.show_checkerboard;
                                        this.persist_settings();
                                        cx.notify();
                                    },
                                )),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/gallery-horizontal.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::CommonFilmstrip)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(palette.text_muted))
                                                .child("G"),
                                        ),
                                )
                                .child(switch_pill(
                                    "settings-filmstrip-toggle",
                                    self.show_filmstrip,
                                    |this, w, cx| {
                                        this.show_filmstrip = !this.show_filmstrip;
                                        this.persist_settings();
                                        if this.show_filmstrip && this.files.len() >= 2 {
                                            this.thumb_loader
                                                .schedule(&this.files, this.current_index);
                                            this.start_thumb_watcher(w, cx);
                                        }
                                        cx.notify();
                                    },
                                )),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/hash.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsFilmstripCount)),
                                        ),
                                )
                                .child({
                                    let mut count_chips = div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_end()
                                        .gap_1p5();
                                    for (i, &count) in FILMSTRIP_COUNT_OPTIONS.iter().enumerate() {
                                        let selected = self.settings.filmstrip_count == count;
                                        count_chips = count_chips.child(
                                            div()
                                                .id(("settings-filmstrip-count", i))
                                                .min_h(px(26.0))
                                                .py_0p5()
                                                .px_2p5()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.border_color
                                                }))
                                                .bg(rgb(if selected {
                                                    palette.active_bg
                                                } else {
                                                    palette.canvas_bg
                                                }))
                                                .text_xs()
                                                .text_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.text_primary
                                                }))
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .hover(move |s| {
                                                    if selected {
                                                        s
                                                    } else {
                                                        s.bg(rgb(palette.hover_bg))
                                                    }
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.settings.filmstrip_count = count;
                                                    this.persist_settings();
                                                    cx.notify();
                                                }))
                                                .child(locale.count_label(count)),
                                        );
                                    }
                                    count_chips
                                }),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/panel-top.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsToolbarPosition)),
                                        ),
                                )
                                .child({
                                    let mut pos_chips = div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_end()
                                        .gap_1p5();
                                    for (i, &pos) in ToolbarPosition::ALL.iter().enumerate() {
                                        let selected = self.settings.toolbar_position == pos;
                                        pos_chips = pos_chips.child(
                                            div()
                                                .id(("settings-toolbar-pos", i))
                                                .min_h(px(26.0))
                                                .py_0p5()
                                                .px_3()
                                                .rounded_md()
                                                .cursor_pointer()
                                                .bg(rgb(if selected {
                                                    palette.active_bg
                                                } else {
                                                    palette.canvas_bg
                                                }))
                                                .border_1()
                                                .border_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.border_color
                                                }))
                                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .font_weight(if selected {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.text_primary
                                                }))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.settings.toolbar_position = pos;
                                                    this.persist_settings();
                                                    cx.notify();
                                                }))
                                                .child(pos.label(locale)),
                                        );
                                    }
                                    pos_chips
                                }),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/eye.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(
                                                    locale.t(TextKey::SettingsToolbarVisibility),
                                                ),
                                        ),
                                )
                                .child(toolbar_hide_chips),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .flex_shrink_0()
                                        .child(
                                            svg()
                                                .path("icons/mouse-pointer-click.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsWakeTrigger)),
                                        ),
                                )
                                .child({
                                    let mut wake_chips = div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_end()
                                        .gap_1p5();
                                    for (i, &mode) in ToolbarWakeMode::ALL.iter().enumerate() {
                                        let selected = self.settings.toolbar_wake_mode == mode;
                                        wake_chips = wake_chips.child(
                                            div()
                                                .id(("settings-toolbar-wake", i))
                                                .min_h(px(26.0))
                                                .py_0p5()
                                                .px_2p5()
                                                .whitespace_nowrap()
                                                .rounded_md()
                                                .cursor_pointer()
                                                .bg(rgb(if selected {
                                                    palette.active_bg
                                                } else {
                                                    palette.canvas_bg
                                                }))
                                                .border_1()
                                                .border_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.border_color
                                                }))
                                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .font_weight(if selected {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.text_primary
                                                }))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.settings.toolbar_wake_mode = mode;
                                                    this.persist_settings();
                                                    cx.notify();
                                                }))
                                                .child(mode.label(locale)),
                                        );
                                    }
                                    wake_chips
                                }),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            svg()
                                                .path("icons/move-horizontal.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsNavigationArrows)),
                                        ),
                                )
                                .child(nav_chips),
                        )
                        .child(cell_divider())
                        .child(
                            div()
                                .min_h(px(48.0))
                                .py_2()
                                .px_4()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .flex_shrink_0()
                                        .child(
                                            svg()
                                                .path("icons/app-window.svg")
                                                .size(px(15.0))
                                                .text_color(rgb(palette.text_muted)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette.text_primary))
                                                .child(locale.t(TextKey::SettingsStartupWindow)),
                                        ),
                                )
                                .child({
                                    let mut startup_chips = div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_end()
                                        .gap_1();
                                    for (i, &mode) in StartupWindowMode::ALL.iter().enumerate() {
                                        let selected = self.settings.startup_window_mode == mode;
                                        startup_chips = startup_chips.child(
                                            div()
                                                .id(("settings-startup-win", i))
                                                .min_h(px(26.0))
                                                .py_0p5()
                                                .px_2()
                                                .whitespace_nowrap()
                                                .rounded_md()
                                                .cursor_pointer()
                                                .bg(rgb(if selected {
                                                    palette.active_bg
                                                } else {
                                                    palette.canvas_bg
                                                }))
                                                .border_1()
                                                .border_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.border_color
                                                }))
                                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .font_weight(if selected {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .text_color(rgb(if selected {
                                                    palette.accent
                                                } else {
                                                    palette.text_primary
                                                }))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.settings.startup_window_mode = mode;
                                                    this.persist_settings();
                                                    cx.notify();
                                                }))
                                                .child(mode.label(locale)),
                                        );
                                    }
                                    startup_chips
                                }),
                        ),
                ),
        );
        content
    }

    pub(super) fn render_settings_browsing_tab(
        &self,
        mut content: Stateful<Div>,
        palette: ThemePalette,
        primary_fg: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let locale = self.locale();
        let switch_pill =
            |id: &'static str,
             on: bool,
             on_toggle: fn(&mut ViewRsApp, &mut Window, &mut Context<ViewRsApp>)| {
                settings_switch_pill(id, on, palette, primary_fg, on_toggle, cx)
            };
        let cell_divider = || settings_cell_divider(palette);

        // Slideshow interval chips
        let mut slide_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1p5();
        for (i, &secs) in SLIDESHOW_INTERVAL_OPTIONS.iter().enumerate() {
            let selected = self.settings.slideshow_interval_secs == secs;
            slide_chips = slide_chips.child(
                div()
                    .id(("settings-slide-sec", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.slideshow_interval_secs = secs;
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(locale.secs_label(secs)),
            );
        }

        // Initial image zoom chips
        let mut open_zoom_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1p5();
        for (i, &mode) in ImageOpenZoom::ALL.iter().enumerate() {
            let selected = self.settings.image_open_zoom == mode;
            open_zoom_chips = open_zoom_chips.child(
                div()
                    .id(("settings-open-zoom", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.image_open_zoom = mode;
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(mode.label(locale)),
            );
        }

        // Wheel zoom step chips
        let mut zoom_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1p5();
        for (i, &pct) in WHEEL_ZOOM_OPTIONS.iter().enumerate() {
            let selected = self.settings.wheel_zoom_percent == pct;
            zoom_chips = zoom_chips.child(
                div()
                    .id(("settings-zoom-step", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.wheel_zoom_percent = pct;
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(format!("{pct}%")),
            );
        }

        // Transition mode chips
        let mut trans_chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1p5();
        for (i, &mode) in TransitionMode::ALL.iter().enumerate() {
            let selected = self.settings.transition_mode == mode;
            trans_chips = trans_chips.child(
                div()
                    .id(("settings-trans-mode", i))
                    .min_h(px(26.0))
                    .py_0p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected {
                        palette.active_bg
                    } else {
                        palette.canvas_bg
                    }))
                    .border_1()
                    .border_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_primary
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.transition_mode = mode;
                        this.persist_settings();
                        cx.notify();
                    }))
                    .child(mode.label(locale)),
            );
        }

        content = content
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .px_1()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette.text_muted))
                            .child(locale.t(TextKey::SettingsSlideshow)),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .flex_shrink_0()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/timer.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsInterval)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(palette.text_muted))
                                                    .child("F6"),
                                            ),
                                    )
                                    .child(slide_chips),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/maximize.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(
                                                        locale.t(
                                                            TextKey::SettingsFullscreenSlideshow,
                                                        ),
                                                    ),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-slideshow-fullscreen-toggle",
                                        self.settings.slideshow_fullscreen,
                                        |this, _, cx| {
                                            this.settings.slideshow_fullscreen =
                                                !this.settings.slideshow_fullscreen;
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .px_1()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette.text_muted))
                            .child(locale.t(TextKey::SettingsBrowsingZoom)),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .flex_shrink_0()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .when(!cfg!(target_os = "macos"), |card| {
                                card.child(
                                    div()
                                        .min_h(px(48.0))
                                        .py_2()
                                        .px_4()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2p5()
                                                .child(
                                                    svg()
                                                        .path("icons/layers.svg")
                                                        .size(px(15.0))
                                                        .text_color(rgb(palette.text_muted)),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(rgb(palette.text_primary))
                                                        .child(
                                                            locale
                                                                .t(TextKey::SettingsSingleInstance),
                                                        ),
                                                ),
                                        )
                                        .child(switch_pill(
                                            "settings-single-instance-toggle",
                                            self.settings.single_instance,
                                            |this, _, cx| {
                                                this.settings.single_instance =
                                                    !this.settings.single_instance;
                                                this.persist_settings();
                                                cx.notify();
                                            },
                                        )),
                                )
                                .child(cell_divider())
                            })
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .flex_shrink_0()
                                            .child(
                                                svg()
                                                    .path("icons/arrow-up-down.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsSortOrder)),
                                            ),
                                    )
                                    .child({
                                        let current_field = self.settings.sort_field;
                                        let is_asc = self.settings.sort_ascending;
                                        let dropdown_open = self.show_sort_dropdown;
                                        let trigger_arrow =
                                            if dropdown_open { "▴" } else { "▾" };
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("settings-sort-dropdown-btn")
                                                    .min_h(px(28.0))
                                                    .py_0p5()
                                                    .w(px(120.0))
                                                    .px_3()
                                                    .rounded_md()
                                                    .cursor_pointer()
                                                    .bg(rgb(if dropdown_open {
                                                        palette.active_bg
                                                    } else {
                                                        palette.canvas_bg
                                                    }))
                                                    .border_1()
                                                    .border_color(rgb(if dropdown_open {
                                                        palette.accent
                                                    } else {
                                                        palette.border_color
                                                    }))
                                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(if dropdown_open {
                                                        palette.accent
                                                    } else {
                                                        palette.text_primary
                                                    }))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.show_sort_dropdown =
                                                            !this.show_sort_dropdown;
                                                        cx.notify();
                                                    }))
                                                    .child(current_field.label(locale))
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(if dropdown_open {
                                                                palette.accent
                                                            } else {
                                                                palette.text_muted
                                                            }))
                                                            .child(trigger_arrow),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .p(px(2.0))
                                                    .rounded_lg()
                                                    .bg(rgb(palette.canvas_bg))
                                                    .border_1()
                                                    .border_color(rgb(palette.border_color))
                                                    .child(
                                                        div()
                                                            .id("settings-sort-asc")
                                                            .w(px(26.0))
                                                            .h(px(22.0))
                                                            .rounded_md()
                                                            .cursor_pointer()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .bg(rgb(if is_asc {
                                                                palette.active_bg
                                                            } else {
                                                                palette.canvas_bg
                                                            }))
                                                            .text_xs()
                                                            .font_weight(if is_asc {
                                                                FontWeight::BOLD
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(rgb(if is_asc {
                                                                palette.accent
                                                            } else {
                                                                palette.text_muted
                                                            }))
                                                            .hover(move |s| {
                                                                s.bg(rgb(palette.hover_bg))
                                                            })
                                                            .on_click(cx.listener(
                                                                |this, _, window, cx| {
                                                                    this.apply_sort_setting(
                                                                        this.settings.sort_field,
                                                                        true,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child("↑"),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("settings-sort-desc")
                                                            .w(px(26.0))
                                                            .h(px(22.0))
                                                            .rounded_md()
                                                            .cursor_pointer()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .bg(rgb(if !is_asc {
                                                                palette.active_bg
                                                            } else {
                                                                palette.canvas_bg
                                                            }))
                                                            .text_xs()
                                                            .font_weight(if !is_asc {
                                                                FontWeight::BOLD
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(rgb(if !is_asc {
                                                                palette.accent
                                                            } else {
                                                                palette.text_muted
                                                            }))
                                                            .hover(move |s| {
                                                                s.bg(rgb(palette.hover_bg))
                                                            })
                                                            .on_click(cx.listener(
                                                                |this, _, window, cx| {
                                                                    this.apply_sort_setting(
                                                                        this.settings.sort_field,
                                                                        false,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child("↓"),
                                                    ),
                                            )
                                    }),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/repeat.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(
                                                        locale.t(TextKey::SettingsLoopNavigation),
                                                    ),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-loop-nav-toggle",
                                        self.settings.loop_navigation,
                                        |this, _, cx| {
                                            this.settings.loop_navigation =
                                                !this.settings.loop_navigation;
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/move.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(
                                                        locale.t(TextKey::SettingsFreeImageDrag),
                                                    ),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-free-drag-toggle",
                                        self.settings.free_drag_image,
                                        |this, _, cx| {
                                            this.settings.free_drag_image =
                                                !this.settings.free_drag_image;
                                            if !this.settings.free_drag_image
                                                && let Some(image) = this.current_image.as_ref()
                                            {
                                                let (img_w, img_h) = this.image_logical_size(image);
                                                this.viewport.clamp_pan(
                                                    img_w,
                                                    img_h,
                                                    this.viewport_size.0,
                                                    this.viewport_size.1,
                                                );
                                            }
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/mouse.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsMouseWheel)),
                                            ),
                                    )
                                    .child({
                                        let mut wheel_chips = div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_end()
                                            .gap_1p5();
                                        for (i, &act) in WheelAction::ALL.iter().enumerate() {
                                            let selected = self.settings.wheel_action == act;
                                            wheel_chips = wheel_chips.child(
                                                div()
                                                    .id(("settings-wheel-act", i))
                                                    .min_h(px(26.0))
                                                    .py_0p5()
                                                    .px_2p5()
                                                    .whitespace_nowrap()
                                                    .rounded_md()
                                                    .cursor_pointer()
                                                    .bg(rgb(if selected {
                                                        palette.active_bg
                                                    } else {
                                                        palette.canvas_bg
                                                    }))
                                                    .border_1()
                                                    .border_color(rgb(if selected {
                                                        palette.accent
                                                    } else {
                                                        palette.border_color
                                                    }))
                                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_xs()
                                                    .font_weight(if selected {
                                                        FontWeight::MEDIUM
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(rgb(if selected {
                                                        palette.accent
                                                    } else {
                                                        palette.text_primary
                                                    }))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.settings.wheel_action = act;
                                                        this.persist_settings();
                                                        cx.notify();
                                                    }))
                                                    .child(act.label(locale)),
                                            );
                                        }
                                        wheel_chips
                                    }),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .flex_shrink_0()
                                            .child(
                                                svg()
                                                    .path("icons/circle-dot.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsMiddleClick)),
                                            ),
                                    )
                                    .child({
                                        let mut mid_chips = div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_end()
                                            .gap_1p5();
                                        for (i, &act) in MiddleClickAction::ALL.iter().enumerate() {
                                            let selected = self.settings.middle_click_action == act;
                                            mid_chips = mid_chips.child(
                                                div()
                                                    .id(("settings-middle-act", i))
                                                    .min_h(px(26.0))
                                                    .py_0p5()
                                                    .px_2p5()
                                                    .whitespace_nowrap()
                                                    .rounded_md()
                                                    .cursor_pointer()
                                                    .bg(rgb(if selected {
                                                        palette.active_bg
                                                    } else {
                                                        palette.canvas_bg
                                                    }))
                                                    .border_1()
                                                    .border_color(rgb(if selected {
                                                        palette.accent
                                                    } else {
                                                        palette.border_color
                                                    }))
                                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_xs()
                                                    .font_weight(if selected {
                                                        FontWeight::MEDIUM
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(rgb(if selected {
                                                        palette.accent
                                                    } else {
                                                        palette.text_primary
                                                    }))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.settings.middle_click_action = act;
                                                        this.persist_settings();
                                                        cx.notify();
                                                    }))
                                                    .child(act.label(locale)),
                                            );
                                        }
                                        mid_chips
                                    }),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .min_w_0()
                                            .child(
                                                svg()
                                                    .path("icons/log-out.svg")
                                                    .size(px(15.0))
                                                    .flex_shrink_0()
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsEscQuit)),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-esc-quit-toggle",
                                        self.settings.esc_quit_app,
                                        |this, _, cx| {
                                            this.settings.esc_quit_app =
                                                !this.settings.esc_quit_app;
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            )
                            .when(cfg!(not(target_os = "macos")), |card| {
                                card.child(cell_divider()).child(
                                    div()
                                        .min_h(px(48.0))
                                        .py_2()
                                        .px_4()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2p5()
                                                .min_w_0()
                                                .child(
                                                    svg()
                                                        .path("icons/pin.svg")
                                                        .size(px(15.0))
                                                        .flex_shrink_0()
                                                        .text_color(rgb(palette.text_muted)),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(rgb(palette.text_primary))
                                                        .child(
                                                            locale.t(
                                                                TextKey::SettingsFramelessAutoTop,
                                                            ),
                                                        ),
                                                ),
                                        )
                                        .child(switch_pill(
                                            "settings-frameless-auto-top-toggle",
                                            self.settings.frameless_auto_top,
                                            |this, _, cx| {
                                                this.settings.frameless_auto_top =
                                                    !this.settings.frameless_auto_top;
                                                this.persist_settings();
                                                cx.notify();
                                            },
                                        )),
                                )
                            })
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/expand.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(
                                                        locale.t(TextKey::SettingsImageOpenZoom),
                                                    ),
                                            ),
                                    )
                                    .child(open_zoom_chips),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/zoom-in.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsZoomStep)),
                                            ),
                                    )
                                    .child(zoom_chips),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/sparkles.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsTransition)),
                                            ),
                                    )
                                    .child(trans_chips),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .px_1()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette.text_muted))
                            .child(locale.t(TextKey::SettingsAnimation)),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .flex_shrink_0()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/play.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(locale.t(TextKey::SettingsAutoPlay)),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-anim-auto-toggle",
                                        self.settings.anim_auto_play,
                                        |this, _, cx| {
                                            this.settings.anim_auto_play =
                                                !this.settings.anim_auto_play;
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .px_1()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette.text_muted))
                            .child(locale.t(TextKey::SettingsEditor)),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .flex_shrink_0()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                svg()
                                                    .path("icons/save.svg")
                                                    .size(px(15.0))
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(
                                                        locale
                                                            .t(TextKey::SettingsOverwriteOriginal),
                                                    ),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-editor-overwrite-toggle",
                                        self.settings.editor_overwrite_original,
                                        |this, _, cx| {
                                            this.settings.editor_overwrite_original =
                                                !this.settings.editor_overwrite_original;
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(cell_divider())
                            .child(
                                div()
                                    .min_h(px(48.0))
                                    .py_2()
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .min_w_0()
                                            .child(
                                                svg()
                                                    .path("icons/scan-text.svg")
                                                    .size(px(15.0))
                                                    .flex_shrink_0()
                                                    .text_color(rgb(palette.text_muted)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(palette.text_primary))
                                                    .child(
                                                        locale.t(TextKey::SettingsContinuousOcr),
                                                    ),
                                            ),
                                    )
                                    .child(switch_pill(
                                        "settings-ocr-continuous-toggle",
                                        self.settings.ocr_continuous_mode,
                                        |this, _, cx| {
                                            this.settings.ocr_continuous_mode =
                                                !this.settings.ocr_continuous_mode;
                                            this.persist_settings();
                                            cx.notify();
                                        },
                                    )),
                            ),
                    ),
            );
        content
    }
}
