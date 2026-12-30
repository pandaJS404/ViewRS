//! 单张与多图批量打印预览弹窗与打印任务调度。

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, img, px, rgb, svg,
};

use super::ViewRsApp;
use super::theme::{ThemeMode, ThemePalette};
use super::widgets::print_segment_btn;
use crate::decoder::DecodedImage;
use crate::i18n::Locale;
use crate::print;

impl ViewRsApp {
    pub(super) fn print_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.current_image.as_ref() else {
            self.show_toast(print::PrintError::NoImage.to_string(), true, cx);
            return;
        };

        let existing_default = self.available_printers.first().cloned();
        self.print_settings = print::PrintSettings::with_default_printer(
            self.print_settings.printer.clone().or(existing_default),
        );
        self.print_selected.clear();
        self.print_selected.insert(self.current_index);
        self.print_preview_cursor = 0;
        self.print_preview_image = Some(Arc::clone(image));
        self.print_show_picker = false;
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

    fn submit_print_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.print_submitting {
            return;
        }
        let indices = self.selected_print_indices();
        if indices.is_empty() {
            let locale = self.locale();
            self.show_toast(
                locale.pick(
                    "请至少选择 1 张图片",
                    "請至少選擇 1 張圖片",
                    "Select at least 1 image",
                    "画像を1枚以上選択してください",
                ),
                true,
                cx,
            );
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
            .unwrap_or_else(|| locale.pick("图片", "圖片", "image", "画像"))
            .to_owned();
        let dialog_title = if selected_count > 1 {
            match locale {
                Locale::ZhCn => format!("批量打印（已选 {selected_count} / {total_files} 张）"),
                Locale::ZhTw => format!("批次列印（已選 {selected_count} / {total_files} 張）"),
                Locale::EnUs => format!("Batch Print ({selected_count} / {total_files} selected)"),
                Locale::JaJp => format!("一括印刷（{selected_count} / {total_files} 枚選択中）"),
            }
        } else {
            format!(
                "{preview_file_name} - {}",
                locale.pick("打印", "列印", "Print", "印刷")
            )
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
                locale.pick("自动", "自動", "Auto", "自動"),
                resolved_orient.label(locale)
            )
        } else {
            resolved_orient.label(locale).to_owned()
        };
        let copies_label = match locale {
            Locale::ZhCn | Locale::ZhTw => format!("{} 份", settings.copies),
            Locale::EnUs => {
                if settings.copies == 1 {
                    "1 copy".to_owned()
                } else {
                    format!("{} copies", settings.copies)
                }
            }
            Locale::JaJp => format!("{} 部", settings.copies),
        };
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
                locale
                    .pick(
                        "正在读取打印机…",
                        "正在讀取印表機…",
                        "Detecting printers…",
                        "プリンターを読み込み中…",
                    )
                    .to_owned()
            } else {
                locale
                    .pick(
                        "系统默认打印机",
                        "系統預設印表機",
                        "System Default Printer",
                        "システムの既定プリンター",
                    )
                    .to_owned()
            }
        });

        let mut printer_section = div().flex().flex_col().gap_1().child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(locale.pick("打印机", "印表機", "Printer", "プリンター")),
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
                        .h(px(32.0))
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
                    .child(locale.pick("方向", "方向", "Orientation", "向き")),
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
                    .child(locale.pick("纸张大小", "紙張大小", "Paper Size", "用紙サイズ")),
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
                    .child(locale.pick("缩放方式", "縮放方式", "Scaling", "スケーリング")),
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
                    .child(locale.pick("页边距", "邊界", "Margins", "余白")),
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
                    .child(locale.pick("份数", "份數", "Copies", "部数")),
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
            .w(px(288.0))
            .flex_shrink_0()
            .pr_4()
            .flex()
            .flex_col()
            .gap_3()
            .border_r_1()
            .border_color(rgb(palette.border_color))
            .child(printer_section);

        if total_files >= 2 {
            let range_row = div()
                .flex()
                .gap_2()
                .child(print_segment_btn(
                    "print-range-current",
                    locale.pick("当前", "目前", "Current", "現在"),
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
                    locale.pick("全部", "全部", "All", "すべて"),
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
                    locale.pick("自选", "自選", "Custom", "選択"),
                    self.print_show_picker,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.print_show_picker = !this.print_show_picker;
                        cx.notify();
                    }),
                ));

            let mut range_section = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(locale.pick("打印范围", "列印範圍", "Pages", "印刷範囲"))
                        .child(match locale {
                            Locale::ZhCn => format!("已选 {selected_count} / {total_files}"),
                            Locale::ZhTw => format!("已選 {selected_count} / {total_files}"),
                            Locale::EnUs => format!("Selected {selected_count} / {total_files}"),
                            Locale::JaJp => format!("{selected_count} / {total_files} 選択中"),
                        }),
                )
                .child(range_row);

            if self.print_show_picker {
                let mut picker = div()
                    .id("print-file-picker")
                    .max_h(px(110.0))
                    .overflow_y_scroll()
                    .p_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .rounded_lg()
                    .bg(rgb(palette.canvas_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color));
                for (idx, path) in self.files.iter().enumerate() {
                    let checked = self.print_selected.contains(&idx);
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or_else(|| locale.pick("未命名", "未命名", "Untitled", "無題"))
                        .to_owned();
                    picker = picker.child(
                        div()
                            .id(("print-pick-item", idx))
                            .h(px(26.0))
                            .px_2()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if checked {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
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
                            .child(div().truncate().child(name))
                            .child(if checked {
                                div()
                                    .text_color(rgb(palette.accent))
                                    .flex_shrink_0()
                                    .child("✓")
                            } else {
                                div()
                            }),
                    );
                }
                range_section = range_section.child(picker);
            }

            left_panel = left_panel.child(range_section);
        }

        left_panel = left_panel
            .child(orient_group)
            .child(paper_group)
            .child(fit_group)
            .child(margin_group)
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

        let mut right_panel = div()
            .flex_1()
            .min_w_0()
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
            right_panel = right_panel.child(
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

        let submit_label = if self.print_submitting {
            locale
                .pick("正在打印…", "正在列印…", "Printing…", "印刷中…")
                .to_owned()
        } else if selected_count > 1 {
            match locale {
                Locale::ZhCn => format!("打印 ({selected_count} 页)"),
                Locale::ZhTw => format!("列印 ({selected_count} 頁)"),
                Locale::EnUs => format!("Print ({selected_count} pages)"),
                Locale::JaJp => format!("印刷 ({selected_count} ページ)"),
            }
        } else {
            locale.pick("打印", "列印", "Print", "印刷").to_owned()
        };

        let dialog = div()
            .id("print-dialog-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w(px(860.0))
            .max_w(px(940.0))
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
                    .min_h(px(470.0))
                    .flex()
                    .gap_4()
                    .child(left_panel)
                    .child(right_panel),
            )
            .child(
                div().flex().items_center().justify_end().child(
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
                                .child(locale.pick("取消", "取消", "Cancel", "キャンセル")),
                        ),
                ),
            );

        div()
            .id("print-dialog-backdrop")
            .absolute()
            .inset_0()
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
