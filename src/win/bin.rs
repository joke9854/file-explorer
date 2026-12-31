//! What the Recycle Bin has in it, for its page, its icon in the sidebar and its menu. Nothing is changed here: whatever does that is a
//! line in `files.rs`.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, HWND, LPARAM, LocalFree, WPARAM};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::shell::{self, Com};
use super::{App, News, Post};
use file_explorer::bin::{self, Note};
use file_explorer::guard;
use file_explorer::listing::{self, Facts, Listing, Location, wide};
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

/// Notes are small, so most of the time goes into waiting for the drive.
const READERS: usize = 4;

/// The person's own part of the Recycle Bin of each drive. Those of others cannot be read anyway. Drives that can be taken out and those of
/// the network have none.
fn parts() -> Vec<PathBuf> {
    let Some(person) = person() else {
        return Vec::new();
    };
    let roots = match root() {
        Some(root) => vec![PathBuf::from(root.to_os_string())],
        None => {
            let there = unsafe { GetLogicalDrives() };
            let letters = (0..26u8).filter(|n| there & (1 << n) != 0);
            let roots = letters.map(|n| format!("{}:\\", (b'A' + n) as char));
            const FIXED: u32 = 3;
            let fixed =
                |root: &String| unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) == FIXED };
            roots.filter(fixed).map(PathBuf::from).collect()
        }
    };
    let own = |root: PathBuf| root.join("$Recycle.Bin").join(&person);
    roots.into_iter().map(own).collect()
}

/// The number that Windows has for the person, which is the name of their part.
fn person() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        // Room for the largest there can be, in units that make its place fit for a pointer.
        let mut user = [0u64; 32];
        let (size, mut used) = (size_of_val(&user) as u32, 0);
        let to = Some(user.as_mut_ptr().cast());
        let told = GetTokenInformation(token, TokenUser, to, size, &mut used);
        let _ = CloseHandle(token);
        told.ok()?;
        let user = &*user.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let person = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0.cast())));
        person
    }
}

/// A deleted file or folder as it lies there.
struct Found {
    now: PathBuf,
    attributes: u32,
    size: u64,
    changed: u64,
    note: Option<Note>,
}

/// Reads the whole Recycle Bin, in no particular order. What was there `before` is not opened again, since notes never change. `None` if
/// `cancelled` became true on the way.
pub fn read(before: &Listing, cancelled: &(impl Fn() -> bool + Sync)) -> Option<Listing> {
    let known: HashMap<_, usize> = (0..before.len()).map(|i| (before.path(i), i)).collect();
    let mut all = Vec::new();
    for part in parts() {
        // Without one, nothing was ever deleted on that drive.
        let Ok(entries) = std::fs::read_dir(&part) else {
            continue;
        };
        let (mut there, mut notes) = (Vec::new(), HashSet::new());
        for entry in entries.flatten() {
            if cancelled() {
                return None;
            }
            let name = wide(&entry.file_name());
            match bin::part_of(&name) {
                Some((true, _)) => {
                    let Ok(m) = entry.metadata() else { continue };
                    there.push(Found {
                        now: entry.path(),
                        attributes: m.file_attributes(),
                        size: m.file_size(),
                        changed: m.last_write_time(),
                        note: None,
                    });
                }
                Some((false, rest)) => {
                    notes.insert(guard::folded(rest));
                }
                None => {}
            }
        }
        // A note without its file is what is left of one that was restored. Windows shows neither.
        // A file without its note is shown under the name it has there.
        for mut found in there {
            let path = wide(found.now.as_os_str());
            if let Some(&i) = known.get(&path[..])
                && !before.folder(i).is_empty()
            {
                let facts = before.facts(i);
                found.note = Some(Note {
                    size: facts.size,
                    deleted: facts.modified,
                    was: [before.folder(i), before.name(i)].join(&(b'\\' as u16)),
                });
                all.push((found, false));
            } else {
                let rest = listing::last_part(&path).get(2..).unwrap_or_default();
                let noted = notes.contains(&guard::folded(rest));
                all.push((found, noted));
            }
        }
    }
    let next = AtomicUsize::new(0);
    let to_read: Vec<Mutex<&mut Found>> = all
        .iter_mut()
        .filter(|(_, noted)| *noted)
        .map(|(found, _)| Mutex::new(found))
        .collect();
    std::thread::scope(|s| {
        for _ in 0..READERS.min(to_read.len()) {
            s.spawn(|| {
                while !cancelled()
                    && let Some(found) = to_read.get(next.fetch_add(1, SeqCst))
                {
                    let mut found = found.lock().unwrap();
                    found.note = note_of(&found.now);
                }
            });
        }
    });
    drop(to_read);
    if cancelled() {
        return None;
    }
    let mut list = Listing::default();
    for (found, _) in all {
        let now = wide(found.now.as_os_str());
        // Whether it was hidden does not matter here: it counts, and it goes with the others when the bin is emptied.
        let attributes = found.attributes & !FILE_ATTRIBUTE_HIDDEN.0;
        let facts = |size, time, name: &[u16]| Facts {
            size,
            ..listing::facts_from(attributes, (time, 0), size, name)
        };
        match &found.note {
            Some(note) => {
                let (folder, name) = (listing::folder_of(&note.was), listing::last_part(&note.was));
                let facts = facts(note.size, note.deleted, name);
                // The folder of something that was right on a drive.
                let folder = match folder {
                    [letter, colon] => &[*letter, *colon, b'\\' as u16][..],
                    folder => folder,
                };
                list.push_deleted(name, folder, &now, facts);
            }
            None => {
                let name = listing::last_part(&now);
                list.push_deleted(name, &[], &now, facts(found.size, found.changed, name));
            }
        }
    }
    list.shrink();
    Some(list)
}

/// Where the note about a deleted file is.
pub fn note_beside(deleted: &Path) -> Option<PathBuf> {
    let whole = wide(deleted.as_os_str());
    let (true, rest) = bin::part_of(listing::last_part(&whole))? else {
        return None;
    };
    let mut beside: Vec<u16> = "$I".encode_utf16().collect();
    beside.extend_from_slice(rest);
    bin::is_deleted(&whole).then(|| deleted.with_file_name(listing::os_string(&beside)))
}

/// What Windows noted about a file in the Recycle Bin.
pub fn note_of(deleted: &Path) -> Option<Note> {
    let mut out = Vec::new();
    let file = File::open(note_beside(deleted)?).ok()?;
    file.take(bin::LARGEST).read_to_end(&mut out).ok()?;
    bin::read(&out)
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
        // Also when the numbers are the same: one may have come and another gone.
        for pane in &self.tabs.now.panes {
            if let Some(folder) = pane
                .folder
                .as_ref()
                .filter(|_| *pane.here() == Location::Bin)
            {
                folder.look_again();
            }
        }
    }

    /// The window of Windows for it.
    pub fn open_bin_of_windows(&self) {
        std::thread::spawn(|| shell::leave_to_explorer("shell:RecycleBinFolder"));
    }
}
