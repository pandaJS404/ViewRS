//! 内置 SVG 图标资源（Lucide 24×24 线框风格，stroke-width=1.75，MIT/ISC 协议）。
//!
//! 所有图标通过 `include_bytes!` 编译进可执行文件，零外部运行时路径依赖。

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

const ICON_ENTRIES: &[(&str, &[u8])] = &[
    (
        "icons/actual-size.svg",
        include_bytes!("../assets/icons/actual-size.svg"),
    ),
    (
        "icons/app-window.svg",
        include_bytes!("../assets/icons/app-window.svg"),
    ),
    (
        "icons/arrow-up-down.svg",
        include_bytes!("../assets/icons/arrow-up-down.svg"),
    ),
    (
        "icons/check-square.svg",
        include_bytes!("../assets/icons/check-square.svg"),
    ),
    (
        "icons/chevron-left.svg",
        include_bytes!("../assets/icons/chevron-left.svg"),
    ),
    (
        "icons/chevron-right.svg",
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (
        "icons/circle-dot.svg",
        include_bytes!("../assets/icons/circle-dot.svg"),
    ),
    (
        "icons/convert.svg",
        include_bytes!("../assets/icons/convert.svg"),
    ),
    ("icons/copy.svg", include_bytes!("../assets/icons/copy.svg")),
    ("icons/crop.svg", include_bytes!("../assets/icons/crop.svg")),
    (
        "icons/download.svg",
        include_bytes!("../assets/icons/download.svg"),
    ),
    (
        "icons/expand.svg",
        include_bytes!("../assets/icons/expand.svg"),
    ),
    (
        "icons/external-link.svg",
        include_bytes!("../assets/icons/external-link.svg"),
    ),
    ("icons/eye.svg", include_bytes!("../assets/icons/eye.svg")),
    (
        "icons/file-image.svg",
        include_bytes!("../assets/icons/file-image.svg"),
    ),
    (
        "icons/flip-horizontal.svg",
        include_bytes!("../assets/icons/flip-horizontal.svg"),
    ),
    (
        "icons/flip-vertical.svg",
        include_bytes!("../assets/icons/flip-vertical.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../assets/icons/folder.svg"),
    ),
    (
        "icons/frameless.svg",
        include_bytes!("../assets/icons/frameless.svg"),
    ),
    (
        "icons/gallery-horizontal.svg",
        include_bytes!("../assets/icons/gallery-horizontal.svg"),
    ),
    (
        "icons/globe.svg",
        include_bytes!("../assets/icons/globe.svg"),
    ),
    (
        "icons/grid-2x2.svg",
        include_bytes!("../assets/icons/grid-2x2.svg"),
    ),
    ("icons/hash.svg", include_bytes!("../assets/icons/hash.svg")),
    ("icons/info.svg", include_bytes!("../assets/icons/info.svg")),
    (
        "icons/keyboard.svg",
        include_bytes!("../assets/icons/keyboard.svg"),
    ),
    (
        "icons/layers.svg",
        include_bytes!("../assets/icons/layers.svg"),
    ),
    ("icons/lock.svg", include_bytes!("../assets/icons/lock.svg")),
    (
        "icons/log-out.svg",
        include_bytes!("../assets/icons/log-out.svg"),
    ),
    (
        "icons/maximize.svg",
        include_bytes!("../assets/icons/maximize.svg"),
    ),
    (
        "icons/message-square.svg",
        include_bytes!("../assets/icons/message-square.svg"),
    ),
    (
        "icons/minimize.svg",
        include_bytes!("../assets/icons/minimize.svg"),
    ),
    (
        "icons/minus.svg",
        include_bytes!("../assets/icons/minus.svg"),
    ),
    (
        "icons/monitor.svg",
        include_bytes!("../assets/icons/monitor.svg"),
    ),
    ("icons/moon.svg", include_bytes!("../assets/icons/moon.svg")),
    (
        "icons/mouse-pointer-click.svg",
        include_bytes!("../assets/icons/mouse-pointer-click.svg"),
    ),
    (
        "icons/mouse.svg",
        include_bytes!("../assets/icons/mouse.svg"),
    ),
    (
        "icons/move-horizontal.svg",
        include_bytes!("../assets/icons/move-horizontal.svg"),
    ),
    ("icons/move.svg", include_bytes!("../assets/icons/move.svg")),
    (
        "icons/panel-top.svg",
        include_bytes!("../assets/icons/panel-top.svg"),
    ),
    (
        "icons/pause.svg",
        include_bytes!("../assets/icons/pause.svg"),
    ),
    (
        "icons/pencil.svg",
        include_bytes!("../assets/icons/pencil.svg"),
    ),
    ("icons/pin.svg", include_bytes!("../assets/icons/pin.svg")),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    ("icons/plus.svg", include_bytes!("../assets/icons/plus.svg")),
    (
        "icons/printer.svg",
        include_bytes!("../assets/icons/printer.svg"),
    ),
    (
        "icons/refresh-cw.svg",
        include_bytes!("../assets/icons/refresh-cw.svg"),
    ),
    (
        "icons/repeat.svg",
        include_bytes!("../assets/icons/repeat.svg"),
    ),
    (
        "icons/rotate-ccw.svg",
        include_bytes!("../assets/icons/rotate-ccw.svg"),
    ),
    (
        "icons/rotate-cw.svg",
        include_bytes!("../assets/icons/rotate-cw.svg"),
    ),
    ("icons/save.svg", include_bytes!("../assets/icons/save.svg")),
    (
        "icons/scan-text.svg",
        include_bytes!("../assets/icons/scan-text.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (
        "icons/sliders-horizontal.svg",
        include_bytes!("../assets/icons/sliders-horizontal.svg"),
    ),
    (
        "icons/sparkles.svg",
        include_bytes!("../assets/icons/sparkles.svg"),
    ),
    (
        "icons/square.svg",
        include_bytes!("../assets/icons/square.svg"),
    ),
    ("icons/sun.svg", include_bytes!("../assets/icons/sun.svg")),
    (
        "icons/timer.svg",
        include_bytes!("../assets/icons/timer.svg"),
    ),
    (
        "icons/trash-2.svg",
        include_bytes!("../assets/icons/trash-2.svg"),
    ),
    ("icons/type.svg", include_bytes!("../assets/icons/type.svg")),
    (
        "icons/wallpaper.svg",
        include_bytes!("../assets/icons/wallpaper.svg"),
    ),
    (
        "icons/wrap-text.svg",
        include_bytes!("../assets/icons/wrap-text.svg"),
    ),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
    (
        "icons/zoom-in.svg",
        include_bytes!("../assets/icons/zoom-in.svg"),
    ),
    ("app-icon.png", include_bytes!("../assets/icon.png")),
];

/// GPUI 静态资源提供器，向 `svg().path("icons/<name>.svg")` 提供内嵌字节。
pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let found = ICON_ENTRIES
            .iter()
            .find(|(entry_path, _)| *entry_path == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes));
        Ok(found)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let items = ICON_ENTRIES
            .iter()
            .filter(|(entry_path, _)| entry_path.starts_with(path))
            .map(|(entry_path, _)| SharedString::from(*entry_path))
            .collect();
        Ok(items)
    }
}
