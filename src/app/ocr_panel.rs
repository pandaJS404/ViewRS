//! macOS 实况文本（Live Text）风格的原位 OCR 自由字符划选与复制覆盖层（单键 `O` 触发）。
//!
//! 完整复刻 macOS 预览 / 照片的文字选择直觉：
//! - 鼠标移到识别文字上自动切换为 **I-beam 文本光标**，无生硬蓝框与遮挡文字的 Tooltip；
//! - **按住左键自由拖拽划选**：像系统输入框/网页一样精准按字符线性选中（支持行内部分字词与跨多行连续选择），
//!   以半透明蓝色选中蒙版实时覆盖已选字符；
//! - **双击选词、三击选行、`Ctrl/Cmd+A` 全选、`Ctrl/Cmd+C` 复制**；
//! - 松开鼠标有选区时，在选区外侧弹出极简 `[复制]` 胶囊，不遮挡文字本体；
//! - 首次按 `Esc` 取消当前选区，再次按 `Esc`（或按 `O`）退出实况文本模式。

use std::sync::Arc;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, PathBuilder, StatefulInteractiveElement, Styled,
    canvas as gpui_canvas, div, point, px, rgb, rgba, svg,
};

use super::ViewRsApp;
use super::theme::{ThemeMode, ThemePalette};
use crate::i18n::TextKey;
use crate::ocr::{self, OcrLineBox};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharKind {
    Word,
    Cjk,
    Space,
    Punct,
}

fn char_kind(c: char) -> CharKind {
    if c.is_whitespace() {
        CharKind::Space
    } else if c.is_ascii_alphanumeric() || c == '_' {
        CharKind::Word
    } else if matches!(
        c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
    ) {
        CharKind::Cjk
    } else {
        CharKind::Punct
    }
}

/// 将点 `(x, y)` 绕 `(cx, cy)` 旋转 `angle_rad` 弧度（屏幕坐标顺时针为正）。
#[inline]
fn rotate_point(x: f32, y: f32, cx: f32, cy: f32, angle_rad: f32) -> (f32, f32) {
    if angle_rad.abs() < 1e-4 {
        return (x, y);
    }
    let (s, c) = angle_rad.sin_cos();
    let dx = x - cx;
    let dy = y - cy;
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// 生成绕行中心 `(cx, cy)` 旋转 `angle_rad` 后的矩形四顶点。
#[inline]
fn rotated_rect_corners(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    cx: f32,
    cy: f32,
    angle_rad: f32,
) -> [(f32, f32); 4] {
    [
        rotate_point(left, top, cx, cy, angle_rad),
        rotate_point(right, top, cx, cy, angle_rad),
        rotate_point(right, bottom, cx, cy, angle_rad),
        rotate_point(left, bottom, cx, cy, angle_rad),
    ]
}

/// 在指定行内根据归一化水平坐标 `nx` 找到最接近的字符光标边界 `0..=glyphs.len()`。
fn caret_offset_in_line(line: &OcrLineBox, nx: f32) -> usize {
    for (idx, g) in line.glyphs.iter().enumerate() {
        if nx < g.x + g.w * 0.5 {
            return idx;
        }
    }
    line.glyphs.len()
}

/// 返回该行在像素空间下的旋转枢轴 `(pivot_x, pivot_y)`。
#[inline]
fn line_rotation_pivot_px(line: &OcrLineBox, safe_w: f32, safe_h: f32) -> (f32, f32) {
    if line.pivot_image_center {
        (safe_w * 0.5, safe_h * 0.5)
    } else {
        (
            (line.x + line.w * 0.5) * safe_w,
            (line.y + line.h * 0.5) * safe_h,
        )
    }
}

/// 将归一化点 `(nx, ny)` 按像素空间反旋转回该行的局部归一化坐标 `(lx, ly)`。
#[inline]
fn unrotate_norm_point(
    line: &OcrLineBox,
    nx: f32,
    ny: f32,
    safe_w: f32,
    safe_h: f32,
) -> (f32, f32) {
    let angle_rad = -line.angle_deg.to_radians();
    if angle_rad.abs() < 1e-4 {
        return (nx, ny);
    }
    let (piv_x, piv_y) = line_rotation_pivot_px(line, safe_w, safe_h);
    let (px_x, px_y) = rotate_point(nx * safe_w, ny * safe_h, piv_x, piv_y, angle_rad);
    (px_x / safe_w.max(1.0), px_y / safe_h.max(1.0))
}

/// 按下左键时的命中探测：先在像素空间将指针反旋转回该行局部坐标系，再判断热区。
fn hit_test_line_at(
    lines: &[OcrLineBox],
    nx: f32,
    ny: f32,
    safe_w: f32,
    safe_h: f32,
) -> Option<(usize, usize)> {
    let mut best: Option<(usize, f32, f32)> = None;
    for (idx, line) in lines.iter().enumerate() {
        if line.glyphs.is_empty() || line.w <= 0.0 || line.h <= 0.0 {
            continue;
        }
        let cy = line.y + line.h * 0.5;
        let (lx, ly) = unrotate_norm_point(line, nx, ny, safe_w, safe_h);
        let pad_y = (line.h * 0.45).max(0.012);
        let pad_x = 0.02;
        if ly >= line.y - pad_y
            && ly <= line.y + line.h + pad_y
            && lx >= line.x - pad_x
            && lx <= line.x + line.w + pad_x
        {
            let dist = (ly - cy).abs();
            if best.is_none_or(|(_, d, _)| dist < d) {
                best = Some((idx, dist, lx));
            }
        }
    }
    let (line_idx, _, lx) = best?;
    let offset = caret_offset_in_line(&lines[line_idx], lx);
    Some((line_idx, offset))
}

/// 拖拽划选过程中的最近光标探测：跨行、越界时也能平滑连续更新选中终点。
fn nearest_caret(
    lines: &[OcrLineBox],
    nx: f32,
    ny: f32,
    safe_w: f32,
    safe_h: f32,
) -> Option<(usize, usize)> {
    let valid: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.glyphs.is_empty() && l.w > 0.0 && l.h > 0.0)
        .map(|(i, _)| i)
        .collect();
    if valid.is_empty() {
        return None;
    }

    // 优先找垂直方向直接命中的行（在像素空间反旋转到各行局部坐标系后判断）。
    let mut direct: Option<(usize, f32, f32)> = None;
    for &idx in &valid {
        let l = &lines[idx];
        let cy = l.y + l.h * 0.5;
        let (lx, ly) = unrotate_norm_point(l, nx, ny, safe_w, safe_h);
        let pad_y = (l.h * 0.35).max(0.008);
        if ly >= l.y - pad_y && ly <= l.y + l.h + pad_y {
            let h_dist = if lx < l.x {
                l.x - lx
            } else if lx > l.x + l.w {
                lx - (l.x + l.w)
            } else {
                0.0
            };
            let v_dist = (ly - cy).abs();
            let score = h_dist + v_dist * 0.5;
            if direct.is_none_or(|(_, s, _)| score < s) {
                direct = Some((idx, score, lx));
            }
        }
    }
    if let Some((idx, _, lx)) = direct {
        return Some((idx, caret_offset_in_line(&lines[idx], lx)));
    }

    // 否则按垂直距离找最近行；完全在最上方/最下方时自动吸附到首尾。
    let first = valid[0];
    let last = *valid.last().unwrap_or(&first);
    let (_, first_ly) = unrotate_norm_point(&lines[first], nx, ny, safe_w, safe_h);
    let (_, last_ly) = unrotate_norm_point(&lines[last], nx, ny, safe_w, safe_h);
    if first_ly < lines[first].y {
        return Some((first, 0));
    }
    if last_ly > lines[last].y + lines[last].h {
        return Some((last, lines[last].glyphs.len()));
    }
    let mut nearest = first;
    let mut nearest_lx = nx;
    let mut min_dist = f32::INFINITY;
    for &idx in &valid {
        let l = &lines[idx];
        let cy = l.y + l.h * 0.5;
        let (lx, ly) = unrotate_norm_point(l, nx, ny, safe_w, safe_h);
        let d = (ly - cy).abs();
        if d < min_dist {
            min_dist = d;
            nearest = idx;
            nearest_lx = lx;
        }
    }
    Some((nearest, caret_offset_in_line(&lines[nearest], nearest_lx)))
}

/// 双击选词：按字符类别向左右扩展连续词边界。
fn word_range_in_line(line: &OcrLineBox, offset: usize) -> (usize, usize) {
    let len = line.glyphs.len();
    if len == 0 {
        return (0, 0);
    }
    let idx = offset.min(len - 1);
    let target = char_kind(line.glyphs[idx].ch);
    let mut start = idx;
    while start > 0 && char_kind(line.glyphs[start - 1].ch) == target {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < len && char_kind(line.glyphs[end].ch) == target {
        end += 1;
    }
    (start, end)
}

impl ViewRsApp {
    /// 快捷键 `O` 或右键菜单入口：切换原位实况文本模式，开启时自动识别当前图片。
    pub(super) fn toggle_ocr_panel(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.current_image.is_none() {
            let locale = self.locale();
            self.show_toast(locale.t(TextKey::OcrOpenImageFirst), false, cx);
            return;
        }
        if self.show_ocr_panel {
            self.close_ocr_panel(cx);
            return;
        }

        self.show_info = false;
        self.show_ocr_panel = true;
        self.clear_ocr_selection();
        if self.ocr_languages.is_empty() {
            self.ocr_languages = ocr::available_languages();
        }

        let current_path = self.files.get(self.current_index).cloned();
        let same_source = current_path.is_some()
            && self.ocr_source_path == current_path
            && self.ocr_source_turns == self.rotation_turns
            && (!self.ocr_lines.is_empty() || self.ocr_loading);

        if !same_source {
            self.start_ocr_recognition(cx);
        } else {
            cx.notify();
        }
    }

    /// 退出实况文本模式并作废未完成的后台识别。
    pub(super) fn close_ocr_panel(&mut self, cx: &mut Context<Self>) {
        if self.show_ocr_panel {
            self.show_ocr_panel = false;
            self.ocr_generation = self.ocr_generation.wrapping_add(1);
            self.ocr_loading = false;
            self.clear_ocr_selection();
            cx.notify();
        }
    }

    pub(super) fn clear_ocr_selection(&mut self) {
        self.ocr_sel_anchor = None;
        self.ocr_sel_focus = None;
        self.ocr_selecting = false;
    }

    /// 返回当前归一化有序选区 `((start_line, start_ch), (end_line, end_ch))`（空选区返回 `None`）。
    fn ordered_ocr_selection(&self) -> Option<((usize, usize), (usize, usize))> {
        let a = self.ocr_sel_anchor?;
        let b = self.ocr_sel_focus?;
        if a == b {
            return None;
        }
        if a <= b { Some((a, b)) } else { Some((b, a)) }
    }

    /// `Ctrl/Cmd+A` 全选当前图片识别出的所有文字。
    pub(super) fn select_all_ocr_text(&mut self, cx: &mut Context<Self>) {
        if !self.show_ocr_panel || self.ocr_lines.is_empty() {
            return;
        }
        let Some(first_line) = self.ocr_lines.iter().position(|l| !l.glyphs.is_empty()) else {
            return;
        };
        let Some(last_line) = self.ocr_lines.iter().rposition(|l| !l.glyphs.is_empty()) else {
            return;
        };
        self.ocr_sel_anchor = Some((first_line, 0));
        self.ocr_sel_focus = Some((last_line, self.ocr_lines[last_line].glyphs.len()));
        self.ocr_selecting = false;
        cx.notify();
    }

    /// 供 `Ctrl/Cmd+C` 与 `Esc` 判断当前是否存在非空文本选区。
    pub(super) fn has_ocr_selection_to_copy(&self) -> bool {
        self.show_ocr_panel && self.ordered_ocr_selection().is_some()
    }

    /// 提取当前蓝色蒙版覆盖的精确文本字符串。
    fn selected_ocr_text(&self) -> Option<String> {
        let ((sl, sc), (el, ec)) = self.ordered_ocr_selection()?;
        let mut selected_lines = Vec::new();
        for li in sl..=el {
            let Some(line) = self.ocr_lines.get(li) else {
                continue;
            };
            let len = line.glyphs.len();
            if len == 0 {
                continue;
            }
            let c0 = if li == sl { sc.min(len) } else { 0 };
            let c1 = if li == el { ec.min(len) } else { len };
            if c0 < c1 {
                let slice: String = line.glyphs[c0..c1].iter().map(|g| g.ch).collect();
                let trimmed = slice.trim();
                if !trimmed.is_empty() {
                    selected_lines.push(trimmed.to_owned());
                }
            }
        }
        if selected_lines.is_empty() {
            None
        } else {
            Some(ocr::join_ocr_lines(
                &selected_lines,
                self.ocr_single_line_copy,
            ))
        }
    }

    /// 切图或旋转时同步 OCR 状态：
    /// - 连续识图模式（`ocr_continuous_mode == true`）下自动识别新画面；
    /// - 默认单点识图模式下切图自动退出识别模式。
    pub(super) fn on_image_changed_for_ocr(&mut self, cx: &mut Context<Self>) {
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        self.ocr_loading = false;
        self.ocr_lines.clear();
        self.ocr_source_path = None;
        self.clear_ocr_selection();
        if !self.settings.ocr_continuous_mode {
            self.show_ocr_panel = false;
            return;
        }
        if self.show_ocr_panel && self.current_image.is_some() {
            self.start_ocr_recognition(cx);
        }
    }

    /// 单点识图模式下使用方向键移动/框选文字光标：
    /// - `extend == false`：移动光标并高亮当前单个字符；
    /// - `extend == true`（按住 `Shift`）：保持锚点不变，连续扩展选区。
    pub(super) fn move_ocr_cursor(
        &mut self,
        dx: isize,
        dy: isize,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.show_ocr_panel || self.ocr_lines.is_empty() {
            return;
        }
        let valid: Vec<usize> = self
            .ocr_lines
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.glyphs.is_empty())
            .map(|(i, _)| i)
            .collect();
        if valid.is_empty() {
            return;
        }

        let has_selection = self.ocr_sel_anchor.is_some() && self.ocr_sel_focus.is_some();
        if !has_selection {
            let (start_line, start_ch) = if dx < 0 || dy < 0 {
                let last = *valid.last().unwrap_or(&valid[0]);
                (last, self.ocr_lines[last].glyphs.len().saturating_sub(1))
            } else {
                (valid[0], 0)
            };
            let end = (start_ch + 1).min(self.ocr_lines[start_line].glyphs.len());
            self.ocr_sel_anchor = Some((start_line, start_ch));
            self.ocr_sel_focus = Some((start_line, end));
            self.ocr_selecting = false;
            cx.notify();
            return;
        }

        // 无 Shift 移动：从当前选区起点/终点逐字移动，不跳字；
        // 按住 Shift 扩选：从当前焦点边界（focus）按光标边界连续扩展或回退。
        let (mut cur_line, mut cur_pos) = if extend {
            self.ocr_sel_focus.unwrap_or((valid[0], 0))
        } else {
            let a = self.ocr_sel_anchor.unwrap_or((valid[0], 0));
            let b = self.ocr_sel_focus.unwrap_or(a);
            if a <= b {
                if dx < 0 || dy < 0 {
                    a
                } else {
                    (b.0, b.1.saturating_sub(1))
                }
            } else if dx < 0 || dy < 0 {
                b
            } else {
                (a.0, a.1.saturating_sub(1))
            }
        };
        if cur_line >= self.ocr_lines.len() || self.ocr_lines[cur_line].glyphs.is_empty() {
            cur_line = valid[0];
            cur_pos = 0;
        } else {
            cur_pos = cur_pos.min(self.ocr_lines[cur_line].glyphs.len());
        }

        let cur_pos_in_valid = valid.iter().position(|&i| i == cur_line).unwrap_or(0);

        if extend {
            let (next_line, next_boundary) = if dx != 0 {
                let len = self.ocr_lines[cur_line].glyphs.len();
                if dx < 0 {
                    if cur_pos > 0 {
                        (cur_line, cur_pos - 1)
                    } else if cur_pos_in_valid > 0 {
                        let prev_l = valid[cur_pos_in_valid - 1];
                        (prev_l, self.ocr_lines[prev_l].glyphs.len())
                    } else {
                        (cur_line, 0)
                    }
                } else if cur_pos < len {
                    (cur_line, cur_pos + 1)
                } else if cur_pos_in_valid + 1 < valid.len() {
                    let next_l = valid[cur_pos_in_valid + 1];
                    (next_l, 1.min(self.ocr_lines[next_l].glyphs.len()))
                } else {
                    (cur_line, len)
                }
            } else {
                let target_pos =
                    (cur_pos_in_valid as isize + dy).clamp(0, (valid.len() - 1) as isize) as usize;
                let target_l = valid[target_pos];
                let ref_idx = cur_pos
                    .saturating_sub(1)
                    .min(self.ocr_lines[cur_line].glyphs.len().saturating_sub(1));
                let cur_x = self.ocr_lines[cur_line]
                    .glyphs
                    .get(ref_idx)
                    .map(|g| g.x + g.w * 0.5)
                    .unwrap_or(0.0);
                let mut best_ch = 0usize;
                let mut best_d = f32::INFINITY;
                for (i, g) in self.ocr_lines[target_l].glyphs.iter().enumerate() {
                    let d = ((g.x + g.w * 0.5) - cur_x).abs();
                    if d < best_d {
                        best_d = d;
                        best_ch = i;
                    }
                }
                let boundary = if dy > 0 {
                    (best_ch + 1).min(self.ocr_lines[target_l].glyphs.len())
                } else {
                    best_ch
                };
                (target_l, boundary)
            };
            self.ocr_sel_focus = Some((next_line, next_boundary));
        } else {
            let (next_line, next_ch) = if dx != 0 {
                let len = self.ocr_lines[cur_line].glyphs.len();
                if dx < 0 {
                    if cur_pos > 0 {
                        (cur_line, cur_pos - 1)
                    } else if cur_pos_in_valid > 0 {
                        let prev_l = valid[cur_pos_in_valid - 1];
                        (
                            prev_l,
                            self.ocr_lines[prev_l].glyphs.len().saturating_sub(1),
                        )
                    } else {
                        (cur_line, 0)
                    }
                } else if cur_pos + 1 < len {
                    (cur_line, cur_pos + 1)
                } else if cur_pos_in_valid + 1 < valid.len() {
                    let next_l = valid[cur_pos_in_valid + 1];
                    (next_l, 0)
                } else {
                    (cur_line, len.saturating_sub(1))
                }
            } else {
                let target_pos =
                    (cur_pos_in_valid as isize + dy).clamp(0, (valid.len() - 1) as isize) as usize;
                let target_l = valid[target_pos];
                let cur_x = self.ocr_lines[cur_line]
                    .glyphs
                    .get(cur_pos.min(self.ocr_lines[cur_line].glyphs.len().saturating_sub(1)))
                    .map(|g| g.x + g.w * 0.5)
                    .unwrap_or(0.0);
                let mut best_ch = 0usize;
                let mut best_d = f32::INFINITY;
                for (i, g) in self.ocr_lines[target_l].glyphs.iter().enumerate() {
                    let d = ((g.x + g.w * 0.5) - cur_x).abs();
                    if d < best_d {
                        best_d = d;
                        best_ch = i;
                    }
                }
                (target_l, best_ch)
            };
            let end = (next_ch + 1).min(self.ocr_lines[next_line].glyphs.len());
            self.ocr_sel_anchor = Some((next_line, next_ch));
            self.ocr_sel_focus = Some((next_line, end));
        }
        self.ocr_selecting = false;
        cx.notify();
    }

    /// 切换 OCR 识别语言（自动 → 已安装语言依次循环）并重新识别。
    pub(super) fn cycle_ocr_language(&mut self, cx: &mut Context<Self>) {
        if self.ocr_languages.len() < 2 {
            return;
        }
        let next = match self.ocr_selected_lang.as_deref() {
            None => self.ocr_languages.first().map(|l| l.tag.clone()),
            Some(cur) => {
                let pos = self.ocr_languages.iter().position(|l| l.tag == cur);
                pos.and_then(|i| self.ocr_languages.get(i + 1))
                    .map(|l| l.tag.clone())
            }
        };
        self.ocr_selected_lang = next;
        self.start_ocr_recognition(cx);
    }

    /// 启动后台系统原生 OCR 识别（直接复用当前画布已旋转的像素，无需重复读盘）。
    pub(super) fn start_ocr_recognition(&mut self, cx: &mut Context<Self>) {
        let Some(image) = self.current_image.as_ref().cloned() else {
            return;
        };
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        let generation = self.ocr_generation;
        self.ocr_loading = true;
        self.ocr_lines.clear();
        self.clear_ocr_selection();
        self.ocr_source_path = self.files.get(self.current_index).cloned();
        self.ocr_source_turns = self.rotation_turns;
        let lang_tag = self.ocr_selected_lang.clone();

        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let rgba = Arc::clone(&image).to_rgba_image();
            ocr::recognize_rgba(&rgba, lang_tag.as_deref())
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.ocr_generation != generation {
                    return;
                }
                app.ocr_loading = false;
                let locale = app.locale();
                match result {
                    Ok(output) if output.lines.is_empty() => {
                        app.ocr_lines.clear();
                        app.show_ocr_panel = false;
                        app.show_toast(locale.t(TextKey::OcrNoTextDetected), false, cx);
                    }
                    Ok(output) => {
                        app.ocr_lines = output.lines;
                        cx.notify();
                    }
                    Err(err) => {
                        app.ocr_lines.clear();
                        app.show_ocr_panel = false;
                        app.show_toast(err, true, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn copy_text_to_clipboard(&mut self, text: &str, toast_msg: String, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        let locale = self.locale();
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.to_owned())) {
            Ok(()) => self.show_toast(toast_msg, false, cx),
            Err(err) => {
                log::warn!("复制 OCR 文本到剪贴板失败: {err}");
                let msg = locale.fmt_clipboard_unavailable(&err);
                self.show_toast(msg, true, cx);
            }
        }
    }

    /// 复制当前划选文本；若无选区则复制全部识别出的文本。
    pub(super) fn copy_ocr_selection_or_all(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale();
        if let Some(selected) = self.selected_ocr_text() {
            let preview: String = selected.chars().take(48).collect();
            let msg = locale.fmt_copied_preview(&preview);
            self.copy_text_to_clipboard(&selected, msg, cx);
            return;
        }

        if self.ocr_lines.is_empty() {
            return;
        }
        let all: Vec<String> = self.ocr_lines.iter().map(|l| l.text.clone()).collect();
        let text = ocr::join_ocr_lines(&all, self.ocr_single_line_copy);
        let count = all.len();
        let msg = locale.fmt_copied_all_lines(count);
        self.copy_text_to_clipboard(&text, msg, cx);
    }

    /// 叠加在原图 `frame` 上的 macOS 实况文本交互层：
    /// - 鼠标悬停文字区域显示 I-beam 文本光标；
    /// - 按住左键像输入框一样自由按字符划选，实时渲染半透明蓝色选中蒙版；
    /// - 双击选词、三击选行、松手在选区外侧弹出极简 `[复制]` 胶囊。
    #[allow(clippy::too_many_lines)]
    pub(super) fn render_ocr_image_overlay(
        &self,
        frame_origin: (f32, f32),
        frame_w: f32,
        frame_h: f32,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let primary_fg = if self.theme == ThemeMode::Light {
            0xffffff
        } else {
            0x0b0b0c
        };
        // 三层加强对比 OCR 视觉层次（Windows / macOS 双端统一）：
        // 1) 整图明显压暗蒙层（约 39% 半透明黑），把背景压下去突出文字；
        // 2) 未选中文字区使用明亮半透明白底 + 柔和细描边，并按 `angle_deg` 倾斜贴合文字；
        // 3) 已选中字符使用高对比度鲜明蓝倾斜蒙版，选中与未选中一眼区分。
        let backdrop_scrim = 0x0000_0064_u32;
        let text_hint_idle = 0xffff_ff48_u32;
        let text_hint_dimmed = 0xffff_ff24_u32;
        let text_hint_border = 0xffff_ff78_u32;
        let selection_mask = 0x2b7f_ff9e_u32;

        let (orig_x, orig_y) = frame_origin;
        let safe_w = frame_w.max(1.0);
        let safe_h = frame_h.max(1.0);
        let selection = self.ordered_ocr_selection();

        let mut layer = div()
            .id("ocr-live-text-overlay")
            .absolute()
            .inset_0()
            .bg(rgba(backdrop_scrim))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let nx = ((f32::from(event.position.x) - orig_x) / safe_w).clamp(0.0, 1.0);
                    let ny = ((f32::from(event.position.y) - orig_y) / safe_h).clamp(0.0, 1.0);
                    if let Some((li, ch)) =
                        hit_test_line_at(&this.ocr_lines, nx, ny, safe_w, safe_h)
                    {
                        cx.stop_propagation();
                        match event.click_count {
                            3.. => {
                                // 三击选中整行
                                let len = this.ocr_lines[li].glyphs.len();
                                this.ocr_sel_anchor = Some((li, 0));
                                this.ocr_sel_focus = Some((li, len));
                                this.ocr_selecting = false;
                            }
                            2 => {
                                // 双击选中当前词
                                let (ws, we) = word_range_in_line(&this.ocr_lines[li], ch);
                                this.ocr_sel_anchor = Some((li, ws));
                                this.ocr_sel_focus = Some((li, we));
                                this.ocr_selecting = false;
                            }
                            _ => {
                                // 单击按下：设定划选锚点，准备拖拽划词
                                this.ocr_sel_anchor = Some((li, ch));
                                this.ocr_sel_focus = Some((li, ch));
                                this.ocr_selecting = true;
                            }
                        }
                        cx.notify();
                    } else if event.click_count >= 2 {
                        // 空白处双击：直接退出 OCR 识别模式
                        cx.stop_propagation();
                        this.close_ocr_panel(cx);
                    } else if this.ocr_sel_anchor.is_some() {
                        // 点在空白处：取消当前文字选区
                        cx.stop_propagation();
                        this.clear_ocr_selection();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if !this.ocr_selecting {
                    return;
                }
                let nx = ((f32::from(event.position.x) - orig_x) / safe_w).clamp(0.0, 1.0);
                let ny = ((f32::from(event.position.y) - orig_y) / safe_h).clamp(0.0, 1.0);
                if let Some(caret) = nearest_caret(&this.ocr_lines, nx, ny, safe_w, safe_h)
                    && this.ocr_sel_focus != Some(caret)
                {
                    this.ocr_sel_focus = Some(caret);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.ocr_selecting {
                        cx.stop_propagation();
                        this.ocr_selecting = false;
                        if this.ocr_sel_anchor == this.ocr_sel_focus {
                            this.clear_ocr_selection();
                        }
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.ocr_selecting {
                        this.ocr_selecting = false;
                        if this.ocr_sel_anchor == this.ocr_sel_focus {
                            this.clear_ocr_selection();
                        }
                        cx.notify();
                    }
                }),
            );

        // 1) 收集需要绘制的旋转文字高亮四边形（底色 + 细描边）与选中区四边形
        let mut line_quads: Vec<[(f32, f32); 4]> = Vec::new();
        let mut sel_quads: Vec<[(f32, f32); 4]> = Vec::new();
        let mut last_sel_rect: Option<(f32, f32, f32, f32)> = None;

        for line in &self.ocr_lines {
            if line.glyphs.is_empty() || line.w <= 0.0 || line.h <= 0.0 {
                continue;
            }
            let pad = 3.0_f32;
            let (piv_x, piv_y) = line_rotation_pivot_px(line, safe_w, safe_h);
            let left = line.x * safe_w - pad;
            let top = line.y * safe_h - pad;
            let right = (line.x + line.w) * safe_w + pad;
            let bottom = (line.y + line.h) * safe_h + pad;
            let angle_rad = line.angle_deg.to_radians();
            line_quads.push(rotated_rect_corners(
                left, top, right, bottom, piv_x, piv_y, angle_rad,
            ));
        }

        if let Some(((sl, sc), (el, ec))) = selection {
            for li in sl..=el {
                let Some(line) = self.ocr_lines.get(li) else {
                    continue;
                };
                let len = line.glyphs.len();
                if len == 0 {
                    continue;
                }
                let c0 = if li == sl { sc.min(len) } else { 0 };
                let c1 = if li == el { ec.min(len) } else { len };
                if c0 >= c1 {
                    continue;
                }
                let first_g = &line.glyphs[c0];
                let last_g = &line.glyphs[c1 - 1];
                let pad_y = 2.5_f32;
                let (piv_x, piv_y) = line_rotation_pivot_px(line, safe_w, safe_h);
                let left = (first_g.x * safe_w).clamp(0.0, (safe_w - 2.0).max(0.0));
                let right =
                    ((last_g.x + last_g.w) * safe_w).clamp((left + 2.0).min(safe_w), safe_w);
                let top = line.y * safe_h - pad_y;
                let bottom = (line.y + line.h) * safe_h + pad_y;
                let angle_rad = line.angle_deg.to_radians();
                let corners =
                    rotated_rect_corners(left, top, right, bottom, piv_x, piv_y, angle_rad);
                sel_quads.push(corners);

                let min_x = corners.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
                let max_x = corners
                    .iter()
                    .map(|p| p.0)
                    .fold(f32::NEG_INFINITY, f32::max);
                let min_y = corners.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
                let max_y = corners
                    .iter()
                    .map(|p| p.1)
                    .fold(f32::NEG_INFINITY, f32::max);
                last_sel_rect = Some((
                    min_x.clamp(0.0, safe_w),
                    min_y.clamp(0.0, safe_h),
                    (max_x - min_x).max(4.0),
                    (max_y - min_y).max(10.0),
                ));
            }
        }

        let hint_fill = if selection.is_none() {
            text_hint_idle
        } else {
            text_hint_dimmed
        };

        layer = layer.child(
            gpui_canvas(
                |_, _, _| {},
                move |bounds, (), window, _cx| {
                    let ox = f32::from(bounds.origin.x);
                    let oy = f32::from(bounds.origin.y);
                    for corners in &line_quads {
                        let mut fill_b = PathBuilder::fill();
                        fill_b.move_to(point(px(ox + corners[0].0), px(oy + corners[0].1)));
                        fill_b.line_to(point(px(ox + corners[1].0), px(oy + corners[1].1)));
                        fill_b.line_to(point(px(ox + corners[2].0), px(oy + corners[2].1)));
                        fill_b.line_to(point(px(ox + corners[3].0), px(oy + corners[3].1)));
                        fill_b.close();
                        if let Ok(path) = fill_b.build() {
                            window.paint_path(path, rgba(hint_fill));
                        }

                        let mut stroke_b = PathBuilder::stroke(px(1.0));
                        stroke_b.move_to(point(px(ox + corners[0].0), px(oy + corners[0].1)));
                        stroke_b.line_to(point(px(ox + corners[1].0), px(oy + corners[1].1)));
                        stroke_b.line_to(point(px(ox + corners[2].0), px(oy + corners[2].1)));
                        stroke_b.line_to(point(px(ox + corners[3].0), px(oy + corners[3].1)));
                        stroke_b.close();
                        if let Ok(path) = stroke_b.build() {
                            window.paint_path(path, rgba(text_hint_border));
                        }
                    }

                    for corners in &sel_quads {
                        let mut fill_b = PathBuilder::fill();
                        fill_b.move_to(point(px(ox + corners[0].0), px(oy + corners[0].1)));
                        fill_b.line_to(point(px(ox + corners[1].0), px(oy + corners[1].1)));
                        fill_b.line_to(point(px(ox + corners[2].0), px(oy + corners[2].1)));
                        fill_b.line_to(point(px(ox + corners[3].0), px(oy + corners[3].1)));
                        fill_b.close();
                        if let Ok(path) = fill_b.build() {
                            window.paint_path(path, rgba(selection_mask));
                        }
                    }
                },
            )
            .absolute()
            .inset_0(),
        );

        // 3) 松手且有选区时，在选区外侧（优先正上方，绝不遮挡文字）弹出极简 macOS 风格 `[复制]` 胶囊
        if !self.ocr_selecting
            && let Some((sx, sy, sw, sh)) = last_sel_rect
        {
            let pop_w = 78.0_f32;
            let pop_h = 28.0_f32;
            let pop_left =
                (sx + sw * 0.5 - pop_w * 0.5).clamp(6.0, (safe_w - pop_w - 6.0).max(6.0));
            let pop_top = if sy >= pop_h + 10.0 {
                sy - pop_h - 8.0
            } else {
                (sy + sh + 8.0).min((safe_h - pop_h - 6.0).max(6.0))
            };

            layer = layer.child(
                div()
                    .id("ocr-selection-copy-pop")
                    .absolute()
                    .left(px(pop_left))
                    .top(px(pop_top))
                    .h(px(pop_h))
                    .px_2p5()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgb(palette.accent))
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .hover(move |s| s.opacity(0.92))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(primary_fg))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.copy_ocr_selection_or_all(cx);
                    }))
                    .child(
                        svg()
                            .path("icons/copy.svg")
                            .size(px(11.0))
                            .text_color(rgb(primary_fg)),
                    )
                    .child(locale.t(TextKey::CommonCopy)),
            );
        }

        layer
    }

    /// 仅在后台 OCR 识别进行中时短暂显示的极简顶部提示胶囊；识别完成后自动消失，画面保持纯净无顶部条。
    pub(super) fn render_ocr_floating_bar(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();

        let pill = div()
            .id("ocr-floating-bar")
            .px_3()
            .py_1p5()
            .rounded_full()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .flex()
            .items_center()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .child(locale.t(TextKey::OcrRecognizing)),
            )
            .child(
                div()
                    .id("ocr-bar-close-btn")
                    .w(px(20.0))
                    .h(px(20.0))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_ocr_panel(cx);
                    }))
                    .child(
                        svg()
                            .path("icons/x.svg")
                            .size(px(12.0))
                            .text_color(rgb(palette.text_muted)),
                    ),
            );

        div()
            .absolute()
            .top(px(54.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(pill)
    }
}
