//! The window in which Windows shows how far it is with copying, and asks what to do.
//!
//! It stays open for a moment after everything is over, and a key pressed in it then, such as Esc for a
//! second time, crashes the whole program: Windows still uses a part of the window that it has just
//! thrown away. So the window is hidden as soon as nothing is being done any more.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindowAsync,
};
use windows::core::w;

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
        let kind = w!("OperationStatusWindow");
        let Ok(window) = (unsafe { FindWindowExW(None, last, kind, None) }) else {
            break;
        };
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if process == unsafe { GetCurrentProcessId() } {
            found.push(window);
        }
        last = Some(window);
    }
    found
}
