//! 视口缩放与平移数学模型（Clean-Room 参考 `ggand0/viewskater`）。
//!
//! 保持纯数值计算与 UI 框架解耦，支持 100% 满框等比适应、光标中心缩放、适应/1:1 切换与平移边界约束。

/// 最小缩放倍率（2%，确保 10000px+ 超大图也能完整贴合窗口）。
pub const MIN_ZOOM: f32 = 0.02;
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

    /// 计算图片完整贴合可用视口宽高（100% 等比 `contain`，零多余边距）时的缩放倍率。
    #[must_use]
    pub fn fit_zoom(img_w: f32, img_h: f32, view_w: f32, view_h: f32) -> f32 {
        if img_w <= 0.0 || img_h <= 0.0 || view_w <= 0.0 || view_h <= 0.0 {
            return 1.0;
        }
        let scale_x = view_w / img_w;
        let scale_y = view_h / img_h;
        scale_x.min(scale_y).min(1.0).clamp(MIN_ZOOM, MAX_ZOOM)
    }

    /// 重置为适应窗口居中显示。
    pub fn reset_fit(&mut self, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        self.zoom = Self::fit_zoom(img_w, img_h, view_w, view_h);
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.mode = FitMode::FitWindow;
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
        let new_zoom = (old_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - old_zoom).abs() < f32::EPSILON {
            return;
        }

        let rel_x = cursor_x - view_w * 0.5;
        let rel_y = cursor_y - view_h * 0.5;
        let ratio = new_zoom / old_zoom;

        self.pan_x = rel_x - (rel_x - self.pan_x) * ratio;
        self.pan_y = rel_y - (rel_y - self.pan_y) * ratio;
        self.zoom = new_zoom;
        self.mode = FitMode::Manual;
        self.clamp_pan(img_w, img_h, view_w, view_h);
    }

    /// 按增量自由平移视图：允许在任意缩放倍率下拖动图片，同时保留最小抓手边距防止拖丢。
    pub fn pan_by(&mut self, dx: f32, dy: f32, img_w: f32, img_h: f32, view_w: f32, view_h: f32) {
        self.pan_x += dx;
        self.pan_y += dy;
        self.mode = FitMode::Manual;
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
}
