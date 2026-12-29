//! ViewRS — 极简跨平台 GPU 加速图片查看器入口。

// Windows Release 构建使用 GUI 子系统，避免双击启动时弹出空白控制台黑框。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod assets;
mod associations;
mod cache;
mod decoder;
mod editor;
mod i18n;
mod metadata;
mod ocr;
mod print;
mod raw_preview;
mod scanner;
mod settings;
mod updater;
mod viewer;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::env;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, AppContext, AsyncApp, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowHandle,
    WindowOptions, point, px, size,
};
use gpui_platform::application;

use crate::app::ViewRsApp;
use crate::assets::EmbeddedAssets;
use crate::settings::{SavedWindowBounds, StartupWindowMode};

fn resolve_startup_window_bounds(
    mode: StartupWindowMode,
    saved: Option<SavedWindowBounds>,
    cx: &App,
) -> WindowBounds {
    let default_bounds = Bounds::centered(None, size(px(1240.0), px(780.0)), cx);
    match mode {
        StartupWindowMode::Normal => WindowBounds::Windowed(default_bounds),
        StartupWindowMode::Maximized => WindowBounds::Maximized(default_bounds),
        StartupWindowMode::Fullscreen => WindowBounds::Fullscreen(default_bounds),
        StartupWindowMode::Remember => {
            let Some(saved) = saved else {
                return WindowBounds::Windowed(default_bounds);
            };
            let bounds = Bounds::new(
                point(px(saved.x as f32), px(saved.y as f32)),
                size(px(saved.w.max(320) as f32), px(saved.h.max(240) as f32)),
            );
            // 确保上次记录的窗口至少有 80×80 逻辑像素落在任一当前已连接显示器内，避免拔掉副屏后窗口跑到屏幕外。
            let visible_on_any_display = cx.displays().iter().any(|d| {
                let db = d.bounds();
                let inter_l = f32::from(bounds.left()).max(f32::from(db.left()));
                let inter_t = f32::from(bounds.top()).max(f32::from(db.top()));
                let inter_r = f32::from(bounds.right()).min(f32::from(db.right()));
                let inter_b = f32::from(bounds.bottom()).min(f32::from(db.bottom()));
                (inter_r - inter_l) >= 80.0 && (inter_b - inter_t) >= 80.0
            });
            let safe_bounds = if visible_on_any_display {
                bounds
            } else {
                default_bounds
            };
            if saved.maximized {
                WindowBounds::Maximized(safe_bounds)
            } else {
                WindowBounds::Windowed(safe_bounds)
            }
        }
    }
}

/// 桥接平台层 `on_open_urls`（macOS Finder 双击 / `open`）与已创建的 GPUI 窗口。
struct OpenUrlBridge {
    pending: VecDeque<PathBuf>,
    target: Option<(AsyncApp, WindowHandle<ViewRsApp>)>,
}

/// 将 `file://` URL（含 `%XX` UTF-8 百分号编码）或纯本地路径解析为 `PathBuf`。
fn file_url_to_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let path_str = if let Some(rest) = trimmed
        .strip_prefix("file://")
        .or_else(|| trimmed.strip_prefix("FILE://"))
    {
        let without_host = rest
            .strip_prefix("localhost/")
            .map(|p| format!("/{p}"))
            .or_else(|| rest.strip_prefix("LOCALHOST/").map(|p| format!("/{p}")))
            .unwrap_or_else(|| rest.to_owned());
        let decoded = percent_decode_utf8(&without_host);
        #[cfg(target_os = "windows")]
        let decoded = {
            let bytes = decoded.as_bytes();
            if bytes.len() >= 3
                && bytes[0] == b'/'
                && bytes[1].is_ascii_alphabetic()
                && bytes[2] == b':'
            {
                decoded[1..].to_owned()
            } else {
                decoded
            }
        };
        decoded
    } else if trimmed.contains("://") {
        return None;
    } else {
        trimmed.to_owned()
    };

    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

/// 解码 URL 路径中的 `%XX` 字节序列（兼容中文路径、空格与特殊符号）。
fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn dispatch_open_path(async_app: AsyncApp, handle: WindowHandle<ViewRsApp>, path: PathBuf) {
    async_app
        .spawn(async move |cx: &mut AsyncApp| {
            let _ = handle.update(cx, |app, window, cx| {
                app.open_path(&path, window, cx);
                window.activate_window();
            });
            cx.update(|cx| cx.activate(true));
        })
        .detach();
}

fn main() {
    env_logger::init();
    let initial_path: Option<PathBuf> = env::args_os().nth(1).map(PathBuf::from);
    let bridge = Rc::new(RefCell::new(OpenUrlBridge {
        pending: VecDeque::new(),
        target: None,
    }));

    let app = application()
        .with_assets(EmbeddedAssets)
        .with_quit_mode(QuitMode::LastWindowClosed);

    // 处理 macOS Finder 双击 / `open <file>` 触发的 `application:openURLs:` Apple Event
    // （同时覆盖冷启动与已在运行时再次双击图片的场景）。
    let bridge_for_urls = Rc::clone(&bridge);
    app.on_open_urls(move |urls| {
        let Some(path) = urls.iter().find_map(|u| file_url_to_path(u)) else {
            return;
        };
        let target = {
            let mut state = bridge_for_urls.borrow_mut();
            if let Some(target) = state.target.clone() {
                Some(target)
            } else {
                state.pending.push_back(path.clone());
                None
            }
        };
        if let Some((async_app, handle)) = target {
            dispatch_open_path(async_app, handle, path);
        }
    });

    app.run(move |cx: &mut App| {
        actions::register_keybindings(cx);

        let startup_settings = settings::load_settings();
        let window_bounds = resolve_startup_window_bounds(
            startup_settings.startup_window_mode,
            startup_settings.saved_window_bounds,
            cx,
        );
        let options = WindowOptions {
            window_bounds: Some(window_bounds),
            window_min_size: Some(size(px(320.0), px(240.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("ViewRS".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.0), px(13.0))),
            }),
            ..Default::default()
        };

        let queued_startup = bridge.borrow_mut().pending.pop_back();
        let startup_path = initial_path.clone().or(queued_startup);

        let open_task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| ViewRsApp::new(startup_path, window, cx))
        });

        let bridge_for_ready = Rc::clone(&bridge);
        cx.spawn(async move |cx: &mut AsyncApp| match open_task.await {
            Ok(handle) => {
                let late_path = {
                    let mut state = bridge_for_ready.borrow_mut();
                    state.target = Some((cx.clone(), handle));
                    state.pending.pop_back()
                };
                if let Some(path) = late_path {
                    let _ = handle.update(cx, |app, window, cx| {
                        app.open_path(&path, window, cx);
                        window.activate_window();
                    });
                    cx.update(|cx| cx.activate(true));
                }
            }
            Err(err) => log::error!("打开 ViewRS 主窗口失败：{err}"),
        })
        .detach();

        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_urls_with_percent_encoded_utf8_and_spaces() {
        assert_eq!(
            file_url_to_path("file:///tmp/viewrs_test_sample.png"),
            Some(PathBuf::from("/tmp/viewrs_test_sample.png"))
        );
        assert_eq!(
            file_url_to_path("file://localhost/Users/alice/My%20Photos/%E9%A3%8E%E6%99%AF.png"),
            Some(PathBuf::from("/Users/alice/My Photos/风景.png"))
        );
        assert_eq!(
            file_url_to_path("/Users/alice/direct.jpg"),
            Some(PathBuf::from("/Users/alice/direct.jpg"))
        );
        assert_eq!(file_url_to_path("https://example.com/a.png"), None);
        assert_eq!(file_url_to_path("   "), None);
    }
}
