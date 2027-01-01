//! Files and text on the clipboard, shared with File Explorer and other programs in both directions.
//! Another program may hold it for a moment, so that everything here can be `Busy`. The window
//! tries again later (see `copying.rs`), and a worker waits.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, GetDIBits,
    HBITMAP,
};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::core::w;

use file_explorer::guard;
use file_explorer::held;
use file_explorer::listing::{os_string, wide};
use file_explorer::png;
use file_explorer::tries;

/// CF_HDROP, a list of files.
const FILES: u32 = 15;
/// CF_UNICODETEXT.
const TEXT: u32 = 13;
/// CF_BITMAP. Windows makes one of every other kind of picture.
const PICTURE: u32 = 2;
/// What `Preferred DropEffect` says.
const COPY: u32 = 1;
const MOVE: u32 = 2;
const LINK: u32 = 4;

/// Whether the files are meant to be moved or copied.
fn effect_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// What was cut in the Recycle Bin. No other program knows this, so none can take files out of it by their made-up names.
pub fn deleted_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("comet deleted files")) }
}

/// Changes whenever someone puts something on the clipboard.
pub fn number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Why something could not be done with the clipboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failed {
    /// Another program holds it.
    Busy,
    /// Someone has put something else on it since the person pressed the key.
    Newer,
    /// Windows did not want it.
    Refused,
}

/// What was on the clipboard when the person pressed a key.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub number: u32,
    owner: isize,
    /// It came from this window.
    ours: bool,
}

pub fn seen(window: HWND) -> Seen {
    let owner = owner();
    Seen {
        number: number(),
        owner,
        ours: owner == window.0 as isize,
    }
}

fn owner() -> isize {
    unsafe { GetClipboardOwner() }.map_or(0, |w| w.0 as isize)
}

impl Seen {
    /// What this window has just put there.
    pub fn own(window: HWND, number: u32) -> Seen {
        Seen {
            number,
            owner: window.0 as isize,
            ours: true,
        }
    }

    /// Whether the same is still there. The number also changes when a program delivers what it only
    /// had announced, as File Explorer does. So with others the owner has to do.
    fn is_there(&self) -> bool {
        owner() == self.owner && (!self.ours || number() == self.number)
    }
}

/// The clipboard belongs to one program at a time.
struct Open;

impl Open {
    fn once(owner: Option<HWND>) -> Result<Open, Failed> {
        match unsafe { OpenClipboard(owner) } {
            Ok(()) => Ok(Open),
            Err(_) => Err(Failed::Busy),
        }
    }

    /// For workers only, since this can take more than a second.
    fn wait() -> Result<Open, Failed> {
        let mut failed = 0;
        loop {
            if let Ok(open) = Open::once(None) {
                return Ok(open);
            }
            failed += 1;
            std::thread::sleep(tries::pause(failed).ok_or(Failed::Busy)?);
        }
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

/// Something to put on the clipboard, in one or more formats.
pub struct Content {
    formats: Vec<(u32, Vec<u8>)>,
    /// Whether it is no use without the later formats.
    all: bool,
}

impl Content {
    pub fn files(paths: &[PathBuf], cut: bool) -> Content {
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
        let effect = effect.to_le_bytes().to_vec();
        Content {
            formats: vec![(FILES, bytes), (effect_format(), effect)],
            // Without the word about cutting, others would copy, which is the harmless way.
            all: cut,
        }
    }

    /// Files in the Recycle Bin, to be restored to where they are pasted.
    pub fn deleted(paths: &[PathBuf]) -> Content {
        let mut whole = Content::files(paths, true);
        whole.formats.truncate(1);
        whole.formats[0].0 = deleted_format();
        whole
    }

    pub fn text(text: &[u16]) -> Content {
        let units = text.iter().copied().chain([0]);
        Content {
            formats: vec![(TEXT, units.flat_map(u16::to_le_bytes).collect())],
            all: true,
        }
    }

    /// Tries once to put it on the clipboard, unless something newer is there. Returns the new number.
    pub fn put(&self, window: HWND, seen: &Seen) -> Result<u32, Failed> {
        let open = Open::once(Some(window))?;
        if number() != seen.number {
            return Err(Failed::Newer);
        }
        unsafe { EmptyClipboard() }.map_err(|_| Failed::Refused)?;
        for (i, (format, bytes)) in self.formats.iter().enumerate() {
            if !open.give(*format, bytes) && (i == 0 || self.all) {
                // Half of it must not stay there.
                let _ = unsafe { EmptyClipboard() };
                return Err(Failed::Refused);
            }
        }
        drop(open);
        Ok(number())
    }
}

/// Tries once to read a text, which is `None` if there is something else on the clipboard.
pub fn text(window: HWND, seen: &Seen) -> Result<Option<Vec<u16>>, Failed> {
    let _open = Open::once(Some(window))?;
    if !seen.is_there() {
        return Err(Failed::Newer);
    }
    unsafe {
        let Ok(found) = GetClipboardData(TEXT) else {
            return Ok(None);
        };
        let memory = HGLOBAL(found.0);
        let start = GlobalLock(memory) as *const u16;
        if start.is_null() {
            return Ok(None);
        }
        // Someone may have copied a whole book; a path is never this long.
        let most = (GlobalSize(memory) / 2).min(40_000);
        let units = std::slice::from_raw_parts(start, most);
        let end = units.iter().position(|&c| c == 0).unwrap_or(most);
        let copied = units[..end].to_vec();
        let _ = GlobalUnlock(memory);
        Ok(Some(copied))
    }
}

pub struct Files {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
    /// They lie in the Recycle Bin and were cut there.
    pub deleted: bool,
    number: u32,
}

/// The files on the clipboard, or `None` if there are none. The program that put them there may take
/// a while to answer, so only a worker may ask.
pub fn files(seen: &Seen) -> Result<Option<Files>, Failed> {
    let _open = Open::wait()?;
    if !seen.is_there() {
        return Err(Failed::Newer);
    }
    unsafe {
        if let Ok(found) = GetClipboardData(deleted_format()) {
            let memory = HGLOBAL(found.0);
            let start = GlobalLock(memory) as *const u8;
            let paths = match start.is_null() {
                true => None,
                false => held::paths(std::slice::from_raw_parts(start, GlobalSize(memory))),
            };
            let _ = GlobalUnlock(memory);
            return Ok(paths.map(|paths| Files {
                paths: paths.iter().map(|p| os_string(p).into()).collect(),
                cut: true,
                deleted: true,
                number: number(),
            }));
        }
        let Ok(found) = GetClipboardData(FILES) else {
            return Ok(None);
        };
        let drop = HDROP(found.0);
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
        Ok((!paths.is_empty()).then(|| Files {
            paths,
            cut,
            deleted: false,
            number: number(),
        }))
    }
}

impl Files {
    /// After moving them, the clipboard would lead to files that are no longer there.
    pub fn used_up(&self) {
        if number() == self.number
            && let Ok(_open) = Open::wait()
            // Someone may have used the time to put something else there.
            && number() == self.number
        {
            let _ = unsafe { EmptyClipboard() };
        }
    }
}

/// A picture as browsers and programs for pictures have it, which is a whole PNG file.
fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

/// Files without a path, such as in an archive that File Explorer shows. They cannot be pasted here.
fn pathless_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("FileGroupDescriptorW")) }
}

/// Whether there is something that can be pasted. This asks nobody and takes no time.
pub fn is_something() -> bool {
    let there = |format| unsafe { IsClipboardFormatAvailable(format) }.is_ok();
    there(FILES)
        || there(deleted_format())
        || !there(pathless_format()) && [png_format(), TEXT, PICTURE].into_iter().any(there)
}

/// What can become a file when there are no files on the clipboard.
pub enum Thing {
    /// A PNG, which has everything in it.
    Png(Vec<u8>),
    Text(Vec<u16>),
}

/// The rest of the clipboard. A text comes before a picture of it, which spreadsheets add to their cells. For workers only.
pub fn thing(seen: &Seen) -> Result<Option<Thing>, Failed> {
    let open = Open::wait()?;
    if !seen.is_there() {
        return Err(Failed::Newer);
    }
    let there = |format| unsafe { IsClipboardFormatAvailable(format) }.is_ok();
    if [FILES, deleted_format(), pathless_format()]
        .into_iter()
        .any(there)
    {
        return Ok(None);
    }
    let whole = |png: &Vec<u8>| png.starts_with(&png::HEAD);
    if let Some(png) = bytes(png_format()).filter(whole) {
        return Ok(Some(Thing::Png(png)));
    }
    if let Some(text) = bytes(TEXT) {
        let units = text
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b));
        let text: Vec<u16> = units.take_while(|&c| c != 0).collect();
        if !text.is_empty() {
            return Ok(Some(Thing::Text(text)));
        }
    }
    let Some((width, height, pixels)) = picture() else {
        return Ok(None);
    };
    // Others may have the clipboard while this is pressed.
    drop(open);
    Ok(png::of(width, height, &pixels).map(Thing::Png))
}

/// All of what there is in this format. The clipboard has to be open.
fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        IsClipboardFormatAvailable(format).ok()?;
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let start = GlobalLock(memory) as *const u8;
        if start.is_null() {
            return None;
        }
        let copied = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(copied)
    }
}

/// The picture on the clipboard, from the top left, with four bytes for each pixel.
fn picture() -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let picture = HBITMAP(GetClipboardData(PICTURE).ok()?.0);
        let screen = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        let head = &raw mut info;
        // First only how large it is.
        let asked = GetDIBits(screen, picture, 0, 0, None, head, DIB_RGB_COLORS);
        let (width, height) = (info.bmiHeader.biWidth, info.bmiHeader.biHeight.abs());
        let size = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        let mut pixels = Vec::new();
        let some = asked != 0 && width > 0 && height > 0 && size <= LARGEST;
        if some && pixels.try_reserve_exact(size).is_ok() {
            pixels.resize(size, 0u8);
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative for the top first.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let (head, to) = (&raw mut info, Some(pixels.as_mut_ptr().cast()));
            let lines = GetDIBits(screen, picture, 0, height as u32, to, head, DIB_RGB_COLORS);
            if lines != height {
                pixels.clear();
            }
        }
        let _ = DeleteDC(screen);
        (!pixels.is_empty()).then_some((width as u32, height as u32, pixels))
    }
}

/// A picture that takes more memory than this is not pasted: about 130 million pixels.
const LARGEST: usize = 512 << 20;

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

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// A small bitmap as programs put it there, with the lowest row first and rows that end at a multiple of four bytes.
    fn bitmap() -> Vec<u8> {
        let head = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 3,
            biHeight: 2,
            biPlanes: 1,
            biBitCount: 24,
            ..Default::default()
        };
        let start = (&raw const head).cast::<u8>();
        let mut all = unsafe { std::slice::from_raw_parts(start, size_of_val(&head)) }.to_vec();
        for row in [
            [10, 20, 30, 40, 50, 60, 70, 80, 90],
            [1, 2, 3, 4, 5, 6, 7, 8, 9],
        ] {
            all.extend(row);
            all.extend([0; 3]);
        }
        all
    }

    /// This uses the clipboard of whoever runs it, so it is only run where nobody has one.
    #[test]
    #[ignore = "replaces what is on the clipboard"]
    fn what_can_be_pasted_as_a_file() {
        const DIB: u32 = 8;
        let (class, style) = (w!("STATIC"), WINDOW_STYLE::default());
        let window = unsafe {
            let parent = Some(HWND_MESSAGE);
            CreateWindowExW(
                Default::default(),
                class,
                None,
                style,
                0,
                0,
                0,
                0,
                parent,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let put = |formats: Vec<(u32, Vec<u8>)>| {
            let number = Content { formats, all: true }
                .put(window, &seen(window))
                .unwrap();
            Seen::own(window, number)
        };
        let text = Content::text(&"due".encode_utf16().collect::<Vec<_>>())
            .formats
            .remove(0);
        // Only a picture. Windows makes another kind of it, and this reads that one.
        let seen = put(vec![(DIB, bitmap())]);
        assert!(is_something());
        let rows = [
            1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 20, 30, 0, 40, 50, 60, 0, 70, 80, 90, 0,
        ];
        let wanted = png::of(3, 2, &rows).unwrap();
        let found = thing(&seen).unwrap();
        assert!(matches!(found, Some(Thing::Png(png)) if png == wanted));
        // With a text it is a picture of that.
        let seen = put(vec![(DIB, bitmap()), text.clone()]);
        let found = thing(&seen).unwrap();
        assert!(
            matches!(found, Some(Thing::Text(text)) if text == "due".encode_utf16().collect::<Vec<_>>())
        );
        // A whole PNG is taken as it is, but not something that only says so.
        let seen = put(vec![(png_format(), wanted.clone()), text.clone()]);
        assert!(matches!(thing(&seen).unwrap(), Some(Thing::Png(png)) if png.starts_with(&wanted)));
        let seen = put(vec![(png_format(), vec![7; 50]), text.clone()]);
        assert!(matches!(thing(&seen).unwrap(), Some(Thing::Text(_))));
        // Files come first, also those that cannot be pasted here.
        let files = Content::files(&["C:\\a.txt".into()], false)
            .formats
            .remove(0);
        let seen = put(vec![files, text.clone()]);
        assert!(is_something() && thing(&seen).unwrap().is_none());
        let seen = put(vec![(pathless_format(), vec![0; 8]), text]);
        assert!(!is_something() && thing(&seen).unwrap().is_none());
    }
}
