//! 单张与多图批量打印预览弹窗与打印任务调度。

use std::path::PathBuf;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, img, px, rgb, svg,
};

use super::theme::{ThemeMode, ThemePalette};
use super::widgets::print_segment_btn;
use super::{PICKER_PAGE_SIZE, ViewRsApp, picker_page_range};
use crate::decoder::DecodedImage;
use crate::i18n::TextKey;
use crate::print;

impl ViewRsApp {
    pub(super) fn print_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.current_image.as_ref() else {
            self.show_toast(print::PrintError::NoImage.to_string(), true, cx);
            return;
        };

        let existing_default = self.available_printers.first().cloned();
        self.print_settings = print::PrintSettings {
            printer: self.print_settings.printer.clone().or(existing_default),
            orientation: self.settings.print_orientation,
            paper: self.settings.print_paper,
            fit: self.settings.print_fit,
            margin: self.settings.print_margin,
            color_mode: self.settings.print_color_mode,
            duplex: self.settings.print_duplex,
            copies: 1,
        };
        self.print_selected.clear();
        self.print_selected.insert(self.current_index);
        self.print_preview_cursor = 0;
        self.print_preview_image = Some(Arc::clone(image));
        self.print_show_picker = false;
        self.print_picker_page = self.current_index / PICKER_PAGE_SIZE;
        self.show_print_dialog = true;
        self.print_submitting = false;
        self.printers_loading = true;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { print::list_printers() });
        cx.spawn_in(window, async move |this, cx| {
            let (printers, default_printer) = task.await;
            let _ = this.update(cx, |app, cx| {
                app.printers_loading = false;
                app.available_printers = printers;
                let still_valid = app
                    .print_settings
                    .printer
                    .as_ref()
                    .is_some_and(|p| app.available_printers.contains(p));
                if !still_valid {
                    app.print_settings.printer =
                        default_printer.or_else(|| app.available_printers.first().cloned());
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn selected_print_indices(&self) -> Vec<usize> {
        self.print_selected
            .iter()
            .copied()
            .filter(|&i| i < self.files.len())
            .collect()
    }

    fn step_print_preview(&mut self, delta: isize, cx: &mut Context<Self>) {
        let indices = self.selected_print_indices();
        if indices.is_empty() {
            return;
        }
        let len = indices.len() as isize;
        let next = (self.print_preview_cursor as isize + delta).rem_euclid(len) as usize;
        self.print_preview_cursor = next;
        self.refresh_print_preview_image(cx);
        cx.notify();
    }

    fn refresh_print_preview_image(&mut self, cx: &mut Context<Self>) {
        let indices = self.selected_print_indices();
        if indices.is_empty() {
            self.print_preview_cursor = 0;
            self.print_preview_image = None;
            return;
        }
        if self.print_preview_cursor >= indices.len() {
            self.print_preview_cursor = indices.len() - 1;
        }
        let target_idx = indices[self.print_preview_cursor];
        if target_idx == self.current_index {
            self.print_preview_image = self.current_image.clone();
            return;
        }
        let Some(path) = self.files.get(target_idx).cloned() else {
            return;
        };
        if let Some(cached) = self.cache.get_rotated(&path, 0) {
            self.print_preview_image = Some(cached);
            return;
        }
        let cache = self.cache.clone();
        let task = cx
            .background_executor()
            .spawn(async move { cache.get_or_decode(&path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                let current_indices = app.selected_print_indices();
                if current_indices.get(app.print_preview_cursor) == Some(&target_idx)
                    && let Ok(img) = result
                {
                    app.print_preview_image = Some(img);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn close_print_dialog(&mut self, cx: &mut Context<Self>) {
        if self.show_print_dialog {
            self.show_print_dialog = false;
            self.print_submitting = false;
            self.print_show_picker = false;
            let old_preview = self.print_preview_image.take();
            self.drop_preview_texture_if_unique(old_preview, cx);
            self.flush_evicted_textures(cx);
            cx.notify();
        }
    }

    pub(super) fn submit_print_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.print_submitting {
            return;
        }
        let indices = self.selected_print_indices();
        if indices.is_empty() {
            let locale = self.locale();
            self.show_toast(locale.t(TextKey::PrintSelectAtLeastOne), true, cx);
            return;
        }
        let current_idx = self.current_index;
        let current_turns = self.rotation_turns % 4;
        let items: Vec<(PathBuf, u8)> = indices
            .into_iter()
            .filter_map(|i| {
                let path = self.files.get(i).cloned()?;
                let turns = if i == current_idx { current_turns } else { 0 };
                Some((path, turns))
            })
            .collect();
        let settings = self.print_settings.clone();
        self.settings.print_paper = settings.paper;
        self.settings.print_orientation = settings.orientation;
        self.settings.print_fit = settings.fit;
        self.settings.print_margin = settings.margin;
        self.settings.print_color_mode = settings.color_mode;
        self.settings.print_duplex = settings.duplex;
        self.persist_settings();
        self.print_submitting = true;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { print::print_paths_with_settings(&items, &settings) });

        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.print_submitting = false;
                app.mark_active();
                match result {
                    Ok(message) => {
                        app.show_print_dialog = false;
                        app.print_show_picker = false;
                        app.print_preview_image = None;
                        app.show_toast(message, false, cx);
                    }
                    Err(err) => {
                        app.show_toast(err.to_string(), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_print_dialog(
        &self,
        image: &Arc<DecodedImage>,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let settings = &self.print_settings;
        let selected_indices = self.selected_print_indices();
        let selected_count = selected_indices.len();
        let total_files = self.files.len();
        let is_only_current = selected_count == 1
            && selected_indices.first() == Some(&self.current_index)
            && !self.print_show_picker;
        let is_all_selected =
            total_files > 0 && selected_count == total_files && !self.print_show_picker;
        let active_preview_idx = selected_indices
            .get(
                self.print_preview_cursor
                    .min(selected_count.saturating_sub(1)),
            )
            .copied()
            .unwrap_or(self.current_index);
        let preview_img = self.print_preview_image.as_ref().unwrap_or(image);
        let preview_file_name = self
            .files
            .get(active_preview_idx)
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or_else(|| locale.t(TextKey::CommonImageNoun))
            .to_owned();
        let dialog_title = if selected_count > 1 {
            locale.fmt_batch_print_title(selected_count, total_files)
        } else {
            format!("{preview_file_name} - {}", locale.t(TextKey::CommonPrint))
        };
        let primary_fg = match self.theme {
            ThemeMode::Dark => 0x131314,
            ThemeMode::Light => 0xffffff,
        };
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let preview_stage_bg = match self.theme {
            ThemeMode::Dark => 0x18191b,
            ThemeMode::Light => 0xf0f2f5,
        };

        let layout = print::compute_preview_layout(
            preview_img.width,
            preview_img.height,
            settings,
            430.0,
            340.0,
        );
        let content_w = (layout.sheet_w - layout.margin_px * 2.0).max(1.0);
        let content_h = (layout.sheet_h - layout.margin_px * 2.0).max(1.0);
        let (mm_w, mm_h) = settings.sheet_mm_for_image(preview_img.width, preview_img.height);
        let resolved_orient = settings
            .orientation
            .resolve_for_image(preview_img.width, preview_img.height);
        let orient_desc = if settings.orientation == print::PrintOrientation::Auto {
            format!(
                "{}·{}",
                locale.t(TextKey::CommonAuto),
                resolved_orient.label(locale)
            )
        } else {
            resolved_orient.label(locale).to_owned()
        };
        let copies_label = locale.fmt_copies(settings.copies);
        let preview_caption = format!(
            "{} · {:.0} × {:.0} mm · {} · {} · {copies_label}",
            settings.paper.label(),
            mm_w,
            mm_h,
            orient_desc,
            settings.fit.label(locale),
        );

        let selected_printer_label = settings.printer.clone().unwrap_or_else(|| {
            if self.printers_loading {
                locale.t(TextKey::PrintDetectingPrinters).to_owned()
            } else {
                locale.t(TextKey::PrintSystemDefaultPrinter).to_owned()
            }
        });

        let mut printer_section = div().flex().flex_col().gap_1().child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(locale.t(TextKey::PrintPrinter)),
        );

        if self.available_printers.is_empty() {
            printer_section = printer_section.child(
                div()
                    .h(px(34.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_lg()
                    .bg(rgb(palette.canvas_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .child(selected_printer_label),
            );
        } else {
            let mut list = div().flex().flex_col().gap_1();
            for (idx, name) in self.available_printers.iter().enumerate() {
                let is_selected = settings.printer.as_deref() == Some(name.as_str());
                let name_owned = name.clone();
                let border = if is_selected {
                    palette.accent
                } else {
                    palette.border_color
                };
                let bg = if is_selected {
                    palette.active_bg
                } else {
                    palette.canvas_bg
                };
                list = list.child(
                    div()
                        .id(("printer-item", idx))
                        .min_h(px(32.0))
                        .py_0p5()
                        .px_3()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .rounded_lg()
                        .bg(rgb(bg))
                        .border_1()
                        .border_color(rgb(border))
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(palette.hover_bg)))
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.print_settings.printer = Some(name_owned.clone());
                            cx.notify();
                        }))
                        .child(div().truncate().child(name.clone()))
                        .child(if is_selected {
                            div()
                                .text_color(rgb(palette.accent))
                                .flex_shrink_0()
                                .child("✓")
                        } else {
                            div()
                        }),
                );
            }
            printer_section = printer_section.child(list);
        }

        let mut orient_row = div().flex().gap_2();
        for orient in print::PrintOrientation::ALL {
            let active = settings.orientation == orient;
            orient_row = orient_row.child(print_segment_btn(
                match orient {
                    print::PrintOrientation::Auto => "print-orient-auto",
                    print::PrintOrientation::Portrait => "print-orient-portrait",
                    print::PrintOrientation::Landscape => "print-orient-landscape",
                },
                orient.label(locale),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.print_settings.orientation = orient;
                    cx.notify();
                }),
            ));
        }
        let orient_group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintOrientation)),
            )
            .child(orient_row);

        let mut paper_row = div().flex().gap_2();
        for paper in print::PaperSize::ALL {
            let active = settings.paper == paper;
            paper_row = paper_row.child(print_segment_btn(
                match paper {
                    print::PaperSize::A4 => "print-paper-a4",
                    print::PaperSize::A3 => "print-paper-a3",
                    print::PaperSize::Letter => "print-paper-letter",
                },
                paper.label(),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.print_settings.paper = paper;
                    cx.notify();
                }),
            ));
        }
        let paper_group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintPaperSize)),
            )
            .child(paper_row);

        let fit_group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintScaling)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(print_segment_btn(
                        "print-fit-contain",
                        print::PrintFit::Contain.label(locale),
                        settings.fit == print::PrintFit::Contain,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.print_settings.fit = print::PrintFit::Contain;
                            cx.notify();
                        }),
                    ))
                    .child(print_segment_btn(
                        "print-fit-cover",
                        print::PrintFit::Cover.label(locale),
                        settings.fit == print::PrintFit::Cover,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.print_settings.fit = print::PrintFit::Cover;
                            cx.notify();
                        }),
                    )),
            );

        let mut margin_row = div().flex().gap_2();
        for margin in print::PrintMargin::ALL {
            let active = settings.margin == margin;
            margin_row = margin_row.child(print_segment_btn(
                match margin {
                    print::PrintMargin::Normal => "print-margin-normal",
                    print::PrintMargin::Narrow => "print-margin-narrow",
                    print::PrintMargin::None => "print-margin-none",
                },
                margin.label(locale),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.print_settings.margin = margin;
                    cx.notify();
                }),
            ));
        }
        let margin_group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintMargins)),
            )
            .child(margin_row);

        let copies_group = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintCopies)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("print-copies-dec")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .bg(rgb(palette.canvas_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.print_settings.copies =
                                    this.print_settings.copies.saturating_sub(1).max(1);
                                cx.notify();
                            }))
                            .child("−"),
                    )
                    .child(
                        div()
                            .w(px(32.0))
                            .flex()
                            .justify_center()
                            .text_xs()
                            .text_color(rgb(palette.text_primary))
                            .child(settings.copies.to_string()),
                    )
                    .child(
                        div()
                            .id("print-copies-inc")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .bg(rgb(palette.canvas_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.print_settings.copies =
                                    this.print_settings.copies.saturating_add(1).min(99);
                                cx.notify();
                            }))
                            .child("+"),
                    ),
            );

        let mut left_panel = div()
            .id("print-left-panel")
            .w(px(288.0))
            .flex_shrink_0()
            .min_h_0()
            .overflow_y_scroll()
            .pr_4()
            .flex()
            .flex_col()
            .gap_2p5()
            .border_r_1()
            .border_color(rgb(palette.border_color))
            .child(printer_section);

        if total_files >= 2 {
            let range_row = div()
                .flex()
                .gap_2()
                .child(print_segment_btn(
                    "print-range-current",
                    locale.t(TextKey::CommonCurrent),
                    is_only_current,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.print_show_picker = false;
                        this.print_selected.clear();
                        this.print_selected.insert(this.current_index);
                        this.print_preview_cursor = 0;
                        this.refresh_print_preview_image(cx);
                        cx.notify();
                    }),
                ))
                .child(print_segment_btn(
                    "print-range-all",
                    locale.t(TextKey::CommonAll),
                    is_all_selected,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.print_show_picker = false;
                        this.print_selected = (0..this.files.len()).collect();
                        this.print_preview_cursor = this.current_index;
                        this.refresh_print_preview_image(cx);
                        cx.notify();
                    }),
                ))
                .child(print_segment_btn(
                    "print-range-custom",
                    locale.t(TextKey::CommonCustom),
                    self.print_show_picker,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.print_show_picker = !this.print_show_picker;
                        if this.print_show_picker {
                            this.print_picker_page = this.current_index / PICKER_PAGE_SIZE;
                        }
                        cx.notify();
                    }),
                ));

            let range_section = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(locale.t(TextKey::PrintPages))
                        .child(locale.fmt_selected_count(selected_count, total_files)),
                )
                .child(range_row);

            left_panel = left_panel.child(range_section);
        }

        let mut color_row = div().flex().gap_2();
        for mode in print::PrintColorMode::ALL {
            let active = settings.color_mode == mode;
            color_row = color_row.child(print_segment_btn(
                match mode {
                    print::PrintColorMode::Auto => "print-color-auto",
                    print::PrintColorMode::Color => "print-color-color",
                    print::PrintColorMode::Grayscale => "print-color-gray",
                },
                mode.label(locale),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.print_settings.color_mode = mode;
                    cx.notify();
                }),
            ));
        }
        let color_group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintColor)),
            )
            .child(color_row);

        let mut duplex_row = div().flex().gap_2();
        for duplex in print::PrintDuplex::ALL {
            let active = settings.duplex == duplex;
            duplex_row = duplex_row.child(print_segment_btn(
                match duplex {
                    print::PrintDuplex::Simplex => "print-duplex-simplex",
                    print::PrintDuplex::LongEdge => "print-duplex-long",
                    print::PrintDuplex::ShortEdge => "print-duplex-short",
                },
                duplex.label(locale),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.print_settings.duplex = duplex;
                    cx.notify();
                }),
            ));
        }
        let duplex_group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(locale.t(TextKey::PrintDuplex)),
            )
            .child(duplex_row);

        left_panel = left_panel
            .child(orient_group)
            .child(paper_group)
            .child(fit_group)
            .child(margin_group)
            .child(color_group)
            .child(duplex_group)
            .child(copies_group);

        let sheet_preview = div()
            .w(px(layout.sheet_w))
            .h(px(layout.sheet_h))
            .relative()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0xd0d4da))
            .child(
                div()
                    .absolute()
                    .left(px(layout.margin_px))
                    .top(px(layout.margin_px))
                    .w(px(content_w))
                    .h(px(content_h))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(if settings.margin == print::PrintMargin::None {
                        0xffffff
                    } else {
                        0xe5e7eb
                    }))
                    .child(
                        div()
                            .absolute()
                            .left(px(layout.draw_x))
                            .top(px(layout.draw_y))
                            .w(px(layout.draw_w))
                            .h(px(layout.draw_h))
                            .child(img(Arc::clone(&preview_img.render_image)).size_full()),
                    ),
            );

        let right_panel = if self.print_show_picker && total_files >= 2 {
            let picker_header = div()
                .flex_shrink_0()
                .px_4()
                .py_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .border_b_1()
                .border_color(rgb(palette.border_color))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette.text_primary))
                                .truncate()
                                .child(locale.t(TextKey::PrintSelectImages)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.text_muted))
                                .flex_shrink_0()
                                .child(format!("{selected_count} / {total_files}")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("print-picker-select-all")
                                .min_h(px(26.0))
                                .py_0p5()
                                .px_2p5()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(rgb(palette.surface_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .text_xs()
                                .text_color(rgb(palette.text_primary))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.print_selected = (0..this.files.len()).collect();
                                    this.refresh_print_preview_image(cx);
                                    cx.notify();
                                }))
                                .child(locale.t(TextKey::CommonSelectAll)),
                        )
                        .child(
                            div()
                                .id("print-picker-clear")
                                .min_h(px(26.0))
                                .py_0p5()
                                .px_2p5()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(rgb(palette.surface_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .text_xs()
                                .text_color(rgb(palette.text_primary))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.print_selected.clear();
                                    this.refresh_print_preview_image(cx);
                                    cx.notify();
                                }))
                                .child(locale.t(TextKey::CommonClear)),
                        )
                        .child(
                            div()
                                .id("print-picker-done")
                                .min_h(px(26.0))
                                .py_0p5()
                                .px_3()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(rgb(palette.accent))
                                .cursor_pointer()
                                .hover(move |s| s.opacity(0.9))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(primary_fg))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.print_show_picker = false;
                                    this.refresh_print_preview_image(cx);
                                    cx.notify();
                                }))
                                .child(locale.t(TextKey::CommonDone)),
                        ),
                );

            let (page, total_pages, page_start, page_end) =
                picker_page_range(total_files, self.print_picker_page, PICKER_PAGE_SIZE);

            let mut picker_list = div()
                .id("print-file-picker")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_3()
                .flex()
                .flex_col()
                .gap_1();

            for idx in page_start..page_end {
                let path = &self.files[idx];
                let checked = self.print_selected.contains(&idx);
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_else(|| locale.t(TextKey::CommonUntitled))
                    .to_owned();
                let checkbox = div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(rgb(if checked {
                        palette.accent
                    } else {
                        palette.border_color
                    }))
                    .bg(rgb(if checked {
                        palette.accent
                    } else {
                        palette.surface_bg
                    }))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(primary_fg))
                    .child(if checked { "✓" } else { "" });

                picker_list = picker_list.child(
                    div()
                        .id(("print-pick-item", idx))
                        .min_h(px(34.0))
                        .px_2p5()
                        .py_1p5()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(if checked {
                            palette.accent
                        } else {
                            palette.border_color
                        }))
                        .cursor_pointer()
                        .bg(rgb(if checked {
                            palette.active_bg
                        } else {
                            palette.surface_bg
                        }))
                        .hover(move |s| s.bg(rgb(palette.hover_bg)))
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.print_selected.contains(&idx) {
                                this.print_selected.remove(&idx);
                            } else {
                                this.print_selected.insert(idx);
                            }
                            this.refresh_print_preview_image(cx);
                            cx.notify();
                        }))
                        .child(checkbox)
                        .child(
                            div()
                                .w(px(28.0))
                                .flex_shrink_0()
                                .text_color(rgb(palette.text_muted))
                                .child(format!("{:02}", idx + 1)),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(name)),
                );
            }

            let mut picker_panel = div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .rounded_xl()
                .bg(rgb(preview_stage_bg))
                .border_1()
                .border_color(rgb(palette.border_color))
                .child(picker_header)
                .child(picker_list);

            if total_pages > 1 {
                let has_prev = page > 0;
                let has_next = page + 1 < total_pages;
                picker_panel = picker_panel.child(
                    div()
                        .flex_shrink_0()
                        .px_4()
                        .py_2()
                        .border_t_1()
                        .border_color(rgb(palette.border_color))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(format!(
                            "{}–{} / {} ({}/{})",
                            page_start + 1,
                            page_end,
                            total_files,
                            page + 1,
                            total_pages
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id("print-picker-prev-page")
                                        .min_h(px(24.0))
                                        .px_2p5()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(rgb(palette.surface_bg))
                                        .border_1()
                                        .border_color(rgb(palette.border_color))
                                        .flex()
                                        .items_center()
                                        .when(has_prev, |d| {
                                            d.cursor_pointer()
                                                .text_color(rgb(palette.text_primary))
                                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.print_picker_page =
                                                        this.print_picker_page.saturating_sub(1);
                                                    cx.notify();
                                                }))
                                        })
                                        .when(!has_prev, |d| d.opacity(0.45))
                                        .child(locale.t(TextKey::CommonPrevPage)),
                                )
                                .child(
                                    div()
                                        .id("print-picker-next-page")
                                        .min_h(px(24.0))
                                        .px_2p5()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(rgb(palette.surface_bg))
                                        .border_1()
                                        .border_color(rgb(palette.border_color))
                                        .flex()
                                        .items_center()
                                        .when(has_next, |d| {
                                            d.cursor_pointer()
                                                .text_color(rgb(palette.text_primary))
                                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.print_picker_page =
                                                        (this.print_picker_page + 1)
                                                            .min(total_pages - 1);
                                                    cx.notify();
                                                }))
                                        })
                                        .when(!has_next, |d| d.opacity(0.45))
                                        .child(locale.t(TextKey::CommonNextPage)),
                                ),
                        ),
                );
            }

            picker_panel
        } else {
            let mut preview_panel = div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .rounded_xl()
                .bg(rgb(preview_stage_bg))
                .border_1()
                .border_color(rgb(palette.border_color))
                .child(sheet_preview)
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(preview_caption),
                );

            if selected_count > 1 {
                let page_no = self.print_preview_cursor.min(selected_count - 1) + 1;
                preview_panel = preview_panel.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .child(
                            div()
                                .id("print-prev-page")
                                .w(px(26.0))
                                .h(px(26.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(rgb(palette.surface_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step_print_preview(-1, cx);
                                }))
                                .child("‹"),
                        )
                        .child(
                            div()
                                .max_w(px(260.0))
                                .truncate()
                                .text_color(rgb(palette.text_muted))
                                .child(format!(
                                    "{page_no} / {selected_count} · {preview_file_name}"
                                )),
                        )
                        .child(
                            div()
                                .id("print-next-page")
                                .w(px(26.0))
                                .h(px(26.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .bg(rgb(palette.surface_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step_print_preview(1, cx);
                                }))
                                .child("›"),
                        ),
                );
            }
            preview_panel
        };

        let submit_label = if self.print_submitting {
            locale.t(TextKey::PrintPrinting).to_owned()
        } else if selected_count > 1 {
            locale.fmt_print_pages(selected_count)
        } else {
            locale.t(TextKey::CommonPrint).to_owned()
        };

        let dialog = div()
            .id("print-dialog-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w_full()
            .max_w(px(860.0))
            .h_full()
            .max_h(px(680.0))
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .rounded_2xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .text_color(rgb(palette.text_primary))
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(dialog_title),
                    )
                    .child(
                        div()
                            .id("print-dialog-close")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| this.close_print_dialog(cx)))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.0))
                                    .flex_shrink_0()
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .flex()
                    .gap_4()
                    .child(left_panel)
                    .child(right_panel),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("print-submit-btn")
                                    .h(px(34.0))
                                    .px_6()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_lg()
                                    .bg(rgb(palette.accent))
                                    .cursor_pointer()
                                    .hover(move |s| s.opacity(0.9))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(primary_fg))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.submit_print_job(w, cx);
                                    }))
                                    .child(submit_label),
                            )
                            .child(
                                div()
                                    .id("print-cancel-btn")
                                    .h(px(34.0))
                                    .px_6()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_lg()
                                    .bg(rgb(palette.canvas_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_print_dialog(cx);
                                    }))
                                    .child(locale.t(TextKey::CommonCancel)),
                            ),
                    ),
            );

        div()
            .id("print-dialog-backdrop")
            .absolute()
            .inset_0()
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .bg(overlay_bg)
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_print_dialog(cx);
                }),
            )
            .child(dialog)
    }
}
