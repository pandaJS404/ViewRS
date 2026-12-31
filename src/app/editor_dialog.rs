//! 轻量图片编辑（裁剪、旋转、翻转、调色、快速保存）弹窗与交互。

use std::borrow::Cow;
use std::sync::Arc;

use arboard::{Clipboard, ImageData};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled,
    Window, div, img, px, rgb, svg,
};

use super::ViewRsApp;
use super::theme::{CropDragMode, ThemeMode, ThemePalette};
use super::widgets::{editor_stepper_row, option_chip};
use crate::decoder::Rotation;
use crate::editor::{self, CropAspect, CropRect, EditAdjustments, ExportFormat, ExportSettings};
use crate::i18n::TextKey;

/// 编辑器预览图最长边上限（提高至 2048px，支持放大 4×–8× 精准裁剪时仍保持清晰）。
const EDITOR_PREVIEW_MAX_EDGE: u32 = 2048;
/// 裁剪预览区缩放倍率范围（1.0 = 完整适应预览框，最高 8.0×）。
const EDITOR_MIN_ZOOM: f32 = 1.0;
const EDITOR_MAX_ZOOM: f32 = 8.0;

fn hit_test_crop_handle(
    px_x: f32,
    px_y: f32,
    crop: CropRect,
    draw_w: f32,
    draw_h: f32,
) -> Option<(bool, bool, bool, bool)> {
    const HIT_PX: f32 = 12.0;
    let x0 = crop.x * draw_w;
    let y0 = crop.y * draw_h;
    let x1 = (crop.x + crop.w) * draw_w;
    let y1 = (crop.y + crop.h) * draw_h;

    if px_x < x0 - HIT_PX || px_x > x1 + HIT_PX || px_y < y0 - HIT_PX || px_y > y1 + HIT_PX {
        return None;
    }

    let near_left = (px_x - x0).abs() <= HIT_PX;
    let near_right = (px_x - x1).abs() <= HIT_PX;
    let near_top = (px_y - y0).abs() <= HIT_PX;
    let near_bottom = (px_y - y1).abs() <= HIT_PX;

    let left = near_left && (!near_right || (px_x - x0).abs() <= (px_x - x1).abs());
    let right = near_right && !left;
    let top = near_top && (!near_bottom || (px_y - y0).abs() <= (px_y - y1).abs());
    let bottom = near_bottom && !top;

    if left || right || top || bottom {
        Some((left, right, top, bottom))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn resize_crop_rect(
    orig: CropRect,
    dx: f32,
    dy: f32,
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
    aspect_ratio: Option<f32>,
    draw_w: f32,
    draw_h: f32,
    min_span: f32,
) -> CropRect {
    let mut x0 = orig.x;
    let mut y0 = orig.y;
    let mut x1 = orig.x + orig.w;
    let mut y1 = orig.y + orig.h;

    if left {
        x0 = (orig.x + dx).clamp(0.0, (x1 - min_span).max(0.0));
    }
    if right {
        x1 = (orig.x + orig.w + dx).clamp((x0 + min_span).min(1.0), 1.0);
    }
    if top {
        y0 = (orig.y + dy).clamp(0.0, (y1 - min_span).max(0.0));
    }
    if bottom {
        y1 = (orig.y + orig.h + dy).clamp((y0 + min_span).min(1.0), 1.0);
    }

    if let Some(target_ratio) = aspect_ratio
        && draw_w > 0.0
        && draw_h > 0.0
    {
        let norm_ratio = target_ratio * (draw_h / draw_w);
        if norm_ratio.is_finite() && norm_ratio > 0.0 {
            let w = (x1 - x0).max(min_span);
            let h = (y1 - y0).max(min_span);
            if left || right {
                let mut next_h = w / norm_ratio;
                let max_h = if top {
                    y1
                } else if bottom {
                    1.0 - y0
                } else {
                    1.0
                };
                if next_h > max_h {
                    next_h = max_h;
                    let next_w = next_h * norm_ratio;
                    if left {
                        x0 = (x1 - next_w).max(0.0);
                    } else {
                        x1 = (x0 + next_w).min(1.0);
                    }
                }
                if top {
                    y0 = (y1 - next_h).max(0.0);
                } else if bottom {
                    y1 = (y0 + next_h).min(1.0);
                } else {
                    let cy = (y0 + y1) * 0.5;
                    y0 = (cy - next_h * 0.5).clamp(0.0, (1.0 - next_h).max(0.0));
                    y1 = (y0 + next_h).min(1.0);
                }
            } else {
                let mut next_w = h * norm_ratio;
                if next_w > 1.0 {
                    next_w = 1.0;
                    let next_h = next_w / norm_ratio;
                    if top {
                        y0 = (y1 - next_h).max(0.0);
                    } else {
                        y1 = (y0 + next_h).min(1.0);
                    }
                }
                let cx = (x0 + x1) * 0.5;
                x0 = (cx - next_w * 0.5).clamp(0.0, (1.0 - next_w).max(0.0));
                x1 = (x0 + next_w).min(1.0);
            }
        }
    }

    CropRect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(min_span),
        h: (y1 - y0).max(min_span),
    }
    .clamped()
}

fn clamp_editor_pan(
    pan_x: f32,
    pan_y: f32,
    draw_w: f32,
    draw_h: f32,
    box_w: f32,
    box_h: f32,
) -> (f32, f32) {
    let max_x = ((draw_w - box_w) * 0.5).max(0.0);
    let max_y = ((draw_h - box_h) * 0.5).max(0.0);
    (pan_x.clamp(-max_x, max_x), pan_y.clamp(-max_y, max_y))
}

#[allow(clippy::too_many_arguments)]
fn zoom_editor_at(
    old_zoom: f32,
    pan_x: f32,
    pan_y: f32,
    target_zoom: f32,
    cursor_x: f32,
    cursor_y: f32,
    box_left: f32,
    box_top: f32,
    box_w: f32,
    box_h: f32,
    base_w: f32,
    base_h: f32,
) -> (f32, f32, f32) {
    let old_z = old_zoom.clamp(EDITOR_MIN_ZOOM, EDITOR_MAX_ZOOM);
    let new_z = target_zoom.clamp(EDITOR_MIN_ZOOM, EDITOR_MAX_ZOOM);
    if (new_z - EDITOR_MIN_ZOOM).abs() < 1e-4 {
        return (EDITOR_MIN_ZOOM, 0.0, 0.0);
    }
    let ratio = new_z / old_z;
    let cx = cursor_x - (box_left + box_w * 0.5);
    let cy = cursor_y - (box_top + box_h * 0.5);
    let next_pan_x = cx - (cx - pan_x) * ratio;
    let next_pan_y = cy - (cy - pan_y) * ratio;
    let (clamped_x, clamped_y) = clamp_editor_pan(
        next_pan_x,
        next_pan_y,
        base_w * new_z,
        base_h * new_z,
        box_w,
        box_h,
    );
    (new_z, clamped_x, clamped_y)
}

impl ViewRsApp {
    pub(super) fn open_editor_dialog(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.editor_loading {
            return;
        }
        let Some(image) = self.current_image.as_ref().cloned() else {
            let locale = self.locale();
            self.show_toast(locale.t(TextKey::EditorNoImage), true, cx);
            return;
        };
        let path = self.files.get(self.current_index).cloned();
        let target_path = path.clone();
        let rotation_turns = self.rotation_turns;
        self.editor_open_gen = self.editor_open_gen.wrapping_add(1);
        let open_gen = self.editor_open_gen;
        self.editor_loading = true;

        let task = cx.background_executor().spawn(async move {
            let rgba = Self::resolve_full_image_rgba(image, path, rotation_turns)?;
            let base_rgba = Arc::new(rgba);
            let preview = editor::build_editor_preview(
                &base_rgba,
                &EditAdjustments::default(),
                EDITOR_PREVIEW_MAX_EDGE,
            );
            Some((base_rgba, preview))
        });

        cx.spawn(async move |this, cx| {
            let loaded = task.await;
            let _ = this.update(cx, |app, cx| {
                let stale = app.editor_open_gen != open_gen
                    || app.files.get(app.current_index) != target_path.as_ref();
                if stale {
                    if let Some((_, preview)) = loaded {
                        cx.drop_image(preview, None);
                    }
                    if app.editor_open_gen == open_gen {
                        app.editor_loading = false;
                    }
                    return;
                }
                app.editor_loading = false;
                let Some((base_rgba, preview)) = loaded else {
                    let locale = app.locale();
                    app.show_toast(locale.t(TextKey::EditorLoadFullFailed), true, cx);
                    return;
                };
                app.editor_edits = EditAdjustments::default();
                if let Some(old) = app.editor_preview.replace(preview) {
                    cx.drop_image(old, None);
                }
                app.editor_base_rgba = Some(base_rgba);
                app.editor_crop_drag = None;
                app.editor_zoom = EDITOR_MIN_ZOOM;
                app.editor_pan_x = 0.0;
                app.editor_pan_y = 0.0;
                app.editor_saving = false;
                app.show_editor_dialog = true;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn close_editor_dialog(&mut self, cx: &mut Context<Self>) {
        if self.editor_saving {
            return;
        }
        self.editor_open_gen = self.editor_open_gen.wrapping_add(1);
        self.editor_loading = false;
        self.show_editor_dialog = false;
        self.editor_crop_drag = None;
        self.editor_zoom = EDITOR_MIN_ZOOM;
        self.editor_pan_x = 0.0;
        self.editor_pan_y = 0.0;
        if let Some(old) = self.editor_preview.take() {
            cx.drop_image(old, None);
        }
        self.editor_base_rgba = None;
        cx.notify();
    }

    fn refresh_editor_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(ref base) = self.editor_base_rgba {
            let next =
                editor::build_editor_preview(base, &self.editor_edits, EDITOR_PREVIEW_MAX_EDGE);
            if let Some(old) = self.editor_preview.replace(next) {
                cx.drop_image(old, None);
            }
            cx.notify();
        }
    }

    fn editor_rotate_90(&mut self, dir: Rotation, cx: &mut Context<Self>) {
        let Some(base) = self.editor_base_rgba.as_ref() else {
            return;
        };
        let rotated = match dir {
            Rotation::Cw90 => image::imageops::rotate90(base.as_ref()),
            Rotation::Ccw90 => image::imageops::rotate270(base.as_ref()),
        };
        self.editor_edits.crop = CropRect::full();
        self.editor_edits.crop_aspect = CropAspect::Free;
        self.editor_zoom = EDITOR_MIN_ZOOM;
        self.editor_pan_x = 0.0;
        self.editor_pan_y = 0.0;
        self.editor_base_rgba = Some(Arc::new(rotated));
        self.refresh_editor_preview(cx);
    }

    fn copy_edited_to_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.editor_saving {
            return;
        }
        let Some(base) = self.editor_base_rgba.clone() else {
            return;
        };
        let edits = self.editor_edits;
        self.editor_saving = true;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let edited = editor::apply_edits(&base, &edits, true);
            let img_data = ImageData {
                width: edited.width() as usize,
                height: edited.height() as usize,
                bytes: Cow::Borrowed(edited.as_raw()),
            };
            Clipboard::new()
                .and_then(|mut cb| cb.set_image(img_data))
                .map_err(|err| err.to_string())
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.editor_saving = false;
                let locale = app.locale();
                match result {
                    Ok(()) => {
                        app.show_editor_dialog = false;
                        app.editor_crop_drag = None;
                        if let Some(old) = app.editor_preview.take() {
                            cx.drop_image(old, None);
                        }
                        app.editor_base_rgba = None;
                        app.show_toast(locale.t(TextKey::CommonImageCopied), false, cx);
                        cx.notify();
                    }
                    Err(err) => {
                        let msg = locale.fmt_clipboard_unavailable(&err);
                        app.show_toast(msg, true, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn quick_save_edited_png(&mut self, cx: &mut Context<Self>) {
        if self.editor_saving {
            return;
        }
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let Some(base) = self.editor_base_rgba.clone() else {
            return;
        };
        let edits = self.editor_edits;
        let overwrite_pref = self.settings.editor_overwrite_original;
        self.editor_saving = true;
        cx.notify();
        let src_path = path.clone();
        let task = cx.background_executor().spawn(async move {
            let edited = editor::apply_edits(&base, &edits, true);
            let native_fmt = ExportFormat::from_source_path(&src_path);
            let settings = ExportSettings {
                format: native_fmt.unwrap_or(ExportFormat::Png),
                ..ExportSettings::default()
            };
            let did_overwrite = overwrite_pref && native_fmt.is_some();
            let dest = if did_overwrite {
                src_path.clone()
            } else {
                editor::unique_export_path(&src_path, &settings, true)
            };
            editor::encode_image_to_path(&edited, &dest, &settings).map(|()| (dest, did_overwrite))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.editor_saving = false;
                match result {
                    Ok((dest, did_overwrite)) => {
                        let locale = app.locale();
                        let name = dest
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or_else(|| locale.t(TextKey::CommonImageNoun))
                            .to_owned();
                        app.show_editor_dialog = false;
                        app.editor_crop_drag = None;
                        if let Some(old) = app.editor_preview.take() {
                            cx.drop_image(old, None);
                        }
                        app.editor_base_rgba = None;
                        if did_overwrite {
                            app.cache.invalidate_path(&path);
                            app.thumbs.invalidate_path(&path);
                            app.rotation_turns = 0;
                            app.load_current_image(true, None, cx);
                            if app.show_filmstrip && app.files.len() >= 2 {
                                app.thumb_loader.schedule(&app.files, app.current_index);
                            }
                            let msg = locale.fmt_saved_overwritten(&name);
                            app.show_toast(msg, false, cx);
                        } else {
                            let msg = locale.fmt_saved(&name);
                            app.show_toast(msg, false, cx);
                        }
                    }
                    Err(err) => {
                        app.show_toast(err, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn render_editor_dialog(
        &self,
        palette: ThemePalette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(ref base) = self.editor_base_rgba else {
            return div().id("editor-empty");
        };
        let Some(ref preview) = self.editor_preview else {
            return div().id("editor-empty-preview");
        };
        let locale = self.locale();
        let img_w = base.width();
        let img_h = base.height();
        let edits = self.editor_edits;
        let primary_fg = match self.theme {
            ThemeMode::Dark => 0x131314,
            ThemeMode::Light => 0xffffff,
        };
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let stage_bg = match self.theme {
            ThemeMode::Dark => 0x18191b,
            ThemeMode::Light => 0xf0f2f5,
        };
        let mask_bg = gpui::rgba(0x0000008c);

        let vp = window.viewport_size();
        let vw = f32::from(vp.width);
        let vh = f32::from(vp.height);
        let dialog_w = (vw - 48.0).min(1120.0).max(560.0_f32.min(vw));
        let dialog_h = (vh - 48.0).min(700.0).max(460.0_f32.min(vh));
        let left_w = 288.0_f32;
        let right_w = (dialog_w - left_w - 1.0).max(240.0);
        let right_h = (dialog_h - 52.0 - 60.0).max(260.0);
        let stage_box_w = (right_w - 32.0).max(180.0);
        let stage_box_h = (right_h - 60.0).max(180.0);
        let fit_scale = (stage_box_w / img_w.max(1) as f32).min(stage_box_h / img_h.max(1) as f32);
        let base_w = (img_w.max(1) as f32 * fit_scale).max(16.0);
        let base_h = (img_h.max(1) as f32 * fit_scale).max(16.0);
        let zoom = self.editor_zoom.clamp(EDITOR_MIN_ZOOM, EDITOR_MAX_ZOOM);
        let draw_w = base_w * zoom;
        let draw_h = base_h * zoom;
        let (pan_x, pan_y) = clamp_editor_pan(
            self.editor_pan_x,
            self.editor_pan_y,
            draw_w,
            draw_h,
            stage_box_w,
            stage_box_h,
        );
        let stage_box_left = (vw - dialog_w) * 0.5 + left_w + 1.0 + (right_w - stage_box_w) * 0.5;
        let stage_box_top = (vh - dialog_h) * 0.5 + 52.0 + 16.0;
        let img_rel_x = (stage_box_w - draw_w) * 0.5 + pan_x;
        let img_rel_y = (stage_box_h - draw_h) * 0.5 + pan_y;
        let stage_left = stage_box_left + img_rel_x;
        let stage_top = stage_box_top + img_rel_y;
        let zoom_pct = (zoom * 100.0).round() as u32;

        let crop = edits.crop.clamped();
        let cx_px = (crop.x * draw_w).round();
        let cy_px = (crop.y * draw_h).round();
        let cw_px = (crop.w * draw_w)
            .round()
            .max(1.0)
            .min((draw_w - cx_px).max(1.0));
        let ch_px = (crop.h * draw_h)
            .round()
            .max(1.0)
            .min((draw_h - cy_px).max(1.0));
        let (_, _, out_cw, out_ch) = crop.to_pixel_rect(img_w, img_h);

        let mut aspect_row_1 = div().flex().gap_2();
        for (i, &aspect) in CropAspect::ALL[..3].iter().enumerate() {
            let active = edits.crop_aspect == aspect;
            aspect_row_1 = aspect_row_1.child(option_chip(
                ("ed-asp-a", i),
                aspect.label(locale),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.editor_edits.crop_aspect = aspect;
                    if let Some(ref b) = this.editor_base_rgba {
                        this.editor_edits.crop =
                            CropRect::centered_for_aspect(aspect, b.width(), b.height());
                    }
                    cx.notify();
                }),
            ));
        }
        let mut aspect_row_2 = div().flex().gap_2();
        for (i, &aspect) in CropAspect::ALL[3..].iter().enumerate() {
            let active = edits.crop_aspect == aspect;
            aspect_row_2 = aspect_row_2.child(option_chip(
                ("ed-asp-b", i),
                aspect.label(locale),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.editor_edits.crop_aspect = aspect;
                    if let Some(ref b) = this.editor_base_rgba {
                        this.editor_edits.crop =
                            CropRect::centered_for_aspect(aspect, b.width(), b.height());
                    }
                    cx.notify();
                }),
            ));
        }

        let left = div()
            .id("editor-left-panel")
            .w(px(left_w))
            .flex_shrink_0()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(rgb(palette.border_color))
            .px_5()
            .py_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_color(rgb(palette.text_muted))
                                    .child(locale.t(TextKey::EditorCrop)),
                            )
                            .child(
                                div()
                                    .id("ed-reset-crop")
                                    .text_color(rgb(palette.accent))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.editor_edits.crop_aspect = CropAspect::Free;
                                        this.editor_edits.crop = CropRect::full();
                                        cx.notify();
                                    }))
                                    .child(locale.t(TextKey::EditorResetCrop)),
                            ),
                    )
                    .child(aspect_row_1)
                    .child(aspect_row_2),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_color(rgb(palette.text_muted))
                            .child(locale.t(TextKey::EditorRotateFlip)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(option_chip(
                                "ed-flip-h",
                                locale.t(TextKey::EditorFlipHorizontal),
                                edits.flip_h,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_edits.flip_h = !this.editor_edits.flip_h;
                                    this.refresh_editor_preview(cx);
                                }),
                            ))
                            .child(option_chip(
                                "ed-flip-v",
                                locale.t(TextKey::EditorFlipVertical),
                                edits.flip_v,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_edits.flip_v = !this.editor_edits.flip_v;
                                    this.refresh_editor_preview(cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(option_chip(
                                "ed-rot-ccw",
                                locale.t(TextKey::EditorLeft90),
                                false,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_rotate_90(Rotation::Ccw90, cx);
                                }),
                            ))
                            .child(option_chip(
                                "ed-rot-cw",
                                locale.t(TextKey::EditorRight90),
                                false,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_rotate_90(Rotation::Cw90, cx);
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_color(rgb(palette.text_muted))
                            .child(locale.t(TextKey::EditorAdjust)),
                    )
                    .child(editor_stepper_row(
                        "ed-bri",
                        locale.t(TextKey::EditorBrightness),
                        edits.brightness,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.editor_edits.brightness =
                                (this.editor_edits.brightness - 10).max(-100);
                            this.refresh_editor_preview(cx);
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.editor_edits.brightness =
                                (this.editor_edits.brightness + 10).min(100);
                            this.refresh_editor_preview(cx);
                        }),
                    ))
                    .child(editor_stepper_row(
                        "ed-con",
                        locale.t(TextKey::EditorContrast),
                        edits.contrast,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.editor_edits.contrast =
                                (this.editor_edits.contrast - 10).max(-100);
                            this.refresh_editor_preview(cx);
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.editor_edits.contrast = (this.editor_edits.contrast + 10).min(100);
                            this.refresh_editor_preview(cx);
                        }),
                    ))
                    .child(editor_stepper_row(
                        "ed-sat",
                        locale.t(TextKey::EditorSaturation),
                        edits.saturation,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.editor_edits.saturation =
                                (this.editor_edits.saturation - 10).max(-100);
                            this.refresh_editor_preview(cx);
                        }),
                        cx.listener(|this, _, _, cx| {
                            this.editor_edits.saturation =
                                (this.editor_edits.saturation + 10).min(100);
                            this.refresh_editor_preview(cx);
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(option_chip(
                                "ed-gray",
                                locale.t(TextKey::EditorGrayscale),
                                edits.grayscale,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_edits.grayscale = !this.editor_edits.grayscale;
                                    this.refresh_editor_preview(cx);
                                }),
                            ))
                            .child(option_chip(
                                "ed-inv",
                                locale.t(TextKey::EditorInvert),
                                edits.invert,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_edits.invert = !this.editor_edits.invert;
                                    this.refresh_editor_preview(cx);
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .id("ed-reset-all")
                    .mt_1()
                    .min_h(px(30.0))
                    .py_0p5()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .text_color(rgb(palette.text_muted))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor_edits.reset_all();
                        this.refresh_editor_preview(cx);
                    }))
                    .child(locale.t(TextKey::EditorResetAll)),
            );

        let crop_image_layer = div()
            .id("editor-crop-image-layer")
            .absolute()
            .left(px(img_rel_x))
            .top(px(img_rel_y))
            .w(px(draw_w))
            .h(px(draw_h))
            .child(img(Arc::clone(preview)).size_full())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(cy_px))
                    .bg(mask_bg),
            )
            .child(
                div()
                    .absolute()
                    .top(px(cy_px + ch_px))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(mask_bg),
            )
            .child(
                div()
                    .absolute()
                    .top(px(cy_px))
                    .left_0()
                    .w(px(cx_px))
                    .h(px(ch_px))
                    .bg(mask_bg),
            )
            .child(
                div()
                    .absolute()
                    .top(px(cy_px))
                    .left(px(cx_px + cw_px))
                    .right_0()
                    .h(px(ch_px))
                    .bg(mask_bg),
            )
            .child(
                div()
                    .absolute()
                    .left(px(cx_px))
                    .top(px(cy_px))
                    .w(px(cw_px))
                    .h(px(ch_px))
                    .border_2()
                    .border_color(rgb(palette.accent))
                    // 四角与四边缩放手柄提示（视觉大小 9×9px / 18×5px，命中热区在 on_mouse_down 中为 12px）。
                    .child(
                        div()
                            .absolute()
                            .left(px(-4.0))
                            .top(px(-4.0))
                            .w(px(9.0))
                            .h(px(9.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(-4.0))
                            .top(px(-4.0))
                            .w(px(9.0))
                            .h(px(9.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(-4.0))
                            .bottom(px(-4.0))
                            .w(px(9.0))
                            .h(px(9.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(-4.0))
                            .bottom(px(-4.0))
                            .w(px(9.0))
                            .h(px(9.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px((cw_px * 0.5 - 9.0).max(0.0)))
                            .top(px(-3.0))
                            .w(px(18.0))
                            .h(px(5.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px((cw_px * 0.5 - 9.0).max(0.0)))
                            .bottom(px(-3.0))
                            .w(px(18.0))
                            .h(px(5.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(-3.0))
                            .top(px((ch_px * 0.5 - 9.0).max(0.0)))
                            .w(px(5.0))
                            .h(px(18.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(-3.0))
                            .top(px((ch_px * 0.5 - 9.0).max(0.0)))
                            .w(px(5.0))
                            .h(px(18.0))
                            .rounded(px(2.0))
                            .bg(rgb(0xffffff))
                            .border_1()
                            .border_color(rgb(palette.accent)),
                    ),
            );

        let crop_stage = div()
            .id("editor-crop-stage")
            .relative()
            .w(px(stage_box_w))
            .h(px(stage_box_h))
            .rounded_lg()
            .overflow_hidden()
            .bg(rgb(stage_bg))
            .cursor_crosshair()
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let dy = match ev.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 40.0,
                };
                if dy.abs() < 1e-4 {
                    return;
                }
                let factor = if dy > 0.0 { 1.18 } else { 1.0 / 1.18 };
                let (nz, npx, npy) = zoom_editor_at(
                    this.editor_zoom,
                    this.editor_pan_x,
                    this.editor_pan_y,
                    this.editor_zoom * factor,
                    f32::from(ev.position.x),
                    f32::from(ev.position.y),
                    stage_box_left,
                    stage_box_top,
                    stage_box_w,
                    stage_box_h,
                    base_w,
                    base_h,
                );
                this.editor_zoom = nz;
                this.editor_pan_x = npx;
                this.editor_pan_y = npy;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let rel_x = f32::from(ev.position.x) - stage_left;
                    let rel_y = f32::from(ev.position.y) - stage_top;
                    let nx = (rel_x / draw_w).clamp(0.0, 1.0);
                    let ny = (rel_y / draw_h).clamp(0.0, 1.0);
                    let cur = this.editor_edits.crop.clamped();
                    if let Some((left, right, top, bottom)) =
                        hit_test_crop_handle(rel_x, rel_y, cur, draw_w, draw_h)
                    {
                        this.editor_crop_drag = Some(CropDragMode::Resize {
                            start_x: nx,
                            start_y: ny,
                            orig: cur,
                            left,
                            right,
                            top,
                            bottom,
                        });
                        return;
                    }
                    let inside = !cur.is_full()
                        && nx >= cur.x
                        && nx <= cur.x + cur.w
                        && ny >= cur.y
                        && ny <= cur.y + cur.h;
                    this.editor_crop_drag = Some(if inside {
                        CropDragMode::Move {
                            start_x: nx,
                            start_y: ny,
                            orig: cur,
                        }
                    } else {
                        CropDragMode::Draw {
                            start_x: nx,
                            start_y: ny,
                        }
                    });
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if this.editor_zoom > EDITOR_MIN_ZOOM + 1e-4 {
                        this.editor_crop_drag = Some(CropDragMode::Pan {
                            start_x: f32::from(ev.position.x),
                            start_y: f32::from(ev.position.y),
                            orig_pan_x: pan_x,
                            orig_pan_y: pan_y,
                        });
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if this.editor_zoom > EDITOR_MIN_ZOOM + 1e-4 {
                        this.editor_crop_drag = Some(CropDragMode::Pan {
                            start_x: f32::from(ev.position.x),
                            start_y: f32::from(ev.position.y),
                            orig_pan_x: pan_x,
                            orig_pan_y: pan_y,
                        });
                    }
                }),
            )
            .child(crop_image_layer);

        let zoom_bar = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .id("ed-zoom-out")
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (nz, npx, npy) = zoom_editor_at(
                            this.editor_zoom,
                            this.editor_pan_x,
                            this.editor_pan_y,
                            this.editor_zoom / 1.25,
                            stage_box_left + stage_box_w * 0.5,
                            stage_box_top + stage_box_h * 0.5,
                            stage_box_left,
                            stage_box_top,
                            stage_box_w,
                            stage_box_h,
                            base_w,
                            base_h,
                        );
                        this.editor_zoom = nz;
                        this.editor_pan_x = npx;
                        this.editor_pan_y = npy;
                        cx.notify();
                    }))
                    .child("−"),
            )
            .child(
                div()
                    .id("ed-zoom-reset")
                    .min_h(px(24.0))
                    .py_0p5()
                    .px_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .text_color(if zoom > EDITOR_MIN_ZOOM + 1e-4 {
                        rgb(palette.accent)
                    } else {
                        rgb(palette.text_muted)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor_zoom = EDITOR_MIN_ZOOM;
                        this.editor_pan_x = 0.0;
                        this.editor_pan_y = 0.0;
                        cx.notify();
                    }))
                    .child(format!("{zoom_pct}%")),
            )
            .child(
                div()
                    .id("ed-zoom-in")
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (nz, npx, npy) = zoom_editor_at(
                            this.editor_zoom,
                            this.editor_pan_x,
                            this.editor_pan_y,
                            this.editor_zoom * 1.25,
                            stage_box_left + stage_box_w * 0.5,
                            stage_box_top + stage_box_h * 0.5,
                            stage_box_left,
                            stage_box_top,
                            stage_box_w,
                            stage_box_h,
                            base_w,
                            base_h,
                        );
                        this.editor_zoom = nz;
                        this.editor_pan_x = npx;
                        this.editor_pan_y = npy;
                        cx.notify();
                    }))
                    .child("+"),
            );

        let pan_hint = if zoom > EDITOR_MIN_ZOOM + 1e-4 {
            locale.t(TextKey::EditorRightDragToPan)
        } else {
            ""
        };

        let right = div()
            .w(px(right_w))
            .h(px(right_h))
            .pt(px(16.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(crop_stage)
            .child(
                div()
                    .w(px(stage_box_w))
                    .min_h(px(26.0))
                    .py_0p5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(rgb(palette.text_muted)).child(format!(
                        "{out_cw} × {out_ch} px · {}{pan_hint}",
                        edits.crop_aspect.label(locale)
                    )))
                    .child(zoom_bar),
            );

        let card = div()
            .id("editor-dialog-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w(px(dialog_w))
            .h(px(dialog_h))
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .flex()
            .flex_col()
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child(
                div()
                    .h(px(52.0))
                    .px_5()
                    .border_b_1()
                    .border_color(rgb(palette.border_color))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(locale.t(TextKey::CommonEdit)),
                    )
                    .child(
                        div()
                            .id("editor-close-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| this.close_editor_dialog(cx)))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(div().flex().h(px(right_h)).child(left).child(right))
            .child(
                div()
                    .h(px(60.0))
                    .px_5()
                    .border_t_1()
                    .border_color(rgb(palette.border_color))
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .id("editor-cancel-btn")
                                    .h(px(34.0))
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.close_editor_dialog(cx)),
                                    )
                                    .child(locale.t(TextKey::CommonCancel)),
                            )
                            .child(
                                div()
                                    .id("editor-to-export-btn")
                                    .h(px(34.0))
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_export_dialog(true, cx);
                                    }))
                                    .child(locale.t(TextKey::ExportConvertEllipsis)),
                            )
                            .child(
                                div()
                                    .id("editor-save-png-btn")
                                    .h(px(34.0))
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.quick_save_edited_png(cx)
                                        }),
                                    )
                                    .child(if self.editor_saving {
                                        locale.t(TextKey::CommonSaving)
                                    } else {
                                        locale.t(TextKey::CommonSave)
                                    }),
                            )
                            .child(
                                div()
                                    .id("editor-copy-btn")
                                    .h(px(34.0))
                                    .px_5()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_lg()
                                    .bg(rgb(palette.accent))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(primary_fg))
                                    .cursor_pointer()
                                    .hover(move |style| style.opacity(0.9))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.copy_edited_to_clipboard(cx)
                                    }))
                                    .child(locale.t(TextKey::CommonCopy)),
                            ),
                    ),
            );

        div()
            .id("editor-dialog-backdrop")
            .absolute()
            .inset_0()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                cx.stop_propagation();
                let Some(mode) = this.editor_crop_drag else {
                    return;
                };
                let mut changed = false;
                match mode {
                    CropDragMode::Pan {
                        start_x,
                        start_y,
                        orig_pan_x,
                        orig_pan_y,
                    } => {
                        let dx = f32::from(ev.position.x) - start_x;
                        let dy = f32::from(ev.position.y) - start_y;
                        let (npx, npy) = clamp_editor_pan(
                            orig_pan_x + dx,
                            orig_pan_y + dy,
                            draw_w,
                            draw_h,
                            stage_box_w,
                            stage_box_h,
                        );
                        if (npx - this.editor_pan_x).abs() > 0.25
                            || (npy - this.editor_pan_y).abs() > 0.25
                        {
                            this.editor_pan_x = npx;
                            this.editor_pan_y = npy;
                            changed = true;
                        }
                    }
                    CropDragMode::Move {
                        start_x,
                        start_y,
                        orig,
                    } => {
                        let nx = ((f32::from(ev.position.x) - stage_left) / draw_w).clamp(0.0, 1.0);
                        let ny = ((f32::from(ev.position.y) - stage_top) / draw_h).clamp(0.0, 1.0);
                        let next = CropRect {
                            x: orig.x + (nx - start_x),
                            y: orig.y + (ny - start_y),
                            w: orig.w,
                            h: orig.h,
                        }
                        .clamped();
                        let prev = this.editor_edits.crop;
                        if (next.x - prev.x).abs() > 1e-4
                            || (next.y - prev.y).abs() > 1e-4
                            || (next.w - prev.w).abs() > 1e-4
                            || (next.h - prev.h).abs() > 1e-4
                        {
                            this.editor_edits.crop = next;
                            changed = true;
                        }
                    }
                    CropDragMode::Resize {
                        start_x,
                        start_y,
                        orig,
                        left,
                        right,
                        top,
                        bottom,
                    } => {
                        let nx = ((f32::from(ev.position.x) - stage_left) / draw_w).clamp(0.0, 1.0);
                        let ny = ((f32::from(ev.position.y) - stage_top) / draw_h).clamp(0.0, 1.0);
                        let min_span = (0.04 / zoom).max(0.008);
                        let next = resize_crop_rect(
                            orig,
                            nx - start_x,
                            ny - start_y,
                            left,
                            right,
                            top,
                            bottom,
                            this.editor_edits.crop_aspect.ratio(),
                            draw_w,
                            draw_h,
                            min_span,
                        );
                        let prev = this.editor_edits.crop;
                        if (next.x - prev.x).abs() > 1e-4
                            || (next.y - prev.y).abs() > 1e-4
                            || (next.w - prev.w).abs() > 1e-4
                            || (next.h - prev.h).abs() > 1e-4
                        {
                            this.editor_edits.crop = next;
                            changed = true;
                        }
                    }
                    CropDragMode::Draw { start_x, start_y } => {
                        let nx = ((f32::from(ev.position.x) - stage_left) / draw_w).clamp(0.0, 1.0);
                        let ny = ((f32::from(ev.position.y) - stage_top) / draw_h).clamp(0.0, 1.0);
                        let min_span = (0.04 / zoom).max(0.008);
                        let mut dx = (nx - start_x).abs().max(min_span);
                        let mut dy = (ny - start_y).abs().max(min_span);
                        if let Some(target_ratio) = this.editor_edits.crop_aspect.ratio() {
                            let norm_ratio = target_ratio * (draw_h / draw_w);
                            dy = dx / norm_ratio;
                            if start_y + dy > 1.0 && ny >= start_y {
                                dy = (1.0 - start_y).max(min_span);
                                dx = dy * norm_ratio;
                            } else if start_y - dy < 0.0 && ny < start_y {
                                dy = start_y.max(min_span);
                                dx = dy * norm_ratio;
                            }
                        }
                        let x = if nx >= start_x { start_x } else { start_x - dx };
                        let y = if ny >= start_y { start_y } else { start_y - dy };
                        let next = CropRect { x, y, w: dx, h: dy }.clamped();
                        let prev = this.editor_edits.crop;
                        if (next.x - prev.x).abs() > 1e-4
                            || (next.y - prev.y).abs() > 1e-4
                            || (next.w - prev.w).abs() > 1e-4
                            || (next.h - prev.h).abs() > 1e-4
                        {
                            this.editor_edits.crop = next;
                            changed = true;
                        }
                    }
                }
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.editor_crop_drag = None;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.editor_crop_drag = None;
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, _, _, _| {
                    this.editor_crop_drag = None;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|this, _, _, _| {
                    this.editor_crop_drag = None;
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _, _, _| {
                    this.editor_crop_drag = None;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Middle,
                cx.listener(|this, _, _, _| {
                    this.editor_crop_drag = None;
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_editor_dialog(cx)),
            )
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_pan_clamps_to_zero_when_fitting_and_bounds_when_zoomed() {
        assert_eq!(
            clamp_editor_pan(50.0, -30.0, 400.0, 300.0, 600.0, 400.0),
            (0.0, 0.0)
        );
        assert_eq!(
            clamp_editor_pan(500.0, -500.0, 1200.0, 800.0, 600.0, 400.0),
            (300.0, -200.0)
        );
    }

    #[test]
    fn editor_zoom_anchors_cursor_and_resets_pan_at_min_zoom() {
        // 600x400 舞台，图片初始 600x400，鼠标位于舞台中心右侧 +100px
        let (z, px_off, py_off) = zoom_editor_at(
            1.0, 0.0, 0.0, 2.0, 400.0, 200.0, 0.0, 0.0, 600.0, 400.0, 600.0, 400.0,
        );
        assert!((z - 2.0).abs() < 1e-4);
        assert!((px_off - (-100.0)).abs() < 1e-3);
        assert!(py_off.abs() < 1e-3);

        // 缩回 1.0 时平移归零
        let (z_back, px_back, py_back) = zoom_editor_at(
            z, px_off, py_off, 0.8, 400.0, 200.0, 0.0, 0.0, 600.0, 400.0, 600.0, 400.0,
        );
        assert!((z_back - 1.0).abs() < 1e-4);
        assert_eq!((px_back, py_back), (0.0, 0.0));
    }

    #[test]
    fn crop_handle_hit_test_and_free_resize_work_within_bounds() {
        let crop = CropRect {
            x: 0.2,
            y: 0.2,
            w: 0.5,
            h: 0.5,
        };
        // 400x400 stage: top-left corner at (80, 80), bottom-right at (280, 280)
        assert_eq!(
            hit_test_crop_handle(82.0, 82.0, crop, 400.0, 400.0),
            Some((true, false, true, false))
        );
        assert_eq!(
            hit_test_crop_handle(280.0, 180.0, crop, 400.0, 400.0),
            Some((false, true, false, false))
        );
        assert_eq!(hit_test_crop_handle(180.0, 180.0, crop, 400.0, 400.0), None);

        let grown = resize_crop_rect(
            crop, 0.2, 0.1, false, true, false, true, None, 400.0, 400.0, 0.04,
        );
        assert!((grown.x - 0.2).abs() < 1e-4);
        assert!((grown.y - 0.2).abs() < 1e-4);
        assert!((grown.w - 0.7).abs() < 1e-4);
        assert!((grown.h - 0.6).abs() < 1e-4);

        let shrunk = resize_crop_rect(
            crop, 0.15, 0.0, true, false, false, false, None, 400.0, 400.0, 0.04,
        );
        assert!((shrunk.x - 0.35).abs() < 1e-4);
        assert!((shrunk.w - 0.35).abs() < 1e-4);
    }
}
