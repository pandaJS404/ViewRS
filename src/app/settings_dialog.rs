//! 设置中心框架、文件关联管理、自动更新检查与更新日志弹窗。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, img, px, rgb, svg,
};

use super::ViewRsApp;
use super::theme::{SettingsTab, ThemeMode, ThemePalette};
use super::widgets::build_tooltip;
use crate::associations;
use crate::i18n::Locale;
use crate::metadata::open_map_url;
use crate::settings::{self, AppSettings, SortField};
use crate::updater;

impl ViewRsApp {
    /// 若开启了「自动检查更新」，在应用启动 1 分钟后且距上次检查已满 24 小时时静默检查一次。
    pub(super) fn schedule_auto_update_check(&self, cx: &mut Context<Self>) {
        if !self.settings.auto_check_updates || !updater::should_auto_check_now() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(60))
                .await;
            let should_check = this
                .update(cx, |app, _cx| {
                    app.settings.auto_check_updates
                        && app.available_update.is_none()
                        && !app.update_checking
                        && updater::should_auto_check_now()
                })
                .unwrap_or(false);
            if !should_check {
                return;
            }
            updater::record_auto_check_now();
            let result = cx
                .background_executor()
                .spawn(async move { updater::check_for_updates() })
                .await;
            if let Ok(Some(info)) = result {
                let _ = this.update(cx, |app, cx| {
                    if app.settings.auto_check_updates && app.available_update.is_none() {
                        app.available_update = Some(info);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn open_about_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_tab = SettingsTab::About;
        self.update_error = None;
        self.open_assoc_dialog(cx);
    }

    pub(super) fn check_updates_manual(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.update_checking {
            return;
        }
        if self.available_update.is_some() {
            self.open_about_settings(cx);
            return;
        }
        self.update_checking = true;
        self.update_error = None;
        updater::record_auto_check_now();
        let task = cx
            .background_executor()
            .spawn(async move { updater::check_for_updates() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.update_checking = false;
                match result {
                    Ok(Some(info)) => {
                        app.available_update = Some(info);
                        app.settings_tab = SettingsTab::About;
                        app.show_assoc_dialog = true;
                        app.clear_toast(cx);
                    }
                    Ok(None) => {
                        let msg = match app.locale() {
                            Locale::ZhCn => {
                                format!("当前已是最新版本（v{}）", updater::CURRENT_VERSION)
                            }
                            Locale::ZhTw => {
                                format!("目前已是最新版本（v{}）", updater::CURRENT_VERSION)
                            }
                            Locale::EnUs => format!("Up to date (v{})", updater::CURRENT_VERSION),
                            Locale::JaJp => {
                                format!("最新バージョンです（v{}）", updater::CURRENT_VERSION)
                            }
                        };
                        app.show_toast(msg, false, cx);
                    }
                    Err(err) => {
                        app.show_toast(err, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn open_update_release_page(&mut self, cx: &mut Context<Self>) {
        let url = self
            .available_update
            .as_ref()
            .map_or(updater::RELEASES_PAGE, |u| u.release_url.as_str());
        let locale = self.locale();
        match open_map_url(url) {
            Ok(()) => self.show_toast(
                locale.pick(
                    "已在浏览器打开下载页",
                    "已在瀏覽器開啟下載頁",
                    "Opened release page in browser",
                    "ブラウザでダウンロードページを開きました",
                ),
                false,
                cx,
            ),
            Err(err) => self.show_toast(err, true, cx),
        }
    }

    pub(super) fn start_update_download(&mut self, cx: &mut Context<Self>) {
        if self.update_downloading {
            return;
        }
        let Some(info) = self.available_update.clone() else {
            return;
        };
        if !info.can_auto_upgrade() {
            self.open_update_release_page(cx);
            return;
        }

        self.update_downloading = true;
        self.update_error = None;
        let progress = Arc::new(updater::DownloadProgress::default());
        self.update_progress = Some(Arc::clone(&progress));
        cx.notify();

        let progress_for_worker = Arc::clone(&progress);
        let task = cx
            .background_executor()
            .spawn(async move { updater::download_and_verify_update(&info, &progress_for_worker) });

        // 定时刷新下载进度条，下载结束后自动退出循环。
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let keep_polling = this.update(cx, |app, cx| {
                    if !app.update_downloading {
                        return false;
                    }
                    cx.notify();
                    true
                });
                if !matches!(keep_polling, Ok(true)) {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| match result {
                Ok(installer_path) => {
                    match updater::launch_windows_silent_installer(&installer_path) {
                        Ok(()) => {
                            cx.quit();
                        }
                        Err(err) => {
                            app.update_downloading = false;
                            app.update_progress = None;
                            app.update_error = Some(err);
                            cx.notify();
                        }
                    }
                }
                Err(err) => {
                    app.update_downloading = false;
                    app.update_progress = None;
                    app.update_error = Some(err);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn persist_settings(&mut self) {
        self.settings.dark_theme = self.theme == ThemeMode::Dark;
        self.settings.show_checkerboard = self.show_checkerboard;
        self.settings.show_filmstrip = self.show_filmstrip;
        settings::save_settings(&self.settings);
    }

    /// 记录当前窗口位置、尺寸与最大化状态到 `settings.ini`（无边框贴图与全屏下不覆盖常规窗口记忆）。
    pub(super) fn save_window_state(&mut self, window: &gpui::Window) {
        if self.frameless_fit_mode || window.is_fullscreen() {
            return;
        }
        let wb = window.window_bounds();
        let (bounds, maximized) = match wb {
            gpui::WindowBounds::Windowed(b) => (b, false),
            gpui::WindowBounds::Maximized(b) => (b, true),
            gpui::WindowBounds::Fullscreen(_) => return,
        };
        let w = f32::from(bounds.size.width).round().max(320.0) as u32;
        let h = f32::from(bounds.size.height).round().max(240.0) as u32;
        self.settings.saved_window_bounds = Some(settings::SavedWindowBounds {
            x: f32::from(bounds.origin.x).round() as i32,
            y: f32::from(bounds.origin.y).round() as i32,
            w,
            h,
            maximized,
        });
        self.persist_settings();
    }

    pub(super) fn reset_settings_to_default(&mut self, cx: &mut Context<Self>) {
        self.settings = AppSettings::default();
        self.theme = ThemeMode::Dark;
        self.show_checkerboard = self.settings.show_checkerboard;
        self.show_filmstrip = self.settings.show_filmstrip;
        settings::save_settings(&self.settings);
        let locale = self.locale();
        self.show_toast(
            locale.pick(
                "已恢复默认设置",
                "已恢復預設設定",
                "Settings reset to defaults",
                "デフォルト設定に戻しました",
            ),
            false,
            cx,
        );
        cx.notify();
    }

    fn ensure_assoc_cache_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.assoc_items.is_empty()
            && self
                .assoc_last_refreshed
                .is_some_and(|t| t.elapsed() < associations::ASSOC_CACHE_TTL)
        {
            return;
        }
        if let Some(cached) = associations::load_cached_associations(associations::ASSOC_CACHE_TTL)
        {
            self.assoc_selected = cached
                .iter()
                .filter(|item| item.registered || item.is_default)
                .map(|item| item.ext.to_owned())
                .collect();
            self.assoc_items = cached;
            self.assoc_last_refreshed = Some(Instant::now());
            return;
        }
        self.refresh_associations(cx);
    }

    pub(super) fn open_assoc_dialog(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        self.show_print_dialog = false;
        self.show_export_dialog = false;
        self.show_editor_dialog = false;
        self.show_assoc_dialog = true;
        if self.settings_tab == SettingsTab::Associations {
            self.ensure_assoc_cache_loaded(cx);
        }
        cx.notify();
    }

    pub(super) fn close_assoc_dialog(&mut self, cx: &mut Context<Self>) {
        self.show_assoc_dialog = false;
        self.show_sort_dropdown = false;
        cx.notify();
    }

    /// 切换目录排序字段或升降序，并立即对当前已加载图片列表原地重排。
    pub(super) fn apply_sort_setting(
        &mut self,
        field: SortField,
        ascending: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.sort_field == field && self.settings.sort_ascending == ascending {
            return;
        }
        self.settings.sort_field = field;
        self.settings.sort_ascending = ascending;
        if self.files.len() >= 2 {
            let current_path = self.files.get(self.current_index).cloned();
            crate::scanner::sort_paths(&mut self.files, field, ascending);
            if let Some(target) = current_path
                && let Some(new_idx) = self.files.iter().position(|p| p == &target)
            {
                self.current_index = new_idx;
                self.filmstrip_anim_pos = new_idx as f32;
                self.filmstrip_anim_vel = 0.0;
                self.filmstrip_anim_last_tick = None;
            }
            self.trigger_directional_preload();
            if self.show_filmstrip {
                self.thumb_loader.schedule(&self.files, self.current_index);
                self.start_thumb_watcher(window, cx);
            }
        }
        self.persist_settings();
        cx.notify();
    }

    fn render_sort_dropdown_popover(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let locale = self.locale();
        let current_field = self.settings.sort_field;
        let is_dark = self.theme == ThemeMode::Dark;
        let menu_bg = if is_dark { 0x1e2024 } else { 0xffffff };
        let selected_bg = if is_dark { 0x2c3444 } else { 0xeef3fb };

        let compact = self.viewport_size.0 > 0.0 && self.viewport_size.0 < 760.0;
        let popover_right = if compact { 99.0 } else { 107.0 };

        let mut list = div()
            .id("sort-dropdown-popover")
            .absolute()
            .top(px(226.0))
            .right(px(popover_right))
            .w(px(120.0))
            .p_1()
            .rounded_lg()
            .bg(rgb(menu_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

        const FIELDS: [SortField; 5] = [
            SortField::Name,
            SortField::Modified,
            SortField::Created,
            SortField::Size,
            SortField::Extension,
        ];
        for (idx, field) in FIELDS.into_iter().enumerate() {
            let selected = current_field == field;
            let mut item = div()
                .id(("sort-popover-item", idx))
                .w_full()
                .h(px(30.0))
                .px_2p5()
                .rounded_md()
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .bg(rgb(if selected { selected_bg } else { menu_bg }))
                .hover(move |s| {
                    s.bg(rgb(if selected {
                        selected_bg
                    } else {
                        palette.hover_bg
                    }))
                })
                .text_xs()
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(rgb(if selected {
                    palette.accent
                } else {
                    palette.text_primary
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply_sort_setting(field, this.settings.sort_ascending, window, cx);
                    this.show_sort_dropdown = false;
                    cx.notify();
                }))
                .child(field.label(locale));
            if selected {
                item = item.child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(palette.accent))
                        .child("✓"),
                );
            }
            list = list.child(item);
        }

        div()
            .id("sort-dropdown-overlay")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.show_sort_dropdown = false;
                    cx.notify();
                }),
            )
            .child(list)
    }

    pub(super) fn refresh_associations(&mut self, cx: &mut Context<Self>) {
        if self.assoc_loading {
            return;
        }
        self.assoc_loading = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let assoc = associations::inspect_associations();
                    #[cfg(target_os = "windows")]
                    let thumb_exts = associations::inspect_thumbnail_provider_extensions();
                    #[cfg(target_os = "windows")]
                    {
                        (assoc, thumb_exts)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        assoc
                    }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.assoc_loading = false;
                #[cfg(target_os = "windows")]
                let (result, thumb_exts) = result;
                #[cfg(target_os = "windows")]
                {
                    app.thumb_enabled_exts = thumb_exts;
                }
                match result {
                    Ok(items) => {
                        associations::save_cached_associations(&items);
                        app.assoc_selected = items
                            .iter()
                            .filter(|item| item.registered || item.is_default)
                            .map(|item| item.ext.to_owned())
                            .collect();
                        app.assoc_items = items;
                        app.assoc_last_refreshed = Some(Instant::now());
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

    #[cfg(target_os = "windows")]
    pub(super) fn apply_thumbnail_extensions(
        &mut self,
        next: std::collections::BTreeSet<String>,
        cx: &mut Context<Self>,
    ) {
        if self.thumb_applying {
            return;
        }
        let loc = self.locale();
        if !next.is_empty() && associations::thumbnail_provider_dll_path().is_none() {
            self.show_toast(
                loc.pick(
                    "未找到 viewrs_thumb.dll",
                    "找不到 viewrs_thumb.dll",
                    "viewrs_thumb.dll not found",
                    "viewrs_thumb.dll が見つかりません",
                ),
                true,
                cx,
            );
            return;
        }
        let prev = self.thumb_enabled_exts.clone();
        self.thumb_enabled_exts = next.clone();
        self.thumb_applying = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { associations::apply_thumbnail_provider_extensions(&next) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.thumb_applying = false;
                match outcome {
                    Ok(()) => {
                        let loc = app.locale();
                        let msg = if app.thumb_enabled_exts.is_empty() {
                            loc.pick(
                                "已关闭资源管理器缩略图",
                                "已關閉檔案總管縮圖",
                                "Explorer thumbnails disabled",
                                "エクスプローラーのサムネイルを無効化しました",
                            )
                        } else {
                            loc.pick(
                                "缩略图设置已更新",
                                "縮圖設定已更新",
                                "Thumbnail settings updated",
                                "サムネイル設定を更新しました",
                            )
                        };
                        app.show_toast(msg, false, cx);
                    }
                    Err(err) => {
                        app.thumb_enabled_exts = prev;
                        app.show_toast(err, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply_associations(&mut self, cx: &mut Context<Self>) {
        if self.assoc_applying || self.assoc_loading {
            return;
        }
        self.assoc_applying = true;
        let selected = self.assoc_selected.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let report = associations::apply_associations(&selected)?;
                    let refreshed = associations::inspect_associations().ok();
                    Ok::<_, String>((report, refreshed))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.assoc_applying = false;
                match outcome {
                    Ok((report, refreshed)) => {
                        if let Some(items) = refreshed {
                            associations::save_cached_associations(&items);
                            app.assoc_selected = items
                                .iter()
                                .filter(|item| item.registered || item.is_default)
                                .map(|item| item.ext.to_owned())
                                .collect();
                            app.assoc_items = items;
                            app.assoc_last_refreshed = Some(Instant::now());
                        }
                        let locale = app.locale();
                        let msg = if report.registered_count == 0 {
                            match locale {
                                Locale::ZhCn => {
                                    format!("已取消 {} 项格式关联", report.unregistered_count)
                                }
                                Locale::ZhTw => {
                                    format!("已取消 {} 項格式關聯", report.unregistered_count)
                                }
                                Locale::EnUs => {
                                    format!(
                                        "Removed {} file associations",
                                        report.unregistered_count
                                    )
                                }
                                Locale::JaJp => {
                                    format!(
                                        "{} 件の関連付けを解除しました",
                                        report.unregistered_count
                                    )
                                }
                            }
                        } else if report.needs_os_confirm_count > 0 {
                            match locale {
                                Locale::ZhCn => format!(
                                    "已生效 {} 项，另有 {} 项需在系统设置中确认",
                                    report.immediate_default_count, report.needs_os_confirm_count
                                ),
                                Locale::ZhTw => format!(
                                    "已生效 {} 項，另有 {} 項需在系統設定中確認",
                                    report.immediate_default_count, report.needs_os_confirm_count
                                ),
                                Locale::EnUs => format!(
                                    "Applied {}, {} more need confirmation in System Settings",
                                    report.immediate_default_count, report.needs_os_confirm_count
                                ),
                                Locale::JaJp => format!(
                                    "{} 件を適用しました。残り {} 件はシステム設定で確認してください",
                                    report.immediate_default_count, report.needs_os_confirm_count
                                ),
                            }
                        } else {
                            match locale {
                                Locale::ZhCn => {
                                    format!("已将 {} 项设为默认打开", report.immediate_default_count)
                                }
                                Locale::ZhTw => {
                                    format!("已將 {} 項設為預設開啟", report.immediate_default_count)
                                }
                                Locale::EnUs => {
                                    format!(
                                        "Set as default for {} formats",
                                        report.immediate_default_count
                                    )
                                }
                                Locale::JaJp => {
                                    format!(
                                        "{} 件を既定のアプリに設定しました",
                                        report.immediate_default_count
                                    )
                                }
                            }
                        };
                        app.show_toast(msg, false, cx);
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

    pub(super) fn open_system_default_apps(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = associations::open_system_default_apps() {
            self.show_toast(err, true, cx);
        }
    }

    pub(super) fn render_assoc_dialog(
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
        let theme_icon = match self.theme {
            ThemeMode::Dark => "icons/moon.svg",
            ThemeMode::Light => "icons/sun.svg",
        };
        let is_dark = self.theme == ThemeMode::Dark;
        let theme = self.theme;
        let active_tab = self.settings_tab;
        let has_update = self.available_update.is_some();
        let compact = self.viewport_size.0 > 0.0 && self.viewport_size.0 < 760.0;

        let tab_label = |tab: SettingsTab| match tab {
            SettingsTab::Appearance => {
                locale.pick("外观与显示", "外觀與顯示", "Appearance", "外観と表示")
            }
            SettingsTab::Browsing => {
                locale.pick("浏览与播放", "瀏覽與播放", "Browsing", "閲覧と再生")
            }
            SettingsTab::Associations => {
                locale.pick("默认应用", "預設應用程式", "Default Apps", "既定のアプリ")
            }
            SettingsTab::Shortcuts => {
                locale.pick("快捷键", "快速鍵", "Shortcuts", "ショートカット")
            }
            SettingsTab::About => {
                locale.pick("关于与更新", "關於與更新", "About", "バージョン情報")
            }
        };

        let nav_item = |id: &'static str,
                        tab: SettingsTab,
                        icon: &'static str,
                        label: &'static str,
                        show_dot: bool| {
            let selected = active_tab == tab;
            let mut row = div()
                .id(id)
                .h(px(36.0))
                .rounded_lg()
                .cursor_pointer()
                .bg(rgb(if selected {
                    palette.active_bg
                } else {
                    palette.surface_bg
                }))
                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                .flex()
                .items_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_tab = tab;
                    this.show_sort_dropdown = false;
                    if tab == SettingsTab::Associations {
                        this.ensure_assoc_cache_loaded(cx);
                    }
                    cx.notify();
                }));

            if compact {
                row = row
                    .relative()
                    .justify_center()
                    .tooltip(build_tooltip(label, theme))
                    .child(svg().path(icon).size(px(16.0)).text_color(rgb(if selected {
                        palette.accent
                    } else {
                        palette.text_muted
                    })));
                if show_dot {
                    row = row.child(
                        div()
                            .absolute()
                            .top(px(7.0))
                            .right(px(8.0))
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(rgb(palette.accent)),
                    );
                }
            } else {
                row = row.px_3().justify_between().child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(svg().path(icon).size(px(15.0)).text_color(rgb(if selected {
                            palette.accent
                        } else {
                            palette.text_muted
                        })))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(if selected {
                                    palette.accent
                                } else {
                                    palette.text_primary
                                }))
                                .child(label),
                        ),
                );
                if show_dot {
                    row = row.child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(rgb(palette.accent)),
                    );
                }
            }
            row
        };

        let mut sidebar_header = div().h(px(52.0)).flex().items_center();
        sidebar_header = if compact {
            sidebar_header
                .justify_center()
                .child(img("app-icon.png").w(px(20.0)).h(px(20.0)).flex_shrink_0())
        } else {
            sidebar_header
                .px_4()
                .gap_2p5()
                .child(img("app-icon.png").w(px(18.0)).h(px(18.0)).flex_shrink_0())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette.text_primary))
                        .child(locale.pick("设置", "設定", "Settings", "設定")),
                )
        };

        let mut sidebar = div()
            .w(px(if compact { 56.0 } else { 184.0 }))
            .flex_shrink_0()
            .h_full()
            .rounded_tl(px(11.0))
            .rounded_bl(px(11.0))
            .bg(rgb(palette.surface_bg))
            .border_r_1()
            .border_color(rgb(palette.border_color))
            .flex()
            .flex_col()
            .child(sidebar_header)
            .child(
                div()
                    .px(px(if compact { 8.0 } else { 10.0 }))
                    .py_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(nav_item(
                        "settings-tab-appearance",
                        SettingsTab::Appearance,
                        theme_icon,
                        tab_label(SettingsTab::Appearance),
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-browsing",
                        SettingsTab::Browsing,
                        "icons/play.svg",
                        tab_label(SettingsTab::Browsing),
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-assoc",
                        SettingsTab::Associations,
                        "icons/file-image.svg",
                        tab_label(SettingsTab::Associations),
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-shortcuts",
                        SettingsTab::Shortcuts,
                        "icons/keyboard.svg",
                        tab_label(SettingsTab::Shortcuts),
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-about",
                        SettingsTab::About,
                        "icons/info.svg",
                        tab_label(SettingsTab::About),
                        has_update,
                    )),
            );

        if !compact {
            sidebar = sidebar.child(
                div()
                    .mt_auto()
                    .px_4()
                    .py_3()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(format!("ViewRS v{}", updater::CURRENT_VERSION)),
            );
        }

        let page_title = tab_label(active_tab);

        let content = div()
            .id("settings-scroll-body")
            .flex_1()
            .overflow_y_scroll()
            .px(px(if compact { 16.0 } else { 24.0 }))
            .py_5()
            .flex()
            .flex_col()
            .gap_4();

        let content = match active_tab {
            SettingsTab::Appearance => self.render_settings_appearance_tab(
                content, palette, primary_fg, is_dark, theme_icon, cx,
            ),
            SettingsTab::Browsing => {
                self.render_settings_browsing_tab(content, palette, primary_fg, cx)
            }
            SettingsTab::Associations => {
                self.render_settings_assoc_tab(content, palette, primary_fg, cx)
            }
            SettingsTab::Shortcuts => self.render_settings_shortcuts_tab(content, palette),
            SettingsTab::About => {
                self.render_settings_about_tab(content, palette, primary_fg, has_update, cx)
            }
        };

        let mut right_pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded_tr(px(11.0))
            .rounded_br(px(11.0))
            .bg(rgb(palette.canvas_bg))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(52.0))
                    .px_6()
                    .border_b_1()
                    .border_color(rgb(palette.border_color))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(palette.text_primary))
                            .child(page_title),
                    )
                    .child(
                        div()
                            .id("assoc-close-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_assoc_dialog(cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(content);

        if self.show_sort_dropdown && active_tab == SettingsTab::Browsing {
            right_pane = right_pane.child(self.render_sort_dropdown_popover(palette, cx));
        }

        let panel = div()
            .id("assoc-dialog-panel")
            .w_full()
            .max_w(px(740.0))
            .h_full()
            .max_h(px(540.0))
            .rounded_xl()
            .bg(rgb(palette.canvas_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .overflow_hidden()
            .flex()
            .flex_row()
            .child(sidebar)
            .child(right_pane);

        div()
            .id("assoc-dialog-backdrop")
            .absolute()
            .inset_0()
            .p_3()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(panel)
    }

    pub(super) fn render_whats_new_dialog(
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
        let notes = updater::current_version_changelog();
        let note_lines = updater::format_notes_for_ui(&notes);
        let mut notes_box = div()
            .id("whats-new-notes-scroll")
            .max_h(px(260.0))
            .overflow_y_scroll()
            .p_3()
            .rounded_lg()
            .bg(rgb(palette.canvas_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .flex()
            .flex_col()
            .gap_1p5();
        for (idx, (is_heading, text)) in note_lines.into_iter().enumerate() {
            if is_heading {
                let mut h = div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text_primary))
                    .child(text);
                if idx > 0 {
                    h = h.pt_1();
                }
                notes_box = notes_box.child(h);
            } else {
                notes_box = notes_box.child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_muted))
                        .child(text),
                );
            }
        }

        let card = div()
            .id("whats-new-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(520.0))
            .max_w(px(560.0))
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .px_6()
            .py_5()
            .flex()
            .flex_col()
            .gap_3()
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
                            .child(match locale {
                                Locale::ZhCn | Locale::ZhTw => {
                                    format!("已更新至 v{}", updater::CURRENT_VERSION)
                                }
                                Locale::EnUs => {
                                    format!("Updated to v{}", updater::CURRENT_VERSION)
                                }
                                Locale::JaJp => {
                                    format!("v{} に更新されました", updater::CURRENT_VERSION)
                                }
                            }),
                    )
                    .child(
                        div()
                            .id("whats-new-close-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_whats_new = false;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(notes_box)
            .child(
                div().flex().items_center().justify_end().pt_1().child(
                    div()
                        .id("whats-new-ok-btn")
                        .h(px(34.0))
                        .px_5()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_lg()
                        .bg(rgb(palette.accent))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(primary_fg))
                        .cursor_pointer()
                        .hover(move |style| style.opacity(0.9))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_whats_new = false;
                            cx.notify();
                        }))
                        .child(locale.pick("知道了", "知道了", "Got it", "閉じる")),
                ),
            );

        div()
            .id("whats-new-backdrop")
            .absolute()
            .inset_0()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.show_whats_new = false;
                    cx.notify();
                }),
            )
            .child(card)
    }
}
