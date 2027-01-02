//! Windows 原生窗口定位、置顶、透明度与 DWM 边框控制（进程内 Win32 API 隔离封装）。
//!
//! 本模块仅在 Windows 目标下编译，集中隔离极少量 Win32 FFI `unsafe` 调用，
//! 替代外部 `powershell.exe` + `Add-Type` 子进程，使无边框贴图模式与窗口置顶
//! 切换耗时从数百毫秒降至亚毫秒级，彻底消除切换抖动。

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow,
};
use windows::Win32::System::Memory::{GetProcessHeaps, HEAP_FLAGS, HeapCompact};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, SetProcessWorkingSetSize,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClientRect, GetCursorPos, GetForegroundWindow,
    GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HTCAPTION, HWND_NOTOPMOST,
    HWND_TOPMOST, IsWindowVisible, IsZoomed, LWA_ALPHA, PostMessageW, SW_MAXIMIZE, SW_RESTORE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, ShowWindow, WM_NCLBUTTONDOWN,
    WS_EX_LAYERED,
};
use windows::core::BOOL;

use crate::viewer::Viewport;

/// Windows 11 `DWMWA_COLOR_NONE`（隐藏 1px 系统亮边）。
const DWMWA_COLOR_NONE_VAL: u32 = 0xffff_fffe;
/// Windows 11 `DWMWA_COLOR_DEFAULT`（恢复系统默认边框）。
const DWMWA_COLOR_DEFAULT_VAL: u32 = 0xffff_ffff;

/// 进入无边框贴图前捕获的完整 Windows 原生窗口外框与最大化状态，用于退出时无漂移原位还原。
#[derive(Clone, Copy, Debug)]
pub struct SavedWin32Bounds {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

struct EnumState {
    target_pid: u32,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` 由同线程的 `find_main_window_hwnd` 传入，指向存活的 `EnumState`。
    let state = unsafe { &mut *(lparam.0 as *mut EnumState) };
    let mut pid = 0u32;
    // SAFETY: `hwnd` 由 `EnumWindows` 回调提供，`pid` 为有效栈变量指针。
    let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid != state.target_pid {
        return BOOL(1);
    }
    // SAFETY: 只读查询窗口可见性，不修改窗口状态。
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    // SAFETY: 只读查询窗口所有者句柄，不修改窗口状态。
    let has_owner = unsafe { GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) };
    if visible && !has_owner {
        state.found = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

fn hwnd_belongs_to_pid(hwnd: HWND, target_pid: u32) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` 为有效栈变量指针。
    let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid == target_pid
}

fn find_main_window_hwnd() -> Option<HWND> {
    // SAFETY: `GetCurrentProcessId` 为无副作用纯查询。
    let target_pid = unsafe { GetCurrentProcessId() };

    // 优先检查当前前台窗口（O(1) 零枚举）。
    // SAFETY: 无副作用只读窗口句柄查询。
    let foreground = unsafe { GetForegroundWindow() };
    if hwnd_belongs_to_pid(foreground, target_pid) {
        return Some(foreground);
    }

    let mut state = EnumState {
        target_pid,
        found: None,
    };
    let lparam = LPARAM((&mut state as *mut EnumState) as isize);
    // SAFETY: `state` 在 `EnumWindows` 同步返回前始终存活且独占可变访问。
    let _ = unsafe { EnumWindows(Some(enum_windows_proc), lparam) };
    state.found
}

fn apply_dwm_frameless_chrome(hwnd: HWND, frameless_chrome: bool) {
    // Windows 11 DWM：无边框贴图模式下隐藏 1px 系统亮边并取消圆角裁剪，退出时恢复默认。
    // Windows 10 上返回错误时安全忽略。
    let corner_pref = if frameless_chrome {
        DWMWCP_DONOTROUND
    } else {
        DWMWCP_DEFAULT
    };
    let border_color = if frameless_chrome {
        DWMWA_COLOR_NONE_VAL
    } else {
        DWMWA_COLOR_DEFAULT_VAL
    };
    // SAFETY: 传入对应属性类型的栈变量指针与精确字节长度。
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const _ as *const c_void,
            size_of::<u32>() as u32,
        )
    };
    // SAFETY: 传入 `u32` 颜色值指针与精确字节长度 4。
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border_color as *const u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
}

fn set_hwnd_opacity(hwnd: HWND, opacity_percent: u8) -> Result<(), String> {
    let pct = opacity_percent.clamp(25, 100);
    // SAFETY: 只读查询当前进程主窗口扩展样式。
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
    let layered_bit = WS_EX_LAYERED.0 as i32;
    if pct >= 100 {
        if (ex_style & layered_bit) != 0 {
            // SAFETY: 仅清除当前进程主窗口的 `WS_EX_LAYERED`，恢复零额外合成开销。
            let _ = unsafe { SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style & !layered_bit) };
        }
        return Ok(());
    }
    if (ex_style & layered_bit) == 0 {
        // SAFETY: 为当前进程主窗口开启 `WS_EX_LAYERED` 以支持整窗透明。
        let _ = unsafe { SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style | layered_bit) };
    }
    let alpha = ((u16::from(pct) * 255 + 50) / 100).clamp(64, 255) as u8;
    // SAFETY: `hwnd` 已启用 `WS_EX_LAYERED`，`alpha` 位于有效范围 `64..=255`。
    unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA) }
        .map_err(|err| format!("设置窗口透明度失败：{err}"))
}

/// 捕获进入无边框贴图前的原始窗口外框与最大化状态（不触发任何窗口消息）。
pub fn capture_window_bounds() -> Option<SavedWin32Bounds> {
    let hwnd = find_main_window_hwnd()?;
    // SAFETY: 只读查询窗口最大化状态与外框矩形。
    let maximized = unsafe { IsZoomed(hwnd).as_bool() };
    let mut wr = RECT::default();
    // SAFETY: 传入有效栈上 `RECT` 指针。
    if unsafe { GetWindowRect(hwnd, &mut wr).is_err() } {
        return None;
    }
    let width = wr.right - wr.left;
    let height = wr.bottom - wr.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(SavedWin32Bounds {
        left: wr.left,
        top: wr.top,
        width,
        height,
        maximized,
    })
}

/// 异步发起 Windows 原生窗口拖动（`ReleaseCapture` + `PostMessageW(WM_NCLBUTTONDOWN, HTCAPTION)`），
/// 避开 `HTCAPTION` 静态热区对 `WM_MOUSEMOVE` / 悬停工具栏 / 双击与右键菜单的拦截。
pub fn start_window_drag() -> bool {
    let Some(hwnd) = find_main_window_hwnd() else {
        return false;
    };
    let mut pt = POINT::default();
    // SAFETY: 传入有效栈上 `POINT` 指针。
    let _ = unsafe { GetCursorPos(&mut pt) };
    let lparam = LPARAM((((pt.y & 0xffff) << 16) | (pt.x & 0xffff)) as isize);
    // SAFETY: 释放当前鼠标捕获并向当前进程主窗口异步投递标题栏拖动消息，不阻塞 GPUI 借用。
    let _ = unsafe { ReleaseCapture() };
    unsafe {
        PostMessageW(
            Some(hwnd),
            WM_NCLBUTTONDOWN,
            WPARAM(HTCAPTION as usize),
            lparam,
        )
    }
    .is_ok()
}

/// 同步设置或取消窗口置顶（`Ctrl+T` 或无边框自动置顶）。
pub fn set_always_on_top(enabled: bool) -> Result<(), String> {
    let hwnd = find_main_window_hwnd().ok_or_else(|| "未找到主窗口句柄".to_owned())?;
    let insert_after = if enabled {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    // SAFETY: `hwnd` 为当前进程顶层窗口，仅更新 Z-Order，不移动或改变尺寸。
    unsafe {
        SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    }
    .map_err(|err| format!("窗口置顶调用失败：{err}"))
}

/// 调节当前窗口不透明度（`25..=100`）；`100` 时移除 `WS_EX_LAYERED` 恢复零合成开销。
pub fn set_window_opacity(opacity_percent: u8) -> Result<(), String> {
    let hwnd = find_main_window_hwnd().ok_or_else(|| "未找到主窗口句柄".to_owned())?;
    set_hwnd_opacity(hwnd, opacity_percent)
}

/// 仅恢复标准 Windows DWM 边框/圆角与 100% 不透明度（用于无边框模式下直接 `F11` 全屏切换）。
pub fn restore_normal_chrome() -> Result<(), String> {
    let hwnd = find_main_window_hwnd().ok_or_else(|| "未找到主窗口句柄".to_owned())?;
    apply_dwm_frameless_chrome(hwnd, false);
    let _ = set_hwnd_opacity(hwnd, 100);
    // SAFETY: 仅刷新窗口非客户区框架，不移动或改变窗口尺寸。
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    }
    .map_err(|err| format!("恢复窗口边框失败：{err}"))
}

/// 退出无边框贴图时原位还原进入前记录的精确窗口外框（含坐标与最大化状态），并恢复 DWM 边框与 100% 不透明。
pub fn restore_saved_window_bounds(saved: SavedWin32Bounds) -> Result<(), String> {
    let hwnd = find_main_window_hwnd().ok_or_else(|| "未找到主窗口句柄".to_owned())?;
    apply_dwm_frameless_chrome(hwnd, false);
    let _ = set_hwnd_opacity(hwnd, 100);

    if saved.maximized {
        // 先归位到原显示器再最大化，确保多屏场景下回到原来的屏幕。
        let rect = RECT {
            left: saved.left,
            top: saved.top,
            right: saved.left + saved.width.max(160),
            bottom: saved.top + saved.height.max(96),
        };
        // SAFETY: `rect` 为有效栈上 `RECT` 指针。
        let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `mi` 已初始化且 `cbSize` 匹配。
        if unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
            let cx = mi.rcWork.left + (mi.rcWork.right - mi.rcWork.left - 800).max(0) / 2;
            let cy = mi.rcWork.top + (mi.rcWork.bottom - mi.rcWork.top - 600).max(0) / 2;
            // SAFETY: 将窗口移回目标显示器后再最大化。
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    cx,
                    cy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                )
            };
        }
        // SAFETY: `SW_MAXIMIZE` 恢复进入无边框前的最大化状态。
        let _ = unsafe { ShowWindow(hwnd, SW_MAXIMIZE) };
        return Ok(());
    }

    let rect = RECT {
        left: saved.left,
        top: saved.top,
        right: saved.left + saved.width.max(160),
        bottom: saved.top + saved.height.max(96),
    };
    // SAFETY: `rect` 为有效栈上 `RECT` 指针。
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `mi` 已初始化且 `cbSize` 匹配。
    let (x, y, w, h) = if unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
        let work_w = (mi.rcWork.right - mi.rcWork.left).max(160);
        let work_h = (mi.rcWork.bottom - mi.rcWork.top).max(96);
        let clamped_w = saved.width.clamp(160, work_w);
        let clamped_h = saved.height.clamp(96, work_h);
        let max_x = (mi.rcWork.right - clamped_w).max(mi.rcWork.left);
        let max_y = (mi.rcWork.bottom - clamped_h).max(mi.rcWork.top);
        (
            saved.left.clamp(mi.rcWork.left, max_x),
            saved.top.clamp(mi.rcWork.top, max_y),
            clamped_w,
            clamped_h,
        )
    } else {
        (
            saved.left,
            saved.top,
            saved.width.max(160),
            saved.height.max(96),
        )
    };

    // SAFETY: `hwnd` 为当前进程顶层窗口，目标坐标与尺寸已经过显示器工作区钳制。
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    }
    .map_err(|err| format!("恢复窗口位置失败：{err}"))
}

struct ClientBorderDelta {
    cur_rect: Option<(i32, i32, i32, i32)>,
    border_w: i32,
    border_h: i32,
}

fn compute_client_border_delta(hwnd: HWND) -> ClientBorderDelta {
    let mut wr = RECT::default();
    let mut cr = RECT::default();
    // SAFETY: 传入有效栈上 `RECT` 指针。
    let has_rect = unsafe { GetWindowRect(hwnd, &mut wr).is_ok() };
    // SAFETY: 传入有效栈上 `RECT` 指针。
    let has_client = unsafe { GetClientRect(hwnd, &mut cr).is_ok() };

    let mut border_w = 0i32;
    let mut border_h = 0i32;
    if has_rect && has_client {
        let bw = (wr.right - wr.left) - (cr.right - cr.left);
        let bh = (wr.bottom - wr.top) - (cr.bottom - cr.top);
        if (0..=64).contains(&bw) {
            border_w = bw;
        }
        if (0..=80).contains(&bh) {
            border_h = bh;
        }
    }
    let cur_rect = has_rect.then_some((wr.left, wr.top, wr.right, wr.bottom));
    ClientBorderDelta {
        cur_rect,
        border_w,
        border_h,
    }
}

/// 无边框模式下的高速等比滚轮缩放窗口（不重设 DWM 属性、不发 `SWP_FRAMECHANGED`，以当前中心平滑缩放）。
pub fn resize_frameless_window_fast(
    target_client_w: i32,
    target_client_h: i32,
) -> Result<(), String> {
    let hwnd = find_main_window_hwnd().ok_or_else(|| "未找到主窗口句柄".to_owned())?;
    let target_client_w = target_client_w.max(160);
    let target_client_h = target_client_h.max(96);

    // SAFETY: `MonitorFromWindow` 与 `GetMonitorInfoW` 为只读查询。
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `mi` 已初始化且 `cbSize` 匹配。
    if !unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
        return Err("GetMonitorInfoW 调用失败".to_owned());
    }
    let work_area = (
        mi.rcWork.left,
        mi.rcWork.top,
        mi.rcWork.right,
        mi.rcWork.bottom,
    );
    let delta = compute_client_border_delta(hwnd);
    let (x, y, outer_w, outer_h) = Viewport::frameless_window_bounds(
        delta.cur_rect,
        target_client_w.saturating_add(delta.border_w),
        target_client_h.saturating_add(delta.border_h),
        work_area,
        false,
    );

    // SAFETY: 仅更新中心与尺寸，避免 `SWP_FRAMECHANGED` 触发边框闪烁。
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            outer_w,
            outer_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|err| format!("缩放无边框窗口失败：{err}"))
}

/// 单次同步调整 Windows 窗口尺寸、位置与无边框 DWM 外观（亚毫秒级，零子进程、零 SwapChain 反复重建）。
pub fn restore_and_position_window(
    target_client_w: i32,
    target_client_h: i32,
    force_center: bool,
    frameless_chrome: bool,
) -> Result<(), String> {
    let hwnd = find_main_window_hwnd().ok_or_else(|| "未找到主窗口句柄".to_owned())?;
    let target_client_w = target_client_w.max(160);
    let target_client_h = target_client_h.max(96);

    // SAFETY: 查询并按需还原最大化状态。
    let was_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    if was_zoomed {
        // SAFETY: `SW_RESTORE` 将最大化窗口还原为普通窗口。
        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }

    apply_dwm_frameless_chrome(hwnd, frameless_chrome);
    if !frameless_chrome {
        let _ = set_hwnd_opacity(hwnd, 100);
    }

    // 获取所在显示器工作区矩形。
    // SAFETY: `MonitorFromWindow` 返回最近显示器句柄，`MONITORINFO.cbSize` 已按文档初始化。
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `mi` 内存已初始化且 `cbSize` 匹配。
    if !unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
        return Err("GetMonitorInfoW 调用失败".to_owned());
    }
    let work_area = (
        mi.rcWork.left,
        mi.rcWork.top,
        mi.rcWork.right,
        mi.rcWork.bottom,
    );

    let delta = compute_client_border_delta(hwnd);
    let (x, y, outer_w, outer_h) = Viewport::frameless_window_bounds(
        delta.cur_rect,
        target_client_w.saturating_add(delta.border_w),
        target_client_h.saturating_add(delta.border_h),
        work_area,
        force_center || was_zoomed,
    );

    // SAFETY: `hwnd` 为当前进程顶层窗口，目标坐标与尺寸已经过工作区钳制。
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            outer_w,
            outer_h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    }
    .map_err(|err| format!("SetWindowPos 调用失败：{err}"))
}

/// 空闲期紧缩进程堆空闲段并向系统归还冷工作集页。
///
/// 仅在后台线程静置或切换目录/关闭会话后调用，不阻塞 UI 渲染，也不丢弃任何有效进程状态。
pub fn trim_process_memory() {
    let mut heaps = [HANDLE::default(); 64];
    // SAFETY: `heaps` 为有效栈上缓冲区，`GetProcessHeaps` 仅写入不超过切片长度的当前进程堆句柄。
    let count = unsafe { GetProcessHeaps(&mut heaps) } as usize;
    for &heap in heaps.iter().take(count.min(heaps.len())) {
        if !heap.is_invalid() {
            // SAFETY: `heap` 为 `GetProcessHeaps` 返回的当前进程有效堆句柄，`HeapCompact` 仅合并并回收空闲页。
            let _ = unsafe { HeapCompact(heap, HEAP_FLAGS(0)) };
        }
    }
    // SAFETY: 对当前进程句柄传入 `(usize::MAX, usize::MAX)` 为 Win32 官方文档定义的空闲工作集修剪调用。
    let _ = unsafe {
        let proc = GetCurrentProcess();
        SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX)
    };
}
