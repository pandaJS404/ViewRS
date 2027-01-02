//! 画布右键上下文菜单（0ms 瞬出、4 语言适配、自动钳制在窗口可见区域内）。

use std::path::Path;
use std::process::Command;

use gpui::{
    ClickEvent, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, Window, div, px, rgb, svg,
};

use super::ViewRsApp;
use super::theme::ThemePalette;
use super::widgets::build_tooltip;
use crate::decoder::Rotation;
use crate::i18n::TextKey;
use crate::wallpaper::{self, WallpaperError, WallpaperTarget};

type MenuClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static>;

impl ViewRsApp {
    pub(super) fn open_context_menu(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        self.mark_active();
        self.context_menu_pos = Some(pos);
        self.context_menu_wallpaper_open = false;
        self.context_menu_wallpaper_gen = self.context_menu_wallpaper_gen.wrapping_add(1);
        cx.notify();
    }

    pub(super) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        self.context_menu_wallpaper_open = false;
        self.context_menu_wallpaper_gen = self.context_menu_wallpaper_gen.wrapping_add(1);
        if self.context_menu_pos.take().is_some() {
            cx.notify();
        }
    }

    /// 鼠标离开「设为壁纸」主项或二级菜单时延时收起（防斜向移动或跨边缘间隙闪退）。
    fn schedule_wallpaper_submenu_close(&mut self, cx: &mut Context<Self>) {
        self.context_menu_wallpaper_gen = self.context_menu_wallpaper_gen.wrapping_add(1);
        let close_gen = self.context_menu_wallpaper_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(260))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.context_menu_wallpaper_gen == close_gen && app.context_menu_wallpaper_open {
                    app.context_menu_wallpaper_open = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 在后台线程将当前图片设为桌面壁纸或锁屏壁纸，避免转码或系统接口阻塞 UI。
    fn set_wallpaper_current(&mut self, target: WallpaperTarget, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let task = cx
            .background_executor()
            .spawn(async move { wallpaper::set_wallpaper(&path, target) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                let locale = app.locale();
                match result {
                    Ok(()) => {
                        let key = match target {
                            WallpaperTarget::Desktop => TextKey::WallpaperDesktopSet,
                            WallpaperTarget::LockScreen => TextKey::WallpaperLockScreenSet,
                        };
                        app.show_toast(locale.t(key), false, cx);
                    }
                    Err(WallpaperError::Unsupported) => {
                        app.show_toast(locale.t(TextKey::WallpaperLockScreenUnsupported), true, cx);
                    }
                    Err(WallpaperError::Message(err)) => {
                        log::warn!("设置壁纸失败: {err}");
                        let msg = locale.fmt_wallpaper_failed(&err);
                        app.show_toast(msg, true, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// 唤起系统原生的「打开方式」程序选择列表来打开当前图片。
    pub(super) fn open_with_system_chooser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };

        #[cfg(target_os = "macos")]
        {
            let locale = self.locale();
            let title = locale.t(TextKey::MenuChooseApplication);
            let task = cx.background_executor().spawn(async move {
                rfd::FileDialog::new()
                    .set_title(title)
                    .set_directory("/Applications")
                    .pick_file()
            });
            cx.spawn_in(window, async move |this, cx| {
                let Some(app_path) = task.await else {
                    return;
                };
                let res = Command::new("open")
                    .arg("-a")
                    .arg(&app_path)
                    .arg(&path)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string());
                if let Err(err) = res {
                    let _ = this.update(cx, |app, cx| {
                        let msg = app.locale().fmt_open_with_failed(&err);
                        app.show_toast(msg, true, cx);
                    });
                }
            })
            .detach();
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = window;
            if let Err(err) = open_with_os_dialog(&path) {
                let msg = self.locale().fmt_open_with_dialog_failed(&err);
                self.show_toast(msg, true, cx);
            }
        }
    }

    fn reveal_current_in_file_manager(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        if let Err(err) = reveal_in_file_manager(&path) {
            let msg = self.locale().fmt_reveal_failed(&err);
            self.show_toast(msg, true, cx);
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn render_context_menu(
        &self,
        pos: Point<Pixels>,
        window: &Window,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let is_fullscreen = window.is_fullscreen();
        let has_image = self.current_image.is_some();
        let ocr_active = has_image && self.show_ocr_panel && !self.ocr_lines.is_empty();

        let menu_w = 236.0_f32;
        let rem_scale = (f32::from(window.rem_size()) / 16.0).max(1.0);
        let row_h = 28.0_f32 * rem_scale.max(1.0);
        let divider_h = 5.0_f32;
        let ocr_rows = if ocr_active {
            if self.ocr_languages.len() >= 2 { 5 } else { 4 }
        } else {
            0
        };
        let est_h = if has_image && self.frameless_fit_mode {
            let regular_rows = if cfg!(target_os = "macos") { 6 } else { 7 };
            let dividers = if ocr_active { 4 } else { 3 };
            let quick_bar_h = 34.0_f32;
            let chrome_h = 18.0_f32;
            quick_bar_h
                + ((regular_rows + ocr_rows) as f32) * row_h
                + (dividers as f32) * divider_h
                + chrome_h
        } else if has_image {
            // 顶部快捷图标栏 + 常规菜单项 + 分隔线 + 上下内边距与边框
            let regular_rows = if ocr_active { 16 } else { 17 };
            let dividers = if ocr_active { 6 } else { 5 };
            let quick_bar_h = 34.0_f32;
            let chrome_h = 18.0_f32;
            quick_bar_h
                + ((regular_rows + ocr_rows) as f32) * row_h
                + (dividers as f32) * divider_h
                + chrome_h
        } else {
            3.0_f32 * row_h + divider_h + 18.0_f32
        };
        let vp = window.viewport_size();
        let vw = f32::from(vp.width).max(menu_w + 16.0);
        let vh = f32::from(vp.height);
        let left = f32::from(pos.x).clamp(8.0, (vw - menu_w - 8.0).max(8.0));
        let preferred_top = if f32::from(pos.y) + est_h + 8.0 > vh {
            f32::from(pos.y) - est_h
        } else {
            f32::from(pos.y)
        };
        let top = preferred_top.clamp(8.0, (vh - est_h - 8.0).max(8.0));

        let divider = || {
            div()
                .h(px(1.0))
                .my_0p5()
                .mx_2()
                .bg(rgb(palette.border_color))
        };

        let menu_item = |id: &'static str,
                         icon: &'static str,
                         label: &str,
                         shortcut: &'static str,
                         danger: bool,
                         on_click: MenuClickHandler| {
            let fg = if danger {
                0xe57373
            } else {
                palette.text_primary
            };
            let icon_fg = if danger { 0xe57373 } else { palette.text_muted };
            let mut row = div()
                .id(id)
                .min_h(px(28.0))
                .py_0p5()
                .mx_1p5()
                .px_2p5()
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(on_click)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .min_w_0()
                        .child(svg().path(icon).size(px(14.0)).text_color(rgb(icon_fg)))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(fg))
                                .whitespace_nowrap()
                                .truncate()
                                .child(label.to_owned()),
                        ),
                );
            if !shortcut.is_empty() {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .flex_shrink_0()
                        .child(shortcut),
                );
            }
            row
        };

        #[cfg(target_os = "macos")]
        let (k_open, k_open_dir, k_edit, k_ext, k_export, k_print, k_trash, k_settings) =
            ("⌘O", "⇧⌘O", "⌘E", "⌥E", "⌘S", "⌘P", "⌫", "⌘,");
        #[cfg(not(target_os = "macos"))]
        let (k_open, k_open_dir, k_edit, k_ext, k_export, k_print, k_trash, k_settings) = (
            "Ctrl+O",
            "Ctrl+Shift+O",
            "Ctrl+E",
            "Alt+E",
            "Ctrl+S",
            "Ctrl+P",
            "Del",
            "Ctrl+,",
        );
        #[cfg(target_os = "macos")]
        let (k_copy, k_select_all) = ("⌘C", "⌘A");
        #[cfg(not(target_os = "macos"))]
        let (k_copy, k_select_all) = ("Ctrl+C", "Ctrl+A");
        #[cfg(target_os = "macos")]
        let copy_tip = locale.t(TextKey::MenuCopyImageMac);
        #[cfg(not(target_os = "macos"))]
        let copy_tip = locale.t(TextKey::MenuCopyImageWin);
        let theme = self.theme;
        let quick_icon_btn = |id: &'static str,
                              icon: &'static str,
                              tip: &'static str,
                              on_click: MenuClickHandler| {
            div()
                .id(id)
                .tooltip(build_tooltip(tip, theme))
                .flex_1()
                .min_h(px(32.0))
                .py_0p5()
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(on_click)
                .child(
                    svg()
                        .path(icon)
                        .size(px(15.0))
                        .text_color(rgb(palette.text_primary)),
                )
        };

        let mut panel = div()
            .id("context-menu-panel")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(menu_w))
            .py_1p5()
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .shadow_lg()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation());

        if ocr_active {
            let has_sel = self.has_ocr_selection_to_copy();
            let copy_text_label = if has_sel {
                locale.t(TextKey::MenuCopyText)
            } else {
                locale.t(TextKey::MenuCopyAllText)
            };
            let copy_shortcut = if has_sel { k_copy } else { "" };
            let join_label = if self.ocr_single_line_copy {
                locale.t(TextKey::MenuCopyWithLineBreaks)
            } else {
                locale.t(TextKey::MenuCopyAsSingleLine)
            };

            panel = panel
                .child(menu_item(
                    "ctx-ocr-copy",
                    "icons/copy.svg",
                    copy_text_label,
                    copy_shortcut,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.copy_ocr_selection_or_all(cx);
                    })),
                ))
                .child(menu_item(
                    "ctx-ocr-select-all",
                    "icons/check-square.svg",
                    locale.t(TextKey::MenuSelectAllText),
                    k_select_all,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.select_all_ocr_text(cx);
                    })),
                ))
                .child(menu_item(
                    "ctx-ocr-join-mode",
                    "icons/wrap-text.svg",
                    join_label,
                    "",
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.ocr_single_line_copy = !this.ocr_single_line_copy;
                        let msg = if this.ocr_single_line_copy {
                            this.locale().t(TextKey::MenuSwitchedSingleLineCopy)
                        } else {
                            this.locale().t(TextKey::MenuSwitchedMultiLineCopy)
                        };
                        this.show_toast(msg, false, cx);
                    })),
                ));

            if self.ocr_languages.len() >= 2 {
                let lang_cur = self
                    .ocr_selected_lang
                    .as_deref()
                    .unwrap_or_else(|| locale.t(TextKey::CommonAuto));
                let lang_label = locale.fmt_ocr_language(lang_cur);
                panel = panel.child(menu_item(
                    "ctx-ocr-lang",
                    "icons/globe.svg",
                    &lang_label,
                    "",
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.cycle_ocr_language(cx);
                    })),
                ));
            }

            panel = panel
                .child(menu_item(
                    "ctx-ocr-exit",
                    "icons/x.svg",
                    locale.t(TextKey::MenuExitLiveText),
                    "Esc",
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.close_ocr_panel(cx);
                    })),
                ))
                .child(divider());
        }

        if has_image {
            let frameless_label = if self.frameless_fit_mode {
                locale.t(TextKey::MenuExitFrameless)
            } else {
                locale.t(TextKey::MenuFramelessFit)
            };
            let full_label = if is_fullscreen {
                locale.t(TextKey::MenuExitFullscreen)
            } else {
                locale.t(TextKey::CommonFullscreen)
            };
            #[cfg(target_os = "macos")]
            let reveal_label = locale.t(TextKey::MenuRevealInFinder);
            #[cfg(target_os = "windows")]
            let reveal_label = locale.t(TextKey::MenuShowInExplorer);
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let reveal_label = locale.t(TextKey::MenuShowInFolder);

            if self.frameless_fit_mode {
                let frameless_quick_bar = div()
                    .mx_1p5()
                    .px_0p5()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(quick_icon_btn(
                        "ctx-quick-copy",
                        "icons/copy.svg",
                        copy_tip,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.copy_current_to_clipboard(cx);
                        })),
                    ))
                    .child(quick_icon_btn(
                        "ctx-quick-rot-ccw",
                        "icons/rotate-ccw.svg",
                        locale.t(TextKey::MenuRotateLeft90),
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.rotate_current(Rotation::Ccw90, w, cx);
                        })),
                    ))
                    .child(quick_icon_btn(
                        "ctx-quick-rot-cw",
                        "icons/rotate-cw.svg",
                        locale.t(TextKey::MenuRotateRight90),
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.rotate_current(Rotation::Cw90, w, cx);
                        })),
                    ));

                panel = panel
                    .child(frameless_quick_bar)
                    .child(divider())
                    .child(menu_item(
                        "ctx-frameless",
                        "icons/frameless.svg",
                        frameless_label,
                        "3",
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.toggle_frameless_fit(w, cx);
                        })),
                    ));
                #[cfg(not(target_os = "macos"))]
                {
                    panel = panel.child(menu_item(
                        "ctx-frameless-pin",
                        "icons/pin.svg",
                        locale.t(TextKey::ToolbarAlwaysOnTop),
                        "P",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.toggle_always_on_top(cx);
                        })),
                    ));
                }
                panel = panel.child(divider()).child(menu_item(
                    "ctx-info",
                    "icons/info.svg",
                    locale.t(TextKey::CommonImageInfo),
                    "I",
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.mark_active();
                        this.show_info = !this.show_info;
                        if this.show_info {
                            this.show_ocr_panel = false;
                            this.ensure_metadata_details_loaded();
                        }
                        cx.notify();
                    })),
                ));
                if !ocr_active {
                    panel = panel.child(menu_item(
                        "ctx-ocr",
                        "icons/scan-text.svg",
                        locale.t(TextKey::OcrRecognizeText),
                        "O",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.toggle_ocr_panel(cx);
                        })),
                    ));
                }
                panel = panel
                    .child(menu_item(
                        "ctx-edit",
                        "icons/crop.svg",
                        locale.t(TextKey::MenuEdit),
                        k_edit,
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.open_editor_dialog(cx);
                        })),
                    ))
                    .child(divider())
                    .child(menu_item(
                        "ctx-reveal",
                        "icons/folder.svg",
                        reveal_label,
                        "",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.reveal_current_in_file_manager(cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-settings",
                        "icons/settings.svg",
                        locale.t(TextKey::MenuSettings),
                        k_settings,
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.open_assoc_dialog(cx);
                        })),
                    ));
            } else {
                let quick_bar = div()
                    .mx_1p5()
                    .px_0p5()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(quick_icon_btn(
                        "ctx-quick-copy",
                        "icons/copy.svg",
                        copy_tip,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.copy_current_to_clipboard(cx);
                        })),
                    ))
                    .child(quick_icon_btn(
                        "ctx-quick-rot-ccw",
                        "icons/rotate-ccw.svg",
                        locale.t(TextKey::MenuRotateLeft90),
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.rotate_current(Rotation::Ccw90, w, cx);
                        })),
                    ))
                    .child(quick_icon_btn(
                        "ctx-quick-rot-cw",
                        "icons/rotate-cw.svg",
                        locale.t(TextKey::MenuRotateRight90),
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.rotate_current(Rotation::Cw90, w, cx);
                        })),
                    ))
                    .child(quick_icon_btn(
                        "ctx-quick-fit",
                        "icons/actual-size.svg",
                        locale.t(TextKey::MenuToggleFitActual),
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            if this.viewport.mode() == crate::viewer::FitMode::ActualSize {
                                this.set_fit_window(w, cx);
                            } else {
                                this.set_actual_size(w, cx);
                            }
                        })),
                    ));

                panel = panel
                    .child(quick_bar)
                    .child(divider())
                    .child(menu_item(
                        "ctx-flip-h",
                        "icons/flip-horizontal.svg",
                        locale.t(TextKey::CommonFlipHorizontal),
                        "Shift+H",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.flip_current(true, cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-flip-v",
                        "icons/flip-vertical.svg",
                        locale.t(TextKey::CommonFlipVertical),
                        "Shift+V",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.flip_current(false, cx);
                        })),
                    ))
                    .child(divider())
                    .child(menu_item(
                        "ctx-reload",
                        "icons/refresh-cw.svg",
                        locale.t(TextKey::MenuRefresh),
                        "F5",
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.reload_current_image(w, cx, true);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-frameless",
                        "icons/frameless.svg",
                        frameless_label,
                        "3",
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.toggle_frameless_fit(w, cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-toolbar",
                        "icons/panel-top.svg",
                        if self.settings.toolbar_disabled() {
                            locale.t(TextKey::MenuShowToolbar)
                        } else {
                            locale.t(TextKey::MenuHideToolbar)
                        },
                        "H",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.toggle_toolbar(cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-fullscreen",
                        if is_fullscreen {
                            "icons/minimize.svg"
                        } else {
                            "icons/maximize.svg"
                        },
                        full_label,
                        "F11",
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.toggle_fullscreen_clean(w, cx);
                        })),
                    ))
                    .child(divider())
                    .child(menu_item(
                        "ctx-info",
                        "icons/info.svg",
                        locale.t(TextKey::CommonImageInfo),
                        "I",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.show_info = !this.show_info;
                            if this.show_info {
                                this.show_ocr_panel = false;
                                this.ensure_metadata_details_loaded();
                            }
                            cx.notify();
                        })),
                    ));
                if !ocr_active {
                    panel = panel.child(menu_item(
                        "ctx-ocr",
                        "icons/scan-text.svg",
                        locale.t(TextKey::OcrRecognizeText),
                        "O",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.toggle_ocr_panel(cx);
                        })),
                    ));
                }
                panel = panel
                    .child(menu_item(
                        "ctx-edit",
                        "icons/crop.svg",
                        locale.t(TextKey::MenuEdit),
                        k_edit,
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.open_editor_dialog(cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-external-open",
                        "icons/external-link.svg",
                        locale.t(TextKey::MenuOpenWith),
                        k_ext,
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.open_with_system_chooser(w, cx);
                        })),
                    ))
                    .child({
                        let sub_open = self.context_menu_wallpaper_open;
                        let sub_w = 188.0_f32;
                        let open_left = left + menu_w + sub_w + 8.0 > vw;
                        let trigger = div()
                            .id("ctx-wallpaper-trigger")
                            .min_h(px(28.0))
                            .py_0p5()
                            .mx_1p5()
                            .px_2p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if sub_open {
                                palette.hover_bg
                            } else {
                                palette.surface_bg
                            }))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.context_menu_wallpaper_gen =
                                        this.context_menu_wallpaper_gen.wrapping_add(1);
                                    if !this.context_menu_wallpaper_open {
                                        this.context_menu_wallpaper_open = true;
                                        cx.notify();
                                    }
                                } else {
                                    this.schedule_wallpaper_submenu_close(cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.context_menu_wallpaper_gen =
                                    this.context_menu_wallpaper_gen.wrapping_add(1);
                                this.context_menu_wallpaper_open =
                                    !this.context_menu_wallpaper_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .min_w_0()
                                    .child(
                                        svg()
                                            .path("icons/wallpaper.svg")
                                            .size(px(14.0))
                                            .text_color(rgb(palette.text_muted)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(palette.text_primary))
                                            .whitespace_nowrap()
                                            .truncate()
                                            .child(locale.t(TextKey::MenuSetWallpaper)),
                                    ),
                            )
                            .child(
                                svg()
                                    .path("icons/chevron-right.svg")
                                    .size(px(12.0))
                                    .text_color(rgb(palette.text_muted)),
                            );

                        let mut wrapper = div().id("ctx-wallpaper-row").relative().child(trigger);

                        if sub_open {
                            let submenu = div()
                                .id("ctx-wallpaper-submenu")
                                .w(px(sub_w))
                                .py_1p5()
                                .rounded_xl()
                                .bg(rgb(palette.surface_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                                .child(
                                    menu_item(
                                        "ctx-wallpaper-desktop",
                                        "icons/monitor.svg",
                                        locale.t(TextKey::MenuSetDesktopWallpaper),
                                        "",
                                        false,
                                        Box::new(cx.listener(|this, _, _, cx| {
                                            this.close_context_menu(cx);
                                            this.set_wallpaper_current(
                                                WallpaperTarget::Desktop,
                                                cx,
                                            );
                                        })),
                                    )
                                    .on_hover(cx.listener(
                                        |this, hovered: &bool, _, _| {
                                            if *hovered {
                                                this.context_menu_wallpaper_gen =
                                                    this.context_menu_wallpaper_gen.wrapping_add(1);
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    menu_item(
                                        "ctx-wallpaper-lock",
                                        "icons/lock.svg",
                                        locale.t(TextKey::MenuSetLockScreenWallpaper),
                                        "",
                                        false,
                                        Box::new(cx.listener(|this, _, _, cx| {
                                            this.close_context_menu(cx);
                                            this.set_wallpaper_current(
                                                WallpaperTarget::LockScreen,
                                                cx,
                                            );
                                        })),
                                    )
                                    .on_hover(cx.listener(
                                        |this, hovered: &bool, _, _| {
                                            if *hovered {
                                                this.context_menu_wallpaper_gen =
                                                    this.context_menu_wallpaper_gen.wrapping_add(1);
                                            }
                                        },
                                    )),
                                );
                            // 外层加 16px 重叠透明悬停桥接区，并在 hover + mouse_move 时持续保活。
                            let bridge = div()
                                .id("ctx-wallpaper-submenu-bridge")
                                .absolute()
                                .top(px(-8.0))
                                .on_mouse_move(cx.listener(|this, _, _, _| {
                                    this.context_menu_wallpaper_gen =
                                        this.context_menu_wallpaper_gen.wrapping_add(1);
                                }))
                                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                    if *hovered {
                                        this.context_menu_wallpaper_gen =
                                            this.context_menu_wallpaper_gen.wrapping_add(1);
                                    } else {
                                        this.schedule_wallpaper_submenu_close(cx);
                                    }
                                }))
                                .child(submenu);
                            let bridge = if open_left {
                                bridge.left(px(-sub_w - 4.0)).pr(px(16.0))
                            } else {
                                bridge.left(px(menu_w - 14.0)).pl(px(16.0))
                            };
                            wrapper = wrapper.child(bridge);
                        }
                        wrapper
                    })
                    .child(menu_item(
                        "ctx-export",
                        "icons/convert.svg",
                        locale.t(TextKey::MenuConvertExport),
                        k_export,
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.open_export_dialog(false, cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-print",
                        "icons/printer.svg",
                        locale.t(TextKey::MenuPrint),
                        k_print,
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.print_current(w, cx);
                        })),
                    ))
                    .child(divider())
                    .child(menu_item(
                        "ctx-reveal",
                        "icons/folder.svg",
                        reveal_label,
                        "",
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.reveal_current_in_file_manager(cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-rename",
                        "icons/pencil.svg",
                        locale.t(TextKey::MenuRename),
                        "F2",
                        false,
                        Box::new(cx.listener(|this, _, w, cx| {
                            this.close_context_menu(cx);
                            this.open_rename_dialog(w, cx);
                        })),
                    ))
                    .child(menu_item(
                        "ctx-trash",
                        "icons/trash-2.svg",
                        locale.t(TextKey::TrashMoveToTrash),
                        k_trash,
                        true,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.trash_current(cx);
                        })),
                    ))
                    .child(divider())
                    .child(menu_item(
                        "ctx-settings",
                        "icons/settings.svg",
                        locale.t(TextKey::MenuSettings),
                        k_settings,
                        false,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.close_context_menu(cx);
                            this.open_assoc_dialog(cx);
                        })),
                    ));
            }
        } else {
            panel = panel
                .child(menu_item(
                    "ctx-open",
                    "icons/file-image.svg",
                    locale.t(TextKey::CommonOpenImageEllipsis),
                    k_open,
                    false,
                    Box::new(cx.listener(|this, _, w, cx| {
                        this.close_context_menu(cx);
                        this.open_file_dialog(w, cx);
                    })),
                ))
                .child(menu_item(
                    "ctx-open-dir",
                    "icons/folder.svg",
                    locale.t(TextKey::CommonOpenFolderEllipsis),
                    k_open_dir,
                    false,
                    Box::new(cx.listener(|this, _, w, cx| {
                        this.close_context_menu(cx);
                        this.open_folder_dialog(w, cx);
                    })),
                ))
                .child(divider())
                .child(menu_item(
                    "ctx-settings",
                    "icons/settings.svg",
                    locale.t(TextKey::MenuSettings),
                    k_settings,
                    false,
                    Box::new(cx.listener(|this, _, _, cx| {
                        this.close_context_menu(cx);
                        this.open_assoc_dialog(cx);
                    })),
                ));
        }

        div()
            .id("context-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_context_menu(event.position, cx);
                }),
            )
            .child(panel)
    }
}

/// 调用操作系统原生「打开方式」程序列表（Windows `OpenAs_RunDLL`，零 `unsafe`）。
#[cfg(not(target_os = "macos"))]
fn open_with_os_dialog(file: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let raw_path = file.to_string_lossy();
        let clean_path = raw_path.strip_prefix(r"\\?\").unwrap_or(&raw_path);
        Command::new("rundll32.exe")
            .arg("shell32.dll,OpenAs_RunDLL")
            .raw_arg(clean_path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(file)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// 在系统文件管理器中定位并选中指定文件（零 `unsafe`、无 shell 拼接）。
fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let target = path.parent().unwrap_or(path);
        Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
