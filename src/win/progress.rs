//! The window in which Windows shows how far it is with copying, and asks what to do.
//!
//! It stays open for a moment after everything is over, and a key pressed in it then, such as Esc for a
//! second time, crashes the whole program: Windows still uses a part of the window that it has just
//! thrown away. So the window is hidden as soon as nothing is being done any more.
//!
//! Windows also brings this window to the front as soon as it begins, long before it can be seen. The
//! keys pressed then would go nowhere, so our window takes the front back until there is something to see.
//!
//! When it does come into view, the "Pause" button in it is ready to be pressed with Space. Someone who is typing then does
//! not mean that, so the rest of what was begun in our window is thrown away.

use file_explorer::typing;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EVENT_OBJECT_SHOW, FindWindowExW, GetClassNameW, GetForegroundWindow,
    GetWindowThreadProcessId, HHOOK, IsWindow, IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE,
    SetForegroundWindow, SetWindowsHookExW, ShowWindowAsync, UnhookWindowsHookEx, WH_KEYBOARD,
    WH_MOUSE, WINEVENT_OUTOFCONTEXT, WM_LBUTTONDOWN, WM_NCLBUTTONDOWN,
};
use windows::core::{PCWSTR, w};

const KIND: PCWSTR = w!("OperationStatusWindow");

/// A hidden window is usually gone long before this.
const GONE: Duration = Duration::from_secs(3);

struct State {
    /// So many operations are going on.
    going_on: usize,
    /// Handles of windows, as numbers because threads share them.
    hidden: Vec<usize>,
}

static STATE: Mutex<State> = Mutex::new(State {
    going_on: 0,
    hidden: Vec::new(),
});

/// Exists while Windows changes files.
pub struct Progress(());

impl Progress {
    pub fn start() -> Progress {
        let mut state = STATE.lock().unwrap();
        // Windows may use the same window again, and a question in a hidden one could not be answered.
        let end = Instant::now() + GONE;
        for window in std::mem::take(&mut state.hidden) {
            let window = HWND(window as *mut _);
            while unsafe { IsWindow(Some(window)) }.as_bool() {
                if Instant::now() > end {
                    show(window, true);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        state.going_on += 1;
        Progress(())
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        let mut state = STATE.lock().unwrap();
        state.going_on -= 1;
        // Another operation may show itself in the same window.
        if state.going_on == 0 {
            unhook();
            let front = unsafe { GetForegroundWindow() };
            for window in windows() {
                // Otherwise Windows chooses which window comes next, and that need not be ours.
                let ours = HWND(MAIN.load(Relaxed) as *mut _);
                if window == front && !ours.is_invalid() {
                    let _ = unsafe { SetForegroundWindow(ours) };
                }
                show(window, false);
                state.hidden.push(window.0 as usize);
            }
        }
    }
}

/// Our window is no longer in front. If that is for a window that cannot be seen, it gets the front back.
/// Must not be called while the app is in use, since Windows sends messages meanwhile.
pub fn keep_keys(ours: HWND) {
    let front = unsafe { GetForegroundWindow() };
    if !shows_progress(front) {
        return;
    }
    guard(front);
    if unsafe { IsWindowVisible(front) }.as_bool() {
        return;
    }
    let _ = unsafe { SetForegroundWindow(ours) };
    // It came into view in this very moment, perhaps with a question.
    if unsafe { IsWindowVisible(front) }.as_bool() {
        let _ = unsafe { SetForegroundWindow(front) };
    }
}

/// From now on, a window of Windows that comes into view gets the front from ours. It asks for that a moment before it
/// can be seen, so `keep_keys` may just have taken it away, and a question would not get the keys.
pub fn let_questions_come(ours: HWND) {
    MAIN.store(ours.0 as usize, Relaxed);
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let what = EVENT_OBJECT_SHOW;
        let process = unsafe { GetCurrentProcessId() };
        unsafe {
            SetWinEventHook(
                what,
                what,
                None,
                Some(shown),
                process,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
    });
}

unsafe extern "system" fn shown(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // 0 is the window itself and not something in it.
    if object != 0 || !shows_progress(window) || !unsafe { IsWindowVisible(window) }.as_bool() {
        return;
    }
    guard(window);
    let front = unsafe { GetForegroundWindow() };
    if front != window && is_ours(front) {
        let _ = unsafe { SetForegroundWindow(window) };
    }
}

/// Our window, as a number.
static MAIN: AtomicUsize = AtomicUsize::new(0);
/// When the last key was pressed that was meant for our window, and when the window of Windows came.
static KEY: AtomicU64 = AtomicU64::new(0);
static CAME: AtomicU64 = AtomicU64::new(0);
/// The threads whose keys are looked at, with the number of what does it.
static HOOKS: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// A key was pressed in our window.
pub fn key_pressed() {
    KEY.store(now(), Relaxed);
}

/// Looks at the keys of this window of Windows before it does.
fn guard(window: HWND) {
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    let mut hooks = HOOKS.lock().unwrap();
    CAME.store(now(), Relaxed);
    if hooks.iter().any(|h| h.0 == thread) {
        return;
    }
    for (kind, look) in [
        (WH_KEYBOARD, key as unsafe extern "system" fn(_, _, _) -> _),
        (WH_MOUSE, mouse),
    ] {
        if let Ok(hook) = unsafe { SetWindowsHookExW(kind, Some(look), None, thread) } {
            hooks.push((thread, hook.0 as usize));
        }
    }
}

fn unhook() {
    for (_, hook) in HOOKS.lock().unwrap().drain(..) {
        let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook as *mut _)) };
    }
}

/// Throws away what belongs to the keys typed in our window. A key after a pause is meant for the window that is there now.
unsafe extern "system" fn key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ago = |then: &AtomicU64| now().saturating_sub(then.load(Relaxed));
    let esc = wp.0 == VK_ESCAPE.0 as usize;
    if code >= 0 && typing::kept_out(ago(&KEY), ago(&CAME), esc) {
        // The highest bit is set when a key is let go. Esc pressed again and again must work soon.
        if lp.0 & (1 << 31) == 0 && !esc {
            key_pressed();
        }
        return LRESULT(1);
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// Whoever clicks in the window has seen it, and all keys are for it from then on.
unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wp.0 as u32, WM_LBUTTONDOWN | WM_NCLBUTTONDOWN) {
        KEY.store(0, Relaxed);
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

fn shows_progress(window: HWND) -> bool {
    let mut kind = [0; 32];
    let len = unsafe { GetClassNameW(window, &mut kind) } as usize;
    is_ours(window) && kind[..len] == *unsafe { KIND.as_wide() }
}

/// Of this program.
fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process == unsafe { GetCurrentProcessId() }
}

/// Does not wait for the thread of the window.
fn show(window: HWND, shown: bool) {
    let how = if shown { SW_SHOWNOACTIVATE } else { SW_HIDE };
    let _ = unsafe { ShowWindowAsync(window, how) };
}

/// Those of this program, and not of others that are copying too.
fn windows() -> Vec<HWND> {
    let mut found = Vec::new();
    let mut last = None;
    // Windows come and go meanwhile, so this must not depend on ever reaching the last one.
    for _ in 0..100 {
        let Ok(window) = (unsafe { FindWindowExW(None, last, KIND, None) }) else {
            break;
        };
        if is_ours(window) {
            found.push(window);
        }
        last = Some(window);
    }
    found
}
