//! 视口缩放/适应、无边框贴合置顶模式、键鼠手势输入与窗口置顶控制。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, ScrollDelta, ScrollEvent,
    Window, px,
};

use super::ViewRsApp;
use super::motion::{CHROME_WAKE_DEADZONE_PX, ZoomAnimState};
use super::theme::TOP_BAR_HEIGHT;
use crate::decoder::{self, Rotation};
use crate::i18n::TextKey;
use crate::settings::{MiddleClickAction, WheelAction};
use crate::viewer::{FitMode, Viewport};

/// 顶栏按压后触发窗口拖动的位移阈值（逻辑像素），低于此值视为单击 / 双击。
#[cfg(target_os = "linux")]
const LINUX_TITLEBAR_DRAG_THRESHOLD: f32 = 3.0;

/// 「1:1」切换按钮单次点击应执行的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FitActualStep {
    /// 已处于无边框贴图：仅退出该模式。
    ExitFrameless,
    /// 切换到 1:1 实际尺寸。
    ActualSize,
    /// 切换到适应窗口。
    FitWindow,
}

/// 由当前视图状态决定「1:1」切换的下一步：只在「适应窗口」与「1:1」之间往返，
/// 无边框贴图由独立按钮 / 右键菜单 / 快捷键 `3` 进入（Issue #88）。
const fn next_fit_actual_step(mode: FitMode, frameless: bool) -> FitActualStep {
    if frameless {
        return FitActualStep::ExitFrameless;
    }
    match mode {
        FitMode::FitWindow => FitActualStep::ActualSize,
        FitMode::ActualSize | FitMode::Manual => FitActualStep::FitWindow,
    }
}

impl ViewRsApp {
    /// 当用户主动放大 / 切换 1:1 且物理渲染尺寸超过 `2048px` 显示代理纹理时，
    /// 在后台异步解码高清原图（上限 16384px / 36MP）并原地无缝替换；
    /// 当缩回适应窗口（`FitMode::FitWindow`）或缩回代理分辨率以内时，立即切回保留的 `2048px` 代理并释放巨型 CPU+GPU 纹理。
    pub(super) fn maybe_upgrade_proxy_to_full(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.display_scale_factor = window.scale_factor().max(1.0);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        // `viewport.zoom()` 现已定义为物理屏幕像素与原图像素之比（1.0 = 真 1:1 物理像素），无需再乘 `scale_factor`。
        let rendered_phys_longest =
            (image.orig_width.max(image.orig_height) as f32) * self.viewport.zoom();
        let in_fit_mode = self.viewport.mode() == FitMode::FitWindow;

        if !image.is_proxy {
            // 仅对放大升级后的重型高清纹理（> 32 MiB）执行自动回切；
            // 回到 Fit 模式或缩至代理尺寸 95% 以内时立即释放 137+137 MiB 纹理。
            const DOWNGRADE_MIN_BYTES: usize = 32 * 1024 * 1024;
            if self.zoom_anim.is_none()
                && image.animation.is_none()
                && (image.estimated_bytes() > DOWNGRADE_MIN_BYTES
                    || image.strips.is_some()
                    || image.tile_grid.is_some())
            {
                let cached_proxy = self.upgraded_from_proxy.as_ref().cloned().or_else(|| {
                    self.files
                        .get(self.current_index)
                        .and_then(|p| self.cache.get_rotated(p, self.rotation_turns))
                        .filter(|img| img.is_proxy)
                });
                if let Some(proxy) = cached_proxy {
                    let proxy_longest = proxy.width.max(proxy.height) as f32;
                    if in_fit_mode || rendered_phys_longest <= proxy_longest * 0.95 {
                        self.upgraded_from_proxy = None;
                        self.clear_active_strip_tiles(cx);
                        self.clear_sharp_viewport_tile(cx);
                        let old = self.current_image.replace(proxy);
                        self.drop_current_texture_if_replaced(old, self.current_image.as_ref(), cx);
                        cx.notify();
                    }
                }
            }
            return;
        }
        // 适应窗口浏览（Fit）保持 2048px 显示代理，避免 2K/4K 大窗口翻图时未经放大就触发 36MP 巨型纹理分配。
        if in_fit_mode {
            return;
        }
        let generation = self.load_generation;
        if self.full_res_loading_gen == Some(generation) {
            return;
        }
        let proxy_longest = image.width.max(image.height) as f32;
        if rendered_phys_longest <= proxy_longest * 1.15 {
            return;
        }
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let turns = self.rotation_turns;
        self.full_res_loading_gen = Some(generation);

        let task = cx.background_executor().spawn(async move {
            let mut full = decoder::decode_file_for_display_full(&path)?;
            for _ in 0..(turns % 4) {
                full = full.rotated(Rotation::Cw90);
            }
            Ok::<_, decoder::DecodeError>(Arc::new(full))
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.load_generation != generation
                    || app.rotation_turns != turns
                    || app.viewport.mode() == FitMode::FitWindow
                {
                    app.full_res_loading_gen = None;
                    if let Ok(stale) = result {
                        Self::drop_decoded_textures(&stale, cx);
                    }
                    return;
                }
                app.full_res_loading_gen = None;
                if let Ok(full) = result {
                    let old = app.current_image.replace(full);
                    if let Some(ref prev) = old
                        && prev.is_proxy
                    {
                        app.upgraded_from_proxy = Some(Arc::clone(prev));
                    }
                    app.drop_current_texture_if_replaced(old, app.current_image.as_ref(), cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn enter_frameless_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_image_zoom();
        self.mark_active();
        self.display_scale_factor = window.scale_factor().max(1.0);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (orig_w, orig_h) = self.image_logical_size(image);
        let was_fullscreen = window.is_fullscreen();
        let was_maximized = window.is_maximized();
        if was_fullscreen {
            window.toggle_fullscreen();
        }
        #[cfg(not(target_os = "windows"))]
        if !was_fullscreen && was_maximized {
            window.zoom_window();
        }

        let cur_size = window.viewport_size();
        let (win_w, win_h) = (
            f32::from(cur_size.width).max(1.0),
            f32::from(cur_size.height).max(1.0),
        );
        let (disp_w, disp_h) = window
            .display(cx)
            .map(|d| {
                let b = d.bounds();
                (
                    f32::from(b.size.width).max(1.0),
                    f32::from(b.size.height).max(1.0),
                )
            })
            .unwrap_or((win_w, win_h));

        if !self.frameless_fit_mode {
            if was_fullscreen || was_maximized {
                // 全屏或最大化下进入无边框贴图：使用显示器安全工作区作为贴合上限，
                // 退出时恢复到一个居中且舒适的常规窗口尺寸。
                let restore_w = (disp_w * 0.72).clamp(960.0, 1440.0).min(disp_w);
                let restore_h = (disp_h * 0.76).clamp(640.0, 920.0).min(disp_h);
                self.pre_frameless_size = Some((restore_w, restore_h));
                self.frameless_budget_size =
                    Some(((disp_w * 0.92).max(160.0), (disp_h * 0.88).max(96.0)));
            } else {
                self.pre_frameless_size = Some((win_w, win_h));
                self.frameless_budget_size = Some((win_w, win_h));
            }
        }
        let (budget_w, budget_h) = self
            .frameless_budget_size
            .or(self.pre_frameless_size)
            .unwrap_or((win_w, win_h));
        let (target_w, target_h) =
            Viewport::frameless_window_size(orig_w, orig_h, budget_w, budget_h);

        self.frameless_fit_mode = true;
        self.pending_frameless_resize = false;
        self.show_info = false;
        self.zoom_anim = None;
        self.viewport_size = (target_w, target_h);
        self.viewport.reset_fit(orig_w, orig_h, target_w, target_h);
        self.apply_window_bounds(
            target_w,
            target_h,
            was_fullscreen || was_maximized,
            was_fullscreen,
            window,
            cx,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        let locale = self.locale();
        self.show_toast(locale.t(TextKey::ViewerFramelessHint), true, cx);
        cx.notify();
    }

    pub(super) fn exit_frameless_fit(
        &mut self,
        window: &mut Window,
        show_hint: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.frameless_fit_mode {
            return;
        }
        self.frameless_fit_mode = false;
        self.pending_frameless_resize = false;
        self.frameless_aspect_snap_seq = self.frameless_aspect_snap_seq.wrapping_add(1);
        self.frameless_budget_size = None;
        self.zoom_anim = None;
        if let Some((prev_w, prev_h)) = self.pre_frameless_size.take() {
            self.apply_window_bounds(prev_w, prev_h, false, false, window, cx);
            let bottom_inset = self.bottom_stage_inset(window.is_fullscreen());
            let top_inset = if self.chrome_is_overlay(window.is_fullscreen()) {
                0.0
            } else {
                TOP_BAR_HEIGHT
            };
            self.viewport_size = (
                prev_w.max(1.0),
                (prev_h - top_inset - bottom_inset).max(1.0),
            );
        } else {
            self.viewport_size = self.stage_size(window);
        }
        if let Some(image) = self.current_image.as_ref() {
            let (img_w, img_h) = self.image_logical_size(image);
            self.viewport
                .reset_fit(img_w, img_h, self.viewport_size.0, self.viewport_size.1);
        }
        if show_hint {
            let locale = self.locale();
            self.show_toast(locale.t(TextKey::ViewerExitedFrameless), false, cx);
        }
        cx.notify();
    }

    /// 统一调整窗口尺寸并处理全屏退出竞态、最大化还原及屏幕工作区越界居中兜底。
    pub(super) fn apply_window_bounds(
        &mut self,
        target_w: f32,
        target_h: f32,
        force_center: bool,
        wait_for_fullscreen_exit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.frameless_bounds_gen = self.frameless_bounds_gen.wrapping_add(1);
        let expected_gen = self.frameless_bounds_gen;

        #[cfg(target_os = "windows")]
        {
            let scale = window.scale_factor().max(0.5);
            let target_w_phys = (target_w * scale).round().max(160.0) as i32;
            let target_h_phys = (target_h * scale).round().max(96.0) as i32;
            let frameless_chrome = self.frameless_fit_mode;

            cx.spawn_in(window, async move |this, cx| {
                if wait_for_fullscreen_exit {
                    // GPUI Windows 端 toggle_fullscreen() 为异步执行，先等待其还原样式与窗口框体再定位，避免位置乱串。
                    for _ in 0..12 {
                        let still_fs = cx
                            .update(|window, _| window.is_fullscreen())
                            .unwrap_or(false);
                        if !still_fs {
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(25))
                            .await;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(35))
                        .await;
                }

                let still_current = this
                    .read_with(cx, |app, _| app.frameless_bounds_gen == expected_gen)
                    .unwrap_or(false);
                if !still_current {
                    return;
                }

                let res = cx
                    .background_executor()
                    .spawn(async move {
                        restore_and_position_window_windows(
                            target_w_phys,
                            target_h_phys,
                            force_center,
                            frameless_chrome,
                        )
                    })
                    .await;

                let _ = this.update_in(cx, |app, window, cx| {
                    if app.frameless_bounds_gen != expected_gen {
                        return;
                    }
                    if res.is_err() {
                        window.resize(gpui::size(px(target_w), px(target_h)));
                    }
                    let stage = app.stage_size(window);
                    app.viewport_size = stage;
                    app.display_scale_factor = window.scale_factor().max(1.0);
                    if let Some(image) = app.current_image.as_ref() {
                        let (img_w, img_h) = app.image_logical_size(image);
                        app.viewport.reset_fit(img_w, img_h, stage.0, stage.1);
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = force_center;
            if wait_for_fullscreen_exit {
                cx.spawn_in(window, async move |this, cx| {
                    for _ in 0..12 {
                        let still_fs = cx
                            .update(|window, _| window.is_fullscreen())
                            .unwrap_or(false);
                        if !still_fs {
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(25))
                            .await;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(35))
                        .await;
                    let _ = this.update_in(cx, |app, window, cx| {
                        if app.frameless_bounds_gen != expected_gen {
                            return;
                        }
                        if window.is_maximized() {
                            window.zoom_window();
                        }
                        window.resize(gpui::size(px(target_w), px(target_h)));
                        app.viewport_size = (target_w, target_h);
                        app.display_scale_factor = window.scale_factor().max(1.0);
                        if let Some(image) = app.current_image.as_ref() {
                            let (img_w, img_h) = app.image_logical_size(image);
                            app.viewport.reset_fit(img_w, img_h, target_w, target_h);
                        }
                        cx.notify();
                    });
                })
                .detach();
            } else {
                window.resize(gpui::size(px(target_w), px(target_h)));
            }
        }
    }

    pub(super) fn toggle_frameless_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, true, cx);
        } else {
            self.enter_frameless_fit(window, cx);
        }
    }

    /// 将离散缩放变更包装为 180ms 强 ease-out 可中断过渡（遵循 `cx.reduce_motion()`）。
    fn animate_zoom_from(
        &mut self,
        from_zoom: f32,
        from_pan_x: f32,
        from_pan_y: f32,
        cx: &Context<Self>,
    ) {
        let to_zoom = self.viewport.zoom();
        let to_pan_x = self.viewport.pan_x();
        let to_pan_y = self.viewport.pan_y();
        let to_mode = self.viewport.mode();
        if let Some(anim) = ZoomAnimState::start(
            from_zoom,
            from_pan_x,
            from_pan_y,
            to_zoom,
            to_pan_x,
            to_pan_y,
            to_mode,
            cx.reduce_motion(),
        ) {
            self.viewport
                .set_zoom_pan_mode(from_zoom, from_pan_x, from_pan_y, to_mode);
            self.zoom_anim = Some(anim);
        } else {
            self.zoom_anim = None;
        }
    }

    pub(super) fn set_chrome_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.chrome_hovered = hovered;
        self.last_activity = Instant::now();
        if !hovered {
            self.wake_chrome(cx);
        }
    }

    pub(super) fn set_nav_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.nav_hovered = hovered;
        self.last_activity = Instant::now();
        if !hovered {
            self.wake_nav_buttons(cx);
        }
    }

    pub(super) fn set_fit_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.display_scale_factor = window.scale_factor().max(1.0);
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, false, cx);
            return;
        }
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (from_zoom, from_pan_x, from_pan_y) = (
            self.viewport.zoom(),
            self.viewport.pan_x(),
            self.viewport.pan_y(),
        );
        let (img_w, img_h) = self.image_logical_size(image);
        self.viewport
            .reset_fit(img_w, img_h, self.viewport_size.0, self.viewport_size.1);
        self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
        cx.notify();
    }

    pub(super) fn set_actual_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.display_scale_factor = window.scale_factor().max(1.0);
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, false, cx);
        }
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (from_zoom, from_pan_x, from_pan_y) = (
            self.viewport.zoom(),
            self.viewport.pan_x(),
            self.viewport.pan_y(),
        );
        let (orig_w, orig_h) = self.image_logical_size(image);
        self.viewport
            .reset_fit(orig_w, orig_h, self.viewport_size.0, self.viewport_size.1);
        self.viewport.toggle_fit_or_actual(
            orig_w,
            orig_h,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    /// 在「适应窗口」与「1:1」之间切换（工具栏按钮、底栏百分比、鼠标中键共用）。
    pub(super) fn toggle_fit_actual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let step = next_fit_actual_step(self.viewport.mode(), self.frameless_fit_mode);
        if step == FitActualStep::ExitFrameless {
            self.exit_frameless_fit(window, true, cx);
            return;
        }
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (from_zoom, from_pan_x, from_pan_y) = (
            self.viewport.zoom(),
            self.viewport.pan_x(),
            self.viewport.pan_y(),
        );
        let (img_w, img_h) = self.image_logical_size(image);
        if step == FitActualStep::FitWindow {
            self.viewport
                .reset_fit(img_w, img_h, self.viewport_size.0, self.viewport_size.1);
            self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
            let locale = self.locale();
            self.show_toast(locale.t(TextKey::CommonFitToWindow), false, cx);
            cx.notify();
            return;
        }
        self.viewport.toggle_fit_or_actual(
            img_w,
            img_h,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
        self.maybe_upgrade_proxy_to_full(window, cx);
        let locale = self.locale();
        self.show_toast(locale.t(TextKey::CommonActualSize), false, cx);
        cx.notify();
    }

    fn toggle_fit_actual_two_state(
        &mut self,
        cursor_x: f32,
        cursor_y: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (from_zoom, from_pan_x, from_pan_y) = (
            self.viewport.zoom(),
            self.viewport.pan_x(),
            self.viewport.pan_y(),
        );
        let (img_w, img_h) = self.image_logical_size(image);
        self.viewport.toggle_fit_or_actual_at(
            cursor_x,
            cursor_y,
            img_w,
            img_h,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    pub(super) fn zoom_center(&mut self, factor: f32, window: &Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (from_zoom, from_pan_x, from_pan_y) = (
            self.viewport.zoom(),
            self.viewport.pan_x(),
            self.viewport.pan_y(),
        );
        // 连续点击 +/- 时基于上一次动画的目标倍率累加，保证连点不丢步进且从当前位置顺滑接续。
        if let Some(prev_anim) = self.zoom_anim.take() {
            self.viewport.set_zoom_pan_mode(
                prev_anim.to_zoom,
                prev_anim.to_pan_x,
                prev_anim.to_pan_y,
                prev_anim.to_mode,
            );
        }
        let (view_w, view_h) = self.viewport_size;
        let (img_w, img_h) = self.image_logical_size(image);
        self.viewport.zoom_at(
            factor,
            view_w * 0.5,
            view_h * 0.5,
            img_w,
            img_h,
            view_w,
            view_h,
        );
        self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    /// Esc 优先级：退出幻灯片 → 关闭打印弹窗 → 退出全屏 → 关闭信息浮层 → 关闭提示。
    pub(super) fn handle_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        if self.slideshow_active {
            self.stop_slideshow(window, cx, true);
            return;
        }
        if self.show_print_dialog {
            self.close_print_dialog(cx);
            return;
        }
        if self.show_export_dialog {
            self.close_export_dialog(cx);
            return;
        }
        if self.show_editor_dialog {
            self.close_editor_dialog(cx);
            return;
        }
        if self.show_whats_new {
            self.show_whats_new = false;
            cx.notify();
            return;
        }
        if self.show_rename_dialog {
            self.close_rename_dialog(window, cx);
            return;
        }
        if self.show_trash_confirm {
            self.close_trash_confirm(cx);
            return;
        }
        if self.show_assoc_dialog {
            if self.show_sort_dropdown {
                self.show_sort_dropdown = false;
                cx.notify();
                return;
            }
            self.close_assoc_dialog(cx);
            return;
        }
        if self.context_menu_pos.is_some() {
            self.close_context_menu(cx);
            return;
        }
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, true, cx);
            return;
        }
        if window.is_fullscreen() {
            self.mark_active();
            window.toggle_fullscreen();
            cx.notify();
            return;
        }
        if self.show_ocr_panel {
            if self.has_ocr_selection_to_copy() {
                self.clear_ocr_selection();
                cx.notify();
            } else {
                self.close_ocr_panel(cx);
            }
            return;
        }
        if self.show_info {
            self.show_info = false;
            cx.notify();
            return;
        }
        if self.settings.esc_quit_app {
            cx.quit();
            return;
        }
        if self.toast.is_some() {
            self.clear_toast(cx);
        }
    }

    /// 切换工具栏显示 / 隐藏（`H` 键或右键菜单；独立于 `Esc`，避免退出全屏时误改用户偏好）。
    pub(super) fn toggle_toolbar(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let locale = self.locale();
        if self.settings.toolbar_disabled() {
            self.settings.toolbar_hide_secs = 0;
            self.chrome_visible = true;
            self.peeking_top_bar = false;
            self.persist_settings();
            self.show_toast(locale.t(TextKey::ViewerToolbarShown), false, cx);
        } else {
            self.settings.toolbar_hide_secs = crate::settings::TOOLBAR_HIDE_OFF;
            self.chrome_visible = false;
            self.peeking_top_bar = false;
            self.persist_settings();
            self.show_toast(locale.t(TextKey::ViewerToolbarHidden), false, cx);
        }
        cx.notify();
    }

    pub(super) fn has_modal_dialog(&self) -> bool {
        self.show_print_dialog
            || self.show_whats_new
            || self.show_export_dialog
            || self.show_editor_dialog
            || self.show_assoc_dialog
            || self.show_trash_confirm
            || self.show_rename_dialog
    }

    pub(super) fn on_pinch(
        &mut self,
        event: &PinchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        if self.has_modal_dialog() || event.delta.abs() < f32::EPSILON {
            return;
        }
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        // 触控板双指捏合始终 1:1 零延迟直驱，立即打断任何离散缩放过渡。
        self.zoom_anim = None;
        let stage_top = if self.chrome_is_overlay(window.is_fullscreen()) {
            0.0
        } else {
            TOP_BAR_HEIGHT
        };
        self.viewport_size = self.stage_size(window);
        let factor = (1.0 + event.delta).clamp(0.5, 2.0);
        let stage_cursor_y =
            (f32::from(event.position.y) - stage_top).clamp(0.0, self.viewport_size.1);
        let (img_w, img_h) = self.image_logical_size(image);
        self.viewport.zoom_at(
            factor,
            f32::from(event.position.x),
            stage_cursor_y,
            img_w,
            img_h,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    pub(super) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        if self.has_modal_dialog() {
            return;
        }
        if self.context_menu_pos.take().is_some() {
            cx.notify();
        }
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let stage_top = if self.chrome_is_overlay(window.is_fullscreen()) {
            0.0
        } else {
            TOP_BAR_HEIGHT
        };
        self.viewport_size = self.stage_size(window);
        let (is_pixels, raw_y) = match event.delta {
            ScrollDelta::Lines(point) => (false, point.y),
            ScrollDelta::Pixels(point) => (true, f32::from(point.y)),
        };
        if raw_y.abs() < f32::EPSILON {
            return;
        }
        let ctrl_or_cmd = if cfg!(target_os = "macos") {
            event.modifiers.platform
        } else {
            event.modifiers.control
        };
        let should_navigate = match self.settings.wheel_action {
            WheelAction::Zoom => ctrl_or_cmd,
            WheelAction::Navigate => !ctrl_or_cmd,
        };
        if should_navigate {
            if is_pixels {
                self.wheel_flip_accum += raw_y;
                if self.wheel_flip_accum.abs() < 48.0 {
                    return;
                }
                let dir = if self.wheel_flip_accum > 0.0 { -1 } else { 1 };
                self.wheel_flip_accum = 0.0;
                self.step_image(dir, cx);
            } else if raw_y > 0.0 {
                self.step_image(-1, cx);
            } else {
                self.step_image(1, cx);
            }
            return;
        }
        self.wheel_flip_accum = 0.0;
        self.zoom_anim = None;
        let step = self.settings.wheel_zoom_factor();
        let factor = if is_pixels {
            step.powf((raw_y / 48.0).clamp(-3.0, 3.0))
        } else if raw_y > 0.0 {
            step
        } else {
            1.0 / step
        };
        let stage_cursor_y =
            (f32::from(event.position.y) - stage_top).clamp(0.0, self.viewport_size.1);
        let (img_w, img_h) = self.image_logical_size(image);
        self.viewport.zoom_at(
            factor,
            f32::from(event.position.x),
            stage_cursor_y,
            img_w,
            img_h,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_always_on_top(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let target = !self.always_on_top;
        self.always_on_top = target;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { apply_window_always_on_top(target) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| match result {
                Ok(()) => {
                    let locale = app.locale();
                    let msg = if target {
                        locale.t(TextKey::ViewerAlwaysOnTopOn)
                    } else {
                        locale.t(TextKey::ViewerAlwaysOnTopOff)
                    };
                    app.show_toast(msg, false, cx);
                }
                Err(err) => {
                    app.always_on_top = !target;
                    app.show_toast(err, true, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn canvas_window_drag_active(&self) -> bool {
        let drag_mode = self.frameless_fit_mode
            || ((self.settings.toolbar_disabled() || self.is_compact_window())
                && !self.peeking_top_bar);
        drag_mode
            && !self.has_modal_dialog()
            && self.current_image.as_ref().is_some_and(|img| {
                let (img_w, img_h) = self.image_logical_size(img);
                let draw_w = img_w * self.viewport.zoom();
                let draw_h = img_h * self.viewport.zoom();
                draw_w <= self.viewport_size.0 + 1.0 && draw_h <= self.viewport_size.1 + 1.0
            })
    }

    pub(super) fn can_drag_image(&self) -> bool {
        if self.settings.free_drag_image {
            return self.current_image.is_some();
        }
        self.current_image.as_ref().is_some_and(|img| {
            let (img_w, img_h) = self.image_logical_size(img);
            let draw_w = img_w * self.viewport.zoom();
            let draw_h = img_h * self.viewport.zoom();
            draw_w > self.viewport_size.0 + 0.5 || draw_h > self.viewport_size.1 + 0.5
        })
    }

    pub(super) fn on_middle_mouse_down(
        &mut self,
        _event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        if self.has_modal_dialog() || self.context_menu_pos.is_some() {
            return;
        }
        match self.settings.middle_click_action {
            MiddleClickAction::None => {}
            MiddleClickAction::ToggleFitActual => {
                self.toggle_fit_actual(window, cx);
            }
            MiddleClickAction::CloseWindow => {
                self.save_window_state(window);
                window.remove_window();
            }
        }
    }

    pub(super) fn on_right_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        if self.has_modal_dialog() {
            return;
        }
        if self.should_show_chrome() && f32::from(event.position.y) < TOP_BAR_HEIGHT {
            return;
        }
        self.open_context_menu(event.position, cx);
    }

    pub(super) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        if self.has_modal_dialog() {
            return;
        }
        if self.context_menu_pos.take().is_some() {
            cx.notify();
        }
        if self.should_show_chrome() && f32::from(event.position.y) < TOP_BAR_HEIGHT {
            return;
        }
        if self.show_info {
            self.show_info = false;
            cx.notify();
        }
        if event.click_count >= 2 && self.show_ocr_panel {
            cx.stop_propagation();
            self.close_ocr_panel(cx);
            return;
        }
        if event.click_count >= 2 && self.current_image.is_some() {
            if self.canvas_window_drag_active() {
                cx.stop_propagation();
            }
            if self.frameless_fit_mode {
                self.exit_frameless_fit(window, true, cx);
            } else {
                let stage_top = if self.chrome_is_overlay(window.is_fullscreen()) {
                    0.0
                } else {
                    TOP_BAR_HEIGHT
                };
                let stage_y =
                    (f32::from(event.position.y) - stage_top).clamp(0.0, self.viewport_size.1);
                self.toggle_fit_actual_two_state(f32::from(event.position.x), stage_y, window, cx);
            }
            return;
        }
        if self.canvas_window_drag_active() {
            // 不消费按下事件，交由系统原生 WindowControlArea::Drag (HTCAPTION) 流畅拖动窗口。
            return;
        }
        if self.can_drag_image() {
            self.zoom_anim = None;
            self.is_dragging = true;
            self.last_mouse_pos = Some(event.position);
            cx.notify();
        }
    }

    /// Linux（CSD）没有原生标题栏，顶栏按压后位移超过阈值才向窗口管理器发起拖动。
    ///
    /// 不能直接在按下时调用 `start_window_move`：`_NET_WM_MOVERESIZE` 会让 WM 抓取指针，
    /// 双击的第二下按压就到不了应用，「双击标题栏最大化 / 还原」会失效。
    #[cfg(target_os = "linux")]
    fn handle_linux_titlebar_drag(&mut self, event: &MouseMoveEvent, window: &mut Window) {
        let Some(start) = self.linux_titlebar_press else {
            return;
        };
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.linux_titlebar_press = None;
            return;
        }
        let dx = f32::from(event.position.x - start.x);
        let dy = f32::from(event.position.y - start.y);
        if dx * dx + dy * dy < LINUX_TITLEBAR_DRAG_THRESHOLD * LINUX_TITLEBAR_DRAG_THRESHOLD {
            return;
        }
        self.linux_titlebar_press = None;
        if !window.is_maximized() {
            window.start_window_move();
        }
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        #[cfg_attr(not(target_os = "linux"), allow(unused_variables))] window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(target_os = "linux")]
        self.handle_linux_titlebar_drag(event, window);
        let was_hidden = !self.chrome_visible;
        let mut peek_changed = false;
        let mouse_y = f32::from(event.position.y);
        if (self.settings.toolbar_disabled() || self.is_compact_window())
            && !self.frameless_fit_mode
            && !self.has_modal_dialog()
        {
            let next_peek = if self.peeking_top_bar {
                mouse_y <= TOP_BAR_HEIGHT + 8.0
            } else {
                mouse_y <= 22.0
            };
            if next_peek != self.peeking_top_bar {
                self.peeking_top_bar = next_peek;
                peek_changed = true;
            }
        } else if self.peeking_top_bar {
            self.peeking_top_bar = false;
            peek_changed = true;
        }

        if self.is_dragging
            && let (Some(prev), Some((orig_w, orig_h))) = (
                self.last_mouse_pos,
                self.current_image
                    .as_ref()
                    .map(|img| self.image_logical_size(img)),
            )
        {
            self.mark_active();
            let dx = f32::from(event.position.x - prev.x);
            let dy = f32::from(event.position.y - prev.y);
            self.viewport.pan_by_clamped(
                dx,
                dy,
                orig_w,
                orig_h,
                self.viewport_size.0,
                self.viewport_size.1,
                self.settings.free_drag_image,
            );
            self.last_mouse_pos = Some(event.position);
            cx.notify();
            return;
        }

        // 幻灯片沉浸模式下：指针移动 >= 5px 仅唤醒底部极简控制胶囊，绝不唤醒主工具栏。
        if self.slideshow_active {
            if !self.slideshow_hud_visible && !self.has_modal_dialog() {
                let anchor = *self.chrome_wake_anchor.get_or_insert(event.position);
                let dx = f32::from(event.position.x - anchor.x);
                let dy = f32::from(event.position.y - anchor.y);
                if dx.hypot(dy) < CHROME_WAKE_DEADZONE_PX {
                    self.last_mouse_pos = Some(event.position);
                    return;
                }
                self.chrome_wake_anchor = None;
            }
            self.last_activity = Instant::now();
            if !self.has_modal_dialog() {
                self.wake_slideshow_hud(cx);
            }
            self.last_mouse_pos = Some(event.position);
            return;
        }

        // >= 5px 唤醒死区：工具栏或翻页按钮已自动隐藏时，忽略微小鼠标抖动避免误唤醒。
        let chrome_sleeping =
            !self.chrome_visible && !self.settings.toolbar_disabled() && !self.frameless_fit_mode;
        let nav_sleeping = !self.nav_buttons_visible
            && !self.settings.nav_buttons_disabled()
            && self.files.len() > 1;
        if (chrome_sleeping || nav_sleeping) && !peek_changed && !self.has_modal_dialog() {
            let anchor = *self.chrome_wake_anchor.get_or_insert(event.position);
            let dx = f32::from(event.position.x - anchor.x);
            let dy = f32::from(event.position.y - anchor.y);
            if dx.hypot(dy) < CHROME_WAKE_DEADZONE_PX {
                self.last_mouse_pos = Some(event.position);
                return;
            }
            self.chrome_wake_anchor = None;
        }

        self.last_activity = Instant::now();
        if !self.has_modal_dialog() {
            self.wake_chrome(cx);
            self.wake_nav_buttons(cx);
        }
        self.last_mouse_pos = Some(event.position);
        if was_hidden || peek_changed {
            cx.notify();
        }
    }

    pub(super) fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.is_dragging = false;
        self.last_mouse_pos = None;
        #[cfg(target_os = "linux")]
        {
            self.linux_titlebar_press = None;
        }
    }
}

/// 切换当前 ViewRS 窗口的置顶状态（零 `unsafe`，Windows 原生 `SetWindowPos` / Linux `wmctrl`）。
fn apply_window_always_on_top(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = r#"
$pidVal = [int]$env:VIEWRS_PID
$topmost = $env:VIEWRS_TOPMOST -eq '1'
$hwnd = (Get-Process -Id $pidVal -ErrorAction Stop).MainWindowHandle
if ($hwnd -eq [System.IntPtr]::Zero) { throw '未找到主窗口句柄' }
Add-Type -Namespace ViewRsWin -Name TopmostApi -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError=true)] public static extern bool SetWindowPos(System.IntPtr hWnd, System.IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);' -ErrorAction SilentlyContinue
$after = if ($topmost) { [System.IntPtr]::new(-1) } else { [System.IntPtr]::new(-2) }
$ok = [ViewRsWin.TopmostApi]::SetWindowPos($hwnd, $after, 0, 0, 0, 0, 0x0013)
if (-not $ok) { throw 'SetWindowPos 调用失败' }
"#;
        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
            .env("VIEWRS_PID", std::process::id().to_string())
            .env("VIEWRS_TOPMOST", if enabled { "1" } else { "0" })
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|err| format!("窗口置顶调用失败：{err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("切换窗口置顶失败");
            return Err(format!("窗口置顶失败：{msg}"));
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        let action = if enabled { "add,above" } else { "remove,above" };
        let output = Command::new("wmctrl")
            .args(["-r", ":ACTIVE:", "-b", action])
            .output()
            .map_err(|_| "Linux 窗口置顶需要安装 wmctrl（仅 X11）".to_owned())?;
        if !output.status.success() {
            return Err("当前桌面环境暂不支持窗口置顶".to_owned());
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = enabled;
        Err("当前系统暂不支持窗口置顶".to_owned())
    }
}

/// Windows 端零 `unsafe` 原子还原最大化并按目标物理客户区尺寸定位窗口：
/// - 若处于最大化状态则先调用 `ShowWindow(SW_RESTORE)` 还原，不再拦截用户操作；
/// - 普通状态下围绕当前窗口中心点缩放；
/// - 兜底策略：若来自全屏/最大化，或缩放后任意边缘将超出显示器工作区（不好显示），直接居中显示。
#[cfg(target_os = "windows")]
fn restore_and_position_window_windows(
    target_client_w: i32,
    target_client_h: i32,
    force_center: bool,
    frameless_chrome: bool,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = r#"
$pidVal = [int]$env:VIEWRS_PID
$targetClientW = [Math]::Max(160, [int]$env:VIEWRS_TARGET_W)
$targetClientH = [Math]::Max(96, [int]$env:VIEWRS_TARGET_H)
$forceCenter = $env:VIEWRS_FORCE_CENTER -eq '1'
$framelessChrome = $env:VIEWRS_FRAMELESS_CHROME -eq '1'

$code = @'
using System;
using System.Runtime.InteropServices;

namespace ViewRsWin {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct MONITORINFO {
        public int cbSize;
        public RECT rcMonitor;
        public RECT rcWork;
        public uint dwFlags;
    }

    public static class BoundsApi {
        [DllImport("user32.dll", SetLastError = true)]
        public static extern IntPtr SetProcessDpiAwarenessContext(IntPtr dpiContext);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool IsZoomed(IntPtr hWnd);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll")]
        public static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool GetMonitorInfo(IntPtr hMonitor, ref MONITORINFO lpmi);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool SetWindowPos(
            IntPtr hWnd, IntPtr hWndInsertAfter,
            int X, int Y, int cx, int cy, uint uFlags);

        [DllImport("dwmapi.dll", PreserveSig = true)]
        public static extern int DwmSetWindowAttribute(
            IntPtr hwnd, int attr, ref int attrValue, int attrSize);
    }
}
'@

Add-Type -TypeDefinition $code -ErrorAction SilentlyContinue
try { [void][ViewRsWin.BoundsApi]::SetProcessDpiAwarenessContext([IntPtr]::new(-4)) } catch {}

$hwnd = (Get-Process -Id $pidVal -ErrorAction Stop).MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) { throw '未找到主窗口句柄' }

$wasZoomed = [ViewRsWin.BoundsApi]::IsZoomed($hwnd)
if ($wasZoomed) {
    [void][ViewRsWin.BoundsApi]::ShowWindow($hwnd, 9)
    Start-Sleep -Milliseconds 25
}

# Windows 11 DWM: 无边框贴图模式下隐藏 1px 系统亮边并取消圆角裁剪，退出时恢复默认。
$cornerPref = if ($framelessChrome) { 1 } else { 0 }
$borderColor = if ($framelessChrome) { [int]-2 } else { [int]-1 }
try { [void][ViewRsWin.BoundsApi]::DwmSetWindowAttribute($hwnd, 33, [ref]$cornerPref, 4) } catch {}
try { [void][ViewRsWin.BoundsApi]::DwmSetWindowAttribute($hwnd, 34, [ref]$borderColor, 4) } catch {}

$mon = [ViewRsWin.BoundsApi]::MonitorFromWindow($hwnd, 2)
$mi = New-Object ViewRsWin.MONITORINFO
$mi.cbSize = [System.Runtime.InteropServices.Marshal]::SizeOf($mi)
if (-not [ViewRsWin.BoundsApi]::GetMonitorInfo($mon, [ref]$mi)) {
    throw 'GetMonitorInfo 调用失败'
}

$workL = $mi.rcWork.Left
$workT = $mi.rcWork.Top
$workR = $mi.rcWork.Right
$workB = $mi.rcWork.Bottom
$workW = [Math]::Max(160, $workR - $workL)
$workH = [Math]::Max(96, $workB - $workT)

$wr = New-Object ViewRsWin.RECT
$cr = New-Object ViewRsWin.RECT
$hasRect = [ViewRsWin.BoundsApi]::GetWindowRect($hwnd, [ref]$wr)
$hasClient = [ViewRsWin.BoundsApi]::GetClientRect($hwnd, [ref]$cr)
$borderW = 0
$borderH = 0
if ($hasRect -and $hasClient) {
    $bw = ($wr.Right - $wr.Left) - ($cr.Right - $cr.Left)
    $bh = ($wr.Bottom - $wr.Top) - ($cr.Bottom - $cr.Top)
    if ($bw -ge 0 -and $bw -le 64) { $borderW = $bw }
    if ($bh -ge 0 -and $bh -le 80) { $borderH = $bh }
}

$outerW = [Math]::Min($targetClientW + $borderW, $workW)
$outerH = [Math]::Min($targetClientH + $borderH, $workH)
$centerX = $workL + [int][Math]::Floor(($workW - $outerW) / 2.0)
$centerY = $workT + [int][Math]::Floor(($workH - $outerH) / 2.0)

$x = $centerX
$y = $centerY
if (-not $forceCenter -and -not $wasZoomed -and $hasRect) {
    $curW = $wr.Right - $wr.Left
    $curH = $wr.Bottom - $wr.Top
    if ($curW -gt 0 -and $curH -gt 0) {
        $candX = $wr.Left + [int][Math]::Floor(($curW - $outerW) / 2.0)
        $candY = $wr.Top + [int][Math]::Floor(($curH - $outerH) / 2.0)
        if ($candX -ge $workL -and $candY -ge $workT -and ($candX + $outerW) -le $workR -and ($candY + $outerH) -le $workB) {
            $x = $candX
            $y = $candY
        }
    }
}

$ok = [ViewRsWin.BoundsApi]::SetWindowPos($hwnd, [IntPtr]::Zero, $x, $y, $outerW, $outerH, 0x0034)
if (-not $ok) { throw 'SetWindowPos 调用失败' }
"#;

    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .env("VIEWRS_PID", std::process::id().to_string())
        .env("VIEWRS_TARGET_W", target_client_w.to_string())
        .env("VIEWRS_TARGET_H", target_client_h.to_string())
        .env("VIEWRS_FORCE_CENTER", if force_center { "1" } else { "0" })
        .env(
            "VIEWRS_FRAMELESS_CHROME",
            if frameless_chrome { "1" } else { "0" },
        )
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| format!("窗口定位调用失败：{err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("调整窗口位置失败");
        return Err(format!("调整窗口位置失败：{msg}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_actual_toggle_alternates_without_entering_frameless() {
        // 从适应窗口起连续点击「1:1」：只应在 1:1 与适应窗口之间往返（Issue #88）。
        let mut mode = FitMode::FitWindow;
        let mut steps = Vec::new();
        for _ in 0..4 {
            let step = next_fit_actual_step(mode, false);
            mode = if step == FitActualStep::ActualSize {
                FitMode::ActualSize
            } else {
                FitMode::FitWindow
            };
            steps.push(step);
        }
        assert_eq!(
            steps,
            [
                FitActualStep::ActualSize,
                FitActualStep::FitWindow,
                FitActualStep::ActualSize,
                FitActualStep::FitWindow,
            ]
        );
    }

    #[test]
    fn fit_actual_toggle_resets_manual_zoom_and_leaves_frameless() {
        // 手动缩放后先回到适应窗口；无边框贴图下任何缩放状态都只退出该模式。
        assert_eq!(
            next_fit_actual_step(FitMode::Manual, false),
            FitActualStep::FitWindow
        );
        for mode in [FitMode::FitWindow, FitMode::ActualSize, FitMode::Manual] {
            assert_eq!(
                next_fit_actual_step(mode, true),
                FitActualStep::ExitFrameless
            );
        }
    }
}
