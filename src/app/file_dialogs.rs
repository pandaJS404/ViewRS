//! 文件删除确认、原位重命名弹窗与中文 IME 文本输入支持。

use std::ops::Range;
use std::path::Path;

use arboard::Clipboard;
use gpui::{
    Bounds, Context, ElementInputHandler, EntityInputHandler, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Point, ShapedLine, SharedString,
    StatefulInteractiveElement, Styled, TextAlign, UTF16Selection, Window, canvas as gpui_canvas,
    div, fill, point, px, rgb, size, svg,
};

use super::theme::{ThemeMode, ThemePalette};
use super::{ViewRsApp, shift_selection_after_remove};
use crate::i18n::TextKey;

/// 重命名文件名主干最大允许字符数（匹配 NTFS/APFS/ext4 单段 255 字节/字符常见上限并留出扩展名余量）。
const MAX_RENAME_STEM_CHARS: usize = 240;

fn truncate_to_max_chars(s: &str, max_chars: usize) -> &str {
    if max_chars == 0 {
        return "";
    }
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &s[..byte_idx],
        None => s,
    }
}

impl ViewRsApp {
    pub(super) fn trash_current(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.files.get(self.current_index).is_none() {
            return;
        }
        self.show_trash_confirm = true;
        cx.notify();
    }

    pub(super) fn close_trash_confirm(&mut self, cx: &mut Context<Self>) {
        self.show_trash_confirm = false;
        cx.notify();
    }

    pub(super) fn confirm_trash_current(&mut self, cx: &mut Context<Self>) {
        self.show_trash_confirm = false;
        self.mark_active();
        let Some(path) = self.files.get(self.current_index).cloned() else {
            cx.notify();
            return;
        };
        let locale = self.locale();
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_else(|| locale.t(TextKey::CommonImageNoun))
            .to_owned();

        match trash::delete(&path) {
            Ok(()) => {
                let removed_idx = self.current_index;
                self.cache.invalidate_path(&path);
                self.thumbs.invalidate_path(&path);
                self.files.remove(removed_idx);
                self.print_selected =
                    shift_selection_after_remove(&self.print_selected, removed_idx);
                self.export_selected =
                    shift_selection_after_remove(&self.export_selected, removed_idx);
                self.rotation_turns = 0;
                if self.files.is_empty() {
                    self.slideshow_active = false;
                    self.slideshow_paused = false;
                    self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
                    self.current_index = 0;
                    self.current_image = None;
                    self.metadata = None;
                    self.print_selected.clear();
                    self.export_selected.clear();
                    self.print_preview_cursor = 0;
                    self.export_preview_cursor = 0;
                } else {
                    if self.files.len() <= 1 && self.slideshow_active {
                        self.slideshow_active = false;
                        self.slideshow_paused = false;
                        self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
                    }
                    if self.current_index >= self.files.len() {
                        self.current_index = self.files.len() - 1;
                    }
                    if !self.print_selected.is_empty() {
                        self.print_preview_cursor =
                            self.print_preview_cursor.min(self.print_selected.len() - 1);
                    } else {
                        self.print_preview_cursor = 0;
                    }
                    if !self.export_selected.is_empty() {
                        self.export_preview_cursor = self
                            .export_preview_cursor
                            .min(self.export_selected.len() - 1);
                    } else {
                        self.export_preview_cursor = 0;
                    }
                    self.load_current_image(true, None, cx);
                }
                let msg = locale.fmt_moved_to_trash(&name);
                self.show_toast(msg, false, cx);
            }
            Err(err) => {
                let msg = locale.fmt_move_to_trash_failed(&err);
                self.show_toast(msg, true, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn open_rename_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.files.get(self.current_index) else {
            return;
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        self.mark_active();
        self.show_trash_confirm = false;
        self.show_assoc_dialog = false;
        self.show_print_dialog = false;
        self.show_export_dialog = false;
        self.show_editor_dialog = false;
        self.show_whats_new = false;
        self.rename_anchor = 0;
        self.rename_cursor = stem.len();
        self.rename_stem = stem;
        self.rename_ext = ext;
        self.rename_marked_range = None;
        self.rename_error = None;
        self.rename_selecting = false;
        self.rename_text_bounds.set(None);
        *self.rename_shaped_line.borrow_mut() = None;
        self.show_rename_dialog = true;
        window.focus(&self.rename_focus, cx);
        cx.notify();
    }

    pub(super) fn close_rename_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_rename_dialog = false;
        self.rename_marked_range = None;
        self.rename_error = None;
        self.rename_selecting = false;
        self.rename_text_bounds.set(None);
        *self.rename_shaped_line.borrow_mut() = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// 根据窗口鼠标 X 坐标计算 `rename_stem` 中的合法 UTF-8 字节下标（使用上一帧实际排版的 `ShapedLine` 精确命中）。
    fn rename_index_for_x(&self, x: Pixels) -> usize {
        let len = self.rename_stem.len();
        if len == 0 {
            return 0;
        }
        let Some(bounds) = self.rename_text_bounds.get() else {
            return len;
        };
        let rel_x = x - bounds.left();
        if rel_x <= px(0.0) {
            return 0;
        }
        let line_opt = self.rename_shaped_line.borrow();
        let Some(line) = line_opt.as_ref() else {
            return len;
        };
        let raw_idx = line.closest_index_for_x(rel_x).min(len);
        clamp_to_char_boundary(&self.rename_stem, raw_idx)
    }

    pub(super) fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old_path) = self.files.get(self.current_index).cloned() else {
            self.close_rename_dialog(window, cx);
            return;
        };
        let locale = self.locale();
        let trimmed = self.rename_stem.trim();
        if trimmed.is_empty() {
            self.rename_error = Some(locale.t(TextKey::RenameErrorEmpty).to_owned());
            cx.notify();
            return;
        }
        if trimmed.chars().any(|c| {
            matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        }) || trimmed.ends_with('.')
        {
            self.rename_error = Some(locale.t(TextKey::RenameErrorInvalid).to_owned());
            cx.notify();
            return;
        }
        let parent = old_path.parent().unwrap_or_else(|| Path::new("."));
        let new_file_name = format!("{trimmed}{}", self.rename_ext);
        let new_path = parent.join(&new_file_name);
        if new_path == old_path {
            self.close_rename_dialog(window, cx);
            return;
        }
        let same_ci = old_path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|old_n| old_n.eq_ignore_ascii_case(&new_file_name));
        if !same_ci && new_path.exists() {
            self.rename_error = Some(locale.t(TextKey::RenameErrorExists).to_owned());
            cx.notify();
            return;
        }
        if let Err(err) = std::fs::rename(&old_path, &new_path) {
            self.rename_error = Some(locale.fmt_rename_failed(&err));
            cx.notify();
            return;
        }

        self.files[self.current_index] = new_path.clone();
        if let Some(cur_img) = self.current_image.as_ref().cloned() {
            self.cache
                .insert_rotated(new_path.clone(), self.rotation_turns % 4, cur_img);
        }
        if let Some(thumb) = self.thumbs.get(&old_path) {
            self.thumbs.insert(new_path.clone(), thumb);
        }
        self.cache.invalidate_path(&old_path);
        self.thumbs.invalidate_path(&old_path);
        if let Some(meta) = self.metadata.as_mut() {
            meta.file_name = new_file_name.clone();
        }
        self.close_rename_dialog(window, cx);
        let msg = locale.fmt_renamed_to(&new_file_name);
        self.show_toast(msg, false, cx);
    }

    fn rename_selection(&self) -> Range<usize> {
        let anchor = clamp_to_char_boundary(&self.rename_stem, self.rename_anchor);
        let cursor = clamp_to_char_boundary(&self.rename_stem, self.rename_cursor);
        anchor.min(cursor)..anchor.max(cursor)
    }

    fn rename_has_selection(&self) -> bool {
        !self.rename_selection().is_empty()
    }

    fn rename_delete_selection(&mut self) -> bool {
        let sel = self.rename_selection();
        if sel.is_empty() {
            return false;
        }
        self.rename_stem.drain(sel.clone());
        self.rename_cursor = sel.start;
        self.rename_anchor = sel.start;
        true
    }

    fn rename_move_cursor(&mut self, new_cursor: usize, keep_anchor: bool) {
        let clamped = clamp_to_char_boundary(&self.rename_stem, new_cursor);
        self.rename_cursor = clamped;
        if !keep_anchor {
            self.rename_anchor = clamped;
        }
    }

    fn on_rename_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.show_rename_dialog {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let cmd_or_ctrl = if cfg!(target_os = "macos") {
            mods.platform
        } else {
            mods.control
        };
        let word_mod = if cfg!(target_os = "macos") {
            mods.alt
        } else {
            mods.control
        };

        if key == "escape" {
            cx.stop_propagation();
            self.close_rename_dialog(window, cx);
            return;
        }
        if matches!(key, "enter" | "numpadenter" | "kp_enter") {
            cx.stop_propagation();
            if self.rename_marked_range.is_none() {
                self.confirm_rename(window, cx);
            }
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("a") {
            cx.stop_propagation();
            self.rename_anchor = 0;
            self.rename_cursor = self.rename_stem.len();
            cx.notify();
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("c") {
            cx.stop_propagation();
            let sel = self.rename_selection();
            if !sel.is_empty()
                && let Ok(mut cb) = Clipboard::new()
            {
                let _ = cb.set_text(self.rename_stem[sel].to_owned());
            }
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("x") {
            cx.stop_propagation();
            let sel = self.rename_selection();
            if !sel.is_empty() {
                if let Ok(mut cb) = Clipboard::new() {
                    let _ = cb.set_text(self.rename_stem[sel].to_owned());
                }
                self.rename_delete_selection();
                self.rename_error = None;
                cx.notify();
            }
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("v") {
            cx.stop_propagation();
            if let Ok(mut cb) = Clipboard::new()
                && let Ok(text) = cb.get_text()
            {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                if !clean.is_empty() {
                    self.rename_insert_text(&clean);
                    cx.notify();
                }
            }
            return;
        }
        if self.rename_marked_range.is_some() {
            return;
        }
        // macOS 常见编辑快捷键：Cmd+Left / Cmd+Right（可叠加 Shift 选区）跳转行首尾，Cmd+Backspace 删至行首。
        if cfg!(target_os = "macos") && mods.platform {
            match key {
                "left" => {
                    cx.stop_propagation();
                    self.rename_move_cursor(0, mods.shift);
                    cx.notify();
                    return;
                }
                "right" => {
                    cx.stop_propagation();
                    self.rename_move_cursor(self.rename_stem.len(), mods.shift);
                    cx.notify();
                    return;
                }
                "backspace" => {
                    cx.stop_propagation();
                    if !self.rename_delete_selection() && self.rename_cursor > 0 {
                        let cursor = self.rename_cursor.min(self.rename_stem.len());
                        self.rename_stem.drain(0..cursor);
                        self.rename_cursor = 0;
                        self.rename_anchor = 0;
                    }
                    self.rename_error = None;
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        match key {
            "backspace" => {
                cx.stop_propagation();
                if !self.rename_delete_selection() && self.rename_cursor > 0 {
                    let cursor = self.rename_cursor.min(self.rename_stem.len());
                    let prev = if word_mod {
                        prev_word_boundary(&self.rename_stem, cursor)
                    } else {
                        prev_char_boundary(&self.rename_stem, cursor)
                    };
                    self.rename_stem.drain(prev..cursor);
                    self.rename_cursor = prev;
                    self.rename_anchor = prev;
                }
                self.rename_error = None;
                cx.notify();
            }
            "delete" => {
                cx.stop_propagation();
                if !self.rename_delete_selection() && self.rename_cursor < self.rename_stem.len() {
                    let cursor = self.rename_cursor.min(self.rename_stem.len());
                    let next = if word_mod {
                        next_word_boundary(&self.rename_stem, cursor)
                    } else {
                        next_char_boundary(&self.rename_stem, cursor)
                    };
                    self.rename_stem.drain(cursor..next);
                    self.rename_anchor = cursor;
                }
                self.rename_error = None;
                cx.notify();
            }
            "left" => {
                cx.stop_propagation();
                if !mods.shift && self.rename_has_selection() {
                    let start = self.rename_selection().start;
                    self.rename_move_cursor(start, false);
                } else {
                    let target = if word_mod {
                        prev_word_boundary(&self.rename_stem, self.rename_cursor)
                    } else {
                        prev_char_boundary(&self.rename_stem, self.rename_cursor)
                    };
                    self.rename_move_cursor(target, mods.shift);
                }
                cx.notify();
            }
            "right" => {
                cx.stop_propagation();
                if !mods.shift && self.rename_has_selection() {
                    let end = self.rename_selection().end;
                    self.rename_move_cursor(end, false);
                } else {
                    let target = if word_mod {
                        next_word_boundary(&self.rename_stem, self.rename_cursor)
                    } else {
                        next_char_boundary(&self.rename_stem, self.rename_cursor)
                    };
                    self.rename_move_cursor(target, mods.shift);
                }
                cx.notify();
            }
            "home" => {
                cx.stop_propagation();
                self.rename_move_cursor(0, mods.shift);
                cx.notify();
            }
            "end" => {
                cx.stop_propagation();
                self.rename_move_cursor(self.rename_stem.len(), mods.shift);
                cx.notify();
            }
            _ => {}
        }
    }

    fn rename_insert_text(&mut self, text: &str) {
        self.rename_delete_selection();
        let remaining = MAX_RENAME_STEM_CHARS.saturating_sub(self.rename_stem.chars().count());
        let clipped = truncate_to_max_chars(text, remaining);
        if clipped.is_empty() {
            return;
        }
        let pos = clamp_to_char_boundary(&self.rename_stem, self.rename_cursor);
        self.rename_stem.insert_str(pos, clipped);
        self.rename_cursor = pos + clipped.len();
        self.rename_anchor = self.rename_cursor;
        self.rename_error = None;
    }

    pub(super) fn render_trash_confirm_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let file_name = self
            .files
            .get(self.current_index)
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or_else(|| locale.t(TextKey::CommonThisImage))
            .to_owned();
        let confirm_prompt = locale.fmt_confirm_move_to_trash(&file_name);

        div()
            .id("trash-confirm-backdrop")
            .absolute()
            .inset_0()
            .p_4()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("trash-confirm-panel")
                    .w_full()
                    .max_w(px(400.0))
                    .rounded_xl()
                    .bg(rgb(palette.surface_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .px_6()
                    .py_5()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(palette.text_primary))
                                    .child(locale.t(TextKey::TrashMoveToTrash)),
                            )
                            .child(
                                div()
                                    .id("trash-confirm-close")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_trash_confirm(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/x.svg")
                                            .size(px(14.0))
                                            .text_color(rgb(palette.text_muted)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(palette.text_primary))
                            .child(confirm_prompt),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                div()
                                    .id("trash-confirm-cancel")
                                    .h(px(34.0))
                                    .px_4()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .bg(rgb(palette.canvas_bg))
                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(rgb(palette.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_trash_confirm(cx);
                                    }))
                                    .child(locale.t(TextKey::CommonCancel)),
                            )
                            .child(
                                div()
                                    .id("trash-confirm-ok")
                                    .h(px(34.0))
                                    .px_4()
                                    .rounded_lg()
                                    .bg(rgb(0xd93025))
                                    .hover(move |s| s.opacity(0.9))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(0xffffff))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_trash_current(cx);
                                    }))
                                    .child(locale.t(TextKey::TrashMoveToTrash)),
                            ),
                    ),
            )
    }

    pub(super) fn render_rename_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let primary_fg = match self.theme {
            ThemeMode::Dark => 0x131314,
            ThemeMode::Light => 0xffffff,
        };
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let focus = self.rename_focus.clone();
        let focus_for_paint = self.rename_focus.clone();
        let entity = cx.entity();
        let cursor = self.rename_cursor.min(self.rename_stem.len());
        let sel = self.rename_selection();
        let text_for_paint: SharedString = self.rename_stem.clone().into();
        let text_bounds_slot = std::rc::Rc::clone(&self.rename_text_bounds);
        let shaped_line_slot = std::rc::Rc::clone(&self.rename_shaped_line);

        let text_color = rgb(palette.text_primary).into();
        let sel_bg = rgb(palette.active_bg);
        let sel_fg = rgb(palette.accent).into();
        let caret_color = rgb(palette.accent);

        let input_box = div()
            .id("rename-input-box")
            .track_focus(&self.rename_focus)
            .on_key_down(cx.listener(Self::on_rename_key_down))
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(36.0))
            .px_3()
            .rounded_lg()
            .bg(rgb(palette.canvas_bg))
            .border_1()
            .border_color(rgb(palette.accent))
            .flex()
            .items_center()
            .overflow_hidden()
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    let idx = this.rename_index_for_x(event.position.x);
                    if event.click_count >= 3 {
                        this.rename_anchor = 0;
                        this.rename_cursor = this.rename_stem.len();
                        this.rename_selecting = false;
                    } else if event.click_count == 2 {
                        let start = prev_word_boundary(&this.rename_stem, idx);
                        let end = next_word_boundary(&this.rename_stem, idx);
                        this.rename_anchor = start;
                        this.rename_cursor = end;
                        this.rename_selecting = false;
                    } else if event.modifiers.shift {
                        this.rename_cursor = idx;
                        this.rename_selecting = true;
                    } else {
                        this.rename_anchor = idx;
                        this.rename_cursor = idx;
                        this.rename_selecting = true;
                    }
                    w.focus(&this.rename_focus, cx);
                    cx.notify();
                }),
            )
            .child(
                gpui_canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        text_bounds_slot.set(Some(bounds));
                        let style = window.text_style();
                        let font_size = style.font_size.to_pixels(window.rem_size());
                        let line_height = (font_size * 1.35).max(px(16.0));
                        let text_len = text_for_paint.len();
                        let mut runs = Vec::new();
                        if text_len > 0 {
                            let s0 = sel.start.min(text_len);
                            let s1 = sel.end.min(text_len);
                            if s0 < s1 {
                                if s0 > 0 {
                                    let mut r = style.to_run(s0);
                                    r.color = text_color;
                                    runs.push(r);
                                }
                                let mut r_sel = style.to_run(s1 - s0);
                                r_sel.color = sel_fg;
                                runs.push(r_sel);
                                if s1 < text_len {
                                    let mut r = style.to_run(text_len - s1);
                                    r.color = text_color;
                                    runs.push(r);
                                }
                            } else {
                                let mut r = style.to_run(text_len);
                                r.color = text_color;
                                runs.push(r);
                            }
                        }
                        let shaped: ShapedLine = if text_len > 0 {
                            window.text_system().shape_line(
                                text_for_paint.clone(),
                                font_size,
                                &runs,
                                None,
                            )
                        } else {
                            ShapedLine::default()
                        };
                        let origin = point(
                            bounds.left(),
                            bounds.top() + (bounds.size.height - line_height) * 0.5,
                        );
                        if !sel.is_empty() && text_len > 0 {
                            let x0 = shaped.x_for_index(sel.start.min(text_len));
                            let x1 = shaped.x_for_index(sel.end.min(text_len));
                            let sel_bounds = Bounds::new(
                                point(origin.x + x0, origin.y - px(1.0)),
                                size((x1 - x0).max(px(1.0)), line_height + px(2.0)),
                            );
                            window.paint_quad(fill(sel_bounds, sel_bg));
                        }
                        if text_len > 0 {
                            let _ = shaped.paint(
                                origin,
                                line_height,
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                        }
                        if sel.is_empty() && focus_for_paint.is_focused(window) {
                            let cx_px = if text_len > 0 {
                                shaped.x_for_index(cursor.min(text_len))
                            } else {
                                px(0.0)
                            };
                            let caret_h = line_height.min(px(16.0));
                            let caret_bounds = Bounds::new(
                                point(
                                    origin.x + cx_px,
                                    bounds.top() + (bounds.size.height - caret_h) * 0.5,
                                ),
                                size(px(1.5), caret_h),
                            );
                            window.paint_quad(fill(caret_bounds, caret_color));
                        }
                        *shaped_line_slot.borrow_mut() = Some(shaped);
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                    },
                )
                .size_full(),
            );

        let mut panel = div()
            .id("rename-dialog-panel")
            .w_full()
            .max_w(px(460.0))
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .px_6()
            .py_5()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(palette.text_primary))
                            .child(locale.t(TextKey::CommonRename)),
                    )
                    .child(
                        div()
                            .id("rename-close-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.close_rename_dialog(w, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(
                div().flex().items_center().gap_2().child(input_box).child(
                    div()
                        .h(px(36.0))
                        .px_3()
                        .rounded_lg()
                        .bg(rgb(palette.canvas_bg))
                        .border_1()
                        .border_color(rgb(palette.border_color))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(palette.text_muted))
                        .child(self.rename_ext.clone()),
                ),
            );

        if let Some(ref err) = self.rename_error {
            panel = panel.child(div().text_xs().text_color(rgb(0xf28b82)).child(err.clone()));
        }

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    div()
                        .id("rename-cancel-btn")
                        .h(px(34.0))
                        .px_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(palette.border_color))
                        .bg(rgb(palette.canvas_bg))
                        .hover(move |s| s.bg(rgb(palette.hover_bg)))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.close_rename_dialog(w, cx);
                        }))
                        .child(locale.t(TextKey::CommonCancel)),
                )
                .child(
                    div()
                        .id("rename-confirm-btn")
                        .h(px(34.0))
                        .px_5()
                        .rounded_lg()
                        .bg(rgb(palette.accent))
                        .hover(move |s| s.opacity(0.9))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(primary_fg))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.confirm_rename(w, cx);
                        }))
                        .child(locale.t(TextKey::CommonOk)),
                ),
        );

        div()
            .id("rename-dialog-backdrop")
            .absolute()
            .inset_0()
            .p_4()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if !this.rename_selecting {
                    return;
                }
                if !event.dragging() {
                    this.rename_selecting = false;
                    return;
                }
                let idx = this.rename_index_for_x(event.position.x);
                if idx != this.rename_cursor {
                    this.rename_cursor = idx;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.rename_selecting {
                        this.rename_selecting = false;
                        cx.notify();
                    }
                }),
            )
            .child(panel)
    }
}

fn clamp_to_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn prev_char_boundary(s: &str, byte_idx: usize) -> usize {
    let clamped = clamp_to_char_boundary(s, byte_idx);
    s[..clamped]
        .char_indices()
        .next_back()
        .map_or(0, |(idx, _)| idx)
}

fn next_char_boundary(s: &str, byte_idx: usize) -> usize {
    let clamped = clamp_to_char_boundary(s, byte_idx);
    s[clamped..]
        .chars()
        .next()
        .map_or(s.len(), |ch| clamped + ch.len_utf8())
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn prev_word_boundary(s: &str, byte_idx: usize) -> usize {
    let clamped = clamp_to_char_boundary(s, byte_idx);
    let mut iter = s[..clamped].char_indices().rev().peekable();
    // 先跳过光标左侧连续的非词字符（如连字符、空格、点号）
    while let Some(&(_, ch)) = iter.peek() {
        if is_word_char(ch) {
            break;
        }
        iter.next();
    }
    let mut target = 0usize;
    for (idx, ch) in iter {
        if is_word_char(ch) {
            target = idx;
        } else {
            break;
        }
    }
    target
}

fn next_word_boundary(s: &str, byte_idx: usize) -> usize {
    let clamped = clamp_to_char_boundary(s, byte_idx);
    let mut iter = s[clamped..].char_indices().peekable();
    // 先跳过光标右侧连续的非词字符
    while let Some(&(_, ch)) = iter.peek() {
        if is_word_char(ch) {
            break;
        }
        iter.next();
    }
    let mut end = clamped;
    for (rel_idx, ch) in iter {
        if is_word_char(ch) {
            end = clamped + rel_idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == clamped { s.len() } else { end }
}

fn utf8_to_utf16_offset(s: &str, utf8_idx: usize) -> usize {
    let clamped = clamp_to_char_boundary(s, utf8_idx);
    s[..clamped].encode_utf16().count()
}

fn utf16_to_utf8_offset(s: &str, utf16_idx: usize) -> usize {
    let mut u16_pos = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_pos >= utf16_idx {
            return byte_idx;
        }
        u16_pos += ch.len_utf16();
    }
    s.len()
}

impl EntityInputHandler for ViewRsApp {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let start = utf16_to_utf8_offset(&self.rename_stem, range.start);
        let end = utf16_to_utf8_offset(&self.rename_stem, range.end);
        let clamped_start = start.min(end);
        let clamped_end = end.max(start);
        *adjusted_range = Some(
            utf8_to_utf16_offset(&self.rename_stem, clamped_start)
                ..utf8_to_utf16_offset(&self.rename_stem, clamped_end),
        );
        Some(self.rename_stem[clamped_start..clamped_end].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.rename_selection();
        Some(UTF16Selection {
            range: utf8_to_utf16_offset(&self.rename_stem, sel.start)
                ..utf8_to_utf16_offset(&self.rename_stem, sel.end),
            reversed: self.rename_cursor < self.rename_anchor,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.rename_marked_range.as_ref().map(|r| {
            utf8_to_utf16_offset(&self.rename_stem, r.start)
                ..utf8_to_utf16_offset(&self.rename_stem, r.end)
        })
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.rename_marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.show_rename_dialog {
            return;
        }
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        let replace_range = if let Some(r) = range_utf16 {
            let s = utf16_to_utf8_offset(&self.rename_stem, r.start);
            let e = utf16_to_utf8_offset(&self.rename_stem, r.end);
            s.min(e)..s.max(e)
        } else if let Some(marked) = self.rename_marked_range.take() {
            marked
        } else {
            self.rename_selection()
        };
        let start = clamp_to_char_boundary(&self.rename_stem, replace_range.start);
        let end = clamp_to_char_boundary(&self.rename_stem, replace_range.end).max(start);
        let kept_chars =
            self.rename_stem[..start].chars().count() + self.rename_stem[end..].chars().count();
        let clipped =
            truncate_to_max_chars(&clean, MAX_RENAME_STEM_CHARS.saturating_sub(kept_chars));
        self.rename_stem.replace_range(start..end, clipped);
        self.rename_cursor = start + clipped.len();
        self.rename_anchor = self.rename_cursor;
        self.rename_marked_range = None;
        self.rename_error = None;
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.show_rename_dialog {
            return;
        }
        let replace_range = if let Some(r) = range_utf16 {
            let s = utf16_to_utf8_offset(&self.rename_stem, r.start);
            let e = utf16_to_utf8_offset(&self.rename_stem, r.end);
            s.min(e)..s.max(e)
        } else if let Some(marked) = self.rename_marked_range.take() {
            marked
        } else {
            self.rename_selection()
        };
        let start = clamp_to_char_boundary(&self.rename_stem, replace_range.start);
        let end = clamp_to_char_boundary(&self.rename_stem, replace_range.end).max(start);
        let kept_chars =
            self.rename_stem[..start].chars().count() + self.rename_stem[end..].chars().count();
        let clipped =
            truncate_to_max_chars(new_text, MAX_RENAME_STEM_CHARS.saturating_sub(kept_chars));
        self.rename_stem.replace_range(start..end, clipped);
        if clipped.is_empty() {
            self.rename_marked_range = None;
            self.rename_cursor = start;
        } else {
            self.rename_marked_range = Some(start..(start + clipped.len()));
            self.rename_cursor = match new_selected_range_utf16 {
                Some(sel) => start + utf16_to_utf8_offset(clipped, sel.end),
                None => start + clipped.len(),
            };
        }
        self.rename_anchor = self.rename_cursor;
        self.rename_error = None;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let byte_idx = self.rename_index_for_x(point.x);
        Some(utf8_to_utf16_offset(&self.rename_stem, byte_idx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_boundaries_handle_ascii_separators_and_cjk() {
        let s = "2026-风景_01 final";
        let end = s.len();
        let before_final = prev_word_boundary(s, end);
        assert_eq!(&s[before_final..], "final");

        let before_cjk = prev_word_boundary(s, before_final);
        assert_eq!(&s[before_cjk..before_final], "风景_01 ");

        let start = prev_word_boundary(s, before_cjk);
        assert_eq!(start, 0);

        let after_2026 = next_word_boundary(s, 0);
        assert_eq!(&s[..after_2026], "2026");

        let after_cjk = next_word_boundary(s, after_2026);
        assert_eq!(&s[after_2026..after_cjk], "-风景_01");

        let after_final = next_word_boundary(s, after_cjk);
        assert_eq!(after_final, s.len());
    }

    #[test]
    fn char_and_utf16_boundaries_roundtrip_cjk_and_emoji() {
        let s = "照片😀_01";
        let p1 = next_char_boundary(s, 0);
        assert_eq!(&s[..p1], "照");
        let p2 = next_char_boundary(s, p1);
        assert_eq!(&s[..p2], "照片");
        let p3 = next_char_boundary(s, p2);
        assert_eq!(&s[..p3], "照片😀");
        assert_eq!(prev_char_boundary(s, p3), p2);

        let u16_p3 = utf8_to_utf16_offset(s, p3);
        assert_eq!(u16_p3, 4); // 2 BMP CJK chars + 2 UTF-16 code units for emoji
        assert_eq!(utf16_to_utf8_offset(s, u16_p3), p3);
    }

    #[test]
    fn truncate_to_max_chars_and_boundary_helpers_stay_utf8_safe() {
        let s = "照片😀_测试文件名";
        assert_eq!(truncate_to_max_chars(s, 0), "");
        assert_eq!(truncate_to_max_chars(s, 3), "照片😀");
        assert_eq!(truncate_to_max_chars(s, 100), s);
        // 即使传入非字符边界字节偏移也绝不 panic
        assert_eq!(prev_char_boundary(s, 1), 0);
        assert_eq!(next_char_boundary(s, 1), 3);
        assert_eq!(utf8_to_utf16_offset(s, 4), 1);
    }
}
