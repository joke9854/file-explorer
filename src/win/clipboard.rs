//! Files on the clipboard, shared with File Explorer and other programs in both directions.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::core::w;

use file_explorer::guard;
use file_explorer::listing::{os_string, wide};

/// CF_HDROP, a list of files.
const FILES: u32 = 15;
/// What `Preferred DropEffect` says.
const COPY: u32 = 1;
const MOVE: u32 = 2;
const LINK: u32 = 4;

/// Whether the files are meant to be moved or copied.
fn effect_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// Changes whenever someone puts something on the clipboard.
pub fn number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// The clipboard belongs to one program at a time.
struct Open;

impl Open {
    fn new(owner: Option<HWND>) -> Option<Open> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    fn give(&self, format: u32, bytes: &[u8]) -> bool {
        unsafe {
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
                return false;
            };
            let start = GlobalLock(memory) as *mut u8;
            if !start.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
                let _ = GlobalUnlock(memory);
                // From then on the memory belongs to Windows.
                if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
                    return true;
                }
            }
            let _ = GlobalFree(Some(memory));
            false
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Puts files on the clipboard. Returns its new number, or `None` if that failed.
pub fn put(owner: HWND, paths: &[PathBuf], cut: bool) -> Option<u32> {
    let head = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: true.into(),
        ..Default::default()
    };
    let head_bytes = (&raw const head).cast::<u8>();
    let mut bytes =
        unsafe { std::slice::from_raw_parts(head_bytes, size_of::<DROPFILES>()) }.to_vec();
    for path in paths {
        let units = wide(path.as_os_str()).into_iter().chain([0]);
        bytes.extend(units.flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    let effect = if cut { MOVE } else { COPY | LINK };
    let open = Open::new(Some(owner))?;
    unsafe { EmptyClipboard() }.ok()?;
    // Without the word about cutting, others would copy, which is the harmless way.
    let given = open.give(FILES, &bytes);
    let given = given && (open.give(effect_format(), &effect.to_le_bytes()) || !cut);
    drop(open);
    given.then(number)
}

pub struct Files {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
    number: u32,
}

/// The files on the clipboard. The program that put them there may take a while to answer, so only
/// a worker may ask.
pub fn files() -> Option<Files> {
    let _open = Open::new(None)?;
    unsafe {
        let drop = HDROP(GetClipboardData(FILES).ok()?.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let path = |i| {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut name = vec![0u16; len + 1];
            let len = DragQueryFileW(drop, i, Some(&mut name)) as usize;
            PathBuf::from(os_string(&name[..len]))
        };
        let paths: Vec<PathBuf> = (0..count).map(path).collect();
        let effect = GetClipboardData(effect_format()).ok().and_then(|h| {
            let memory = HGLOBAL(h.0);
            let start = GlobalLock(memory) as *const u32;
            let whole = !start.is_null() && GlobalSize(memory) >= 4;
            let effect = whole.then(|| start.read_unaligned());
            let _ = GlobalUnlock(memory);
            effect
        });
        let cut = effect.is_some_and(|e| e & MOVE != 0 && e & COPY == 0);
        (!paths.is_empty()).then(|| Files {
            paths,
            cut,
            number: number(),
        })
    }
}

impl Files {
    /// After moving them, the clipboard would lead to files that are no longer there.
    pub fn used_up(&self) {
        if number() == self.number
            && let Some(_open) = Open::new(None)
        {
            let _ = unsafe { EmptyClipboard() };
        }
    }
}

/// Items of this program that were cut and wait to be put somewhere.
pub struct Cut {
    pub number: u32,
    /// Only numbers made from the paths, since there may be very many.
    paths: HashSet<u64>,
}

fn hash(path: &Path) -> u64 {
    let mut hash = DefaultHasher::new();
    guard::folded(&wide(path.as_os_str())).hash(&mut hash);
    hash.finish()
}

impl Cut {
    pub fn new(number: u32, paths: &[PathBuf]) -> Cut {
        Cut {
            number,
            paths: paths.iter().map(|p| hash(p)).collect(),
        }
    }

    pub fn has(&self, path: &Path) -> bool {
        self.paths.contains(&hash(path))
    }
}
