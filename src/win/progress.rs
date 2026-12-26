//! The window in which Windows shows how far it is with copying, and asks what to do.
//!
//! It stays open for a moment after everything is over, and a key pressed in it then, such as Esc for a
//! second time, crashes the whole program: Windows still uses a part of the window that it has just
//! thrown away. So the window is hidden as soon as nothing is being done any more.
//!
//! Windows also brings this window to the front as soon as it begins, long before it can be seen. The
//! keys pressed then would go nowhere, so our window takes the front back until there is something to see.

use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_SHOW, FindWindowExW, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
    IsWindow, IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, SetForegroundWindow, ShowWindowAsync,
    WINEVENT_OUTOFCONTEXT,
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
            for window in windows() {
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
    if !shows_progress(front) || unsafe { IsWindowVisible(front) }.as_bool() {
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
pub fn let_questions_come() {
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
    let front = unsafe { GetForegroundWindow() };
    if front != window && is_ours(front) {
        let _ = unsafe { SetForegroundWindow(window) };
    }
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
