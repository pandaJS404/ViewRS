//! GPUI 动作定义与跨平台快捷键绑定（完整兼容 Windows 图片查看器 / Windows 照片）。
//!
//! 使用 `secondary-` 修饰键在 macOS 上自动映射为 `Cmd`，在 Windows 与 Linux 上映射为 `Ctrl`。

use gpui::{App, KeyBinding, actions};

actions!(
    viewrs,
    [
        /// 打开系统原生文件对话框选择图片（并自动加载其所在文件夹内全部图片）。
        OpenFile,
        /// 打开系统原生文件夹对话框并加载文件夹内全部受支持图片。
        OpenFolder,
        /// 切换到上一张图片。
        PrevImage,
        /// 切换到下一张图片。
        NextImage,
        /// 跳到第一张图片。
        FirstImage,
        /// 跳到最后一张图片。
        LastImage,
        /// 适应窗口。
        FitWindow,
        /// 1:1 实际尺寸。
        ActualSize,
        /// 在「适应窗口」与「1:1 实际尺寸」之间切换。
        ToggleFitOrActual,
        /// 放大视图。
        ZoomIn,
        /// 缩小视图。
        ZoomOut,
        /// 顺时针旋转 90°。
        RotateCw,
        /// 逆时针旋转 90°。
        RotateCcw,
        /// 切换全屏模式。
        ToggleFullscreen,
        /// 幻灯片播放 / 暂停（每 3 秒自动切换下一张）。
        ToggleSlideshow,
        /// 关闭幻灯片 / 全屏 / 浮层（按优先级退出）。
        Escape,
        /// 将当前图片像素复制到系统剪贴板。
        CopyImage,
        /// 打印当前图片（调用跨平台 `src/print.rs` 原生打印）。
        PrintImage,
        /// 将当前图片移入系统回收站 / 废纸篓。
        TrashImage,
        /// 切换右上角 EXIF 信息浮层。
        ToggleInfo,
        /// 切换透明背景棋盘格显示。
        ToggleCheckerboard,
        /// 切换暗色画布 / 浅色画廊底主题。
        ToggleTheme,
        /// 切换底部缩略图栏显示。
        ToggleFilmstrip,
        /// 播放 / 暂停动图（GIF / WebP）。
        ToggleAnimation,
        /// 打开导出 / 批量格式转换弹窗（Ctrl/Cmd+S）。
        OpenExport,
        /// 打开轻量编辑 / 裁剪弹窗（Ctrl/Cmd+E）。
        OpenEditor,
        /// 打开默认应用 / 文件关联配置弹窗（Ctrl/Cmd+,）。
        OpenAssociations,
    ]
);

#[cfg(target_os = "macos")]
macro_rules! sec {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}

#[cfg(not(target_os = "macos"))]
macro_rules! sec {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

/// 注册 ViewRS 的全部跨平台快捷键绑定。
pub fn register_keybindings(cx: &mut App) {
    let context = Some("ViewRs");
    cx.bind_keys([
        // 打开文件 / 打开文件夹 / 复制 / 打印（兼容 macOS Cmd 与 Windows/Linux Ctrl）
        KeyBinding::new(sec!("o"), OpenFile, context),
        KeyBinding::new(sec!("shift-o"), OpenFolder, context),
        KeyBinding::new(sec!("c"), CopyImage, context),
        KeyBinding::new(sec!("p"), PrintImage, context),
        // 翻图与跳转
        KeyBinding::new("left", PrevImage, context),
        KeyBinding::new("pageup", PrevImage, context),
        KeyBinding::new("a", PrevImage, context),
        KeyBinding::new("right", NextImage, context),
        KeyBinding::new("pagedown", NextImage, context),
        KeyBinding::new("d", NextImage, context),
        KeyBinding::new("home", FirstImage, context),
        KeyBinding::new("end", LastImage, context),
        // 缩放（兼容 Windows Photos Ctrl+/Ctrl-/Ctrl+0/Ctrl+1 与单键）
        KeyBinding::new("0", FitWindow, context),
        KeyBinding::new(sec!("0"), FitWindow, context),
        KeyBinding::new("1", ActualSize, context),
        KeyBinding::new(sec!("1"), ActualSize, context),
        KeyBinding::new("=", ZoomIn, context),
        KeyBinding::new("+", ZoomIn, context),
        KeyBinding::new(sec!("="), ZoomIn, context),
        KeyBinding::new(sec!("+"), ZoomIn, context),
        KeyBinding::new("-", ZoomOut, context),
        KeyBinding::new(sec!("-"), ZoomOut, context),
        // 旋转
        KeyBinding::new("r", RotateCw, context),
        KeyBinding::new(sec!("r"), RotateCw, context),
        KeyBinding::new("shift-r", RotateCcw, context),
        KeyBinding::new(sec!("shift-r"), RotateCcw, context),
        // 查看、全屏、幻灯片与退出
        KeyBinding::new("f", ToggleFullscreen, context),
        KeyBinding::new("f11", ToggleFullscreen, context),
        KeyBinding::new("f5", ToggleSlideshow, context),
        KeyBinding::new("escape", Escape, context),
        // 文件操作、属性浮层与外观
        KeyBinding::new("delete", TrashImage, context),
        KeyBinding::new("i", ToggleInfo, context),
        KeyBinding::new("alt-enter", ToggleInfo, context),
        KeyBinding::new("t", ToggleCheckerboard, context),
        KeyBinding::new("l", ToggleTheme, context),
        KeyBinding::new("g", ToggleFilmstrip, context),
        KeyBinding::new("space", ToggleAnimation, context),
        KeyBinding::new(sec!("s"), OpenExport, context),
        KeyBinding::new(sec!("e"), OpenEditor, context),
        KeyBinding::new(sec!(","), OpenAssociations, context),
    ]);
}
