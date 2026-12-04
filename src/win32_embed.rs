use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsWindow, PostMessageW, SetParent, SetWindowLongPtrW,
    SetWindowPos, ShowWindowAsync, GWL_EXSTYLE, GWL_STYLE, HWND_TOP, SIZE_RESTORED,
    SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_SHOW, WM_SIZE, WS_BORDER, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW,
    WS_EX_DLGMODALFRAME, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME,
};

struct SearchCtx {
    needle: String,
    exact: bool,
    found: HWND,
}

unsafe extern "system" fn enum_find_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut SearchCtx);
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return 1;
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if copied <= 0 {
        return 1;
    }
    let title = OsString::from_wide(&buf[..copied as usize])
        .to_string_lossy()
        .to_string();

    if (ctx.exact && title == ctx.needle) || (!ctx.exact && title.contains(&ctx.needle)) {
        ctx.found = hwnd;
        return 0;
    }
    1
}

pub fn find_window_by_title_contains(needle: &str) -> Option<HWND> {
    find_window(needle, false)
}

pub fn find_window_by_title(title: &str) -> Option<HWND> {
    find_window(title, true)
}

fn find_window(needle: &str, exact: bool) -> Option<HWND> {
    let mut ctx = SearchCtx {
        needle: needle.to_string(),
        exact,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(enum_find_cb), &mut ctx as *mut SearchCtx as LPARAM);
    }
    if ctx.found.is_null() {
        None
    } else {
        Some(ctx.found)
    }
}

struct HideCtx {
    target_pid: u32,
    keep_hwnd: HWND,
    hide_main_too: bool,
}

unsafe extern "system" fn enum_hide_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &*(lparam as *const HideCtx);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid != 0 && pid == ctx.target_pid {
        if hwnd == ctx.keep_hwnd {
            if ctx.hide_main_too {
                // Only hide main window without moving it to -32000 (preserves Qt internal layout)
                ShowWindowAsync(hwnd, SW_HIDE);
            }
        } else {
            // Hide sibling floating white Qt toolbar permanently
            ShowWindowAsync(hwnd, SW_HIDE);
            SetWindowPos(
                hwnd,
                HWND_TOP,
                -32000,
                -32000,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }
    1
}

pub fn hide_emulator_windows(emu_hwnd: HWND, hide_main_too: bool) {
    if !is_valid_hwnd(emu_hwnd) {
        return;
    }
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(emu_hwnd, &mut pid);
        if pid == 0 {
            return;
        }
        let ctx = HideCtx {
            target_pid: pid,
            keep_hwnd: emu_hwnd,
            hide_main_too,
        };
        EnumWindows(Some(enum_hide_cb), &ctx as *const HideCtx as LPARAM);
    }
}

pub fn hide_qt_toolbar_by_title() {
    unsafe extern "system" fn cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let len = GetWindowTextLengthW(hwnd);
        if len > 0 && len < 32 {
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied > 0 {
                let title = OsString::from_wide(&buf[..copied as usize])
                    .to_string_lossy()
                    .to_string();
                if title == "Emulator" {
                    ShowWindowAsync(hwnd, SW_HIDE);
                    SetWindowPos(
                        hwnd,
                        HWND_TOP,
                        -32000,
                        -32000,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                    );
                }
            }
        }
        1
    }
    unsafe {
        EnumWindows(Some(cb), 0);
    }
}

pub fn is_valid_hwnd(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe { IsWindow(hwnd) != 0 }
}

pub fn embed_window(child: HWND, parent: HWND) {
    unsafe {
        // Keep our own (GL) repaints from drawing over the emulator's surface.
        let pstyle = GetWindowLongPtrW(parent, GWL_STYLE);
        SetWindowLongPtrW(parent, GWL_STYLE, pstyle | WS_CLIPCHILDREN as isize);

        ShowWindowAsync(child, SW_HIDE);

        let style = GetWindowLongPtrW(child, GWL_STYLE);
        let remove_mask = (WS_CAPTION
            | WS_THICKFRAME
            | WS_BORDER
            | WS_POPUP
            | WS_SYSMENU
            | WS_MINIMIZEBOX
            | WS_MAXIMIZEBOX) as isize;
        SetWindowLongPtrW(child, GWL_STYLE, (style & !remove_mask) | (WS_CHILD as isize));

        let ex_style = GetWindowLongPtrW(child, GWL_EXSTYLE);
        let ex_remove = (WS_EX_APPWINDOW | WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE) as isize;
        SetWindowLongPtrW(child, GWL_EXSTYLE, ex_style & !ex_remove);

        SetParent(child, parent);
        SetWindowPos(
            child,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_FRAMECHANGED
                | SWP_NOACTIVATE
                | SWP_ASYNCWINDOWPOS,
        );
    }
    hide_emulator_windows(child, false);
}

pub fn detach_window(child: HWND) {
    if !is_valid_hwnd(child) {
        return;
    }
    unsafe {
        ShowWindowAsync(child, SW_HIDE);
        SetParent(child, std::ptr::null_mut());
    }
}

struct ChildSize {
    w: i32,
    h: i32,
}

unsafe extern "system" fn resize_inner_qt_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let sz = &*(lparam as *const ChildSize);
    SetWindowPos(
        hwnd,
        HWND_TOP,
        0,
        0,
        sz.w,
        sz.h,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
    );
    1
}

pub fn is_child_aligned(child: HWND, parent: HWND, x: i32, y: i32, w: i32, h: i32) -> bool {
    if !is_valid_hwnd(child) || !is_valid_hwnd(parent) {
        return true;
    }
    unsafe {
        let mut origin = POINT { x: 0, y: 0 };
        if ClientToScreen(parent, &mut origin) == 0 {
            return true;
        }
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(child, &mut r) == 0 {
            return true;
        }
        let cur_x = r.left - origin.x;
        let cur_y = r.top - origin.y;
        let cur_w = r.right - r.left;
        let cur_h = r.bottom - r.top;
        (cur_x - x).abs() <= 2
            && (cur_y - y).abs() <= 2
            && (cur_w - w).abs() <= 2
            && (cur_h - h).abs() <= 2
    }
}

pub fn position_embedded(child: HWND, x: i32, y: i32, w: i32, h: i32, visible: bool) {
    if !is_valid_hwnd(child) {
        return;
    }
    unsafe {
        if visible && w > 10 && h > 10 {
            SetWindowPos(
                child,
                HWND_TOP,
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS,
            );
            // Force Qt's inner OpenGL sub-windows to fill (0, 0, w, h) with zero bottom-right offset
            let sz = ChildSize { w, h };
            EnumChildWindows(child, Some(resize_inner_qt_cb), &sz as *const ChildSize as LPARAM);
            let lparam = ((h as isize & 0xFFFF) << 16) | (w as isize & 0xFFFF);
            PostMessageW(child, WM_SIZE, SIZE_RESTORED as usize, lparam);
            ShowWindowAsync(child, SW_SHOW);
        } else {
            ShowWindowAsync(child, SW_HIDE);
        }
    }
    hide_emulator_windows(child, false);
}

pub fn is_foreground(hwnd: HWND) -> bool {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == hwnd }
}

/// Edge-detects a key via GetAsyncKeyState, so hotkeys work even when the
/// embedded emulator (another process) owns keyboard focus.
pub struct KeyEdge {
    vk: i32,
    down: bool,
}

impl KeyEdge {
    pub const fn new(vk: i32) -> Self {
        Self { vk, down: false }
    }

    pub fn poll(&mut self, active: bool) -> bool {
        let s = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(self.vk) };
        let now = s < 0;
        // Fresh press, or a tap that started and ended between two polls.
        let pressed = active && ((now && !self.down) || (!now && !self.down && (s & 1) != 0));
        self.down = now;
        pressed
    }
}

pub fn focus_window(hwnd: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

pub fn is_minimized(hwnd: HWND) -> bool {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(hwnd) != 0 }
}

/// Refresh rate of the primary monitor in Hz (60 if unknown).
pub fn host_refresh_rate() -> u32 {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    unsafe {
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0 && mode.dmDisplayFrequency > 1 {
            mode.dmDisplayFrequency
        } else {
            60
        }
    }
}
