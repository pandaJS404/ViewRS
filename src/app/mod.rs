//! ViewRS 主界面视图与交互控制器模块入口。
//!
//! 采用干净克制的极简双主题设计语言，按功能域拆分为主题常量、通用小组件、
//! 工具栏/浮层、视口与键鼠输入、文件弹窗、设置中心、图片编辑、批量导出与打印等子模块。

mod context_menu;
mod editor_dialog;
mod export_dialog;
mod file_dialogs;
mod motion;
mod ocr_panel;
mod print_dialog;
mod render;
mod settings_dialog;
mod settings_tabs_display;
mod settings_tabs_system;
mod shortcuts;
mod theme;
mod toolbar;
mod viewport_input;
mod widgets;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use arboard::{Clipboard, ImageData};
use gpui::{App, Context, FocusHandle, Focusable, Pixels, Point, RenderImage, Window};

use motion::{FadeState, FramelessAnimState, ToastAnimState, ZoomAnimState};
pub use theme::ThemeMode;
use theme::{CropDragMode, SettingsTab, TOAST_ERROR_DURATION, TOAST_INFO_DURATION, TransitionPrev};
use widgets::{current_viewport_size, sanitize_toast_message};

use crate::associations::ExtensionStatus;
use crate::cache::{
    ImageCache, Preloader, THUMBNAIL_MAX_EDGE, THUMBNAIL_WINDOW_RADIUS, ThumbnailCache,
    ThumbnailLoader,
};
use crate::decoder::{self, DecodedImage, Rotation};
use crate::editor::{EditAdjustments, ExportSettings};
use crate::i18n::{Locale, TextKey};
use crate::metadata::ImageMetadata;
use crate::ocr::{OcrLanguage, OcrLineBox};
use crate::print;
use crate::scanner;
use crate::settings::{AppSettings, ImageOpenZoom, ToolbarWakeMode, TransitionMode};
use crate::updater::{self, UpdateInfo};
use crate::viewer::{FitMode, Viewport};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SharpViewportKey {
    pub(super) image_ptr: usize,
    pub(super) rotation_turns: u8,
    pub(super) frame_w_phys: i32,
    pub(super) frame_h_phys: i32,
    pub(super) rel_l_phys: i32,
    pub(super) rel_t_phys: i32,
    pub(super) dst_w: u32,
    pub(super) dst_h: u32,
}

pub struct ViewRsApp {
    focus_handle: FocusHandle,
    files: Vec<PathBuf>,
    current_index: usize,
    rotation_turns: u8,
    current_image: Option<Arc<DecodedImage>>,
    /// 放大升级为高分辨率纹理时保留原 `2048px` 显示代理，避免被预加载挤出缓存导致缩回适应窗口时无法 0ms 回切释放。
    upgraded_from_proxy: Option<Arc<DecodedImage>>,
    /// 当前超长图活动切片源（`Arc::as_ptr`）与视口内已物化的切片 GPU 纹理表（离屏即时 `drop_image` 回收）。
    active_strip_source: Option<usize>,
    active_strip_tiles: std::collections::HashMap<usize, Arc<RenderImage>>,
    /// 放大 > 105% 静止时由后台 SIMD `CatmullRom` 生成的视口级锐化纹理（1 屏 ~8–14 MB，平移/切图即时回收）。
    sharp_viewport_tile: Option<(SharpViewportKey, Arc<RenderImage>)>,
    sharp_viewport_pending: Option<SharpViewportKey>,
    sharp_viewport_gen: u64,
    loading_preview: Option<(Arc<RenderImage>, f32, f32)>,
    load_error: Option<String>,
    metadata: Option<ImageMetadata>,
    cache: ImageCache,
    preloader: Preloader,
    thumbs: ThumbnailCache,
    thumb_loader: ThumbnailLoader,
    last_thumb_revision: u64,
    thumb_poll_generation: u64,
    viewport: Viewport,
    theme: ThemeMode,
    show_info: bool,
    info_show_more: bool,
    show_ocr_panel: bool,
    ocr_loading: bool,
    ocr_generation: u64,
    ocr_lines: Vec<OcrLineBox>,
    ocr_sel_anchor: Option<(usize, usize)>,
    ocr_sel_focus: Option<(usize, usize)>,
    ocr_selecting: bool,
    ocr_single_line_copy: bool,
    ocr_languages: Vec<OcrLanguage>,
    ocr_selected_lang: Option<String>,
    ocr_source_path: Option<PathBuf>,
    ocr_source_turns: u8,
    show_checkerboard: bool,
    show_filmstrip: bool,
    slideshow_active: bool,
    slideshow_paused: bool,
    slideshow_entered_fullscreen: bool,
    slideshow_generation: u64,
    slideshow_last_step: Instant,
    slideshow_hud_visible: bool,
    slideshow_hud_hovered: bool,
    slideshow_hud_timer_active: bool,
    slideshow_hud_fade: FadeState,
    chrome_visible: bool,
    chrome_hide_timer_active: bool,
    chrome_hovered: bool,
    chrome_fade: FadeState,
    peeking_top_bar: bool,
    frameless_fit_mode: bool,
    pre_frameless_size: Option<(f32, f32)>,
    #[cfg(target_os = "windows")]
    pre_frameless_win32_bounds: Option<crate::win32_window::SavedWin32Bounds>,
    pre_frameless_viewport: Option<(usize, f32, f32, f32, FitMode)>,
    frameless_budget_size: Option<(f32, f32)>,
    frameless_bounds_gen: u64,
    frameless_aspect_snap_seq: u64,
    frameless_suppress_snap_until: Option<Instant>,
    frameless_anim: Option<FramelessAnimState>,
    frameless_temp_topmost: bool,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    frameless_opacity_pct: u8,
    frameless_hud_visible: bool,
    frameless_hud_hovered: bool,
    frameless_window_hovered: bool,
    frameless_hud_timer_active: bool,
    frameless_hud_fade: FadeState,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    frameless_drag_press: Option<Point<Pixels>>,
    pending_frameless_resize: bool,
    pending_auto_frameless: bool,
    nav_buttons_visible: bool,
    nav_hide_timer_active: bool,
    nav_hovered: bool,
    nav_fade: FadeState,
    info_fade: FadeState,
    chrome_wake_anchor: Option<Point<Pixels>>,
    zoom_anim: Option<ZoomAnimState>,
    transition_pending: bool,
    transition_start: Option<Instant>,
    transition_dir: i8,
    transition_prev: Option<TransitionPrev>,
    filmstrip_anim_pos: f32,
    filmstrip_anim_vel: f32,
    filmstrip_anim_last_tick: Option<Instant>,
    last_activity: Instant,
    is_dragging: bool,
    last_mouse_pos: Option<Point<Pixels>>,
    /// Linux 无原生标题栏（CSD），顶栏按压后先记录起点，移动超过阈值才发起窗口拖动，
    /// 这样双击检测不会被 `_NET_WM_MOVERESIZE` 的指针抓取吞掉。
    #[cfg(target_os = "linux")]
    linux_titlebar_press: Option<Point<Pixels>>,
    window_size: (f32, f32),
    viewport_size: (f32, f32),
    toast: Option<String>,
    toast_anim: Option<ToastAnimState>,
    toast_seq: u64,
    show_print_dialog: bool,
    print_settings: print::PrintSettings,
    available_printers: Vec<String>,
    printers_loading: bool,
    print_submitting: bool,
    print_selected: BTreeSet<usize>,
    print_preview_cursor: usize,
    print_preview_image: Option<Arc<DecodedImage>>,
    print_show_picker: bool,
    print_picker_page: usize,
    anim_playing: bool,
    anim_frame_idx: usize,
    anim_generation: u64,
    available_update: Option<UpdateInfo>,
    update_checking: bool,
    update_downloading: bool,
    update_progress: Option<Arc<updater::DownloadProgress>>,
    update_error: Option<String>,
    show_whats_new: bool,
    show_export_dialog: bool,
    export_settings: ExportSettings,
    export_selected: BTreeSet<usize>,
    export_preview_cursor: usize,
    export_preview_image: Option<Arc<DecodedImage>>,
    export_show_picker: bool,
    export_picker_page: usize,
    export_submitting: bool,
    export_from_editor: bool,
    show_editor_dialog: bool,
    editor_base_rgba: Option<Arc<image::RgbaImage>>,
    editor_edits: EditAdjustments,
    editor_preview: Option<Arc<RenderImage>>,
    editor_crop_drag: Option<CropDragMode>,
    editor_zoom: f32,
    editor_pan_x: f32,
    editor_pan_y: f32,
    editor_saving: bool,
    editor_loading: bool,
    editor_open_gen: u64,
    clipboard_copying: bool,
    show_assoc_dialog: bool,
    show_sort_dropdown: bool,
    assoc_loading: bool,
    assoc_applying: bool,
    assoc_expand_raw: bool,
    assoc_items: Vec<ExtensionStatus>,
    assoc_selected: BTreeSet<String>,
    assoc_last_refreshed: Option<Instant>,
    #[cfg(target_os = "windows")]
    thumb_enabled_exts: BTreeSet<String>,
    #[cfg(target_os = "windows")]
    thumb_applying: bool,
    show_trash_confirm: bool,
    show_rename_dialog: bool,
    rename_focus: FocusHandle,
    rename_stem: String,
    rename_ext: String,
    rename_cursor: usize,
    rename_anchor: usize,
    rename_marked_range: Option<Range<usize>>,
    rename_error: Option<String>,
    rename_selecting: bool,
    rename_text_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<Pixels>>>>,
    rename_shaped_line: std::rc::Rc<std::cell::RefCell<Option<gpui::ShapedLine>>>,
    settings: AppSettings,
    settings_tab: SettingsTab,
    load_generation: u64,
    load_gen_atomic: Arc<AtomicU64>,
    scan_generation: u64,
    full_res_loading_gen: Option<u64>,
    last_nav_dir: i8,
    last_nav_step_at: Option<Instant>,
    rapid_nav_streak: u8,
    display_scale_factor: f32,
    always_on_top: bool,
    wheel_flip_accum: f32,
    context_menu_pos: Option<Point<Pixels>>,
    context_menu_wallpaper_open: bool,
    context_menu_wallpaper_gen: u64,
    current_file_sig: Option<(PathBuf, u64, Option<SystemTime>)>,
    last_window_active: bool,
}

impl Focusable for ViewRsApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ViewRsApp {
    /// 返回当前生效的界面语言。
    #[must_use]
    pub(super) fn locale(&self) -> Locale {
        Locale::resolve(self.settings.language)
    }

    /// 创建主视图（零磁盘阻塞，立即完成轻量状态构造以让系统消息循环毫秒级就绪）。
    pub fn new(settings: AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cache = ImageCache::default();
        let preloader = Preloader::new(cache.clone());
        let thumbs = ThumbnailCache::default();
        let thumb_loader = ThumbnailLoader::new(thumbs.clone(), cache.clone());
        let last_thumb_revision = thumbs.revision();
        let focus_handle = cx.focus_handle();
        let rename_focus = cx.focus_handle();
        let viewport_size = current_viewport_size(window);
        let display_scale_factor = window.scale_factor().max(1.0);
        let theme = if settings.dark_theme {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };

        let mut app = Self {
            focus_handle,
            files: Vec::new(),
            current_index: 0,
            rotation_turns: 0,
            current_image: None,
            upgraded_from_proxy: None,
            active_strip_source: None,
            active_strip_tiles: std::collections::HashMap::new(),
            sharp_viewport_tile: None,
            sharp_viewport_pending: None,
            sharp_viewport_gen: 0,
            loading_preview: None,
            load_error: None,
            metadata: None,
            cache,
            preloader,
            thumbs,
            thumb_loader,
            last_thumb_revision,
            thumb_poll_generation: 0,
            viewport: Viewport::new(),
            theme,
            show_info: false,
            info_show_more: false,
            show_ocr_panel: false,
            ocr_loading: false,
            ocr_generation: 0,
            ocr_lines: Vec::new(),
            ocr_sel_anchor: None,
            ocr_sel_focus: None,
            ocr_selecting: false,
            ocr_single_line_copy: false,
            ocr_languages: Vec::new(),
            ocr_selected_lang: None,
            ocr_source_path: None,
            ocr_source_turns: 0,
            show_checkerboard: settings.show_checkerboard,
            show_filmstrip: settings.show_filmstrip,
            slideshow_active: false,
            slideshow_paused: false,
            slideshow_entered_fullscreen: false,
            slideshow_generation: 0,
            slideshow_last_step: Instant::now(),
            slideshow_hud_visible: false,
            slideshow_hud_hovered: false,
            slideshow_hud_timer_active: false,
            slideshow_hud_fade: FadeState::new(0.0),
            chrome_visible: !settings.toolbar_disabled(),
            chrome_hide_timer_active: false,
            chrome_hovered: false,
            chrome_fade: FadeState::new(if settings.toolbar_disabled() {
                0.0
            } else {
                1.0
            }),
            peeking_top_bar: false,
            frameless_fit_mode: false,
            pre_frameless_size: None,
            #[cfg(target_os = "windows")]
            pre_frameless_win32_bounds: None,
            pre_frameless_viewport: None,
            frameless_budget_size: None,
            frameless_bounds_gen: 0,
            frameless_aspect_snap_seq: 0,
            frameless_suppress_snap_until: None,
            frameless_anim: None,
            frameless_temp_topmost: false,
            frameless_opacity_pct: 100,
            frameless_hud_visible: false,
            frameless_hud_hovered: false,
            frameless_window_hovered: false,
            frameless_hud_timer_active: false,
            frameless_hud_fade: FadeState::new(0.0),
            frameless_drag_press: None,
            pending_frameless_resize: false,
            pending_auto_frameless: false,
            nav_buttons_visible: settings.nav_buttons_hide_secs == 0,
            nav_hide_timer_active: false,
            nav_hovered: false,
            nav_fade: FadeState::new(if settings.nav_buttons_hide_secs == 0 {
                1.0
            } else {
                0.0
            }),
            info_fade: FadeState::new(0.0),
            chrome_wake_anchor: None,
            zoom_anim: None,
            transition_pending: false,
            transition_start: None,
            transition_dir: 0,
            transition_prev: None,
            filmstrip_anim_pos: 0.0,
            filmstrip_anim_vel: 0.0,
            filmstrip_anim_last_tick: None,
            last_activity: Instant::now(),
            is_dragging: false,
            last_mouse_pos: None,
            #[cfg(target_os = "linux")]
            linux_titlebar_press: None,
            window_size: viewport_size,
            viewport_size,
            toast: None,
            toast_anim: None,
            toast_seq: 0,
            show_print_dialog: false,
            print_settings: print::PrintSettings::default(),
            available_printers: Vec::new(),
            printers_loading: false,
            print_submitting: false,
            print_selected: BTreeSet::new(),
            print_preview_cursor: 0,
            print_preview_image: None,
            print_show_picker: false,
            print_picker_page: 0,
            anim_playing: settings.anim_auto_play,
            anim_frame_idx: 0,
            anim_generation: 0,
            available_update: None,
            update_checking: false,
            update_downloading: false,
            update_progress: None,
            update_error: None,
            show_whats_new: false,
            show_export_dialog: false,
            export_settings: ExportSettings::default(),
            export_selected: BTreeSet::new(),
            export_preview_cursor: 0,
            export_preview_image: None,
            export_show_picker: false,
            export_picker_page: 0,
            export_submitting: false,
            export_from_editor: false,
            show_editor_dialog: false,
            editor_base_rgba: None,
            editor_edits: EditAdjustments::default(),
            editor_preview: None,
            editor_crop_drag: None,
            editor_zoom: 1.0,
            editor_pan_x: 0.0,
            editor_pan_y: 0.0,
            editor_saving: false,
            editor_loading: false,
            editor_open_gen: 0,
            clipboard_copying: false,
            show_assoc_dialog: false,
            show_sort_dropdown: false,
            assoc_loading: false,
            assoc_applying: false,
            assoc_expand_raw: false,
            assoc_items: Vec::new(),
            assoc_selected: BTreeSet::new(),
            assoc_last_refreshed: None,
            #[cfg(target_os = "windows")]
            thumb_enabled_exts: BTreeSet::new(),
            #[cfg(target_os = "windows")]
            thumb_applying: false,
            show_trash_confirm: false,
            show_rename_dialog: false,
            rename_focus,
            rename_stem: String::new(),
            rename_ext: String::new(),
            rename_cursor: 0,
            rename_anchor: 0,
            rename_marked_range: None,
            rename_error: None,
            rename_selecting: false,
            rename_text_bounds: std::rc::Rc::new(std::cell::Cell::new(None)),
            rename_shaped_line: std::rc::Rc::new(std::cell::RefCell::new(None)),
            settings,
            settings_tab: SettingsTab::Appearance,
            load_generation: 0,
            load_gen_atomic: Arc::new(AtomicU64::new(0)),
            scan_generation: 0,
            full_res_loading_gen: None,
            last_nav_dir: 1,
            last_nav_step_at: None,
            rapid_nav_streak: 0,
            display_scale_factor,
            always_on_top: false,
            wheel_flip_accum: 0.0,
            context_menu_pos: None,
            context_menu_wallpaper_open: false,
            context_menu_wallpaper_gen: 0,
            current_file_sig: None,
            last_window_active: true,
        };

        if updater::consume_just_upgraded_version().is_some() {
            app.show_whats_new = true;
            #[cfg(target_os = "windows")]
            cx.background_executor()
                .spawn(async move {
                    if let Err(err) = crate::associations::refresh_existing_default_icons() {
                        log::warn!("升级后静默刷新文件图标失败：{err}");
                    }
                })
                .detach();
        }
        app.schedule_auto_update_check(cx);

        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            if let Some(entity) = weak.upgrade() {
                entity.update(cx, |app, _cx| {
                    app.save_window_state(window);
                });
            }
            true
        });

        window.focus(&app.focus_handle, cx);
        app
    }

    /// 注入冷启动阶段后台并行预解码完成的图片，避免首次 `open_path` 阻塞主线程。
    pub fn seed_predecoded(&self, path: PathBuf, decoded: Arc<DecodedImage>) {
        self.cache.insert_decoded(path, decoded);
    }

    /// 当前窗口是否已打开任何图片文件。
    #[must_use]
    pub fn has_open_files(&self) -> bool {
        !self.files.is_empty()
    }

    /// 打开指定图片或文件夹路径（错峰异步扫描，确保数万文件超大目录也能毫秒级首图秒开）。
    ///
    /// - 传入单张图片时：主线程零等待立即解码并显示该图片，同时在后台线程异步扫描同目录全部图片并无缝补全列表与预读。
    /// - 传入文件夹时：后台异步扫描目录（不阻塞窗口渲染），完成后自动加载第 1 张。
    pub fn open_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.window_size = current_viewport_size(window);
        let was_empty = self.current_image.is_none();
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let scan_gen = self.scan_generation;
        let target_path = path.to_path_buf();
        if was_empty && self.should_open_in_frameless() && !self.frameless_fit_mode {
            self.pending_auto_frameless = true;
        }

        // 切换到其他目录时主动清空旧目录主图与缩略图缓存并释放 GPU 纹理，防止跨目录累积内存。
        let prev_dir = self
            .files
            .first()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        let next_dir = if target_path.is_dir() {
            Some(target_path.clone())
        } else {
            target_path.parent().map(Path::to_path_buf)
        };
        if prev_dir.is_some() && prev_dir != next_dir {
            self.clear_active_strip_tiles(cx);
            self.clear_sharp_viewport_tile(cx);
            self.cache.clear();
            self.thumbs.clear();
            self.flush_evicted_textures(cx);
        }

        if target_path.is_file() {
            // 1) 零等待首帧秒开：直接加载当前打开的图片，不受目录文件数量影响。
            self.files = vec![target_path.clone()];
            self.viewport_size = self.stage_size(window);
            self.current_index = 0;
            self.filmstrip_anim_pos = 0.0;
            self.filmstrip_anim_vel = 0.0;
            self.filmstrip_anim_last_tick = None;
            self.rotation_turns = 0;
            self.clear_toast(cx);
            self.mark_active();
            self.load_current_image(true, None, cx);

            // 2) 错峰后台扫描：异步枚举并按用户设置排序同目录全部图片，完成后无缝补全列表。
            let sort_field = self.settings.sort_field;
            let sort_ascending = self.settings.sort_ascending;
            let scan_task = cx.background_executor().spawn(async move {
                scanner::scan_directory_sorted(&target_path, sort_field, sort_ascending)
            });
            cx.spawn_in(window, async move |this, cx| {
                let result = scan_task.await;
                let _ = this.update_in(cx, |app, window, cx| {
                    if app.scan_generation != scan_gen {
                        return;
                    }
                    match result {
                        Ok((files, index)) if !files.is_empty() => {
                            app.files = files;
                            app.current_index = index;
                            app.filmstrip_anim_pos = index as f32;
                            app.filmstrip_anim_vel = 0.0;
                            app.filmstrip_anim_last_tick = None;
                            app.trigger_directional_preload();
                            if app.show_filmstrip && app.files.len() >= 2 {
                                app.thumb_loader.schedule(&app.files, app.current_index);
                                app.start_thumb_watcher(window, cx);
                            }
                            cx.notify();
                        }
                        Ok(_) => {}
                        Err(err) => {
                            log::warn!("后台扫描目录失败：{err}");
                        }
                    }
                });
            })
            .detach();
            return;
        }

        // 打开文件夹：后台异步扫描，防止超大目录卡住窗口主线程。
        self.clear_toast(cx);
        self.mark_active();
        let sort_field = self.settings.sort_field;
        let sort_ascending = self.settings.sort_ascending;
        let scan_task = cx.background_executor().spawn(async move {
            scanner::scan_directory_sorted(&target_path, sort_field, sort_ascending)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = scan_task.await;
            let _ = this.update_in(cx, |app, window, cx| {
                if app.scan_generation != scan_gen {
                    return;
                }
                match result {
                    Ok((files, index)) => {
                        app.files = files;
                        app.viewport_size = app.stage_size(window);
                        app.current_index = index;
                        app.filmstrip_anim_pos = index as f32;
                        app.filmstrip_anim_vel = 0.0;
                        app.filmstrip_anim_last_tick = None;
                        app.rotation_turns = 0;
                        app.load_current_image(true, None, cx);
                        if app.show_filmstrip && app.files.len() >= 2 {
                            app.thumb_loader.schedule(&app.files, app.current_index);
                            app.start_thumb_watcher(window, cx);
                        }
                        cx.notify();
                    }
                    Err(err) => {
                        let msg = app.locale().fmt_scan_folder_failed(&err);
                        app.show_toast(msg, true, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn mark_active(&mut self) {
        if self.settings.toolbar_wake_mode == ToolbarWakeMode::MouseOnly
            && self.settings.toolbar_hide_timeout().is_some()
        {
            return;
        }
        self.last_activity = Instant::now();
        if !self.settings.toolbar_disabled() {
            self.chrome_visible = true;
        }
    }

    fn clear_toast(&mut self, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        self.toast_anim = None;
        if self.toast.take().is_some() {
            cx.notify();
        }
    }

    fn show_toast(&mut self, message: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        let duration = if is_error {
            TOAST_ERROR_DURATION
        } else {
            TOAST_INFO_DURATION
        };
        self.show_toast_with_duration(message, duration, cx);
    }

    fn show_toast_with_duration(
        &mut self,
        message: impl Into<String>,
        hold_duration: Duration,
        cx: &mut Context<Self>,
    ) {
        let raw = message.into();
        let cleaned = sanitize_toast_message(&raw);
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some(cleaned);
        self.toast_anim = Some(ToastAnimState::new(hold_duration));
        cx.notify();

        let enter_ms = if cx.reduce_motion() {
            0
        } else {
            motion::TOAST_ENTER_MS as u64
        };
        let wake_after = hold_duration + Duration::from_millis(enter_ms);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wake_after).await;
            let _ = this.update(cx, |app, cx| {
                if app.toast_seq == seq {
                    if let Some(anim) = app.toast_anim.as_mut() {
                        anim.begin_exit();
                    } else {
                        app.toast = None;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_thumb_watcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.files.len() <= 1
            || !self.thumbs.has_missing_in_window(
                &self.files,
                self.current_index,
                THUMBNAIL_WINDOW_RADIUS,
            )
        {
            return;
        }
        self.thumb_poll_generation = self.thumb_poll_generation.wrapping_add(1);
        let generation = self.thumb_poll_generation;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep_going = this.update(cx, |app, cx| {
                    if app.thumb_poll_generation != generation {
                        return false;
                    }
                    let rev = app.thumbs.revision();
                    if rev != app.last_thumb_revision {
                        app.last_thumb_revision = rev;
                        cx.notify();
                    }
                    app.thumbs.has_missing_in_window(
                        &app.files,
                        app.current_index,
                        THUMBNAIL_WINDOW_RADIUS,
                    )
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// 切图进入新区域时按需补齐当前索引周边缩略图滑动窗口（无需 Window 引用即可刷新）。
    fn ensure_filmstrip_window_scheduled(&mut self, cx: &mut Context<Self>) {
        if !self.show_filmstrip
            || self.files.len() < 2
            || !self
                .thumbs
                .has_missing_in_window(&self.files, self.current_index, 12)
        {
            return;
        }
        self.thumb_loader.schedule(&self.files, self.current_index);
        self.thumb_poll_generation = self.thumb_poll_generation.wrapping_add(1);
        let generation = self.thumb_poll_generation;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep_going = this.update(cx, |app, cx| {
                    if app.thumb_poll_generation != generation {
                        return false;
                    }
                    let rev = app.thumbs.revision();
                    if rev != app.last_thumb_revision {
                        app.last_thumb_revision = rev;
                        cx.notify();
                    }
                    app.thumbs.has_missing_in_window(
                        &app.files,
                        app.current_index,
                        THUMBNAIL_WINDOW_RADIUS,
                    )
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// 静置后按需回收超重邻近缓存、释放残留 GPU 纹理，并在 Windows 上紧缩进程堆与冷工作集。
    pub(super) fn schedule_idle_memory_trim(
        &self,
        expected_gen: u64,
        delay_ms: u64,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay_ms))
                .await;
            let should_trim_os = this
                .update(cx, |app, cx| {
                    if app.load_generation != expected_gen {
                        return false;
                    }
                    if let Some(cur_path) = app.files.get(app.current_index) {
                        // 超过 12 MiB 的非当前邻近缓存（如动图、切片长图或巨图）在空闲期及时让位。
                        app.cache
                            .trim_oversized_neighbors(cur_path, 12 * 1024 * 1024);
                    }
                    if app.cache.has_evicted() || app.thumbs.has_evicted() {
                        app.flush_evicted_textures(cx);
                    }
                    true
                })
                .unwrap_or(false);
            #[cfg(target_os = "windows")]
            if should_trim_os {
                cx.background_executor()
                    .spawn(async move {
                        crate::win32_window::trim_process_memory();
                    })
                    .await;
            }
            #[cfg(not(target_os = "windows"))]
            let _ = should_trim_os;
        })
        .detach();
    }

    /// 返回图片在当前显示器 DPI 缩放下的 1:1 物理像素逻辑尺寸（`orig / scale_factor`）。
    ///
    /// 使 `zoom = 1.0 (100%)` 在 Windows 125%/150%/200% 缩放屏与 macOS Retina 200% 屏上均严格对应
    /// 「1 图像素 = 1 物理屏幕像素」，消除非整数倍高分屏双线性插值模糊。
    #[inline]
    pub(super) fn image_logical_size(&self, image: &DecodedImage) -> (f32, f32) {
        let scale = self.display_scale_factor.max(1.0);
        (
            image.orig_width as f32 / scale,
            image.orig_height as f32 / scale,
        )
    }

    pub(super) fn clear_active_strip_tiles(&mut self, cx: &mut Context<Self>) {
        self.active_strip_source = None;
        for (_, tile) in self.active_strip_tiles.drain() {
            cx.drop_image(tile, None);
        }
    }

    pub(super) fn clear_sharp_viewport_tile(&mut self, cx: &mut Context<Self>) {
        self.sharp_viewport_pending = None;
        self.sharp_viewport_gen = self.sharp_viewport_gen.wrapping_add(1);
        if let Some((_, old_tile)) = self.sharp_viewport_tile.take() {
            cx.drop_image(old_tile, None);
        }
    }

    fn drop_decoded_textures(image: &DecodedImage, cx: &mut Context<Self>) {
        if let Some(ref anim) = image.animation {
            for frame in &anim.frames {
                cx.drop_image(Arc::clone(&frame.render_image), None);
            }
        } else {
            cx.drop_image(Arc::clone(&image.render_image), None);
        }
    }

    pub(super) fn flush_evicted_textures(&self, cx: &mut Context<Self>) {
        for evicted in self.cache.drain_evicted() {
            let kept_by_current = self
                .current_image
                .as_ref()
                .is_some_and(|cur| Arc::ptr_eq(&evicted, cur));
            let kept_by_prev = self
                .transition_prev
                .as_ref()
                .is_some_and(|prev| Arc::ptr_eq(&evicted, &prev.image));
            let kept_by_proxy = self
                .upgraded_from_proxy
                .as_ref()
                .is_some_and(|proxy| Arc::ptr_eq(&evicted, proxy));
            if !kept_by_current && !kept_by_prev && !kept_by_proxy {
                Self::drop_decoded_textures(&evicted, cx);
            }
        }
        for thumb in self.thumbs.drain_evicted() {
            let kept_by_loading = self
                .loading_preview
                .as_ref()
                .is_some_and(|(preview, _, _)| Arc::ptr_eq(&thumb, preview));
            if !kept_by_loading {
                cx.drop_image(thumb, None);
            }
        }
    }

    fn drop_current_texture_if_replaced(
        &self,
        old: Option<Arc<DecodedImage>>,
        keep: Option<&Arc<DecodedImage>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = old {
            let still_shown = keep.is_some_and(|cur| Arc::ptr_eq(&prev, cur));
            let kept_by_transition = self
                .transition_prev
                .as_ref()
                .is_some_and(|t| Arc::ptr_eq(&prev, &t.image));
            if !still_shown && !kept_by_transition {
                Self::drop_decoded_textures(&prev, cx);
            }
        }
    }

    fn clear_transition_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.transition_prev.take() {
            self.drop_current_texture_if_replaced(
                Some(prev.image),
                self.current_image.as_ref(),
                cx,
            );
        }
    }

    fn capture_transition_prev(&mut self, cx: &mut Context<Self>) {
        self.clear_transition_prev(cx);
        if self.settings.transition_mode == TransitionMode::None {
            return;
        }
        if let Some(image) = self.current_image.as_ref() {
            let (img_w, img_h) = self.image_logical_size(image);
            let draw_w = img_w * self.viewport.zoom();
            let draw_h = img_h * self.viewport.zoom();
            self.transition_prev = Some(TransitionPrev {
                image: Arc::clone(image),
                draw_w,
                draw_h,
                pan_x: self.viewport.pan_x(),
                pan_y: self.viewport.pan_y(),
                frame_id_seed: self.current_index.wrapping_mul(8)
                    + usize::from(self.rotation_turns % 4),
            });
        }
    }

    fn drop_preview_texture_if_unique(
        &self,
        old: Option<Arc<DecodedImage>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = old {
            let is_current = self
                .current_image
                .as_ref()
                .is_some_and(|cur| Arc::ptr_eq(&prev, cur));
            if !is_current {
                Self::drop_decoded_textures(&prev, cx);
            }
        }
    }

    /// 判断本次开图是否应自动进入无边框贴图模式（「显示模式 = 无边框贴图」，或「记住选择」且上次处于无边框）。
    #[inline]
    fn should_open_in_frameless(&self) -> bool {
        !self.slideshow_active
            && (self.settings.image_open_zoom == ImageOpenZoom::FramelessFit
                || (self.settings.image_open_zoom == ImageOpenZoom::Remember
                    && self.settings.remembered_frameless))
    }

    /// 判断下一次切图/开图时视口是否会落在「适应窗口（FitWindow）」模式。
    ///
    /// 「记住选择」仅记住用户显式选择的「适应窗口（0）」、「1:1（1000）」或「无边框贴图」；
    /// 历史上残留的非 1000 临时手动缩放值安全回退为「适应窗口」。
    #[inline]
    fn will_open_in_fit_window(&self) -> bool {
        self.slideshow_active
            || self.frameless_fit_mode
            || self.pending_auto_frameless
            || matches!(
                self.settings.image_open_zoom,
                ImageOpenZoom::FitWindow | ImageOpenZoom::FramelessFit
            )
            || (self.settings.image_open_zoom == ImageOpenZoom::Remember
                && (self.settings.remembered_frameless
                    || self.settings.remembered_zoom_milli != 1000))
    }

    fn apply_loaded_image(
        &mut self,
        path: PathBuf,
        decoded: Arc<DecodedImage>,
        reset_viewport: bool,
        transition_dir: Option<i8>,
        cx: &mut Context<Self>,
    ) {
        if transition_dir.is_some() {
            self.capture_transition_prev(cx);
        }
        let mut meta = ImageMetadata::basic_from_path(
            &path,
            decoded.orig_width,
            decoded.orig_height,
            &decoded.format_label,
        );
        if self.show_info {
            meta.load_details(&path);
        }
        if reset_viewport {
            self.zoom_anim = None;
            self.frameless_anim = None;
            if self.will_open_in_fit_window() {
                let (img_w, img_h) = self.image_logical_size(&decoded);
                self.viewport
                    .reset_fit(img_w, img_h, self.viewport_size.0, self.viewport_size.1);
            } else {
                self.viewport
                    .set_zoom_pan_mode(1.0, 0.0, 0.0, FitMode::ActualSize);
            }
        }
        self.current_file_sig = Self::read_file_sig(&path);
        if self.show_filmstrip && !self.thumbs.contains(&path) {
            let thumb = decoder::thumbnail_from_render_image(
                &decoded.render_image,
                decoded.width,
                decoded.height,
                THUMBNAIL_MAX_EDGE,
            );
            self.thumbs.insert(path, thumb);
        }
        let old = self.current_image.replace(decoded);
        let old_proxy = self.upgraded_from_proxy.take();
        self.loading_preview = None;
        self.load_error = None;
        self.clear_active_strip_tiles(cx);
        self.clear_sharp_viewport_tile(cx);
        self.drop_current_texture_if_replaced(old, self.current_image.as_ref(), cx);
        self.drop_current_texture_if_replaced(old_proxy, self.current_image.as_ref(), cx);
        self.flush_evicted_textures(cx);
        self.metadata = Some(meta);
        self.anim_frame_idx = 0;
        self.anim_playing = self.settings.anim_auto_play;
        if self.anim_playing {
            self.start_animation_loop(cx);
        } else {
            self.anim_generation = self.anim_generation.wrapping_add(1);
        }
        if let Some(dir) = transition_dir {
            self.start_image_transition(dir, cx);
        }
        if self.frameless_fit_mode {
            self.pending_frameless_resize = true;
        }
        self.trigger_directional_preload();
        self.ensure_filmstrip_window_scheduled(cx);
        self.on_image_changed_for_ocr(cx);
        let flush_gen = self.load_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(450))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.load_generation == flush_gen
                    && (app.cache.has_evicted() || app.thumbs.has_evicted())
                {
                    app.flush_evicted_textures(cx);
                }
            });
        })
        .detach();
        self.schedule_idle_memory_trim(flush_gen, 2200, cx);
    }

    fn read_file_sig(path: &Path) -> Option<(PathBuf, u64, Option<SystemTime>)> {
        let meta = std::fs::metadata(path).ok()?;
        Some((path.to_path_buf(), meta.len(), meta.modified().ok()))
    }

    /// 窗口重新获得焦点时轻量检查当前图是否被外部修改（单次 `stat`，不触碰目录排序热路径）。
    fn check_current_file_modified(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prev) = self.current_file_sig.as_ref() else {
            return;
        };
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        if prev.0 != path {
            return;
        }
        let Some(curr) = Self::read_file_sig(&path) else {
            return;
        };
        if curr.1 != prev.1 || curr.2 != prev.2 {
            self.reload_current_image(window, cx, false);
        }
    }

    /// 刷新当前图片（`F5` / `Ctrl+R` / 右键「刷新」）：
    /// - `manual == true`：同时在后台重扫当前目录，完成后显示简短提示。
    /// - `manual == false`：切回窗口检测到的静默重载，遇到外部工具短暂半写入时自动重试一次。
    pub(super) fn reload_current_image(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        manual: bool,
    ) {
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let reset_viewport = self.current_image.is_none() || self.load_error.is_some();
        self.cache.invalidate_path(&path);
        self.thumbs.invalidate_path(&path);
        self.flush_evicted_textures(cx);
        self.current_file_sig = None;
        self.load_generation = self.load_generation.wrapping_add(1);
        self.load_gen_atomic
            .store(self.load_generation, Ordering::Release);
        self.full_res_loading_gen = None;
        let load_gen = self.load_generation;

        if manual {
            self.scan_generation = self.scan_generation.wrapping_add(1);
            let scan_gen = self.scan_generation;
            let sort_field = self.settings.sort_field;
            let sort_ascending = self.settings.sort_ascending;
            let scan_target = path.clone();
            let scan_task = cx.background_executor().spawn(async move {
                scanner::scan_directory_sorted(&scan_target, sort_field, sort_ascending)
            });
            cx.spawn_in(window, async move |this, cx| {
                let result = scan_task.await;
                let _ = this.update_in(cx, |app, window, cx| {
                    if app.scan_generation != scan_gen {
                        return;
                    }
                    if let Ok((files, index)) = result
                        && !files.is_empty()
                    {
                        app.files = files;
                        app.viewport_size = app.stage_size(window);
                        app.current_index = index;
                        app.filmstrip_anim_pos = index as f32;
                        if app.show_filmstrip {
                            app.start_thumb_watcher(window, cx);
                        }
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        let cache = self.cache.clone();
        let decode_path = path.clone();
        let decode_task = cx.background_executor().spawn(async move {
            let first = cache.get_or_decode(&decode_path);
            if first.is_ok() || manual {
                return first;
            }
            // 外部工具保存时可能先截断再写入，静默重载失败后等待 200ms 重试一次。
            std::thread::sleep(Duration::from_millis(200));
            cache.get_or_decode(&decode_path)
        });

        let locale = self.locale();
        cx.spawn(async move |this, cx| {
            let result = decode_task.await;
            let _ = this.update(cx, |app, cx| {
                if app.load_generation != load_gen {
                    return;
                }
                match result {
                    Ok(decoded) => {
                        app.apply_loaded_image(path, decoded, reset_viewport, None, cx);
                        if manual {
                            app.show_toast(locale.t(TextKey::ViewerRefreshed), false, cx);
                        }
                    }
                    Err(err) => {
                        if manual {
                            app.apply_load_error(&err, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 关闭当前打开的图片/文件夹会话并回到启动拖放页，保留主窗口（`Cmd/Ctrl+W`）。
    /// 取消全部后台加载任务并释放当前渲染纹理，避免重新打开下一组图片时产生状态残留。
    pub(super) fn close_current_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, cx);
        }
        self.slideshow_active = false;
        self.slideshow_paused = false;
        self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
        self.load_generation = self.load_generation.wrapping_add(1);
        self.load_gen_atomic
            .store(self.load_generation, Ordering::Release);
        self.scan_generation = self.scan_generation.wrapping_add(1);
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.full_res_loading_gen = None;
        self.anim_frame_idx = 0;

        self.clear_active_strip_tiles(cx);
        self.clear_sharp_viewport_tile(cx);
        self.files.clear();
        self.current_index = 0;
        self.rotation_turns = 0;
        self.current_file_sig = None;
        self.load_error = None;
        self.metadata = None;
        self.show_info = false;
        self.show_ocr_panel = false;
        self.ocr_lines.clear();
        self.ocr_sel_anchor = None;
        self.ocr_sel_focus = None;
        self.ocr_selecting = false;
        self.ocr_source_path = None;
        self.context_menu_pos = None;
        self.context_menu_wallpaper_open = false;
        self.print_selected.clear();
        self.export_selected.clear();
        self.print_preview_cursor = 0;
        self.export_preview_cursor = 0;
        self.loading_preview = None;
        self.upgraded_from_proxy = None;
        self.zoom_anim = None;
        self.frameless_anim = None;
        self.pre_frameless_viewport = None;
        self.frameless_hud_visible = false;
        self.frameless_hud_hovered = false;
        self.frameless_window_hovered = false;
        self.frameless_hud_timer_active = false;
        self.frameless_hud_fade.snap(0.0);
        self.frameless_drag_press = None;
        self.pending_auto_frameless = false;
        self.is_dragging = false;
        self.chrome_visible = true;

        let old = self.current_image.take();
        self.drop_current_texture_if_replaced(old, None, cx);
        self.cache.clear();
        self.thumbs.clear();
        self.flush_evicted_textures(cx);
        self.schedule_idle_memory_trim(self.load_generation, 300, cx);
        cx.notify();
    }

    fn apply_load_error(&mut self, err: &decoder::DecodeError, cx: &mut Context<Self>) {
        let old = self.current_image.take();
        self.upgraded_from_proxy = None;
        self.loading_preview = None;
        self.zoom_anim = None;
        self.drop_current_texture_if_replaced(old, None, cx);
        self.flush_evicted_textures(cx);
        self.metadata = None;
        self.load_error = Some(err.to_string());
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.anim_frame_idx = 0;
        self.on_image_changed_for_ocr(cx);
    }

    fn load_current_image(
        &mut self,
        reset_viewport: bool,
        transition_dir: Option<i8>,
        cx: &mut Context<Self>,
    ) {
        self.load_generation = self.load_generation.wrapping_add(1);
        self.load_gen_atomic
            .store(self.load_generation, Ordering::Release);
        self.full_res_loading_gen = None;
        self.load_error = None;
        let generation = self.load_generation;

        let now = Instant::now();
        let step_fast = transition_dir.is_some()
            && self
                .last_nav_step_at
                .is_some_and(|prev| now.duration_since(prev) <= Duration::from_millis(95));
        if transition_dir.is_some() {
            self.last_nav_step_at = Some(now);
            self.rapid_nav_streak = if step_fast {
                self.rapid_nav_streak.saturating_add(1)
            } else {
                0
            };
        } else {
            self.rapid_nav_streak = 0;
        }
        // 仅在真正持续长按连翻（连续 3 次及以上间隔 ≤ 95ms）时启用快翻节流与占位，避免正常连点两次误触发。
        let is_rapid_nav = self.rapid_nav_streak >= 2;

        let Some(path) = self.files.get(self.current_index).cloned() else {
            let old = self.current_image.take();
            self.upgraded_from_proxy = None;
            self.loading_preview = None;
            self.drop_current_texture_if_replaced(old, None, cx);
            self.metadata = None;
            self.flush_evicted_textures(cx);
            return;
        };

        // 1) 命中内存缓存：主线程零延迟即时切换（< 0.1ms）。
        if let Some(cached) = self.cache.get_rotated(&path, 0) {
            self.apply_loaded_image(path, cached, reset_viewport, transition_dir, cx);
            return;
        }

        // 2) 首次开图（画布尚无图）：常规光栅图同步快速解码，避免首帧空白闪烁。
        //    AVIF 走系统 WinRT/ImageIO，禁止在 Windows STA 主线程同步 `.join()` 以防死锁无响应，
        //    冷启动直接走下方后台异步解码路径。
        let is_avif = path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("avif"));
        if self.current_image.is_none() && !is_avif {
            self.loading_preview = None;
            match self.cache.get_or_decode(&path) {
                Ok(decoded) => {
                    self.apply_loaded_image(path, decoded, reset_viewport, transition_dir, cx);
                }
                Err(err) => self.apply_load_error(&err, cx),
            }
            return;
        }

        // 3) 仅当目标打开模式为「适应窗口（FitWindow）」时才允许使用 160px 缩略图占位：
        //    在 1:1 或记住自定义缩放模式下，160px 缩略图无法预知目标原图分辨率，
        //    若按适应窗口先绘制会必然出现「先缩小一下再弹回 100%」的视觉抖动。
        let allow_preview = self.will_open_in_fit_window();
        let preview_shown = if allow_preview
            && is_rapid_nav
            && let Some(thumb) = self.thumbs.get(&path)
        {
            let sz = thumb.size(0);
            let pw = sz.width.0.max(1) as f32;
            let ph = sz.height.0.max(1) as f32;
            if let Some(dir) = transition_dir {
                if self.loading_preview.is_none() {
                    self.capture_transition_prev(cx);
                } else {
                    self.clear_transition_prev(cx);
                }
                self.start_image_transition(dir, cx);
            }
            self.loading_preview = Some((thumb, pw, ph));
            true
        } else {
            self.loading_preview = None;
            false
        };

        if allow_preview && !preview_shown {
            let gen_for_fallback = generation;
            let path_for_fallback = path.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(220))
                    .await;
                let _ = this.update(cx, |app, cx| {
                    if app.load_generation == gen_for_fallback
                        && app.loading_preview.is_none()
                        && app.load_error.is_none()
                        && app.will_open_in_fit_window()
                        && !app.cache.contains_base(&path_for_fallback)
                        && let Some(thumb) = app.thumbs.get(&path_for_fallback)
                    {
                        let sz = thumb.size(0);
                        let pw = sz.width.0.max(1) as f32;
                        let ph = sz.height.0.max(1) as f32;
                        app.loading_preview = Some((thumb, pw, ph));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        // 单次切换 0ms 立即启动后台解码；高频连按快翻时防抖 45ms，避免过期超大图塞满线程池拖慢最终停留图。
        // 周边预读延后到目标图加载完成后再触发，优先把全部 CPU 留给当前大图。
        let debounce_ms: u64 = if is_rapid_nav { 45 } else { 0 };
        let path_for_worker = path.clone();
        let gen_atomic = Arc::clone(&self.load_gen_atomic);
        let final_transition_dir = if preview_shown { None } else { transition_dir };

        cx.spawn(async move |this, cx| {
            if debounce_ms > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(debounce_ms))
                    .await;
                if gen_atomic.load(Ordering::Acquire) != generation {
                    return;
                }
            }

            let result = cx
                .background_executor()
                .spawn(async move {
                    // 后台线程池排队期间若用户已翻走，0µs 早退跳过磁盘读与像素解码，防止并发内存尖峰。
                    if gen_atomic.load(Ordering::Acquire) != generation {
                        return None;
                    }
                    Some(decoder::decode_file(&path_for_worker).map(Arc::new))
                })
                .await;
            let Some(result) = result else {
                return;
            };
            let _ = this.update(cx, |app, cx| {
                if app.load_generation != generation {
                    app.flush_evicted_textures(cx);
                    return;
                }
                match result {
                    Ok(decoded) => {
                        // 仅在仍为当前图时写入 LRU 缓存，避免过期快翻图污染缓存并挤出有效邻近图。
                        app.cache.insert_decoded(path.clone(), Arc::clone(&decoded));
                        app.apply_loaded_image(
                            path,
                            decoded,
                            reset_viewport,
                            final_transition_dir,
                            cx,
                        );
                    }
                    Err(err) => app.apply_load_error(&err, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_animation(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        if !image.is_animated() {
            return;
        }
        self.anim_playing = !self.anim_playing;
        let locale = self.locale();
        if self.anim_playing {
            self.start_animation_loop(cx);
            self.show_toast(locale.t(TextKey::ViewerResumed), false, cx);
        } else {
            self.anim_generation = self.anim_generation.wrapping_add(1);
            self.show_toast(locale.t(TextKey::ViewerPaused), false, cx);
        }
        cx.notify();
    }

    fn start_animation_loop(&mut self, cx: &mut Context<Self>) {
        self.anim_generation = self.anim_generation.wrapping_add(1);
        let generation = self.anim_generation;

        let Some(anim) = self
            .current_image
            .as_ref()
            .and_then(|img| img.animation.clone())
        else {
            return;
        };
        if anim.len() < 2 || !self.anim_playing {
            return;
        }

        cx.spawn(async move |this, cx| {
            loop {
                let delay = this
                    .update(cx, |app, _cx| {
                        if !app.anim_playing || app.anim_generation != generation {
                            return None;
                        }
                        if app.show_print_dialog {
                            return Some(Duration::from_millis(120));
                        }
                        let cur_anim = app
                            .current_image
                            .as_ref()
                            .and_then(|img| img.animation.as_ref())?;
                        cur_anim.frame_at(app.anim_frame_idx).map(|f| f.delay)
                    })
                    .ok()
                    .flatten();

                let Some(wait) = delay else {
                    break;
                };
                cx.background_executor().timer(wait).await;

                let keep_going = this.update(cx, |app, cx| {
                    if !app.anim_playing || app.anim_generation != generation {
                        return false;
                    }
                    if app.show_print_dialog {
                        return true;
                    }
                    let Some(cur_anim) = app
                        .current_image
                        .as_ref()
                        .and_then(|img| img.animation.as_ref())
                    else {
                        return false;
                    };
                    if cur_anim.len() < 2 {
                        return false;
                    }
                    app.anim_frame_idx = (app.anim_frame_idx + 1) % cur_anim.len();
                    cx.notify();
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_image_transition(&mut self, dir: i8, cx: &mut Context<Self>) {
        if self.settings.transition_mode == TransitionMode::None {
            self.transition_pending = false;
            self.transition_start = None;
            self.clear_transition_prev(cx);
            return;
        }
        self.transition_pending = true;
        self.transition_start = None;
        self.transition_dir = dir;
    }

    fn step_image(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.mark_active();
        if self.files.is_empty() {
            return;
        }
        let len = self.files.len() as isize;
        let next = if self.settings.loop_navigation {
            (self.current_index as isize + delta).rem_euclid(len) as usize
        } else {
            let candidate = self.current_index as isize + delta;
            if candidate < 0 {
                let locale = self.locale();
                self.show_toast(locale.t(TextKey::ViewerFirstImage), false, cx);
                return;
            }
            if candidate >= len {
                let locale = self.locale();
                self.show_toast(locale.t(TextKey::ViewerLastImage), false, cx);
                return;
            }
            candidate as usize
        };
        if next != self.current_index {
            let dir = if delta >= 0 { 1 } else { -1 };
            self.last_nav_dir = dir;
            self.current_index = next;
            self.rotation_turns = 0;
            self.context_menu_pos = None;
            if self.slideshow_active {
                self.slideshow_last_step = Instant::now();
            }
            self.clear_toast(cx);
            if self.frameless_fit_mode && (self.frameless_hud_visible || self.frameless_hud_hovered)
            {
                self.wake_frameless_hud(cx);
            }
            self.load_current_image(true, Some(dir), cx);
            cx.notify();
        }
    }

    fn jump_to_index(&mut self, target: usize, cx: &mut Context<Self>) {
        self.mark_active();
        if self.files.is_empty() {
            return;
        }
        let clamped = target.min(self.files.len() - 1);
        if clamped != self.current_index {
            let dir = if clamped > self.current_index { 1 } else { -1 };
            self.last_nav_dir = dir;
            self.current_index = clamped;
            self.rotation_turns = 0;
            self.context_menu_pos = None;
            if self.slideshow_active {
                self.slideshow_last_step = Instant::now();
            }
            self.clear_toast(cx);
            if self.frameless_fit_mode && (self.frameless_hud_visible || self.frameless_hud_hovered)
            {
                self.wake_frameless_hud(cx);
            }
            self.load_current_image(true, Some(dir), cx);
            cx.notify();
        }
    }

    /// 打开单张图片对话框（选择后自动加载同文件夹内的全部受支持图片）。
    fn open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let locale = self.locale();
        let title = locale.t(TextKey::CommonOpenImage);
        let filter = locale.t(TextKey::ViewerSupportedImages);
        let exts = scanner::supported_extensions();
        let task = cx.background_executor().spawn(async move {
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter(filter, &exts)
                .pick_file()
        });

        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = task.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                app.open_path(&path, window, cx);
                if app.show_filmstrip {
                    app.start_thumb_watcher(window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 打开文件夹对话框并加载该文件夹内全部受支持图片。
    fn open_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let title = self.locale().t(TextKey::CommonOpenFolder);
        let task = cx
            .background_executor()
            .spawn(async move { rfd::FileDialog::new().set_title(title).pick_folder() });

        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = task.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                app.open_path(&path, window, cx);
                if app.show_filmstrip {
                    app.start_thumb_watcher(window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_slideshow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slideshow_active {
            self.stop_slideshow(window, cx);
        } else {
            self.start_slideshow(window, cx);
        }
    }

    fn start_slideshow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.last_activity = Instant::now();
        let locale = self.locale();
        if self.files.len() <= 1 {
            self.show_toast(locale.t(TextKey::ViewerSlideshowNeedTwo), false, cx);
            return;
        }

        if self.frameless_fit_mode {
            self.exit_frameless_fit(window, cx);
        }
        self.show_info = false;
        self.close_ocr_panel(cx);
        self.close_context_menu(cx);

        self.slideshow_active = true;
        self.slideshow_paused = false;
        self.slideshow_last_step = Instant::now();
        self.chrome_visible = false;
        self.nav_buttons_visible = false;

        if self.settings.slideshow_fullscreen && !window.is_fullscreen() {
            self.slideshow_entered_fullscreen = true;
            window.toggle_fullscreen();
        } else {
            self.slideshow_entered_fullscreen = false;
        }

        if let Some(image) = self.current_image.as_ref() {
            let (img_w, img_h) = self.image_logical_size(image);
            let stage = self.stage_size(window);
            self.viewport_size = stage;
            self.zoom_anim = None;
            self.viewport.reset_fit(img_w, img_h, stage.0, stage.1);
        }

        self.wake_slideshow_hud(cx);
        self.spawn_slideshow_timer(window, cx);
        cx.notify();
    }

    pub(super) fn stop_slideshow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.slideshow_active {
            return;
        }
        self.slideshow_active = false;
        self.slideshow_paused = false;
        self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
        self.slideshow_hud_visible = false;
        self.slideshow_hud_hovered = false;
        self.slideshow_hud_timer_active = false;
        self.slideshow_hud_fade.snap(0.0);

        if self.slideshow_entered_fullscreen {
            self.slideshow_entered_fullscreen = false;
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        }
        if !self.settings.toolbar_disabled() && !self.frameless_fit_mode {
            self.wake_chrome(cx);
        }
        cx.notify();
    }

    pub(super) fn toggle_slideshow_pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.slideshow_active {
            return;
        }
        self.slideshow_paused = !self.slideshow_paused;
        if self.slideshow_paused {
            self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
        } else {
            self.slideshow_last_step = Instant::now();
            self.spawn_slideshow_timer(window, cx);
        }
        cx.notify();
    }

    fn spawn_slideshow_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
        let generation = self.slideshow_generation;

        cx.spawn_in(window, async move |this, cx| {
            loop {
                let wait = this
                    .update(cx, |app, _| {
                        if !app.slideshow_active
                            || app.slideshow_paused
                            || app.slideshow_generation != generation
                        {
                            return None;
                        }
                        let interval = app.settings.slideshow_interval();
                        let elapsed = app.slideshow_last_step.elapsed();
                        Some(interval.saturating_sub(elapsed))
                    })
                    .ok()
                    .flatten();
                let Some(wait) = wait else {
                    break;
                };
                if !wait.is_zero() {
                    cx.background_executor().timer(wait).await;
                    continue;
                }
                let keep_going = this.update_in(cx, |app, window, cx| {
                    if !app.slideshow_active
                        || app.slideshow_paused
                        || app.slideshow_generation != generation
                    {
                        return false;
                    }
                    if app.files.len() <= 1 {
                        app.stop_slideshow(window, cx);
                        return false;
                    }
                    if !app.settings.loop_navigation && app.current_index + 1 >= app.files.len() {
                        app.stop_slideshow(window, cx);
                        return false;
                    }
                    app.slideshow_last_step = Instant::now();
                    app.step_image(1, cx);
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn wake_slideshow_hud(&mut self, cx: &mut Context<Self>) {
        if !self.slideshow_active {
            return;
        }
        self.last_activity = Instant::now();
        let was_hidden = !self.slideshow_hud_visible;
        self.slideshow_hud_visible = true;
        if was_hidden {
            cx.notify();
        }
        if self.slideshow_hud_timer_active {
            return;
        }
        self.slideshow_hud_timer_active = true;
        cx.spawn(async move |this, cx| {
            const HUD_IDLE_TIMEOUT: Duration = Duration::from_millis(2400);
            loop {
                let remaining = this
                    .update(cx, |app, cx| {
                        if !app.slideshow_active {
                            app.slideshow_hud_visible = false;
                            app.slideshow_hud_timer_active = false;
                            return None;
                        }
                        if app.slideshow_hud_hovered || app.has_modal_dialog() {
                            app.last_activity = Instant::now();
                            return Some(Duration::from_millis(350));
                        }
                        let elapsed = app.last_activity.elapsed();
                        if elapsed >= HUD_IDLE_TIMEOUT {
                            app.slideshow_hud_visible = false;
                            app.slideshow_hud_timer_active = false;
                            app.chrome_wake_anchor = app.last_mouse_pos;
                            cx.notify();
                            None
                        } else {
                            Some(HUD_IDLE_TIMEOUT - elapsed)
                        }
                    })
                    .ok()
                    .flatten();
                let Some(wait) = remaining else {
                    break;
                };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    pub(super) fn set_slideshow_hud_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.slideshow_hud_hovered = hovered;
        if hovered {
            self.last_activity = Instant::now();
            self.wake_slideshow_hud(cx);
        }
    }

    /// 非破坏性水平或垂直镜像翻转当前查看画面（右键菜单与 `Shift+H` / `Shift+V`）。
    pub(super) fn flip_current(&mut self, horizontal: bool, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.current_image.as_ref().cloned() else {
            return;
        };
        let flipped = Arc::new(image.flipped(horizontal));
        self.upgraded_from_proxy = None;
        self.full_res_loading_gen = None;
        let restart_anim = flipped.is_animated() && self.anim_playing;
        let old = self.current_image.replace(flipped);
        self.drop_current_texture_if_replaced(old, self.current_image.as_ref(), cx);
        self.flush_evicted_textures(cx);
        self.on_image_changed_for_ocr(cx);
        if restart_anim {
            self.start_animation_loop(cx);
        }
        cx.notify();
    }

    fn rotate_current(&mut self, direction: Rotation, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.current_image.as_ref().cloned() else {
            return;
        };
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };

        let next_turns = match direction {
            Rotation::Cw90 => (self.rotation_turns + 1) % 4,
            Rotation::Ccw90 => (self.rotation_turns + 3) % 4,
        };
        let base_for_rotate = self.upgraded_from_proxy.take().unwrap_or(image);
        let rotated = self
            .cache
            .get_or_rotate(&path, &base_for_rotate, next_turns, direction);
        self.rotation_turns = next_turns;

        self.zoom_anim = None;
        let (orig_w, orig_h) = self.image_logical_size(&rotated);
        let stage_size = self.stage_size(window);
        if self.frameless_fit_mode {
            let (budget_w, budget_h) = self
                .frameless_budget_size
                .or(self.pre_frameless_size)
                .unwrap_or(stage_size);
            let (target_w, target_h) =
                Viewport::frameless_window_size(orig_w, orig_h, budget_w, budget_h);
            self.apply_window_bounds(
                target_w,
                target_h,
                false,
                false,
                viewport_input::FramelessBoundsMode::ResizeInPlace,
                window,
                cx,
            );
            self.viewport_size = (target_w, target_h);
            self.viewport.reset_fit(orig_w, orig_h, target_w, target_h);
        } else {
            self.viewport_size = stage_size;
            self.viewport
                .reset_fit(orig_w, orig_h, stage_size.0, stage_size.1);
        }
        self.full_res_loading_gen = None;
        if let Some(meta) = self.metadata.as_mut() {
            meta.width = rotated.orig_width;
            meta.height = rotated.orig_height;
        }
        let restart_anim = rotated.is_animated() && self.anim_playing;
        let old = self.current_image.replace(rotated);
        self.drop_current_texture_if_replaced(old, self.current_image.as_ref(), cx);
        self.flush_evicted_textures(cx);
        self.on_image_changed_for_ocr(cx);
        if restart_anim {
            self.start_animation_loop(cx);
        }
        window.refresh();
        cx.notify();
    }

    /// 在后台线程解析完整 RGBA 图像（若当前是显示代理，则重新完整解码并应用旋转）。
    pub(super) fn resolve_full_image_rgba(
        image: Arc<DecodedImage>,
        path: Option<PathBuf>,
        rotation_turns: u8,
    ) -> Option<image::RgbaImage> {
        if !image.is_proxy {
            return Some(image.to_rgba_image());
        }
        let path = path?;
        let mut full = decoder::decode_file_full(&path).ok()?;
        let turns = rotation_turns % 4;
        for _ in 0..turns {
            full = full.rotated(Rotation::Cw90);
        }
        Some(full.to_rgba_image())
    }

    fn copy_current_to_clipboard(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.clipboard_copying {
            return;
        }
        let Some(image) = self.current_image.as_ref().cloned() else {
            return;
        };
        let path = self.files.get(self.current_index).cloned();
        let rotation_turns = self.rotation_turns;
        self.clipboard_copying = true;

        let task = cx.background_executor().spawn(async move {
            let Some(rgba) = Self::resolve_full_image_rgba(image, path, rotation_turns) else {
                return Ok(false);
            };
            let img_data = ImageData {
                width: rgba.width() as usize,
                height: rgba.height() as usize,
                bytes: Cow::Borrowed(rgba.as_raw()),
            };
            Clipboard::new()
                .and_then(|mut cb| cb.set_image(img_data))
                .map(|()| true)
                .map_err(|err| err.to_string())
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.clipboard_copying = false;
                let locale = app.locale();
                match result {
                    Ok(true) => app.show_toast(locale.t(TextKey::CommonImageCopied), false, cx),
                    Ok(false) => app.show_toast(
                        locale.t(TextKey::ViewerLoadFullForClipboardFailed),
                        true,
                        cx,
                    ),
                    Err(err) => {
                        log::warn!("复制图片到剪贴板失败: {err}");
                        let msg = locale.fmt_clipboard_unavailable(&err);
                        app.show_toast(msg, true, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn copy_current_path_to_clipboard(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let path_str = path.to_string_lossy().into_owned();
        let locale = self.locale();
        match Clipboard::new().and_then(|mut cb| cb.set_text(path_str)) {
            Ok(()) => self.show_toast(locale.t(TextKey::CommonFilePathCopied), false, cx),
            Err(err) => {
                log::warn!("复制文件路径到剪贴板失败: {err}");
                let msg = locale.fmt_clipboard_unavailable(&err);
                self.show_toast(msg, true, cx);
            }
        }
    }

    fn trigger_directional_preload(&self) {
        if self.files.len() <= 1 {
            return;
        }
        self.preloader
            .schedule_around_dir(&self.files, self.current_index, self.last_nav_dir);
    }

    fn ensure_metadata_details_loaded(&mut self) {
        if let (Some(path), Some(meta)) =
            (self.files.get(self.current_index), self.metadata.as_mut())
        {
            meta.load_details(path);
        }
    }
}

/// 打印/导出「自选」列表每页渲染上限（防止数千张图的目录一次性构建过多节点）。
pub(super) const PICKER_PAGE_SIZE: usize = 200;

/// 计算分页器的 `(clamped_page, total_pages, start_idx, end_idx)`。
#[must_use]
pub(super) fn picker_page_range(
    total_items: usize,
    requested_page: usize,
    page_size: usize,
) -> (usize, usize, usize, usize) {
    let per_page = page_size.max(1);
    if total_items == 0 {
        return (0, 1, 0, 0);
    }
    let total_pages = total_items.div_ceil(per_page);
    let page = requested_page.min(total_pages - 1);
    let start = page * per_page;
    let end = (start + per_page).min(total_items);
    (page, total_pages, start, end)
}

/// 删除 `removed_idx` 后同步平移有序选中下标集合（移除被删项并令其后下标减 1）。
#[must_use]
pub(super) fn shift_selection_after_remove(
    selected: &BTreeSet<usize>,
    removed_idx: usize,
) -> BTreeSet<usize> {
    selected
        .iter()
        .copied()
        .filter_map(|idx| match idx.cmp(&removed_idx) {
            std::cmp::Ordering::Less => Some(idx),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(idx - 1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_selection_after_remove_drops_deleted_and_shifts_trailing() {
        let selected: BTreeSet<usize> = [0, 2, 3, 5].into_iter().collect();
        assert_eq!(
            shift_selection_after_remove(&selected, 2),
            [0, 2, 4].into_iter().collect()
        );
        assert_eq!(
            shift_selection_after_remove(&selected, 0),
            [1, 2, 4].into_iter().collect()
        );
        assert_eq!(shift_selection_after_remove(&selected, 10), selected);
    }

    #[test]
    fn picker_page_range_clamps_bounds_and_slices_large_lists() {
        assert_eq!(picker_page_range(0, 3, 200), (0, 1, 0, 0));
        assert_eq!(picker_page_range(120, 0, 200), (0, 1, 0, 120));
        assert_eq!(picker_page_range(550, 0, 200), (0, 3, 0, 200));
        assert_eq!(picker_page_range(550, 1, 200), (1, 3, 200, 400));
        assert_eq!(picker_page_range(550, 99, 200), (2, 3, 400, 550));
    }
}
