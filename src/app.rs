//! ViewRS 主界面视图与交互控制器（v0.2.14 修复打印/缩放抖动/Toast 自动消失/左上角图标）。
//!
//! 采用干净克制的 Gemini 极简设计语言：深色主题（`#131314` 画布、`#1E1F20` 悬浮栏、
//! `#2F3133` 1px 细边框、`#8AB4F8` 柔和蓝强调色）与浅色主题（`#F8F9FA` 画布、`#FFFFFF` 悬浮栏、
//! `#DADCE0` 1px 细边框、`#1A73E8` 强调色）。支持静置自动淡出、底部极简进度条、
//! 幻灯片播放（F5 每 3 秒自动翻图）、`rfd` 打开文件与文件夹、拖放文件/文件夹、
//! 光标中心滚轮缩放、左键拖拽平移、旋转缓存、EXIF 信息浮层、剪贴板复制与回收站删除。

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arboard::{Clipboard, ImageData};
use gpui::{
    AnyElement, AnyView, App, AppContext, Bounds, Context, Div, ElementId, ElementInputHandler,
    EntityInputHandler, ExternalPaths, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, UTF16Selection, Window, WindowControlArea,
    canvas as gpui_canvas, div, img, px, rgb, svg,
};

use crate::actions::{
    ActualSize, CopyImage, Escape, FirstImage, FitWindow, LastImage, NextImage, OpenAssociations,
    OpenEditor, OpenExport, OpenFile, OpenFolder, PrevImage, PrintImage, RotateCcw, RotateCw,
    ToggleAnimation, ToggleCheckerboard, ToggleFilmstrip, ToggleFitOrActual, ToggleFullscreen,
    ToggleInfo, ToggleSlideshow, ToggleTheme, TrashImage, ZoomIn, ZoomOut,
};
use crate::associations::{self, ExtensionStatus};
use crate::cache::{ImageCache, Preloader, THUMBNAIL_MAX_EDGE, ThumbnailCache, ThumbnailLoader};
use crate::decoder::{self, DecodedImage, Rotation};
use crate::editor::{
    self, CropAspect, CropRect, EditAdjustments, ExportFormat, ExportSettings, ResizePreset,
};
use crate::metadata::{ImageMetadata, open_map_url};
use crate::print;
use crate::scanner;
use crate::settings::{
    self, AppSettings, FULLSCREEN_HIDE_OPTIONS, NAV_BUTTONS_HIDE_OPTIONS,
    SLIDESHOW_INTERVAL_OPTIONS, TransitionMode, WHEEL_ZOOM_OPTIONS,
};
use crate::updater::{self, UpdateInfo};
use crate::viewer::{Viewport, ZOOM_STEP};

/// 返回指定切图过渡模式的动画时长（毫秒）。
fn transition_duration_ms(mode: TransitionMode) -> f32 {
    match mode {
        TransitionMode::None => 0.0,
        TransitionMode::Fade => 220.0,
        TransitionMode::Slide => 260.0,
        TransitionMode::Zoom => 240.0,
    }
}

/// 切图过渡期间暂存的上一张图像快照（用于旧图滑出 / 交叉淡出）。
struct TransitionPrev {
    image: Arc<DecodedImage>,
    draw_w: f32,
    draw_h: f32,
    pan_x: f32,
    pan_y: f32,
    frame_id_seed: usize,
}
/// 普通提示自动消失时长。
const TOAST_INFO_DURATION: Duration = Duration::from_millis(2800);
/// 错误提示自动消失时长。
const TOAST_ERROR_DURATION: Duration = Duration::from_millis(4500);

/// 视觉主题模式（Gemini 极简哑光双主题）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    /// 深色护眼画布（默认 `#131314`）。
    #[default]
    Dark,
    /// 浅色简洁画布（`#F8F9FA`）。
    Light,
}

#[derive(Clone, Copy)]
struct ThemePalette {
    canvas_bg: u32,
    surface_bg: u32,
    border_color: u32,
    hover_bg: u32,
    active_bg: u32,
    text_primary: u32,
    text_muted: u32,
    accent: u32,
    track_bg: u32,
    checker_bg: u32,
}

impl ThemeMode {
    fn palette(self) -> ThemePalette {
        match self {
            Self::Dark => ThemePalette {
                canvas_bg: 0x131314,
                surface_bg: 0x1e1f20,
                border_color: 0x2f3133,
                hover_bg: 0x2b2d30,
                active_bg: 0x28354a,
                text_primary: 0xe3e3e3,
                text_muted: 0x9aa0a6,
                accent: 0x8ab4f8,
                track_bg: 0x2f3133,
                checker_bg: 0x232528,
            },
            Self::Light => ThemePalette {
                canvas_bg: 0xf8f9fa,
                surface_bg: 0xffffff,
                border_color: 0xdadce0,
                hover_bg: 0xf0f4f9,
                active_bg: 0xe8f0fe,
                text_primary: 0x1f1f1f,
                text_muted: 0x5f6368,
                accent: 0x1a73e8,
                track_bg: 0xdadce0,
                checker_bg: 0xe8eaed,
            },
        }
    }

    fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// ViewRS 根视图状态。
#[derive(Clone, Copy, Debug)]
enum CropDragMode {
    Draw {
        start_x: f32,
        start_y: f32,
    },
    Move {
        start_x: f32,
        start_y: f32,
        orig: CropRect,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SettingsTab {
    #[default]
    Appearance,
    Browsing,
    Associations,
    About,
}

pub struct ViewRsApp {
    focus_handle: FocusHandle,
    files: Vec<PathBuf>,
    current_index: usize,
    rotation_turns: u8,
    current_image: Option<Arc<DecodedImage>>,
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
    show_checkerboard: bool,
    show_filmstrip: bool,
    slideshow_active: bool,
    slideshow_generation: u64,
    chrome_visible: bool,
    nav_buttons_visible: bool,
    nav_hide_timer_active: bool,
    transition_pending: bool,
    transition_start: Option<Instant>,
    transition_dir: i8,
    transition_prev: Option<TransitionPrev>,
    last_activity: Instant,
    is_dragging: bool,
    last_mouse_pos: Option<Point<Pixels>>,
    viewport_size: (f32, f32),
    toast: Option<String>,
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
    anim_playing: bool,
    anim_frame_idx: usize,
    anim_generation: u64,
    available_update: Option<UpdateInfo>,
    show_update_dialog: bool,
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
    export_submitting: bool,
    export_from_editor: bool,
    show_editor_dialog: bool,
    editor_base_rgba: Option<Arc<image::RgbaImage>>,
    editor_edits: EditAdjustments,
    editor_preview: Option<Arc<RenderImage>>,
    editor_crop_drag: Option<CropDragMode>,
    editor_saving: bool,
    show_assoc_dialog: bool,
    assoc_loading: bool,
    assoc_applying: bool,
    assoc_items: Vec<ExtensionStatus>,
    assoc_selected: BTreeSet<String>,
    assoc_notice: Option<String>,
    assoc_last_refreshed: Option<Instant>,
    show_trash_confirm: bool,
    show_rename_dialog: bool,
    rename_focus: FocusHandle,
    rename_stem: String,
    rename_ext: String,
    rename_cursor: usize,
    rename_select_all: bool,
    rename_marked_range: Option<Range<usize>>,
    rename_error: Option<String>,
    settings: AppSettings,
    settings_tab: SettingsTab,
    load_generation: u64,
    full_res_loading_gen: Option<u64>,
    last_nav_dir: i8,
}

impl Focusable for ViewRsApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ViewRsApp {
    /// 创建主视图，可选传入启动时命令行指定的图片或目录路径。
    pub fn new(initial_path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cache = ImageCache::default();
        let preloader = Preloader::new(cache.clone());
        let thumbs = ThumbnailCache::default();
        let thumb_loader = ThumbnailLoader::new(thumbs.clone(), cache.clone());
        let last_thumb_revision = thumbs.revision();
        let focus_handle = cx.focus_handle();
        let rename_focus = cx.focus_handle();
        let viewport_size = current_viewport_size(window);
        let settings = settings::load_settings();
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
            show_checkerboard: settings.show_checkerboard,
            show_filmstrip: settings.show_filmstrip,
            slideshow_active: false,
            slideshow_generation: 0,
            chrome_visible: true,
            nav_buttons_visible: settings.nav_buttons_hide_secs == 0,
            nav_hide_timer_active: false,
            transition_pending: false,
            transition_start: None,
            transition_dir: 0,
            transition_prev: None,
            last_activity: Instant::now(),
            is_dragging: false,
            last_mouse_pos: None,
            viewport_size,
            toast: None,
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
            anim_playing: settings.anim_auto_play,
            anim_frame_idx: 0,
            anim_generation: 0,
            available_update: None,
            show_update_dialog: false,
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
            export_submitting: false,
            export_from_editor: false,
            show_editor_dialog: false,
            editor_base_rgba: None,
            editor_edits: EditAdjustments::default(),
            editor_preview: None,
            editor_crop_drag: None,
            editor_saving: false,
            show_assoc_dialog: false,
            assoc_loading: false,
            assoc_applying: false,
            assoc_items: Vec::new(),
            assoc_selected: BTreeSet::new(),
            assoc_notice: None,
            assoc_last_refreshed: None,
            show_trash_confirm: false,
            show_rename_dialog: false,
            rename_focus,
            rename_stem: String::new(),
            rename_ext: String::new(),
            rename_cursor: 0,
            rename_select_all: false,
            rename_marked_range: None,
            rename_error: None,
            settings,
            settings_tab: SettingsTab::Appearance,
            load_generation: 0,
            full_res_loading_gen: None,
            last_nav_dir: 1,
        };

        if updater::consume_just_upgraded_version().is_some() {
            app.show_whats_new = true;
        }
        if let Some(path) = initial_path {
            app.open_path(&path, window, cx);
        }
        app.schedule_auto_update_check(cx);

        window.focus(&app.focus_handle, cx);
        app
    }

    /// 打开指定图片或文件夹路径。
    ///
    /// - 传入单张图片时：自动扫描其所在文件夹内的全部受支持图片，按自然序排列并定位到该图。
    /// - 传入文件夹时：直接加载该文件夹内全部受支持图片并显示第 1 张。
    pub fn open_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.viewport_size = current_viewport_size(window);
        match scanner::scan_directory(path) {
            Ok((files, index)) => {
                self.files = files;
                self.current_index = index;
                self.rotation_turns = 0;
                self.clear_toast(cx);
                self.mark_active();
                self.load_current_image(true, None, cx);
                if self.show_filmstrip {
                    self.thumb_loader.schedule(&self.files, self.current_index);
                }
            }
            Err(err) => {
                self.show_toast(format!("扫描目录失败：{err}"), true, cx);
            }
        }
    }

    fn stage_size(&self, window: &Window) -> (f32, f32) {
        let size = window.viewport_size();
        if window.is_fullscreen() {
            return (
                f32::from(size.width).max(1.0),
                f32::from(size.height).max(1.0),
            );
        }
        let top_inset = 52.0;
        let bottom_inset = if !self.files.is_empty() {
            if self.show_filmstrip && self.files.len() >= 2 {
                104.0
            } else {
                40.0
            }
        } else {
            0.0
        };
        (
            f32::from(size.width).max(1.0),
            (f32::from(size.height) - top_inset - bottom_inset).max(1.0),
        )
    }

    fn mark_active(&mut self) {
        self.last_activity = Instant::now();
        self.chrome_visible = true;
    }

    fn clear_toast(&mut self, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        if self.toast.take().is_some() {
            cx.notify();
        }
    }

    fn show_toast(&mut self, message: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        let raw = message.into();
        let cleaned = sanitize_toast_message(&raw);
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        let duration = if is_error {
            TOAST_ERROR_DURATION
        } else {
            TOAST_INFO_DURATION
        };
        self.toast = Some(cleaned);
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |app, cx| {
                if app.toast_seq == seq {
                    app.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_thumb_watcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.files.len() <= 1 || self.thumbs.loaded_count_for(&self.files) >= self.files.len() {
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
                    app.thumbs.loaded_count_for(&app.files) < app.files.len()
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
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

    fn flush_evicted_textures(&self, cx: &mut Context<Self>) {
        for evicted in self.cache.drain_evicted() {
            let kept_by_current = self
                .current_image
                .as_ref()
                .is_some_and(|cur| Arc::ptr_eq(&evicted, cur));
            let kept_by_prev = self
                .transition_prev
                .as_ref()
                .is_some_and(|prev| Arc::ptr_eq(&evicted, &prev.image));
            if !kept_by_current && !kept_by_prev {
                Self::drop_decoded_textures(&evicted, cx);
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
            let draw_w = image.orig_width as f32 * self.viewport.zoom();
            let draw_h = image.orig_height as f32 * self.viewport.zoom();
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
            self.viewport.reset_fit(
                decoded.orig_width as f32,
                decoded.orig_height as f32,
                self.viewport_size.0,
                self.viewport_size.1,
            );
        }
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
        self.drop_current_texture_if_replaced(old, self.current_image.as_ref(), cx);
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
        self.trigger_directional_preload();
    }

    fn apply_load_error(&mut self, err: &decoder::DecodeError, cx: &mut Context<Self>) {
        let old = self.current_image.take();
        self.drop_current_texture_if_replaced(old, None, cx);
        self.flush_evicted_textures(cx);
        self.metadata = None;
        self.anim_generation = self.anim_generation.wrapping_add(1);
        self.anim_frame_idx = 0;
        self.show_toast(err.to_string(), true, cx);
    }

    fn load_current_image(
        &mut self,
        reset_viewport: bool,
        transition_dir: Option<i8>,
        cx: &mut Context<Self>,
    ) {
        self.load_generation = self.load_generation.wrapping_add(1);
        self.full_res_loading_gen = None;
        let generation = self.load_generation;

        let Some(path) = self.files.get(self.current_index).cloned() else {
            let old = self.current_image.take();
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

        // 2) 首次开图（画布尚无图）：同步快速解码，避免首帧空白闪烁。
        if self.current_image.is_none() {
            match self.cache.get_or_decode(&path) {
                Ok(decoded) => {
                    self.apply_loaded_image(path, decoded, reset_viewport, transition_dir, cx);
                }
                Err(err) => self.apply_load_error(&err, cx),
            }
            return;
        }

        // 3) 浏览翻图未命中缓存：交由后台线程异步解码，绝不阻塞主线程与连续翻图；
        //    同时立即调度邻近图预加载，连续快翻时过期请求自动丢弃。
        self.trigger_directional_preload();
        let cache = self.cache.clone();
        let path_for_worker = path.clone();
        let task = cx
            .background_executor()
            .spawn(async move { cache.get_or_decode(&path_for_worker) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.load_generation != generation {
                    app.flush_evicted_textures(cx);
                    return;
                }
                match result {
                    Ok(decoded) => {
                        app.apply_loaded_image(path, decoded, reset_viewport, transition_dir, cx);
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
        if self.anim_playing {
            self.start_animation_loop(cx);
            self.show_toast("已继续播放动图", false, cx);
        } else {
            self.anim_generation = self.anim_generation.wrapping_add(1);
            self.show_toast("已暂停动图播放", false, cx);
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
                self.show_toast("已是第一张", false, cx);
                return;
            }
            if candidate >= len {
                self.show_toast("已是最后一张", false, cx);
                return;
            }
            candidate as usize
        };
        if next != self.current_index {
            let dir = if delta >= 0 { 1 } else { -1 };
            self.last_nav_dir = dir;
            self.current_index = next;
            self.rotation_turns = 0;
            self.clear_toast(cx);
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
            self.clear_toast(cx);
            self.load_current_image(true, Some(dir), cx);
            cx.notify();
        }
    }

    /// 打开单张图片对话框（选择后自动加载同文件夹内的全部受支持图片）。
    fn open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        let exts = scanner::supported_extensions();
        let task = cx.background_executor().spawn(async move {
            rfd::FileDialog::new()
                .set_title("打开图片")
                .add_filter("受支持的图片", &exts)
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
        let task = cx
            .background_executor()
            .spawn(async move { rfd::FileDialog::new().set_title("打开文件夹").pick_folder() });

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
        self.mark_active();
        if self.files.len() <= 1 {
            self.show_toast("至少需要 2 张图片才能播放幻灯片", false, cx);
            return;
        }
        self.slideshow_active = !self.slideshow_active;
        self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
        let generation = self.slideshow_generation;

        if self.slideshow_active {
            let secs = self.settings.slideshow_interval_secs;
            self.show_toast(
                format!("已开始幻灯片播放（每 {secs} 秒自动切换，按 F5 或 Esc 停止）"),
                false,
                cx,
            );
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    let wait = this
                        .update(cx, |app, _| app.settings.slideshow_interval())
                        .unwrap_or(Duration::from_secs(3));
                    cx.background_executor().timer(wait).await;
                    let keep_going = this.update(cx, |app, cx| {
                        if !app.slideshow_active || app.slideshow_generation != generation {
                            return false;
                        }
                        if app.files.len() > 1 {
                            if !app.settings.loop_navigation
                                && app.current_index + 1 >= app.files.len()
                            {
                                app.slideshow_active = false;
                                app.show_toast("幻灯片已播放完毕", false, cx);
                                cx.notify();
                                return false;
                            }
                            app.step_image(1, cx);
                        }
                        true
                    });
                    if !matches!(keep_going, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        } else {
            self.show_toast("已暂停幻灯片播放", false, cx);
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
        let rotated = self
            .cache
            .get_or_rotate(&path, &image, next_turns, direction);
        self.rotation_turns = next_turns;

        // 旋转后重新测量实际可用画布尺寸，确保交换宽高后的自适应缩放与居中准确。
        let stage_size = self.stage_size(window);
        self.viewport_size = stage_size;
        self.viewport.reset_fit(
            rotated.orig_width as f32,
            rotated.orig_height as f32,
            stage_size.0,
            stage_size.1,
        );
        self.full_res_loading_gen = None;
        if let Some(meta) = self.metadata.as_mut() {
            meta.width = rotated.orig_width;
            meta.height = rotated.orig_height;
        }
        let restart_anim = rotated.is_animated() && self.anim_playing;
        let old = self.current_image.replace(rotated);
        self.drop_current_texture_if_replaced(old, self.current_image.as_ref(), cx);
        self.flush_evicted_textures(cx);
        if restart_anim {
            self.start_animation_loop(cx);
        }
        self.show_toast(
            match direction {
                Rotation::Cw90 => "已顺时针旋转 90°",
                Rotation::Ccw90 => "已逆时针旋转 90°",
            },
            false,
            cx,
        );
        window.refresh();
        cx.notify();
    }

    fn load_current_full_image(&self) -> Option<Arc<DecodedImage>> {
        let image = self.current_image.as_ref()?;
        if !image.is_proxy {
            return Some(Arc::clone(image));
        }
        let path = self.files.get(self.current_index)?;
        let mut full = decoder::decode_file_full(path).ok()?;
        let turns = self.rotation_turns % 4;
        for _ in 0..turns {
            full = full.rotated(Rotation::Cw90);
        }
        Some(Arc::new(full))
    }

    fn copy_current_to_clipboard(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.load_current_full_image() else {
            return;
        };
        let rgba = image.to_rgba_image();
        let bytes = rgba.as_raw();
        let img_data = ImageData {
            width: image.width as usize,
            height: image.height as usize,
            bytes: Cow::Borrowed(bytes),
        };
        match Clipboard::new().and_then(|mut cb| cb.set_image(img_data)) {
            Ok(()) => self.show_toast("已复制图片到剪贴板", false, cx),
            Err(err) => {
                log::warn!("复制图片到剪贴板失败: {err}");
                self.show_toast(format!("剪贴板暂不可用：{err}"), true, cx);
            }
        }
    }

    fn print_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn close_print_dialog(&mut self, cx: &mut Context<Self>) {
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
            self.show_toast("请至少选择 1 张图片", true, cx);
            return;
        }
        let jobs: Vec<(usize, PathBuf)> = indices
            .into_iter()
            .filter_map(|i| self.files.get(i).cloned().map(|p| (i, p)))
            .collect();
        let current_idx = self.current_index;
        let current_img = self.load_current_full_image();
        let cache = self.cache.clone();
        let settings = self.print_settings.clone();
        self.print_submitting = true;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let mut images = Vec::with_capacity(jobs.len());
            for (idx, path) in jobs {
                if idx == current_idx
                    && let Some(ref cur) = current_img
                {
                    images.push(Arc::clone(cur));
                    continue;
                }
                match cache.get_or_decode(&path) {
                    Ok(decoded) => images.push(decoded),
                    Err(err) => {
                        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("图片");
                        return Err(print::PrintError::CommandFailed(format!(
                            "读取「{name}」失败：{err}"
                        )));
                    }
                }
            }
            print::print_images_with_settings(&images, &settings)
        });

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

    fn trash_current(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.files.get(self.current_index).is_none() {
            return;
        }
        self.show_trash_confirm = true;
        cx.notify();
    }

    fn close_trash_confirm(&mut self, cx: &mut Context<Self>) {
        self.show_trash_confirm = false;
        cx.notify();
    }

    fn confirm_trash_current(&mut self, cx: &mut Context<Self>) {
        self.show_trash_confirm = false;
        self.mark_active();
        let Some(path) = self.files.get(self.current_index).cloned() else {
            cx.notify();
            return;
        };
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("图片")
            .to_owned();

        match trash::delete(&path) {
            Ok(()) => {
                self.cache.invalidate_path(&path);
                self.thumbs.invalidate_path(&path);
                self.files.remove(self.current_index);
                self.rotation_turns = 0;
                if self.files.is_empty() {
                    self.slideshow_active = false;
                    self.current_index = 0;
                    self.current_image = None;
                    self.metadata = None;
                } else {
                    if self.current_index >= self.files.len() {
                        self.current_index = self.files.len() - 1;
                    }
                    self.load_current_image(true, None, cx);
                }
                self.show_toast(
                    format!("已将「{name}」移入系统回收站，可在回收站中还原"),
                    false,
                    cx,
                );
            }
            Err(err) => {
                self.show_toast(format!("移入回收站失败：{err}"), true, cx);
            }
        }
        cx.notify();
    }

    fn open_rename_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        self.show_update_dialog = false;
        self.rename_cursor = stem.len();
        self.rename_stem = stem;
        self.rename_ext = ext;
        self.rename_select_all = true;
        self.rename_marked_range = None;
        self.rename_error = None;
        self.show_rename_dialog = true;
        window.focus(&self.rename_focus, cx);
        cx.notify();
    }

    fn close_rename_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_rename_dialog = false;
        self.rename_marked_range = None;
        self.rename_error = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old_path) = self.files.get(self.current_index).cloned() else {
            self.close_rename_dialog(window, cx);
            return;
        };
        let trimmed = self.rename_stem.trim();
        if trimmed.is_empty() {
            self.rename_error = Some("文件名不能为空".to_owned());
            cx.notify();
            return;
        }
        if trimmed.chars().any(|c| {
            matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        }) || trimmed.ends_with('.')
        {
            self.rename_error = Some("文件名不能包含非法字符或以小数点结尾".to_owned());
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
            self.rename_error = Some("当前目录已存在同名文件".to_owned());
            cx.notify();
            return;
        }
        if let Err(err) = std::fs::rename(&old_path, &new_path) {
            self.rename_error = Some(format!("重命名失败：{err}"));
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
        self.show_toast(format!("已重命名为：{new_file_name}"), false, cx);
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

        if key == "escape" {
            self.close_rename_dialog(window, cx);
            return;
        }
        if key == "enter" {
            if self.rename_marked_range.is_none() {
                self.confirm_rename(window, cx);
            }
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("a") {
            self.rename_select_all = true;
            self.rename_cursor = self.rename_stem.len();
            cx.notify();
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("c") {
            if let Ok(mut cb) = Clipboard::new() {
                let _ = cb.set_text(self.rename_stem.clone());
            }
            return;
        }
        if cmd_or_ctrl && key.eq_ignore_ascii_case("v") {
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
        match key {
            "backspace" => {
                if self.rename_select_all {
                    self.rename_stem.clear();
                    self.rename_cursor = 0;
                    self.rename_select_all = false;
                } else if self.rename_cursor > 0 {
                    let prev = prev_char_boundary(&self.rename_stem, self.rename_cursor);
                    self.rename_stem.drain(prev..self.rename_cursor);
                    self.rename_cursor = prev;
                }
                self.rename_error = None;
                cx.notify();
            }
            "delete" => {
                if self.rename_select_all {
                    self.rename_stem.clear();
                    self.rename_cursor = 0;
                    self.rename_select_all = false;
                } else if self.rename_cursor < self.rename_stem.len() {
                    let next = next_char_boundary(&self.rename_stem, self.rename_cursor);
                    self.rename_stem.drain(self.rename_cursor..next);
                }
                self.rename_error = None;
                cx.notify();
            }
            "left" => {
                if self.rename_select_all {
                    self.rename_select_all = false;
                    self.rename_cursor = 0;
                } else {
                    self.rename_cursor = prev_char_boundary(&self.rename_stem, self.rename_cursor);
                }
                cx.notify();
            }
            "right" => {
                if self.rename_select_all {
                    self.rename_select_all = false;
                    self.rename_cursor = self.rename_stem.len();
                } else {
                    self.rename_cursor = next_char_boundary(&self.rename_stem, self.rename_cursor);
                }
                cx.notify();
            }
            "home" => {
                self.rename_select_all = false;
                self.rename_cursor = 0;
                cx.notify();
            }
            "end" => {
                self.rename_select_all = false;
                self.rename_cursor = self.rename_stem.len();
                cx.notify();
            }
            _ => {}
        }
    }

    fn rename_insert_text(&mut self, text: &str) {
        if self.rename_select_all {
            self.rename_stem.clear();
            self.rename_cursor = 0;
            self.rename_select_all = false;
        }
        let pos = self.rename_cursor.min(self.rename_stem.len());
        self.rename_stem.insert_str(pos, text);
        self.rename_cursor = pos + text.len();
        self.rename_error = None;
    }

    fn render_trash_confirm_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let file_name = self
            .files
            .get(self.current_index)
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("当前图片")
            .to_owned();

        div()
            .id("trash-confirm-backdrop")
            .absolute()
            .inset_0()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("trash-confirm-panel")
                    .w(px(400.0))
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
                                    .child("移入回收站"),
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
                            .child(format!("确定将「{file_name}」移入系统回收站？")),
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
                                    .child("取消"),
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
                                    .child("移入回收站"),
                            ),
                    ),
            )
    }

    fn render_rename_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let primary_fg = match self.theme {
            ThemeMode::Dark => 0x131314,
            ThemeMode::Light => 0xffffff,
        };
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let focus = self.rename_focus.clone();
        let entity = cx.entity();
        let cursor = self.rename_cursor.min(self.rename_stem.len());
        let before = self.rename_stem[..cursor].to_owned();
        let after = self.rename_stem[cursor..].to_owned();
        let select_all = self.rename_select_all && !self.rename_stem.is_empty();

        let text_display = if select_all {
            div().flex().items_center().min_w_0().child(
                div()
                    .px(px(2.0))
                    .rounded(px(3.0))
                    .bg(rgb(palette.active_bg))
                    .text_xs()
                    .text_color(rgb(palette.accent))
                    .child(self.rename_stem.clone()),
            )
        } else {
            div()
                .flex()
                .items_center()
                .min_w_0()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .child(before),
                )
                .child(div().w(px(1.5)).h(px(15.0)).bg(rgb(palette.accent)))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .child(after),
                )
        };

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
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.rename_select_all = false;
                    this.rename_cursor = this.rename_stem.len();
                    w.focus(&this.rename_focus, cx);
                    cx.notify();
                }),
            )
            .child(text_display)
            .child(
                gpui_canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            );

        let mut panel = div()
            .id("rename-dialog-panel")
            .w(px(460.0))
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
                            .child("重命名"),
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
                        .child("取消"),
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
                        .child("确定"),
                ),
        );

        div()
            .id("rename-dialog-backdrop")
            .absolute()
            .inset_0()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(panel)
    }

    /// 当画面物理渲染尺寸超过 `2048px` 显示代理纹理时（放大、1:1、或 Retina 高分屏浏览超大图），
    /// 在后台异步解码完整原图（上限 16384px）并原地无缝替换，切走后即释放以保持极低常驻内存。
    fn maybe_upgrade_proxy_to_full(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        if !image.is_proxy {
            return;
        }
        let generation = self.load_generation;
        if self.full_res_loading_gen == Some(generation) {
            return;
        }
        let scale_factor = window.scale_factor().max(1.0);
        let rendered_phys_longest =
            (image.orig_width.max(image.orig_height) as f32) * self.viewport.zoom() * scale_factor;
        let proxy_longest = image.width.max(image.height) as f32;
        if rendered_phys_longest <= proxy_longest * 1.15 {
            return;
        }
        let Some(path) = self.files.get(self.current_index).cloned() else {
            return;
        };
        let turns = self.rotation_turns;
        self.full_res_loading_gen = Some(generation);

        let task = cx.background_executor().spawn(async move {
            let mut full = decoder::decode_file_for_display_full(&path)?;
            for _ in 0..(turns % 4) {
                full = full.rotated(Rotation::Cw90);
            }
            Ok::<_, decoder::DecodeError>(Arc::new(full))
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if app.load_generation != generation || app.rotation_turns != turns {
                    if let Ok(stale) = result {
                        Self::drop_decoded_textures(&stale, cx);
                    }
                    return;
                }
                app.full_res_loading_gen = None;
                if let Ok(full) = result {
                    let old = app.current_image.replace(full);
                    app.drop_current_texture_if_replaced(old, app.current_image.as_ref(), cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn set_fit_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        self.viewport.reset_fit(
            image.orig_width as f32,
            image.orig_height as f32,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        cx.notify();
    }

    fn set_actual_size(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (orig_w, orig_h) = (image.orig_width as f32, image.orig_height as f32);
        self.viewport
            .reset_fit(orig_w, orig_h, self.viewport_size.0, self.viewport_size.1);
        self.viewport.toggle_fit_or_actual(
            orig_w,
            orig_h,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    fn toggle_fit_actual(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        self.viewport.toggle_fit_or_actual(
            image.orig_width as f32,
            image.orig_height as f32,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    fn zoom_center(&mut self, factor: f32, window: &Window, cx: &mut Context<Self>) {
        self.mark_active();
        self.viewport_size = self.stage_size(window);
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let (view_w, view_h) = self.viewport_size;
        self.viewport.zoom_at(
            factor,
            view_w * 0.5,
            view_h * 0.5,
            image.orig_width as f32,
            image.orig_height as f32,
            view_w,
            view_h,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    /// Esc 优先级：退出幻灯片 → 关闭打印弹窗 → 退出全屏 → 关闭信息浮层 → 关闭提示。
    fn handle_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        if self.slideshow_active {
            self.slideshow_active = false;
            self.slideshow_generation = self.slideshow_generation.wrapping_add(1);
            self.show_toast("已退出幻灯片播放", false, cx);
            return;
        }
        if self.show_print_dialog {
            self.close_print_dialog(cx);
            return;
        }
        if self.show_export_dialog {
            self.close_export_dialog(cx);
            return;
        }
        if self.show_editor_dialog {
            self.close_editor_dialog(cx);
            return;
        }
        if self.show_whats_new {
            self.show_whats_new = false;
            cx.notify();
            return;
        }
        if self.show_update_dialog {
            self.close_update_dialog(cx);
            return;
        }
        if self.show_rename_dialog {
            self.close_rename_dialog(window, cx);
            return;
        }
        if self.show_trash_confirm {
            self.close_trash_confirm(cx);
            return;
        }
        if self.show_assoc_dialog {
            self.close_assoc_dialog(cx);
            return;
        }
        if window.is_fullscreen() {
            self.mark_active();
            window.toggle_fullscreen();
            cx.notify();
            return;
        }
        if self.show_info {
            self.show_info = false;
            cx.notify();
            return;
        }
        if self.toast.is_some() {
            self.clear_toast(cx);
        }
    }

    fn has_modal_dialog(&self) -> bool {
        self.show_print_dialog
            || self.show_update_dialog
            || self.show_whats_new
            || self.show_export_dialog
            || self.show_editor_dialog
            || self.show_assoc_dialog
            || self.show_trash_confirm
            || self.show_rename_dialog
    }

    fn on_scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_active();
        if self.has_modal_dialog() {
            return;
        }
        let Some(image) = self.current_image.as_ref() else {
            return;
        };
        let stage_top = if window.is_fullscreen() { 0.0 } else { 52.0 };
        self.viewport_size = self.stage_size(window);
        let delta_y = match event.delta {
            ScrollDelta::Lines(point) => point.y,
            ScrollDelta::Pixels(point) => f32::from(point.y) / 40.0,
        };
        if delta_y.abs() < f32::EPSILON {
            return;
        }
        let ctrl_or_cmd = if cfg!(target_os = "macos") {
            event.modifiers.platform
        } else {
            event.modifiers.control
        };
        if ctrl_or_cmd {
            if delta_y > 0.0 {
                self.step_image(-1, cx);
            } else {
                self.step_image(1, cx);
            }
            return;
        }
        let step = self.settings.wheel_zoom_factor();
        let factor = if delta_y > 0.0 { step } else { 1.0 / step };
        let stage_cursor_y =
            (f32::from(event.position.y) - stage_top).clamp(0.0, self.viewport_size.1);
        self.viewport.zoom_at(
            factor,
            f32::from(event.position.x),
            stage_cursor_y,
            image.orig_width as f32,
            image.orig_height as f32,
            self.viewport_size.0,
            self.viewport_size.1,
        );
        self.maybe_upgrade_proxy_to_full(window, cx);
        cx.notify();
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_active();
        if self.has_modal_dialog() {
            return;
        }
        if !window.is_fullscreen() && f32::from(event.position.y) < 52.0 {
            return;
        }
        if self.show_info {
            self.show_info = false;
            cx.notify();
        }
        if event.click_count >= 2 && self.current_image.is_some() {
            self.toggle_fit_actual(window, cx);
            return;
        }
        if self.current_image.is_some() {
            self.is_dragging = true;
            self.last_mouse_pos = Some(event.position);
            cx.notify();
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_hidden = !self.chrome_visible;
        self.mark_active();
        if !self.has_modal_dialog() {
            self.wake_nav_buttons(cx);
        }
        if self.is_dragging
            && let (Some(prev), Some(image)) = (self.last_mouse_pos, self.current_image.as_ref())
        {
            let dx = f32::from(event.position.x - prev.x);
            let dy = f32::from(event.position.y - prev.y);
            self.viewport.pan_by(
                dx,
                dy,
                image.orig_width as f32,
                image.orig_height as f32,
                self.viewport_size.0,
                self.viewport_size.1,
            );
            self.last_mouse_pos = Some(event.position);
            cx.notify();
            return;
        }
        self.last_mouse_pos = Some(event.position);
        if was_hidden {
            cx.notify();
        }
    }

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.is_dragging = false;
        self.last_mouse_pos = None;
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

    /// 若开启了「自动检查更新」，在应用启动 1 分钟后静默检查一次（不影响启动速度与短时看图，失败不打扰）。
    fn schedule_auto_update_check(&self, cx: &mut Context<Self>) {
        if !self.settings.auto_check_updates {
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
                })
                .unwrap_or(false);
            if !should_check {
                return;
            }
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

    fn check_updates_manual(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        if self.update_checking {
            return;
        }
        if self.available_update.is_some() {
            self.update_error = None;
            self.show_update_dialog = true;
            cx.notify();
            return;
        }
        self.update_checking = true;
        self.update_error = None;
        self.show_toast("正在检查更新…", false, cx);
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
                        app.show_update_dialog = true;
                        app.clear_toast(cx);
                    }
                    Ok(None) => {
                        app.show_toast(
                            format!("当前已是最新版本（v{}）", updater::CURRENT_VERSION),
                            false,
                            cx,
                        );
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

    fn close_update_dialog(&mut self, cx: &mut Context<Self>) {
        if self.update_downloading {
            return;
        }
        self.show_update_dialog = false;
        self.update_error = None;
        cx.notify();
    }

    fn open_update_release_page(&mut self, cx: &mut Context<Self>) {
        let url = self
            .available_update
            .as_ref()
            .map_or(updater::RELEASES_PAGE, |u| u.release_url.as_str());
        match open_map_url(url) {
            Ok(()) => self.show_toast("已在浏览器中打开下载页面", false, cx),
            Err(err) => self.show_toast(err, true, cx),
        }
    }

    fn start_update_download(&mut self, cx: &mut Context<Self>) {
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

    fn wake_nav_buttons(&mut self, cx: &mut Context<Self>) {
        if self.files.len() <= 1 {
            return;
        }
        let was_hidden = !self.nav_buttons_visible;
        self.nav_buttons_visible = true;
        if was_hidden {
            cx.notify();
        }
        if self.settings.nav_buttons_hide_timeout().is_none() || self.nav_hide_timer_active {
            return;
        }
        self.nav_hide_timer_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                let remaining = this
                    .update(cx, |app, cx| {
                        let Some(timeout) = app.settings.nav_buttons_hide_timeout() else {
                            app.nav_buttons_visible = true;
                            app.nav_hide_timer_active = false;
                            return None;
                        };
                        let elapsed = app.last_activity.elapsed();
                        if elapsed >= timeout {
                            app.nav_buttons_visible = false;
                            app.nav_hide_timer_active = false;
                            cx.notify();
                            None
                        } else {
                            Some(timeout - elapsed)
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

    fn persist_settings(&mut self) {
        self.settings.dark_theme = self.theme == ThemeMode::Dark;
        self.settings.show_checkerboard = self.show_checkerboard;
        self.settings.show_filmstrip = self.show_filmstrip;
        settings::save_settings(self.settings);
    }

    fn reset_settings_to_default(&mut self, cx: &mut Context<Self>) {
        self.settings = AppSettings::default();
        self.theme = ThemeMode::Dark;
        self.show_checkerboard = self.settings.show_checkerboard;
        self.show_filmstrip = self.settings.show_filmstrip;
        settings::save_settings(self.settings);
        self.show_toast("已恢复默认设置", false, cx);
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

    fn open_assoc_dialog(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        self.show_print_dialog = false;
        self.show_export_dialog = false;
        self.show_editor_dialog = false;
        self.show_update_dialog = false;
        self.show_assoc_dialog = true;
        self.assoc_notice = None;
        if self.settings_tab == SettingsTab::Associations {
            self.ensure_assoc_cache_loaded(cx);
        }
        cx.notify();
    }

    fn close_assoc_dialog(&mut self, cx: &mut Context<Self>) {
        self.show_assoc_dialog = false;
        cx.notify();
    }

    fn refresh_associations(&mut self, cx: &mut Context<Self>) {
        if self.assoc_loading {
            return;
        }
        self.assoc_loading = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { associations::inspect_associations() })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.assoc_loading = false;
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

    fn apply_associations(&mut self, cx: &mut Context<Self>) {
        if self.assoc_applying || self.assoc_loading {
            return;
        }
        self.assoc_applying = true;
        self.assoc_notice = None;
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
                        let msg = if report.registered_count == 0 {
                            format!("已取消 {} 项格式关联", report.unregistered_count)
                        } else if report.needs_os_confirm_count > 0 {
                            #[cfg(target_os = "windows")]
                            let auto_opened = associations::open_system_default_apps().is_ok();
                            #[cfg(not(target_os = "windows"))]
                            let auto_opened = false;
                            if auto_opened {
                                format!(
                                    "已注册 {} 项并打开系统默认应用（{} 项待确认，切换后点「刷新」）",
                                    report.registered_count,
                                    report.needs_os_confirm_count
                                )
                            } else {
                                format!(
                                    "已应用 {} 项（{} 项已设为默认，{} 项请在「系统默认应用」中确认）",
                                    report.registered_count,
                                    report.immediate_default_count,
                                    report.needs_os_confirm_count
                                )
                            }
                        } else {
                            format!(
                                "已将 {} 项格式设为 ViewRS 默认打开",
                                report.immediate_default_count
                            )
                        };
                        app.assoc_notice = Some(msg.clone());
                        app.show_toast(msg, false, cx);
                    }
                    Err(err) => {
                        app.assoc_notice = Some(err.clone());
                        app.show_toast(err, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_system_default_apps(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = associations::open_system_default_apps() {
            self.show_toast(err, true, cx);
        }
    }

    fn render_assoc_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
        let active_tab = self.settings_tab;
        let has_update = self.available_update.is_some();

        let switch_pill =
            |id: &'static str,
             on: bool,
             on_toggle: fn(&mut ViewRsApp, &mut Window, &mut Context<ViewRsApp>)| {
                let pill = div()
                    .id(id)
                    .w(px(36.0))
                    .h(px(20.0))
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
            };

        let cell_divider = || div().mx_4().h(px(1.0)).bg(rgb(palette.border_color));

        let nav_item = |id: &'static str,
                        tab: SettingsTab,
                        icon: &'static str,
                        label: &'static str,
                        show_dot: bool| {
            let selected = active_tab == tab;
            let mut row = div()
                .id(id)
                .h(px(36.0))
                .px_3()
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
                .justify_between()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_tab = tab;
                    if tab == SettingsTab::Associations {
                        this.ensure_assoc_cache_loaded(cx);
                    }
                    cx.notify();
                }))
                .child(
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
            row
        };

        let sidebar = div()
            .w(px(184.0))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(palette.surface_bg))
            .border_r_1()
            .border_color(rgb(palette.border_color))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(52.0))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(img("app-icon.png").w(px(18.0)).h(px(18.0)).flex_shrink_0())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(palette.text_primary))
                            .child("设置"),
                    ),
            )
            .child(
                div()
                    .px_2p5()
                    .py_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(nav_item(
                        "settings-tab-appearance",
                        SettingsTab::Appearance,
                        theme_icon,
                        "外观与显示",
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-browsing",
                        SettingsTab::Browsing,
                        "icons/play.svg",
                        "浏览与播放",
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-assoc",
                        SettingsTab::Associations,
                        "icons/file-image.svg",
                        "默认应用",
                        false,
                    ))
                    .child(nav_item(
                        "settings-tab-about",
                        SettingsTab::About,
                        "icons/info.svg",
                        "关于与更新",
                        has_update,
                    )),
            )
            .child(
                div()
                    .mt_auto()
                    .px_4()
                    .py_3()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(format!("ViewRS v{}", updater::CURRENT_VERSION)),
            );

        let page_title = match active_tab {
            SettingsTab::Appearance => "外观与显示",
            SettingsTab::Browsing => "浏览与播放",
            SettingsTab::Associations => "默认应用",
            SettingsTab::About => "关于与更新",
        };

        let mut content = div()
            .id("settings-scroll-body")
            .flex_1()
            .overflow_y_scroll()
            .px_6()
            .py_5()
            .flex()
            .flex_col()
            .gap_4();

        match active_tab {
            SettingsTab::Appearance => {
                // Fullscreen hide chips
                let mut fs_chips = div().flex().items_center().gap_1p5();
                for (i, &secs) in FULLSCREEN_HIDE_OPTIONS.iter().enumerate() {
                    let selected = self.settings.fullscreen_hide_secs == secs;
                    let label = if secs == 0 {
                        "常驻".to_owned()
                    } else {
                        format!("{secs}秒")
                    };
                    fs_chips = fs_chips.child(
                        div()
                            .id(("settings-fshide", i))
                            .h(px(26.0))
                            .px_2p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if selected {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                palette.accent
                            } else {
                                palette.border_color
                            }))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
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
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.fullscreen_hide_secs = secs;
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(label),
                    );
                }

                // Nav buttons hide chips
                let mut nav_chips = div().flex().items_center().gap_1p5();
                for (i, &secs) in NAV_BUTTONS_HIDE_OPTIONS.iter().enumerate() {
                    let selected = self.settings.nav_buttons_hide_secs == secs;
                    let label = if secs == 0 {
                        "常驻".to_owned()
                    } else {
                        format!("{secs}秒")
                    };
                    nav_chips = nav_chips.child(
                        div()
                            .id(("settings-navhide", i))
                            .h(px(26.0))
                            .px_2p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if selected {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                palette.accent
                            } else {
                                palette.border_color
                            }))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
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
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.nav_buttons_hide_secs = secs;
                                this.nav_buttons_visible = secs == 0;
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(label),
                    );
                }

                content = content
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("界面外观"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path(theme_icon)
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("主题"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(palette.text_muted))
                                                            .child("L"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .p(px(2.0))
                                                    .rounded_lg()
                                                    .bg(rgb(palette.canvas_bg))
                                                    .border_1()
                                                    .border_color(rgb(palette.border_color))
                                                    .child(
                                                        div()
                                                            .id("settings-theme-dark")
                                                            .h(px(24.0))
                                                            .px_3()
                                                            .rounded_md()
                                                            .cursor_pointer()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .bg(rgb(if is_dark {
                                                                palette.active_bg
                                                            } else {
                                                                palette.canvas_bg
                                                            }))
                                                            .text_xs()
                                                            .font_weight(if is_dark {
                                                                FontWeight::MEDIUM
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(rgb(if is_dark {
                                                                palette.accent
                                                            } else {
                                                                palette.text_muted
                                                            }))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.theme = ThemeMode::Dark;
                                                                    this.persist_settings();
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child("深色"),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("settings-theme-light")
                                                            .h(px(24.0))
                                                            .px_3()
                                                            .rounded_md()
                                                            .cursor_pointer()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .bg(rgb(if !is_dark {
                                                                palette.active_bg
                                                            } else {
                                                                palette.canvas_bg
                                                            }))
                                                            .text_xs()
                                                            .font_weight(if !is_dark {
                                                                FontWeight::MEDIUM
                                                            } else {
                                                                FontWeight::NORMAL
                                                            })
                                                            .text_color(rgb(if !is_dark {
                                                                palette.accent
                                                            } else {
                                                                palette.text_muted
                                                            }))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.theme = ThemeMode::Light;
                                                                    this.persist_settings();
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child("浅色"),
                                                    ),
                                            ),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/grid-2x2.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("透明底纹"),
                                                    ),
                                            )
                                            .child(switch_pill(
                                                "settings-checker-toggle",
                                                self.show_checkerboard,
                                                |this, _, cx| {
                                                    this.show_checkerboard =
                                                        !this.show_checkerboard;
                                                    this.persist_settings();
                                                    cx.notify();
                                                },
                                            )),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/images.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("底部缩略图栏"),
                                                    ),
                                            )
                                            .child(switch_pill(
                                                "settings-filmstrip-toggle",
                                                self.show_filmstrip,
                                                |this, w, cx| {
                                                    this.show_filmstrip = !this.show_filmstrip;
                                                    this.persist_settings();
                                                    if this.show_filmstrip && this.files.len() >= 2
                                                    {
                                                        this.thumb_loader.schedule(
                                                            &this.files,
                                                            this.current_index,
                                                        );
                                                        this.start_thumb_watcher(w, cx);
                                                    }
                                                    cx.notify();
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("全屏模式"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/chevron-right.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("左右切换按钮"),
                                                    ),
                                            )
                                            .child(nav_chips),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/maximize.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("全屏工具栏"),
                                                    ),
                                            )
                                            .child(fs_chips),
                                    ),
                            ),
                    );
            }
            SettingsTab::Browsing => {
                // Slideshow interval chips
                let mut slide_chips = div().flex().items_center().gap_1p5();
                for (i, &secs) in SLIDESHOW_INTERVAL_OPTIONS.iter().enumerate() {
                    let selected = self.settings.slideshow_interval_secs == secs;
                    slide_chips = slide_chips.child(
                        div()
                            .id(("settings-slide-sec", i))
                            .h(px(26.0))
                            .px_2p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if selected {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                palette.accent
                            } else {
                                palette.border_color
                            }))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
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
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.slideshow_interval_secs = secs;
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(format!("{secs}秒")),
                    );
                }

                // Wheel zoom step chips
                let mut zoom_chips = div().flex().items_center().gap_1p5();
                for (i, &pct) in WHEEL_ZOOM_OPTIONS.iter().enumerate() {
                    let selected = self.settings.wheel_zoom_percent == pct;
                    zoom_chips = zoom_chips.child(
                        div()
                            .id(("settings-zoom-step", i))
                            .h(px(26.0))
                            .px_2p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if selected {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                palette.accent
                            } else {
                                palette.border_color
                            }))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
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
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.wheel_zoom_percent = pct;
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(format!("{pct}%")),
                    );
                }

                // Transition mode chips
                let mut trans_chips = div().flex().items_center().gap_1p5();
                for (i, &mode) in TransitionMode::ALL.iter().enumerate() {
                    let selected = self.settings.transition_mode == mode;
                    trans_chips = trans_chips.child(
                        div()
                            .id(("settings-trans-mode", i))
                            .h(px(26.0))
                            .px_2p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(if selected {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                palette.accent
                            } else {
                                palette.border_color
                            }))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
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
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.transition_mode = mode;
                                this.persist_settings();
                                cx.notify();
                            }))
                            .child(mode.label()),
                    );
                }

                content = content
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("幻灯片"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/play.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("切换间隔"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(palette.text_muted))
                                                            .child("F5"),
                                                    ),
                                            )
                                            .child(slide_chips),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("翻图与缩放"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/convert.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("首尾循环翻图"),
                                                    ),
                                            )
                                            .child(switch_pill(
                                                "settings-loop-nav-toggle",
                                                self.settings.loop_navigation,
                                                |this, _, cx| {
                                                    this.settings.loop_navigation =
                                                        !this.settings.loop_navigation;
                                                    this.persist_settings();
                                                    cx.notify();
                                                },
                                            )),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/plus.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("滚轮缩放步进"),
                                                    ),
                                            )
                                            .child(zoom_chips),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/images.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("切图过渡动画"),
                                                    ),
                                            )
                                            .child(trans_chips),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("动图"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/play.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("动图自动播放"),
                                                    ),
                                            )
                                            .child(switch_pill(
                                                "settings-anim-auto-toggle",
                                                self.settings.anim_auto_play,
                                                |this, _, cx| {
                                                    this.settings.anim_auto_play =
                                                        !this.settings.anim_auto_play;
                                                    this.persist_settings();
                                                    cx.notify();
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("编辑保存"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/crop.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("保存时覆盖原图"),
                                                    ),
                                            )
                                            .child(switch_pill(
                                                "settings-editor-overwrite-toggle",
                                                self.settings.editor_overwrite_original,
                                                |this, _, cx| {
                                                    this.settings.editor_overwrite_original =
                                                        !this.settings.editor_overwrite_original;
                                                    this.persist_settings();
                                                    cx.notify();
                                                },
                                            )),
                                    ),
                            ),
                    );
            }
            SettingsTab::Associations => {
                let total = self.assoc_items.len();
                let selected_count = self.assoc_selected.len();

                let quick_btn =
                    |id: &'static str,
                     label: &'static str,
                     on_click: fn(&mut ViewRsApp, &mut Context<ViewRsApp>)| {
                        div()
                            .id(id)
                            .h(px(24.0))
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(rgb(palette.text_primary))
                            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
                            .child(label)
                    };

                let mut assoc_rows = div()
                    .id("assoc-grid-scroll")
                    .max_h(px(330.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col();

                if self.assoc_loading && self.assoc_items.is_empty() {
                    assoc_rows = assoc_rows.child(
                        div()
                            .w_full()
                            .py_8()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(rgb(palette.text_muted))
                            .child("正在读取系统文件关联…"),
                    );
                } else {
                    for (idx, item) in self.assoc_items.iter().enumerate() {
                        if idx > 0 {
                            assoc_rows = assoc_rows.child(cell_divider());
                        }
                        let checked = self.assoc_selected.contains(item.ext);
                        let ext_left = item.ext.to_owned();
                        let ext_switch = item.ext.to_owned();
                        let needs_apply_first = checked && !item.registered && !item.is_default;
                        let needs_os_switch = checked && !item.is_default;
                        let handler_label = if needs_os_switch {
                            format!("{} · 去切换 ›", item.current_handler)
                        } else {
                            item.current_handler.clone()
                        };
                        let handler_color = if item.is_default || needs_os_switch {
                            palette.accent
                        } else {
                            palette.text_muted
                        };
                        let handler_bg = if needs_os_switch {
                            palette.canvas_bg
                        } else {
                            palette.surface_bg
                        };
                        let handler_border = if needs_os_switch {
                            palette.accent
                        } else {
                            palette.border_color
                        };
                        let (icon_path, badge_bg, icon_fg) =
                            assoc_icon_style(item.ext, self.theme, palette);
                        let toggle_knob = div()
                            .id(("assoc-switch", idx))
                            .w(px(36.0))
                            .h(px(20.0))
                            .px(px(2.0))
                            .rounded_full()
                            .flex_shrink_0()
                            .cursor_pointer()
                            .bg(rgb(if checked {
                                palette.accent
                            } else {
                                palette.track_bg
                            }))
                            .flex()
                            .items_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.assoc_selected.contains(&ext_switch) {
                                    this.assoc_selected.remove(&ext_switch);
                                } else {
                                    this.assoc_selected.insert(ext_switch.clone());
                                }
                                cx.notify();
                            }))
                            .child(div().w(px(16.0)).h(px(16.0)).rounded_full().bg(rgb(
                                if checked {
                                    primary_fg
                                } else {
                                    palette.text_muted
                                },
                            )));
                        let toggle_knob = if checked {
                            toggle_knob.justify_end()
                        } else {
                            toggle_knob.justify_start()
                        };

                        assoc_rows = assoc_rows.child(
                            div()
                                .id(("assoc-item", idx))
                                .h(px(46.0))
                                .px_4()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .id(("assoc-left", idx))
                                        .flex_1()
                                        .h_full()
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_3()
                                        .min_w_0()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if this.assoc_selected.contains(&ext_left) {
                                                this.assoc_selected.remove(&ext_left);
                                            } else {
                                                this.assoc_selected.insert(ext_left.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .w(px(28.0))
                                                .h(px(28.0))
                                                .rounded_lg()
                                                .flex_shrink_0()
                                                .bg(rgb(badge_bg))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    svg()
                                                        .path(icon_path)
                                                        .size(px(14.0))
                                                        .text_color(rgb(icon_fg)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette.text_primary))
                                                .child(format!(".{}", item.ext)),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_3()
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .id(("assoc-handler", idx))
                                                .h(px(24.0))
                                                .px_2()
                                                .rounded_md()
                                                .cursor_pointer()
                                                .bg(rgb(handler_bg))
                                                .border_1()
                                                .border_color(rgb(handler_border))
                                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .text_color(rgb(handler_color))
                                                .truncate()
                                                .max_w(px(140.0))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if needs_apply_first {
                                                        this.apply_associations(cx);
                                                    } else {
                                                        this.open_system_default_apps(cx);
                                                    }
                                                }))
                                                .child(handler_label),
                                        )
                                        .child(toggle_knob),
                                ),
                        );
                    }
                }

                let mut assoc_card = div()
                    .rounded_xl()
                    .bg(rgb(palette.surface_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(assoc_rows);

                if let Some(ref notice) = self.assoc_notice {
                    assoc_card = assoc_card
                        .child(div().h(px(1.0)).bg(rgb(palette.border_color)))
                        .child(
                            div()
                                .px_4()
                                .py_2()
                                .text_xs()
                                .text_color(rgb(palette.accent))
                                .child(notice.clone()),
                        );
                }

                assoc_card = assoc_card
                    .child(div().h(px(1.0)).bg(rgb(palette.border_color)))
                    .child(
                        div()
                            .h(px(48.0))
                            .px_4()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .id("assoc-os-settings-btn")
                                    .h(px(30.0))
                                    .px_3()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .bg(rgb(palette.canvas_bg))
                                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(rgb(palette.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_system_default_apps(cx);
                                    }))
                                    .child("系统默认应用…"),
                            )
                            .child(
                                div()
                                    .id("assoc-apply-btn")
                                    .h(px(30.0))
                                    .px_4()
                                    .rounded_lg()
                                    .bg(rgb(palette.accent))
                                    .hover(move |style| style.opacity(0.9))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(primary_fg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.apply_associations(cx);
                                    }))
                                    .child(if self.assoc_applying {
                                        "应用中…"
                                    } else {
                                        "应用"
                                    }),
                            ),
                    );

                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .px_1()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div().text_xs().text_color(rgb(palette.text_muted)).child(
                                        format!("支持格式 · 已选 {selected_count} / {total}"),
                                    ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(quick_btn(
                                            "assoc-common-btn",
                                            "常用",
                                            |this, cx| {
                                                this.assoc_selected =
                                                    associations::common_extensions();
                                                cx.notify();
                                            },
                                        ))
                                        .child(quick_btn("assoc-all-btn", "全选", |this, cx| {
                                            this.assoc_selected =
                                                associations::all_supported_extensions();
                                            cx.notify();
                                        }))
                                        .child(quick_btn("assoc-none-btn", "清空", |this, cx| {
                                            this.assoc_selected.clear();
                                            cx.notify();
                                        }))
                                        .child(quick_btn(
                                            "assoc-refresh-btn",
                                            if self.assoc_loading {
                                                "刷新中…"
                                            } else {
                                                "刷新"
                                            },
                                            |this, cx| {
                                                this.refresh_associations(cx);
                                            },
                                        )),
                                ),
                        )
                        .child(assoc_card),
                );
            }
            SettingsTab::About => {
                let update_btn_label = if self.update_checking {
                    "检查中…".to_owned()
                } else if let Some(ref u) = self.available_update {
                    format!("更新 v{}", u.version)
                } else {
                    "检查更新".to_owned()
                };

                content = content
                    .child(
                        div()
                            .rounded_xl()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .p_4()
                            .flex()
                            .items_center()
                            .gap_3p5()
                            .child(img("app-icon.png").w(px(40.0)).h(px(40.0)).flex_shrink_0())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(palette.text_primary))
                                            .child("ViewRS"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(palette.text_muted))
                                            .child(format!("v{}", updater::CURRENT_VERSION)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(palette.text_muted))
                                    .child("更新与配置"),
                            )
                            .child(
                                div()
                                    .rounded_xl()
                                    .bg(rgb(palette.surface_bg))
                                    .border_1()
                                    .border_color(rgb(palette.border_color))
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/play.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("自动检查更新"),
                                                    ),
                                            )
                                            .child(switch_pill(
                                                "settings-auto-update-toggle",
                                                self.settings.auto_check_updates,
                                                |this, _, cx| {
                                                    this.settings.auto_check_updates =
                                                        !this.settings.auto_check_updates;
                                                    this.persist_settings();
                                                    cx.notify();
                                                },
                                            )),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/settings.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("软件更新"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-check-update-btn")
                                                    .h(px(28.0))
                                                    .px_3()
                                                    .rounded_md()
                                                    .cursor_pointer()
                                                    .bg(rgb(if has_update {
                                                        palette.accent
                                                    } else {
                                                        palette.canvas_bg
                                                    }))
                                                    .border_1()
                                                    .border_color(rgb(if has_update {
                                                        palette.accent
                                                    } else {
                                                        palette.border_color
                                                    }))
                                                    .hover(move |s| s.opacity(0.9))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_xs()
                                                    .font_weight(if has_update {
                                                        FontWeight::MEDIUM
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(rgb(if has_update {
                                                        primary_fg
                                                    } else {
                                                        palette.text_primary
                                                    }))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        if this.available_update.is_some() {
                                                            this.show_assoc_dialog = false;
                                                            this.update_error = None;
                                                            this.show_update_dialog = true;
                                                            cx.notify();
                                                        } else {
                                                            this.check_updates_manual(cx);
                                                        }
                                                    }))
                                                    .child(update_btn_label),
                                            ),
                                    )
                                    .child(cell_divider())
                                    .child(
                                        div()
                                            .h(px(48.0))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        svg()
                                                            .path("icons/rotate-ccw.svg")
                                                            .size(px(15.0))
                                                            .text_color(rgb(palette.text_muted)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(palette.text_primary))
                                                            .child("恢复默认设置"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-reset-btn")
                                                    .h(px(28.0))
                                                    .px_3()
                                                    .rounded_md()
                                                    .cursor_pointer()
                                                    .bg(rgb(palette.canvas_bg))
                                                    .border_1()
                                                    .border_color(rgb(palette.border_color))
                                                    .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_xs()
                                                    .text_color(rgb(palette.text_primary))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.reset_settings_to_default(cx);
                                                    }))
                                                    .child("重置"),
                                            ),
                                    ),
                            ),
                    );
            }
        }

        let right_pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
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

        let panel = div()
            .id("assoc-dialog-panel")
            .w(px(740.0))
            .h(px(540.0))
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
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(panel)
    }

    fn render_update_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(info) = self.available_update.as_ref() else {
            return div().id("update-dialog-empty");
        };
        let primary_fg = match self.theme {
            ThemeMode::Dark => 0x131314,
            ThemeMode::Light => 0xffffff,
        };
        let overlay_bg = match self.theme {
            ThemeMode::Dark => gpui::rgba(0x000000b0),
            ThemeMode::Light => gpui::rgba(0x00000055),
        };
        let can_auto = info.can_auto_upgrade();
        let primary_label = if self.update_downloading {
            "更新中…"
        } else if can_auto {
            "立即更新"
        } else {
            "前往下载"
        };

        let mut body = div()
            .flex()
            .flex_col()
            .gap_3()
            .px_6()
            .py_5()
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
                            .child(format!("发现新版本 v{}", info.version)),
                    )
                    .child(
                        div()
                            .id("update-close-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_update_dialog(cx);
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
                    .text_color(rgb(palette.text_muted))
                    .child(format!(
                        "v{}  →  v{}",
                        updater::CURRENT_VERSION,
                        info.version
                    )),
            );

        let note_lines = updater::format_notes_for_ui(&info.notes);
        if !note_lines.is_empty() {
            let mut list = div()
                .id("update-notes-scroll")
                .max_h(px(240.0))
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
                    list = list.child(h);
                } else {
                    list = list.child(
                        div()
                            .text_xs()
                            .text_color(rgb(palette.text_muted))
                            .child(text),
                    );
                }
            }
            body = body.child(list);
        }

        if self.update_downloading {
            let (stage, downloaded, total) = self
                .update_progress
                .as_ref()
                .map_or((0, 0, 0), |p| p.snapshot());
            let (status_left, status_right, bar_ratio) = match stage {
                0 => ("准备下载…".to_owned(), String::new(), 0.06_f32),
                1 => {
                    let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
                    if total > 0 {
                        let tot_mb = total as f64 / (1024.0 * 1024.0);
                        let ratio = (downloaded as f32 / total as f32).clamp(0.0, 1.0);
                        (
                            format!("正在下载 · {dl_mb:.1} / {tot_mb:.1} MB"),
                            format!("{:.0}%", ratio * 100.0),
                            ratio,
                        )
                    } else {
                        (format!("正在下载 · {dl_mb:.1} MB"), String::new(), 0.35_f32)
                    }
                }
                2 => ("校验安装包…".to_owned(), "100%".to_owned(), 1.0_f32),
                _ => ("正在启动更新…".to_owned(), "100%".to_owned(), 1.0_f32),
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(div().text_color(rgb(palette.text_muted)).child(status_left))
                            .child(div().text_color(rgb(palette.accent)).child(status_right)),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(rgb(palette.track_bg))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(bar_ratio))
                                    .rounded_full()
                                    .bg(rgb(palette.accent)),
                            ),
                    ),
            );
        } else if let Some(ref err) = self.update_error {
            body = body.child(div().text_xs().text_color(rgb(0xe57373)).child(err.clone()));
        }

        let mut footer = div().flex().items_center().justify_end().gap_2().pt_1();
        if can_auto {
            footer = footer.child(
                div()
                    .id("update-open-web-btn")
                    .h(px(34.0))
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_update_release_page(cx);
                    }))
                    .child("更新日志"),
            );
        }
        footer = footer
            .child(
                div()
                    .id("update-later-btn")
                    .h(px(34.0))
                    .px_4()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_update_dialog(cx);
                    }))
                    .child("稍后"),
            )
            .child(
                div()
                    .id("update-primary-btn")
                    .h(px(34.0))
                    .px_4()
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
                        this.start_update_download(cx);
                    }))
                    .child(primary_label),
            );

        let card = div()
            .id("update-dialog-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(520.0))
            .max_w(px(560.0))
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .child(body.child(footer));

        div()
            .id("update-dialog-backdrop")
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
                    this.close_update_dialog(cx);
                }),
            )
            .child(card)
    }

    fn render_whats_new_dialog(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
                            .child(format!("已更新至 v{}", updater::CURRENT_VERSION)),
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
                        .child("知道了"),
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

    fn open_export_dialog(&mut self, from_editor: bool, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.current_image.as_ref() else {
            self.show_toast("当前没有可转换的图片", true, cx);
            return;
        };
        self.export_from_editor = from_editor;
        if from_editor {
            self.show_editor_dialog = false;
        } else {
            let default_fmt = if image.format_label.eq_ignore_ascii_case("PNG") {
                ExportFormat::Jpeg
            } else {
                ExportFormat::Png
            };
            self.export_settings = ExportSettings {
                format: default_fmt,
                ..ExportSettings::default()
            };
        }
        self.export_selected.clear();
        self.export_selected.insert(self.current_index);
        self.export_preview_cursor = 0;
        self.export_show_picker = false;
        self.export_submitting = false;
        self.export_preview_image = Some(Arc::clone(image));
        self.show_export_dialog = true;
        cx.notify();
    }

    fn close_export_dialog(&mut self, cx: &mut Context<Self>) {
        if self.export_submitting {
            return;
        }
        self.show_export_dialog = false;
        self.export_from_editor = false;
        self.export_show_picker = false;
        let old_preview = self.export_preview_image.take();
        self.drop_preview_texture_if_unique(old_preview, cx);
        self.flush_evicted_textures(cx);
        cx.notify();
    }

    fn selected_export_indices(&self) -> Vec<usize> {
        if self.files.is_empty() {
            return Vec::new();
        }
        let mut list: Vec<usize> = self
            .export_selected
            .iter()
            .copied()
            .filter(|&i| i < self.files.len())
            .collect();
        if list.is_empty() {
            list.push(self.current_index.min(self.files.len() - 1));
        }
        list
    }

    fn step_export_preview(&mut self, delta: isize, cx: &mut Context<Self>) {
        let selected = self.selected_export_indices();
        if selected.len() <= 1 {
            return;
        }
        let len = selected.len() as isize;
        self.export_preview_cursor =
            (self.export_preview_cursor as isize + delta).rem_euclid(len) as usize;
        self.refresh_export_preview_image(cx);
        cx.notify();
    }

    fn refresh_export_preview_image(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected_export_indices();
        if selected.is_empty() {
            return;
        }
        let cursor = self.export_preview_cursor.min(selected.len() - 1);
        self.export_preview_cursor = cursor;
        let idx = selected[cursor];
        if idx == self.current_index {
            self.export_preview_image = self.current_image.clone();
            return;
        }
        let Some(path) = self.files.get(idx).cloned() else {
            return;
        };
        if let Some(cached) = self.cache.get_rotated(&path, 0) {
            self.export_preview_image = Some(cached);
            return;
        }
        let cache = self.cache.clone();
        let task = cx
            .background_executor()
            .spawn(async move { cache.get_or_decode(&path) });
        cx.spawn(async move |this, cx| {
            let Ok(decoded) = task.await else {
                return;
            };
            let _ = this.update(cx, |app, cx| {
                let sel = app.selected_export_indices();
                if sel.get(app.export_preview_cursor).copied() == Some(idx) {
                    app.export_preview_image = Some(decoded);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn pick_export_output_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = cx.background_executor().spawn(async move {
            rfd::FileDialog::new()
                .set_title("选择导出目录")
                .pick_folder()
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(dir) = task.await else {
                return;
            };
            let _ = this.update(cx, |app, cx| {
                app.export_settings.output_dir = Some(dir);
                cx.notify();
            });
        })
        .detach();
    }

    fn copy_export_preview_to_clipboard(&mut self, cx: &mut Context<Self>) {
        let base_rgba = if self.export_from_editor {
            self.editor_base_rgba
                .as_ref()
                .map(|b| editor::apply_edits(b, &self.editor_edits, true))
        } else if self
            .export_preview_image
            .as_ref()
            .is_some_and(|i| !i.is_proxy)
        {
            self.export_preview_image
                .as_ref()
                .map(|img| img.to_rgba_image())
        } else {
            self.load_current_full_image()
                .map(|img| img.to_rgba_image())
        };
        let Some(rgba) = base_rgba else {
            return;
        };
        let (tw, th) = self
            .export_settings
            .resize
            .target_dimensions(rgba.width(), rgba.height());
        let final_rgba = if (tw, th) != (rgba.width(), rgba.height()) {
            image::imageops::resize(&rgba, tw, th, image::imageops::FilterType::Lanczos3)
        } else {
            rgba
        };
        let img_data = ImageData {
            width: final_rgba.width() as usize,
            height: final_rgba.height() as usize,
            bytes: Cow::Borrowed(final_rgba.as_raw()),
        };
        match Clipboard::new().and_then(|mut cb| cb.set_image(img_data)) {
            Ok(()) => {
                self.show_export_dialog = false;
                self.export_from_editor = false;
                self.export_show_picker = false;
                self.export_preview_image = None;
                self.show_toast("已复制图片到剪贴板", false, cx);
                cx.notify();
            }
            Err(err) => {
                self.show_toast(format!("剪贴板暂不可用：{err}"), true, cx);
            }
        }
    }

    fn submit_export_job(&mut self, force_source_dir: bool, cx: &mut Context<Self>) {
        if self.export_submitting {
            return;
        }
        let mut settings = self.export_settings.clone();
        if force_source_dir {
            settings.output_dir = None;
        }
        let from_editor = self.export_from_editor;
        let targets: Vec<(PathBuf, Option<image::RgbaImage>)> = if from_editor {
            let Some(path) = self.files.get(self.current_index).cloned() else {
                return;
            };
            let Some(base) = self.editor_base_rgba.as_ref() else {
                return;
            };
            let edited = editor::apply_edits(base, &self.editor_edits, true);
            vec![(path, Some(edited))]
        } else {
            let selected = self.selected_export_indices();
            selected
                .into_iter()
                .filter_map(|idx| {
                    let path = self.files.get(idx)?.clone();
                    let pre = if idx == self.current_index && !self.rotation_turns.is_multiple_of(4)
                    {
                        self.load_current_full_image()
                            .map(|img| img.to_rgba_image())
                    } else {
                        None
                    };
                    Some((path, pre))
                })
                .collect()
        };

        if targets.is_empty() {
            return;
        }
        self.export_submitting = true;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { editor::batch_export(&targets, &settings, from_editor) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.export_submitting = false;
                match result {
                    Ok((count, last_path)) => {
                        let name = last_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("文件");
                        let msg = if force_source_dir {
                            if count == 1 {
                                format!("已保存到当前目录：{name}")
                            } else {
                                format!("已保存 {count} 张图片到当前目录")
                            }
                        } else if count == 1 {
                            format!("已转换：{name}")
                        } else {
                            format!("已批量转换 {count} 张图片")
                        };
                        app.show_export_dialog = false;
                        app.export_from_editor = false;
                        app.export_show_picker = false;
                        app.export_preview_image = None;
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

    fn open_editor_dialog(&mut self, cx: &mut Context<Self>) {
        self.mark_active();
        let Some(image) = self.load_current_full_image() else {
            self.show_toast("当前没有可编辑的图片", true, cx);
            return;
        };
        let base_rgba = Arc::new(image.to_rgba_image());
        self.editor_edits = EditAdjustments::default();
        self.editor_preview = Some(editor::build_editor_preview(
            &base_rgba,
            &self.editor_edits,
            900,
        ));
        self.editor_base_rgba = Some(base_rgba);
        self.editor_crop_drag = None;
        self.editor_saving = false;
        self.show_editor_dialog = true;
        cx.notify();
    }

    fn close_editor_dialog(&mut self, cx: &mut Context<Self>) {
        if self.editor_saving {
            return;
        }
        self.show_editor_dialog = false;
        self.editor_crop_drag = None;
        if let Some(old) = self.editor_preview.take() {
            cx.drop_image(old, None);
        }
        self.editor_base_rgba = None;
        cx.notify();
    }

    fn refresh_editor_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(ref base) = self.editor_base_rgba {
            let next = editor::build_editor_preview(base, &self.editor_edits, 900);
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
        self.editor_base_rgba = Some(Arc::new(rotated));
        self.refresh_editor_preview(cx);
    }

    fn copy_edited_to_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(base) = self.editor_base_rgba.as_ref() else {
            return;
        };
        let edited = editor::apply_edits(base, &self.editor_edits, true);
        let img_data = ImageData {
            width: edited.width() as usize,
            height: edited.height() as usize,
            bytes: Cow::Borrowed(edited.as_raw()),
        };
        match Clipboard::new().and_then(|mut cb| cb.set_image(img_data)) {
            Ok(()) => {
                self.show_editor_dialog = false;
                self.editor_crop_drag = None;
                if let Some(old) = self.editor_preview.take() {
                    cx.drop_image(old, None);
                }
                self.editor_base_rgba = None;
                self.show_toast("已复制图片到剪贴板", false, cx);
                cx.notify();
            }
            Err(err) => {
                self.show_toast(format!("剪贴板暂不可用：{err}"), true, cx);
            }
        }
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
                        let name = dest
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("图片")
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
                            app.show_toast(format!("已覆盖保存：{name}"), false, cx);
                        } else {
                            app.show_toast(format!("已保存：{name}"), false, cx);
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
    fn render_export_dialog(
        &self,
        image: &Arc<DecodedImage>,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let settings = &self.export_settings;
        let from_editor = self.export_from_editor;
        let selected_indices = self.selected_export_indices();
        let selected_count = if from_editor {
            1
        } else {
            selected_indices.len()
        };
        let total_files = self.files.len();
        let is_only_current = selected_count == 1
            && selected_indices.first() == Some(&self.current_index)
            && !self.export_show_picker;
        let is_all_selected =
            total_files > 0 && selected_count == total_files && !self.export_show_picker;
        let active_preview_idx = selected_indices
            .get(
                self.export_preview_cursor
                    .min(selected_count.saturating_sub(1)),
            )
            .copied()
            .unwrap_or(self.current_index);
        let preview_img = self.export_preview_image.as_ref().unwrap_or(image);
        let preview_file_name = self
            .files
            .get(active_preview_idx)
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("图片")
            .to_owned();
        let title = if from_editor {
            format!("转换格式 · {preview_file_name}")
        } else if selected_count > 1 {
            format!("批量转换 ({selected_count} / {total_files})")
        } else {
            format!("转换格式 · {preview_file_name}")
        };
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

        let (src_w, src_h) = if from_editor && let Some(ref base) = self.editor_base_rgba {
            let (_, _, cw, ch) = self
                .editor_edits
                .crop
                .to_pixel_rect(base.width(), base.height());
            (cw, ch)
        } else {
            (preview_img.orig_width, preview_img.orig_height)
        };
        let (out_w, out_h) = settings.resize.target_dimensions(src_w, src_h);
        let fmt_desc = if settings.format.supports_quality() {
            format!("{} ({}%)", settings.format.label(), settings.jpeg_quality)
        } else {
            settings.format.label().to_owned()
        };
        let caption = format!("{out_w} × {out_h} px · {fmt_desc}");

        let mut left = div()
            .id("export-left-panel")
            .w(px(300.0))
            .flex_shrink_0()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(rgb(palette.border_color))
            .px_5()
            .py_4()
            .flex()
            .flex_col()
            .gap_3();

        if !from_editor && total_files >= 2 {
            let mut scope_section = div().flex().flex_col().gap_1().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(rgb(palette.text_muted)).child("范围"))
                    .child(
                        div()
                            .text_color(rgb(palette.text_muted))
                            .child(format!("已选 {selected_count} / {total_files}")),
                    ),
            );
            scope_section = scope_section.child(
                div()
                    .flex()
                    .gap_2()
                    .child(option_chip(
                        "exp-scope-cur",
                        "当前",
                        is_only_current,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.export_selected.clear();
                            this.export_selected.insert(this.current_index);
                            this.export_preview_cursor = 0;
                            this.export_show_picker = false;
                            this.refresh_export_preview_image(cx);
                            cx.notify();
                        }),
                    ))
                    .child(option_chip(
                        "exp-scope-all",
                        "全部",
                        is_all_selected,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.export_selected = (0..this.files.len()).collect();
                            this.export_preview_cursor = 0;
                            this.export_show_picker = false;
                            this.refresh_export_preview_image(cx);
                            cx.notify();
                        }),
                    ))
                    .child(option_chip(
                        "exp-scope-custom",
                        "自选",
                        self.export_show_picker,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.export_show_picker = !this.export_show_picker;
                            cx.notify();
                        }),
                    )),
            );
            if self.export_show_picker {
                let mut list = div()
                    .id("export-file-picker")
                    .max_h(px(108.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_lg()
                    .bg(rgb(palette.canvas_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color));
                for (idx, path) in self.files.iter().enumerate() {
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("未命名")
                        .to_owned();
                    let checked = self.export_selected.contains(&idx);
                    list = list.child(
                        div()
                            .id(("exp-pick", idx))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .bg(rgb(if checked {
                                palette.active_bg
                            } else {
                                palette.canvas_bg
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.export_selected.contains(&idx) {
                                    if this.export_selected.len() > 1 {
                                        this.export_selected.remove(&idx);
                                    }
                                } else {
                                    this.export_selected.insert(idx);
                                }
                                this.refresh_export_preview_image(cx);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(14.0))
                                    .text_color(rgb(if checked {
                                        palette.accent
                                    } else {
                                        palette.text_muted
                                    }))
                                    .child(if checked { "✓" } else { "○" }),
                            )
                            .child(div().truncate().child(name)),
                    );
                }
                scope_section = scope_section.child(list);
            }
            left = left.child(scope_section);
        }

        let mut fmt_row_1 = div().flex().gap_2();
        for &fmt in &ExportFormat::ALL[..4] {
            let active = settings.format == fmt;
            fmt_row_1 = fmt_row_1.child(option_chip(
                ("exp-fmt", fmt as usize),
                fmt.label(),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.export_settings.format = fmt;
                    cx.notify();
                }),
            ));
        }
        let mut fmt_row_2 = div().flex().gap_2();
        for &fmt in &ExportFormat::ALL[4..] {
            let active = settings.format == fmt;
            fmt_row_2 = fmt_row_2.child(option_chip(
                ("exp-fmt", fmt as usize),
                fmt.label(),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.export_settings.format = fmt;
                    cx.notify();
                }),
            ));
        }
        left = left.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(rgb(palette.text_muted)).child("格式"))
                .child(fmt_row_1)
                .child(fmt_row_2),
        );

        if settings.format.supports_quality() {
            let mut q_row = div().flex().gap_1();
            for q in [75u8, 85, 90, 95, 100] {
                let active = settings.jpeg_quality == q;
                let lbl = match q {
                    75 => "75",
                    85 => "85",
                    90 => "90",
                    95 => "95",
                    _ => "100",
                };
                q_row = q_row.child(option_chip(
                    ("exp-q", usize::from(q)),
                    lbl,
                    active,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.export_settings.jpeg_quality = q;
                        cx.notify();
                    }),
                ));
            }
            left = left.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_color(rgb(palette.text_muted)).child("JPEG 质量"))
                    .child(q_row),
            );
        }

        let mut size_row_1 = div().flex().gap_2();
        for (i, &preset) in ResizePreset::ALL[..4].iter().enumerate() {
            let active = settings.resize == preset;
            size_row_1 = size_row_1.child(option_chip(
                ("exp-sz-a", i),
                preset.label(),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.export_settings.resize = preset;
                    cx.notify();
                }),
            ));
        }
        let mut size_row_2 = div().flex().gap_2();
        for (i, &preset) in ResizePreset::ALL[4..].iter().enumerate() {
            let active = settings.resize == preset;
            size_row_2 = size_row_2.child(option_chip(
                ("exp-sz-b", i),
                preset.label(),
                active,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.export_settings.resize = preset;
                    cx.notify();
                }),
            ));
        }
        left = left.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(rgb(palette.text_muted)).child("尺寸"))
                .child(size_row_1)
                .child(size_row_2),
        );

        let dir_label = settings
            .output_dir
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map_or_else(|| "源文件目录".to_owned(), str::to_owned);
        left = left.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_color(rgb(palette.text_muted)).child("保存到"))
                        .child(
                            div()
                                .text_color(rgb(palette.text_muted))
                                .truncate()
                                .child(dir_label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(option_chip(
                            "exp-dir-src",
                            "原目录",
                            settings.output_dir.is_none(),
                            palette,
                            cx.listener(|this, _, _, cx| {
                                this.export_settings.output_dir = None;
                                cx.notify();
                            }),
                        ))
                        .child(option_chip(
                            "exp-dir-pick",
                            "选择目录…",
                            settings.output_dir.is_some(),
                            palette,
                            cx.listener(|this, _, w, cx| {
                                this.pick_export_output_dir(w, cx);
                            }),
                        )),
                ),
        );

        let mut right = div()
            .flex_1()
            .p_5()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3();
        if !from_editor && selected_count > 1 {
            let cursor = self.export_preview_cursor.min(selected_count - 1);
            right = right.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("exp-prev-btn")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .cursor_pointer()
                            .on_click(
                                cx.listener(|this, _, _, cx| this.step_export_preview(-1, cx)),
                            )
                            .child("‹"),
                    )
                    .child(
                        div()
                            .text_color(rgb(palette.text_primary))
                            .truncate()
                            .max_w(px(300.0))
                            .child(format!(
                                "{} / {} · {preview_file_name}",
                                cursor + 1,
                                selected_count
                            )),
                    )
                    .child(
                        div()
                            .id("exp-next-btn")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.step_export_preview(1, cx)))
                            .child("›"),
                    ),
            );
        }
        let preview_render = if from_editor && let Some(ref p) = self.editor_preview {
            Arc::clone(p)
        } else {
            Arc::clone(&preview_img.render_image)
        };
        right = right
            .child(
                div()
                    .w(px(420.0))
                    .h(px(300.0))
                    .rounded_xl()
                    .bg(rgb(stage_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .p_4()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(img(preview_render).max_w_full().max_h_full()),
            )
            .child(div().text_color(rgb(palette.text_muted)).child(caption));

        let submit_label = if self.export_submitting {
            "转换中…"
        } else {
            "转换"
        };

        let card = div()
            .id("export-dialog-card")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w(px(860.0))
            .max_w(px(940.0))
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
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .id("export-close-btn")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| this.close_export_dialog(cx)))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(div().flex().min_h(px(420.0)).child(left).child(right))
            .child(
                div()
                    .h(px(58.0))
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
                                    .id("export-cancel-btn")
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
                                        cx.listener(|this, _, _, cx| this.close_export_dialog(cx)),
                                    )
                                    .child("取消"),
                            )
                            .child(
                                div()
                                    .id("export-copy-btn")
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
                                        this.copy_export_preview_to_clipboard(cx)
                                    }))
                                    .child("复制"),
                            )
                            .child(
                                div()
                                    .id("export-save-here-btn")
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
                                        this.submit_export_job(true, cx)
                                    }))
                                    .child(if self.export_submitting {
                                        "保存中…"
                                    } else {
                                        "保存"
                                    }),
                            )
                            .child(
                                div()
                                    .id("export-submit-btn")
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
                                        this.submit_export_job(false, cx)
                                    }))
                                    .child(if selected_count > 1 && !self.export_submitting {
                                        format!("{submit_label} ({selected_count} 张)")
                                    } else {
                                        submit_label.to_owned()
                                    }),
                            ),
                    ),
            );

        div()
            .id("export-dialog-backdrop")
            .absolute()
            .inset_0()
            .bg(overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_export_dialog(cx)),
            )
            .child(card)
    }

    #[allow(clippy::too_many_lines)]
    fn render_editor_dialog(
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
        let dialog_w = 880.0_f32;
        let dialog_h = 540.0_f32;
        let left_w = 288.0_f32;
        let right_w = dialog_w - left_w - 1.0;
        let right_h = 428.0_f32;
        let max_box_w = 480.0_f32;
        let max_box_h = 340.0_f32;
        let scale = (max_box_w / img_w.max(1) as f32).min(max_box_h / img_h.max(1) as f32);
        let draw_w = (img_w.max(1) as f32 * scale).max(16.0);
        let draw_h = (img_h.max(1) as f32 * scale).max(16.0);
        let stage_left = (vw - dialog_w) * 0.5 + left_w + 1.0 + (right_w - draw_w) * 0.5;
        let stage_top = (vh - dialog_h) * 0.5 + 52.0 + (right_h - 36.0 - draw_h) * 0.5;

        let crop = edits.crop.clamped();
        let cx_px = crop.x * draw_w;
        let cy_px = crop.y * draw_h;
        let cw_px = crop.w * draw_w;
        let ch_px = crop.h * draw_h;
        let (_, _, out_cw, out_ch) = crop.to_pixel_rect(img_w, img_h);

        let mut aspect_row_1 = div().flex().gap_2();
        for (i, &aspect) in CropAspect::ALL[..3].iter().enumerate() {
            let active = edits.crop_aspect == aspect;
            aspect_row_1 = aspect_row_1.child(option_chip(
                ("ed-asp-a", i),
                aspect.label(),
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
                aspect.label(),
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
                            .child(div().text_color(rgb(palette.text_muted)).child("裁剪"))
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
                                    .child("重置裁剪"),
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
                            .child("旋转与翻转"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(option_chip(
                                "ed-flip-h",
                                "水平翻转",
                                edits.flip_h,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_edits.flip_h = !this.editor_edits.flip_h;
                                    this.refresh_editor_preview(cx);
                                }),
                            ))
                            .child(option_chip(
                                "ed-flip-v",
                                "垂直翻转",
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
                                "左转 90°",
                                false,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_rotate_90(Rotation::Ccw90, cx);
                                }),
                            ))
                            .child(option_chip(
                                "ed-rot-cw",
                                "右转 90°",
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
                    .child(div().text_color(rgb(palette.text_muted)).child("调整"))
                    .child(editor_stepper_row(
                        "ed-bri",
                        "亮度",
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
                        "对比度",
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
                        "饱和度",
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
                                "灰度",
                                edits.grayscale,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.editor_edits.grayscale = !this.editor_edits.grayscale;
                                    this.refresh_editor_preview(cx);
                                }),
                            ))
                            .child(option_chip(
                                "ed-inv",
                                "反色",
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
                    .h(px(30.0))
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
                    .child("全部重置"),
            );

        let crop_stage = div()
            .id("editor-crop-stage")
            .relative()
            .w(px(draw_w))
            .h(px(draw_h))
            .bg(rgb(stage_bg))
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let nx = ((f32::from(ev.position.x) - stage_left) / draw_w).clamp(0.0, 1.0);
                    let ny = ((f32::from(ev.position.y) - stage_top) / draw_h).clamp(0.0, 1.0);
                    let cur = this.editor_edits.crop.clamped();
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
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                let Some(mode) = this.editor_crop_drag else {
                    return;
                };
                let nx = ((f32::from(ev.position.x) - stage_left) / draw_w).clamp(0.0, 1.0);
                let ny = ((f32::from(ev.position.y) - stage_top) / draw_h).clamp(0.0, 1.0);
                match mode {
                    CropDragMode::Move {
                        start_x,
                        start_y,
                        orig,
                    } => {
                        this.editor_edits.crop = CropRect {
                            x: orig.x + (nx - start_x),
                            y: orig.y + (ny - start_y),
                            w: orig.w,
                            h: orig.h,
                        }
                        .clamped();
                    }
                    CropDragMode::Draw { start_x, start_y } => {
                        let mut dx = (nx - start_x).abs().max(0.04);
                        let mut dy = (ny - start_y).abs().max(0.04);
                        if let Some(target_ratio) = this.editor_edits.crop_aspect.ratio() {
                            let norm_ratio = target_ratio * (draw_h / draw_w);
                            dy = dx / norm_ratio;
                            if start_y + dy > 1.0 && ny >= start_y {
                                dy = (1.0 - start_y).max(0.04);
                                dx = dy * norm_ratio;
                            } else if start_y - dy < 0.0 && ny < start_y {
                                dy = start_y.max(0.04);
                                dx = dy * norm_ratio;
                            }
                        }
                        let x = if nx >= start_x { start_x } else { start_x - dx };
                        let y = if ny >= start_y { start_y } else { start_y - dy };
                        this.editor_edits.crop = CropRect { x, y, w: dx, h: dy }.clamped();
                    }
                }
                cx.notify();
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
                    .border_color(rgb(palette.accent)),
            );

        let right = div()
            .w(px(right_w))
            .h(px(right_h))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(crop_stage)
            .child(div().text_color(rgb(palette.text_muted)).child(format!(
                "{out_cw} × {out_ch} px · {}",
                edits.crop_aspect.label()
            )));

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
                            .child("编辑"),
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
                                    .child("取消"),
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
                                    .child("转换格式…"),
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
                                        "保存中…"
                                    } else {
                                        "保存"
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
                                    .child("复制"),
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
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_editor_dialog(cx)),
            )
            .child(card)
    }

    fn render_top_bar(
        &self,
        palette: ThemePalette,
        is_fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rot_deg = (self.rotation_turns % 4) as u16 * 90;
        let active_meta = self.metadata.as_ref().map(|m| {
            let summary = if rot_deg != 0 {
                format!(
                    "{} × {}  ·  {}%  ·  {rot_deg}°",
                    m.width,
                    m.height,
                    self.viewport.zoom_percent()
                )
            } else {
                format!(
                    "{} × {}  ·  {}%",
                    m.width,
                    m.height,
                    self.viewport.zoom_percent()
                )
            };
            (m.file_name.clone(), summary)
        });

        let play_icon = if self.slideshow_active {
            "icons/pause.svg"
        } else {
            "icons/play.svg"
        };
        let play_tip = if self.slideshow_active {
            "暂停幻灯片（F5）"
        } else {
            "幻灯片播放（F5）"
        };
        let full_icon = if is_fullscreen {
            "icons/minimize.svg"
        } else {
            "icons/maximize.svg"
        };
        let full_tip = if is_fullscreen {
            "退出全屏（F11）"
        } else {
            "全屏（F11）"
        };
        #[cfg(target_os = "macos")]
        let open_tip = "打开图片（⌘O）";
        #[cfg(not(target_os = "macos"))]
        let open_tip = "打开图片（Ctrl+O）";
        #[cfg(target_os = "macos")]
        let open_dir_tip = "打开文件夹（⇧⌘O）";
        #[cfg(not(target_os = "macos"))]
        let open_dir_tip = "打开文件夹（Ctrl+Shift+O）";
        #[cfg(target_os = "macos")]
        let copy_tip = "复制图片（⌘C）";
        #[cfg(not(target_os = "macos"))]
        let copy_tip = "复制图片（Ctrl+C）";
        #[cfg(target_os = "macos")]
        let print_tip = "打印（⌘P）";
        #[cfg(not(target_os = "macos"))]
        let print_tip = "打印（Ctrl+P）";
        #[cfg(target_os = "macos")]
        let edit_tip = "编辑与裁剪（⌘E）";
        #[cfg(not(target_os = "macos"))]
        let edit_tip = "编辑与裁剪（Ctrl+E）";
        #[cfg(target_os = "macos")]
        let export_tip = "转换格式（⌘S）";
        #[cfg(not(target_os = "macos"))]
        let export_tip = "转换格式（Ctrl+S）";
        #[cfg(target_os = "macos")]
        let assoc_tip = "设置（⌘,）";
        #[cfg(not(target_os = "macos"))]
        let assoc_tip = "设置（Ctrl+,）";

        let theme = self.theme;

        #[cfg(target_os = "macos")]
        let left_pad = if is_fullscreen { px(20.0) } else { px(88.0) };
        #[cfg(not(target_os = "macos"))]
        let left_pad = px(20.0);

        #[cfg(not(target_os = "macos"))]
        let right_pad = if is_fullscreen { px(20.0) } else { px(0.0) };
        #[cfg(target_os = "macos")]
        let right_pad = px(20.0);

        #[cfg_attr(target_os = "macos", allow(unused_mut))]
        let mut actions = div().flex().items_center().h_full().gap_1().flex_shrink_0();

        if let Some(ref update) = self.available_update {
            let label = format!("更新 v{}", update.version);
            actions = actions.child(
                div()
                    .id("top-bar-update-btn")
                    .tooltip(build_tooltip("发现新版本，点击升级", theme))
                    .h(px(28.0))
                    .px_3()
                    .mr_1()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette.accent))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_error = None;
                        this.show_update_dialog = true;
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        actions = actions
            .child(toolbar_icon_button(
                "open",
                "icons/file-image.svg",
                open_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.open_file_dialog(w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "open-dir",
                "icons/folder.svg",
                open_dir_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.open_folder_dialog(w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "play",
                play_icon,
                play_tip,
                theme,
                palette,
                self.slideshow_active,
                cx.listener(|this, _, w, cx| {
                    this.toggle_slideshow(w, cx);
                }),
            ))
            .child(toolbar_divider(palette))
            .child(toolbar_icon_button(
                "rot-ccw",
                "icons/rotate-ccw.svg",
                "逆时针旋转（Shift+R）",
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.rotate_current(Rotation::Ccw90, w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "rot-cw",
                "icons/rotate-cw.svg",
                "顺时针旋转（R）",
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.rotate_current(Rotation::Cw90, w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "fit",
                "icons/actual-size.svg",
                "实际尺寸 1:1 / 适应窗口（0 / 1）",
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.toggle_fit_actual(w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "info",
                "icons/info.svg",
                "图片信息（I / Alt+Enter）",
                theme,
                palette,
                self.show_info,
                cx.listener(|this, _, _, cx| {
                    this.show_info = !this.show_info;
                    if this.show_info {
                        this.ensure_metadata_details_loaded();
                    }
                    cx.notify();
                }),
            ))
            .child(toolbar_divider(palette))
            .child(toolbar_icon_button(
                "copy",
                "icons/copy.svg",
                copy_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, _, cx| {
                    this.copy_current_to_clipboard(cx);
                }),
            ))
            .child(toolbar_icon_button(
                "edit",
                "icons/crop.svg",
                edit_tip,
                theme,
                palette,
                self.show_editor_dialog,
                cx.listener(|this, _, _, cx| {
                    this.open_editor_dialog(cx);
                }),
            ))
            .child(toolbar_icon_button(
                "export",
                "icons/convert.svg",
                export_tip,
                theme,
                palette,
                self.show_export_dialog,
                cx.listener(|this, _, _, cx| {
                    this.open_export_dialog(false, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "print",
                "icons/printer.svg",
                print_tip,
                theme,
                palette,
                false,
                cx.listener(|this, _, w, cx| {
                    this.print_current(w, cx);
                }),
            ))
            .child(toolbar_icon_button(
                "trash",
                "icons/trash-2.svg",
                "移入回收站（Delete）",
                theme,
                palette,
                false,
                cx.listener(|this, _, _, cx| {
                    this.trash_current(cx);
                }),
            ))
            .child(toolbar_icon_button(
                "assoc",
                "icons/settings.svg",
                assoc_tip,
                theme,
                palette,
                self.show_assoc_dialog,
                cx.listener(|this, _, _, cx| {
                    this.open_assoc_dialog(cx);
                }),
            ))
            .child(toolbar_icon_button(
                "full",
                full_icon,
                full_tip,
                theme,
                palette,
                is_fullscreen,
                cx.listener(|this, _, w, cx| {
                    this.mark_active();
                    w.toggle_fullscreen();
                    cx.notify();
                }),
            ));

        #[cfg(not(target_os = "macos"))]
        if !is_fullscreen {
            actions = actions.child(toolbar_divider(palette)).child(
                div()
                    .flex()
                    .items_center()
                    .h_full()
                    .child(window_control_button(
                        "win-min",
                        "icons/minus.svg",
                        "最小化",
                        theme,
                        WindowControlArea::Min,
                        palette,
                        false,
                        cx.listener(|_, _, w, _| w.minimize_window()),
                    ))
                    .child(window_control_button(
                        "win-max",
                        "icons/square.svg",
                        "最大化 / 还原",
                        theme,
                        WindowControlArea::Max,
                        palette,
                        false,
                        cx.listener(|_, _, w, _| w.zoom_window()),
                    ))
                    .child(window_control_button(
                        "win-close",
                        "icons/x.svg",
                        "关闭",
                        theme,
                        WindowControlArea::Close,
                        palette,
                        true,
                        cx.listener(|_, _, w, _| w.remove_window()),
                    )),
            );
        }

        div()
            .id("top-bar")
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(52.0))
            .pl(left_pad)
            .pr(right_pad)
            .flex()
            .items_center()
            .gap_3()
            .bg(rgb(palette.surface_bg))
            .border_b_1()
            .border_color(rgb(palette.border_color))
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child({
                let mut left = div().flex().items_center().gap_3().min_w_0();
                #[cfg(not(target_os = "macos"))]
                {
                    left = left.child(
                        div()
                            .id("app-logo")
                            .tooltip(build_tooltip("ViewRS", theme))
                            .w(px(22.0))
                            .h(px(22.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(img("app-icon.png").w(px(20.0)).h(px(20.0)).flex_shrink_0()),
                    );
                }
                if let Some((file_name, meta_summary)) = active_meta {
                    #[cfg(not(target_os = "macos"))]
                    {
                        left = left.child(toolbar_divider(palette));
                    }
                    left = left
                        .child(
                            div()
                                .id("titlebar-filename")
                                .tooltip(build_tooltip("双击重命名", theme))
                                .px_1p5()
                                .py(px(3.0))
                                .rounded_md()
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(palette.hover_bg)))
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, event: &MouseDownEvent, w, cx| {
                                        if event.click_count >= 2 {
                                            this.open_rename_dialog(w, cx);
                                        }
                                    }),
                                )
                                .child(file_name),
                        )
                        .child(
                            div()
                                .text_color(rgb(palette.text_muted))
                                .flex_shrink_0()
                                .child(meta_summary),
                        );
                } else {
                    #[cfg(target_os = "macos")]
                    {
                        left = left.child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette.text_primary))
                                .child("ViewRS"),
                        );
                    }
                }
                left
            })
            // 仅将中间空白区设为系统拖拽/双击区，避免误触发两侧按钮点击。
            .child({
                let drag = div()
                    .id("titlebar-drag-region")
                    .flex_1()
                    .h_full()
                    .min_w(px(24.0))
                    .window_control_area(WindowControlArea::Drag);
                #[cfg(not(target_os = "windows"))]
                let drag = drag.on_mouse_down(MouseButton::Left, |event, window, _cx| {
                    if event.click_count >= 2 {
                        window.titlebar_double_click();
                    }
                });
                drag
            })
            .child(actions)
    }

    fn render_bottom_progress(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total = self.files.len().max(1);
        let current = (self.current_index + 1).min(total);
        let ratio = (current as f32 / total as f32).clamp(0.0, 1.0);
        let bar_total_w = 112.0_f32;
        let fill_w = (bar_total_w * ratio).max(4.0);
        let zoom_pct = format!("{}%", self.viewport.zoom_percent());

        let status_label = if self.slideshow_active {
            format!("幻灯片播放 · {current} / {total}")
        } else {
            format!("{current} / {total}")
        };

        let mut left_group = div()
            .flex()
            .flex_1()
            .items_center()
            .gap_3()
            .min_w_0()
            .child(
                div()
                    .id("filmstrip-toggle")
                    .tooltip(build_tooltip("缩略图（G）", self.theme))
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(move |style| {
                        style.bg(rgb(if self.show_filmstrip && self.files.len() >= 2 {
                            palette.active_bg
                        } else {
                            palette.hover_bg
                        }))
                    })
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.mark_active();
                        this.show_filmstrip = !this.show_filmstrip;
                        this.persist_settings();
                        if this.show_filmstrip && this.files.len() >= 2 {
                            this.thumb_loader.schedule(&this.files, this.current_index);
                            this.start_thumb_watcher(w, cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/images.svg")
                            .size(px(15.0))
                            .text_color(rgb(if self.show_filmstrip && self.files.len() >= 2 {
                                palette.accent
                            } else {
                                palette.text_muted
                            })),
                    ),
            );

        if let Some(meta) = self.metadata.as_ref() {
            let mut summary = format!(
                "{}  ·  {} × {}  ·  {}",
                meta.format_label, meta.width, meta.height, meta.file_size
            );
            let rot_deg = (self.rotation_turns % 4) as u16 * 90;
            if rot_deg != 0 {
                summary.push_str(&format!("  ·  {rot_deg}°"));
            }
            left_group = left_group.child(
                div()
                    .text_color(rgb(palette.text_muted))
                    .truncate()
                    .child(summary),
            );
        }

        if let Some(image) = self.current_image.as_ref()
            && image.is_animated()
        {
            let frame_total = image.frame_count();
            let frame_cur = (self.anim_frame_idx % frame_total) + 1;
            let icon_path = if self.anim_playing {
                "icons/pause.svg"
            } else {
                "icons/play.svg"
            };
            let tip = if self.anim_playing {
                "暂停动图（Space）"
            } else {
                "播放动图（Space）"
            };
            left_group = left_group.child(
                div()
                    .id("anim-toggle-btn")
                    .tooltip(build_tooltip(tip, self.theme))
                    .px_2()
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_animation(cx);
                    }))
                    .child(
                        svg()
                            .path(icon_path)
                            .size(px(12.0))
                            .text_color(rgb(palette.accent)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .whitespace_nowrap()
                            .text_color(rgb(palette.text_primary))
                            .child(format!("{frame_cur}/{frame_total}")),
                    ),
            );
        }

        let center_group = div()
            .flex()
            .items_center()
            .justify_center()
            .gap_3()
            .flex_shrink_0()
            .child(
                div()
                    .min_w(px(48.0))
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .text_color(rgb(palette.text_muted))
                    .child(status_label),
            )
            .child(
                div()
                    .w(px(bar_total_w))
                    .h(px(3.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(palette.track_bg))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(px(fill_w))
                            .rounded_full()
                            .bg(rgb(palette.accent)),
                    ),
            );

        let right_group = div()
            .flex()
            .flex_1()
            .min_w(px(120.0))
            .items_center()
            .justify_end()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("zoom-out-btn")
                            .tooltip(build_tooltip("缩小（-）", self.theme))
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.zoom_center(1.0 / ZOOM_STEP, w, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/minus.svg")
                                    .size(px(14.0))
                                    .flex_shrink_0()
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    )
                    .child(
                        div()
                            .id("zoom-toggle-btn")
                            .tooltip(build_tooltip("切换缩放比例（0 / 1）", self.theme))
                            .h(px(28.0))
                            .w(px(56.0))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .text_color(rgb(palette.text_primary))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.toggle_fit_actual(w, cx);
                            }))
                            .child(zoom_pct),
                    )
                    .child(
                        div()
                            .id("zoom-in-btn")
                            .tooltip(build_tooltip("放大（+）", self.theme))
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.zoom_center(ZOOM_STEP, w, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/plus.svg")
                                    .size(px(14.0))
                                    .flex_shrink_0()
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    ),
            );

        div()
            .id("bottom-status-bar")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(40.0))
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .bg(rgb(palette.surface_bg))
            .border_t_1()
            .border_color(rgb(palette.border_color))
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child(left_group)
            .child(center_group)
            .child(right_group)
    }

    fn render_filmstrip(&self, palette: ThemePalette, cx: &mut Context<Self>) -> impl IntoElement {
        const THUMB_W: f32 = 64.0;
        const THUMB_GAP: f32 = 6.0;
        const STRIP_PAD: f32 = 12.0;

        let max_strip_w = (self.viewport_size.0 - 64.0).clamp(240.0, 760.0);
        let max_visible = (((max_strip_w - STRIP_PAD + THUMB_GAP) / (THUMB_W + THUMB_GAP)).floor()
            as usize)
            .max(3);
        let total = self.files.len();
        let (start, end) = if total <= max_visible {
            (0, total)
        } else {
            let half = max_visible / 2;
            let mut s = self.current_index.saturating_sub(half);
            if s + max_visible > total {
                s = total.saturating_sub(max_visible);
            }
            (s, (s + max_visible).min(total))
        };

        let mut strip = div()
            .id("filmstrip")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let dy = match event.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 40.0,
                };
                if dy > f32::EPSILON {
                    this.step_image(-1, cx);
                } else if dy < -f32::EPSILON {
                    this.step_image(1, cx);
                }
            }))
            .absolute()
            .bottom(px(48.0))
            .max_w(px(max_strip_w))
            .p(px(6.0))
            .flex()
            .items_center()
            .gap(px(THUMB_GAP))
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .overflow_hidden();

        for (idx, path) in self.files.iter().enumerate().take(end).skip(start) {
            let is_active = idx == self.current_index;
            let border_color = if is_active {
                palette.accent
            } else {
                palette.border_color
            };
            let thumb = self.thumbs.get(path).or_else(|| {
                self.cache
                    .get_rotated(path, 0)
                    .map(|d| Arc::clone(&d.render_image))
            });

            let mut item = div()
                .id(("thumb", idx))
                .w(px(THUMB_W))
                .h(px(44.0))
                .flex_shrink_0()
                .rounded(px(6.0))
                .overflow_hidden()
                .cursor_pointer()
                .bg(rgb(palette.checker_bg))
                .border_2()
                .border_color(rgb(border_color))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.jump_to_index(idx, cx);
                }));

            if let Some(render_image) = thumb {
                item = item.child(img(render_image).size_full());
            }

            strip = strip.child(item);
        }

        strip
    }

    fn render_info_overlay(&self, palette: ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let Some(meta) = self.metadata.as_ref() else {
            return div().into_any_element();
        };

        let mut panel = div()
            .id("info-overlay")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .top(px(68.0))
            .right_4()
            .w(px(308.0))
            .max_h(px(540.0))
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_xl()
            .bg(rgb(palette.surface_bg))
            .border_1()
            .border_color(rgb(palette.border_color))
            .text_xs()
            .text_color(rgb(palette.text_primary))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("图片信息"))
                    .child(
                        div()
                            .id("info-close-btn")
                            .w(px(22.0))
                            .h(px(22.0))
                            .rounded_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(palette.hover_bg)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_info = false;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(12.0))
                                    .text_color(rgb(palette.text_muted)),
                            ),
                    ),
            )
            .child(info_row("文件名", &meta.file_name, palette))
            .child(info_row(
                "尺寸",
                &format!("{} × {} px", meta.width, meta.height),
                palette,
            ))
            .child(info_row("体积", &meta.file_size, palette))
            .child(info_row("格式", &meta.format_label, palette));

        if let Some(image) = self.current_image.as_ref()
            && image.is_animated()
        {
            panel = panel.child(info_row(
                "动图帧数",
                &format!("{} 帧", image.frame_count()),
                palette,
            ));
        }

        if let Some(ref camera) = meta.camera {
            panel = panel.child(info_row("相机", camera, palette));
        }
        if let Some(ref lens) = meta.lens {
            panel = panel.child(info_row("镜头", lens, palette));
        }
        if let Some(ref aperture) = meta.aperture {
            panel = panel.child(info_row("光圈", aperture, palette));
        }
        if let Some(ref shutter) = meta.shutter_speed {
            panel = panel.child(info_row("快门", shutter, palette));
        }
        if let Some(ref iso) = meta.iso {
            panel = panel.child(info_row("ISO", iso, palette));
        }
        if let Some(ref taken_at) = meta.taken_at {
            panel = panel.child(info_row("拍摄时间", taken_at, palette));
        }
        if let Some(ref orientation) = meta.orientation {
            panel = panel.child(info_row("原始方向", orientation, palette));
        }
        if let Some(ref software) = meta.software {
            panel = panel.child(info_row("软件", software, palette));
        }

        if let Some(ref gps) = meta.gps {
            let coords = gps.formatted_coords();
            let map_url = gps.map_url();
            panel = panel
                .child(div().h(px(1.0)).my_1().bg(rgb(palette.border_color)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child("GPS 位置"))
                .child(info_row("坐标", &coords, palette));
            if let Some(alt) = gps.altitude_m {
                panel = panel.child(info_row("海拔", &format!("{alt:.1} m"), palette));
            }
            panel = panel.child(
                div()
                    .id("open-gps-map-btn")
                    .mt_1()
                    .px_3()
                    .py_1()
                    .self_start()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .text_color(rgb(palette.accent))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(palette.hover_bg)))
                    .on_click(
                        cx.listener(move |this, _, _, cx| match open_map_url(&map_url) {
                            Ok(()) => this.show_toast("已在浏览器中打开地图位置", false, cx),
                            Err(err) => this.show_toast(err, true, cx),
                        }),
                    )
                    .child("在地图中打开 ↗"),
            );
        }

        if let Some(ref ai) = meta.ai {
            panel = panel
                .child(div().h(px(1.0)).my_1().bg(rgb(palette.border_color)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("AI 生成信息"))
                        .child(
                            div()
                                .px_2()
                                .py(px(2.0))
                                .rounded_md()
                                .bg(rgb(palette.hover_bg))
                                .text_color(rgb(palette.accent))
                                .child(ai.source.clone()),
                        ),
                );
            if let Some(ref prompt) = ai.prompt {
                let full_prompt = prompt.clone();
                let display_prompt = truncate_chars(prompt, 320);
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_color(rgb(palette.text_muted)).child("提示词"))
                                .child(
                                    div()
                                        .id("copy-ai-prompt-btn")
                                        .px_2()
                                        .py(px(1.0))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(rgb(palette.border_color))
                                        .text_color(rgb(palette.accent))
                                        .cursor_pointer()
                                        .hover(move |style| style.bg(rgb(palette.hover_bg)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            match Clipboard::new()
                                                .and_then(|mut cb| cb.set_text(full_prompt.clone()))
                                            {
                                                Ok(()) => {
                                                    this.show_toast("已复制提示词", false, cx)
                                                }
                                                Err(err) => this.show_toast(
                                                    format!("复制失败：{err}"),
                                                    true,
                                                    cx,
                                                ),
                                            }
                                        }))
                                        .child("复制"),
                                ),
                        )
                        .child(
                            div()
                                .p_2()
                                .rounded_md()
                                .bg(rgb(palette.canvas_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .text_color(rgb(palette.text_primary))
                                .child(display_prompt),
                        ),
                );
            }
            if let Some(ref neg) = ai.negative_prompt {
                let display_neg = truncate_chars(neg, 220);
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_color(rgb(palette.text_muted))
                                .child("反向提示词"),
                        )
                        .child(
                            div()
                                .p_2()
                                .rounded_md()
                                .bg(rgb(palette.canvas_bg))
                                .border_1()
                                .border_color(rgb(palette.border_color))
                                .text_color(rgb(palette.text_muted))
                                .child(display_neg),
                        ),
                );
            }
            if let Some(ref params) = ai.params {
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_color(rgb(palette.text_muted)).child("参数"))
                        .child(
                            div()
                                .text_color(rgb(palette.text_primary))
                                .child(truncate_chars(params, 260)),
                        ),
                );
            }
        }

        panel.into_any_element()
    }

    fn render_print_dialog(
        &self,
        image: &Arc<DecodedImage>,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
            .unwrap_or("图片")
            .to_owned();
        let dialog_title = if selected_count > 1 {
            format!("批量打印（已选 {selected_count} / {total_files} 张）")
        } else {
            format!("{preview_file_name} - 打印")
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
            format!("自动·{}", resolved_orient.label())
        } else {
            resolved_orient.label().to_owned()
        };
        let preview_caption = format!(
            "{} · {:.0} × {:.0} mm · {} · {} · {} 份",
            settings.paper.label(),
            mm_w,
            mm_h,
            orient_desc,
            settings.fit.label(),
            settings.copies
        );

        let selected_printer_label = settings.printer.clone().unwrap_or_else(|| {
            if self.printers_loading {
                "正在读取打印机…".to_owned()
            } else {
                "系统默认打印机".to_owned()
            }
        });

        let mut printer_section = div().flex().flex_col().gap_1().child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child("打印机"),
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
                orient.label(),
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
                    .child("方向"),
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
                    .child("纸张大小"),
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
                    .child("适合方式"),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(print_segment_btn(
                        "print-fit-contain",
                        "完整适合",
                        settings.fit == print::PrintFit::Contain,
                        palette,
                        cx.listener(|this, _, _, cx| {
                            this.print_settings.fit = print::PrintFit::Contain;
                            cx.notify();
                        }),
                    ))
                    .child(print_segment_btn(
                        "print-fit-cover",
                        "填充页面",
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
                margin.label(),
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
                    .child("页边距"),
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
                    .child("份数"),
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
                    "当前",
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
                    "全部",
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
                    "自选",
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
                        .child("打印范围")
                        .child(format!("已选 {selected_count} / {total_files}")),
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
                        .unwrap_or("未命名")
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
            "正在打印…".to_owned()
        } else if selected_count > 1 {
            format!("打印 ({selected_count} 页)")
        } else {
            "打印".to_owned()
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
                                .child("取消"),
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

    fn render_empty_state(
        &self,
        palette: ThemePalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .text_color(rgb(palette.text_muted))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text_primary))
                    .child("拖放图片或文件夹到此处"),
            )
            .child({
                let primary_fg = match self.theme {
                    ThemeMode::Dark => 0x131314,
                    ThemeMode::Light => 0xffffff,
                };
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .mt_1()
                    .child(
                        div()
                            .id("empty-open-btn")
                            .h(px(38.0))
                            .px_5()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(palette.accent))
                            .hover(move |style| style.opacity(0.9))
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(primary_fg))
                            .on_click(cx.listener(|this, _, w, cx| this.open_file_dialog(w, cx)))
                            .child("打开图片…"),
                    )
                    .child(
                        div()
                            .id("empty-folder-btn")
                            .h(px(38.0))
                            .px_5()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .hover(move |style| style.bg(rgb(palette.hover_bg)))
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette.text_primary))
                            .on_click(cx.listener(|this, _, w, cx| this.open_folder_dialog(w, cx)))
                            .child("打开文件夹…"),
                    )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .mt_2()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(format!("ViewRS v{}", updater::CURRENT_VERSION))
                    .child("·")
                    .child(
                        div()
                            .id("empty-assoc-btn")
                            .cursor_pointer()
                            .text_color(rgb(palette.accent))
                            .hover(move |style| style.opacity(0.8))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_assoc_dialog(cx);
                            }))
                            .child("设置"),
                    ),
            )
    }
}

impl Render for ViewRsApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.theme.palette();
        let is_fullscreen = window.is_fullscreen();
        let canvas_bg = if is_fullscreen {
            0x000000
        } else {
            palette.canvas_bg
        };

        if !is_fullscreen {
            self.chrome_visible = true;
        } else if let Some(timeout) = self.settings.fullscreen_hide_timeout()
            && self.current_image.is_some()
            && !self.show_info
            && !self.show_print_dialog
            && !self.show_update_dialog
            && !self.show_export_dialog
            && !self.show_editor_dialog
            && !self.show_assoc_dialog
            && !self.is_dragging
            && !self.slideshow_active
            && self.last_activity.elapsed() > timeout
        {
            self.chrome_visible = false;
        }

        let new_size = self.stage_size(window);
        if (new_size.0 - self.viewport_size.0).abs() > 0.5
            || (new_size.1 - self.viewport_size.1).abs() > 0.5
        {
            self.viewport_size = new_size;
            if let Some(image) = self.current_image.as_ref() {
                self.viewport.on_resize(
                    image.orig_width as f32,
                    image.orig_height as f32,
                    new_size.0,
                    new_size.1,
                );
            }
        }
        self.maybe_upgrade_proxy_to_full(window, cx);

        let mut canvas = div()
            .id("viewrs-root")
            .key_context("ViewRs")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(canvas_bg))
            .on_action(cx.listener(|this, _: &OpenFile, w, cx| this.open_file_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &OpenFolder, w, cx| this.open_folder_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &PrevImage, _, cx| this.step_image(-1, cx)))
            .on_action(cx.listener(|this, _: &NextImage, _, cx| this.step_image(1, cx)))
            .on_action(cx.listener(|this, _: &FirstImage, _, cx| this.jump_to_index(0, cx)))
            .on_action(cx.listener(|this, _: &LastImage, _, cx| {
                let last = this.files.len().saturating_sub(1);
                this.jump_to_index(last, cx);
            }))
            .on_action(cx.listener(|this, _: &FitWindow, w, cx| this.set_fit_window(w, cx)))
            .on_action(cx.listener(|this, _: &ActualSize, w, cx| this.set_actual_size(w, cx)))
            .on_action(
                cx.listener(|this, _: &ToggleFitOrActual, w, cx| this.toggle_fit_actual(w, cx)),
            )
            .on_action(cx.listener(|this, _: &ZoomIn, w, cx| this.zoom_center(ZOOM_STEP, w, cx)))
            .on_action(
                cx.listener(|this, _: &ZoomOut, w, cx| this.zoom_center(1.0 / ZOOM_STEP, w, cx)),
            )
            .on_action(cx.listener(|this, _: &RotateCw, w, cx| {
                this.rotate_current(Rotation::Cw90, w, cx);
            }))
            .on_action(cx.listener(|this, _: &RotateCcw, w, cx| {
                this.rotate_current(Rotation::Ccw90, w, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleFullscreen, w, cx| {
                this.mark_active();
                w.toggle_fullscreen();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSlideshow, w, cx| {
                this.toggle_slideshow(w, cx);
            }))
            .on_action(cx.listener(|this, _: &Escape, w, cx| this.handle_escape(w, cx)))
            .on_action(cx.listener(|this, _: &CopyImage, _, cx| {
                this.copy_current_to_clipboard(cx);
            }))
            .on_action(cx.listener(|this, _: &PrintImage, w, cx| this.print_current(w, cx)))
            .on_action(cx.listener(|this, _: &TrashImage, _, cx| this.trash_current(cx)))
            .on_action(cx.listener(|this, _: &ToggleInfo, _, cx| {
                this.mark_active();
                this.show_info = !this.show_info;
                if this.show_info {
                    this.ensure_metadata_details_loaded();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleCheckerboard, _, cx| {
                this.mark_active();
                this.show_checkerboard = !this.show_checkerboard;
                this.persist_settings();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, _, cx| {
                this.mark_active();
                this.theme = this.theme.toggle();
                this.persist_settings();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleFilmstrip, w, cx| {
                this.mark_active();
                this.show_filmstrip = !this.show_filmstrip;
                this.persist_settings();
                if this.show_filmstrip && this.files.len() >= 2 {
                    this.thumb_loader.schedule(&this.files, this.current_index);
                    this.start_thumb_watcher(w, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleAnimation, _, cx| {
                this.toggle_animation(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenExport, _, cx| {
                this.open_export_dialog(false, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenEditor, _, cx| {
                this.open_editor_dialog(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenAssociations, _, cx| {
                this.open_assoc_dialog(cx);
            }))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                if let Some(first) = paths.paths().first() {
                    this.open_path(first, w, cx);
                    if this.show_filmstrip {
                        this.start_thumb_watcher(w, cx);
                    }
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up));

        let transition_mode = self.settings.transition_mode;
        let duration_ms = transition_duration_ms(transition_mode);
        let transition_raw: Option<f32> = if duration_ms <= 0.0 || self.current_image.is_none() {
            self.transition_pending = false;
            self.transition_start = None;
            self.clear_transition_prev(cx);
            None
        } else if self.transition_pending {
            self.transition_pending = false;
            self.transition_start = Some(Instant::now());
            window.request_animation_frame();
            Some(0.0)
        } else if let Some(started) = self.transition_start {
            let raw = (started.elapsed().as_secs_f32() * 1000.0 / duration_ms).clamp(0.0, 1.0);
            if raw >= 1.0 {
                self.transition_start = None;
                self.clear_transition_prev(cx);
                None
            } else {
                window.request_animation_frame();
                Some(raw)
            }
        } else {
            None
        };

        if let Some(image) = self.current_image.as_ref() {
            let top_inset = if is_fullscreen { 0.0 } else { 52.0 };
            let bottom_inset = if is_fullscreen || self.files.is_empty() {
                0.0
            } else if self.show_filmstrip && self.files.len() >= 2 {
                104.0
            } else {
                40.0
            };

            let slide_dist = (self.viewport_size.0 * 0.36).clamp(180.0, 420.0);
            let (anim_dx, anim_scale, anim_opacity, prev_dx, prev_scale, prev_opacity) =
                match (transition_mode, transition_raw) {
                    (TransitionMode::None, _) | (_, None) => {
                        (0.0_f32, 1.0_f32, 1.0_f32, 0.0_f32, 1.0_f32, 0.0_f32)
                    }
                    (TransitionMode::Fade, Some(raw)) => {
                        let ease = 1.0 - (1.0 - raw).powi(3);
                        (0.0, 1.0, ease, 0.0, 1.0, 1.0 - ease)
                    }
                    (TransitionMode::Slide, Some(raw)) => {
                        let ease = 1.0 - (1.0 - raw).powi(4);
                        let dir = f32::from(self.transition_dir);
                        let in_dx = dir * slide_dist * (1.0 - ease);
                        let out_dx = -dir * slide_dist * ease;
                        let in_alpha = ease.powf(0.65);
                        let out_alpha = (1.0 - ease).powf(1.15);
                        (in_dx, 1.0, in_alpha, out_dx, 1.0, out_alpha)
                    }
                    (TransitionMode::Zoom, Some(raw)) => {
                        let ease = 1.0 - (1.0 - raw).powi(4);
                        (
                            0.0,
                            0.90 + 0.10 * ease,
                            ease.powf(0.75),
                            0.0,
                            1.0 + 0.04 * ease,
                            (1.0 - ease).powf(1.2),
                        )
                    }
                };

            let draw_w = image.orig_width as f32 * self.viewport.zoom();
            let draw_h = image.orig_height as f32 * self.viewport.zoom();
            // 使用唯一键 (当前索引, 旋转次数, 代理/原图标志) 避免 GPUI 复用旧布局或纹理节点。
            let frame_id = (
                "image-frame",
                self.current_index.wrapping_mul(8)
                    + usize::from(self.rotation_turns % 4)
                    + usize::from(!image.is_proxy) * 4,
            );

            let mut frame = div()
                .id(frame_id)
                .relative()
                .flex_shrink_0()
                .left(px(self.viewport.pan_x() + anim_dx))
                .top(px(self.viewport.pan_y()))
                .w(px(draw_w * anim_scale))
                .h(px(draw_h * anim_scale))
                .opacity(anim_opacity);

            if self.show_checkerboard {
                frame = frame
                    .bg(rgb(palette.checker_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color));
            }

            let active_render_image = image
                .animation
                .as_ref()
                .and_then(|anim| anim.frame_at(self.anim_frame_idx))
                .map_or_else(
                    || Arc::clone(&image.render_image),
                    |frame| Arc::clone(&frame.render_image),
                );
            frame = frame.child(img(active_render_image).size_full());

            // 独立 Flex 画布舞台：pan_x / pan_y 为 0 时严格水平垂直居中，不再依赖易陈旧的绝对坐标。
            let mut stage = div()
                .absolute()
                .top(px(top_inset))
                .bottom(px(bottom_inset))
                .left_0()
                .right_0()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center();

            if prev_opacity > 0.005
                && let Some(prev) = self.transition_prev.as_ref()
            {
                let mut prev_frame = div()
                    .id(("image-prev-frame", prev.frame_id_seed))
                    .relative()
                    .flex_shrink_0()
                    .left(px(prev.pan_x + prev_dx))
                    .top(px(prev.pan_y))
                    .w(px(prev.draw_w * prev_scale))
                    .h(px(prev.draw_h * prev_scale))
                    .opacity(prev_opacity);
                if self.show_checkerboard {
                    prev_frame = prev_frame
                        .bg(rgb(palette.checker_bg))
                        .border_1()
                        .border_color(rgb(palette.border_color));
                }
                prev_frame =
                    prev_frame.child(img(Arc::clone(&prev.image.render_image)).size_full());
                stage = stage.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(prev_frame),
                );
            }

            stage = stage.child(frame);
            stage = if self.is_dragging {
                stage.cursor_grabbing()
            } else {
                stage.cursor_grab()
            };

            let show_nav_buttons = self.files.len() > 1
                && !self.has_modal_dialog()
                && (self.settings.nav_buttons_hide_timeout().is_none() || self.nav_buttons_visible);
            if show_nav_buttons {
                let theme = self.theme;
                stage = stage
                    .child(
                        div()
                            .id("stage-prev-btn")
                            .tooltip(build_tooltip("上一张（←）", theme))
                            .absolute()
                            .left_4()
                            .w(px(38.0))
                            .h(px(38.0))
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .opacity(0.72)
                            .hover(move |s| s.opacity(1.0).bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.step_image(-1, cx)))
                            .child(
                                svg()
                                    .path("icons/chevron-left.svg")
                                    .size(px(18.0))
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    )
                    .child(
                        div()
                            .id("stage-next-btn")
                            .tooltip(build_tooltip("下一张（→）", theme))
                            .absolute()
                            .right_4()
                            .w(px(38.0))
                            .h(px(38.0))
                            .rounded_full()
                            .bg(rgb(palette.surface_bg))
                            .border_1()
                            .border_color(rgb(palette.border_color))
                            .opacity(0.72)
                            .hover(move |s| s.opacity(1.0).bg(rgb(palette.hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.step_image(1, cx)))
                            .child(
                                svg()
                                    .path("icons/chevron-right.svg")
                                    .size(px(18.0))
                                    .text_color(rgb(palette.text_primary)),
                            ),
                    );
            }

            canvas = canvas.child(stage);
        } else {
            canvas = canvas.child(self.render_empty_state(palette, cx));
        }

        if !is_fullscreen || self.chrome_visible || self.current_image.is_none() {
            canvas = canvas.child(self.render_top_bar(palette, window.is_fullscreen(), cx));
            if !self.files.is_empty() {
                if self.show_filmstrip && self.files.len() >= 2 {
                    canvas = canvas.child(self.render_filmstrip(palette, cx));
                }
                canvas = canvas.child(self.render_bottom_progress(palette, cx));
            }
        }

        if self.show_info && self.metadata.is_some() {
            canvas = canvas.child(self.render_info_overlay(palette, cx));
        }

        if self.show_print_dialog
            && let Some(image) = self.current_image.as_ref()
        {
            canvas = canvas.child(self.render_print_dialog(image, palette, cx));
        }

        if self.show_export_dialog
            && let Some(image) = self.current_image.as_ref()
        {
            canvas = canvas.child(self.render_export_dialog(image, palette, cx));
        }

        if self.show_editor_dialog {
            canvas = canvas.child(self.render_editor_dialog(palette, window, cx));
        }

        if self.show_update_dialog && self.available_update.is_some() {
            canvas = canvas.child(self.render_update_dialog(palette, cx));
        }

        if self.show_whats_new {
            canvas = canvas.child(self.render_whats_new_dialog(palette, cx));
        }

        if self.show_assoc_dialog {
            canvas = canvas.child(self.render_assoc_dialog(palette, cx));
        }

        if self.show_trash_confirm {
            canvas = canvas.child(self.render_trash_confirm_dialog(palette, cx));
        }

        if self.show_rename_dialog {
            canvas = canvas.child(self.render_rename_dialog(palette, cx));
        }

        if let Some(ref message) = self.toast {
            canvas = canvas.child(
                div()
                    .id("toast-pill")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clear_toast(cx);
                    }))
                    .absolute()
                    .bottom(px(if self.show_filmstrip && self.files.len() >= 2 {
                        112.0
                    } else {
                        48.0
                    }))
                    .max_w(px(560.0))
                    .px_4()
                    .py_2()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .rounded_full()
                    .bg(rgb(palette.surface_bg))
                    .border_1()
                    .border_color(rgb(palette.border_color))
                    .text_xs()
                    .text_color(rgb(palette.text_primary))
                    .child(message.clone()),
            );
        }

        canvas
    }
}

/// 将多行或超长提示清洗为单行文本（最多 96 字符），避免错误日志撑爆底部气泡。
fn sanitize_toast_message(raw: &str) -> String {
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

fn current_viewport_size(window: &Window) -> (f32, f32) {
    let size = window.viewport_size();
    (
        f32::from(size.width).max(1.0),
        (f32::from(size.height) - 92.0).max(1.0),
    )
}

fn toolbar_divider(palette: ThemePalette) -> Div {
    div()
        .w(px(1.0))
        .h(px(18.0))
        .mx_1()
        .flex_shrink_0()
        .bg(rgb(palette.border_color))
}

struct SimpleTooltip {
    text: &'static str,
    theme: ThemeMode,
}

impl Render for SimpleTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (bg, fg, border) = match self.theme {
            ThemeMode::Dark => (0x282a2c, 0xe3e3e3, 0x3c4043),
            ThemeMode::Light => (0x1f1f1f, 0xffffff, 0x1f1f1f),
        };
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(rgb(bg))
            .border_1()
            .border_color(rgb(border))
            .text_xs()
            .text_color(rgb(fg))
            .child(self.text)
    }
}

fn build_tooltip(
    text: &'static str,
    theme: ThemeMode,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| cx.new(|_| SimpleTooltip { text, theme }).into()
}

fn toolbar_icon_button(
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
        .w(px(32.0))
        .h(px(32.0))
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
                .size(px(16.0))
                .text_color(rgb(icon_color)),
        );

    if active {
        btn = btn.bg(rgb(palette.active_bg));
    }
    btn
}

fn print_segment_btn(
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
        .h(px(30.0))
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

fn info_row(label: &'static str, value: &str, palette: ThemePalette) -> Div {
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

fn option_chip(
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
        .h(px(30.0))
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

fn editor_stepper_row(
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

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::too_many_arguments)]
fn window_control_button(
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
        .h(px(52.0))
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

/// 为不同图片扩展名返回一致的图标路径与低饱和色卡，用于设置面板默认应用 Cell 行。
fn assoc_icon_style(
    ext: &str,
    theme: ThemeMode,
    palette: ThemePalette,
) -> (&'static str, u32, u32) {
    let dark = theme == ThemeMode::Dark;
    match ext {
        "jpg" | "jpeg" => (
            "icons/file-image.svg",
            if dark { 0x213148 } else { 0xe8f0fe },
            if dark { 0x8ab4f8 } else { 0x1a73e8 },
        ),
        "png" => (
            "icons/grid-2x2.svg",
            if dark { 0x1b3329 } else { 0xe6f4ea },
            if dark { 0x81c995 } else { 0x188038 },
        ),
        "webp" | "gif" => (
            "icons/play.svg",
            if dark { 0x2c2440 } else { 0xf3e8fd },
            if dark { 0xc58af9 } else { 0x8430ce },
        ),
        "svg" | "svgz" => (
            "icons/crop.svg",
            if dark { 0x382c1a } else { 0xfef7e0 },
            if dark { 0xfdd663 } else { 0xb06000 },
        ),
        "jxl" | "avif" => (
            "icons/images.svg",
            if dark { 0x1a3338 } else { 0xe4f7fb },
            if dark { 0x78d9ec } else { 0x007b83 },
        ),
        _ => (
            "icons/file-image.svg",
            palette.canvas_bg,
            palette.text_muted,
        ),
    }
}

fn prev_char_boundary(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    s[..clamped]
        .char_indices()
        .next_back()
        .map_or(0, |(idx, _)| idx)
}

fn next_char_boundary(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    s[clamped..]
        .chars()
        .next()
        .map_or(s.len(), |ch| clamped + ch.len_utf8())
}

fn utf8_to_utf16_offset(s: &str, utf8_idx: usize) -> usize {
    s[..utf8_idx.min(s.len())].encode_utf16().count()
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
        if self.rename_select_all {
            Some(UTF16Selection {
                range: 0..self.rename_stem.encode_utf16().count(),
                reversed: false,
            })
        } else {
            let pos = utf8_to_utf16_offset(&self.rename_stem, self.rename_cursor);
            Some(UTF16Selection {
                range: pos..pos,
                reversed: false,
            })
        }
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
        } else if self.rename_select_all {
            self.rename_select_all = false;
            0..self.rename_stem.len()
        } else {
            let pos = self.rename_cursor.min(self.rename_stem.len());
            pos..pos
        };
        let start = replace_range.start.min(self.rename_stem.len());
        let end = replace_range.end.min(self.rename_stem.len()).max(start);
        self.rename_stem.replace_range(start..end, &clean);
        self.rename_cursor = start + clean.len();
        self.rename_marked_range = None;
        self.rename_select_all = false;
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
        } else if self.rename_select_all {
            self.rename_select_all = false;
            0..self.rename_stem.len()
        } else {
            let pos = self.rename_cursor.min(self.rename_stem.len());
            pos..pos
        };
        let start = replace_range.start.min(self.rename_stem.len());
        let end = replace_range.end.min(self.rename_stem.len()).max(start);
        self.rename_stem.replace_range(start..end, new_text);
        if new_text.is_empty() {
            self.rename_marked_range = None;
            self.rename_cursor = start;
        } else {
            self.rename_marked_range = Some(start..(start + new_text.len()));
            self.rename_cursor = match new_selected_range_utf16 {
                Some(sel) => start + utf16_to_utf8_offset(new_text, sel.end),
                None => start + new_text.len(),
            };
        }
        self.rename_select_all = false;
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
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.rename_stem.encode_utf16().count())
    }
}
