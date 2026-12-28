//! The icon of the program itself, which is in its file as number 1, in many sizes.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

use super::icons::{self, Picture};

pub fn load(pixels: i32) -> Option<HICON> {
    let handle = unsafe {
        let program = GetModuleHandleW(None).ok()?.into();
        let one = PCWSTR(std::ptr::without_provenance(1));
        LoadImageW(
            Some(program),
            one,
            IMAGE_ICON,
            pixels,
            pixels,
            LR_DEFAULTCOLOR,
        )
        .ok()?
    };
    Some(HICON(handle.0))
}

/// For drawing it.
pub fn picture(pixels: u32) -> Option<Picture> {
    icons::from_icon(load(pixels as i32)?)
}

/// Windows asks a window for its icon, for the taskbar and Alt+Tab, and says for which scaling. It stays ours.
pub fn asked(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    /// As numbers, since handles may not go from one thread to another.
    static KNOWN: LazyLock<Mutex<HashMap<i32, usize>>> = LazyLock::new(Default::default);
    let own = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let dpi = if (96..=960).contains(&lp.0) {
        lp.0 as u32
    } else {
        own
    };
    let side = if wp.0 == ICON_BIG as usize {
        SM_CXICON
    } else {
        SM_CXSMICON
    };
    let pixels = unsafe { GetSystemMetricsForDpi(side, dpi) };
    let mut known = KNOWN.lock().unwrap();
    let icon = known
        .entry(pixels)
        .or_insert_with(|| load(pixels).map_or(0, |icon| icon.0 as usize));
    LRESULT(*icon as isize)
}
