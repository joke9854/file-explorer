//! The window's edges. The title bar is ours, so that tabs fit in it; the rest is Windows' own.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE,
    APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The smallest window, in 1/96 inch.
const SMALLEST: (i32, i32) = (400, 260);

/// Answers `WM_NCCALCSIZE`: the contents reach up to the top edge of the window.
pub fn client_area(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        // Either way this message comes, it starts with the rectangle.
        let area = lp.0 as *mut RECT;
        let top = (*area).top;
        let result = DefWindowProcW(hwnd, WM_NCCALCSIZE, wp, lp);
        if result.0 != 0 {
            return result;
        }
        (*area).top = top;
        if IsZoomed(hwnd).as_bool() {
            // A maximised window is larger than the screen by the width of its edges.
            let dpi = GetDpiForWindow(hwnd);
            (*area).top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            leave_taskbar(hwnd, &mut *area);
        }
        LRESULT(0)
    }
}

/// A taskbar that hides itself only comes back when the mouse can reach the edge of the screen.
unsafe fn leave_taskbar(hwnd: HWND, area: &mut RECT) {
    const LEFT_OVER: i32 = 2;
    unsafe {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_GETSTATE, &mut data) as u32 & ABS_AUTOHIDE == 0 {
            return;
        }
        let Some(monitor) = monitor(hwnd) else { return };
        data.rc = monitor.rcMonitor;
        for edge in [ABE_LEFT, ABE_TOP, ABE_RIGHT, ABE_BOTTOM] {
            data.uEdge = edge;
            if SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) == 0 {
                continue;
            }
            match edge {
                ABE_LEFT => area.left += LEFT_OVER,
                ABE_TOP => area.top += LEFT_OVER,
                ABE_RIGHT => area.right -= LEFT_OVER,
                _ => area.bottom -= LEFT_OVER,
            }
        }
    }
}

pub fn monitor(hwnd: HWND) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
            .as_bool()
            .then_some(info)
    }
}

/// Answers `WM_GETMINMAXINFO`.
pub fn smallest(hwnd: HWND, lp: LPARAM) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let info = &mut *(lp.0 as *mut MINMAXINFO);
        info.ptMinTrackSize = POINT {
            x: SMALLEST.0 * dpi / 96,
            y: SMALLEST.1 * dpi / 96,
        };
    }
}
