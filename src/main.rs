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
mod icc;
mod metadata;
mod ocr;
mod print;
mod raw_preview;
mod scanner;
mod settings;
mod single_instance;
mod updater;
mod viewer;
mod wallpaper;
#[cfg(target_os = "windows")]
mod win32_window;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::env;
use std::path::PathBuf;
use std::rc::Rc;

#[cfg(target_os = "linux")]
use gpui::WindowDecorations;
use gpui::{
    App, AppContext, AsyncApp, Bounds, DisplayId, QuitMode, TitlebarOptions, WindowBounds,
    WindowHandle, WindowOptions, point, px, size,
};
use gpui_platform::application;

use crate::app::ViewRsApp;
use crate::assets::EmbeddedAssets;
use crate::settings::{SavedWindowBounds, StartupWindowMode};

/// 从已连接显示器列表中挑出最匹配 `saved` 窗口矩形的目标显示器索引。
///
/// 优先匹配包含窗口中心点的显示器（与 Windows `gpui_platform_windows` 的 `check_given_bounds`
/// 判定完全一致），否则回退到重叠面积最大且至少有 `80×80` 逻辑像素可见的显示器。
fn pick_matching_display_index(
    bounds: Bounds<gpui::Pixels>,
    display_bounds: &[Bounds<gpui::Pixels>],
) -> Option<usize> {
    let center = bounds.center();
    let cx_f = f32::from(center.x);
    let cy_f = f32::from(center.y);
    if let Some(idx) = display_bounds.iter().position(|db| {
        cx_f >= f32::from(db.left())
            && cx_f < f32::from(db.right())
            && cy_f >= f32::from(db.top())
            && cy_f < f32::from(db.bottom())
    }) {
        return Some(idx);
    }

    let mut best: Option<(usize, f32)> = None;
    for (idx, db) in display_bounds.iter().enumerate() {
        let inter_w = f32::from(bounds.right()).min(f32::from(db.right()))
            - f32::from(bounds.left()).max(f32::from(db.left()));
        let inter_h = f32::from(bounds.bottom()).min(f32::from(db.bottom()))
            - f32::from(bounds.top()).max(f32::from(db.top()));
        if inter_w >= 80.0 && inter_h >= 80.0 {
            let area = inter_w * inter_h;
            if best.is_none_or(|(_, best_area)| area > best_area) {
                best = Some((idx, area));
            }
        }
    }
    best.map(|(idx, _)| idx)
}

/// 取显示器的有效工作区（排除任务栏/菜单栏；若平台返回退化矩形则回退到完整屏区域）。
fn effective_work_area(
    full_bounds: Bounds<gpui::Pixels>,
    visible_bounds: Bounds<gpui::Pixels>,
) -> Bounds<gpui::Pixels> {
    if f32::from(visible_bounds.size.width) >= 1.0 && f32::from(visible_bounds.size.height) >= 1.0 {
        visible_bounds
    } else {
        full_bounds
    }
}

const WINDOW_MIN_WIDTH: f32 = 560.0;
const WINDOW_MIN_HEIGHT: f32 = 420.0;
/// 底层窗口最小尺寸与无边框贴图模式保持一致，避免超长竖图/全景图被系统强行撑出大黑边。
const FRAMELESS_MIN_WIDTH: f32 = 160.0;
const FRAMELESS_MIN_HEIGHT: f32 = 96.0;

/// 将窗口矩形收缩并平移至目标显示器的可见工作区内，防止换到小屏/低分辨率屏幕时超出显示。
fn clamp_bounds_to_work_area(
    bounds: Bounds<gpui::Pixels>,
    work_area: Bounds<gpui::Pixels>,
) -> Bounds<gpui::Pixels> {
    let work_left = f32::from(work_area.left());
    let work_top = f32::from(work_area.top());
    let work_w = f32::from(work_area.size.width).max(1.0);
    let work_h = f32::from(work_area.size.height).max(1.0);

    let min_w = WINDOW_MIN_WIDTH.min(work_w);
    let min_h = WINDOW_MIN_HEIGHT.min(work_h);
    let clamped_w = f32::from(bounds.size.width).clamp(min_w, work_w);
    let clamped_h = f32::from(bounds.size.height).clamp(min_h, work_h);

    let max_x = (work_left + work_w - clamped_w).max(work_left);
    let max_y = (work_top + work_h - clamped_h).max(work_top);
    let clamped_x = f32::from(bounds.origin.x).clamp(work_left, max_x);
    let clamped_y = f32::from(bounds.origin.y).clamp(work_top, max_y);

    Bounds::new(
        point(px(clamped_x), px(clamped_y)),
        size(px(clamped_w), px(clamped_h)),
    )
}

/// 在目标显示器可见工作区内居中放置指定尺寸的窗口（尺寸超出工作区时自动收缩）。
fn center_size_in_work_area(
    desired: gpui::Size<gpui::Pixels>,
    work_area: Bounds<gpui::Pixels>,
) -> Bounds<gpui::Pixels> {
    let work_left = f32::from(work_area.left());
    let work_top = f32::from(work_area.top());
    let work_w = f32::from(work_area.size.width).max(1.0);
    let work_h = f32::from(work_area.size.height).max(1.0);

    let min_w = WINDOW_MIN_WIDTH.min(work_w);
    let min_h = WINDOW_MIN_HEIGHT.min(work_h);
    let clamped_w = f32::from(desired.width).clamp(min_w, work_w);
    let clamped_h = f32::from(desired.height).clamp(min_h, work_h);

    let centered_x = work_left + ((work_w - clamped_w) * 0.5).max(0.0);
    let centered_y = work_top + ((work_h - clamped_h) * 0.5).max(0.0);

    Bounds::new(
        point(px(centered_x), px(centered_y)),
        size(px(clamped_w), px(clamped_h)),
    )
}

fn resolve_startup_window_bounds(
    mode: StartupWindowMode,
    saved: Option<SavedWindowBounds>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let displays = cx.displays();
    let fallback_display = cx.primary_display().or_else(|| displays.first().cloned());
    let default_bounds = if let Some(display) = fallback_display.as_ref() {
        let work_area = effective_work_area(display.bounds(), display.visible_bounds());
        center_size_in_work_area(size(px(1240.0), px(780.0)), work_area)
    } else {
        Bounds::centered(None, size(px(1240.0), px(780.0)), cx)
    };
    let fallback_display_id = fallback_display.as_ref().map(|d| d.id());

    match mode {
        StartupWindowMode::Normal => (WindowBounds::Windowed(default_bounds), fallback_display_id),
        StartupWindowMode::Maximized => {
            (WindowBounds::Maximized(default_bounds), fallback_display_id)
        }
        StartupWindowMode::Fullscreen => (
            WindowBounds::Fullscreen(default_bounds),
            fallback_display_id,
        ),
        StartupWindowMode::Remember => {
            let Some(saved) = saved else {
                return (WindowBounds::Windowed(default_bounds), fallback_display_id);
            };
            let bounds = Bounds::new(
                point(px(saved.x as f32), px(saved.y as f32)),
                size(
                    px(saved.w.max(WINDOW_MIN_WIDTH as u32) as f32),
                    px(saved.h.max(WINDOW_MIN_HEIGHT as u32) as f32),
                ),
            );
            let display_rects: Vec<Bounds<gpui::Pixels>> =
                displays.iter().map(|d| d.bounds()).collect();
            let (safe_bounds, target_display_id) =
                if let Some(idx) = pick_matching_display_index(bounds, &display_rects) {
                    let target = &displays[idx];
                    let work_area = effective_work_area(target.bounds(), target.visible_bounds());
                    // 既保证尺寸不超过目标屏可见工作区，又保证整个窗口不越界或遮挡任务栏，
                    // 同时其中心必然落在目标显示器内，不会触发 GPUI 回退。
                    (
                        clamp_bounds_to_work_area(bounds, work_area),
                        Some(target.id()),
                    )
                } else if let Some(display) = fallback_display.as_ref() {
                    // 原副屏已拔掉或坐标整体落出当前屏幕：保留记忆宽高并按主屏工作区收缩居中。
                    let work_area = effective_work_area(display.bounds(), display.visible_bounds());
                    (
                        center_size_in_work_area(bounds.size, work_area),
                        Some(display.id()),
                    )
                } else {
                    (default_bounds, None)
                };
            let wb = if saved.maximized {
                WindowBounds::Maximized(safe_bounds)
            } else {
                WindowBounds::Windowed(safe_bounds)
            };
            (wb, target_display_id)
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
    // 仅在启动阶段读取一次设置并复用，避免主线程重复读盘。
    let startup_settings = settings::load_settings();
    #[cfg(not(target_os = "macos"))]
    let single_instance_server = {
        if startup_settings.single_instance {
            if single_instance::try_forward_to_existing(initial_path.as_deref()) {
                return;
            }
            single_instance::start_server()
        } else {
            None
        }
    };

    // 若命令行携带图片文件，立即在后台线程与 GPUI/DirectX 窗口初始化并行预解码，
    // 既让主线程毫秒级进入 Win32 消息循环（消除 Windows 启动鼠标蓝圈），又实现首帧零延迟上屏。
    let predecode_handle = initial_path
        .as_ref()
        .filter(|p| p.is_file())
        .cloned()
        .map(|path| {
            std::thread::spawn(move || {
                let res = decoder::decode_file(&path).ok().map(std::sync::Arc::new);
                (path, res)
            })
        });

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
        cx.on_action(|_: &actions::QuitApp, cx| {
            cx.quit();
        });

        let (window_bounds, display_id) = resolve_startup_window_bounds(
            startup_settings.startup_window_mode,
            startup_settings.saved_window_bounds,
            cx,
        );
        let options = WindowOptions {
            window_bounds: Some(window_bounds),
            display_id,
            app_id: Some("viewrs".to_owned()),
            window_min_size: Some(size(px(FRAMELESS_MIN_WIDTH), px(FRAMELESS_MIN_HEIGHT))),
            // Linux（X11 / Wayland）没有 `titlebar.appears_transparent` 这条路径，
            // 必须显式请求客户端装饰（CSD），否则窗口管理器会在应用自绘顶栏外面再套一层原生标题栏。
            // 无合成器时 gpui 会自动回退到服务端装饰。
            #[cfg(target_os = "linux")]
            window_decorations: Some(WindowDecorations::Client),
            titlebar: Some(TitlebarOptions {
                title: Some("ViewRS".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.0), px(13.0))),
            }),
            ..Default::default()
        };

        let queued_startup = bridge.borrow_mut().pending.pop_front();
        let startup_path = initial_path.clone().or(queued_startup);
        let app_settings = startup_settings.clone();

        let open_task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| ViewRsApp::new(app_settings, window, cx))
        });

        let bridge_for_ready = Rc::clone(&bridge);
        cx.spawn(async move |cx: &mut AsyncApp| match open_task.await {
            Ok(handle) => {
                let late_path = {
                    let mut state = bridge_for_ready.borrow_mut();
                    state.target = Some((cx.clone(), handle));
                    state.pending.pop_front()
                };
                if let Some(path) = late_path {
                    let _ = handle.update(cx, |app, window, cx| {
                        app.open_path(&path, window, cx);
                        window.activate_window();
                    });
                    cx.update(|cx| cx.activate(true));
                } else if let Some(path) = startup_path {
                    if let Some(join_handle) = predecode_handle {
                        let predecoded = cx
                            .background_executor()
                            .spawn(async move { join_handle.join().ok() })
                            .await;
                        if let Some((pre_path, Some(decoded))) = predecoded {
                            let _ = handle.update(cx, |app, _, _| {
                                app.seed_predecoded(pre_path, decoded);
                            });
                        }
                    }
                    let _ = handle.update(cx, |app, window, cx| {
                        // 仅当窗口尚未被用户手动打开其他图片时才加载启动参数图，避免竞态覆盖。
                        if !app.has_open_files() {
                            app.open_path(&path, window, cx);
                        }
                    });
                }
                #[cfg(not(target_os = "macos"))]
                if let Some(server) = single_instance_server {
                    cx.spawn(async move |cx: &mut AsyncApp| {
                        loop {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(100))
                                .await;
                            loop {
                                match server.receiver.try_recv() {
                                    Ok(maybe_path) => {
                                        let _ = handle.update(cx, |app, window, cx| {
                                            if let Some(path) = maybe_path {
                                                app.open_path(&path, window, cx);
                                            }
                                            window.activate_window();
                                        });
                                        cx.update(|cx| cx.activate(true));
                                    }
                                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                                }
                            }
                        }
                    })
                    .detach();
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

    #[test]
    fn picks_secondary_display_including_negative_and_right_monitors() {
        let displays = vec![
            Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0))),
            Bounds::new(point(px(1920.0), px(0.0)), size(px(2560.0), px(1440.0))),
            Bounds::new(point(px(-1920.0), px(0.0)), size(px(1920.0), px(1080.0))),
        ];
        // 右侧副屏
        let on_right = Bounds::new(point(px(2100.0), px(120.0)), size(px(1200.0), px(800.0)));
        assert_eq!(pick_matching_display_index(on_right, &displays), Some(1));
        // 左侧负坐标副屏
        let on_left = Bounds::new(point(px(-1600.0), px(100.0)), size(px(1200.0), px(800.0)));
        assert_eq!(pick_matching_display_index(on_left, &displays), Some(2));
        // 已拔掉的离线显示器坐标
        let offscreen = Bounds::new(point(px(6000.0), px(100.0)), size(px(1200.0), px(800.0)));
        assert_eq!(pick_matching_display_index(offscreen, &displays), None);
    }

    #[test]
    fn clamps_oversized_and_off_edge_windows_into_smaller_work_area() {
        let small_work = Bounds::new(point(px(0.0), px(0.0)), size(px(1280.0), px(680.0)));

        // 大屏记忆的 1920x1040 换到 1280x720（含任务栏工作区 1280x680）后收缩且不越界
        let oversized = Bounds::new(point(px(120.0), px(80.0)), size(px(1920.0), px(1040.0)));
        let clamped = clamp_bounds_to_work_area(oversized, small_work);
        assert_eq!(clamped.origin, point(px(0.0), px(0.0)));
        assert_eq!(clamped.size, size(px(1280.0), px(680.0)));

        // 尺寸放得下但右下越界：保持原尺寸并平移回工作区内
        let shifted = Bounds::new(point(px(800.0), px(300.0)), size(px(900.0), px(500.0)));
        let pulled = clamp_bounds_to_work_area(shifted, small_work);
        assert_eq!(pulled.origin, point(px(380.0), px(180.0)));
        assert_eq!(pulled.size, size(px(900.0), px(500.0)));

        // 左侧负坐标副屏同样按工作区回拉
        let left_work = Bounds::new(point(px(-1366.0), px(0.0)), size(px(1366.0), px(728.0)));
        let left_overflow = Bounds::new(point(px(-1500.0), px(-40.0)), size(px(1000.0), px(600.0)));
        let pulled_left = clamp_bounds_to_work_area(left_overflow, left_work);
        assert_eq!(pulled_left.origin, point(px(-1366.0), px(0.0)));
        assert_eq!(pulled_left.size, size(px(1000.0), px(600.0)));
    }

    #[test]
    fn centers_and_clamps_fallback_window_when_display_changes() {
        let small_work = Bounds::new(point(px(0.0), px(0.0)), size(px(1280.0), px(680.0)));

        // 原尺寸小于小屏：保留原宽高并居中
        let fits = center_size_in_work_area(size(px(800.0), px(500.0)), small_work);
        assert_eq!(fits.origin, point(px(240.0), px(90.0)));
        assert_eq!(fits.size, size(px(800.0), px(500.0)));

        // 原尺寸大于小屏：自动收缩到工作区并贴齐左上角
        let too_big = center_size_in_work_area(size(px(1600.0), px(960.0)), small_work);
        assert_eq!(too_big.origin, point(px(0.0), px(0.0)));
        assert_eq!(too_big.size, size(px(1280.0), px(680.0)));
    }
}
