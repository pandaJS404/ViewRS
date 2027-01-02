//! 视口缩放/适应、无边框贴合置顶模式、键鼠手势输入与窗口置顶控制。

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui::{
    Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, ScrollDelta, ScrollEvent,
    Window, px,
};

use super::ViewRsApp;
use super::motion::{CHROME_WAKE_DEADZONE_PX, FramelessAnimState, ZoomAnimState};
use super::theme::TOP_BAR_HEIGHT;
use crate::decoder::{self, Rotation};
use crate::settings::{MiddleClickAction, WheelAction};
use crate::viewer::{FitMode, Viewport};

/// 窗口尺寸定位与无边框贴图模式切换类型。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FramelessBoundsMode {
    /// 已处于无边框贴图模式内的尺寸更新（切图 / 旋转 / 拖边横纵比吸附），不重播进出动效。
    ResizeInPlace,
    /// 无边框模式下的高速滚轮等比缩放窗口（不刷新 DWM 边框、零闪烁）。
    ResizeFast,
    /// 进入无边框贴图：单次定位完成后隐藏工具栏并播放 190ms 纯 GPU 锁帧落位过渡。
    Enter,
    /// 退出无边框贴图：单次定位完成后恢复工具栏、原位坐标/最大化及缩放/1:1 状态并播放 190ms 纯 GPU 锁帧过渡。
    Exit,
}

/// 顶栏 / 无边框画布按压后触发系统原生拖窗的位移阈值（逻辑像素），低于此值视为单击 / 双击。
#[cfg(any(target_os = "windows", target_os = "linux"))]
const WINDOW_DRAG_THRESHOLD: f32 = 3.0;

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
                        self.schedule_idle_memory_trim(self.load_generation, 1200, cx);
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
        let gen_atomic = Arc::clone(&self.load_gen_atomic);
        self.full_res_loading_gen = Some(generation);

        cx.spawn(async move |this, cx| {
            // 160ms 稳定防抖：在 1:1 模式下快速连翻多张 4K/8K/16K 图时，
            // 不在后台线程池并发堆叠多份 33–274 MiB 全尺寸解码缓冲，彻底防止堆碎片和常驻内存暴涨。
            cx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            if gen_atomic.load(Ordering::Acquire) != generation {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    if gen_atomic.load(Ordering::Acquire) != generation {
                        return None;
                    }
                    let mut full = match decoder::decode_file_for_display_full(&path) {
                        Ok(img) => img,
                        Err(err) => return Some(Err(err)),
                    };
                    if gen_atomic.load(Ordering::Acquire) != generation {
                        return None;
                    }
                    for _ in 0..(turns % 4) {
                        full = full.rotated(Rotation::Cw90);
                    }
                    Some(Ok::<_, decoder::DecodeError>(Arc::new(full)))
                })
                .await;
            let Some(result) = result else {
                return;
            };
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
                    app.schedule_idle_memory_trim(generation, 1800, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn enter_frameless_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            #[cfg(target_os = "windows")]
            {
                self.pre_frameless_win32_bounds = if was_fullscreen {
                    None
                } else {
                    crate::win32_window::capture_window_bounds()
                };
            }
            let (cur_zoom, cur_pan_x, cur_pan_y, cur_mode) = self.zoom_anim.as_ref().map_or(
                (
                    self.viewport.zoom(),
                    self.viewport.pan_x(),
                    self.viewport.pan_y(),
                    self.viewport.mode(),
                ),
                |anim| (anim.to_zoom, anim.to_pan_x, anim.to_pan_y, anim.to_mode),
            );
            self.pre_frameless_viewport =
                Some((self.current_index, cur_zoom, cur_pan_x, cur_pan_y, cur_mode));
            if was_fullscreen || was_maximized {
                // 全屏或最大化下进入无边框贴图：使用显示器安全工作区作为贴合上限，
                // 退出时恢复到一个居中且舒适的常规窗口尺寸（Windows 非全屏最大化则按原位最大化还原）。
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

        self.pending_frameless_resize = false;
        self.zoom_anim = None;
        self.apply_window_bounds(
            target_w,
            target_h,
            was_fullscreen || was_maximized,
            was_fullscreen,
            FramelessBoundsMode::Enter,
            window,
            cx,
        );
    }

    pub(super) fn exit_frameless_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.frameless_fit_mode {
            return;
        }
        self.pending_frameless_resize = false;
        self.frameless_aspect_snap_seq = self.frameless_aspect_snap_seq.wrapping_add(1);
        self.frameless_budget_size = None;
        self.zoom_anim = None;
        if let Some((prev_w, prev_h)) = self.pre_frameless_size.take() {
            self.apply_window_bounds(
                prev_w,
                prev_h,
                false,
                false,
                FramelessBoundsMode::Exit,
                window,
                cx,
            );
        } else {
            self.finish_frameless_transition(FramelessBoundsMode::Exit, window, cx);
        }
    }

    /// 退出无边框贴图后恢复进入前的视图模式（如 `1:1` 实际尺寸及平移偏移），避免退出无边框时丢掉 `1:1` 状态。
    fn restore_post_frameless_viewport(&mut self, window: &Window, cx: &mut Context<Self>) {
        let stage = self.stage_size(window);
        self.viewport_size = stage;
        let saved = self.pre_frameless_viewport.take();
        if let Some(image) = self.current_image.as_ref() {
            let (img_w, img_h) = self.image_logical_size(image);
            match saved {
                Some((saved_idx, _, saved_pan_x, saved_pan_y, FitMode::ActualSize)) => {
                    if saved_idx == self.current_index {
                        self.viewport.set_zoom_pan_mode(
                            1.0,
                            saved_pan_x,
                            saved_pan_y,
                            FitMode::ActualSize,
                        );
                        self.viewport.clamp_pan(img_w, img_h, stage.0, stage.1);
                    } else {
                        self.viewport
                            .set_zoom_pan_mode(1.0, 0.0, 0.0, FitMode::ActualSize);
                    }
                    self.maybe_upgrade_proxy_to_full(window, cx);
                }
                Some((saved_idx, saved_zoom, saved_pan_x, saved_pan_y, FitMode::Manual))
                    if saved_idx == self.current_index =>
                {
                    self.viewport.set_zoom_pan_mode(
                        saved_zoom,
                        saved_pan_x,
                        saved_pan_y,
                        FitMode::Manual,
                    );
                    self.viewport.clamp_pan(img_w, img_h, stage.0, stage.1);
                    self.maybe_upgrade_proxy_to_full(window, cx);
                }
                _ => {
                    self.viewport.reset_fit(img_w, img_h, stage.0, stage.1);
                }
            }
        }
    }

    /// 窗口单次定位完成后统一落地无边框状态、视口模式与纯 GPU 锁帧平滑过渡（零 1 帧挤压闪动）。
    fn finish_frameless_transition(
        &mut self,
        mode: FramelessBoundsMode,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.display_scale_factor = window.scale_factor().max(1.0);
        match mode {
            FramelessBoundsMode::ResizeInPlace | FramelessBoundsMode::ResizeFast => {
                let stage = self.stage_size(window);
                self.viewport_size = stage;
                if let Some(image) = self.current_image.as_ref() {
                    let (img_w, img_h) = self.image_logical_size(image);
                    self.viewport.reset_fit(img_w, img_h, stage.0, stage.1);
                }
            }
            FramelessBoundsMode::Enter => {
                self.frameless_fit_mode = true;
                self.pending_frameless_resize = false;
                self.pending_auto_frameless = false;
                if !self.settings.remembered_frameless {
                    self.settings.remembered_frameless = true;
                    crate::settings::save_settings(&self.settings);
                }
                self.show_info = false;
                self.zoom_anim = None;
                self.frameless_hud_visible = false;
                self.frameless_hud_hovered = false;
                self.frameless_window_hovered = false;
                self.frameless_hud_timer_active = false;
                self.frameless_hud_fade.snap(0.0);
                self.frameless_drag_press = None;
                let stage = self.stage_size(window);
                self.viewport_size = stage;
                if let Some(image) = self.current_image.as_ref() {
                    let (img_w, img_h) = self.image_logical_size(image);
                    self.viewport.reset_fit(img_w, img_h, stage.0, stage.1);
                }
                self.maybe_upgrade_proxy_to_full(window, cx);
                self.frameless_anim = FramelessAnimState::start(true, cx.reduce_motion());
                #[cfg(not(target_os = "macos"))]
                if self.settings.frameless_auto_top && !self.always_on_top {
                    self.frameless_temp_topmost = true;
                    self.always_on_top = true;
                    self.apply_topmost_silent(true, cx);
                }
            }
            FramelessBoundsMode::Exit => {
                self.frameless_fit_mode = false;
                self.pending_frameless_resize = false;
                self.pending_auto_frameless = false;
                if self.settings.remembered_frameless {
                    self.settings.remembered_frameless = false;
                    crate::settings::save_settings(&self.settings);
                }
                self.frameless_aspect_snap_seq = self.frameless_aspect_snap_seq.wrapping_add(1);
                self.frameless_budget_size = None;
                self.zoom_anim = None;
                self.frameless_opacity_pct = 100;
                self.frameless_hud_visible = false;
                self.frameless_hud_hovered = false;
                self.frameless_window_hovered = false;
                self.frameless_hud_timer_active = false;
                self.frameless_hud_fade.snap(0.0);
                self.frameless_drag_press = None;
                if self.frameless_temp_topmost {
                    self.frameless_temp_topmost = false;
                    if self.always_on_top {
                        self.always_on_top = false;
                        self.apply_topmost_silent(false, cx);
                    }
                }
                self.restore_post_frameless_viewport(window, cx);
                self.frameless_anim = FramelessAnimState::start(false, cx.reduce_motion());
            }
        }
        cx.notify();
    }

    /// 静默设置窗口置顶（供无边框自动置顶与退出恢复使用，不弹提示）。
    fn apply_topmost_silent(&self, enabled: bool, cx: &mut Context<Self>) {
        let task = cx
            .background_executor()
            .spawn(async move { apply_window_always_on_top(enabled) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            if result.is_err() {
                let _ = this.update(cx, |app, cx| {
                    app.always_on_top = !enabled;
                    app.frameless_temp_topmost = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// 全屏切换（`F11` / 顶栏 / 右键菜单）：若当前处于无边框贴图模式，
    /// 同步还原 Windows DWM 边框圆角、100% 不透明度与自动置顶状态，避免退出全屏后边框丢失。
    pub(super) fn toggle_fullscreen_clean(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        if self.frameless_fit_mode {
            self.frameless_fit_mode = false;
            self.pending_auto_frameless = false;
            if self.settings.remembered_frameless {
                self.settings.remembered_frameless = false;
                crate::settings::save_settings(&self.settings);
            }
            self.pre_frameless_size = None;
            self.pre_frameless_viewport = None;
            self.frameless_budget_size = None;
            self.frameless_anim = None;
            self.frameless_opacity_pct = 100;
            self.frameless_hud_visible = false;
            self.frameless_hud_hovered = false;
            self.frameless_window_hovered = false;
            self.frameless_hud_timer_active = false;
            self.frameless_hud_fade.snap(0.0);
            self.frameless_drag_press = None;
            self.frameless_bounds_gen = self.frameless_bounds_gen.wrapping_add(1);
            if self.frameless_temp_topmost {
                self.frameless_temp_topmost = false;
                if self.always_on_top {
                    self.always_on_top = false;
                    self.apply_topmost_silent(false, cx);
                }
            }
            #[cfg(target_os = "windows")]
            {
                self.pre_frameless_win32_bounds = None;
                cx.spawn_in(window, async move |_, _| {
                    let _ = crate::win32_window::restore_normal_chrome();
                })
                .detach();
            }
        }
        window.toggle_fullscreen();
        cx.notify();
    }

    /// 调节无边框窗口透明度（`25..=100`）；仅 Windows 生效。
    #[cfg(target_os = "windows")]
    pub(super) fn set_frameless_opacity(&mut self, pct: u8, cx: &mut Context<Self>) {
        let clamped = pct.clamp(25, 100);
        if self.frameless_opacity_pct == clamped {
            return;
        }
        self.frameless_opacity_pct = clamped;
        let _ = crate::win32_window::set_window_opacity(clamped);
        self.wake_frameless_hud(cx);
        cx.notify();
    }

    /// 悬浮工具栏点击循环切换常用透明度档位：`100% → 80% → 60% → 40% → 100%`。
    #[cfg(target_os = "windows")]
    pub(super) fn cycle_frameless_opacity(&mut self, cx: &mut Context<Self>) {
        let next = match self.frameless_opacity_pct {
            86..=100 => 80,
            66..=85 => 60,
            46..=65 => 40,
            _ => 100,
        };
        self.set_frameless_opacity(next, cx);
    }

    /// 无边框贴图模式下通过滚轮等比放大 / 缩小整个贴图窗口（`160×96` ～ 显示器工作区上限）。
    fn resize_frameless_by_wheel(
        &mut self,
        factor: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (img_w, img_h) = self.image_logical_size(image);
        if img_w <= 0.0 || img_h <= 0.0 {
            return;
        }
        let cur = window.viewport_size();
        let cur_w = f32::from(cur.width).max(1.0);
        let cur_h = f32::from(cur.height).max(1.0);
        let (max_w, max_h) = window
            .display(cx)
            .map(|d| {
                let b = d.bounds();
                (
                    (f32::from(b.size.width) * 0.96).max(160.0),
                    (f32::from(b.size.height) * 0.94).max(96.0),
                )
            })
            .unwrap_or((cur_w.max(1280.0), cur_h.max(720.0)));

        let cur_scale = (cur_w / img_w).min(cur_h / img_h);
        let max_scale = (max_w / img_w).min(max_h / img_h).max(0.05);
        let min_scale = (160.0 / img_w).max(96.0 / img_h).min(max_scale);
        let next_scale = (cur_scale * factor).clamp(min_scale, max_scale);
        let target_w = (img_w * next_scale).round().max(160.0);
        let target_h = (img_h * next_scale).round().max(96.0);
        if (target_w - cur_w).abs() < 1.0 && (target_h - cur_h).abs() < 1.0 {
            return;
        }
        self.frameless_budget_size = Some((target_w, target_h));
        self.apply_window_bounds(
            target_w,
            target_h,
            false,
            false,
            FramelessBoundsMode::ResizeFast,
            window,
            cx,
        );
    }

    /// 统一调整窗口尺寸并处理全屏退出竞态、最大化还原及屏幕工作区越界居中兜底。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_window_bounds(
        &mut self,
        target_w: f32,
        target_h: f32,
        force_center: bool,
        wait_for_fullscreen_exit: bool,
        mode: FramelessBoundsMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.frameless_bounds_gen = self.frameless_bounds_gen.wrapping_add(1);
        let expected_gen = self.frameless_bounds_gen;
        // 屏蔽程序自身改尺寸触发的 140ms 横纵比吸附，杜绝切换时二次抽动。
        self.frameless_aspect_snap_seq = self.frameless_aspect_snap_seq.wrapping_add(1);
        self.frameless_suppress_snap_until = Some(Instant::now() + Duration::from_millis(260));

        #[cfg(target_os = "windows")]
        {
            let scale = window.scale_factor().max(0.5);
            let target_w_phys = (target_w * scale).round().max(160.0) as i32;
            let target_h_phys = (target_h * scale).round().max(96.0) as i32;
            let saved_restore = if mode == FramelessBoundsMode::Exit {
                self.pre_frameless_win32_bounds.take()
            } else {
                None
            };

            // 必须在 `cx.spawn_in` 的事件循环空闲拍（未借用 GPUI `Window` 时）调用 `SetWindowPos`，
            // 否则同步触发的 `WM_SIZE` 会因 GPUI 重入借用失败被丢弃，导致渲染表面与窗口尺寸错位。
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

                let res = match mode {
                    FramelessBoundsMode::Exit => {
                        if let Some(saved) = saved_restore {
                            crate::win32_window::restore_saved_window_bounds(saved)
                        } else {
                            crate::win32_window::restore_and_position_window(
                                target_w_phys,
                                target_h_phys,
                                force_center,
                                false,
                            )
                        }
                    }
                    FramelessBoundsMode::ResizeFast => {
                        crate::win32_window::resize_frameless_window_fast(
                            target_w_phys,
                            target_h_phys,
                        )
                    }
                    FramelessBoundsMode::Enter | FramelessBoundsMode::ResizeInPlace => {
                        crate::win32_window::restore_and_position_window(
                            target_w_phys,
                            target_h_phys,
                            force_center,
                            true,
                        )
                    }
                };

                let _ = this.update_in(cx, |app, window, cx| {
                    if app.frameless_bounds_gen != expected_gen {
                        return;
                    }
                    app.frameless_suppress_snap_until =
                        Some(Instant::now() + Duration::from_millis(260));
                    if res.is_err() {
                        window.resize(gpui::size(px(target_w), px(target_h)));
                    }
                    app.finish_frameless_transition(mode, window, cx);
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
                        app.finish_frameless_transition(mode, window, cx);
                    });
                })
                .detach();
            } else {
                window.resize(gpui::size(px(target_w), px(target_h)));
                self.finish_frameless_transition(mode, window, cx);
            }
        }
    }

    pub(super) fn toggle_frameless_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, cx);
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
        self.frameless_anim = None;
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
            self.pre_frameless_viewport = None;
            self.exit_frameless_fit(window, cx);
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
        self.remember_image_zoom();
        cx.notify();
    }

    pub(super) fn set_actual_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.display_scale_factor = window.scale_factor().max(1.0);
        if self.frameless_fit_mode {
            self.pre_frameless_viewport =
                Some((self.current_index, 1.0, 0.0, 0.0, FitMode::ActualSize));
            self.exit_frameless_fit(window, cx);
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
        self.remember_image_zoom();
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_fit_actual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, cx);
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
        // 纯两态切换（适应窗口 ↔ 1:1 实际尺寸，refs #88）；无边框贴图保留在快捷键 3 与右键菜单。
        match self.viewport.mode() {
            FitMode::ActualSize | FitMode::Manual => {
                self.viewport
                    .reset_fit(img_w, img_h, self.viewport_size.0, self.viewport_size.1);
            }
            FitMode::FitWindow => {
                self.viewport.toggle_fit_or_actual(
                    img_w,
                    img_h,
                    self.viewport_size.0,
                    self.viewport_size.1,
                );
            }
        }
        self.animate_zoom_from(from_zoom, from_pan_x, from_pan_y, cx);
        self.remember_image_zoom();
        self.maybe_upgrade_proxy_to_full(window, cx);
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
        self.remember_image_zoom();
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
            self.stop_slideshow(window, cx);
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
            self.exit_frameless_fit(window, cx);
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
        if self.settings.toolbar_disabled() {
            self.settings.toolbar_hide_secs = 0;
            self.chrome_visible = true;
            self.peeking_top_bar = false;
            self.persist_settings();
        } else {
            self.settings.toolbar_hide_secs = crate::settings::TOOLBAR_HIDE_OFF;
            self.chrome_visible = false;
            self.peeking_top_bar = false;
            self.persist_settings();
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
        self.frameless_anim = None;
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
        #[cfg(target_os = "windows")]
        if self.frameless_fit_mode && event.modifiers.alt {
            let delta: i16 = if raw_y > 0.0 { 5 } else { -5 };
            let next = (i16::from(self.frameless_opacity_pct) + delta).clamp(25, 100) as u8;
            self.set_frameless_opacity(next, cx);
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
        self.frameless_anim = None;
        let step = self.settings.wheel_zoom_factor();
        let factor = if is_pixels {
            step.powf((raw_y / 48.0).clamp(-3.0, 3.0))
        } else if raw_y > 0.0 {
            step
        } else {
            1.0 / step
        };
        if self.frameless_fit_mode {
            self.resize_frameless_by_wheel(factor, window, cx);
            return;
        }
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
        // 手动切换置顶后清除临时标记，确保退出无边框时尊重用户手动选择。
        self.frameless_temp_topmost = false;
        let target = !self.always_on_top;
        self.always_on_top = target;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { apply_window_always_on_top(target) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if let Err(err) = result {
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
        let effective_zoom = self
            .zoom_anim
            .as_ref()
            .map_or(self.viewport.zoom(), |anim| anim.to_zoom);
        self.current_image.as_ref().is_some_and(|img| {
            let (img_w, img_h) = self.image_logical_size(img);
            let draw_w = img_w * effective_zoom;
            let draw_h = img_h * effective_zoom;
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
            self.is_dragging = false;
            self.last_mouse_pos = None;
            self.frameless_drag_press = None;
            if self.canvas_window_drag_active() {
                cx.stop_propagation();
            }
            if self.frameless_fit_mode {
                self.exit_frameless_fit(window, cx);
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
            // Windows / Linux 无边框贴图模式下用 3px 阈值触发异步原生拖窗，
            // 避免静态 HTCAPTION 区域屏蔽全屏悬停高频工具栏、双击与右键菜单。
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            if self.frameless_fit_mode {
                self.frameless_drag_press = Some(event.position);
                return;
            }
            // 不消费按下事件，交由系统原生 WindowControlArea::Drag (HTCAPTION) 流畅拖动窗口。
            return;
        }
        if self.can_drag_image() {
            self.frameless_anim = None;
            // 拖图若在 180ms 缩放动画期间按下，先落地目标缩放倍率与模式，避免 1:1 状态卡在半路掉落。
            if let Some(prev_anim) = self.zoom_anim.take() {
                self.viewport.set_zoom_pan_mode(
                    prev_anim.to_zoom,
                    prev_anim.to_pan_x,
                    prev_anim.to_pan_y,
                    prev_anim.to_mode,
                );
            }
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
        if dx * dx + dy * dy < WINDOW_DRAG_THRESHOLD * WINDOW_DRAG_THRESHOLD {
            return;
        }
        self.linux_titlebar_press = None;
        if !window.is_maximized() {
            window.start_window_move();
        }
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    fn handle_frameless_window_drag(
        &mut self,
        event: &MouseMoveEvent,
        #[cfg_attr(not(target_os = "linux"), allow(unused_variables))] window: &mut Window,
    ) -> bool {
        let Some(start) = self.frameless_drag_press else {
            return false;
        };
        if !self.frameless_fit_mode || event.pressed_button != Some(gpui::MouseButton::Left) {
            self.frameless_drag_press = None;
            return false;
        }
        let dx = f32::from(event.position.x - start.x);
        let dy = f32::from(event.position.y - start.y);
        if dx * dx + dy * dy < WINDOW_DRAG_THRESHOLD * WINDOW_DRAG_THRESHOLD {
            return false;
        }
        self.frameless_drag_press = None;
        self.is_dragging = false;
        #[cfg(target_os = "windows")]
        {
            crate::win32_window::start_window_drag();
        }
        #[cfg(target_os = "linux")]
        if !window.is_maximized() {
            window.start_window_move();
        }
        true
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        #[cfg_attr(not(target_os = "linux"), allow(unused_variables))] window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(target_os = "linux")]
        self.handle_linux_titlebar_drag(event, window);
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        if self.handle_frameless_window_drag(event, window) {
            return;
        }
        let mouse_y = f32::from(event.position.y);
        if self.frameless_fit_mode && !self.has_modal_dialog() && self.context_menu_pos.is_none() {
            // 仅在鼠标移入窗口顶部感应区时浮现无边框工具栏（带滞回防闪烁），移到画面中部/底部立即安静收起。
            let win_h = self.window_size.1.max(1.0);
            let enter_zone = (win_h * 0.22).clamp(44.0, 72.0);
            let leave_zone = (enter_zone + 24.0).min((win_h * 0.45).max(enter_zone));
            let in_top_zone = if self.frameless_hud_visible || self.frameless_hud_hovered {
                mouse_y <= leave_zone
            } else {
                mouse_y <= enter_zone
            };
            if in_top_zone {
                self.wake_frameless_hud(cx);
            } else if self.frameless_hud_visible && !self.frameless_hud_hovered {
                self.frameless_hud_visible = false;
                self.frameless_hud_timer_active = false;
                cx.notify();
            }
        }
        let was_hidden = !self.chrome_visible;
        let mut peek_changed = false;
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
        self.frameless_drag_press = None;
        #[cfg(target_os = "linux")]
        {
            self.linux_titlebar_press = None;
        }
    }
}

/// 切换当前 ViewRS 窗口的置顶状态（Windows 进程内 `SetWindowPos` / Linux `wmctrl`）。
fn apply_window_always_on_top(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        crate::win32_window::set_always_on_top(enabled)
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
