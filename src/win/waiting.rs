//! Waiting beside the clock while no window is open: a small process of its own with an icon there, which opens
//! windows and does nothing else. Every window is a process by itself, so nothing of a window stays in memory.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use super::keys::Catching;
use super::{emblem, in_place, look, store};
use file_explorer::in_place::TO_WAIT;
use file_explorer::session::Session;
use file_explorer::words::{self, settings};

const CLASS: PCWSTR = w!("CometWaiting");
/// From the icon.
const ICON: u32 = WM_APP + 1;
/// The icon was chosen with the keys. It is missing in the `windows` crate.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// The switch for catching Win+E may have been used.
const FOLLOW: u32 = WM_APP + 2;
/// Whether Win+E is being caught: `YES` or `NO`. An older version answers with 0.
const CATCHES: u32 = WM_APP + 3;
const CAUGHT: u32 = WM_APP + 4;
const YES: isize = 1;
const NO: isize = 2;
const OPEN: usize = 1;
const QUIT: usize = 2;

thread_local! {
    /// The settings file, if it is not the usual one, and what Windows says when the taskbar was started again.
    static ABOUT: RefCell<(Option<PathBuf>, u32)> = const { RefCell::new((None, 0)) };
    static CATCHING: RefCell<Option<Catching>> = const { RefCell::new(None) };
}

fn there() -> Option<HWND> {
    unsafe { FindWindowW(CLASS, PCWSTR::null()) }.ok()
}

/// Starts it, if it does not run already.
pub fn start(settings: Option<&Path>) {
    if there().is_none()
        && let Ok(program) = std::env::current_exe()
    {
        let mut start = Command::new(program);
        start.arg(TO_WAIT);
        if let Some(settings) = settings {
            start.arg("--settings").arg(settings);
        }
        let _ = start.spawn();
    }
}

/// Which process waits.
pub fn process() -> Option<u32> {
    let window = there()?;
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    (process != 0).then_some(process)
}

fn ask(window: HWND, what: u32) -> Option<isize> {
    let mut answer = 0;
    let (how, most) = (SMTO_ABORTIFHUNG | SMTO_BLOCK, 3000);
    let none = (WPARAM(0), LPARAM(0));
    let sent =
        unsafe { SendMessageTimeoutW(window, what, none.0, none.1, how, most, Some(&mut answer)) };
    (sent.0 != 0).then_some(answer as isize)
}

/// Tells it to look at the switch for Win+E again, also if it was started only now. Not for the window's thread.
pub fn follow() {
    for _ in 0..40 {
        if let Some(window) = there() {
            ask(window, FOLLOW);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether it catches Win+E, after looking at the switch again. `None` if it does not wait. Not for the window's thread.
pub fn catches() -> Option<bool> {
    there().map(|window| ask(window, CATCHES) == Some(YES))
}

/// Begins or stops catching Win+E, as the switch is.
fn catch(window: HWND) {
    let shall = in_place::shall_catch();
    CATCHING.with(|c| {
        let mut now = c.borrow_mut();
        if !shall {
            *now = None;
        } else if now.is_none() {
            *now = Catching::start(window, CAUGHT);
        }
    });
}

/// Whether it works. If Windows has stopped it, it is begun once more.
fn works(window: HWND) -> bool {
    let good = || CATCHING.with(|c| c.borrow().as_ref().is_some_and(Catching::works));
    good() || {
        CATCHING.with(|c| *c.borrow_mut() = None);
        catch(window);
        good()
    }
}

/// Ends it. It has nothing that could get lost.
pub fn stop() {
    if let Some(window) = there() {
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

pub fn run(settings: Option<PathBuf>) {
    super::follow_scaling();
    unsafe {
        // Two can be started at the same moment, and only one stays.
        let Ok(_only) = CreateMutexW(None, true, w!("Local\\CometWaiting")) else {
            return;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let again = RegisterWindowMessageW(w!("TaskbarCreated"));
        ABOUT.with(|a| *a.borrow_mut() = (settings, again));
        // Never shown. A window only for messages would not be told of a new taskbar.
        let made = CreateWindowExW(
            Default::default(),
            CLASS,
            PCWSTR::null(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        );
        let Ok(window) = made else { return };
        show(window);
        catch(window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn icon(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        ..Default::default()
    }
}

/// Puts the icon beside the clock. Early after logging in the taskbar may not be there; it tells when it is.
fn show(window: HWND) {
    unsafe {
        let pixels = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        let mut data = icon(window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = ICON;
        data.hIcon = emblem::load(pixels).unwrap_or_default();
        for (to, unit) in data.szTip.iter_mut().zip(words::NAME.encode_utf16()) {
            *to = unit;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        if !data.hIcon.is_invalid() {
            let _ = DestroyIcon(data.hIcon);
        }
    }
}

fn open_window() {
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut start = Command::new(program);
    ABOUT.with(|a| {
        if let Some(settings) = &a.borrow().0 {
            start.arg("--settings").arg(settings);
        }
    });
    if let Ok(child) = start.spawn() {
        // The click was for us, and only we can let the new window come to the front.
        let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    }
}

/// The language may have been changed in a window since the last time.
fn speak() {
    let own = ABOUT.with(|a| a.borrow().0.clone());
    let text = own.or_else(store::usual_path).and_then(|p| store::read(&p));
    let session = text.as_deref().map(Session::read).unwrap_or_default();
    words::speak(look::language(session.choices.speaks));
    let look = look::read().with(session.choices.theme, session.choices.accent);
    look::set_windows(look.for_windows());
}

fn menu(window: HWND, x: i32, y: i32) {
    speak();
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (id, text) in [
            (OPEN, settings::WAITING_OPEN),
            (QUIT, settings::WAITING_QUIT),
        ] {
            let _ = AppendMenuW(menu, MF_STRING, id, &HSTRING::from(text.now()));
        }
        let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
        // Otherwise the menu stays open after a click elsewhere.
        let _ = SetForegroundWindow(window);
        let how = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, how, x, y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match chosen.0 as usize {
            OPEN => open_window(),
            QUIT => {
                let _ = DestroyWindow(window);
            }
            _ => {}
        }
    }
}

extern "system" fn proc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            ICON => match lp.0 as u32 & 0xFFFF {
                NIN_SELECT | NIN_KEYSELECT => open_window(),
                WM_CONTEXTMENU => {
                    let (x, y) = (wp.0 as i16, (wp.0 >> 16) as i16);
                    menu(window, x.into(), y.into());
                }
                _ => {}
            },
            FOLLOW => catch(window),
            CATCHES => {
                catch(window);
                return LRESULT(if works(window) { YES } else { NO });
            }
            CAUGHT => open_window(),
            WM_DESTROY => {
                CATCHING.with(|c| *c.borrow_mut() = None);
                let _ = Shell_NotifyIconW(NIM_DELETE, &icon(window));
                PostQuitMessage(0);
            }
            _ if msg == ABOUT.with(|a| a.borrow().1) && msg != 0 => show(window),
            _ => return DefWindowProcW(window, msg, wp, lp),
        }
        LRESULT(0)
    }
}
