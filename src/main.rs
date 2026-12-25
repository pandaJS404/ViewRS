//! ViewRS v0.2.30 — 极简跨平台 GPU 加速图片查看器入口。

// Windows Release 构建使用 GUI 子系统，避免双击启动时弹出空白控制台黑框。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod assets;
mod associations;
mod cache;
mod decoder;
mod editor;
mod metadata;
mod print;
mod scanner;
mod settings;
mod updater;
mod viewer;

use std::env;
use std::path::PathBuf;

use gpui::{
    App, AppContext, Bounds, QuitMode, TaskExt, TitlebarOptions, WindowBounds, WindowOptions,
    point, px, size,
};
use gpui_platform::application;

use crate::app::ViewRsApp;
use crate::assets::EmbeddedAssets;

fn main() {
    env_logger::init();
    let initial_path: Option<PathBuf> = env::args_os().nth(1).map(PathBuf::from);

    application()
        .with_assets(EmbeddedAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            actions::register_keybindings(cx);

            let bounds = Bounds::centered(None, size(px(1240.0), px(780.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("ViewRS".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.0), px(19.0))),
                }),
                ..Default::default()
            };

            let startup_path = initial_path.clone();
            cx.open_window(options, move |window, cx| {
                cx.new(|cx| ViewRsApp::new(startup_path, window, cx))
            })
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}
