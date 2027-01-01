//! ViewRS 通用 UI 小组件与文本排版辅助函数。

#[cfg(not(target_os = "macos"))]
use gpui::WindowControlArea;
use gpui::{
    AnyView, App, AppContext, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Stateful, StatefulInteractiveElement, Styled, Window, div, px, rgb, svg,
};

use super::ViewRsApp;
#[cfg(not(target_os = "macos"))]
use super::theme::TOP_BAR_HEIGHT;
use super::theme::{ThemeMode, ThemePalette};

/// 将多行或超长提示清洗为单行文本（最多 96 字符），避免错误日志撑爆底部气泡。
pub(super) fn sanitize_toast_message(raw: &str) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut chars = line.chars();
    let truncated: String = chars.by_ref().take(96).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

pub(super) fn current_viewport_size(window: &Window) -> (f32, f32) {
    let size = window.viewport_size();
    (
        f32::from(size.width).max(1.0),
        (f32::from(size.height) - 92.0).max(1.0),
    )
}

pub(super) fn toolbar_divider(palette: ThemePalette) -> Div {
    div()
        .w(px(1.0))
        .h(px(18.0))
        .mx_1()
        .flex_shrink_0()
        .bg(rgb(palette.border_color))
}

struct SimpleTooltip {
    text: gpui::SharedString,
    theme: ThemeMode,
}

impl Render for SimpleTooltip {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (bg, fg, border) = match self.theme {
            ThemeMode::Dark => (0x282a2c, 0xe3e3e3, 0x3c4043),
            ThemeMode::Light => (0xffffff, 0x1f1f1f, 0xdadce0),
        };
        let near_bottom =
            f32::from(window.mouse_position().y) > f32::from(window.viewport_size().height) - 120.0;
        let wrapper = if near_bottom {
            div().pb(px(18.0))
        } else {
            div().pt(px(18.0))
        };
        // 根据指针位置自动向下（顶栏）或向上（底栏）错开 18px，避开鼠标指针与按钮本体。
        wrapper.child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .bg(rgb(bg))
                .border_1()
                .border_color(rgb(border))
                .shadow_md()
                .text_xs()
                .text_color(rgb(fg))
                .child(self.text.clone()),
        )
    }
}

pub(super) fn build_tooltip(
    text: impl Into<gpui::SharedString>,
    theme: ThemeMode,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window, cx| {
        let text = text.clone();
        cx.new(|_| SimpleTooltip { text, theme }).into()
    }
}

pub(super) fn toolbar_icon_button(
    id: &'static str,
    icon_path: &'static str,
    tooltip_text: &'static str,
    theme: ThemeMode,
    palette: ThemePalette,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let icon_color = if active {
        palette.accent
    } else {
        palette.text_primary
    };
    let mut btn = div()
        .id(id)
        .tooltip(build_tooltip(tooltip_text, theme))
        .w(px(30.0))
        .h(px(30.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(move |style| {
            style.bg(rgb(if active {
                palette.active_bg
            } else {
                palette.hover_bg
            }))
        })
        .on_click(on_click)
        .child(
            svg()
                .path(icon_path)
                .size(px(15.0))
                .text_color(rgb(icon_color)),
        );

    if active {
        btn = btn.bg(rgb(palette.active_bg));
    }
    btn
}

pub(super) fn print_segment_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    palette: ThemePalette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if active {
        palette.active_bg
    } else {
        palette.canvas_bg
    };
    let border = if active {
        palette.accent
    } else {
        palette.border_color
    };
    let fg = if active {
        palette.accent
    } else {
        palette.text_primary
    };
    div()
        .id(id)
        .flex_1()
        .min_h(px(30.0))
        .py_0p5()
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .rounded_lg()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(palette.hover_bg)))
        .text_xs()
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(fg))
        .on_click(on_click)
        .child(label)
}

pub(super) fn info_row(label: &'static str, value: &str, palette: ThemePalette) -> Div {
    div()
        .flex()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .flex_shrink_0()
                .child(label),
        )
        .child(div().truncate().child(value.to_owned()))
}

pub(super) fn option_chip(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    palette: ThemePalette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if active {
        palette.active_bg
    } else {
        palette.canvas_bg
    };
    let border = if active {
        palette.accent
    } else {
        palette.border_color
    };
    let fg = if active {
        palette.accent
    } else {
        palette.text_primary
    };
    div()
        .id(id)
        .flex_1()
        .min_h(px(30.0))
        .py_0p5()
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .rounded_lg()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(palette.hover_bg)))
        .text_xs()
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(fg))
        .on_click(on_click)
        .child(label)
}

pub(super) fn editor_stepper_row(
    id_prefix: &'static str,
    label: &'static str,
    value: i32,
    palette: ThemePalette,
    on_dec: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    on_inc: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let display = if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_color(rgb(palette.text_muted)).child(label))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .id((id_prefix, 0usize))
                        .w(px(26.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(palette.border_color))
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(palette.hover_bg)))
                        .on_click(on_dec)
                        .child("−"),
                )
                .child(
                    div()
                        .w(px(40.0))
                        .flex()
                        .justify_center()
                        .text_color(rgb(palette.text_primary))
                        .child(display),
                )
                .child(
                    div()
                        .id((id_prefix, 1usize))
                        .w(px(26.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(palette.border_color))
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(palette.hover_bg)))
                        .on_click(on_inc)
                        .child("+"),
                ),
        )
}

pub(super) fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Linux 走客户端装饰（CSD）后没有原生标题栏，`WindowControlArea::Drag`
/// （仅 Windows 的 `HTCAPTION` 命中测试实现）在 Linux 后端是空实现。
///
/// 这里只记录按压起点与双击，真正的窗口拖动由根视图的 `on_mouse_move`
/// 在指针移出阈值后发起：`_NET_WM_MOVERESIZE` 会让窗口管理器抓取指针，
/// 若在按下瞬间就发起拖动，第二次按压会被 WM 吞掉，双击最大化 / 还原将失效。
#[cfg(target_os = "linux")]
pub(super) fn attach_titlebar_drag<E: InteractiveElement>(
    element: E,
    cx: &mut Context<ViewRsApp>,
) -> E {
    element.on_mouse_down(
        gpui::MouseButton::Left,
        cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
            // 拖拽区覆盖在画布与工具栏之上，必须截断事件，避免误触底下的查看器。
            cx.stop_propagation();
            if event.click_count >= 2 {
                this.linux_titlebar_press = None;
                // 与 Windows 标题栏一致：双击在最大化 / 还原之间切换。
                window.zoom_window();
            } else {
                this.linux_titlebar_press = Some(event.position);
            }
        }),
    )
}

/// 非 Linux 平台继续依赖系统原生拖拽（Windows `HTCAPTION` / macOS 透明标题栏），
/// 保持原有行为完全不变。
#[cfg(all(not(target_os = "linux"), not(target_os = "macos")))]
pub(super) fn attach_titlebar_drag<E>(element: E, _cx: &mut Context<ViewRsApp>) -> E {
    element
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::too_many_arguments)]
pub(super) fn window_control_button(
    id: &'static str,
    icon_path: &'static str,
    tooltip_text: &'static str,
    theme: ThemeMode,
    area: WindowControlArea,
    palette: ThemePalette,
    is_close: bool,
    #[cfg_attr(target_os = "windows", allow(unused_variables))] on_click: impl Fn(
        &gpui::ClickEvent,
        &mut Window,
        &mut App,
    ) + 'static,
) -> impl IntoElement {
    let hover_bg = if is_close { 0xe81123 } else { palette.hover_bg };
    let hover_fg = if is_close {
        0xffffff
    } else {
        palette.text_primary
    };
    let btn = div()
        .id(id)
        .tooltip(build_tooltip(tooltip_text, theme))
        .w(px(44.0))
        .h(px(TOP_BAR_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .cursor_pointer()
        .window_control_area(area)
        .hover(move |style| style.bg(rgb(hover_bg)).text_color(rgb(hover_fg)))
        .child(
            svg()
                .path(icon_path)
                .size(px(14.0))
                .flex_shrink_0()
                .text_color(rgb(palette.text_primary)),
        );
    // Windows 上交由 gpui_platform_windows 的原生 HTMINBUTTON / HTMAXBUTTON / HTCLOSE 处理，
    // 这样最大化/还原双向切换与 Windows 11 贴靠布局均可原生生效。
    #[cfg(not(target_os = "windows"))]
    let btn = btn.on_click(on_click);
    btn
}

pub(super) fn settings_switch_pill(
    id: &'static str,
    on: bool,
    palette: ThemePalette,
    primary_fg: u32,
    on_toggle: fn(&mut ViewRsApp, &mut Window, &mut Context<ViewRsApp>),
    cx: &Context<ViewRsApp>,
) -> Stateful<Div> {
    let pill = div()
        .id(id)
        .w(px(36.0))
        .min_h(px(20.0))
        .py_0p5()
        .px(px(2.0))
        .rounded_full()
        .flex_shrink_0()
        .cursor_pointer()
        .bg(rgb(if on { palette.accent } else { palette.track_bg }))
        .flex()
        .items_center()
        .on_click(cx.listener(move |this, _, w, cx| on_toggle(this, w, cx)))
        .child(div().w(px(16.0)).h(px(16.0)).rounded_full().bg(rgb(if on {
            primary_fg
        } else {
            palette.text_muted
        })));
    if on {
        pill.justify_end()
    } else {
        pill.justify_start()
    }
}

pub(super) fn settings_cell_divider(palette: ThemePalette) -> Div {
    div().mx_4().h(px(1.0)).bg(rgb(palette.border_color))
}
