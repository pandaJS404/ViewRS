//! 内置 SVG 图标资源（Lucide 24×24 线框风格，MIT 协议）。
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
        "icons/external-link.svg",
        include_bytes!("../assets/icons/external-link.svg"),
    ),
    (
        "icons/file-image.svg",
        include_bytes!("../assets/icons/file-image.svg"),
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
        "icons/grid-2x2.svg",
        include_bytes!("../assets/icons/grid-2x2.svg"),
    ),
    (
        "icons/images.svg",
        include_bytes!("../assets/icons/images.svg"),
    ),
    ("icons/info.svg", include_bytes!("../assets/icons/info.svg")),
    (
        "icons/keyboard.svg",
        include_bytes!("../assets/icons/keyboard.svg"),
    ),
    (
        "icons/maximize.svg",
        include_bytes!("../assets/icons/maximize.svg"),
    ),
    (
        "icons/minimize.svg",
        include_bytes!("../assets/icons/minimize.svg"),
    ),
    (
        "icons/minus.svg",
        include_bytes!("../assets/icons/minus.svg"),
    ),
    ("icons/moon.svg", include_bytes!("../assets/icons/moon.svg")),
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
        "icons/rotate-ccw.svg",
        include_bytes!("../assets/icons/rotate-ccw.svg"),
    ),
    (
        "icons/rotate-cw.svg",
        include_bytes!("../assets/icons/rotate-cw.svg"),
    ),
    (
        "icons/scan-text.svg",
        include_bytes!("../assets/icons/scan-text.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (
        "icons/square.svg",
        include_bytes!("../assets/icons/square.svg"),
    ),
    ("icons/sun.svg", include_bytes!("../assets/icons/sun.svg")),
    (
        "icons/trash-2.svg",
        include_bytes!("../assets/icons/trash-2.svg"),
    ),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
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
