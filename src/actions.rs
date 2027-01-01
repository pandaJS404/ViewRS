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
        /// 在「适应窗口 / 1:1 实际尺寸」之间切换（无边框贴图模式下先退出该模式）。
        ToggleFitOrActual,
        /// 进入或退出「无边框贴图模式」（按当前窗口大小贴合图片并隐藏顶/底栏，Esc 退出）。
        ToggleFramelessFit,
        /// 放大视图。
        ZoomIn,
        /// 缩小视图。
        ZoomOut,
        /// 顺时针旋转 90°。
        RotateCw,
        /// 逆时针旋转 90°。
        RotateCcw,
        /// 水平镜像翻转当前图片。
        FlipHorizontal,
        /// 垂直镜像翻转当前图片。
        FlipVertical,
        /// 切换全屏模式。
        ToggleFullscreen,
        /// 刷新当前图片并重扫目录（F5 / Ctrl/Cmd+R）。
        ReloadImage,
        /// 幻灯片播放 / 退出（F6）。
        ToggleSlideshow,
        /// 关闭幻灯片 / 全屏 / 浮层（按优先级退出）。
        Escape,
        /// 将当前图片像素复制到系统剪贴板。
        CopyImage,
        /// 将当前图片文件路径复制到系统剪贴板（Ctrl/Cmd+Shift+C）。
        CopyFilePath,
        /// 全选当前实况文本（OCR）识别出的全部文字（Ctrl/Cmd+A）。
        SelectAllText,
        /// 打印当前图片（调用跨平台 `src/print.rs` 原生打印）。
        PrintImage,
        /// 将当前图片移入系统回收站 / 废纸篓。
        TrashImage,
        /// 切换右上角 EXIF 信息浮层。
        ToggleInfo,
        /// 切换右侧原生 OCR 文字识别面板（O）。
        RunOcr,
        /// 切换透明背景棋盘格显示。
        ToggleCheckerboard,
        /// 切换暗色画布 / 浅色画廊底主题。
        ToggleTheme,
        /// 切换底部缩略图栏显示。
        ToggleFilmstrip,
        /// 显示 / 隐藏顶部与底部工具栏（H）。
        ToggleToolbar,
        /// 播放 / 暂停动图（GIF / WebP）。
        ToggleAnimation,
        /// 打开导出 / 批量格式转换弹窗（Ctrl/Cmd+S）。
        OpenExport,
        /// 打开轻量编辑 / 裁剪弹窗（Ctrl/Cmd+E）。
        OpenEditor,
        /// 使用已配置的外部程序打开当前图片（Alt+E / ⌥E）。
        OpenExternalEditor,
        /// 打开默认应用 / 文件关联配置弹窗（Ctrl/Cmd+,）。
        OpenAssociations,
        /// 就地重命名当前图片（F2）。
        RenameFile,
        /// 切换窗口置顶（Ctrl/Cmd+T）。
        ToggleAlwaysOnTop,
        /// 关闭当前窗口（Cmd/Ctrl+W）。
        CloseWindow,
        /// 退出应用（Cmd/Ctrl+Q）。
        QuitApp,
        /// 在确认弹窗（如删除确认框）中按 Enter 确认主操作。
        ConfirmDialog,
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
    let modal_context = Some("ViewRsModal");
    cx.bind_keys([
        // 模态弹窗（重命名/设置/打印/导出/编辑/删除确认等）仅保留 Esc 关闭及主/小键盘 Enter 确认，彻底隔离画布单键与组合键。
        KeyBinding::new("escape", Escape, modal_context),
        KeyBinding::new("enter", ConfirmDialog, modal_context),
        KeyBinding::new("numpadenter", ConfirmDialog, modal_context),
        KeyBinding::new("kp_enter", ConfirmDialog, modal_context),
        // 全局窗口关闭与退出应用（macOS Cmd+W / Cmd+Q，Windows/Linux Ctrl+W / Ctrl+Q）
        KeyBinding::new(sec!("w"), CloseWindow, None),
        KeyBinding::new(sec!("q"), QuitApp, None),
        // 打开文件 / 打开文件夹 / 复制 / 打印（兼容 macOS Cmd 与 Windows/Linux Ctrl）
        KeyBinding::new(sec!("o"), OpenFile, context),
        KeyBinding::new(sec!("shift-o"), OpenFolder, context),
        KeyBinding::new(sec!("c"), CopyImage, context),
        KeyBinding::new(sec!("shift-c"), CopyFilePath, context),
        KeyBinding::new(sec!("a"), SelectAllText, context),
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
        // 视图模式与缩放（1 适应窗口 / 2 实际尺寸 1:1 / 3 无边框贴图，兼容 Ctrl/Cmd 组合键）
        KeyBinding::new("1", FitWindow, context),
        KeyBinding::new(sec!("1"), FitWindow, context),
        KeyBinding::new("2", ActualSize, context),
        KeyBinding::new(sec!("2"), ActualSize, context),
        KeyBinding::new("3", ToggleFramelessFit, context),
        KeyBinding::new(sec!("3"), ToggleFramelessFit, context),
        KeyBinding::new("=", ZoomIn, context),
        KeyBinding::new("+", ZoomIn, context),
        KeyBinding::new(sec!("="), ZoomIn, context),
        KeyBinding::new(sec!("+"), ZoomIn, context),
        KeyBinding::new("-", ZoomOut, context),
        KeyBinding::new(sec!("-"), ZoomOut, context),
        // 旋转
        KeyBinding::new("r", RotateCw, context),
        KeyBinding::new("shift-r", RotateCcw, context),
        KeyBinding::new(sec!("shift-r"), RotateCcw, context),
        KeyBinding::new("shift-h", FlipHorizontal, context),
        KeyBinding::new("shift-v", FlipVertical, context),
        // 查看、刷新、全屏、幻灯片与退出
        KeyBinding::new("f", ToggleFullscreen, context),
        KeyBinding::new("f11", ToggleFullscreen, context),
        #[cfg(target_os = "macos")]
        KeyBinding::new("ctrl-cmd-f", ToggleFullscreen, context),
        KeyBinding::new("f5", ReloadImage, context),
        KeyBinding::new(sec!("r"), ReloadImage, context),
        KeyBinding::new("f6", ToggleSlideshow, context),
        KeyBinding::new("escape", Escape, context),
        // 文件操作、属性浮层与外观
        KeyBinding::new("delete", TrashImage, context),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-backspace", TrashImage, context),
        KeyBinding::new("i", ToggleInfo, context),
        KeyBinding::new(sec!("i"), ToggleInfo, context),
        KeyBinding::new("alt-enter", ToggleInfo, context),
        KeyBinding::new("o", RunOcr, context),
        KeyBinding::new("t", ToggleCheckerboard, context),
        KeyBinding::new("l", ToggleTheme, context),
        KeyBinding::new("g", ToggleFilmstrip, context),
        KeyBinding::new("h", ToggleToolbar, context),
        KeyBinding::new("space", ToggleAnimation, context),
        KeyBinding::new(sec!("s"), OpenExport, context),
        KeyBinding::new(sec!("e"), OpenEditor, context),
        KeyBinding::new("alt-e", OpenExternalEditor, context),
        KeyBinding::new(sec!(","), OpenAssociations, context),
        KeyBinding::new("f2", RenameFile, context),
        KeyBinding::new(sec!("t"), ToggleAlwaysOnTop, context),
    ]);
}
