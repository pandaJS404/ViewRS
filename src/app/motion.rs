//! ViewRS 轻量跨平台动效状态机（遵守 `.agents/skills/viewrs-gpui-motion/SKILL.md`）。
//!
//! 所有动效均遵循：可随时中途打断重定位、收敛阈值即停帧（静止 0% 帧开销）、
//! 完整响应 `cx.reduce_motion()` 系统降级。

use std::time::{Duration, Instant};

use crate::viewer::FitMode;

/// 离散缩放过渡时长（双击 / `1:1` / 适应窗口 / `+/-`）。
pub(super) const DISCRETE_ZOOM_DURATION_MS: f32 = 180.0;
/// 无边框贴图进入 / 退出时的纯 GPU 锁帧平滑过渡时长。
pub(super) const FRAMELESS_TRANSITION_MS: f32 = 190.0;
/// 悬浮工具栏 / 翻页按钮唤醒淡入时长。
pub(super) const CHROME_REVEAL_MS: f32 = 140.0;
/// 悬浮工具栏 / 翻页按钮静置淡出时长（非对称慢隐）。
pub(super) const CHROME_HIDE_MS: f32 = 280.0;
/// EXIF 信息浮层展开 / 收起时长。
pub(super) const INFO_PANEL_MS: f32 = 160.0;
/// Toast / HUD 胶囊进场淡入时长。
pub(super) const TOAST_ENTER_MS: f32 = 100.0;
/// Toast / HUD 胶囊退场淡出时长。
pub(super) const TOAST_EXIT_MS: f32 = 220.0;
/// 静置隐藏后唤醒悬浮栏的鼠标位移死区阈值（逻辑像素）。
pub(super) const CHROME_WAKE_DEADZONE_PX: f32 = 5.0;

/// 可中断的非对称透明度渐变状态（用于悬浮工具栏、翻页按钮与信息面板）。
#[derive(Clone, Debug)]
pub(super) struct FadeState {
    value: f32,
    target: f32,
    start_val: f32,
    started: Option<Instant>,
    duration_ms: f32,
}

impl FadeState {
    /// 以指定初始不透明度（`0.0` 或 `1.0`）创建静态状态。
    #[must_use]
    pub(super) fn new(initial: f32) -> Self {
        let clamped = initial.clamp(0.0, 1.0);
        Self {
            value: clamped,
            target: clamped,
            start_val: clamped,
            started: None,
            duration_ms: 0.0,
        }
    }

    /// 立即对齐至指定不透明度，不触发动画帧。
    pub(super) fn snap(&mut self, value: f32) {
        let clamped = value.clamp(0.0, 1.0);
        self.value = clamped;
        self.target = clamped;
        self.start_val = clamped;
        self.started = None;
        self.duration_ms = 0.0;
    }

    /// 设定目标不透明度；若与当前目标不同，则从当前已插值到的 `value` 无缝重定位。
    pub(super) fn set_target(
        &mut self,
        target: f32,
        reveal_ms: f32,
        hide_ms: f32,
        reduce_motion: bool,
    ) {
        let clamped = target.clamp(0.0, 1.0);
        if reduce_motion {
            self.snap(clamped);
            return;
        }
        if (self.target - clamped).abs() < 0.001 {
            return;
        }
        let dist = (clamped - self.value).abs();
        if dist < 0.001 {
            self.snap(clamped);
            return;
        }
        let base_ms = if clamped > self.value {
            reveal_ms
        } else {
            hide_ms
        };
        // 按剩余路程比例缩放时长，避免中途折返时发慢。
        self.start_val = self.value;
        self.target = clamped;
        self.duration_ms = (base_ms * dist).max(30.0);
        self.started = Some(Instant::now());
    }

    /// 推进一帧；返回 `true` 表示仍在过渡中，需要继续请求下一动画帧。
    pub(super) fn advance(&mut self, reduce_motion: bool) -> bool {
        if reduce_motion {
            self.snap(self.target);
            return false;
        }
        let Some(started) = self.started else {
            self.value = self.target;
            return false;
        };
        let raw = if self.duration_ms <= 0.0 {
            1.0
        } else {
            (started.elapsed().as_secs_f32() * 1000.0 / self.duration_ms).clamp(0.0, 1.0)
        };
        let ease = 1.0 - (1.0 - raw).powi(3);
        self.value = self.start_val + (self.target - self.start_val) * ease;
        if raw >= 1.0 || (self.target - self.value).abs() < 0.001 {
            self.snap(self.target);
            false
        } else {
            true
        }
    }

    /// 当前不透明度（`0.0..=1.0`）。
    #[must_use]
    pub(super) fn value(&self) -> f32 {
        self.value
    }

    /// 是否仍可见（`<= 0.01` 时停止渲染以禁用命中测试并归零渲染开销）。
    #[must_use]
    pub(super) fn is_visible(&self) -> bool {
        self.value > 0.01
    }
}

/// 可中断的离散缩放与平移过渡（双击 / `1:1` / 适应窗口 / `+/-`）。
#[derive(Clone, Debug)]
pub(super) struct ZoomAnimState {
    pub(super) from_zoom: f32,
    pub(super) from_pan_x: f32,
    pub(super) from_pan_y: f32,
    pub(super) to_zoom: f32,
    pub(super) to_pan_x: f32,
    pub(super) to_pan_y: f32,
    pub(super) to_mode: FitMode,
    started: Instant,
    duration_ms: f32,
}

impl ZoomAnimState {
    /// 当起点与终点存在可感知变化时创建缩放过渡，否则返回 `None` 直接落位。
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn start(
        from_zoom: f32,
        from_pan_x: f32,
        from_pan_y: f32,
        to_zoom: f32,
        to_pan_x: f32,
        to_pan_y: f32,
        to_mode: FitMode,
        reduce_motion: bool,
    ) -> Option<Self> {
        if reduce_motion {
            return None;
        }
        if (to_zoom - from_zoom).abs() < 0.001
            && (to_pan_x - from_pan_x).abs() < 0.5
            && (to_pan_y - from_pan_y).abs() < 0.5
        {
            return None;
        }
        Some(Self {
            from_zoom,
            from_pan_x,
            from_pan_y,
            to_zoom,
            to_pan_x,
            to_pan_y,
            to_mode,
            started: Instant::now(),
            duration_ms: DISCRETE_ZOOM_DURATION_MS,
        })
    }

    /// 采样当前帧的 `(zoom, pan_x, pan_y, finished)`；采用强 ease-out 四次缓动贴合 macOS 手感。
    #[must_use]
    pub(super) fn sample(&self, reduce_motion: bool) -> (f32, f32, f32, bool) {
        if reduce_motion || self.duration_ms <= 0.0 {
            return (self.to_zoom, self.to_pan_x, self.to_pan_y, true);
        }
        let raw =
            (self.started.elapsed().as_secs_f32() * 1000.0 / self.duration_ms).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - raw).powi(4);
        let zoom = self.from_zoom + (self.to_zoom - self.from_zoom) * ease;
        let pan_x = self.from_pan_x + (self.to_pan_x - self.from_pan_x) * ease;
        let pan_y = self.from_pan_y + (self.to_pan_y - self.from_pan_y) * ease;
        let finished = raw >= 1.0
            || ((self.to_zoom - zoom).abs() < 0.001
                && (self.to_pan_x - pan_x).abs() < 0.5
                && (self.to_pan_y - pan_y).abs() < 0.5);
        if finished {
            (self.to_zoom, self.to_pan_x, self.to_pan_y, true)
        } else {
            (zoom, pan_x, pan_y, false)
        }
    }
}

/// 无边框贴图进入 / 退出时的纯 GPU 锁帧平滑过渡（单次窗口定位后在 GPUI 渲染管线内 60–144fps 缓动落位，
/// 彻底避免多帧 `SetWindowPos` 反复阻塞 DXGI `SwapChain::ResizeBuffers`）。
#[derive(Clone, Copy, Debug)]
pub(super) struct FramelessAnimState {
    from_scale: f32,
    from_opacity: f32,
    started: Instant,
    duration_ms: f32,
}

impl FramelessAnimState {
    /// 创建进入或退出无边框贴图的 GPU 过渡；遵循系统 `reduce_motion` 降级。
    #[must_use]
    pub(super) fn start(entering: bool, reduce_motion: bool) -> Option<Self> {
        if reduce_motion {
            return None;
        }
        let (from_scale, from_opacity) = if entering { (0.90, 0.45) } else { (0.88, 0.55) };
        Some(Self {
            from_scale,
            from_opacity,
            started: Instant::now(),
            duration_ms: FRAMELESS_TRANSITION_MS,
        })
    }

    /// 采样当前帧的 `(scale, opacity, finished)`；四次强 ease-out 曲线保证起手利落、收尾丝滑。
    #[must_use]
    pub(super) fn sample(&self, reduce_motion: bool) -> (f32, f32, bool) {
        if reduce_motion || self.duration_ms <= 0.0 {
            return (1.0, 1.0, true);
        }
        let raw =
            (self.started.elapsed().as_secs_f32() * 1000.0 / self.duration_ms).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - raw).powi(4);
        let scale = self.from_scale + (1.0 - self.from_scale) * ease;
        let opacity = self.from_opacity + (1.0 - self.from_opacity) * ease.powf(0.75);
        let finished =
            raw >= 1.0 || ((1.0 - scale).abs() < 0.0005 && (1.0 - opacity).abs() < 0.001);
        if finished {
            (1.0, 1.0, true)
        } else {
            (scale, opacity, false)
        }
    }
}

/// 三段式 HUD / Toast 胶囊动效（入场 `~100ms` → 静止停留零帧消耗 → 退场 `~220ms`）。
#[derive(Clone, Debug)]
pub(super) struct ToastAnimState {
    started: Instant,
    hold_duration: Duration,
    exiting_since: Option<Instant>,
}

impl ToastAnimState {
    /// 启动新的 Toast 生命周期。
    #[must_use]
    pub(super) fn new(hold_duration: Duration) -> Self {
        Self {
            started: Instant::now(),
            hold_duration,
            exiting_since: None,
        }
    }

    /// 进入退场淡出阶段。
    pub(super) fn begin_exit(&mut self) {
        if self.exiting_since.is_none() {
            self.exiting_since = Some(Instant::now());
        }
    }

    /// 返回 `(opacity, y_offset_px, needs_next_frame, finished_and_clear)`。
    ///
    /// 停留阶段 `needs_next_frame` 为 `false`，确保静止阅读期 0% 动画帧开销。
    #[must_use]
    pub(super) fn sample(&self, reduce_motion: bool) -> (f32, f32, bool, bool) {
        if let Some(exit_start) = self.exiting_since {
            if reduce_motion {
                return (0.0, 0.0, false, true);
            }
            let raw = (exit_start.elapsed().as_secs_f32() * 1000.0 / TOAST_EXIT_MS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - raw).powi(3);
            let opacity = 1.0 - ease;
            if raw >= 1.0 || opacity <= 0.01 {
                return (0.0, 0.0, false, true);
            }
            return (opacity, -2.0 * ease, true, false);
        }

        if reduce_motion {
            return (1.0, 0.0, false, false);
        }

        let elapsed_ms = self.started.elapsed().as_secs_f32() * 1000.0;
        if elapsed_ms < TOAST_ENTER_MS {
            let raw = (elapsed_ms / TOAST_ENTER_MS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - raw).powi(3);
            return (ease, -4.0 * (1.0 - ease), true, false);
        }
        let _ = self.hold_duration;
        (1.0, 0.0, false, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_state_respects_reduce_motion_and_retargets_without_snapping() {
        let mut fade = FadeState::new(1.0);
        fade.set_target(0.0, CHROME_REVEAL_MS, CHROME_HIDE_MS, true);
        assert_eq!(fade.value(), 0.0);
        assert!(!fade.is_visible());
        assert!(!fade.advance(true));

        let mut smooth = FadeState::new(0.0);
        smooth.set_target(1.0, CHROME_REVEAL_MS, CHROME_HIDE_MS, false);
        assert!(smooth.started.is_some());
        // 中途反转目标应从当前值出发，不应硬跳回 1.0
        smooth.value = 0.45;
        smooth.set_target(0.0, CHROME_REVEAL_MS, CHROME_HIDE_MS, false);
        assert!((smooth.start_val - 0.45).abs() < 1e-4);
        assert!(smooth.duration_ms < CHROME_HIDE_MS);
    }

    #[test]
    fn zoom_anim_skips_when_reduced_or_negligible() {
        assert!(
            ZoomAnimState::start(1.0, 0.0, 0.0, 2.0, 10.0, 10.0, FitMode::Manual, true).is_none()
        );
        assert!(
            ZoomAnimState::start(1.0, 0.0, 0.0, 1.0001, 0.1, 0.1, FitMode::ActualSize, false)
                .is_none()
        );
        let anim =
            ZoomAnimState::start(0.5, 0.0, 0.0, 1.0, 40.0, -20.0, FitMode::ActualSize, false)
                .expect("significant delta should animate");
        let (z, px, py, done) = anim.sample(true);
        assert!(done);
        assert_eq!((z, px, py), (1.0, 40.0, -20.0));
    }

    #[test]
    fn frameless_anim_respects_reduce_motion_and_converges() {
        assert!(FramelessAnimState::start(true, true).is_none());
        assert!(FramelessAnimState::start(false, true).is_none());
        let anim = FramelessAnimState::start(true, false).expect("should animate entering");
        let (s, o, done) = anim.sample(true);
        assert!(done);
        assert_eq!((s, o), (1.0, 1.0));
    }

    #[test]
    fn toast_anim_idle_during_hold_and_clears_after_exit() {
        let mut toast = ToastAnimState::new(Duration::from_millis(1000));
        let (op, dy, need_frame, done) = toast.sample(true);
        assert_eq!((op, dy, need_frame, done), (1.0, 0.0, false, false));

        toast.begin_exit();
        let (op, _, need_frame, done) = toast.sample(true);
        assert_eq!((op, need_frame, done), (0.0, false, true));
    }
}
