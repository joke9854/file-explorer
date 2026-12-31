//! What Windows is set to: dark or light, the accent colour, contrast themes and animations. All of this is only
//! read from the settings that Windows has at hand already, so it may be asked on the window's thread.

use std::mem::size_of;

use windows::Win32::Foundation::{FARPROC, HWND};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW,
    COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCSTR, PCWSTR, w};

use file_explorer::choices::Speaks;
use file_explorer::theme::{Contrast, Look};
use file_explorer::words::Language;

/// For tests: what Windows would say its language is, "it" or "en".
const LANGUAGE: &str = "FILE_EXPLORER_TEST_LANGUAGE";
/// Tests can choose with this: "dark", "light" or "contrast".
const CHOICE: &str = "FILE_EXPLORER_LOOK";

fn setting<const N: usize>(key: PCWSTR, name: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<[u8; N]> {
    setting_in(HKEY_CURRENT_USER, key, name, kind)
}

/// A number in the registry.
pub fn number(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<u32> {
    setting_in(root, key, name, RRF_RT_REG_DWORD).map(u32::from_le_bytes)
}

/// The number of this version of Windows, such as 26100, or 0 if it does not say.
pub fn windows_build() -> u32 {
    let key = w!("Software\\Microsoft\\Windows NT\\CurrentVersion");
    // Five digits and the end.
    let text: Option<[u8; 12]> =
        setting_in(HKEY_LOCAL_MACHINE, key, w!("CurrentBuild"), RRF_RT_REG_SZ);
    let digits = text.unwrap_or_default().into_iter().step_by(2);
    let digits = digits.filter(u8::is_ascii_digit);
    digits.fold(0, |n, d| n * 10 + u32::from(d - b'0'))
}

fn setting_in<const N: usize>(
    root: HKEY,
    key: PCWSTR,
    name: PCWSTR,
    kind: REG_ROUTINE_FLAGS,
) -> Option<[u8; N]> {
    let mut out = [0u8; N];
    let mut size = N as u32;
    let asked = unsafe {
        RegGetValueW(
            root,
            key,
            name,
            kind,
            None,
            Some(out.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (asked.is_ok() && size as usize == N).then_some(out)
}

fn system_colour(which: SYS_COLOR_INDEX) -> u32 {
    let c = unsafe { GetSysColor(which) };
    (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF)
}

fn contrast() -> Option<Contrast> {
    let mut asked = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let known = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            asked.cbSize,
            Some((&raw mut asked).cast()),
            Default::default(),
        )
    };
    let on = known.is_ok() && asked.dwFlags.contains(HCF_HIGHCONTRASTON);
    on.then(|| Contrast {
        ground: system_colour(COLOR_WINDOW),
        text: system_colour(COLOR_WINDOWTEXT),
        selected: system_colour(COLOR_HIGHLIGHT),
        on_selected: system_colour(COLOR_HIGHLIGHTTEXT),
        off: system_colour(COLOR_GRAYTEXT),
        link: system_colour(COLOR_HOTLIGHT),
    })
}

/// The accent in the shades that Windows itself uses on dark and on light ground.
fn accent() -> Option<(u32, u32)> {
    let shades: [u8; 32] = setting(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
        w!("AccentPalette"),
        RRF_RT_REG_BINARY,
    )?;
    let shade = |n: usize| {
        let [r, g, b, _] = *shades.as_chunks::<4>().0.get(n)?;
        Some((r as u32) << 16 | (g as u32) << 8 | b as u32)
    };
    // From the lightest to the darkest, with the chosen colour itself in the middle.
    Some((shade(1)?, shade(4)?))
}

/// The language of all texts, from what was chosen here and what Windows is shown in.
pub fn language(chosen: Speaks) -> Language {
    const ITALIAN: u16 = 0x10;
    match (chosen, std::env::var(LANGUAGE).as_deref()) {
        (Speaks::Only(language), _) => language,
        (Speaks::Windows, Ok("it")) => Language::Italian,
        (Speaks::Windows, Ok("en")) => Language::English,
        // The lower ten bits are the language, and those above it the country.
        (Speaks::Windows, _) => match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
            ITALIAN => Language::Italian,
            _ => Language::English,
        },
    }
}

/// Whether Windows is set to light programs.
fn windows_light() -> bool {
    let light: Option<[u8; 4]> = setting(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
        RRF_RT_REG_DWORD,
    );
    light.is_none_or(|v| u32::from_le_bytes(v) != 0)
}

pub fn read() -> Look {
    let mut moves = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut moves).cast()),
            Default::default(),
        )
    };
    let mut look = Look {
        light: windows_light(),
        accent: accent(),
        contrast: contrast(),
        frosted: false,
        still: !moves.as_bool(),
    };
    match std::env::var(CHOICE).as_deref() {
        Ok("dark") => (look.light, look.contrast) = (false, None),
        Ok("light") => (look.light, look.contrast) = (true, None),
        Ok("contrast") => {
            look.contrast = Some(Contrast {
                ground: 0x000000,
                text: 0xFFFFFF,
                selected: 0x1AEBFF,
                on_selected: 0x000000,
                off: 0x3FF23F,
                link: 0xFFFF00,
            })
        }
        _ => {}
    }
    look
}

/// Makes the windows that Windows itself shows for this process light or dark, such as its menus and questions, or leaves them as
/// Windows has them. There is no official way, so this asks for what it needs by its number, and changes nothing if that is missing.
/// Has to come before the first window, and again when the colours of Windows change.
pub fn set_windows(light: Option<bool>) {
    const AS_WINDOWS: i32 = 0;
    const ALLOW: i32 = 1;
    const DARK: i32 = 2;
    const LIGHT: i32 = 3;
    let how = match light {
        None => AS_WINDOWS,
        // What Windows Explorer asks for, and with that whatever Windows has for it only then.
        Some(false) if !windows_light() => ALLOW,
        Some(false) => DARK,
        Some(true) => LIGHT,
    };
    unsafe {
        if let (Some(prefer), Some(renew)) = (numbered(135), numbered(136)) {
            let prefer: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(prefer);
            let renew: unsafe extern "system" fn() = std::mem::transmute(renew);
            prefer(how);
            renew();
        }
    }
}

/// A function of Windows that has a number instead of a name.
unsafe fn numbered(n: usize) -> FARPROC {
    unsafe {
        let library = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32);
        GetProcAddress(library.ok()?, PCSTR(n as *const u8))
    }
}

/// Windows 11 rounds the corners of a window without its own frame only when it is asked to.
pub fn round_corners(hwnd: HWND) {
    let round = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const round).cast(),
            size_of_val(&round) as u32,
        );
    }
}

/// Tells Windows whether its own parts of the window, such as the edge and its menus, are dark.
pub fn set_frame(hwnd: HWND, light: bool) {
    let dark = BOOL::from(!light);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of::<BOOL>() as u32,
        );
        // What Windows opens for this window may look here whether it can be dark.
        if let Some(allow) = numbered(133) {
            let allow: unsafe extern "system" fn(HWND, u8) -> u8 = std::mem::transmute(allow);
            allow(hwnd, u8::from(!light));
        }
    }
}
