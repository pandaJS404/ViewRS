//! ViewRS 用户偏好设置与轻量本地持久化（零外部依赖）。
//!
//! 配置文件保存在各平台标准用户配置目录：
//! - Windows: `%APPDATA%\ViewRS\settings.ini`
//! - macOS: `~/Library/Application Support/ViewRS/settings.ini`
//! - Linux: `$XDG_CONFIG_HOME/viewrs/settings.ini` 或 `~/.config/viewrs/settings.ini`

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::i18n::{LanguagePref, Locale};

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
                Self::Zoom => locale.pick(
                    "缩放 · ⌘ 切图",
                    "縮放 · ⌘ 切圖",
                    "Zoom · ⌘ Prev/Next",
                    "ズーム · ⌘ 切替",
                ),
                Self::Navigate => locale.pick(
                    "切图 · ⌘ 缩放",
                    "切圖 · ⌘ 縮放",
                    "Prev/Next · ⌘ Zoom",
                    "切替 · ⌘ ズーム",
                ),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            match self {
                Self::Zoom => locale.pick(
                    "缩放 · Ctrl 切图",
                    "縮放 · Ctrl 切圖",
                    "Zoom · Ctrl Prev/Next",
                    "ズーム · Ctrl 切替",
                ),
                Self::Navigate => locale.pick(
                    "切图 · Ctrl 缩放",
                    "切圖 · Ctrl 縮放",
                    "Prev/Next · Ctrl Zoom",
                    "切替 · Ctrl ズーム",
                ),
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
            Self::Top => locale.pick("顶部", "頂部", "Top", "上部"),
            Self::Bottom => locale.pick("底部", "底部", "Bottom", "下部"),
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
            Self::None => locale.pick("无", "無", "None", "なし"),
            Self::Fade => locale.pick("淡入", "淡入", "Fade", "フェード"),
            Self::Slide => locale.pick("滑动", "滑動", "Slide", "スライド"),
            Self::Zoom => locale.pick("缩放", "縮放", "Zoom", "ズーム"),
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
            Self::None => locale.pick("无", "無", "None", "なし"),
            Self::ToggleFitActual => locale.pick("1:1 切换", "1:1 切換", "1:1 Toggle", "1:1 切替"),
            Self::CloseWindow => {
                locale.pick("关闭窗口", "關閉視窗", "Close Window", "ウィンドウを閉じる")
            }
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
            Self::Name => locale.pick("名称", "名稱", "Name", "名前"),
            Self::Modified => locale.pick("修改日期", "修改日期", "Modified", "更新日時"),
            Self::Created => locale.pick("创建日期", "建立日期", "Created", "作成日時"),
            Self::Size => locale.pick("大小", "大小", "Size", "サイズ"),
            Self::Extension => locale.pick("扩展名", "副檔名", "Extension", "拡張子"),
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
            Self::Remember => locale.pick("记住上次", "記住上次", "Remember", "前回を記憶"),
            Self::Normal => locale.pick("默认", "預設", "Default", "標準"),
            Self::Maximized => locale.pick("最大化", "最大化", "Maximized", "最大化"),
            Self::Fullscreen => locale.pick("全屏", "全螢幕", "Fullscreen", "全画面"),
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
    /// 翻图到达首尾时是否循环切换。
    pub loop_navigation: bool,
    /// 目录内图片排序依据（名称 / 修改日期 / 创建日期 / 大小 / 扩展名）。
    pub sort_field: SortField,
    /// 目录内图片是否升序排列（`true` 升序 ↑，`false` 降序 ↓）。
    pub sort_ascending: bool,
    /// 未放大时是否允许在窗口内自由拖动图片（关闭时仅图片超出窗口才可拖动）。
    pub free_drag_image: bool,
    /// 滚轮单次缩放步进百分比（10–25）。
    pub wheel_zoom_percent: u8,
    /// 打开 GIF / WebP 动图时是否自动播放。
    pub anim_auto_play: bool,
    /// 顶/底工具栏自动隐藏延迟（窗口与全屏统一：`0` 表示常驻，`TOOLBAR_HIDE_OFF` 表示不显示）。
    pub toolbar_hide_secs: u64,
    /// 裁剪/编辑点击「保存」时是否直接覆盖原图（默认 `false`，在原路径另存副本）。
    pub editor_overwrite_original: bool,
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
    /// 界面语言偏好（默认跟随系统）。
    pub language: LanguagePref,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            show_checkerboard: false,
            show_filmstrip: false,
            filmstrip_count: 7,
            slideshow_interval_secs: 3,
            loop_navigation: true,
            sort_field: SortField::Name,
            sort_ascending: true,
            free_drag_image: true,
            wheel_zoom_percent: 12,
            anim_auto_play: true,
            toolbar_hide_secs: 0,
            editor_overwrite_original: false,
            nav_buttons_hide_secs: 3,
            transition_mode: TransitionMode::Fade,
            wheel_action: WheelAction::Zoom,
            middle_click_action: MiddleClickAction::None,
            toolbar_position: ToolbarPosition::Top,
            startup_window_mode: StartupWindowMode::Remember,
            saved_window_bounds: None,
            auto_check_updates: true,
            language: LanguagePref::Auto,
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
             loop_navigation={}\n\
             sort_field={}\n\
             sort_ascending={}\n\
             free_drag_image={}\n\
             wheel_zoom_percent={}\n\
             anim_auto_play={}\n\
             toolbar_hide_secs={}\n\
             editor_overwrite_original={}\n\
             nav_buttons_hide_secs={}\n\
             transition_mode={}\n\
             wheel_action={}\n\
             middle_click_action={}\n\
             toolbar_position={}\n\
             startup_window_mode={}\n\
             window_bounds={}\n\
             auto_check_updates={}\n\
             language={}\n",
            self.dark_theme,
            self.show_checkerboard,
            self.show_filmstrip,
            self.filmstrip_count,
            self.slideshow_interval_secs,
            self.loop_navigation,
            self.sort_field.as_key(),
            self.sort_ascending,
            self.free_drag_image,
            self.wheel_zoom_percent,
            self.anim_auto_play,
            toolbar_hide,
            self.editor_overwrite_original,
            nav_hide,
            self.transition_mode.as_key(),
            self.wheel_action.as_key(),
            self.middle_click_action.as_key(),
            self.toolbar_position.as_key(),
            self.startup_window_mode.as_key(),
            saved_bounds,
            self.auto_check_updates,
            self.language.as_key(),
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
                "language" => {
                    if let Some(lang) = LanguagePref::from_key(val) {
                        s.language = lang;
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// 返回当前平台的设置文件路径。
#[must_use]
pub fn settings_file_path() -> Option<PathBuf> {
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
        if let Some(xdg) = env::var_os("XDG_CONFIG_HOME") {
            Some(PathBuf::from(xdg).join("viewrs").join("settings.ini"))
        } else {
            env::var_os("HOME").map(|dir| {
                PathBuf::from(dir)
                    .join(".config")
                    .join("viewrs")
                    .join("settings.ini")
            })
        }
    }
}

/// 从磁盘加载设置；不存在或读取失败时返回默认值。
#[must_use]
pub fn load_settings() -> AppSettings {
    let Some(path) = settings_file_path() else {
        return AppSettings::default();
    };
    match fs::read_to_string(path) {
        Ok(content) => AppSettings::from_ini(&content),
        Err(_) => AppSettings::default(),
    }
}

/// 将设置静默保存到磁盘（自动创建父目录）。
pub fn save_settings(settings: &AppSettings) {
    let Some(path) = settings_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, settings.to_ini());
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
            loop_navigation: false,
            sort_field: SortField::Modified,
            sort_ascending: false,
            free_drag_image: false,
            wheel_zoom_percent: 20,
            anim_auto_play: false,
            toolbar_hide_secs: 3,
            editor_overwrite_original: true,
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
            language: LanguagePref::JaJp,
        };
        let ini = custom.to_ini();
        let parsed = AppSettings::from_ini(&ini);
        assert_eq!(parsed, custom);
        assert_eq!(parsed.toolbar_hide_timeout(), Some(Duration::from_secs(3)));
        assert!((parsed.wheel_zoom_factor() - 1.20).abs() < 1e-5);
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
            "slideshow_interval_secs=999\nwheel_zoom_percent=1\nfilmstrip_count=99\nunknown=abc\n",
        );
        assert_eq!(parsed.slideshow_interval_secs, 60);
        assert_eq!(parsed.wheel_zoom_percent, 5);
        assert_eq!(parsed.filmstrip_count, 25);
        assert!(parsed.dark_theme);
    }
}
