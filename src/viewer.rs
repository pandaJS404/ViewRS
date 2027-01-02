//! 视口缩放与平移数学模型（Clean-Room 参考 `ggand0/viewskater`）。
//!
//! 保持纯数值计算与 UI 框架解耦，支持 100% 满框等比适应、光标中心缩放、适应/1:1 切换与平移边界约束。

/// 最小缩放倍率（0.5%，确保 128000px 超长条漫/长截图也能在适应模式完整贴合窗口）。
pub const MIN_ZOOM: f32 = 0.005;
/// 最大缩放倍率（1000%）。
pub const MAX_ZOOM: f32 = 10.0;
/// 键盘单步缩放系数。
pub const ZOOM_STEP: f32 = 1.25;
/// 视口缩放模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FitMode {
    /// 自动等比缩放以完整贴合可用窗口宽高（100% contain，无多余边距）。
    #[default]
    FitWindow,
    /// 1:1 实际像素尺寸显示。
    ActualSize,
    /// 用户手动缩放或平移后的自由模式。
    Manual,
}

/// 视口变换状态：以窗口中心为原点记录偏移 `(pan_x, pan_y)` 与缩放倍率 `zoom`。
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    mode: FitMode,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            mode: FitMode::FitWindow,
        }
    }
}

impl Viewport {
    /// 创建一个默认处于「适应窗口」模式的视口。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 获取当前缩放倍率。
    #[must_use]
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// 获取当前缩放百分比整数（如 `100` 表示 100%）。
    #[must_use]
    pub fn zoom_percent(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }

    /// 获取水平平移偏移。
    #[must_use]
    pub fn pan_x(&self) -> f32 {
        self.pan_x
    }

    /// 获取垂直平移偏移。
    #[must_use]
    pub fn pan_y(&self) -> f32 {
        self.pan_y
    }

    /// 计算给定旋转次数（每 1 次 = 顺时针 90°）后的有效宽高。
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn rotated_dimensions(img_w: f32, img_h: f32, quarter_turns: u8) -> (f32, f32) {
        if quarter_turns % 2 == 1 {
            (img_h, img_w)
        } else {
            (img_w, img_h)
        }
    }

    /// 计算图片左上角相对视口左上角的居中坐标（用于核对居中公式与单元测试）。
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn centered_origin(
        img_w: f32,
        img_h: f32,
        view_w: f32,
        view_h: f32,
        zoom: f32,
        pan_x: f32,
        pan_y: f32,
    ) -> (f32, f32) {
        let draw_w = img_w * zoom;
        let draw_h = img_h * zoom;
        (
            (view_w - draw_w) * 0.5 + pan_x,
            (view_h - draw_h) * 0.5 + pan_y,
        )
    }

    /// 获取当前缩放模式。
    #[must_use]
    #[allow(dead_code)]
    pub fn mode(&self) -> FitMode {
        self.mode
    }

    /// 计算图片完整贴合可用视口宽高（100% 等比 `contain`，零多余边距；小图亦等比放大顶满窗口）时的缩放倍率。
    #[must_use]
    pub fn fit_zoom(img_w: f32, img_h: f32, view_w: f32, view_h: f32) -> f32 {
        if img_w <= 0.0 || img_h <= 0.0 || view_w <= 0.0 || view_h <= 0.0 {
            return 1.0;
        }
        let scale_x = view_w / img_w;
        let scale_y = view_h / img_h;
        scale_x.min(scale_y).clamp(MIN_ZOOM, MAX_ZOOM)
    }

    /// 无边框贴图模式下，根据当前软件窗口尺寸计算紧贴图片比例的目标窗口宽高（消除黑边）。
    #[must_use]
    pub fn frameless_window_size(img_w: f32, img_h: f32, win_w: f32, win_h: f32) -> (f32, f32) {
        const MIN_W: f32 = 160.0;
        const MIN_H: f32 = 96.0;
        if img_w <= 0.0 || img_h <= 0.0 || win_w <= 0.0 || win_h <= 0.0 {
            return (win_w.max(MIN_W), win_h.max(MIN_H));
        }
        let scale = (win_w / img_w).min(win_h / img_h).min(1.0);
        let fit_w = (img_w * scale).round().clamp(MIN_W, win_w.max(MIN_W));
        let fit_h = (img_h * scale).round().clamp(MIN_H, win_h.max(MIN_H));
        (fit_w, fit_h)
    }

    /// 计算无边框窗口在显示器工作区内的最终位置与尺寸 `(x, y, w, h)`。
    ///
    /// - 目标尺寸会钳制在工作区以内，避免超出屏幕或被任务栏遮挡；
    /// - 普通窗口切换时优先保持当前窗口中心点不动；
    /// - 兜底策略：若来自全屏/最大化（`force_center = true`）、当前窗口矩形无效，
    ///   或缩放后任意边缘会超出显示器工作区，则直接居中显示在工作区正中。
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn frameless_window_bounds(
        cur_rect: Option<(i32, i32, i32, i32)>,
        target_w: i32,
        target_h: i32,
        work_area: (i32, i32, i32, i32),
        force_center: bool,
    ) -> (i32, i32, i32, i32) {
        let (work_l, work_t, work_r, work_b) = work_area;
        let work_w = (work_r - work_l).max(160);
        let work_h = (work_b - work_t).max(96);
        let outer_w = target_w.clamp(160, work_w);
        let outer_h = target_h.clamp(96, work_h);
        let center_x = work_l + (work_w - outer_w) / 2;
        let center_y = work_t + (work_h - outer_h) / 2;

        if !force_center && let Some((cur_l, cur_t, cur_r, cur_b)) = cur_rect {
            let cur_w = cur_r - cur_l;
            let cur_h = cur_b - cur_t;
            if cur_w > 0 && cur_h > 0 {
                let cand_x = cur_l + (cur_w - outer_w) / 2;
                let cand_y = cur_t + (cur_h - outer_h) / 2;
                if cand_x >= work_l
                    && cand_y >= work_t
                    && cand_x + outer_w <= work_r
                    && cand_y + outer_h <= work_b
                {
                    return (cand_x, cand_y, outer_w, outer_h);
                }
            }
        }
        (center_x, center_y, outer_w, outer_h)
    }

    /// 重置为适应窗口居中显示。
    pub fn reset_fit(&mut self, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        self.zoom = Self::fit_zoom(img_w, img_h, view_w, view_h);
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.mode = FitMode::FitWindow;
    }

    /// 直接设置缩放倍率、平移量与模式（供可中断离散缩放动画逐帧写入）。
    pub fn set_zoom_pan_mode(&mut self, zoom: f32, pan_x: f32, pan_y: f32, mode: FitMode) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan_x = pan_x;
        self.pan_y = pan_y;
        self.mode = mode;
    }

    /// 在「适应窗口」与「1:1 实际尺寸」之间切换，放大至 `1:1` 时锚定鼠标光标所在像素点。
    #[allow(clippy::too_many_arguments)]
    pub fn toggle_fit_or_actual_at(
        &mut self,
        cursor_x: f32,
        cursor_y: f32,
        img_w: f32,
        img_h: f32,
        view_w: f32,
        view_h: f32,
    ) {
        match self.mode {
            FitMode::ActualSize => self.reset_fit(img_w, img_h, view_w, view_h),
            FitMode::FitWindow | FitMode::Manual => {
                let old_zoom = self.zoom.max(MIN_ZOOM);
                let rel_x = cursor_x - view_w * 0.5;
                let rel_y = cursor_y - view_h * 0.5;
                let ratio = 1.0 / old_zoom;
                self.pan_x = rel_x - (rel_x - self.pan_x) * ratio;
                self.pan_y = rel_y - (rel_y - self.pan_y) * ratio;
                self.zoom = 1.0;
                self.mode = FitMode::ActualSize;
                self.clamp_pan(img_w, img_h, view_w, view_h);
            }
        }
    }

    /// 在「适应窗口」与「1:1 实际尺寸」之间切换。
    pub fn toggle_fit_or_actual(&mut self, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        match self.mode {
            FitMode::ActualSize => self.reset_fit(img_w, img_h, view_w, view_h),
            FitMode::FitWindow | FitMode::Manual => {
                self.zoom = 1.0;
                self.pan_x = 0.0;
                self.pan_y = 0.0;
                self.mode = FitMode::ActualSize;
            }
        }
    }

    /// 以鼠标光标位置为中心缩放（保持光标指向的图片像素在屏幕位置不变）。
    #[allow(clippy::too_many_arguments)]
    pub fn zoom_at(
        &mut self,
        factor: f32,
        cursor_x: f32,
        cursor_y: f32,
        img_w: f32,
        img_h: f32,
        view_w: f32,
        view_h: f32,
    ) {
        let old_zoom = self.zoom;
        let mut new_zoom = (old_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - old_zoom).abs() < f32::EPSILON {
            return;
        }
        // 滚轮 / 键盘缩放回到接近 100%（±0.8%）时自动吸附为精确 1:1 实际尺寸，避免顶栏 1:1 状态丢失。
        let snapped_actual = (new_zoom - 1.0).abs() < 0.008;
        if snapped_actual {
            new_zoom = 1.0;
        }

        let rel_x = cursor_x - view_w * 0.5;
        let rel_y = cursor_y - view_h * 0.5;
        let ratio = new_zoom / old_zoom;

        self.pan_x = rel_x - (rel_x - self.pan_x) * ratio;
        self.pan_y = rel_y - (rel_y - self.pan_y) * ratio;
        self.zoom = new_zoom;
        self.mode = if snapped_actual {
            FitMode::ActualSize
        } else {
            FitMode::Manual
        };
        self.clamp_pan(img_w, img_h, view_w, view_h);
    }

    /// 按增量平移视图：`free_drag` 为 `true` 时允许任意倍率下自由拖动，
    /// 为 `false` 时仅在图片绘制尺寸超出视口时才允许拖动（未放大时锁定居中）。
    #[allow(clippy::too_many_arguments)]
    pub fn pan_by_clamped(
        &mut self,
        dx: f32,
        dy: f32,
        img_w: f32,
        img_h: f32,
        view_w: f32,
        view_h: f32,
        free_drag: bool,
    ) {
        if free_drag {
            self.pan_by(dx, dy, img_w, img_h, view_w, view_h);
            return;
        }
        let draw_w = img_w * self.zoom;
        let draw_h = img_h * self.zoom;
        if draw_w <= view_w + 0.5 && draw_h <= view_h + 0.5 {
            self.pan_x = 0.0;
            self.pan_y = 0.0;
            return;
        }
        self.pan_x += dx;
        self.pan_y += dy;
        if self.mode != FitMode::ActualSize {
            self.mode = FitMode::Manual;
        }
        self.clamp_pan(img_w, img_h, view_w, view_h);
    }

    /// 按增量自由平移视图：允许在任意缩放倍率下拖动图片，同时保留最小抓手边距防止拖丢。
    pub fn pan_by(&mut self, dx: f32, dy: f32, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        self.pan_x += dx;
        self.pan_y += dy;
        if self.mode != FitMode::ActualSize {
            self.mode = FitMode::Manual;
        }
        self.clamp_free_pan(img_w, img_h, view_w, view_h);
    }

    /// 自由拖拽边界约束：至少保留 `48px` 图片区域位于视口内，防止图片完全拖出窗口丢失。
    fn clamp_free_pan(&mut self, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        const MIN_VISIBLE_PX: f32 = 48.0;
        let draw_w = img_w * self.zoom;
        let draw_h = img_h * self.zoom;
        let max_pan_x = ((draw_w + view_w) * 0.5 - MIN_VISIBLE_PX).max(0.0);
        let max_pan_y = ((draw_h + view_h) * 0.5 - MIN_VISIBLE_PX).max(0.0);
        self.pan_x = self.pan_x.clamp(-max_pan_x, max_pan_x);
        self.pan_y = self.pan_y.clamp(-max_pan_y, max_pan_y);
    }

    /// 逐轴严格约束平移偏移：某轴绘制尺寸 <= 视口尺寸时自动钳制为 `0.0`（严格居中）。
    pub fn clamp_pan(&mut self, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        let draw_w = img_w * self.zoom;
        let draw_h = img_h * self.zoom;
        let max_pan_x = ((draw_w - view_w) * 0.5).max(0.0);
        let max_pan_y = ((draw_h - view_h) * 0.5).max(0.0);
        self.pan_x = self.pan_x.clamp(-max_pan_x, max_pan_x);
        self.pan_y = self.pan_y.clamp(-max_pan_y, max_pan_y);
    }

    /// 在窗口尺寸变化时更新「适应窗口」模式下的倍率或重新约束平移边界。
    pub fn on_resize(&mut self, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        if self.mode == FitMode::FitWindow {
            self.zoom = Self::fit_zoom(img_w, img_h, view_w, view_h);
            self.pan_x = 0.0;
            self.pan_y = 0.0;
        } else {
            self.clamp_pan(img_w, img_h, view_w, view_h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_origin_is_symmetric_when_pan_is_zero() {
        let (left, top) = Viewport::centered_origin(3840.0, 2160.0, 1280.0, 720.0, 0.29, 0.0, 0.0);
        let right_margin = 1280.0 - (left + 3840.0 * 0.29);
        let bottom_margin = 720.0 - (top + 2160.0 * 0.29);
        assert!((left - right_margin).abs() < 1e-3);
        assert!((top - bottom_margin).abs() < 1e-3);
    }

    #[test]
    fn rotated_dimensions_swap_on_odd_quarter_turns() {
        assert_eq!(
            Viewport::rotated_dimensions(3840.0, 2160.0, 0),
            (3840.0, 2160.0)
        );
        assert_eq!(
            Viewport::rotated_dimensions(3840.0, 2160.0, 1),
            (2160.0, 3840.0)
        );
        assert_eq!(
            Viewport::rotated_dimensions(3840.0, 2160.0, 2),
            (3840.0, 2160.0)
        );
        assert_eq!(
            Viewport::rotated_dimensions(3840.0, 2160.0, 3),
            (2160.0, 3840.0)
        );
    }

    #[test]
    fn fit_zoom_fills_stage_edge_to_edge_without_padding() {
        let zoom = Viewport::fit_zoom(3840.0, 2160.0, 1280.0, 720.0);
        assert!((zoom - (1280.0 / 3840.0)).abs() < 1e-5);
        assert!((3840.0 * zoom - 1280.0).abs() < 1e-3);
        assert!((2160.0 * zoom - 720.0).abs() < 1e-3);

        // 小图在自适应模式下也应等比放大顶满窗口，而非被锁死在 100%
        let small_zoom = Viewport::fit_zoom(960.0, 640.0, 1920.0, 960.0);
        assert!((small_zoom - 1.5).abs() < 1e-5);
        assert!((640.0 * small_zoom - 960.0).abs() < 1e-3);
    }

    #[test]
    fn zoom_at_keeps_cursor_anchor_fixed() {
        let mut vp = Viewport::new();
        let (img_w, img_h) = (2000.0, 1000.0);
        let (view_w, view_h) = (1000.0, 800.0);
        vp.reset_fit(img_w, img_h, view_w, view_h);
        let old_zoom = vp.zoom();
        let (cursor_x, cursor_y) = (700.0, 300.0);

        // Use 4.0x zoom so both axes overflow the viewport and pan is unconstrained by clamp_pan
        let anchor_before_x = (cursor_x - view_w * 0.5 - vp.pan_x()) / old_zoom;
        let anchor_before_y = (cursor_y - view_h * 0.5 - vp.pan_y()) / old_zoom;

        vp.zoom_at(4.0, cursor_x, cursor_y, img_w, img_h, view_w, view_h);

        let anchor_after_x = (cursor_x - view_w * 0.5 - vp.pan_x()) / vp.zoom();
        let anchor_after_y = (cursor_y - view_h * 0.5 - vp.pan_y()) / vp.zoom();

        assert!((anchor_before_x - anchor_after_x).abs() < 1e-3);
        assert!((anchor_before_y - anchor_after_y).abs() < 1e-3);
    }

    #[test]
    fn zoom_clamps_to_bounds() {
        let mut vp = Viewport::new();
        vp.zoom_at(1000.0, 0.0, 0.0, 800.0, 600.0, 800.0, 600.0);
        assert!((vp.zoom() - MAX_ZOOM).abs() < f32::EPSILON);

        vp.zoom_at(0.0001, 0.0, 0.0, 800.0, 600.0, 800.0, 600.0);
        assert!((vp.zoom() - MIN_ZOOM).abs() < f32::EPSILON);
    }

    #[test]
    fn pan_allows_free_drag_and_keeps_grab_margin_visible() {
        let mut vp = Viewport::new();
        vp.reset_fit(1000.0, 800.0, 1000.0, 800.0);

        // 适应窗口倍率下也支持自由拖动
        vp.pan_by(120.0, -80.0, 1000.0, 800.0, 1000.0, 800.0);
        assert!((vp.pan_x() - 120.0).abs() < f32::EPSILON);
        assert!((vp.pan_y() + 80.0).abs() < f32::EPSILON);

        // 极大偏移仍保留至少 48px 可见抓手边距，防止图片拖丢
        vp.pan_by(5000.0, -5000.0, 1000.0, 800.0, 1000.0, 800.0);
        assert!((vp.pan_x() - (1000.0 - 48.0)).abs() < f32::EPSILON);
        assert!((vp.pan_y() + (800.0 - 48.0)).abs() < f32::EPSILON);
    }

    #[test]
    fn zoom_out_after_pan_recenters_strictly_to_zero() {
        let mut vp = Viewport::new();
        let (img_w, img_h) = (1600.0, 900.0);
        let (view_w, view_h) = (1280.0, 720.0);
        vp.reset_fit(img_w, img_h, view_w, view_h);

        // 放大并拖拽产生明显偏移
        vp.zoom_at(3.0, 900.0, 500.0, img_w, img_h, view_w, view_h);
        vp.pan_by(240.0, -180.0, img_w, img_h, view_w, view_h);
        assert!(vp.pan_x().abs() > 0.0 || vp.pan_y().abs() > 0.0);

        // 连续缩小至小于等于适应窗口尺寸
        for _ in 0..8 {
            vp.zoom_at(1.0 / ZOOM_STEP, 200.0, 120.0, img_w, img_h, view_w, view_h);
        }

        assert_eq!(vp.pan_x(), 0.0);
        assert_eq!(vp.pan_y(), 0.0);
    }

    #[test]
    fn frameless_window_size_fits_aspect_within_current_window() {
        // 横图在方形窗口中：收缩高度贴合 16:9
        assert_eq!(
            Viewport::frameless_window_size(1920.0, 1080.0, 800.0, 800.0),
            (800.0, 450.0)
        );
        // 竖图在宽屏窗口中：收缩宽度贴合 9:16
        assert_eq!(
            Viewport::frameless_window_size(1080.0, 1920.0, 1240.0, 800.0),
            (450.0, 800.0)
        );
        // 小图在大窗口中：按 1:1 收紧窗口消除黑边
        assert_eq!(
            Viewport::frameless_window_size(400.0, 300.0, 1240.0, 780.0),
            (400.0, 300.0)
        );
        // 极小图标：受最小窗口尺寸保护
        assert_eq!(
            Viewport::frameless_window_size(16.0, 16.0, 800.0, 600.0),
            (160.0, 96.0)
        );
    }

    #[test]
    fn frameless_window_bounds_keeps_center_or_falls_back_to_screen_center() {
        let work = (0, 0, 1920, 1040);
        // 普通居中附近窗口缩小：保持窗口中心点不动
        assert_eq!(
            Viewport::frameless_window_bounds(Some((300, 150, 1500, 950)), 600, 400, work, false),
            (600, 350, 600, 400)
        );
        // 来自全屏或最大化（force_center = true）：强制居中显示
        assert_eq!(
            Viewport::frameless_window_bounds(Some((0, 0, 1920, 1080)), 600, 400, work, true),
            (660, 320, 600, 400)
        );
        // 靠边缘窗口变大后将越出右/下边界：触发兜底直接居中显示
        assert_eq!(
            Viewport::frameless_window_bounds(
                Some((1500, 700, 1900, 1000)),
                1000,
                700,
                work,
                false
            ),
            (460, 170, 1000, 700)
        );
        // 目标尺寸超过工作区：钳制至工作区并居中
        assert_eq!(
            Viewport::frameless_window_bounds(Some((100, 100, 900, 700)), 2400, 1400, work, false),
            (0, 0, 1920, 1040)
        );
    }

    #[test]
    fn toggle_fit_or_actual_at_anchors_cursor_pixel_and_clamps() {
        let mut vp = Viewport::new();
        let (img_w, img_h) = (2400.0, 1600.0);
        let (view_w, view_h) = (1200.0, 800.0);
        vp.reset_fit(img_w, img_h, view_w, view_h);
        // 双击右侧偏上区域（cursor_x = 900, cursor_y = 200），放大至 1:1 后应向左下方偏移以保光标焦点
        vp.toggle_fit_or_actual_at(900.0, 200.0, img_w, img_h, view_w, view_h);
        assert_eq!(vp.mode(), FitMode::ActualSize);
        assert!((vp.zoom() - 1.0).abs() < 1e-5);
        assert!(vp.pan_x() < 0.0);
        assert!(vp.pan_y() > 0.0);
        // 再次切换应严格复位适应窗口并归零平移
        vp.toggle_fit_or_actual_at(900.0, 200.0, img_w, img_h, view_w, view_h);
        assert_eq!(vp.mode(), FitMode::FitWindow);
        assert_eq!(vp.pan_x(), 0.0);
        assert_eq!(vp.pan_y(), 0.0);
    }

    #[test]
    fn pan_preserves_actual_size_mode_for_toggle() {
        let mut vp = Viewport::new();
        vp.toggle_fit_or_actual(2000.0, 1000.0, 1000.0, 600.0);
        assert_eq!(vp.mode(), FitMode::ActualSize);

        vp.pan_by_clamped(-80.0, 40.0, 2000.0, 1000.0, 1000.0, 600.0, false);
        assert_eq!(vp.mode(), FitMode::ActualSize);
        assert!((vp.pan_x() + 80.0).abs() < 1e-4);

        // 在 1:1 下平移后再切换应直接回到适应窗口，不会掉回 Manual 需点两次。
        vp.toggle_fit_or_actual(2000.0, 1000.0, 1000.0, 600.0);
        assert_eq!(vp.mode(), FitMode::FitWindow);
    }

    #[test]
    fn zoom_at_returning_to_actual_size_restores_actual_mode() {
        let mut vp = Viewport::new();
        vp.toggle_fit_or_actual(2000.0, 1000.0, 1000.0, 600.0);
        assert_eq!(vp.mode(), FitMode::ActualSize);

        vp.zoom_at(1.12, 500.0, 300.0, 2000.0, 1000.0, 1000.0, 600.0);
        assert_eq!(vp.mode(), FitMode::Manual);

        vp.zoom_at(1.0 / 1.12, 500.0, 300.0, 2000.0, 1000.0, 1000.0, 600.0);
        assert_eq!(vp.mode(), FitMode::ActualSize);
        assert!((vp.zoom() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn pan_by_clamped_locks_center_when_free_drag_disabled_and_image_fits() {
        let mut vp = Viewport::new();
        let (img_w, img_h) = (800.0, 600.0);
        let (view_w, view_h) = (1200.0, 800.0);
        vp.reset_fit(img_w, img_h, view_w, view_h);

        // 关闭自由拖动且图片未超出窗口：拖动不产生偏移
        vp.pan_by_clamped(120.0, -80.0, img_w, img_h, view_w, view_h, false);
        assert_eq!(vp.pan_x(), 0.0);
        assert_eq!(vp.pan_y(), 0.0);

        // 放大超出窗口后：关闭自由拖动依然允许在图片边界内平移
        vp.zoom_at(2.0, 600.0, 400.0, img_w, img_h, view_w, view_h);
        vp.pan_by_clamped(100.0, 50.0, img_w, img_h, view_w, view_h, false);
        assert!(vp.pan_x() > 0.0);
        assert!(vp.pan_y() > 0.0);

        // 开启自由拖动：未放大时也可自由拖动
        vp.reset_fit(img_w, img_h, view_w, view_h);
        vp.pan_by_clamped(120.0, -80.0, img_w, img_h, view_w, view_h, true);
        assert!((vp.pan_x() - 120.0).abs() < 1e-4);
        assert!((vp.pan_y() + 80.0).abs() < 1e-4);
    }
}
