//! ViewRS 用户偏好设置与轻量本地持久化（零外部依赖）。
//!
//! 配置文件默认保存在各平台标准用户配置目录：
//! - Windows: `%APPDATA%\ViewRS\settings.ini`
//! - macOS: `~/Library/Application Support/ViewRS/settings.ini`
//! - Linux: `$XDG_CONFIG_HOME/viewrs/settings.ini` 或 `~/.config/viewrs/settings.ini`
//!
//! 便携模式：若可执行文件同级目录存在 `portable` / `portable.txt` 标记文件或已存在 `data/settings.ini`，
//! 则优先将所有配置、缓存、锁文件与更新暂存目录放在 `<exe_dir>/data/`；若该目录不可写，则安全回退至标准配置目录。

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use crate::i18n::{LanguagePref, Locale, TextKey};
use crate::print::{
    PaperSize, PrintColorMode, PrintDuplex, PrintFit, PrintMargin, PrintOrientation,
};

/// 可选的幻灯片自动切换间隔（秒）。
pub const SLIDESHOW_INTERVAL_OPTIONS: &[u64] = &[1, 2, 3, 5, 8, 10];
/// 可选的滚轮缩放步进百分比（`12` 表示每次 `1.12×`）。
pub const WHEEL_ZOOM_OPTIONS: &[u8] = &[10, 12, 20, 25];
/// 可选的缩略图同时显示数量（奇数，保证当前图片对称居中）。
pub const FILMSTRIP_COUNT_OPTIONS: &[u8] = &[5, 7, 9, 11, 15];
/// 工具栏「不显示」哨兵值（持久化为 `toolbar_hide_secs=off`）。
pub const TOOLBAR_HIDE_OFF: u64 = u64::MAX;
/// 可选的工具栏显示策略（窗口与全屏统一生效：`TOOLBAR_HIDE_OFF` 表示不显示，`0` 表示常驻）。
pub const TOOLBAR_HIDE_OPTIONS: &[u64] = &[TOOLBAR_HIDE_OFF, 2, 3, 5, 0];
/// 左右切换按钮「不显示」哨兵值（持久化为 `nav_buttons_hide_secs=off`）。
pub const NAV_BUTTONS_OFF: u64 = u64::MAX;
/// 可选的左右切换按钮显示策略（窗口与全屏统一生效：`NAV_BUTTONS_OFF` 表示不显示，`0` 表示常驻）。
pub const NAV_BUTTONS_HIDE_OPTIONS: &[u64] = &[NAV_BUTTONS_OFF, 2, 3, 5, 0];

/// 打开或手动切换图片时的默认缩放策略。
/// 打开或切换图片时的默认显示模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageOpenZoom {
    #[default]
    Remember,
    FitWindow,
    ActualSize,
    FramelessFit,
}

impl ImageOpenZoom {
    pub const ALL: &'static [Self] = &[
        Self::Remember,
        Self::FitWindow,
        Self::ActualSize,
        Self::FramelessFit,
    ];

    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Remember => locale.t(TextKey::SettingsZoomLastChoice),
            Self::FitWindow => locale.t(TextKey::CommonFitToWindow),
            Self::ActualSize => locale.t(TextKey::SettingsZoomOneToOne),
            Self::FramelessFit => locale.t(TextKey::MenuFramelessFit),
        }
    }

    const fn as_key(self) -> &'static str {
        match self {
            Self::Remember => "remember",
            Self::FitWindow => "fit",
            Self::ActualSize => "actual",
            Self::FramelessFit => "frameless",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "remember" => Some(Self::Remember),
            "fit" => Some(Self::FitWindow),
            "actual" => Some(Self::ActualSize),
            "frameless" => Some(Self::FramelessFit),
            _ => None,
        }
    }
}

/// 切图过渡动画模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransitionMode {
    /// 关闭过渡动画，立即切换。
    None,
    /// 柔和淡入（默认）。
    #[default]
    Fade,
    /// 随翻图方向轻滑动 + 淡入。
    Slide,
    /// 轻微缩放 + 淡入。
    Zoom,
}

/// 鼠标滚轮默认行为模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WheelAction {
    /// 滚轮缩放，按住 Ctrl/Cmd + 滚轮切图（默认）。
    #[default]
    Zoom,
    /// 滚轮切图，按住 Ctrl/Cmd + 滚轮缩放。
    Navigate,
}

impl WheelAction {
    /// 全部滚轮行为选项。
    pub const ALL: &'static [Self] = &[Self::Zoom, Self::Navigate];

    /// 面向界面的短标签（同时标明按住 Ctrl / ⌘ 时的互补行为）。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            match self {
                Self::Zoom => locale.t(TextKey::SettingsGestureMacZoom),
                Self::Navigate => locale.t(TextKey::SettingsGestureMacNav),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            match self {
                Self::Zoom => locale.t(TextKey::SettingsGestureWinZoom),
                Self::Navigate => locale.t(TextKey::SettingsGestureWinNav),
            }
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Zoom => "zoom",
            Self::Navigate => "navigate",
        }
    }

    /// 从配置键名解析滚轮行为。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "zoom" => Some(Self::Zoom),
            "navigate" => Some(Self::Navigate),
            _ => None,
        }
    }
}

/// 操作工具栏位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarPosition {
    /// 集成在顶部标题栏右侧（默认）。
    #[default]
    Top,
    /// 移至窗口底部独立工具栏，顶栏仅保留标题与窗口控制。
    Bottom,
}

impl ToolbarPosition {
    /// 全部工具栏位置选项。
    pub const ALL: &'static [Self] = &[Self::Top, Self::Bottom];

    /// 面向界面的短标签。
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Top => locale.t(TextKey::SettingsToolbarTop),
            Self::Bottom => locale.t(TextKey::SettingsToolbarBottom),
        }
    }

    /// 持久化到 `settings.ini` 的短键名。
    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// 从配置键名解析工具栏位置。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
}

impl TransitionMode {
    pub const ALL: &'static [Self] = &[Self::None, Self::Fade, Self::Slide, Self::Zoom];

    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::None => locale.t(TextKey::CommonNone),
            Self::Fade => locale.t(TextKey::SettingsTransitionFade),
            Self::Slide => locale.t(TextKey::SettingsTransitionSlide),
            Self::Zoom => locale.t(TextKey::SettingsTransitionZoom),
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fade => "fade",
            Self::Slide => "slide",
            Self::Zoom => "zoom",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "fade" => Some(Self::Fade),
            "slide" => Some(Self::Slide),
            "zoom" => Some(Self::Zoom),
            _ => None,
        }
    }
}

/// 鼠标中键点击画布时的默认行为。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MiddleClickAction {
    /// 不执行操作（默认，避免误触关闭）。
    #[default]
    None,
    /// 在适应窗口 / 1:1 实际尺寸 / 无边框贴图之间切换。
    ToggleFitActual,
    /// 关闭当前窗口。
    CloseWindow,
}

impl MiddleClickAction {
    pub const ALL: &'static [Self] = &[Self::None, Self::ToggleFitActual, Self::CloseWindow];

    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::None => locale.t(TextKey::CommonNone),
            Self::ToggleFitActual => locale.t(TextKey::SettingsMiddleActionToggleActual),
            Self::CloseWindow => locale.t(TextKey::SettingsMiddleActionCloseWindow),
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ToggleFitActual => "toggle_fit",
            Self::CloseWindow => "close",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "toggle_fit" | "fit" => Some(Self::ToggleFitActual),
            "close" | "close_window" => Some(Self::CloseWindow),
            _ => None,
        }
    }
}

/// 目录内图片排序依据。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortField {
    /// 按文件名自然序（默认，`img2` 在 `img10` 之前）。
    #[default]
    Name,
    /// 按修改日期。
    Modified,
    /// 按创建日期。
    Created,
    /// 按文件大小。
    Size,
    /// 按文件扩展名。
    Extension,
}

impl SortField {
    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Name => locale.t(TextKey::SettingsSortName),
            Self::Modified => locale.t(TextKey::SettingsSortModified),
            Self::Created => locale.t(TextKey::SettingsSortCreated),
            Self::Size => locale.t(TextKey::SettingsSortSize),
            Self::Extension => locale.t(TextKey::SettingsSortExtension),
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Modified => "modified",
            Self::Created => "created",
            Self::Size => "size",
            Self::Extension => "extension",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "name" | "name_asc" => Some(Self::Name),
            "modified" | "time" | "date" | "time_asc" | "time_desc" => Some(Self::Modified),
            "created" | "creation" => Some(Self::Created),
            "size" => Some(Self::Size),
            "extension" | "ext" | "type" => Some(Self::Extension),
            _ => None,
        }
    }
}

/// 工具栏自动隐藏后的唤醒方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarWakeMode {
    /// 鼠标移动或键盘操作均唤醒工具栏（默认）。
    #[default]
    MouseAndKeyboard,
    /// 仅鼠标移动唤醒（键盘切图/缩放不打扰看图）。
    MouseOnly,
}

impl ToolbarWakeMode {
    pub const ALL: &'static [Self] = &[Self::MouseOnly, Self::MouseAndKeyboard];

    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::MouseOnly => locale.t(TextKey::SettingsScopeMouse),
            Self::MouseAndKeyboard => locale.t(TextKey::SettingsScopeMouseKey),
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::MouseOnly => "mouse",
            Self::MouseAndKeyboard => "mouse_or_keyboard",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "mouse" | "mouse_only" => Some(Self::MouseOnly),
            "mouse_or_keyboard" | "both" | "all" => Some(Self::MouseAndKeyboard),
            _ => None,
        }
    }
}

/// 应用启动时的窗口状态模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartupWindowMode {
    /// 记住上次关闭时的窗口位置、大小与最大化状态。
    #[default]
    Remember,
    /// 每次以默认居中尺寸打开。
    Normal,
    /// 每次以最大化窗口打开。
    Maximized,
    /// 每次以全屏模式打开。
    Fullscreen,
}

impl StartupWindowMode {
    pub const ALL: &'static [Self] = &[
        Self::Remember,
        Self::Normal,
        Self::Maximized,
        Self::Fullscreen,
    ];

    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Remember => locale.t(TextKey::SettingsStartupRemember),
            Self::Normal => locale.t(TextKey::SettingsStartupDefault),
            Self::Maximized => locale.t(TextKey::SettingsStartupMaximized),
            Self::Fullscreen => locale.t(TextKey::SettingsStartupFullscreen),
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Remember => "remember",
            Self::Normal => "normal",
            Self::Maximized => "maximized",
            Self::Fullscreen => "fullscreen",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "remember" => Some(Self::Remember),
            "normal" | "default" => Some(Self::Normal),
            "maximized" | "max" => Some(Self::Maximized),
            "fullscreen" | "full" => Some(Self::Fullscreen),
            _ => None,
        }
    }
}

/// 界面全局文字大小档位（通过 GPUI `window.set_rem_size` 等比缩放所有 `rem` 字号与间距）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum UiFontScale {
    /// 小（紧凑，原 12px `text_xs`）。
    Small,
    /// 中（默认，约 13.1px，接近 Windows 11 / macOS 系统 UI 字号且不挤压控件）。
    #[default]
    Normal,
    /// 大（约 14.25px）。
    Large,
}

impl UiFontScale {
    pub const ALL: [Self; 3] = [Self::Small, Self::Normal, Self::Large];

    #[must_use]
    pub const fn rem_size_px(self) -> f32 {
        match self {
            Self::Small => 16.0,
            Self::Normal => 17.0,
            Self::Large => 18.5,
        }
    }

    #[must_use]
    pub const fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Small => locale.t(TextKey::SettingsTextSizeSmall),
            Self::Normal => locale.t(TextKey::SettingsTextSizeMedium),
            Self::Large => locale.t(TextKey::SettingsTextSizeLarge),
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
            Self::Large => "large",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "small" => Some(Self::Small),
            "normal" | "default" | "medium" => Some(Self::Normal),
            "large" | "xlarge" | "extra_large" | "extra-large" => Some(Self::Large),
            _ => None,
        }
    }
}

/// 持久化记录的上次窗口矩形（逻辑像素）与最大化状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedWindowBounds {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub maximized: bool,
}

impl SavedWindowBounds {
    #[must_use]
    pub fn to_ini_value(self) -> String {
        format!(
            "{},{},{},{},{}",
            self.x,
            self.y,
            self.w.max(320),
            self.h.max(240),
            if self.maximized { 1 } else { 0 }
        )
    }

    #[must_use]
    pub fn from_ini_value(raw: &str) -> Option<Self> {
        let mut parts = raw.trim().split(',');
        let x = parts.next()?.trim().parse::<i32>().ok()?;
        let y = parts.next()?.trim().parse::<i32>().ok()?;
        let w = parts.next()?.trim().parse::<u32>().ok()?.clamp(320, 16384);
        let h = parts.next()?.trim().parse::<u32>().ok()?.clamp(240, 16384);
        let maximized = parts
            .next()
            .is_some_and(|v| matches!(v.trim(), "1" | "true"));
        Some(Self {
            x,
            y,
            w,
            h,
            maximized,
        })
    }
}

/// ViewRS 持久化用户偏好设置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSettings {
    /// 是否使用深色主题（`false` 为浅色主题）。
    pub dark_theme: bool,
    /// 是否显示透明棋盘格底纹。
    pub show_checkerboard: bool,
    /// 启动或打开目录时是否默认展开缩略图栏。
    pub show_filmstrip: bool,
    /// 缩略图栏同时显示的缩略图数量（默认 7 张）。
    pub filmstrip_count: u8,
    /// 幻灯片自动切换间隔（秒）。
    pub slideshow_interval_secs: u64,
    /// 启动幻灯片时是否自动进入全屏并隐藏主界面（标准沉浸式放映，默认 `true`）。
    pub slideshow_fullscreen: bool,
    /// 翻图到达首尾时是否循环切换。
    pub loop_navigation: bool,
    /// 目录内图片排序依据（名称 / 修改日期 / 创建日期 / 大小 / 扩展名）。
    pub sort_field: SortField,
    /// 目录内图片是否升序排列（`true` 升序 ↑，`false` 降序 ↓）。
    pub sort_ascending: bool,
    /// 未放大时是否允许在窗口内自由拖动图片（关闭时仅图片超出窗口才可拖动）。
    pub free_drag_image: bool,
    /// 开图默认显示模式（记住选择 / 适应窗口 / 1:1 / 无边框贴图）。
    pub image_open_zoom: ImageOpenZoom,
    /// 上次显式选择的缩放模式千分值；0 表示适应窗口，1000 表示 1:1。
    pub remembered_zoom_milli: u32,
    /// 上次退出或切换时是否处于无边框贴图模式（供「显示模式 = 记住选择」下次开图自动恢复）。
    pub remembered_frameless: bool,
    /// 滚轮单次缩放步进百分比（10–25）。
    pub wheel_zoom_percent: u8,
    /// 打开 GIF / WebP 动图时是否自动播放。
    pub anim_auto_play: bool,
    /// 顶/底工具栏自动隐藏延迟（窗口与全屏统一：`0` 表示常驻，`TOOLBAR_HIDE_OFF` 表示不显示）。
    pub toolbar_hide_secs: u64,
    /// 工具栏自动隐藏后的唤醒方式（仅鼠标 / 鼠标或键盘）。
    pub toolbar_wake_mode: ToolbarWakeMode,
    /// 裁剪/编辑点击「保存」时是否直接覆盖原图（默认 `false`，在原路径另存副本）。
    pub editor_overwrite_original: bool,
    /// OCR 连续识图模式（默认 `false`：单点识图，切图自动退出，方向键移动/Shift 连续选字；`true`：切图保持识别并自动识别下一张）。
    pub ocr_continuous_mode: bool,
    /// 按 `Esc`（无弹窗/全屏/浮层时）直接退出应用（默认关闭）。
    pub esc_quit_app: bool,
    /// 进入无边框贴图模式时自动置顶窗口，退出时恢复原有置顶状态（默认开启）。
    pub frameless_auto_top: bool,
    /// 左右切换按钮鼠标静置自动隐藏的秒数（`0` 表示常驻，`NAV_BUTTONS_OFF` 表示不显示）。
    pub nav_buttons_hide_secs: u64,
    /// 切换图片时的过渡动画模式。
    pub transition_mode: TransitionMode,
    /// 鼠标滚轮默认行为（缩放 / 切图）。
    pub wheel_action: WheelAction,
    /// 鼠标中键点击行为（无 / 1:1 切换 / 关闭窗口）。
    pub middle_click_action: MiddleClickAction,
    /// 操作工具栏位置（顶部 / 底部）。
    pub toolbar_position: ToolbarPosition,
    /// 启动时的窗口状态（记住上次 / 默认 / 最大化 / 全屏）。
    pub startup_window_mode: StartupWindowMode,
    /// 上次关闭时记录的窗口位置与尺寸。
    pub saved_window_bounds: Option<SavedWindowBounds>,
    /// 启动后延迟 1 分钟静默自动检查更新。
    pub auto_check_updates: bool,
    /// 单实例运行（默认关闭；开启后再次打开图片复用已有窗口，重启生效）。
    pub single_instance: bool,
    /// 记住的上次打印纸张规格。
    pub print_paper: PaperSize,
    /// 记住的上次打印方向。
    pub print_orientation: PrintOrientation,
    /// 记住的上次打印适配模式。
    pub print_fit: PrintFit,
    /// 记住的上次打印页边距。
    pub print_margin: PrintMargin,
    /// 记住的上次打印色彩模式。
    pub print_color_mode: PrintColorMode,
    /// 记住的上次双面打印模式。
    pub print_duplex: PrintDuplex,
    /// 界面语言偏好（默认跟随系统）。
    pub language: LanguagePref,
    /// 界面全局文字大小档位（默认 `Normal`，贴近系统 UI 字号）。
    pub ui_font_scale: UiFontScale,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            show_checkerboard: false,
            show_filmstrip: false,
            filmstrip_count: 7,
            slideshow_interval_secs: 3,
            slideshow_fullscreen: true,
            loop_navigation: true,
            sort_field: SortField::Name,
            sort_ascending: true,
            free_drag_image: true,
            image_open_zoom: ImageOpenZoom::Remember,
            remembered_zoom_milli: 0,
            remembered_frameless: false,
            wheel_zoom_percent: 12,
            anim_auto_play: true,
            toolbar_hide_secs: 0,
            toolbar_wake_mode: ToolbarWakeMode::MouseAndKeyboard,
            editor_overwrite_original: false,
            ocr_continuous_mode: false,
            esc_quit_app: false,
            frameless_auto_top: true,
            nav_buttons_hide_secs: 3,
            transition_mode: TransitionMode::Fade,
            wheel_action: WheelAction::Zoom,
            middle_click_action: MiddleClickAction::None,
            toolbar_position: ToolbarPosition::Top,
            startup_window_mode: StartupWindowMode::Remember,
            saved_window_bounds: None,
            auto_check_updates: true,
            single_instance: false,
            print_paper: PaperSize::A4,
            print_orientation: PrintOrientation::Auto,
            print_fit: PrintFit::Contain,
            print_margin: PrintMargin::Normal,
            print_color_mode: PrintColorMode::Auto,
            print_duplex: PrintDuplex::Simplex,
            language: LanguagePref::Auto,
            ui_font_scale: UiFontScale::Normal,
        }
    }
}

impl AppSettings {
    /// 返回滚轮放大的倍率因子（例如 `12` → `1.12`）。
    #[must_use]
    pub fn wheel_zoom_factor(&self) -> f32 {
        1.0 + f32::from(self.wheel_zoom_percent.clamp(5, 50)) / 100.0
    }

    /// 返回幻灯片播放间隔 `Duration`。
    #[must_use]
    pub fn slideshow_interval(&self) -> Duration {
        Duration::from_secs(self.slideshow_interval_secs.clamp(1, 60))
    }

    /// 返回工具栏是否已设为完全不显示。
    #[must_use]
    pub const fn toolbar_disabled(&self) -> bool {
        self.toolbar_hide_secs == TOOLBAR_HIDE_OFF
    }

    /// 返回工具栏自动隐藏超时；返回 `None` 表示常驻或已关闭显示。
    #[must_use]
    pub fn toolbar_hide_timeout(&self) -> Option<Duration> {
        if self.toolbar_hide_secs == 0 || self.toolbar_disabled() {
            None
        } else {
            Some(Duration::from_secs(self.toolbar_hide_secs.clamp(1, 30)))
        }
    }

    /// 返回左右切换按钮是否已设为完全不显示。
    #[must_use]
    pub const fn nav_buttons_disabled(&self) -> bool {
        self.nav_buttons_hide_secs == NAV_BUTTONS_OFF
    }

    /// 返回左右切换按钮自动隐藏超时；返回 `None` 表示常驻不隐藏或已关闭显示。
    #[must_use]
    pub fn nav_buttons_hide_timeout(&self) -> Option<Duration> {
        if self.nav_buttons_hide_secs == 0 || self.nav_buttons_disabled() {
            None
        } else {
            Some(Duration::from_secs(self.nav_buttons_hide_secs.clamp(1, 30)))
        }
    }

    /// 序列化为简洁易读的 `key=value` 文本。
    #[must_use]
    pub fn to_ini(&self) -> String {
        let toolbar_hide = if self.toolbar_disabled() {
            "off".to_owned()
        } else {
            self.toolbar_hide_secs.to_string()
        };
        let nav_hide = if self.nav_buttons_disabled() {
            "off".to_owned()
        } else {
            self.nav_buttons_hide_secs.to_string()
        };
        let saved_bounds = self
            .saved_window_bounds
            .map_or_else(String::new, SavedWindowBounds::to_ini_value);
        format!(
            "# ViewRS User Settings\n\
             dark_theme={}\n\
             show_checkerboard={}\n\
             show_filmstrip={}\n\
             filmstrip_count={}\n\
             slideshow_interval_secs={}\n\
             slideshow_fullscreen={}\n\
             loop_navigation={}\n\
             sort_field={}\n\
             sort_ascending={}\n\
             free_drag_image={}\n\
             image_open_zoom={}\n\
             remembered_zoom_milli={}\n\
             remembered_frameless={}\n\
             wheel_zoom_percent={}\n\
             anim_auto_play={}\n\
             toolbar_hide_secs={}\n\
             toolbar_wake_mode={}\n\
             editor_overwrite_original={}\n\
             ocr_continuous_mode={}\n\
             esc_quit_app={}\n\
             frameless_auto_top={}\n\
             nav_buttons_hide_secs={}\n\
             transition_mode={}\n\
             wheel_action={}\n\
             middle_click_action={}\n\
             toolbar_position={}\n\
             startup_window_mode={}\n\
             window_bounds={}\n\
             auto_check_updates={}\n\
             single_instance={}\n\
             print_paper={}\n\
             print_orientation={}\n\
             print_fit={}\n\
             print_margin={}\n\
             print_color_mode={}\n\
             print_duplex={}\n\
             language={}\n\
             ui_font_scale={}\n",
            self.dark_theme,
            self.show_checkerboard,
            self.show_filmstrip,
            self.filmstrip_count,
            self.slideshow_interval_secs,
            self.slideshow_fullscreen,
            self.loop_navigation,
            self.sort_field.as_key(),
            self.sort_ascending,
            self.free_drag_image,
            self.image_open_zoom.as_key(),
            self.remembered_zoom_milli,
            self.remembered_frameless,
            self.wheel_zoom_percent,
            self.anim_auto_play,
            toolbar_hide,
            self.toolbar_wake_mode.as_key(),
            self.editor_overwrite_original,
            self.ocr_continuous_mode,
            self.esc_quit_app,
            self.frameless_auto_top,
            nav_hide,
            self.transition_mode.as_key(),
            self.wheel_action.as_key(),
            self.middle_click_action.as_key(),
            self.toolbar_position.as_key(),
            self.startup_window_mode.as_key(),
            saved_bounds,
            self.auto_check_updates,
            self.single_instance,
            self.print_paper.as_key(),
            self.print_orientation.as_key(),
            self.print_fit.as_key(),
            self.print_margin.as_key(),
            self.print_color_mode.as_key(),
            self.print_duplex.as_key(),
            self.language.as_key(),
            self.ui_font_scale.as_key(),
        )
    }

    /// 从 `key=value` 文本解析设置，未知或非法字段安全回退到默认值。
    #[must_use]
    pub fn from_ini(content: &str) -> Self {
        let mut s = Self::default();
        let mut explicit_toolbar_hide = false;
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "dark_theme" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.dark_theme = b;
                    }
                }
                "show_checkerboard" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.show_checkerboard = b;
                    }
                }
                "show_filmstrip" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.show_filmstrip = b;
                    }
                }
                "filmstrip_count" => {
                    if let Ok(n) = val.parse::<u8>() {
                        s.filmstrip_count = n.clamp(3, 25);
                    }
                }
                "slideshow_interval_secs" => {
                    if let Ok(n) = val.parse::<u64>() {
                        s.slideshow_interval_secs = n.clamp(1, 60);
                    }
                }
                "slideshow_fullscreen" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.slideshow_fullscreen = b;
                    }
                }
                "loop_navigation" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.loop_navigation = b;
                    }
                }
                "sort_field" => {
                    if let Some(f) = SortField::from_key(val) {
                        s.sort_field = f;
                    }
                }
                "sort_ascending" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.sort_ascending = b;
                    }
                }
                "sort_mode" => match val.trim().to_ascii_lowercase().as_str() {
                    "name_asc" => {
                        s.sort_field = SortField::Name;
                        s.sort_ascending = true;
                    }
                    "time_asc" => {
                        s.sort_field = SortField::Modified;
                        s.sort_ascending = true;
                    }
                    "time_desc" => {
                        s.sort_field = SortField::Modified;
                        s.sort_ascending = false;
                    }
                    _ => {}
                },
                "free_drag_image" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.free_drag_image = b;
                    }
                }
                "image_open_zoom" => {
                    s.image_open_zoom = ImageOpenZoom::from_key(val).unwrap_or_default();
                }
                "remembered_zoom_milli" => {
                    s.remembered_zoom_milli = val
                        .parse::<u32>()
                        .ok()
                        .filter(|n| *n == 0 || (5..=10000).contains(n))
                        .unwrap_or_default();
                }
                "remembered_frameless" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.remembered_frameless = b;
                    }
                }
                "wheel_zoom_percent" => {
                    if let Ok(n) = val.parse::<u8>() {
                        s.wheel_zoom_percent = n.clamp(5, 50);
                    }
                }
                "anim_auto_play" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.anim_auto_play = b;
                    }
                }
                "toolbar_hide_secs" => {
                    explicit_toolbar_hide = true;
                    if val.eq_ignore_ascii_case("off") {
                        s.toolbar_hide_secs = TOOLBAR_HIDE_OFF;
                    } else if let Ok(n) = val.parse::<u64>() {
                        s.toolbar_hide_secs = if n == 0 { 0 } else { n.clamp(1, 30) };
                    }
                }
                "toolbar_wake_mode" => {
                    if let Some(m) = ToolbarWakeMode::from_key(val) {
                        s.toolbar_wake_mode = m;
                    }
                }
                "fullscreen_hide_all" => {
                    if !explicit_toolbar_hide && val.parse::<bool>() == Ok(true) {
                        s.toolbar_hide_secs = TOOLBAR_HIDE_OFF;
                    }
                }
                "editor_overwrite_original" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.editor_overwrite_original = b;
                    }
                }
                "ocr_continuous_mode" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.ocr_continuous_mode = b;
                    }
                }
                "esc_quit_app" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.esc_quit_app = b;
                    }
                }
                "frameless_auto_top" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.frameless_auto_top = b;
                    }
                }
                "nav_buttons_hide_secs" => {
                    if val.eq_ignore_ascii_case("off") {
                        s.nav_buttons_hide_secs = NAV_BUTTONS_OFF;
                    } else if let Ok(n) = val.parse::<u64>() {
                        s.nav_buttons_hide_secs = if n == 0 { 0 } else { n.clamp(1, 30) };
                    }
                }
                "transition_mode" => {
                    if let Some(m) = TransitionMode::from_key(val) {
                        s.transition_mode = m;
                    }
                }
                "wheel_action" => {
                    if let Some(a) = WheelAction::from_key(val) {
                        s.wheel_action = a;
                    }
                }
                "middle_click_action" => {
                    if let Some(a) = MiddleClickAction::from_key(val) {
                        s.middle_click_action = a;
                    }
                }
                "toolbar_position" => {
                    if let Some(p) = ToolbarPosition::from_key(val) {
                        s.toolbar_position = p;
                    }
                }
                "startup_window_mode" => {
                    if let Some(m) = StartupWindowMode::from_key(val) {
                        s.startup_window_mode = m;
                    }
                }
                "window_bounds" => {
                    s.saved_window_bounds = SavedWindowBounds::from_ini_value(val);
                }
                "auto_check_updates" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.auto_check_updates = b;
                    }
                }
                "single_instance" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.single_instance = b;
                    }
                }
                "print_paper" => {
                    s.print_paper = PaperSize::from_key(val);
                }
                "print_orientation" => {
                    s.print_orientation = PrintOrientation::from_key(val);
                }
                "print_fit" => {
                    s.print_fit = PrintFit::from_key(val);
                }
                "print_margin" => {
                    s.print_margin = PrintMargin::from_key(val);
                }
                "print_color_mode" => {
                    s.print_color_mode = PrintColorMode::from_key(val);
                }
                "print_duplex" => {
                    s.print_duplex = PrintDuplex::from_key(val);
                }
                "language" => {
                    if let Some(lang) = LanguagePref::from_key(val) {
                        s.language = lang;
                    }
                }
                "ui_font_scale" => {
                    if let Some(f) = UiFontScale::from_key(val) {
                        s.ui_font_scale = f;
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// 上一次 `load_settings()` 是否因非 `NotFound` 错误（权限/IO/UTF-8）而失败。
///
/// 置位后自动保存会跳过覆盖已有文件，避免用默认值抹掉用户的真实配置。
static LOAD_FAILED: AtomicBool = AtomicBool::new(false);
/// 原子保存临时文件序号，保证同进程多次保存不会互相覆盖临时文件。
static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);
/// 启动后仅探测一次便携模式与数据目录可写性，避免热路径反复访问磁盘。
static SETTINGS_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

/// 若 `exe_dir` 启用了便携模式且 `<exe_dir>/data/` 可写，返回 `<exe_dir>/data/settings.ini`；
/// 否则返回 `None` 以便安全回退至各平台标准用户配置目录。
fn resolve_portable_settings_path(exe_dir: &Path) -> Option<PathBuf> {
    let data_dir = exe_dir.join("data");
    let data_settings = data_dir.join("settings.ini");
    let marker_present =
        exe_dir.join("portable").is_file() || exe_dir.join("portable.txt").is_file();
    if !marker_present && !data_settings.is_file() {
        return None;
    }

    if let Err(err) = fs::create_dir_all(&data_dir) {
        log::warn!(
            "便携数据目录不可创建（{}），回退至系统配置目录：{err}",
            data_dir.display()
        );
        return None;
    }

    let probe = data_dir.join(format!(".viewrs-write-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Some(data_settings)
        }
        Err(err) => {
            log::warn!(
                "便携数据目录不可写（{}），回退至系统配置目录：{err}",
                data_dir.display()
            );
            None
        }
    }
}

/// 解析 Linux 设置路径：忽略空值或非绝对路径的 `XDG_CONFIG_HOME`，回退到 `$HOME/.config`。
#[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
fn resolve_xdg_settings_path(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg_config_home {
        let xdg_path = PathBuf::from(xdg);
        if !xdg.is_empty() && xdg_path.is_absolute() {
            return Some(xdg_path.join("viewrs").join("settings.ini"));
        }
    }
    home.filter(|dir| !dir.is_empty()).map(|dir| {
        PathBuf::from(dir)
            .join(".config")
            .join("viewrs")
            .join("settings.ini")
    })
}

fn system_settings_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("ViewRS").join("settings.ini"))
    }
    #[cfg(target_os = "macos")]
    {
        env::var_os("HOME").map(|dir| {
            PathBuf::from(dir)
                .join("Library")
                .join("Application Support")
                .join("ViewRS")
                .join("settings.ini")
        })
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        resolve_xdg_settings_path(
            env::var_os("XDG_CONFIG_HOME").as_deref(),
            env::var_os("HOME").as_deref(),
        )
    }
}

/// 返回当前平台的设置文件路径（便携模式下优先 `<exe_dir>/data/settings.ini`，不可写时自动回退系统配置目录）。
#[must_use]
pub fn settings_file_path() -> Option<PathBuf> {
    SETTINGS_PATH
        .get_or_init(|| {
            if let Ok(exe) = env::current_exe()
                && let Some(exe_dir) = exe.parent()
                && let Some(portable) = resolve_portable_settings_path(exe_dir)
            {
                return Some(portable);
            }
            system_settings_file_path()
        })
        .clone()
}

/// 从指定路径读取设置，并返回 `(设置, 是否发生非 NotFound 的读取失败)`。
fn load_settings_from_path(path: &Path) -> (AppSettings, bool) {
    match fs::read_to_string(path) {
        Ok(content) => (AppSettings::from_ini(&content), false),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (AppSettings::default(), false),
        Err(err) => {
            log::warn!(
                "读取设置文件失败（{}），本次运行不会自动覆盖该文件：{err}",
                path.display()
            );
            (AppSettings::default(), true)
        }
    }
}

/// 从磁盘加载设置；不存在或读取失败时返回默认值。
///
/// 若失败原因不是 `NotFound`（例如权限不足或文件不是有效 UTF-8），会记录警告并置位
/// `LOAD_FAILED`，阻止后续自动保存覆盖原文件。
#[must_use]
pub fn load_settings() -> AppSettings {
    let Some(path) = settings_file_path() else {
        LOAD_FAILED.store(false, Ordering::SeqCst);
        return AppSettings::default();
    };
    let (settings, failed) = load_settings_from_path(&path);
    LOAD_FAILED.store(failed, Ordering::SeqCst);
    settings
}

/// 原子写入设置文件：先写同目录唯一临时文件并刷新，再替换目标文件。
fn atomic_write_settings(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;

    let Some(parent) = path.parent() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "设置文件路径缺少父目录",
        ));
    };
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("settings.ini");
    let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(rename_err);
    }
    Ok(())
}

/// 将设置写入指定路径；若此前读取失败，仅当目标确实不存在时才允许写入（fail closed）。
fn save_settings_to_path(path: &Path, settings: &AppSettings, load_failed: bool) -> bool {
    if load_failed {
        match fs::symlink_metadata(path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => {
                log::warn!(
                    "设置文件此前读取失败，已跳过自动保存以免覆盖原文件：{}",
                    path.display()
                );
                return false;
            }
            Err(err) => {
                log::warn!(
                    "无法确认设置文件状态，已跳过自动保存以免覆盖原文件（{}）：{err}",
                    path.display()
                );
                return false;
            }
        }
    }
    match atomic_write_settings(path, &settings.to_ini()) {
        Ok(()) => true,
        Err(err) => {
            log::warn!("保存设置失败（{}）：{err}", path.display());
            false
        }
    }
}

/// 将设置静默保存到磁盘（自动创建父目录，原子替换且不覆盖读取失败的原文件）。
pub fn save_settings(settings: &AppSettings) {
    let Some(path) = settings_file_path() else {
        return;
    };
    save_settings_to_path(&path, settings, LOAD_FAILED.load(Ordering::SeqCst));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_ini_serialization_and_clamping() {
        let custom = AppSettings {
            dark_theme: false,
            show_checkerboard: true,
            show_filmstrip: true,
            filmstrip_count: 9,
            slideshow_interval_secs: 8,
            slideshow_fullscreen: false,
            loop_navigation: false,
            sort_field: SortField::Modified,
            sort_ascending: false,
            free_drag_image: false,
            image_open_zoom: ImageOpenZoom::Remember,
            remembered_zoom_milli: 1250,
            remembered_frameless: true,
            wheel_zoom_percent: 20,
            anim_auto_play: false,
            toolbar_hide_secs: 3,
            toolbar_wake_mode: ToolbarWakeMode::MouseOnly,
            editor_overwrite_original: true,
            ocr_continuous_mode: true,
            esc_quit_app: true,
            frameless_auto_top: false,
            nav_buttons_hide_secs: 5,
            transition_mode: TransitionMode::Slide,
            wheel_action: WheelAction::Navigate,
            middle_click_action: MiddleClickAction::CloseWindow,
            toolbar_position: ToolbarPosition::Bottom,
            startup_window_mode: StartupWindowMode::Maximized,
            saved_window_bounds: Some(SavedWindowBounds {
                x: 120,
                y: 80,
                w: 1400,
                h: 900,
                maximized: false,
            }),
            auto_check_updates: false,
            single_instance: true,
            print_paper: PaperSize::A3,
            print_orientation: PrintOrientation::Landscape,
            print_fit: PrintFit::Cover,
            print_margin: PrintMargin::None,
            print_color_mode: PrintColorMode::Grayscale,
            print_duplex: PrintDuplex::LongEdge,
            language: LanguagePref::JaJp,
            ui_font_scale: UiFontScale::Large,
        };
        let ini = custom.to_ini();
        let parsed = AppSettings::from_ini(&ini);
        assert_eq!(parsed, custom);
        assert_eq!(parsed.toolbar_hide_timeout(), Some(Duration::from_secs(3)));
        assert!((parsed.wheel_zoom_factor() - 1.20).abs() < 1e-5);
        assert_eq!(LanguagePref::from_key("ru-RU"), Some(LanguagePref::RuRu));
        assert_eq!(LanguagePref::RuRu.as_key(), "ru-RU");
    }

    #[test]
    fn image_open_zoom_roundtrips_and_defaults_safely() {
        assert_eq!(ImageOpenZoom::ALL[0], ImageOpenZoom::Remember);
        for &mode in ImageOpenZoom::ALL {
            for remembered_zoom_milli in [0, 5, 1000, 1250, 10000] {
                for remembered_frameless in [false, true] {
                    let settings = AppSettings {
                        image_open_zoom: mode,
                        remembered_zoom_milli,
                        remembered_frameless,
                        ..AppSettings::default()
                    };
                    assert_eq!(AppSettings::from_ini(&settings.to_ini()), settings);
                }
            }
        }
        for ini in [
            "",
            "image_open_zoom=unknown\nremembered_zoom_milli=invalid\nremembered_frameless=oops\n",
            "image_open_zoom=\nremembered_zoom_milli=-1\n",
            "remembered_zoom_milli=4\n",
            "remembered_zoom_milli=10001\n",
        ] {
            let settings = AppSettings::from_ini(ini);
            assert_eq!(settings.image_open_zoom, ImageOpenZoom::Remember);
            assert_eq!(settings.remembered_zoom_milli, 0);
            assert!(!settings.remembered_frameless);
        }
    }

    #[test]
    fn toolbar_hide_off_roundtrips_via_ini() {
        let s = AppSettings {
            toolbar_hide_secs: TOOLBAR_HIDE_OFF,
            ..AppSettings::default()
        };
        let ini = s.to_ini();
        assert!(ini.contains("toolbar_hide_secs=off\n"));
        let parsed = AppSettings::from_ini(&ini);
        assert!(parsed.toolbar_disabled());
        assert!(parsed.toolbar_hide_timeout().is_none());
    }

    #[test]
    fn nav_buttons_off_roundtrips_via_ini() {
        let s = AppSettings {
            nav_buttons_hide_secs: NAV_BUTTONS_OFF,
            ..AppSettings::default()
        };
        let ini = s.to_ini();
        assert!(ini.contains("nav_buttons_hide_secs=off\n"));
        let parsed = AppSettings::from_ini(&ini);
        assert!(parsed.nav_buttons_disabled());
        assert!(parsed.nav_buttons_hide_timeout().is_none());
    }

    #[test]
    fn invalid_values_fall_back_safely() {
        let parsed = AppSettings::from_ini(
            "slideshow_interval_secs=999\nslideshow_fullscreen=notabool\nwheel_zoom_percent=1\nfilmstrip_count=99\nunknown=abc\n",
        );
        assert_eq!(parsed.slideshow_interval_secs, 60);
        assert!(parsed.slideshow_fullscreen);
        assert_eq!(parsed.wheel_zoom_percent, 5);
        assert_eq!(parsed.filmstrip_count, 25);
        assert!(parsed.dark_theme);
        assert!(!parsed.single_instance);
    }

    fn temp_settings_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "viewrs-settings-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp settings dir");
        dir
    }

    #[test]
    fn atomic_save_replaces_settings_and_leaves_no_temp_files() {
        let dir = temp_settings_dir("atomic");
        let path = dir.join("settings.ini");
        let first = AppSettings {
            dark_theme: false,
            ..AppSettings::default()
        };
        assert!(save_settings_to_path(&path, &first, false));
        assert_eq!(
            fs::read_to_string(&path).expect("read first"),
            first.to_ini()
        );

        let second = AppSettings {
            dark_theme: true,
            slideshow_interval_secs: 8,
            ..AppSettings::default()
        };
        assert!(save_settings_to_path(&path, &second, false));
        assert_eq!(
            fs::read_to_string(&path).expect("read second"),
            second.to_ini()
        );

        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("list dir")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["settings.ini".to_owned()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_load_prevents_clobbering_existing_settings_file() {
        let dir = temp_settings_dir("noclobber");
        let path = dir.join("settings.ini");
        let original = "# user settings\ndark_theme=false\n";
        fs::write(&path, original).expect("seed settings");

        // 读取失败置位时，自动保存不得覆盖已有文件。
        let replacement = AppSettings::default();
        assert!(!save_settings_to_path(&path, &replacement, true));
        assert_eq!(fs::read_to_string(&path).expect("read original"), original);

        // 文件已不存在时允许重新写入。
        fs::remove_file(&path).expect("remove settings");
        assert!(save_settings_to_path(&path, &replacement, true));
        assert_eq!(
            fs::read_to_string(&path).expect("read replacement"),
            replacement.to_ini()
        );

        // 读取成功后（标志清除）允许正常覆盖。
        let updated = AppSettings {
            dark_theme: false,
            ..AppSettings::default()
        };
        assert!(save_settings_to_path(&path, &updated, false));
        assert_eq!(
            fs::read_to_string(&path).expect("read updated"),
            updated.to_ini()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_reports_failure_for_unreadable_path_but_not_missing_file() {
        let dir = temp_settings_dir("loadfail");
        let missing = dir.join("missing.ini");
        let (_, missing_failed) = load_settings_from_path(&missing);
        assert!(!missing_failed);

        // 目录无法作为 UTF-8 文件读取：属于非 NotFound 错误。
        let unreadable = dir.join("settings.ini");
        fs::create_dir_all(&unreadable).expect("create directory in place of file");
        let (settings, failed) = load_settings_from_path(&unreadable);
        assert!(failed);
        assert_eq!(settings, AppSettings::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn portable_settings_path_detects_markers_and_falls_back_when_unwritable() {
        let base =
            std::env::temp_dir().join(format!("viewrs-portable-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        // 1) 无标记文件、无 data/settings.ini -> 返回 None（回退系统配置目录）
        let plain_dir = base.join("plain");
        fs::create_dir_all(&plain_dir).expect("mkdir plain");
        assert!(resolve_portable_settings_path(&plain_dir).is_none());

        // 2) 存在 `portable` 标记文件 -> `<exe_dir>/data/settings.ini`
        let marker_dir = base.join("marker");
        fs::create_dir_all(&marker_dir).expect("mkdir marker");
        fs::write(marker_dir.join("portable"), "").expect("write marker");
        assert_eq!(
            resolve_portable_settings_path(&marker_dir),
            Some(marker_dir.join("data").join("settings.ini"))
        );

        // 3) 存在 `portable.txt` 标记文件 -> `<exe_dir>/data/settings.ini`
        let marker_txt_dir = base.join("marker_txt");
        fs::create_dir_all(&marker_txt_dir).expect("mkdir marker_txt");
        fs::write(marker_txt_dir.join("portable.txt"), "").expect("write marker.txt");
        assert_eq!(
            resolve_portable_settings_path(&marker_txt_dir),
            Some(marker_txt_dir.join("data").join("settings.ini"))
        );

        // 4) 无标记文件，但已存在 `data/settings.ini` -> 自动进入便携模式
        let existing_dir = base.join("existing");
        fs::create_dir_all(existing_dir.join("data")).expect("mkdir data");
        fs::write(existing_dir.join("data").join("settings.ini"), "").expect("write settings");
        assert_eq!(
            resolve_portable_settings_path(&existing_dir),
            Some(existing_dir.join("data").join("settings.ini"))
        );

        // 5) `data` 为普通文件导致无法创建目录 -> 安全回退 None
        let blocked_dir = base.join("blocked");
        fs::create_dir_all(&blocked_dir).expect("mkdir blocked");
        fs::write(blocked_dir.join("portable"), "").expect("write marker");
        fs::write(blocked_dir.join("data"), "not a dir").expect("write blocking file");
        assert!(resolve_portable_settings_path(&blocked_dir).is_none());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn xdg_config_home_requires_absolute_non_empty_path() {
        let abs_base = std::env::temp_dir();
        let abs_xdg = abs_base.join("xdg");
        let abs_home = abs_base.join("home");

        assert_eq!(
            resolve_xdg_settings_path(Some(abs_xdg.as_os_str()), Some(abs_home.as_os_str())),
            Some(abs_xdg.join("viewrs").join("settings.ini"))
        );
        // 相对路径被忽略，回退到 $HOME/.config。
        assert_eq!(
            resolve_xdg_settings_path(
                Some(OsStr::new("relative/config")),
                Some(abs_home.as_os_str())
            ),
            Some(abs_home.join(".config").join("viewrs").join("settings.ini"))
        );
        // 空值被忽略，回退到 $HOME/.config。
        assert_eq!(
            resolve_xdg_settings_path(Some(OsStr::new("")), Some(abs_home.as_os_str())),
            Some(abs_home.join(".config").join("viewrs").join("settings.ini"))
        );
        assert_eq!(resolve_xdg_settings_path(None, None), None);
        assert_eq!(
            resolve_xdg_settings_path(Some(OsStr::new("relative")), None),
            None
        );
    }

    #[test]
    fn failed_atomic_replace_cleans_temp_and_leaves_target_untouched() {
        let dir = temp_settings_dir("replacefail");
        let path = dir.join("settings.ini");
        fs::create_dir_all(&path).expect("create directory at target path");
        let settings = AppSettings::default();
        assert!(!save_settings_to_path(&path, &settings, false));
        assert!(path.is_dir());

        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("list dir")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["settings.ini".to_owned()]);
        let _ = fs::remove_dir_all(&dir);
    }
}
