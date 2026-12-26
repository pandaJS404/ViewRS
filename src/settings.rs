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

/// 可选的幻灯片自动切换间隔（秒）。
pub const SLIDESHOW_INTERVAL_OPTIONS: &[u64] = &[1, 2, 3, 5, 8, 10];
/// 可选的滚轮缩放步进百分比（`12` 表示每次 `1.12×`）。
pub const WHEEL_ZOOM_OPTIONS: &[u8] = &[10, 12, 20, 25];
/// 可选的全屏顶/底栏自动隐藏延迟（秒，`0` 表示全屏常驻不隐藏）。
pub const FULLSCREEN_HIDE_OPTIONS: &[u64] = &[2, 3, 5, 0];
/// 可选的主界面左右切换按钮自动隐藏延迟（秒，`0` 表示常驻不隐藏）。
pub const NAV_BUTTONS_HIDE_OPTIONS: &[u64] = &[2, 3, 5, 0];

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

impl TransitionMode {
    pub const ALL: &'static [Self] = &[Self::None, Self::Fade, Self::Slide, Self::Zoom];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::Fade => "淡入",
            Self::Slide => "滑动",
            Self::Zoom => "缩放",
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

/// ViewRS 持久化用户偏好设置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppSettings {
    /// 是否使用深色主题（`false` 为浅色主题）。
    pub dark_theme: bool,
    /// 是否显示透明棋盘格底纹。
    pub show_checkerboard: bool,
    /// 启动或打开目录时是否默认展开底部缩略图栏。
    pub show_filmstrip: bool,
    /// 幻灯片自动切换间隔（秒）。
    pub slideshow_interval_secs: u64,
    /// 翻图到达首尾时是否循环切换。
    pub loop_navigation: bool,
    /// 滚轮单次缩放步进百分比（10–25）。
    pub wheel_zoom_percent: u8,
    /// 打开 GIF / WebP 动图时是否自动播放。
    pub anim_auto_play: bool,
    /// 全屏模式下鼠标静置自动隐藏顶/底栏的秒数（`0` 表示常驻）。
    pub fullscreen_hide_secs: u64,
    /// 裁剪/编辑点击「保存」时是否直接覆盖原图（默认 `false`，在原路径另存副本）。
    pub editor_overwrite_original: bool,
    /// 主界面左右切换按钮鼠标静置自动隐藏的秒数（`0` 表示常驻）。
    pub nav_buttons_hide_secs: u64,
    /// 切换图片时的过渡动画模式。
    pub transition_mode: TransitionMode,
    /// 启动后延迟 1 分钟静默自动检查更新。
    pub auto_check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            show_checkerboard: false,
            show_filmstrip: false,
            slideshow_interval_secs: 3,
            loop_navigation: true,
            wheel_zoom_percent: 12,
            anim_auto_play: true,
            fullscreen_hide_secs: 3,
            editor_overwrite_original: false,
            nav_buttons_hide_secs: 3,
            transition_mode: TransitionMode::Fade,
            auto_check_updates: true,
        }
    }
}

impl AppSettings {
    /// 返回滚轮放大的倍率因子（例如 `12` → `1.12`）。
    #[must_use]
    pub fn wheel_zoom_factor(self) -> f32 {
        1.0 + f32::from(self.wheel_zoom_percent.clamp(5, 50)) / 100.0
    }

    /// 返回幻灯片播放间隔 `Duration`。
    #[must_use]
    pub fn slideshow_interval(self) -> Duration {
        Duration::from_secs(self.slideshow_interval_secs.clamp(1, 60))
    }

    /// 返回全屏自动隐藏超时；返回 `None` 表示全屏常驻不隐藏。
    #[must_use]
    pub fn fullscreen_hide_timeout(self) -> Option<Duration> {
        if self.fullscreen_hide_secs == 0 {
            None
        } else {
            Some(Duration::from_secs(self.fullscreen_hide_secs.clamp(1, 30)))
        }
    }

    /// 返回左右切换按钮自动隐藏超时；返回 `None` 表示常驻不隐藏。
    #[must_use]
    pub fn nav_buttons_hide_timeout(self) -> Option<Duration> {
        if self.nav_buttons_hide_secs == 0 {
            None
        } else {
            Some(Duration::from_secs(self.nav_buttons_hide_secs.clamp(1, 30)))
        }
    }

    /// 序列化为简洁易读的 `key=value` 文本。
    #[must_use]
    pub fn to_ini(self) -> String {
        format!(
            "# ViewRS User Settings\n\
             dark_theme={}\n\
             show_checkerboard={}\n\
             show_filmstrip={}\n\
             slideshow_interval_secs={}\n\
             loop_navigation={}\n\
             wheel_zoom_percent={}\n\
             anim_auto_play={}\n\
             fullscreen_hide_secs={}\n\
             editor_overwrite_original={}\n\
             nav_buttons_hide_secs={}\n\
             transition_mode={}\n\
             auto_check_updates={}\n",
            self.dark_theme,
            self.show_checkerboard,
            self.show_filmstrip,
            self.slideshow_interval_secs,
            self.loop_navigation,
            self.wheel_zoom_percent,
            self.anim_auto_play,
            self.fullscreen_hide_secs,
            self.editor_overwrite_original,
            self.nav_buttons_hide_secs,
            self.transition_mode.as_key(),
            self.auto_check_updates,
        )
    }

    /// 从 `key=value` 文本解析设置，未知或非法字段安全回退到默认值。
    #[must_use]
    pub fn from_ini(content: &str) -> Self {
        let mut s = Self::default();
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
                "fullscreen_hide_secs" => {
                    if let Ok(n) = val.parse::<u64>() {
                        s.fullscreen_hide_secs = if n == 0 { 0 } else { n.clamp(1, 30) };
                    }
                }
                "editor_overwrite_original" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.editor_overwrite_original = b;
                    }
                }
                "nav_buttons_hide_secs" => {
                    if let Ok(n) = val.parse::<u64>() {
                        s.nav_buttons_hide_secs = if n == 0 { 0 } else { n.clamp(1, 30) };
                    }
                }
                "transition_mode" => {
                    if let Some(m) = TransitionMode::from_key(val) {
                        s.transition_mode = m;
                    }
                }
                "auto_check_updates" => {
                    if let Ok(b) = val.parse::<bool>() {
                        s.auto_check_updates = b;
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
pub fn save_settings(settings: AppSettings) {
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
            slideshow_interval_secs: 8,
            loop_navigation: false,
            wheel_zoom_percent: 20,
            anim_auto_play: false,
            fullscreen_hide_secs: 0,
            editor_overwrite_original: true,
            nav_buttons_hide_secs: 5,
            transition_mode: TransitionMode::Slide,
            auto_check_updates: false,
        };
        let ini = custom.to_ini();
        let parsed = AppSettings::from_ini(&ini);
        assert_eq!(parsed, custom);
        assert!(parsed.fullscreen_hide_timeout().is_none());
        assert!((parsed.wheel_zoom_factor() - 1.20).abs() < 1e-5);
    }

    #[test]
    fn invalid_values_fall_back_safely() {
        let parsed = AppSettings::from_ini(
            "slideshow_interval_secs=999\nwheel_zoom_percent=1\nunknown=abc\n",
        );
        assert_eq!(parsed.slideshow_interval_secs, 60);
        assert_eq!(parsed.wheel_zoom_percent, 5);
        assert!(parsed.dark_theme);
    }
}
