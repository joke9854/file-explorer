//! Catching Win+E, for versions of Windows that open their own Explorer with it whatever the registry says. Only the process
//! that waits beside the clock does this, only while the person has switched it on, and on a thread that does nothing else:
//! every key that is typed anywhere waits for it. What it looks at is in `win_key.rs`; nothing is written down anywhere.
//!
//! Windows shows no keys that are typed into programs with more rights, so there Win+E does what it does without this.
//!
//! In place of the E a key is pressed that no keyboard has. Because of it the Start menu does not open when the Windows key is let
//! go of, and Windows lets us bring a window to the front. That is adapted from Glint (`glint-win/src/hotkey/taken.rs`),
//! Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see `licences/glint.txt`.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use file_explorer::win_key::{Heard, Held, Watch};

/// Keys that Windows has no meaning for. The first one that no other program uses is taken.
const STAND_INS: std::ops::RangeInclusive<u16> = 0x97..=0x9F;
/// Marks the key with which we look whether Windows still shows us the keys.
const LOOK: usize = 0x436F_6D65;

/// How often that key came.
static CAME: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static WATCH: Cell<Watch> = const { Cell::new(Watch::new()) };
    static STAND_IN: Cell<u16> = const { Cell::new(0) };
    /// We pressed the stand-in and did not hear of it yet. If another program presses it, that is nothing to us.
    static PRESSED: Cell<bool> = const { Cell::new(false) };
}

/// Win+E is ours until this is dropped.
pub struct Catching {
    thread: u32,
    ends: Option<JoinHandle<()>>,
}

impl Catching {
    /// Posts a message to a window whenever Win+E is pressed. `None` if Windows does not allow it.
    pub fn start(window: HWND, message: u32) -> Option<Catching> {
        let (say, hear) = mpsc::channel();
        let window = window.0 as usize;
        let ends = std::thread::spawn(move || listen(window, message, &say));
        let thread = hear.recv().ok()?;
        Some(Catching {
            thread,
            ends: Some(ends),
        })
    }

    /// Whether Windows still shows us the keys. It stops that without a word if we ever took too long.
    pub fn works(&self) -> bool {
        let before = CAME.load(Ordering::Relaxed);
        // Only that it is let go of, which means nothing to a program that would get it after all.
        if !send(&[event(*STAND_INS.start(), KEYEVENTF_KEYUP, LOOK)]) {
            // A program with more rights is in front. That says nothing.
            return true;
        }
        (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            CAME.load(Ordering::Relaxed) != before
        })
    }
}

impl Drop for Catching {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(ends) = self.ends.take() {
            let _ = ends.join();
        }
    }
}

fn listen(window: usize, tell: u32, say: &mpsc::Sender<u32>) {
    unsafe {
        let mut message = MSG::default();
        // From now on messages can be posted to this thread.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let taken = |key: u16| {
            // Also without the Windows key, for when Windows does not know that it is down.
            let first = RegisterHotKey(None, 1, MOD_WIN, key.into()).is_ok();
            let both = first && RegisterHotKey(None, 2, HOT_KEY_MODIFIERS(0), key.into()).is_ok();
            if first && !both {
                let _ = UnregisterHotKey(None, 1);
            }
            both
        };
        let Some(key) = STAND_INS.into_iter().find(|&k| taken(k)) else {
            return;
        };
        STAND_IN.set(key);
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(look), Some(module.into()), 0) else {
            return;
        };
        // Whoever types must not notice it, also while the PC is busy.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let _ = say.send(GetCurrentThreadId());
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_HOTKEY && PRESSED.take() {
                let window = HWND(window as *mut _);
                let _ = PostMessageW(Some(window), tell, WPARAM(0), LPARAM(0));
            }
        }
        // The keys that were taken go with the thread.
        let _ = UnhookWindowsHookEx(hook);
    }
}

/// Windows calls this for every key, before any program gets it.
unsafe extern "system" fn look(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && is_ours(unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) }) {
        return LRESULT(1);
    }
    unsafe { CallNextHookEx(None, code, what, about) }
}

/// Whether no other program gets this key.
fn is_ours(key: &KBDLLHOOKSTRUCT) -> bool {
    if key.dwExtraInfo == LOOK {
        CAME.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    let mut watch = WATCH.get();
    let down = !key.flags.contains(LLKHF_UP);
    let heard = watch.hear(key.vkCode, down, key.time, held);
    WATCH.set(watch);
    match heard {
        Heard::Other => false,
        Heard::Kept => true,
        Heard::Pressed => {
            PRESSED.set(true);
            let key = STAND_IN.get();
            // This comes back here at once, for the stand-in.
            let sent = send(&[
                event(key, KEYBD_EVENT_FLAGS(0), 0),
                event(key, KEYEVENTF_KEYUP, 0),
            ]);
            if !sent {
                PRESSED.set(false);
                watch.let_go();
                WATCH.set(watch);
            }
            sent
        }
    }
}

fn held() -> Held {
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0.into()) } < 0;
    Held {
        win: down(VK_LWIN) || down(VK_RWIN),
        others: down(VK_CONTROL) || down(VK_MENU) || down(VK_SHIFT),
    }
}

fn event(key: u16, how: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                dwFlags: how,
                dwExtraInfo: mark,
                ..Default::default()
            },
        },
    }
}

/// Whether Windows took all of them.
fn send(events: &[INPUT]) -> bool {
    unsafe { SendInput(events, size_of::<INPUT>() as i32) == events.len() as u32 }
}
