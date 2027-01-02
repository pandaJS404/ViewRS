//! 顶栏 / 底栏工具条、缩略图胶片栏、EXIF 信息浮层与自动隐藏调度。

use std::sync::Arc;
use std::time::{Duration, Instant};

use arboard::Clipboard;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ObjectFit, ParentElement, ScrollDelta, ScrollEvent, StatefulInteractiveElement,
    Styled, StyledImage, Window, WindowControlArea, div, img, px, rgb, svg,
};

use super::ViewRsApp;
use super::theme::{TOP_BAR_HEIGHT, ThemePalette};
#[cfg(not(target_os = "macos"))]
use super::widgets::attach_titlebar_drag;
#[cfg(not(target_os = "macos"))]
use super::widgets::window_control_button;
use super::widgets::{
    build_tooltip, info_row, toolbar_divider, toolbar_icon_button, truncate_chars,
};
use crate::decoder::Rotation;
use crate::i18n::TextKey;
use crate::metadata::open_map_url;
use crate::settings::ToolbarPosition;
use crate::viewer::{FitMode, ZOOM_STEP};

impl ViewRsApp {
    pub(super) fn is_compact_window(&self) -> bool {
        // 必须基于真实窗口尺寸而非扣除顶/底栏后的 `viewport_size` 判定，
        // 否则在窗口高度 340–496px 区间内会与 `stage_size` 形成每帧来回切换的布局震荡。
        let (w, h) = self.window_size;
        (w > 0.0 && w < 500.0) || (h > 0.0 && h < 340.0)
    }

    pub(super) fn chrome_is_overlay(&self, is_fullscreen: bool) -> bool {
        is_fullscreen
            || self.frameless_fit_mode
            || self.slideshow_active
            || self.settings.toolbar_hide_secs != 0
            || self.is_compact_window()
    }

    pub(super) fn should_show_chrome(&self) -> bool {
        if self.frameless_fit_mode || self.slideshow_active {
            return false;
        }
        if self.settings.toolbar_disabled() || self.is_compact_window() {
            return self.peeking_top_bar || self.has_modal_dialog() || self.show_info;
        }
        self.chrome_visible
            || self.current_image.is_none()
            || self.has_modal_dialog()
            || self.show_info
    }

    pub(super) fn stage_size(&self, window: &Window) -> (f32, f32) {
        let size = window.viewport_size();
        if self.chrome_is_overlay(window.is_fullscreen()) {
            return (
                f32::from(size.width).max(1.0),
                f32::from(size.height).max(1.0),
            );
        }
        let top_inset = TOP_BAR_HEIGHT;
        let bottom_inset = self.bottom_stage_inset(false);
        (
            f32::from(size.width).max(1.0),
            (f32::from(size.height) - top_inset - bottom_inset).max(1.0),
        )
    }

    pub(super) fn bottom_stage_inset(&self, is_fullscreen: bool) -> f32 {
        if self.chrome_is_overlay(is_fullscreen) {
            return 0.0;
        }
        let has_bottom_bar =
            !self.files.is_empty() || self.settings.toolbar_position == ToolbarPosition::Bottom;
        let status_h = if has_bottom_bar { 40.0 } else { 0.0 };
        let filmstrip_h = if !self.files.is_empty() && self.show_filmstrip && self.files.len() >= 2
        {
            76.0
        } else {
            0.0
        };
        status_h + filmstrip_h
    }

    pub(super) fn wake_chrome(&mut self, cx: &mut Context<Self>) {
        if self.settings.toolbar_disabled() || self.frameless_fit_mode || self.slideshow_active {
            if self.chrome_visible {
                self.chrome_visible = false;
                cx.notify();
            }
            return;
        }
        let was_hidden = !self.chrome_visible;
        self.chrome_visible = true;
        if was_hidden {
            cx.notify();
        }
        if self.settings.toolbar_hide_timeout().is_none() || self.chrome_hide_timer_active {
            return;
        }
        self.chrome_hide_timer_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                let remaining = this
                    .update(cx, |app, cx| {
                        if app.settings.toolbar_disabled()
                            || app.frameless_fit_mode
                            || app.slideshow_active
                        {
                            app.chrome_visible = false;
                            app.chrome_hide_timer_active = false;
                            cx.notify();
                            return None;
                        }
                        let Some(timeout) = app.settings.toolbar_hide_timeout() else {
                            app.chrome_visible = true;
                            app.chrome_hide_timer_active = false;
                            return None;
                        };
                        if app.current_image.is_none()
                            || app.show_info
                            || app.has_modal_dialog()
                            || app.is_dragging
                            || app.chrome_hovered
                        {
                            if app.chrome_hovered {
                                app.last_activity = Instant::now();
                            }
                            return Some(Duration::from_millis(400));
                        }
                        let elapsed = app.last_activity.elapsed();
                        if elapsed >= timeout {
                            app.chrome_visible = false;
                            app.chrome_hide_timer_active = false;
                            app.chrome_wake_anchor = app.last_mouse_pos;
                            cx.notify();
                            None
                        } else {
                            Some(timeout - elapsed)
                        }
                    })
                    .ok()
                    .flatten();
                let Some(wait) = remaining else {
                    break;
                };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    pub(super) fn wake_nav_buttons(&mut self, cx: &mut Context<Self>) {
        if self.settings.nav_buttons_disabled() {
            if self.nav_buttons_visible {
                self.nav_buttons_visible = false;
                cx.notify();
            }
            return;
        }
        if self.files.len() <= 1 {
            return;
        }
        let was_hidden = !self.nav_buttons_visible;
        self.nav_buttons_visible = true;
        if was_hidden {
            cx.notify();
        }
        if self.settings.nav_buttons_hide_timeout().is_none() || self.nav_hide_timer_active {
            return;
        }
        self.nav_hide_timer_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                let remaining = this
                    .update(cx, |app, cx| {
                        if app.settings.nav_buttons_disabled() {
                            app.nav_buttons_visible = false;
                            app.nav_hide_timer_active = false;
                            cx.notify();
                            return None;
                        }
                        let Some(timeout) = app.settings.nav_buttons_hide_timeout() else {
                            app.nav_buttons_visible = true;
                            app.nav_hide_timer_active = false;
                            return None;
                        };
                        if app.nav_hovered || app.is_dragging {
                            if app.nav_hovered {
                                app.last_activity = Instant::now();
                            }
                            return Some(Duration::from_millis(400));
                        }
                        let elapsed = app.last_activity.elapsed();
                        if elapsed >= timeout {
                            app.nav_buttons_visible = false;
                            app.nav_hide_timer_active = false;
                            app.chrome_wake_anchor = app.last_mouse_pos;
                            cx.notify();
                            None
                        } else {
                            Some(timeout - elapsed)
                        }
                    })
                    .ok()
                    .flatten();
                let Some(wait) = remaining else {
                    break;
                };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    fn build_toolbar_buttons(
        &self,
        palette: ThemePalette,
        is_fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let locale = self.locale();
        let play_icon = if self.slideshow_active {
            "icons/pause.svg"
        } else {
            "icons/play.svg"
        };
        let play_tip = if self.slideshow_active {
            locale.t(TextKey::ToolbarPauseSlideshowF6)
        } else {
            locale.t(TextKey::ToolbarSlideshowF6)
        };
        let full_icon = if is_fullscreen {
            "icons/minimize.svg"
        } else {
            "icons/maximize.svg"
        };
        let full_tip = if is_fullscreen {
            locale.t(TextKey::ToolbarExitFullscreenF11)
        } else {
            locale.t(TextKey::ToolbarFullscreenF11)
        };
        #[cfg(target_os = "macos")]
        let open_tip = locale.t(TextKey::ToolbarOpenImageMac);
        #[cfg(not(target_os = "macos"))]
        let open_tip = locale.t(TextKey::ToolbarOpenImageWin);
        #[cfg(target_os = "macos")]
        let open_dir_tip = locale.t(TextKey::ToolbarOpenFolderMac);
        #[cfg(not(target_os = "macos"))]
        let open_dir_tip = locale.t(TextKey::ToolbarOpenFolderWin);
        #[cfg(target_os = "macos")]
        let copy_tip = locale.t(TextKey::ToolbarCopyImageMac);
        #[cfg(not(target_os = "macos"))]
        let copy_tip = locale.t(TextKey::ToolbarCopyImageWin);
        #[cfg(target_os = "macos")]
        let print_tip = locale.t(TextKey::ToolbarPrintMac);
        #[cfg(not(target_os = "macos"))]
        let print_tip = locale.t(TextKey::ToolbarPrintWin);
        #[cfg(target_os = "macos")]
        let edit_tip = locale.t(TextKey::ToolbarEditMac);
        #[cfg(not(target_os = "macos"))]
        let edit_tip = locale.t(TextKey::ToolbarEditWin);
        #[cfg(target_os = "macos")]
        let export_tip = locale.t(TextKey::ToolbarConvertExportMac);
        #[cfg(not(target_os = "macos"))]
        let export_tip = locale.t(TextKey::ToolbarConvertExportWin);
        #[cfg(target_os = "macos")]
        let assoc_tip = locale.t(TextKey::ToolbarSettingsMac);
        #[cfg(not(target_os = "macos"))]
        let assoc_tip = locale.t(TextKey::ToolbarSettingsWin);
        #[cfg(target_os = "macos")]
        let trash_tip = locale.t(TextKey::ToolbarDeleteMac);
        #[cfg(not(target_os = "macos"))]
        let trash_tip = locale.t(TextKey::ToolbarDeleteWin);

        let theme = self.theme;
        // 顶栏窄窗（< 820px）下自动隐藏 4 个在右键菜单/快捷键中均有入口的低频按钮，
        // 为标题栏留出宽敞的窗口拖动区域（Issue #68）。
        let compact_top_tools =
            self.window_size.0 < 820.0 && self.settings.toolbar_position == ToolbarPosition::Top;
        #[cfg_attr(target_os = "macos", allow(unused_mut))]
        let mut bar = div()
            .flex()
            .items_center()
            .h_full()
            .gap_1()
            .flex_shrink_0()
            .child(toolbar_icon_button(
                "open",
                "icons/file-image.svg",
                open_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.open_file_dialog(w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "open-dir",
                "icons/folder.svg",
                open_dir_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.open_folder_dialog(w, cx);
                }),
            ));

        if !compact_top_tools {
            bar = bar.child(toolbar_icon_button(
                "play",
                play_icon,
                play_tip,
                theme,
                palette,
                self.slideshow_active,
                cx.listener(|this, _, w, cx| {
                    this.toggle_slideshow(w, cx);
                }),
            ));
        }

        bar = bar
            .child(toolbar_divider(palette))
            .child(toolbar_icon_button(
                "rot-ccw",
                "icons/rotate-ccw.svg",
                locale.t(TextKey::ToolbarRotateLeft),
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.rotate_current(Rotation::Ccw90, w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "rot-cw",
                "icons/rotate-cw.svg",
                locale.t(TextKey::ToolbarRotateRight),
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.rotate_current(Rotation::Cw90, w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "fit",
                "icons/actual-size.svg",
                locale.t(TextKey::ToolbarCycleView),
                theme,
                palette,
                self.frameless_fit_mode || self.viewport.mode() == FitMode::ActualSize,
                cx.listener(|this, _, w, cx| {
                    this.toggle_fit_actual(w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "info",
                "icons/info.svg",
                locale.t(TextKey::ToolbarImageInfo),
                theme,
                palette,
                self.show_info,
                cx.listener(|this, _, _, cx| {
                    this.show_info = !this.show_info;
                    if this.show_info {
                        this.show_ocr_panel = false;
                        this.ensure_metadata_details_loaded();
                    }
                    cx.notify();
                }),
            ))
            .child(toolbar_divider(palette))
            .child(toolbar_icon_button(
                "copy",
                "icons/copy.svg",
                copy_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, _, cx| {
                    this.copy_current_to_clipboard(cx);
                }),
            ))
            .child(toolbar_icon_button(
                "edit",
                "icons/crop.svg",
                edit_tip,
                theme,
                palette,
                self.show_editor_dialog,
                cx.listener(|this, _, _, cx| {
                    this.open_editor_dialog(cx);
                }),
            ));

        if !compact_top_tools {
            bar = bar
                .child(toolbar_icon_button(
                    "export",
                    "icons/convert.svg",
                    export_tip,
                    theme,
                    palette,
                    self.show_export_dialog,
                    cx.listener(|this, _, _, cx| {
                        this.open_export_dialog(false, cx);
                    }),
                ))
                .child(toolbar_icon_button(
                    "print",
                    "icons/printer.svg",
                    print_tip,
                    theme,
                    palette,
                    false,
                    cx.listener(|this, _, w, cx| {
                        this.print_current(w, cx);
                    }),
                ))
                .child(toolbar_icon_button(
                    "trash",
                    "icons/trash-2.svg",
                    trash_tip,
                    theme,
                    palette,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.trash_current(cx);
                    }),
                ));
        }

        bar = bar.child(toolbar_icon_button(
            "assoc",
            "icons/settings.svg",
            assoc_tip,
            theme,
            palette,
            self.show_assoc_dialog,
            cx.listener(|this, _, _, cx| {
                this.open_assoc_dialog(cx);
            }),
        ));

        #[cfg(not(target_os = "macos"))]
        {
            bar = bar.child(toolbar_icon_button(
                "pin",
                "icons/pin.svg",
                locale.t(TextKey::ToolbarAlwaysOnTop),
                theme,
                palette,
                self.always_on_top,
                cx.listener(|this, _, _, cx| {
                    this.toggle_always_on_top(cx);
                }),
            ));
        }

        bar.child(toolbar_icon_button(
            "full",
            full_icon,
            full_tip,
            theme,
            palette,
            is_fullscreen,
            cx.listener(|this, _, w, cx| {
                this.toggle_fullscreen_clean(w, cx);
            }),
        ))
    }

    pub(super) fn render_top_bar(
        &self,
        palette: ThemePalette,
        is_fullscreen: bool,
        alpha: f32,
        overlay_slide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let show_top_tools = self.settings.toolbar_position == ToolbarPosition::Top;
        let rot_deg = (self.rotation_turns % 4) as u16 * 90;
        let active_meta = if self.loading_preview.is_some() {
            self.files.get(self.current_index).map(|path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (name, locale.t(TextKey::CommonLoading).to_owned())
            })
        } else {
            self.metadata.as_ref().map(|m| {
                let summary = if show_top_tools {
                    if rot_deg != 0 {
                        format!("{rot_deg}°")
                    } else {
                        String::new()
                    }
                } else if rot_deg != 0 {
                    format!(
                        "{}  ·  {} × {}  ·  {}  ·  {rot_deg}°",
                        m.format_label, m.width, m.height, m.file_size
                    )
                } else {
                    format!(
                        "{}  ·  {} × {}  ·  {}",
                        m.format_label, m.width, m.height, m.file_size
                    )
                };
                (m.file_name.clone(), summary)
            })
        };

        let theme = self.theme;

        #[cfg(target_os = "macos")]
        let left_pad = if is_fullscreen { px(20.0) } else { px(88.0) };
        #[cfg(not(target_os = "macos"))]
        let left_pad = px(20.0);

        #[cfg(not(target_os = "macos"))]
        let right_pad = if is_fullscreen { px(20.0) } else { px(0.0) };
        #[cfg(target_os = "macos")]
        let right_pad = px(20.0);

        let mut actions = div()
            .flex()
            .items_center()
            .h_full()
            .gap_1()
            .min_w_0()
            .overflow_hidden();

        if let Some(ref update) = self.available_update {
            let label = format!("{} v{}", locale.t(TextKey::CommonUpdate), update.version);
            actions = actions.child(
                div()
                    .id("top-bar-update-btn")
                    .tooltip(build_tooltip(
                        locale.t(TextKey::ToolbarUpdateAvailable),
                        theme,
                    ))
                    .min_h(px(24.0))
                    .py_0p5()
                    .px_2p5()
                    .mr_1()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette.accent))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_about_settings(cx);
                    }))
                    .child(label),
            );
        }

        if show_top_tools {
            actions = actions.child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .min_w_0()
                    .overflow_hidden()
                    .child(self.build_toolbar_buttons(palette, is_fullscreen, cx)),
            );
        }

        #[cfg(not(target_os = "macos"))]
        if !is_fullscreen {
            if show_top_tools {
                actions = actions.child(toolbar_divider(palette));
            }
            actions = actions.child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .flex_shrink_0()
                    .child(window_control_button(
                        "win-min",
                        "icons/minus.svg",
                        locale.t(TextKey::ToolbarMinimize),
                        theme,
                        WindowControlArea::Min,
                        palette,
                        false,
                        cx.listener(|_, _, w, _| w.minimize_window()),
                    ))
                    .child(window_control_button(
                        "win-max",
                        "icons/square.svg",
                        locale.t(TextKey::ToolbarMaximizeRestore),
                        theme,
                        WindowControlArea::Max,
                        palette,
                        false,
                        cx.listener(|_, _, w, _| w.zoom_window()),
                    ))
                    .child(window_control_button(
                        "win-close",
                        "icons/x.svg",
                        locale.t(TextKey::CommonClose),
                        theme,
                        WindowControlArea::Close,
                        palette,
                        true,
                        cx.listener(|this, _, w, _| {
                            this.save_window_state(w);
                            w.remove_window();
                        }),
                    )),
            );
        }

        let win_w = self.viewport_size.0;
        let show_top_meta = if show_top_tools {
            win_w >= 860.0
        } else {
            win_w >= 520.0
        };
        let show_top_filename = !show_top_tools || win_w >= 720.0;
        let top_offset = if overlay_slide {
            -4.0 * (1.0 - alpha)
        } else {
            0.0
        };
        #[cfg_attr(target_os = "macos", allow(unused_mut))]
        let mut top_bar = div()
            .id("top-bar")
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_chrome_hovered(*hovered, cx);
            }))
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .top(px(top_offset))
            .left_0()
            .right_0()
            .h(px(TOP_BAR_HEIGHT))
            .overflow_hidden()
            .opacity(alpha)
            .pl(left_pad)
            .pr(right_pad)
            .flex()
            .items_center()
            .gap_2()
            .bg(rgb(palette.surface_bg))
            .border_b_1()
            .border_color(rgb(palette.border_color))
            .text_xs()
            .text_color(rgb(palette.text_primary));

        #[cfg(not(target_os = "macos"))]
        {
            top_bar = top_bar.child(attach_titlebar_drag(
                div()
                    .id("app-logo")
                    .tooltip(build_tooltip("ViewRS", theme))
                    .h_full()
                    .px(px(2.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(img("app-icon.png").w(px(20.0)).h(px(20.0)).flex_shrink_0()),
                cx,
            ));
        }

        top_bar
            .child({
                let mut left = div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .h_full()
                    .gap_2p5()
                    .min_w_0()
                    .overflow_hidden();
                if let Some((file_name, meta_summary)) = active_meta {
                    if show_top_filename {
                        #[cfg(not(target_os = "macos"))]
                        {
                            left = left.child(attach_titlebar_drag(
                                div()
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .window_control_area(WindowControlArea::Drag)
                                    .child(toolbar_divider(palette)),
                                cx,
                            ));
                        }
                        left = left.child(
                            div()
                                .id("titlebar-filename")
                                .tooltip(build_tooltip(locale.t(TextKey::ToolbarRename), theme))
                                .min_w_0()
                                .px_1p5()
                                .py(px(3.0))
                                .rounded_md()
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .font_weight(FontWeight::MEDIUM)
                                .whitespace_nowrap()
                                .truncate()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, event: &MouseDownEvent, w, cx| {
                                        if event.click_count >= 2 {
                                            this.open_rename_dialog(w, cx);
                                        }
                                    }),
                                )
                                .child(file_name),
                        );
                        if show_top_meta && !meta_summary.is_empty() {
                            let meta_el = div()
                                .h_full()
                                .flex()
                                .items_center()
                                .text_color(rgb(palette.text_muted))
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .window_control_area(WindowControlArea::Drag)
                                .child(meta_summary);
                            #[cfg(target_os = "linux")]
                            let meta_el = attach_titlebar_drag(meta_el, cx);
                            #[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
                            let meta_el =
                                meta_el.on_mouse_down(MouseButton::Left, |event, window, _cx| {
                                    if event.click_count >= 2 {
                                        window.titlebar_double_click();
                                    }
                                });
                            left = left.child(meta_el);
                        }
                    }
                } else {
                    #[cfg(target_os = "macos")]
                    {
                        left = left.child(
                            div()
                                .h_full()
                                .flex()
                                .items_center()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette.text_primary))
                                .window_control_area(WindowControlArea::Drag)
                                .child("ViewRS"),
                        );
                    }
                }
                // 剩余空白区作为系统拖拽/双击区，与左侧共享弹性空间，至少保留 64px 舒适拖动区。
                let drag = div()
                    .id("titlebar-drag-region")
                    .flex_1()
                    .h_full()
                    .min_w(px(64.0))
                    .window_control_area(WindowControlArea::Drag);
                #[cfg(target_os = "linux")]
                let drag = attach_titlebar_drag(drag, cx);
                #[cfg(all(not(target_os = "linux"), not(target_os = "windows")))]
                let drag = drag.on_mouse_down(MouseButton::Left, |event, window, _cx| {
                    if event.click_count >= 2 {
                        window.titlebar_double_click();
                    }
                });
                left.child(drag)
            })
            .child(actions)
    }

    /// 幻灯片沉浸放映模式下的底部极简哑光悬浮控制胶囊（严格对齐 Gemini 双主题 `ThemePalette` 与动效规范）。
    pub(super) fn render_slideshow_hud(
        &self,
        palette: ThemePalette,
        alpha: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let theme = self.theme;
        let pause_icon = if self.slideshow_paused {
            "icons/play.svg"
        } else {
            "icons/pause.svg"
        };
        let pause_tip = if self.slideshow_paused {
            locale.t(TextKey::ToolbarResumeSlideshow)
        } else {
            locale.t(TextKey::ToolbarPauseSlideshow)
        };
        let total = self.files.len().max(1);
        let cur = (self.current_index + 1).min(total);
        let secs = self.settings.slideshow_interval_secs;
        let status_text = if self.slideshow_paused {
            format!("{cur} / {total} · {}", locale.t(TextKey::ToolbarPaused))
        } else {
            format!("{cur} / {total} · {secs}s")
        };

        let hud_btn = |id: &'static str, icon: &'static str, tip: &'static str, active: bool| {
            let mut btn = div()
                .id(id)
                .tooltip(build_tooltip(tip, theme))
                .w(px(28.0))
                .h(px(28.0))
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(svg().path(icon).size(px(14.0)).text_color(rgb(if active {
                    palette.accent
                } else {
                    palette.text_primary
                })));
            if active {
                btn = btn.bg(rgb(palette.active_bg));
            }
            btn
        };

        let slide_offset = 4.0 * (1.0 - alpha);
        let pill = div()
            .id("slideshow-hud-pill")
            .h(px(36.0))
            .px_1p5()
            .rounded_full()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .flex()
            .items_center()
            .gap_1()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_slideshow_hud_hovered(*hovered, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                hud_btn(
                    "slideshow-prev-btn",
                    "icons/chevron-left.svg",
                    locale.t(TextKey::CommonPrevious),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.step_image(-1, cx);
                })),
            )
            .child(
                hud_btn(
                    "slideshow-pause-btn",
                    pause_icon,
                    pause_tip,
                    self.slideshow_paused,
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    this.toggle_slideshow_pause(w, cx);
                })),
            )
            .child(
                hud_btn(
                    "slideshow-next-btn",
                    "icons/chevron-right.svg",
                    locale.t(TextKey::CommonNext),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.step_image(1, cx);
                })),
            )
            .child(toolbar_divider(palette))
            .child(
                div()
                    .px_1p5()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .whitespace_nowrap()
                    .child(status_text),
            )
            .child(toolbar_divider(palette))
            .child(
                hud_btn(
                    "slideshow-exit-btn",
                    "icons/x.svg",
                    locale.t(TextKey::ToolbarExitSlideshow),
                    false,
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    this.stop_slideshow(w, cx);
                })),
            );

        div()
            .absolute()
            .bottom(px(24.0 - slide_offset))
            .left_0()
            .right_0()
            .opacity(alpha)
            .flex()
            .justify_center()
            .child(pill)
    }

    pub(super) fn wake_frameless_hud(&mut self, cx: &mut Context<Self>) {
        if !self.frameless_fit_mode || self.has_modal_dialog() || self.context_menu_pos.is_some() {
            return;
        }
        let was_hidden = !self.frameless_hud_visible;
        self.frameless_hud_visible = true;
        self.last_activity = Instant::now();
        if was_hidden {
            cx.notify();
        }
        if self.frameless_hud_timer_active {
            return;
        }
        self.frameless_hud_timer_active = true;
        let timeout = Duration::from_millis(2400);
        cx.spawn(async move |this, cx| {
            loop {
                let remaining = this
                    .update(cx, |app, cx| {
                        if !app.frameless_fit_mode
                            || app.has_modal_dialog()
                            || app.context_menu_pos.is_some()
                        {
                            app.frameless_hud_visible = false;
                            app.frameless_hud_timer_active = false;
                            cx.notify();
                            return None;
                        }
                        if app.frameless_hud_hovered || app.is_dragging {
                            if app.frameless_hud_hovered {
                                app.last_activity = Instant::now();
                            }
                            return Some(Duration::from_millis(350));
                        }
                        let elapsed = app.last_activity.elapsed();
                        if elapsed >= timeout {
                            app.frameless_hud_visible = false;
                            app.frameless_hud_timer_active = false;
                            cx.notify();
                            None
                        } else {
                            Some(timeout - elapsed)
                        }
                    })
                    .ok()
                    .flatten();
                let Some(wait) = remaining else {
                    break;
                };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    pub(super) fn set_frameless_hud_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.frameless_hud_hovered = hovered;
        self.last_activity = Instant::now();
        if hovered {
            self.wake_frameless_hud(cx);
        }
    }

    pub(super) fn set_frameless_window_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if !self.frameless_fit_mode {
            self.frameless_window_hovered = false;
            return;
        }
        if hovered {
            self.frameless_window_hovered = true;
            self.wake_frameless_hud(cx);
        } else {
            // 无边框切图/旋转触发窗口尺寸重排期间，系统可能派发瞬时离焦事件；
            // 此时不立即隐藏工具栏，避免鼠标仍在窗内切图时工具栏闪没。
            if self.pending_frameless_resize
                || self
                    .frameless_suppress_snap_until
                    .is_some_and(|until| Instant::now() < until)
            {
                return;
            }
            self.frameless_window_hovered = false;
            let changed = self.frameless_hud_visible || self.frameless_hud_hovered;
            self.frameless_hud_visible = false;
            self.frameless_hud_hovered = false;
            self.frameless_hud_timer_active = false;
            if changed {
                cx.notify();
            }
        }
    }

    pub(super) fn render_frameless_hud(
        &self,
        palette: ThemePalette,
        alpha: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let theme = self.theme;
        let win_w = self.window_size.0;

        #[cfg(target_os = "macos")]
        let copy_tip = locale.t(TextKey::ToolbarCopyImageMac);
        #[cfg(not(target_os = "macos"))]
        let copy_tip = locale.t(TextKey::ToolbarCopyImageWin);

        let hud_btn = |id: &'static str, icon: &'static str, tip: &'static str, active: bool| {
            let mut btn = div()
                .id(id)
                .tooltip(build_tooltip(tip, theme))
                .w(px(28.0))
                .h(px(28.0))
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(svg().path(icon).size(px(14.0)).text_color(rgb(if active {
                    palette.accent
                } else {
                    palette.text_primary
                })));
            if active {
                btn = btn.bg(rgb(palette.active_bg));
            }
            btn
        };

        let file_title = self
            .files
            .get(self.current_index)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut pill = div()
            .id("frameless-hud-pill")
            .h(px(38.0))
            .max_w(px((win_w - 24.0).max(120.0)))
            .px_1()
            .rounded_full()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .shadow_md()
            .flex()
            .items_center()
            .gap_1()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_frameless_hud_hovered(*hovered, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation());

        if win_w >= 280.0 && !file_title.is_empty() {
            let title_max_w = (win_w - 220.0).clamp(64.0, 240.0);
            pill = pill
                .child(
                    div()
                        .id("frameless-hud-title")
                        .tooltip(build_tooltip(file_title.clone(), theme))
                        .pl_2p5()
                        .pr_1()
                        .max_w(px(title_max_w))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette.text_primary))
                        .child(file_title),
                )
                .child(
                    div()
                        .w(px(1.0))
                        .h(px(14.0))
                        .mx_0p5()
                        .flex_shrink_0()
                        .bg(rgb(palette.border_color)),
                );
        }

        #[cfg(not(target_os = "macos"))]
        {
            pill = pill.child(
                hud_btn(
                    "frameless-pin-btn",
                    "icons/pin.svg",
                    locale.t(TextKey::ToolbarAlwaysOnTop),
                    self.always_on_top,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_always_on_top(cx);
                })),
            );
        }

        #[cfg(target_os = "windows")]
        if win_w >= 235.0 {
            let opacity_active = self.frameless_opacity_pct < 100;
            let mut op_btn = div()
                .id("frameless-opacity-btn")
                .tooltip(build_tooltip(locale.t(TextKey::FramelessOpacityTip), theme))
                .h(px(28.0))
                .px_2()
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(rgb(if opacity_active {
                    palette.accent
                } else {
                    palette.text_primary
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cycle_frameless_opacity(cx);
                }))
                .child(format!("{}%", self.frameless_opacity_pct));
            if opacity_active {
                op_btn = op_btn.bg(rgb(palette.active_bg));
            }
            pill = pill.child(op_btn);
        }

        if win_w >= 200.0 {
            pill = pill.child(
                hud_btn("frameless-copy-btn", "icons/copy.svg", copy_tip, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.copy_current_to_clipboard(cx);
                    }),
                ),
            );
        }

        if win_w >= 285.0 {
            pill = pill.child(
                hud_btn(
                    "frameless-rot-cw-btn",
                    "icons/rotate-cw.svg",
                    locale.t(TextKey::ToolbarRotateRight),
                    false,
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    this.rotate_current(Rotation::Cw90, w, cx);
                })),
            );
        }

        pill = pill
            .child(
                div()
                    .w(px(1.0))
                    .h(px(14.0))
                    .mx_0p5()
                    .bg(rgb(palette.border_color)),
            )
            .child(
                hud_btn(
                    "frameless-exit-btn",
                    "icons/x.svg",
                    locale.t(TextKey::MenuExitFrameless),
                    false,
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    this.exit_frameless_fit(w, cx);
                })),
            );

        let slide_offset = 4.0 * (1.0 - alpha);
        div()
            .absolute()
            .top(px(12.0 - slide_offset))
            .left_0()
            .right_0()
            .w_full()
            .opacity(alpha)
            .flex()
            .items_center()
            .justify_center()
            .child(pill)
    }

    pub(super) fn render_bottom_progress(
        &self,
        palette: ThemePalette,
        is_fullscreen: bool,
        alpha: f32,
        overlay_slide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let win_w = self.viewport_size.0;
        let tools_at_bottom = self.settings.toolbar_position == ToolbarPosition::Bottom;
        let has_files = !self.files.is_empty();
        let total = self.files.len().max(1);
        let current = (self.current_index + 1).min(total);
        let ratio = (current as f32 / total as f32).clamp(0.0, 1.0);
        let bar_total_w = 112.0_f32;
        let fill_w = (bar_total_w * ratio).max(4.0);
        let zoom_pct = format!("{}%", self.viewport.zoom_percent());

        let status_label = if self.slideshow_active {
            if tools_at_bottom {
                format!("{} · {current}/{total}", locale.t(TextKey::ToolbarPlaying))
            } else {
                format!(
                    "{} · {current} / {total}",
                    locale.t(TextKey::ToolbarSlideshow)
                )
            }
        } else {
            format!("{current} / {total}")
        };

        let mut left_group = div()
            .flex()
            .flex_1()
            .items_center()
            .gap_2p5()
            .min_w_0()
            .overflow_hidden();

        if has_files {
            left_group = left_group.child(
                div()
                    .id("filmstrip-toggle")
                    .tooltip(build_tooltip(
                        locale.t(TextKey::ToolbarFilmstrip),
                        self.theme,
                    ))
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(move |style| {
                        style.bg(rgb(if self.show_filmstrip && self.files.len() >= 2 {
                            palette.active_bg
                        } else {
                            palette.hover_bg
                        }))
                    })
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.mark_active();
                        this.show_filmstrip = !this.show_filmstrip;
                        this.persist_settings();
                        if this.show_filmstrip && this.files.len() >= 2 {
                            this.thumb_loader.schedule(&this.files, this.current_index);
                            this.start_thumb_watcher(w, cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/images.svg")
                            .size(px(15.0))
                            .text_color(rgb(if self.show_filmstrip && self.files.len() >= 2 {
                                palette.accent
                            } else {
                                palette.text_muted
                            })),
                    ),
            );

            if tools_at_bottom {
                if win_w >= 720.0 {
                    left_group = left_group.child(
                        div()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .text_color(rgb(palette.text_muted))
                            .child(status_label.clone()),
                    );
                }
                if win_w >= 820.0 {
                    let compact_bar_w = 72.0_f32;
                    let compact_fill_w = (compact_bar_w * ratio).max(4.0);
                    left_group = left_group.child(
                        div()
                            .w(px(compact_bar_w))
                            .h(px(3.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(palette.track_bg))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(px(compact_fill_w))
                                    .rounded_full()
                                    .bg(rgb(palette.accent)),
                            ),
                    );
                }
            } else if win_w >= 580.0
                && let Some(meta) = self.metadata.as_ref()
            {
                let mut summary = format!(
                    "{}  ·  {} × {}  ·  {}",
                    meta.format_label, meta.width, meta.height, meta.file_size
                );
                let rot_deg = (self.rotation_turns % 4) as u16 * 90;
                if rot_deg != 0 {
                    summary.push_str(&format!("  ·  {rot_deg}°"));
                }
                left_group = left_group.child(
                    div()
                        .min_w_0()
                        .whitespace_nowrap()
                        .text_color(rgb(palette.text_muted))
                        .truncate()
                        .child(summary),
                );
            }
        }

        if let Some(image) = self.current_image.as_ref()
            && image.is_animated()
        {
            let frame_total = image.frame_count();
            let frame_cur = (self.anim_frame_idx % frame_total) + 1;
            let icon_path = if self.anim_playing {
                "icons/pause.svg"
            } else {
                "icons/play.svg"
            };
            let tip = if self.anim_playing {
                locale.t(TextKey::ToolbarPauseAnimation)
            } else {
                locale.t(TextKey::ToolbarPlayAnimation)
            };
            left_group = left_group.child(
                div()
                    .id("anim-toggle-btn")
                    .tooltip(build_tooltip(tip, self.theme))
                    .px_2()
                    .min_h(px(24.0))
                    .py_0p5()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_animation(cx);
                    }))
                    .child(
                        svg()
                            .path(icon_path)
                            .size(px(12.0))
                            .text_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .whitespace_nowrap()
                            .text_color(rgb(palette.text_primary))
                            .child(format!("{frame_cur}/{frame_total}")),
                    ),
            );
        }

        let center_group = if tools_at_bottom {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .min_w_0()
                .overflow_hidden()
                .child(self.build_toolbar_buttons(palette, is_fullscreen, cx))
        } else {
            let mut center = div()
                .flex()
                .items_center()
                .justify_center()
                .gap_3()
                .flex_shrink_0()
                .child(
                    div()
                        .min_w(px(48.0))
                        .flex()
                        .justify_end()
                        .whitespace_nowrap()
                        .text_color(rgb(palette.text_muted))
                        .child(status_label),
                );
            if win_w >= 460.0 {
                center = center.child(
                    div()
                        .w(px(bar_total_w))
                        .h(px(3.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(rgb(palette.track_bg))
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(px(fill_w))
                                .rounded_full()
                                .bg(rgb(palette.accent)),
                        ),
                );
            }
            center
        };

        let show_zoom_step_btns = !tools_at_bottom || win_w >= 640.0;
        let mut right_group = div()
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .justify_end();

        if has_files && self.current_image.is_some() {
            let ocr_active = self.show_ocr_panel;
            let ocr_tip = if ocr_active {
                locale.t(TextKey::ToolbarExitLiveText)
            } else {
                locale.t(TextKey::ToolbarRecognizeText)
            };
            let mut ocr_btn = div()
                .id("bottom-ocr-btn")
                .tooltip(build_tooltip(ocr_tip, self.theme))
                .w(px(28.0))
                .h(px(28.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .hover(move |style| style.bg(rgb(palette.hover_bg)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_ocr_panel(cx);
                }))
                .child(
                    svg()
                        .path("icons/scan-text.svg")
                        .size(px(15.0))
                        .flex_shrink_0()
                        .text_color(rgb(if ocr_active {
                            palette.accent
                        } else {
                            palette.text_primary
                        })),
                );
            if ocr_active {
                ocr_btn = ocr_btn.bg(rgb(palette.active_bg));
            }

            let mut zoom_bar = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .child(ocr_btn)
                .child(toolbar_divider(palette));
            if show_zoom_step_btns {
                zoom_bar = zoom_bar.child(
                    div()
                        .id("zoom-out-btn")
                        .tooltip(build_tooltip(locale.t(TextKey::ToolbarZoomOut), self.theme))
                        .w(px(28.0))
                        .h(px(28.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(palette.hover_bg)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.zoom_center(1.0 / ZOOM_STEP, w, cx);
                        }))
                        .child(
                            svg()
                                .path("icons/minus.svg")
                                .size(px(14.0))
                                .flex_shrink_0()
                                .text_color(rgb(palette.text_primary)),
                        ),
                );
            }
            zoom_bar = zoom_bar.child(
                div()
                    .id("zoom-toggle-btn")
                    .tooltip(build_tooltip(
                        locale.t(TextKey::ToolbarCycleView),
                        self.theme,
                    ))
                    .min_h(px(28.0))
                    .py_0p5()
                    .w(px(56.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .text_color(rgb(palette.text_primary))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.toggle_fit_actual(w, cx);
                    }))
                    .child(zoom_pct),
            );
            if show_zoom_step_btns {
                zoom_bar = zoom_bar.child(
                    div()
                        .id("zoom-in-btn")
                        .tooltip(build_tooltip(locale.t(TextKey::ToolbarZoomIn), self.theme))
                        .w(px(28.0))
                        .h(px(28.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(palette.hover_bg)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.zoom_center(ZOOM_STEP, w, cx);
                        }))
                        .child(
                            svg()
                                .path("icons/plus.svg")
                                .size(px(14.0))
                                .flex_shrink_0()
                                .text_color(rgb(palette.text_primary)),
                        ),
                );
            }
            right_group = right_group.child(zoom_bar);
        }

        let bottom_offset = if overlay_slide {
            -4.0 * (1.0 - alpha)
        } else {
            0.0
        };
        div()
            .id("bottom-status-bar")
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_chrome_hovered(*hovered, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(bottom_offset))
            .h(px(40.0))
            .overflow_hidden()
            .opacity(alpha)
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .bg(rgb(palette.surface_bg))
            .border_t_1()
            .border_color(rgb(palette.border_color))
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child(left_group)
            .child(center_group)
            .child(right_group)
    }

    /// 仿 macOS 临界阻尼二阶弹簧推进缩略图焦点位置（速度连续、起停柔和、连按切图自然保留惯性）。
    pub(super) fn advance_filmstrip_animation(&mut self, window: &mut Window, reduce_motion: bool) {
        const STIFFNESS: f32 = 240.0;
        const DAMPING: f32 = 31.0; // ~2 * sqrt(240)，临界阻尼无生硬过冲

        let target = self.current_index as f32;
        if reduce_motion {
            self.filmstrip_anim_pos = target;
            self.filmstrip_anim_vel = 0.0;
            self.filmstrip_anim_last_tick = None;
            return;
        }
        let delta = target - self.filmstrip_anim_pos;
        if delta.abs() < 0.0015 && self.filmstrip_anim_vel.abs() < 0.01 {
            self.filmstrip_anim_pos = target;
            self.filmstrip_anim_vel = 0.0;
            self.filmstrip_anim_last_tick = None;
            return;
        }
        // 大跨度跳转（如 Home / End 或点击远处缩略图）时收敛起点到目标 3 格内再柔和滑入。
        if delta.abs() > 4.5 {
            self.filmstrip_anim_pos = target - delta.signum() * 3.0;
            self.filmstrip_anim_vel = delta.signum() * 4.0;
        }
        let now = Instant::now();
        let total_dt = self
            .filmstrip_anim_last_tick
            .map(|t| t.elapsed().as_secs_f32().clamp(0.001, 0.04))
            .unwrap_or(1.0 / 60.0);
        self.filmstrip_anim_last_tick = Some(now);

        // 两步半隐式欧拉积分，保证 60Hz / 120Hz / 144Hz 帧率下弹簧手感完全一致。
        let substeps: usize = if total_dt > 0.012 { 2 } else { 1 };
        let step_dt = total_dt / substeps as f32;
        for _ in 0..substeps {
            let displacement = self.filmstrip_anim_pos - target;
            let accel = -STIFFNESS * displacement - DAMPING * self.filmstrip_anim_vel;
            self.filmstrip_anim_vel += accel * step_dt;
            self.filmstrip_anim_pos += self.filmstrip_anim_vel * step_dt;
        }

        if (target - self.filmstrip_anim_pos).abs() < 0.0015 && self.filmstrip_anim_vel.abs() < 0.01
        {
            self.filmstrip_anim_pos = target;
            self.filmstrip_anim_vel = 0.0;
            self.filmstrip_anim_last_tick = None;
        } else {
            window.request_animation_frame();
        }
    }

    pub(super) fn render_filmstrip(
        &self,
        palette: ThemePalette,
        alpha: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // 仿 macOS Photos 缩略图条：连续亚像素滑动轨道 + 临界阻尼弹簧 + 选中放大呼吸间距 + 边缘淡入淡出。
        const NORMAL_W: f32 = 36.0;
        const NORMAL_H: f32 = 38.0;
        const ACTIVE_W: f32 = 64.0;
        const ACTIVE_H: f32 = 52.0;
        const ACTIVE_BREATHE_MX: f32 = 6.0;
        const THUMB_GAP: f32 = 4.0;
        const STRIP_PAD_X: f32 = 10.0;
        const INNER_H: f32 = 62.0;
        const ACTIVE_EXTRA_W: f32 = (ACTIVE_W - NORMAL_W) + ACTIVE_BREATHE_MX * 2.0;

        let total = self.files.len();
        let max_strip_w = (self.viewport_size.0 - 64.0).clamp(240.0, 860.0);
        let max_for_window = (((max_strip_w - STRIP_PAD_X * 2.0 - ACTIVE_EXTRA_W + THUMB_GAP)
            / (NORMAL_W + THUMB_GAP))
            .floor() as usize)
            .max(3);
        let configured = usize::from(self.settings.filmstrip_count.clamp(3, 25));
        let visible_count = configured.min(max_for_window).min(total).max(1);

        let inner_w = visible_count as f32 * NORMAL_W
            + visible_count.saturating_sub(1) as f32 * THUMB_GAP
            + ACTIVE_EXTRA_W;

        // 连续相机焦点（两端贴边锁定，中间段与弹簧焦点完全同步亚像素滑动，彻底消除整数跳格）。
        let (render_start, render_end, cam_pos) = if total <= visible_count {
            (0, total, (total as f32 - 1.0) * 0.5)
        } else {
            let half = (visible_count as f32 - 1.0) * 0.5;
            let cam = self
                .filmstrip_anim_pos
                .clamp(half, (total as f32 - 1.0) - half);
            let overscan = (visible_count / 2) + 3;
            let s = (cam.floor() as isize - overscan as isize).max(0) as usize;
            let e = (cam.ceil() as isize + overscan as isize + 1).min(total as isize) as usize;
            (s, e, cam)
        };

        struct SlotLayout {
            idx: usize,
            x: f32,
            center_x: f32,
            w: f32,
            h: f32,
            radius: f32,
            opacity: f32,
            focus_t: f32,
        }

        let mut slots = Vec::with_capacity(render_end.saturating_sub(render_start));
        let mut cursor_x = 0.0_f32;
        for idx in render_start..render_end {
            let dist = (idx as f32 - self.filmstrip_anim_pos).abs();
            let u = (1.0 - dist).clamp(0.0, 1.0);
            let t = u * u * (3.0 - 2.0 * u);
            let n = (1.0 - dist / 1.75).clamp(0.0, 1.0);
            let near = n * n * (3.0 - 2.0 * n);
            let neighbor_wave = (near - t).max(0.0);

            let w = NORMAL_W + (ACTIVE_W - NORMAL_W) * t;
            let h = NORMAL_H + (ACTIVE_H - NORMAL_H) * t + 3.0 * neighbor_wave;
            let side_mx = ACTIVE_BREATHE_MX * t;
            let x = cursor_x + side_mx;
            let center_x = x + w * 0.5;
            cursor_x += w + side_mx * 2.0 + THUMB_GAP;

            slots.push(SlotLayout {
                idx,
                x,
                center_x,
                w,
                h,
                radius: 4.5 + 2.5 * t,
                opacity: 0.66 + 0.16 * neighbor_wave + 0.34 * t,
                focus_t: t,
            });
        }
        let track_total_w = (cursor_x - THUMB_GAP).max(0.0);

        let track_left = if total <= visible_count {
            (inner_w - track_total_w) * 0.5
        } else {
            let lo_idx = (cam_pos.floor() as usize).clamp(render_start, render_end - 1);
            let hi_idx = (cam_pos.ceil() as usize).clamp(render_start, render_end - 1);
            let frac = (cam_pos - cam_pos.floor()).clamp(0.0, 1.0);
            let lo_cx = slots[lo_idx - render_start].center_x;
            let hi_cx = slots[hi_idx - render_start].center_x;
            let cam_x = lo_cx + (hi_cx - lo_cx) * frac;
            (inner_w * 0.5 - cam_x).clamp(inner_w - track_total_w, 0.0)
        };

        let mut track = div()
            .relative()
            .w(px(inner_w))
            .h(px(INNER_H))
            .overflow_hidden();

        for slot in slots {
            let left_x = slot.x + track_left;
            let right_x = left_x + slot.w;
            if right_x <= 0.0 || left_x >= inner_w {
                continue;
            }
            let edge_fade = (right_x / (slot.w * 0.8))
                .min((inner_w - left_x) / (slot.w * 0.8))
                .clamp(0.0, 1.0);
            let final_opacity = slot.opacity * edge_fade;

            let path = &self.files[slot.idx];
            let thumb = self.thumbs.get(path).or_else(|| {
                self.cache
                    .get_rotated(path, 0)
                    .map(|d| Arc::clone(&d.render_image))
            });
            let idx = slot.idx;
            let ring_alpha = (slot.focus_t * 255.0).round().clamp(0.0, 255.0) as u32;
            let ring_color = gpui::rgba((palette.accent << 8) | ring_alpha);
            let mut item = div()
                .id(("thumb", idx))
                .absolute()
                .left(px(left_x))
                .top(px((INNER_H - slot.h) * 0.5))
                .w(px(slot.w))
                .h(px(slot.h))
                .rounded(px(slot.radius))
                .overflow_hidden()
                .cursor_pointer()
                .bg(rgb(palette.checker_bg))
                .opacity(final_opacity)
                .border_2()
                .border_color(ring_color)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.jump_to_index(idx, cx);
                }));

            if slot.focus_t > 0.5 {
                item = item.shadow_md();
            } else {
                let hover_border = palette.text_primary;
                item = item.shadow_sm().hover(move |s| {
                    s.opacity(1.0)
                        .border_color(gpui::rgba((hover_border << 8) | 0xcc))
                });
            }

            if let Some(render_image) = thumb {
                item = item.child(img(render_image).size_full().object_fit(ObjectFit::Cover));
            } else {
                // 未加载或因超大图保护（>48 MP / >64 MiB）跳过的占位格，居中显示极淡线框图标避免误以为卡死。
                item = item.flex().items_center().justify_center().child(
                    svg()
                        .path("icons/file-image.svg")
                        .size(px(14.0))
                        .text_color(gpui::rgba((palette.text_muted << 8) | 0x58)),
                );
            }

            track = track.child(item);
        }

        div()
            .id("filmstrip")
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_chrome_hovered(*hovered, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let dy = match event.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 40.0,
                };
                if dy > f32::EPSILON {
                    this.step_image(-1, cx);
                } else if dy < -f32::EPSILON {
                    this.step_image(1, cx);
                }
            }))
            .absolute()
            .bottom(px(46.0))
            .h(px(INNER_H))
            .opacity(alpha)
            .flex()
            .items_center()
            .child(track)
    }

    pub(super) fn render_info_overlay(
        &self,
        palette: ThemePalette,
        alpha: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(meta) = self.metadata.as_ref() else {
            return div().into_any_element();
        };
        let locale = self.locale();
        let vh = f32::from(window.viewport_size().height);
        let max_h = (vh - 108.0).clamp(160.0, 540.0);

        let format_display = match meta.actual_format.as_deref() {
            Some(actual)
                if !actual.eq_ignore_ascii_case(&meta.format_label)
                    && !(actual.eq_ignore_ascii_case("JPEG")
                        && meta.format_label.eq_ignore_ascii_case("JPG"))
                    && !(actual.eq_ignore_ascii_case("TIFF")
                        && meta.format_label.eq_ignore_ascii_case("TIF")) =>
            {
                locale.fmt_format_with_extension(actual, &meta.format_label)
            }
            Some(actual) => actual.to_owned(),
            None => meta.format_label.clone(),
        };

        let mut panel = div()
            .id("info-overlay")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .top(px(52.0))
            .right(px(16.0 - 6.0 * (1.0 - alpha)))
            .w(px(308.0))
            .max_h(px(max_h))
            .opacity(alpha)
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(locale.t(TextKey::CommonImageInfo)),
                    )
                    .child(
                        div()
                            .id("info-close-btn")
                            .w(px(22.0))
                            .h(px(22.0))
                            .rounded_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_info = false;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(12.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(info_row(
                locale.t(TextKey::InfoFile),
                &meta.file_name,
                palette,
            ))
            .child(info_row(
                locale.t(TextKey::InfoDimensions),
                &format!("{} × {} px", meta.width, meta.height),
                palette,
            ))
            .child(info_row(
                locale.t(TextKey::InfoSize),
                &meta.file_size,
                palette,
            ))
            .child(info_row(
                locale.t(TextKey::CommonFormat),
                &format_display,
                palette,
            ));

        if let Some(ref color_info) = meta.color_info {
            panel = panel.child(info_row(locale.t(TextKey::PrintColor), color_info, palette));
        }

        if let Some(ref modified_at) = meta.modified_at {
            panel = panel.child(info_row(
                locale.t(TextKey::InfoModified),
                modified_at,
                palette,
            ));
        }

        if let Some(image) = self.current_image.as_ref()
            && image.is_animated()
        {
            let frames_val = locale.fmt_frames(image.frame_count());
            panel = panel.child(info_row(
                locale.t(TextKey::InfoFrames),
                &frames_val,
                palette,
            ));
        }

        if let Some(ref camera) = meta.camera {
            panel = panel.child(info_row(locale.t(TextKey::InfoCamera), camera, palette));
        }
        if let Some(ref lens) = meta.lens {
            panel = panel.child(info_row(locale.t(TextKey::InfoLens), lens, palette));
        }
        if let Some(ref aperture) = meta.aperture {
            panel = panel.child(info_row(locale.t(TextKey::InfoAperture), aperture, palette));
        }
        if let Some(ref shutter) = meta.shutter_speed {
            panel = panel.child(info_row(locale.t(TextKey::InfoShutter), shutter, palette));
        }
        if let Some(ref iso) = meta.iso {
            panel = panel.child(info_row("ISO", iso, palette));
        }
        if let Some(ref taken_at) = meta.taken_at {
            panel = panel.child(info_row(locale.t(TextKey::InfoTaken), taken_at, palette));
        }

        let has_more_details = meta.color_space.is_some()
            || meta.focal_length.is_some()
            || meta.exposure_bias.is_some()
            || meta.white_balance.is_some()
            || meta.flash.is_some()
            || meta.metering_mode.is_some()
            || meta.dpi.is_some()
            || meta.orientation.is_some()
            || meta.software.is_some();

        if has_more_details {
            let toggle_label = if self.info_show_more {
                locale.t(TextKey::InfoHideDetails)
            } else {
                locale.t(TextKey::InfoMoreDetails)
            };
            panel = panel.child(
                div()
                    .id("info-toggle-more")
                    .mt_1()
                    .py_0p5()
                    .self_start()
                    .text_color(rgb(palette.accent))
                    .cursor_pointer()
                    .hover(move |s| s.opacity(0.85))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.info_show_more = !this.info_show_more;
                        cx.notify();
                    }))
                    .child(toggle_label),
            );

            if self.info_show_more {
                if let Some(ref cs) = meta.color_space {
                    panel = panel.child(info_row(locale.t(TextKey::InfoColorSpace), cs, palette));
                }
                if let Some(ref fl) = meta.focal_length {
                    panel = panel.child(info_row(locale.t(TextKey::InfoFocalLength), fl, palette));
                }
                if let Some(ref eb) = meta.exposure_bias {
                    panel = panel.child(info_row(locale.t(TextKey::InfoExposureBias), eb, palette));
                }
                if let Some(ref wb) = meta.white_balance {
                    panel = panel.child(info_row(locale.t(TextKey::InfoWhiteBalance), wb, palette));
                }
                if let Some(ref fls) = meta.flash {
                    panel = panel.child(info_row(locale.t(TextKey::InfoFlash), fls, palette));
                }
                if let Some(ref mm) = meta.metering_mode {
                    panel = panel.child(info_row(locale.t(TextKey::InfoMetering), mm, palette));
                }
                if let Some(ref dpi) = meta.dpi {
                    panel = panel.child(info_row(locale.t(TextKey::InfoDpi), dpi, palette));
                }
                if let Some(ref orientation) = meta.orientation {
                    panel = panel.child(info_row(
                        locale.t(TextKey::PrintOrientation),
                        orientation,
                        palette,
                    ));
                }
                if let Some(ref software) = meta.software {
                    panel =
                        panel.child(info_row(locale.t(TextKey::InfoSoftware), software, palette));
                }
            }
        }

        if let Some(ref gps) = meta.gps {
            let coords = gps.formatted_coords();
            let map_url = gps.map_url();
            panel = panel
                .child(div().h(px(1.0)).my_1().bg(rgb(palette.border_color)))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(locale.t(TextKey::InfoGpsLocation)),
                )
                .child(info_row(locale.t(TextKey::InfoCoords), &coords, palette));
            if let Some(alt) = gps.altitude_m {
                panel = panel.child(info_row(
                    locale.t(TextKey::InfoAltitude),
                    &format!("{alt:.1} m"),
                    palette,
                ));
            }
            panel = panel.child(
                div()
                    .id("open-gps-map-btn")
                    .mt_1()
                    .px_3()
                    .py_1()
                    .self_start()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .text_color(rgb(palette.accent))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(
                        cx.listener(move |this, _, _, cx| match open_map_url(&map_url) {
                            Ok(()) => {
                                let loc = this.locale();
                                this.show_toast(loc.t(TextKey::InfoOpenedMap), false, cx);
                            }
                            Err(err) => this.show_toast(err, true, cx),
                        }),
                    )
                    .child(locale.t(TextKey::InfoOpenInMaps)),
            );
        }

        if let Some(ref ai) = meta.ai {
            panel = panel
                .child(div().h(px(1.0)).my_1().bg(rgb(palette.border_color)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(locale.t(TextKey::InfoAiGeneration)),
                        )
                        .child(
                            div()
                                .px_2()
                                .py(px(2.0))
                                .rounded_md()
                                .bg(rgb(palette.hover_bg))
                                .text_color(rgb(palette.accent))
                                .child(ai.source.clone()),
                        ),
                );
            if let Some(ref prompt) = ai.prompt {
                let full_prompt = prompt.clone();
                let display_prompt = truncate_chars(prompt, 320);
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_color(rgb(palette.text_muted))
                                        .child(locale.t(TextKey::InfoPrompt)),
                                )
                                .child(
                                    div()
                                        .id("copy-ai-prompt-btn")
                                        .px_2()
                                        .py(px(1.0))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(rgb(palette.border_color))
                                        .text_color(rgb(palette.accent))
                                        .cursor_pointer()
                                        .hover(move |style| style.bg(rgb(palette.hover_bg)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let loc = this.locale();
                                            match Clipboard::new()
                                                .and_then(|mut cb| cb.set_text(full_prompt.clone()))
                                            {
                                                Ok(()) => this.show_toast(
                                                    loc.t(TextKey::InfoPromptCopied),
                                                    false,
                                                    cx,
                                                ),
                                                Err(err) => {
                                                    let msg = loc.fmt_copy_failed(&err);
                                                    this.show_toast(msg, true, cx);
                                                }
                                            }
                                        }))
                                        .child(locale.t(TextKey::CommonCopy)),
                                ),
                        )
                        .child(
                            div()
                                .p_2()
                                .rounded_md()
                                .bg(rgb(palette.canvas_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .text_color(rgb(palette.text_primary))
                                .child(display_prompt),
                        ),
                );
            }
            if let Some(ref neg) = ai.negative_prompt {
                let display_neg = truncate_chars(neg, 220);
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_color(rgb(palette.text_muted))
                                .child(locale.t(TextKey::InfoNegativePrompt)),
                        )
                        .child(
                            div()
                                .p_2()
                                .rounded_md()
                                .bg(rgb(palette.canvas_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .text_color(rgb(palette.text_muted))
                                .child(display_neg),
                        ),
                );
            }
            if !ai.details.is_empty() {
                for (kind, value) in &ai.details {
                    let label = match kind {
                        crate::metadata::AiFieldKind::Model => locale.t(TextKey::InfoModel),
                        crate::metadata::AiFieldKind::Type => locale.t(TextKey::InfoType),
                        crate::metadata::AiFieldKind::Service => locale.t(TextKey::InfoService),
                        crate::metadata::AiFieldKind::Time => locale.t(TextKey::InfoTime),
                    };
                    let display_value = match kind {
                        crate::metadata::AiFieldKind::Type => match value.as_str() {
                            "AI 生成媒体" => locale.t(TextKey::InfoAiGenerated).to_owned(),
                            "AI 合成媒体" => locale.t(TextKey::InfoAiComposite).to_owned(),
                            "AI 增强媒体" => locale.t(TextKey::InfoAiEnhanced).to_owned(),
                            "算法生成媒体" => {
                                locale.t(TextKey::InfoAlgorithmicMedia).to_owned()
                            }
                            _ => value.clone(),
                        },
                        _ => value.clone(),
                    };
                    panel = panel.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(rgb(palette.text_muted))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(rgb(palette.text_primary))
                                    .child(display_value),
                            ),
                    );
                }
            }
            if let Some(ref params) = ai.params {
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_color(rgb(palette.text_muted))
                                .child(locale.t(TextKey::InfoParameters)),
                        )
                        .child(
                            div()
                                .text_color(rgb(palette.text_primary))
                                .child(truncate_chars(params, 260)),
                        ),
                );
            }
        }

        panel.into_any_element()
    }
}
