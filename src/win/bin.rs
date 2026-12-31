//! What the Recycle Bin has in it, for its icon in the sidebar and its menu. Nothing is changed here: emptying it is a line in
//! `files.rs`.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR};

use super::shell::{self, Com};
use super::{App, News, Post};
use file_explorer::sidebar::InBin;

/// Several changes in a row, such as a hundred deleted files, are looked at once.
const TOGETHER: Duration = Duration::from_millis(250);

/// Tests look at the Recycle Bin of a drive of their own, and never at the real ones.
fn root() -> Option<HSTRING> {
    std::env::var_os("FILE_EXPLORER_TEST_BIN").map(|drive| HSTRING::from(drive.as_os_str()))
}

/// Gives `use_it` the drive whose Recycle Bin is meant, or nothing for those of all drives.
pub fn on_drive<R>(use_it: impl FnOnce(PCWSTR) -> R) -> R {
    let root = root();
    use_it(root.as_ref().map_or(PCWSTR::null(), |r| PCWSTR(r.as_ptr())))
}

/// How many things are in it and how large they are. Goes through all of them, so it can take a while.
pub fn look() -> Option<InBin> {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    on_drive(|root| unsafe { SHQueryRecycleBinW(root, &mut info) }).ok()?;
    Some(InBin {
        items: info.i64NumItems.max(0) as u64,
        bytes: info.i64Size.max(0) as u64,
    })
}

static LOOKING: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

/// Looks into it once, however often this is asked for meanwhile.
fn ask(post: Post) {
    AGAIN.store(true, SeqCst);
    if LOOKING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let _com = Com::start();
        loop {
            while AGAIN.swap(false, SeqCst) {
                if let Some(found) = look() {
                    post.send(News::Bin(found));
                }
                std::thread::sleep(TOGETHER);
            }
            LOOKING.store(false, SeqCst);
            // Someone may have asked in this very moment.
            if !AGAIN.load(SeqCst) || LOOKING.swap(true, SeqCst) {
                return;
            }
        }
    });
}

/// Windows tells the window when something changes in it.
pub struct Watch(u32);

impl Watch {
    /// Asks for `message` to be sent. The shell has to be awake, so this is not for the window's thread.
    fn start(window: HWND, message: u32) -> Option<Watch> {
        unsafe {
            let bin = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None).ok()?;
            let what = SHChangeNotifyEntry {
                pidl: bin,
                fRecursive: true.into(),
            };
            let sources = SHCNRF_ShellLevel | SHCNRF_InterruptLevel | SHCNRF_NewDelivery;
            let all = SHCNE_ALLEVENTS.0 as i32;
            let number = SHChangeNotifyRegister(window, sources, all, message, 1, &what);
            CoTaskMemFree(Some(bin.cast()));
            (number != 0).then_some(Watch(number))
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { SHChangeNotifyDeregister(self.0) };
    }
}

/// What came with the message is in memory that all programs share, and has to be given back.
pub fn heard(wp: WPARAM, lp: LPARAM) {
    unsafe {
        let there = HANDLE(wp.0 as *mut _);
        let lock = SHChangeNotification_Lock(there, lp.0 as u32, None, None);
        if !lock.is_invalid() {
            let _ = SHChangeNotification_Unlock(HANDLE(lock.0));
        }
    }
}

impl App {
    pub fn ask_bin(&self) {
        ask(self.post.clone());
    }

    /// From now on the window hears of every change.
    pub fn watch_bin(&self, message: u32) {
        let (window, post) = (self.hwnd.0 as usize, self.post.clone());
        std::thread::spawn(move || {
            let _com = Com::start();
            if let Some(watch) = Watch::start(HWND(window as *mut _), message) {
                post.send(News::BinWatched(watch));
            }
        });
        self.ask_bin();
    }

    pub fn bin_is(&mut self, found: InBin) {
        if self.sidebar.bin != Some(found) {
            self.sidebar.bin = Some(found);
            self.redraw();
        }
    }

    /// Windows shows it in its own window.
    pub fn open_bin(&self) {
        std::thread::spawn(|| shell::leave_to_explorer("shell:RecycleBinFolder"));
    }
}
