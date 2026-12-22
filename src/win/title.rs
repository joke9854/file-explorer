//! The window's edges. The title bar is ours, so that tabs fit in it; the rest is Windows' own.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE,
    APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use file_explorer::session::Window;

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
        let nearest = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let Some(monitor) = about(nearest) else {
            return;
        };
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

fn about(monitor: HMONITOR) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let known = unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool();
    known.then_some(info)
}

/// Where the window is, to open it there the next time.
pub fn place(hwnd: HWND) -> Option<Window> {
    unsafe {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(hwnd, &mut placement).ok()?;
        let maximized = IsZoomed(hwnd).as_bool()
            || IsIconic(hwnd).as_bool() && placement.flags.contains(WPF_RESTORETOMAXIMIZED);
        let mut r = placement.rcNormalPosition;
        if maximized || IsIconic(hwnd).as_bool() {
            // This one is counted from the corner of the room beside the taskbar.
            let nearest = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
            if let Some(m) = about(nearest) {
                let (dx, dy) = (
                    m.rcWork.left - m.rcMonitor.left,
                    m.rcWork.top - m.rcMonitor.top,
                );
                (r.left, r.right) = (r.left + dx, r.right + dx);
                (r.top, r.bottom) = (r.top + dy, r.bottom + dy);
            }
        } else {
            // Also right when the window was snapped to a side.
            GetWindowRect(hwnd, &mut r).ok()?;
        }
        Some(Window {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
            dpi: GetDpiForWindow(hwnd) as i32,
            maximized,
        })
    }
}

/// The remembered place, or the nearest one if that screen is no longer there.
pub fn on_screen(window: Window) -> Window {
    let r = RECT {
        left: window.x,
        top: window.y,
        right: window.x + window.w,
        bottom: window.y + window.h,
    };
    match about(unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) }) {
        Some(m) => window.on_screen((m.rcWork.left, m.rcWork.top, m.rcWork.right, m.rcWork.bottom)),
        None => window,
    }
}

/// Shows the menu with move, size, close and the like.
pub fn menu(hwnd: HWND, at: POINT) {
    unsafe {
        let menu = GetSystemMenu(hwnd, false);
        let maximized = IsZoomed(hwnd).as_bool();
        for (command, possible) in [
            (SC_RESTORE, maximized),
            (SC_MOVE, !maximized),
            (SC_SIZE, !maximized),
            (SC_MAXIMIZE, !maximized),
        ] {
            let state = if possible { MF_ENABLED } else { MF_GRAYED };
            let _ = EnableMenuItem(menu, command, MF_BYCOMMAND | state);
        }
        let _ = SetMenuDefaultItem(menu, SC_CLOSE, 0);
        let how = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, how, at.x, at.y, None, hwnd, None);
        if chosen.0 != 0 {
            let chosen = WPARAM(chosen.0 as usize);
            let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, chosen, LPARAM(0));
        }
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
