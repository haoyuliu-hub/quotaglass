use crate::window::geometry::PhysicalRect;

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND,
};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW,
    SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

#[cfg(windows)]
pub fn apply_tool_window_style(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex = ex | (WS_EX_TOOLWINDOW.0 as isize);
        if new_ex != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        // Disable OS-level DWM rounding/border so transparent frameless glass renders with zero outer frame.
        let pref: u32 = DWMWCP_DONOTROUND.0 as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let no_border: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_tool_window_style(_hwnd_raw: isize) {}

#[cfg(windows)]
pub fn set_click_through(hwnd_raw: isize, enabled: bool) {
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex = if enabled {
            ex | (WS_EX_LAYERED.0 as isize) | (WS_EX_TRANSPARENT.0 as isize)
        } else {
            ex & !(WS_EX_TRANSPARENT.0 as isize)
        };
        if new_ex != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn set_click_through(_hwnd_raw: isize, _enabled: bool) {}

/// Atomically updates both window position and size in a single Win32 `SetWindowPos` call
/// so expand/collapse/edge-snap transitions never flash at an intermediate size or position.
#[cfg(windows)]
pub fn set_window_bounds(hwnd_raw: isize, x: i32, y: i32, width: i32, height: i32) {
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND(std::ptr::null_mut()),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(not(windows))]
pub fn set_window_bounds(_hwnd_raw: isize, _x: i32, _y: i32, _width: i32, _height: i32) {}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
}

/// Returns true while the primary (left) mouse button is physically held down.
#[cfg(windows)]
pub fn is_left_mouse_button_down() -> bool {
    const VK_LBUTTON: i32 = 0x01;
    unsafe { ((GetAsyncKeyState(VK_LBUTTON) as u16) & 0x8000) != 0 }
}

#[cfg(not(windows))]
pub fn is_left_mouse_button_down() -> bool {
    false
}

#[cfg(windows)]
pub fn monitor_work_area_for_hwnd(hwnd_raw: isize) -> Option<PhysicalRect> {
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcWork;
            return Some(PhysicalRect {
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            });
        }
    }
    None
}

#[cfg(not(windows))]
pub fn monitor_work_area_for_hwnd(_hwnd_raw: isize) -> Option<PhysicalRect> {
    None
}

#[cfg(windows)]
pub fn is_fullscreen_app_active(own_hwnd_raw: isize) -> bool {
    let own_hwnd = HWND(own_hwnd_raw as *mut _);
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return true;
            }
            if state == QUNS_BUSY {
                // Verify foreground window actually covers the monitor rather than transient busy state.
                return foreground_covers_monitor(own_hwnd);
            }
        }
        foreground_covers_monitor(own_hwnd)
    }
}

#[cfg(windows)]
unsafe fn foreground_covers_monitor(own_hwnd: HWND) -> bool {
    let fg = GetForegroundWindow();
    if fg.0.is_null() || fg == own_hwnd {
        return false;
    }
    let mut class_buf = [0u16; 64];
    let len = GetClassNameW(fg, &mut class_buf);
    if len > 0 {
        let cls = String::from_utf16_lossy(&class_buf[..len as usize]);
        if matches!(
            cls.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
    }
    let mut rect = RECT::default();
    if GetWindowRect(fg, &mut rect).is_err() {
        return false;
    }
    let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(hmon, &mut info).as_bool() {
        return false;
    }
    let m = info.rcMonitor;
    rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom
}

#[cfg(not(windows))]
pub fn is_fullscreen_app_active(_own_hwnd_raw: isize) -> bool {
    false
}
