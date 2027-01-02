//! ViewRS 根视图 Render 实现、空状态引导页与快捷键动作路由。

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Context, ExternalPaths, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, WindowControlArea, div, img,
    px, rgb, svg,
};

use super::ViewRsApp;
use super::motion::{CHROME_HIDE_MS, CHROME_REVEAL_MS, INFO_PANEL_MS};
use super::theme::{TOP_BAR_HEIGHT, ThemeMode, ThemePalette, transition_duration_ms};
use super::widgets::build_tooltip;
use crate::actions::{
    ActualSize, CloseWindow, ConfirmDialog, CopyFilePath, CopyImage, Escape, FirstImage, FitWindow,
    FlipHorizontal, FlipVertical, LastImage, NextImage, OpenAssociations, OpenEditor, OpenExport,
    OpenExternalEditor, OpenFile, OpenFolder, PrevImage, PrintImage, QuitApp, ReloadImage,
    RenameFile, RotateCcw, RotateCw, RunOcr, SelectAllText, ToggleAlwaysOnTop, ToggleAnimation,
    ToggleCheckerboard, ToggleFilmstrip, ToggleFitOrActual, ToggleFramelessFit, ToggleFullscreen,
    ToggleInfo, ToggleSlideshow, ToggleTheme, ToggleToolbar, TrashImage, ZoomIn, ZoomOut,
};
use crate::decoder::Rotation;
use crate::i18n::TextKey;
use crate::settings::{ToolbarPosition, TransitionMode};
use crate::updater;
use crate::viewer::{Viewport, ZOOM_STEP};

impl ViewRsApp {
    fn render_empty_state(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .text_color(rgb(palette.text_muted))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text_primary))
                    .child(locale.t(TextKey::ViewerDropHint)),
            )
            .child({
                let primary_fg = match self.theme {
                    ThemeMode::Dark => 0x131314,
                    ThemeMode::Light => 0xffffff,
                };
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .mt_1()
                    .child(
                        div()
                            .id("empty-open-btn")
                            .h(px(38.0))
                            .px_5()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(palette.accent))
                            .hover(move |style| style.opacity(0.9))
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(primary_fg))
                            .on_click(cx.listener(|this, _, w, cx| this.open_file_dialog(w, cx)))
                            .child(locale.t(TextKey::CommonOpenImageEllipsis)),
                    )
                    .child(
                        div()
                            .id("empty-folder-btn")
                            .h(px(38.0))
                            .px_5()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette.text_primary))
                            .on_click(cx.listener(|this, _, w, cx| this.open_folder_dialog(w, cx)))
                            .child(locale.t(TextKey::CommonOpenFolderEllipsis)),
                    )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .mt_2()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(format!("ViewRS v{}", updater::CURRENT_VERSION))
                    .child("·")
                    .child(
                        div()
                            .id("empty-assoc-btn")
                            .cursor_pointer()
                            .text_color(rgb(palette.accent))
                            .hover(move |style| style.opacity(0.8))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_assoc_dialog(cx);
                            }))
                            .child(locale.t(TextKey::CommonSettings)),
                    ),
            )
    }
}

impl Render for ViewRsApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 零锁原子检测并即时回收被淘汰的主图/缩略图 GPU 纹理，防止按住方向键狂翻时显存持续累积。
        if self.cache.has_evicted() || self.thumbs.has_evicted() {
            self.flush_evicted_textures(cx);
        }
        let win_vp = window.viewport_size();
        self.window_size = (
            f32::from(win_vp.width).max(1.0),
            f32::from(win_vp.height).max(1.0),
        );
        let locale = self.locale();
        let palette = self.theme.palette();
        let is_fullscreen = window.is_fullscreen();
        let reduce_motion = cx.reduce_motion();
        let canvas_bg = if is_fullscreen || self.slideshow_active {
            0x000000
        } else {
            palette.canvas_bg
        };

        if self.settings.toolbar_disabled() || self.frameless_fit_mode || self.slideshow_active {
            self.chrome_visible = false;
        } else if let Some(timeout) = self.settings.toolbar_hide_timeout() {
            if self.current_image.is_some()
                && !self.show_info
                && !self.show_ocr_panel
                && !self.has_modal_dialog()
                && !self.is_dragging
                && !self.chrome_hovered
                && self.last_activity.elapsed() > timeout
            {
                self.chrome_visible = false;
            } else if self.chrome_visible && !self.chrome_hide_timer_active {
                self.wake_chrome(cx);
            }
        } else {
            self.chrome_visible = true;
        }

        // 推进悬浮工具栏、翻页按钮与信息浮层的可中断非对称淡入淡出。
        let chrome_overlay = self.chrome_is_overlay(is_fullscreen);
        let want_chrome = self.should_show_chrome();
        if chrome_overlay {
            self.chrome_fade.set_target(
                if want_chrome { 1.0 } else { 0.0 },
                CHROME_REVEAL_MS,
                CHROME_HIDE_MS,
                reduce_motion,
            );
            if self.chrome_fade.advance(reduce_motion) {
                window.request_animation_frame();
            }
        } else {
            self.chrome_fade.snap(if want_chrome { 1.0 } else { 0.0 });
        }
        if !self.chrome_fade.is_visible() {
            self.chrome_hovered = false;
        }

        let nav_timeout = self.settings.nav_buttons_hide_timeout();
        let want_nav_buttons = self.files.len() > 1
            && !self.has_modal_dialog()
            && !self.frameless_fit_mode
            && !self.slideshow_active
            && !self.settings.nav_buttons_disabled()
            && (nav_timeout.is_none() || self.nav_buttons_visible);
        self.nav_fade.set_target(
            if want_nav_buttons { 1.0 } else { 0.0 },
            CHROME_REVEAL_MS,
            CHROME_HIDE_MS,
            reduce_motion,
        );
        if self.nav_fade.advance(reduce_motion) {
            window.request_animation_frame();
        }
        if !self.nav_fade.is_visible() {
            self.nav_hovered = false;
        }

        let want_slideshow_hud =
            self.slideshow_active && !self.has_modal_dialog() && self.slideshow_hud_visible;
        self.slideshow_hud_fade.set_target(
            if want_slideshow_hud { 1.0 } else { 0.0 },
            CHROME_REVEAL_MS,
            CHROME_HIDE_MS,
            reduce_motion,
        );
        if self.slideshow_hud_fade.advance(reduce_motion) {
            window.request_animation_frame();
        }
        if !self.slideshow_hud_fade.is_visible() {
            self.slideshow_hud_hovered = false;
        }

        let want_frameless_hud = self.frameless_fit_mode
            && !self.has_modal_dialog()
            && self.context_menu_pos.is_none()
            && (self.frameless_hud_visible || self.frameless_hud_hovered);
        self.frameless_hud_fade.set_target(
            if want_frameless_hud { 1.0 } else { 0.0 },
            CHROME_REVEAL_MS,
            CHROME_HIDE_MS,
            reduce_motion,
        );
        if self.frameless_hud_fade.advance(reduce_motion) {
            window.request_animation_frame();
        }
        if !self.frameless_hud_fade.is_visible() {
            self.frameless_hud_hovered = false;
        }

        let want_info = self.show_info && self.metadata.is_some();
        self.info_fade.set_target(
            if want_info { 1.0 } else { 0.0 },
            INFO_PANEL_MS,
            INFO_PANEL_MS,
            reduce_motion,
        );
        if self.info_fade.advance(reduce_motion) {
            window.request_animation_frame();
        }

        let cur_scale = window.scale_factor().max(1.0);
        let scale_changed = (cur_scale - self.display_scale_factor).abs() > 0.001;
        if scale_changed {
            self.display_scale_factor = cur_scale;
        }
        let target_rem = px(self.settings.ui_font_scale.rem_size_px());
        if (f32::from(window.rem_size()) - f32::from(target_rem)).abs() > 0.1 {
            window.set_rem_size(target_rem);
        }

        if self.pending_auto_frameless
            && self.current_image.is_some()
            && !self.frameless_fit_mode
            && !self.slideshow_active
            && !self.has_modal_dialog()
        {
            self.pending_auto_frameless = false;
            self.enter_frameless_fit(window, cx);
        }

        let mut frameless_resized_this_frame = false;
        if self.pending_frameless_resize && self.frameless_fit_mode {
            self.pending_frameless_resize = false;
            if let Some(image) = self.current_image.as_ref() {
                let (orig_w, orig_h) = self.image_logical_size(image);
                let cur = window.viewport_size();
                let (budget_w, budget_h) = self
                    .frameless_budget_size
                    .or(self.pre_frameless_size)
                    .unwrap_or((
                        f32::from(cur.width).max(1.0),
                        f32::from(cur.height).max(1.0),
                    ));
                let (target_w, target_h) =
                    Viewport::frameless_window_size(orig_w, orig_h, budget_w, budget_h);
                self.frameless_suppress_snap_until =
                    Some(Instant::now() + std::time::Duration::from_millis(220));
                self.apply_window_bounds(
                    target_w,
                    target_h,
                    false,
                    false,
                    super::viewport_input::FramelessBoundsMode::ResizeInPlace,
                    window,
                    cx,
                );
                self.viewport_size = (target_w, target_h);
                self.viewport.reset_fit(orig_w, orig_h, target_w, target_h);
                frameless_resized_this_frame = true;
            }
        }

        let is_active = window.is_window_active();
        if is_active && !self.last_window_active {
            self.check_current_file_modified(window, cx);
        }
        self.last_window_active = is_active;

        let new_size = self.stage_size(window);
        if !frameless_resized_this_frame
            && (scale_changed
                || (new_size.0 - self.viewport_size.0).abs() > 0.5
                || (new_size.1 - self.viewport_size.1).abs() > 0.5)
        {
            // 若缩放动画尚未结束就遇到窗口尺寸变更，先落地动画目标模式与倍率，避免状态卡在半路。
            if let Some(anim) = self.zoom_anim.take() {
                let (z, px_val, py_val, _) = anim.sample(true);
                self.viewport
                    .set_zoom_pan_mode(z, px_val, py_val, anim.to_mode);
            }
            self.viewport_size = new_size;
            if let Some(image) = self.current_image.as_ref() {
                let (img_w, img_h) = self.image_logical_size(image);
                self.viewport
                    .on_resize(img_w, img_h, new_size.0, new_size.1);
                if self.frameless_fit_mode
                    && self.viewport.mode() == crate::viewer::FitMode::FitWindow
                    && self
                        .frameless_suppress_snap_until
                        .is_none_or(|until| Instant::now() >= until)
                {
                    let ratio_scale =
                        (new_size.0 / img_w.max(1.0)).min(new_size.1 / img_h.max(1.0));
                    let fit_w = (img_w * ratio_scale)
                        .round()
                        .clamp(160.0, new_size.0.max(160.0));
                    let fit_h = (img_h * ratio_scale)
                        .round()
                        .clamp(96.0, new_size.1.max(96.0));
                    if (new_size.0 - fit_w).abs() > 2.0 || (new_size.1 - fit_h).abs() > 2.0 {
                        self.frameless_aspect_snap_seq =
                            self.frameless_aspect_snap_seq.wrapping_add(1);
                        let seq = self.frameless_aspect_snap_seq;
                        cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(140))
                                .await;
                            let _ = this.update_in(cx, |app, window, cx| {
                                if !app.frameless_fit_mode
                                    || app.frameless_aspect_snap_seq != seq
                                    || app.viewport.mode() != crate::viewer::FitMode::FitWindow
                                {
                                    return;
                                }
                                let Some(image) = app.current_image.as_ref() else {
                                    return;
                                };
                                let (img_w, img_h) = app.image_logical_size(image);
                                let cur = window.viewport_size();
                                let win_w = f32::from(cur.width).max(1.0);
                                let win_h = f32::from(cur.height).max(1.0);
                                let s = (win_w / img_w.max(1.0)).min(win_h / img_h.max(1.0));
                                let tw = (img_w * s).round().clamp(160.0, win_w.max(160.0));
                                let th = (img_h * s).round().clamp(96.0, win_h.max(96.0));
                                if (win_w - tw).abs() > 2.0 || (win_h - th).abs() > 2.0 {
                                    app.frameless_budget_size = Some((tw, th));
                                    app.apply_window_bounds(
                                        tw,
                                        th,
                                        false,
                                        false,
                                        super::viewport_input::FramelessBoundsMode::ResizeInPlace,
                                        window,
                                        cx,
                                    );
                                }
                            });
                        })
                        .detach();
                    }
                }
            }
        }
        if let Some(anim) = self.zoom_anim.as_ref() {
            let (z, px_val, py_val, finished) = anim.sample(reduce_motion);
            let to_mode = anim.to_mode;
            self.viewport.set_zoom_pan_mode(z, px_val, py_val, to_mode);
            if finished {
                self.zoom_anim = None;
            } else {
                window.request_animation_frame();
            }
        }
        self.maybe_upgrade_proxy_to_full(window, cx);

        let root_key_context = if self.has_modal_dialog() {
            "ViewRsModal"
        } else {
            "ViewRs"
        };

        let mut canvas = div()
            .id("viewrs-root")
            .key_context(root_key_context)
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(canvas_bg))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_frameless_window_hovered(*hovered, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFile, w, cx| {
                if !this.has_modal_dialog() {
                    this.open_file_dialog(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenFolder, w, cx| {
                if !this.has_modal_dialog() {
                    this.open_folder_dialog(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevImage, _, cx| {
                if !this.has_modal_dialog() {
                    if this.show_ocr_panel && !this.settings.ocr_continuous_mode {
                        this.move_ocr_cursor(-1, 0, false, cx);
                    } else {
                        this.step_image(-1, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &NextImage, _, cx| {
                if !this.has_modal_dialog() {
                    if this.show_ocr_panel && !this.settings.ocr_continuous_mode {
                        this.move_ocr_cursor(1, 0, false, cx);
                    } else {
                        this.step_image(1, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &FirstImage, _, cx| {
                if !this.has_modal_dialog() {
                    this.jump_to_index(0, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &LastImage, _, cx| {
                if !this.has_modal_dialog() {
                    let last = this.files.len().saturating_sub(1);
                    this.jump_to_index(last, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FitWindow, w, cx| {
                if !this.has_modal_dialog() {
                    this.set_fit_window(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ActualSize, w, cx| {
                if !this.has_modal_dialog() {
                    this.set_actual_size(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFitOrActual, w, cx| {
                if !this.has_modal_dialog() {
                    this.toggle_fit_actual(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFramelessFit, w, cx| {
                if !this.has_modal_dialog() {
                    this.toggle_frameless_fit(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, w, cx| {
                if !this.has_modal_dialog() {
                    this.zoom_center(ZOOM_STEP, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, w, cx| {
                if !this.has_modal_dialog() {
                    this.zoom_center(1.0 / ZOOM_STEP, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RotateCw, w, cx| {
                if !this.has_modal_dialog() {
                    this.rotate_current(Rotation::Cw90, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RotateCcw, w, cx| {
                if !this.has_modal_dialog() {
                    this.rotate_current(Rotation::Ccw90, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FlipHorizontal, _, cx| {
                if !this.has_modal_dialog() {
                    this.flip_current(true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FlipVertical, _, cx| {
                if !this.has_modal_dialog() {
                    this.flip_current(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFullscreen, w, cx| {
                if this.has_modal_dialog() {
                    return;
                }
                this.toggle_fullscreen_clean(w, cx);
            }))
            .on_action(cx.listener(|this, _: &ReloadImage, w, cx| {
                if !this.has_modal_dialog() {
                    this.reload_current_image(w, cx, true);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSlideshow, w, cx| {
                if !this.has_modal_dialog() {
                    this.toggle_slideshow(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, w, cx| {
                // 打开图片时按 Cmd/Ctrl+W 先回到启动拖放页并保留窗口；空状态再关闭窗口。
                if !this.files.is_empty()
                    || this.current_image.is_some()
                    || this.load_error.is_some()
                {
                    this.close_current_session(w, cx);
                } else {
                    this.save_window_state(w);
                    w.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &QuitApp, w, cx| {
                this.save_window_state(w);
                cx.quit();
            }))
            .on_action(cx.listener(|this, _: &Escape, w, cx| this.handle_escape(w, cx)))
            .on_action(cx.listener(|this, _: &ConfirmDialog, w, cx| {
                if this.show_rename_dialog {
                    // IME 组字态下（存在未上屏 marked_text）按回车用于上屏，跳过确认提交。
                    if this.rename_marked_range.is_none() {
                        this.confirm_rename(w, cx);
                    }
                } else if this.show_trash_confirm {
                    this.confirm_trash_current(cx);
                } else if this.show_print_dialog {
                    if this.print_show_picker {
                        this.print_show_picker = false;
                        cx.notify();
                    } else {
                        this.submit_print_job(w, cx);
                    }
                } else if this.show_export_dialog {
                    this.submit_export_job(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyImage, _, cx| {
                if !this.has_modal_dialog() {
                    if this.has_ocr_selection_to_copy() {
                        this.copy_ocr_selection_or_all(cx);
                    } else {
                        this.copy_current_to_clipboard(cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &CopyFilePath, _, cx| {
                if !this.has_modal_dialog() {
                    this.copy_current_path_to_clipboard(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectAllText, _, cx| {
                if !this.has_modal_dialog() && this.show_ocr_panel {
                    this.select_all_ocr_text(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrintImage, w, cx| {
                if !this.has_modal_dialog() {
                    this.print_current(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &TrashImage, _, cx| {
                if !this.has_modal_dialog() {
                    this.trash_current(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleInfo, _, cx| {
                if this.has_modal_dialog() {
                    return;
                }
                this.mark_active();
                this.show_info = !this.show_info;
                if this.show_info {
                    this.show_ocr_panel = false;
                    this.ensure_metadata_details_loaded();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &RunOcr, _, cx| {
                if !this.has_modal_dialog() {
                    this.toggle_ocr_panel(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleCheckerboard, _, cx| {
                if this.has_modal_dialog() {
                    return;
                }
                this.mark_active();
                this.show_checkerboard = !this.show_checkerboard;
                this.persist_settings();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, _, cx| {
                if this.has_modal_dialog() {
                    return;
                }
                this.mark_active();
                this.theme = this.theme.toggle();
                this.persist_settings();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleToolbar, _, cx| {
                if !this.has_modal_dialog() {
                    this.toggle_toolbar(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFilmstrip, w, cx| {
                if this.has_modal_dialog() {
                    return;
                }
                this.mark_active();
                this.show_filmstrip = !this.show_filmstrip;
                this.persist_settings();
                if this.show_filmstrip && this.files.len() >= 2 {
                    this.thumb_loader.schedule(&this.files, this.current_index);
                    this.start_thumb_watcher(w, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleAnimation, w, cx| {
                if !this.has_modal_dialog() {
                    if this.slideshow_active {
                        this.toggle_slideshow_pause(w, cx);
                    } else {
                        this.toggle_animation(cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &OpenExport, _, cx| {
                if !this.has_modal_dialog() {
                    this.open_export_dialog(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenEditor, _, cx| {
                if !this.has_modal_dialog() {
                    this.open_editor_dialog(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenExternalEditor, w, cx| {
                if !this.has_modal_dialog() {
                    this.open_with_system_chooser(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenAssociations, _, cx| {
                if !this.has_modal_dialog() {
                    this.open_assoc_dialog(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RenameFile, w, cx| {
                if !this.has_modal_dialog() {
                    this.open_rename_dialog(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleAlwaysOnTop, _, cx| {
                if !this.has_modal_dialog() {
                    this.toggle_always_on_top(cx);
                }
            }))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                if let Some(first) = paths.paths().first() {
                    this.open_path(first, w, cx);
                    if this.show_filmstrip {
                        this.start_thumb_watcher(w, cx);
                    }
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if this.has_modal_dialog() {
                    return;
                }
                if this.show_ocr_panel && !this.settings.ocr_continuous_mode {
                    let shift = event.keystroke.modifiers.shift;
                    match event.keystroke.key.as_str() {
                        "left" => {
                            this.move_ocr_cursor(-1, 0, shift, cx);
                            cx.stop_propagation();
                        }
                        "right" => {
                            this.move_ocr_cursor(1, 0, shift, cx);
                            cx.stop_propagation();
                        }
                        "up" => {
                            this.move_ocr_cursor(0, -1, shift, cx);
                            cx.stop_propagation();
                        }
                        "down" => {
                            this.move_ocr_cursor(0, 1, shift, cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                    return;
                }
                let mods = event.keystroke.modifiers;
                if mods.control || mods.alt || mods.platform || mods.shift {
                    return;
                }
                if matches!(event.keystroke.key.as_str(), "up" | "down")
                    && let Some(image) = this.current_image.as_ref()
                {
                    if let Some(prev_anim) = this.zoom_anim.take() {
                        this.viewport.set_zoom_pan_mode(
                            prev_anim.to_zoom,
                            prev_anim.to_pan_x,
                            prev_anim.to_pan_y,
                            prev_anim.to_mode,
                        );
                    }
                    let (img_w, img_h) = this.image_logical_size(image);
                    let pan_step = (this.viewport_size.1 * 0.12).clamp(48.0, 140.0);
                    let dy = if event.keystroke.key.as_str() == "up" {
                        pan_step
                    } else {
                        -pan_step
                    };
                    let prev_y = this.viewport.pan_y();
                    this.viewport.pan_by_clamped(
                        0.0,
                        dy,
                        img_w,
                        img_h,
                        this.viewport_size.0,
                        this.viewport_size.1,
                        false,
                    );
                    if (this.viewport.pan_y() - prev_y).abs() > 0.1 {
                        this.mark_active();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }
            }))
            .on_pinch(cx.listener(Self::on_pinch))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_middle_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Back),
                cx.listener(|this, _, _, cx| {
                    if !this.has_modal_dialog() && this.current_image.is_some() {
                        this.step_image(-1, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| {
                    if !this.has_modal_dialog() && this.current_image.is_some() {
                        this.step_image(1, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up));

        let transition_mode = self.settings.transition_mode;
        let duration_ms = if reduce_motion {
            0.0
        } else {
            transition_duration_ms(transition_mode)
        };
        let transition_raw: Option<f32> = if duration_ms <= 0.0 || self.current_image.is_none() {
            self.transition_pending = false;
            self.transition_start = None;
            self.clear_transition_prev(cx);
            None
        } else if self.transition_pending {
            self.transition_pending = false;
            self.transition_start = Some(Instant::now());
            window.request_animation_frame();
            Some(0.0)
        } else if let Some(started) = self.transition_start {
            let raw = (started.elapsed().as_secs_f32() * 1000.0 / duration_ms).clamp(0.0, 1.0);
            if raw >= 1.0 {
                self.transition_start = None;
                self.clear_transition_prev(cx);
                None
            } else {
                window.request_animation_frame();
                Some(raw)
            }
        } else {
            None
        };

        if self.current_image.is_none() {
            if !self.active_strip_tiles.is_empty() {
                self.clear_active_strip_tiles(cx);
            }
            if self.sharp_viewport_tile.is_some() || self.sharp_viewport_pending.is_some() {
                self.clear_sharp_viewport_tile(cx);
            }
        }

        if let Some(image) = self.current_image.as_ref().cloned() {
            let top_inset = if self.chrome_is_overlay(is_fullscreen) {
                0.0
            } else {
                TOP_BAR_HEIGHT
            };
            let bottom_inset = self.bottom_stage_inset(is_fullscreen);

            let slide_dist = (self.viewport_size.0 * 0.36).clamp(180.0, 420.0);
            let (anim_dx, anim_scale, anim_opacity, prev_dx, prev_scale, prev_opacity) =
                match (transition_mode, transition_raw) {
                    (TransitionMode::None, _) | (_, None) => {
                        (0.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 1.0_f32, 0.0_f32)
                    }
                    (TransitionMode::Fade, Some(raw)) => {
                        let ease = 1.0 - (1.0 - raw).powi(3);
                        (0.0, 1.0, ease, 0.0, 1.0, 1.0 - ease)
                    }
                    (TransitionMode::Slide, Some(raw)) => {
                        let ease = 1.0 - (1.0 - raw).powi(4);
                        let dir = f32::from(self.transition_dir);
                        let in_dx = dir * slide_dist * (1.0 - ease);
                        let out_dx = -dir * slide_dist * ease;
                        let in_alpha = ease.powf(0.65);
                        let out_alpha = (1.0 - ease).powf(1.15);
                        (in_dx, 1.0, in_alpha, out_dx, 1.0, out_alpha)
                    }
                    (TransitionMode::Zoom, Some(raw)) => {
                        let ease = 1.0 - (1.0 - raw).powi(4);
                        (
                            0.0,
                            0.90 + 0.10 * ease,
                            ease.powf(0.75),
                            0.0,
                            1.0 + 0.04 * ease,
                            (1.0 - ease).powf(1.2),
                        )
                    }
                };

            let (draw_w, draw_h, pan_x, pan_y, frame_id, active_render_image) =
                if let Some((ref preview_img, pw, ph)) = self.loading_preview {
                    // 连翻/慢图占位：按与 `Viewport::fit_zoom` 一致的等比 contain 铺满舞台，避免小图先缩成原像素再跳变。
                    let scale = (self.viewport_size.0 / pw)
                        .min(self.viewport_size.1 / ph)
                        .max(0.01);
                    (
                        pw * scale,
                        ph * scale,
                        0.0_f32,
                        0.0_f32,
                        ("image-preview-frame", self.current_index),
                        Arc::clone(preview_img),
                    )
                } else {
                    let active_render_image = image
                        .animation
                        .as_ref()
                        .and_then(|anim| anim.frame_at(self.anim_frame_idx))
                        .map_or_else(
                            || Arc::clone(&image.render_image),
                            |frame| Arc::clone(&frame.render_image),
                        );
                    let (img_w, img_h) = self.image_logical_size(&image);
                    (
                        img_w * self.viewport.zoom(),
                        img_h * self.viewport.zoom(),
                        self.viewport.pan_x(),
                        self.viewport.pan_y(),
                        // 使用唯一键 (当前索引, 旋转次数, 代理/原图标志) 避免 GPUI 复用旧布局或纹理节点。
                        (
                            "image-frame",
                            self.current_index.wrapping_mul(8)
                                + usize::from(self.rotation_turns % 4)
                                + usize::from(!image.is_proxy) * 4,
                        ),
                        active_render_image,
                    )
                };

            let (fl_scale, fl_opacity) = if let Some(anim) = self.frameless_anim {
                let (s, o, finished) = anim.sample(reduce_motion);
                if finished {
                    self.frameless_anim = None;
                    (1.0_f32, 1.0_f32)
                } else {
                    window.request_animation_frame();
                    (s, o)
                }
            } else {
                (1.0_f32, 1.0_f32)
            };

            let scale = self.display_scale_factor.max(1.0);
            let win_size = window.viewport_size();
            let stage_w = f32::from(win_size.width).max(1.0);
            let stage_h = (f32::from(win_size.height) - top_inset - bottom_inset).max(1.0);
            let mut frame_w = draw_w * anim_scale * fl_scale;
            let mut frame_h = draw_h * anim_scale * fl_scale;
            let frame_opacity = anim_opacity * fl_opacity;
            let frameless_exact_fit = self.frameless_fit_mode
                && self.viewport.mode() == crate::viewer::FitMode::FitWindow
                && self.zoom_anim.is_none()
                && self.frameless_anim.is_none()
                && transition_raw.is_none()
                && pan_x.abs() < 0.5
                && pan_y.abs() < 0.5
                && (stage_w - frame_w).abs() <= 4.0
                && (stage_h - frame_h).abs() <= 4.0;
            if frameless_exact_fit {
                // 吸收高分屏/浮点舍入造成的 1px 缝隙，避免无边框贴图右侧/底部露出背景底色细线。
                frame_w = stage_w;
                frame_h = stage_h;
            }
            let raw_left = (stage_w - frame_w) * 0.5 + pan_x + anim_dx;
            let raw_top = (stage_h - frame_h) * 0.5 + pan_y;
            // 静止态将画布左上角对齐到物理整像素边界，避免高分屏 0.5px 亚像素采样造成细线/小字发虚。
            let (snap_dx, snap_dy) = if !frameless_exact_fit
                && self.zoom_anim.is_none()
                && self.frameless_anim.is_none()
                && transition_raw.is_none()
            {
                (
                    ((raw_left * scale).round() - raw_left * scale) / scale,
                    ((raw_top * scale).round() - raw_top * scale) / scale,
                )
            } else {
                (0.0, 0.0)
            };
            let local_left = raw_left + snap_dx;
            let local_top = raw_top + snap_dy;

            let active_strips = if self.loading_preview.is_none() && image.animation.is_none() {
                image.strips.as_ref().cloned()
            } else {
                None
            };

            let mut visible_strip_draws: Vec<(f32, f32, f32, f32, Arc<gpui::RenderImage>)> =
                Vec::new();
            let mut render_with_strips = false;
            if let Some(ref strips) = active_strips {
                const MAX_ACTIVE_STRIPS: usize = 4;
                let mut visible_indices: Vec<(usize, f32, f32, f32, f32)> = Vec::new();
                if self.zoom_anim.is_none() && self.frameless_anim.is_none() {
                    let margin = 128.0_f32;
                    match strips.orientation {
                        crate::decoder::StripOrientation::Vertical => {
                            let max_y_phys = (frame_h * scale).ceil();
                            for (idx, tile) in strips.tiles.iter().enumerate() {
                                let y0 = ((tile.offset_ratio * frame_h) * scale).floor() / scale;
                                let y1 = (((tile.offset_ratio + tile.span_ratio) * frame_h)
                                    * scale)
                                    .ceil()
                                    .min(max_y_phys)
                                    / scale;
                                let th = (y1 - y0).max(1.0 / scale);
                                let vis_top = local_top + y0;
                                let vis_bottom = vis_top + th;
                                if vis_bottom >= -margin && vis_top <= stage_h + margin {
                                    visible_indices.push((idx, 0.0, y0, frame_w, th));
                                }
                            }
                        }
                        crate::decoder::StripOrientation::Horizontal => {
                            let max_x_phys = (frame_w * scale).ceil();
                            for (idx, tile) in strips.tiles.iter().enumerate() {
                                let x0 = ((tile.offset_ratio * frame_w) * scale).floor() / scale;
                                let x1 = (((tile.offset_ratio + tile.span_ratio) * frame_w)
                                    * scale)
                                    .ceil()
                                    .min(max_x_phys)
                                    / scale;
                                let tw = (x1 - x0).max(1.0 / scale);
                                let vis_left = local_left + x0;
                                let vis_right = vis_left + tw;
                                if vis_right >= -margin && vis_left <= stage_w + margin {
                                    visible_indices.push((idx, x0, 0.0, tw, frame_h));
                                }
                            }
                        }
                    }
                }

                // 仅当缩放动画结束且当前屏幕仅覆盖 1~4 片时才启用高清切片；
                // 远景缩小或缩放动画中间帧统一用单张轻量总览图，杜绝单帧批量上传 40+ 纹理撑爆 D3D11 驱动池。
                if !visible_indices.is_empty() && visible_indices.len() <= MAX_ACTIVE_STRIPS {
                    render_with_strips = true;
                    let src_ptr = Arc::as_ptr(strips) as usize;
                    if self.active_strip_source != Some(src_ptr) {
                        self.clear_active_strip_tiles(cx);
                        self.active_strip_source = Some(src_ptr);
                    }
                    let stale_keys: Vec<usize> = self
                        .active_strip_tiles
                        .keys()
                        .copied()
                        .filter(|k| !visible_indices.iter().any(|(vi, ..)| vi == k))
                        .collect();
                    for k in stale_keys {
                        if let Some(old_tile) = self.active_strip_tiles.remove(&k) {
                            cx.drop_image(old_tile, None);
                        }
                    }
                    for (idx, x, y, w, h) in visible_indices {
                        let render_tile = self
                            .active_strip_tiles
                            .entry(idx)
                            .or_insert_with(|| strips.tiles[idx].materialize());
                        visible_strip_draws.push((x, y, w, h, Arc::clone(render_tile)));
                    }
                } else if !self.active_strip_tiles.is_empty() {
                    self.clear_active_strip_tiles(cx);
                }
            } else if !self.active_strip_tiles.is_empty() {
                self.clear_active_strip_tiles(cx);
            }

            // 放大 > 105% 静止时调度后台 SIMD `CatmullRom` 双三次视口锐化层，消除 GPUI 2×2 双线性发虚；
            // 对挂载高清视口源的图片（超大未压缩 TIFF / 矢量 SVG 等），只要显示尺寸超过底图分辨率
            // 或放大 > 105%，即按需直读/矢量重绘当前屏幕可见区域。
            // 拖动及松手补算期间复用同图同倍率下已生成的锐化层（零额外内存），消除按下即糊的观感跳变。
            let mut sharp_overlay_draw: Option<(f32, f32, f32, f32, Arc<gpui::RenderImage>, bool)> =
                None;
            let has_hi_res_source = image.has_hi_res_viewport_source();
            let upscaled_from_base = frame_w * scale > image.width as f32 * 1.02
                || frame_h * scale > image.height as f32 * 1.02;
            let sharp_eligible = self.loading_preview.is_none()
                && image.animation.is_none()
                && (!image.is_proxy || has_hi_res_source)
                && self.zoom_anim.is_none()
                && self.frameless_anim.is_none()
                && transition_raw.is_none()
                && (self.viewport.zoom() > 1.05 || (has_hi_res_source && upscaled_from_base));
            if sharp_eligible {
                let vis_l = local_left.max(0.0);
                let vis_t = local_top.max(0.0);
                let vis_r = (local_left + frame_w).min(stage_w);
                let vis_b = (local_top + frame_h).min(stage_h);
                if vis_r - vis_l >= 4.0 && vis_b - vis_t >= 4.0 {
                    let frame_w_phys_f = (frame_w * scale).max(1.0);
                    let frame_h_phys_f = (frame_h * scale).max(1.0);
                    let rel_l_phys = ((vis_l - local_left) * scale).floor().max(0.0);
                    let rel_t_phys = ((vis_t - local_top) * scale).floor().max(0.0);
                    let rel_r_phys = ((vis_r - local_left) * scale)
                        .ceil()
                        .min(frame_w_phys_f.ceil());
                    let rel_b_phys = ((vis_b - local_top) * scale)
                        .ceil()
                        .min(frame_h_phys_f.ceil());
                    let dst_w = (rel_r_phys - rel_l_phys).round().clamp(1.0, 4096.0) as u32;
                    let dst_h = (rel_b_phys - rel_t_phys).round().clamp(1.0, 4096.0) as u32;
                    let key = super::SharpViewportKey {
                        image_ptr: Arc::as_ptr(&image) as usize,
                        rotation_turns: self.rotation_turns % 4,
                        frame_w_phys: frame_w_phys_f.round() as i32,
                        frame_h_phys: frame_h_phys_f.round() as i32,
                        rel_l_phys: rel_l_phys as i32,
                        rel_t_phys: rel_t_phys as i32,
                        dst_w,
                        dst_h,
                    };
                    let cached_exact = self
                        .sharp_viewport_tile
                        .as_ref()
                        .is_some_and(|(ck, _)| *ck == key);
                    let cached_same_scale =
                        self.sharp_viewport_tile.as_ref().is_some_and(|(ck, _)| {
                            ck.image_ptr == key.image_ptr
                                && ck.rotation_turns == key.rotation_turns
                                && ck.frame_w_phys == key.frame_w_phys
                                && ck.frame_h_phys == key.frame_h_phys
                        });
                    if cached_exact {
                        if let Some((_, cached_tile)) = self.sharp_viewport_tile.as_ref() {
                            sharp_overlay_draw = Some((
                                rel_l_phys / scale,
                                rel_t_phys / scale,
                                dst_w as f32 / scale,
                                dst_h as f32 / scale,
                                Arc::clone(cached_tile),
                                true,
                            ));
                        }
                    } else {
                        if cached_same_scale {
                            if let Some((ck, cached_tile)) = self.sharp_viewport_tile.as_ref() {
                                sharp_overlay_draw = Some((
                                    ck.rel_l_phys as f32 / scale,
                                    ck.rel_t_phys as f32 / scale,
                                    ck.dst_w as f32 / scale,
                                    ck.dst_h as f32 / scale,
                                    Arc::clone(cached_tile),
                                    false,
                                ));
                            }
                        } else if let Some((_, old_tile)) = self.sharp_viewport_tile.take() {
                            cx.drop_image(old_tile, None);
                        }

                        if !self.is_dragging && self.sharp_viewport_pending != Some(key) {
                            self.sharp_viewport_pending = Some(key);
                            self.sharp_viewport_gen = self.sharp_viewport_gen.wrapping_add(1);
                            let expected_gen = self.sharp_viewport_gen;
                            let img_for_task = Arc::clone(&image);
                            let uv = (
                                f64::from(rel_l_phys) / f64::from(frame_w_phys_f),
                                f64::from(rel_t_phys) / f64::from(frame_h_phys_f),
                                f64::from(rel_l_phys + dst_w as f32) / f64::from(frame_w_phys_f),
                                f64::from(rel_t_phys + dst_h as f32) / f64::from(frame_h_phys_f),
                            );
                            cx.spawn(async move |this, cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(45))
                                    .await;
                                let still_valid = this
                                    .update(cx, |app, _| app.sharp_viewport_gen == expected_gen)
                                    .unwrap_or(false);
                                if !still_valid {
                                    return;
                                }
                                let computed = cx
                                    .background_executor()
                                    .spawn(async move {
                                        crate::decoder::render_sharp_viewport_bgra(
                                            &img_for_task,
                                            uv,
                                            dst_w,
                                            dst_h,
                                        )
                                    })
                                    .await;
                                let _ = this.update(cx, |app, cx| {
                                    if app.sharp_viewport_gen != expected_gen {
                                        if let Some(stale) = computed {
                                            cx.drop_image(stale, None);
                                        }
                                        return;
                                    }
                                    app.sharp_viewport_pending = None;
                                    if let Some(tile) = computed {
                                        if let Some((_, prev)) =
                                            app.sharp_viewport_tile.replace((key, tile))
                                        {
                                            cx.drop_image(prev, None);
                                        }
                                        cx.notify();
                                    }
                                });
                            })
                            .detach();
                        }
                    }
                }
            } else if self.sharp_viewport_tile.is_some() || self.sharp_viewport_pending.is_some() {
                self.clear_sharp_viewport_tile(cx);
            }

            let mut frame = div()
                .id(frame_id)
                .relative()
                .flex_shrink_0()
                .left(px(pan_x + anim_dx + snap_dx))
                .top(px(pan_y + snap_dy))
                .w(px(frame_w))
                .h(px(frame_h))
                .opacity(frame_opacity);

            if self.show_checkerboard {
                frame = frame.bg(rgb(palette.checker_bg));
            }

            let sharp_full_cover = sharp_overlay_draw
                .as_ref()
                .is_some_and(|(_, _, _, _, _, full)| *full);
            if !sharp_full_cover {
                if render_with_strips {
                    for (x, y, w, h, render_tile) in visible_strip_draws {
                        frame = frame.child(
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(y))
                                .w(px(w))
                                .h(px(h))
                                .child(img(render_tile).size_full()),
                        );
                    }
                } else {
                    frame = frame.child(img(active_render_image).size_full());
                }
            }
            if let Some((sx, sy, sw, sh, sharp_tile, _)) = sharp_overlay_draw {
                frame = frame.child(
                    div()
                        .absolute()
                        .left(px(sx))
                        .top(px(sy))
                        .w(px(sw))
                        .h(px(sh))
                        .child(img(sharp_tile).size_full()),
                );
            }

            if self.show_checkerboard && !self.frameless_fit_mode {
                // 边框独立绝对叠加在最外层，避免压缩正常流图片尺寸导致 45ms 后锐化层切入时出现 2px 弹跳。
                frame = frame.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(rgb(palette.border_color)),
                );
            }

            if self.show_ocr_panel && !self.has_modal_dialog() {
                let frame_left = local_left;
                let frame_top = top_inset + local_top;
                frame = frame.child(self.render_ocr_image_overlay(
                    (frame_left, frame_top),
                    frame_w,
                    frame_h,
                    palette,
                    cx,
                ));
            }

            // 独立 Flex 画布舞台：pan_x / pan_y 为 0 时严格水平垂直居中，不再依赖易陈旧的绝对坐标。
            let mut stage = div()
                .absolute()
                .top(px(top_inset))
                .bottom(px(bottom_inset))
                .left_0()
                .right_0()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center();

            if prev_opacity > 0.005
                && let Some(prev) = self.transition_prev.as_ref()
            {
                let mut prev_frame = div()
                    .id(("image-prev-frame", prev.frame_id_seed))
                    .relative()
                    .flex_shrink_0()
                    .left(px(prev.pan_x + prev_dx))
                    .top(px(prev.pan_y))
                    .w(px(prev.draw_w * prev_scale))
                    .h(px(prev.draw_h * prev_scale))
                    .opacity(prev_opacity);
                if self.show_checkerboard {
                    prev_frame = prev_frame
                        .bg(rgb(palette.checker_bg))
                        .border_1()
                        .border_color(rgb(palette.border_color));
                }
                prev_frame =
                    prev_frame.child(img(Arc::clone(&prev.image.render_image)).size_full());
                stage = stage.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(prev_frame),
                );
            }

            stage = stage.child(frame);
            if self.canvas_window_drag_active()
                && !(self.frameless_fit_mode
                    && cfg!(any(target_os = "windows", target_os = "linux")))
            {
                let mut drag_layer = div()
                    .id("frameless-window-drag")
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .window_control_area(WindowControlArea::Drag);
                drag_layer = if self.frameless_fit_mode {
                    // macOS 无边框顶部留出 46px 感应条，保证悬浮高频工具栏可正常悬停与点击。
                    drag_layer.top(px(46.0))
                } else {
                    // 顶部留出 22px 感应条，避免 HTCAPTION 拦截顶部边缘呼出顶栏。
                    drag_layer.top(px(22.0))
                };
                stage = stage.child(drag_layer);
            }
            if self.frameless_fit_mode && self.frameless_hud_fade.is_visible() {
                stage = stage.child(self.render_frameless_hud(
                    palette,
                    self.frameless_hud_fade.value(),
                    cx,
                ));
            }
            stage = if self.is_dragging {
                stage.cursor_grabbing()
            } else if self.can_drag_image() || self.canvas_window_drag_active() {
                stage.cursor_grab()
            } else {
                stage
            };

            if self.nav_fade.is_visible() {
                let theme = self.theme;
                let nav_alpha = self.nav_fade.value();
                stage = stage
                    .child(
                        div()
                            .id("stage-prev-btn")
                            .tooltip(build_tooltip(locale.t(TextKey::CommonPrevious), theme))
                            .on_hover(cx.listener(|this, hovered, _, cx| {
                                this.set_nav_hovered(*hovered, cx);
                            }))
                            .absolute()
                            .left_4()
                            .w(px(38.0))
                            .h(px(38.0))
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .opacity(0.72 * nav_alpha)
                            .hover(move |s| s.opacity(nav_alpha).bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.step_image(-1, cx)))
                            .child(
                                svg()
                                    .path("icons/chevron-left.svg")
                                    .size(px(18.0))
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    )
                    .child(
                        div()
                            .id("stage-next-btn")
                            .tooltip(build_tooltip(locale.t(TextKey::CommonNext), theme))
                            .on_hover(cx.listener(|this, hovered, _, cx| {
                                this.set_nav_hovered(*hovered, cx);
                            }))
                            .absolute()
                            .right_4()
                            .w(px(38.0))
                            .h(px(38.0))
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .opacity(0.72 * nav_alpha)
                            .hover(move |s| s.opacity(nav_alpha).bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.step_image(1, cx)))
                            .child(
                                svg()
                                    .path("icons/chevron-right.svg")
                                    .size(px(18.0))
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    );
            }

            canvas = canvas.child(stage);
        } else if !self.files.is_empty() {
            let top_inset = if self.chrome_is_overlay(is_fullscreen) {
                0.0
            } else {
                TOP_BAR_HEIGHT
            };
            let bottom_inset = self.bottom_stage_inset(is_fullscreen);
            let file_name = self
                .files
                .get(self.current_index)
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let err_msg = self
                .load_error
                .clone()
                .unwrap_or_else(|| locale.t(TextKey::ViewerLoadFailed).to_owned());
            let mut err_stage = div()
                .relative()
                .size_full()
                .pt(px(top_inset))
                .pb(px(bottom_inset))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette.text_primary))
                        .child(file_name),
                )
                .child(
                    div()
                        .max_w(px(460.0))
                        .px_4()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(err_msg),
                );
            if self.nav_fade.is_visible() {
                let theme = self.theme;
                let nav_alpha = self.nav_fade.value();
                err_stage = err_stage
                    .child(
                        div()
                            .id("stage-prev-btn")
                            .tooltip(build_tooltip(locale.t(TextKey::CommonPrevious), theme))
                            .on_hover(cx.listener(|this, hovered, _, cx| {
                                this.set_nav_hovered(*hovered, cx);
                            }))
                            .absolute()
                            .left_4()
                            .w(px(38.0))
                            .h(px(38.0))
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .opacity(0.72 * nav_alpha)
                            .hover(move |s| s.opacity(nav_alpha).bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.step_image(-1, cx)))
                            .child(
                                svg()
                                    .path("icons/chevron-left.svg")
                                    .size(px(18.0))
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    )
                    .child(
                        div()
                            .id("stage-next-btn")
                            .tooltip(build_tooltip(locale.t(TextKey::CommonNext), theme))
                            .on_hover(cx.listener(|this, hovered, _, cx| {
                                this.set_nav_hovered(*hovered, cx);
                            }))
                            .absolute()
                            .right_4()
                            .w(px(38.0))
                            .h(px(38.0))
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .opacity(0.72 * nav_alpha)
                            .hover(move |s| s.opacity(nav_alpha).bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.step_image(1, cx)))
                            .child(
                                svg()
                                    .path("icons/chevron-right.svg")
                                    .size(px(18.0))
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    );
            }
            canvas = canvas.child(err_stage);
        } else {
            canvas = canvas.child(self.render_empty_state(palette, cx));
        }

        if self.chrome_fade.is_visible() {
            let chrome_alpha = self.chrome_fade.value();
            canvas = canvas.child(self.render_top_bar(
                palette,
                is_fullscreen,
                chrome_alpha,
                chrome_overlay,
                cx,
            ));
            if !self.files.is_empty() && self.show_filmstrip && self.files.len() >= 2 {
                self.advance_filmstrip_animation(window, reduce_motion);
                canvas = canvas.child(self.render_filmstrip(palette, chrome_alpha, cx));
            } else {
                self.filmstrip_anim_pos = self.current_index as f32;
                self.filmstrip_anim_vel = 0.0;
                self.filmstrip_anim_last_tick = None;
            }
            if !self.files.is_empty() || self.settings.toolbar_position == ToolbarPosition::Bottom {
                canvas = canvas.child(self.render_bottom_progress(
                    palette,
                    is_fullscreen,
                    chrome_alpha,
                    chrome_overlay,
                    cx,
                ));
            }
        } else {
            self.filmstrip_anim_pos = self.current_index as f32;
            self.filmstrip_anim_vel = 0.0;
            self.filmstrip_anim_last_tick = None;
        }

        if self.slideshow_active && self.slideshow_hud_fade.is_visible() && !self.has_modal_dialog()
        {
            canvas = canvas.child(self.render_slideshow_hud(
                palette,
                self.slideshow_hud_fade.value(),
                cx,
            ));
        }

        if self.info_fade.is_visible() && self.metadata.is_some() && !self.has_modal_dialog() {
            canvas =
                canvas.child(self.render_info_overlay(palette, self.info_fade.value(), window, cx));
        }

        if self.show_ocr_panel && self.ocr_loading && !self.has_modal_dialog() {
            canvas = canvas.child(self.render_ocr_floating_bar(palette, cx));
        }

        if let Some(menu_pos) = self.context_menu_pos
            && !self.has_modal_dialog()
        {
            canvas = canvas.child(self.render_context_menu(menu_pos, window, palette, cx));
        }

        if self.show_print_dialog
            && let Some(image) = self.current_image.as_ref()
        {
            canvas = canvas.child(self.render_print_dialog(image, palette, cx));
        }

        if self.show_export_dialog
            && let Some(image) = self.current_image.as_ref()
        {
            canvas = canvas.child(self.render_export_dialog(image, palette, cx));
        }

        if self.show_editor_dialog {
            canvas = canvas.child(self.render_editor_dialog(palette, window, cx));
        }

        if self.show_whats_new {
            canvas = canvas.child(self.render_whats_new_dialog(palette, window, cx));
        }

        if self.show_assoc_dialog {
            canvas = canvas.child(self.render_assoc_dialog(palette, cx));
        }

        if self.show_trash_confirm {
            canvas = canvas.child(self.render_trash_confirm_dialog(palette, cx));
        }

        if self.show_rename_dialog {
            canvas = canvas.child(self.render_rename_dialog(palette, cx));
        }

        if let Some(toast_state) = self.toast_anim.as_ref() {
            let (toast_opacity, toast_dy, need_frame, finished) = toast_state.sample(reduce_motion);
            if finished {
                self.toast = None;
                self.toast_anim = None;
            } else {
                if need_frame {
                    window.request_animation_frame();
                }
                if let Some(ref message) = self.toast
                    && toast_opacity > 0.01
                {
                    let base_bottom =
                        if self.slideshow_active && self.slideshow_hud_fade.is_visible() {
                            72.0
                        } else if !self.chrome_fade.is_visible() {
                            14.0
                        } else if self.show_filmstrip && self.files.len() >= 2 {
                            112.0
                        } else {
                            48.0
                        };
                    canvas = canvas.child(
                        div()
                            .id("toast-pill")
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clear_toast(cx);
                            }))
                            .absolute()
                            .bottom(px(base_bottom + toast_dy))
                            .max_w(px(if !self.chrome_fade.is_visible() {
                                (self.viewport_size.0 - 20.0).clamp(140.0, 560.0)
                            } else {
                                560.0
                            }))
                            .px_4()
                            .py_2()
                            .opacity(toast_opacity)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .text_xs()
                            .text_color(rgb(palette.text_primary))
                            .child(message.clone()),
                    );
                }
            }
        }

        // Linux 走客户端装饰（CSD）后窗口管理器不再提供边框缩放手柄，
        // 这里在窗口四周补一圈透明热区；最大化 / 全屏时跳过，避免与 WM 状态冲突。
        #[cfg(target_os = "linux")]
        if !is_fullscreen && !window.is_maximized() {
            for handle in linux_resize_handles() {
                canvas = canvas.child(handle);
            }
        }

        canvas
    }
}

/// Linux 客户端装饰（CSD）自绘的窗口边缘缩放热区：四边 4px、四角 8px。
///
/// 热区追加在根视图最末尾（最上层），只覆盖窗口最外圈，不影响内容交互；
/// 按下时直接请求窗口管理器发起缩放（X11 `_NET_WM_MOVERESIZE` / Wayland `xdg_toplevel.resize`）。
#[cfg(target_os = "linux")]
fn linux_resize_handles() -> Vec<gpui::Div> {
    use gpui::{CursorStyle, ResizeEdge};

    const EDGE: f32 = 4.0;
    const CORNER: f32 = 8.0;

    let handle = |edge: ResizeEdge, cursor: CursorStyle| -> gpui::Div {
        div()
            .absolute()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, _| {
                window.start_window_resize(edge);
            })
    };

    vec![
        handle(ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left(px(CORNER))
            .right(px(CORNER))
            .h(px(EDGE)),
        handle(ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
            .bottom_0()
            .left(px(CORNER))
            .right(px(CORNER))
            .h(px(EDGE)),
        handle(ResizeEdge::Left, CursorStyle::ResizeLeftRight)
            .left_0()
            .top(px(CORNER))
            .bottom(px(CORNER))
            .w(px(EDGE)),
        handle(ResizeEdge::Right, CursorStyle::ResizeLeftRight)
            .right_0()
            .top(px(CORNER))
            .bottom(px(CORNER))
            .w(px(EDGE)),
        handle(ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top_0()
            .left_0()
            .size(px(CORNER)),
        handle(ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top_0()
            .right_0()
            .size(px(CORNER)),
        handle(ResizeEdge::BottomLeft, CursorStyle::ResizeUpLeftDownRight)
            .bottom_0()
            .left_0()
            .size(px(CORNER)),
        handle(ResizeEdge::BottomRight, CursorStyle::ResizeUpRightDownLeft)
            .bottom_0()
            .right_0()
            .size(px(CORNER)),
    ]
}
