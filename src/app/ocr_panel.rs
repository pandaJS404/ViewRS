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
    MouseMoveEvent, ParentElement, StatefulInteractiveElement, Styled, div, px, rgb, rgba, svg,
};

use super::ViewRsApp;
use super::theme::{ThemeMode, ThemePalette};
use crate::i18n::Locale;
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

/// 在指定行内根据归一化水平坐标 `nx` 找到最接近的字符光标边界 `0..=glyphs.len()`。
fn caret_offset_in_line(line: &OcrLineBox, nx: f32) -> usize {
    for (idx, g) in line.glyphs.iter().enumerate() {
        if nx < g.x + g.w * 0.5 {
            return idx;
        }
    }
    line.glyphs.len()
}

/// 按下左键时的命中探测：仅当指针落在某行文字热区（含轻微垂直容差）内时返回 `(line_idx, char_offset)`。
fn hit_test_line_at(lines: &[OcrLineBox], nx: f32, ny: f32) -> Option<(usize, usize)> {
    let mut best: Option<(usize, f32)> = None;
    for (idx, line) in lines.iter().enumerate() {
        if line.glyphs.is_empty() || line.w <= 0.0 || line.h <= 0.0 {
            continue;
        }
        let pad_y = (line.h * 0.45).max(0.012);
        let pad_x = 0.02;
        if ny >= line.y - pad_y
            && ny <= line.y + line.h + pad_y
            && nx >= line.x - pad_x
            && nx <= line.x + line.w + pad_x
        {
            let cy = line.y + line.h * 0.5;
            let dist = (ny - cy).abs();
            if best.is_none_or(|(_, d)| dist < d) {
                best = Some((idx, dist));
            }
        }
    }
    let (line_idx, _) = best?;
    let offset = caret_offset_in_line(&lines[line_idx], nx);
    Some((line_idx, offset))
}

/// 拖拽划选过程中的最近光标探测：跨行、越界时也能平滑连续更新选中终点。
fn nearest_caret(lines: &[OcrLineBox], nx: f32, ny: f32) -> Option<(usize, usize)> {
    let valid: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.glyphs.is_empty() && l.w > 0.0 && l.h > 0.0)
        .map(|(i, _)| i)
        .collect();
    if valid.is_empty() {
        return None;
    }

    // 优先找垂直方向直接命中的行；若有多行在同一水平带，选水平更近的那一行。
    let mut direct: Option<(usize, f32)> = None;
    for &idx in &valid {
        let l = &lines[idx];
        let pad_y = (l.h * 0.35).max(0.008);
        if ny >= l.y - pad_y && ny <= l.y + l.h + pad_y {
            let h_dist = if nx < l.x {
                l.x - nx
            } else if nx > l.x + l.w {
                nx - (l.x + l.w)
            } else {
                0.0
            };
            let v_dist = (ny - (l.y + l.h * 0.5)).abs();
            let score = h_dist + v_dist * 0.5;
            if direct.is_none_or(|(_, s)| score < s) {
                direct = Some((idx, score));
            }
        }
    }
    if let Some((idx, _)) = direct {
        return Some((idx, caret_offset_in_line(&lines[idx], nx)));
    }

    // 否则按垂直距离找最近行；完全在最上方/最下方时自动吸附到首尾。
    let first = valid[0];
    let last = *valid.last().unwrap_or(&first);
    if ny < lines[first].y {
        return Some((first, 0));
    }
    if ny > lines[last].y + lines[last].h {
        return Some((last, lines[last].glyphs.len()));
    }
    let mut nearest = first;
    let mut min_dist = f32::INFINITY;
    for &idx in &valid {
        let cy = lines[idx].y + lines[idx].h * 0.5;
        let d = (ny - cy).abs();
        if d < min_dist {
            min_dist = d;
            nearest = idx;
        }
    }
    Some((nearest, caret_offset_in_line(&lines[nearest], nx)))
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
            self.show_toast(
                locale.pick(
                    "请先打开一张图片",
                    "請先開啟一張圖片",
                    "Open an image first",
                    "先に画像を開いてください",
                ),
                false,
                cx,
            );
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

    /// 切图或旋转时同步 OCR 状态：若处于实况文本模式则自动识别新画面，否则清空旧结果。
    pub(super) fn on_image_changed_for_ocr(&mut self, cx: &mut Context<Self>) {
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        self.ocr_loading = false;
        self.ocr_lines.clear();
        self.ocr_source_path = None;
        self.clear_ocr_selection();
        if self.show_ocr_panel && self.current_image.is_some() {
            self.start_ocr_recognition(cx);
        }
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
                        app.show_toast(
                            locale.pick(
                                "未识别到文字",
                                "未辨識到文字",
                                "No text detected",
                                "文字が見つかりません",
                            ),
                            false,
                            cx,
                        );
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
                let msg = match locale {
                    Locale::ZhCn => format!("剪贴板暂不可用：{err}"),
                    Locale::ZhTw => format!("剪貼簿暫不可用：{err}"),
                    Locale::EnUs => format!("Clipboard unavailable: {err}"),
                    Locale::JaJp => format!("クリップボードを利用できません：{err}"),
                };
                self.show_toast(msg, true, cx);
            }
        }
    }

    /// 复制当前划选文本；若无选区则复制全部识别出的文本。
    pub(super) fn copy_ocr_selection_or_all(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale();
        if let Some(selected) = self.selected_ocr_text() {
            let preview: String = selected.chars().take(48).collect();
            let msg = match locale {
                Locale::ZhCn => format!("已复制：{preview}"),
                Locale::ZhTw => format!("已複製：{preview}"),
                Locale::EnUs => format!("Copied: {preview}"),
                Locale::JaJp => format!("コピーしました：{preview}"),
            };
            self.copy_text_to_clipboard(&selected, msg, cx);
            return;
        }

        if self.ocr_lines.is_empty() {
            return;
        }
        let all: Vec<String> = self.ocr_lines.iter().map(|l| l.text.clone()).collect();
        let text = ocr::join_ocr_lines(&all, self.ocr_single_line_copy);
        let count = all.len();
        let msg = match locale {
            Locale::ZhCn => format!("已复制全部 {count} 行文字"),
            Locale::ZhTw => format!("已複製全部 {count} 行文字"),
            Locale::EnUs => format!("Copied all {count} lines"),
            Locale::JaJp => format!("全 {count} 行をコピーしました"),
        };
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
        // 三层 macOS 实况文本视觉层次：
        // 1) 整图轻压暗蒙层（约 22% 半透明黑），明确进入选字模式并压低原图背景干扰；
        // 2) 未选中文字区柔和浅蓝微高亮（无粗框线），一眼看清可划选区域；
        // 3) 已选中字符高对比度 macOS 蓝色选中蒙版，选中与未选中层次分明且不挡字。
        let backdrop_scrim = 0x0000_0038_u32;
        let text_hint_idle = 0x4da3_ff30_u32;
        let text_hint_dimmed = 0x4da3_ff1c_u32;
        let text_hint_hover = 0x4da3_ff46_u32;
        let selection_mask = 0x2b7f_ff72_u32;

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
                    if let Some((li, ch)) = hit_test_line_at(&this.ocr_lines, nx, ny) {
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
                if let Some(caret) = nearest_caret(&this.ocr_lines, nx, ny)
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

        // 1) 为每行识别文字铺设柔和半透明微高亮底色 + I-beam 文本光标（无粗硬蓝框）
        for (idx, line) in self.ocr_lines.iter().enumerate() {
            if line.glyphs.is_empty() || line.w <= 0.0 || line.h <= 0.0 {
                continue;
            }
            let pad = 2.5_f32;
            let bx = (line.x * safe_w - pad).max(0.0);
            let by = (line.y * safe_h - pad).max(0.0);
            let bw = (line.w * safe_w + pad * 2.0).clamp(10.0, (safe_w - bx).max(10.0));
            let bh = (line.h * safe_h + pad * 2.0).clamp(10.0, (safe_h - by).max(10.0));

            layer = layer.child(
                div()
                    .id(("ocr-text-hit", idx))
                    .absolute()
                    .left(px(bx))
                    .top(px(by))
                    .w(px(bw))
                    .h(px(bh))
                    .rounded(px(4.0))
                    .cursor_text()
                    .bg(rgba(if selection.is_none() {
                        text_hint_idle
                    } else {
                        text_hint_dimmed
                    }))
                    .hover(move |s| {
                        if selection.is_none() {
                            s.bg(rgba(text_hint_hover))
                        } else {
                            s.bg(rgba(text_hint_idle))
                        }
                    }),
            );
        }

        // 2) 渲染精确到字符的高对比度半透明蓝色选中蒙版（完全类似输入框 / macOS 实况文本）
        let mut last_sel_rect: Option<(f32, f32, f32, f32)> = None;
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
                let pad_y = 2.0_f32;
                let sx = (first_g.x * safe_w).clamp(0.0, safe_w);
                let ex = ((last_g.x + last_g.w) * safe_w).clamp(sx + 2.0, safe_w);
                let sy = (line.y * safe_h - pad_y).max(0.0);
                let sh = (line.h * safe_h + pad_y * 2.0).clamp(10.0, (safe_h - sy).max(10.0));
                let sw = (ex - sx).max(4.0);
                last_sel_rect = Some((sx, sy, sw, sh));

                layer = layer.child(
                    div()
                        .absolute()
                        .left(px(sx))
                        .top(px(sy))
                        .w(px(sw))
                        .h(px(sh))
                        .rounded(px(3.0))
                        .cursor_text()
                        .bg(rgba(selection_mask)),
                );
            }
        }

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
                    .child(locale.pick("复制", "複製", "Copy", "コピー")),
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
                    .child(locale.pick(
                        "正在识别文字…",
                        "正在辨識文字…",
                        "Recognizing text…",
                        "文字認識中…",
                    )),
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
