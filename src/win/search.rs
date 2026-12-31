//! Reading the folders for a search, straight from Windows. Only lists of folders are read, and
//! never what is in a file.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::core::PCWSTR;

use file_explorer::listing::{self, Facts};
use file_explorer::walk::{Below, Reader};

/// Many functions of Windows only take longer paths in the form that `without_limit` makes.
pub const LONG: usize = 248;

/// The same path in the form that can be longer than 260 characters.
pub fn without_limit(path: &[u16]) -> Vec<u16> {
    let units = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    let slashes = units(r"\\");
    if path.starts_with(&units(r"\\?\")) || path.starts_with(&units(r"\\.\")) {
        path.to_vec()
    } else if let Some(share) = path.strip_prefix(&*slashes) {
        [&*units(r"\\?\UNC\"), share].concat()
    } else {
        [&*units(r"\\?\"), path].concat()
    }
}

/// The other way round: the path as people know it.
pub fn with_limit(path: &[u16]) -> Vec<u16> {
    let units = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    if let Some(share) = path.strip_prefix(&*units(r"\\?\UNC\")) {
        [&*units(r"\\"), share].concat()
    } else {
        path.strip_prefix(&*units(r"\\?\")).unwrap_or(path).to_vec()
    }
}

/// A folder on a drive, to be searched with everything below it.
pub struct Disk {
    /// Ends in a backslash.
    root: Vec<u16>,
    show_hidden: bool,
    /// What is only online has no size.
    only_here: bool,
}

impl Disk {
    /// Tells everything that takes space.
    pub fn to_weigh(root: &Path) -> Disk {
        Disk {
            only_here: true,
            ..Disk::new(root, true)
        }
    }

    /// Whether the folder itself is on this PC. Looking into one that is only online would fetch its list.
    pub fn is_here(&self) -> bool {
        let root: Vec<u16> = self.root.iter().copied().chain([0]).collect();
        let attributes = unsafe { GetFileAttributesW(PCWSTR(root.as_ptr())) };
        attributes != INVALID_FILE_ATTRIBUTES && !listing::only_online(attributes)
    }

    pub fn new(root: &Path, show_hidden: bool) -> Disk {
        let root: Vec<u16> = root.as_os_str().encode_wide().collect();
        let mut root = without_limit(&root);
        if root.last() != Some(&(b'\\' as u16)) {
            root.push(b'\\' as u16);
        }
        Disk {
            root,
            show_hidden,
            only_here: false,
        }
    }
}

/// Whether a folder only leads to another one, or to another drive. These have a mark of their own
/// ("name surrogate"), which folders of OneDrive and similar do not have.
fn is_link(attributes: u32, tag: u32) -> bool {
    const NAME_SURROGATE: u32 = 0x2000_0000;
    attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && tag & NAME_SURROGATE != 0
}

fn reason(e: &windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

struct Find(HANDLE);

impl Drop for Find {
    fn drop(&mut self) {
        let _ = unsafe { FindClose(self.0) };
    }
}

impl Reader for Disk {
    /// The window goes first, also when all processors are busy.
    fn begin(&self) {
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    }

    fn read(
        &self,
        folder: &[u16],
        each: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
    ) -> io::Result<()> {
        let mut pattern = Vec::with_capacity(self.root.len() + folder.len() + 3);
        pattern.extend_from_slice(&self.root);
        if !folder.is_empty() {
            pattern.extend_from_slice(folder);
            pattern.push(b'\\' as u16);
        }
        pattern.extend([b'*' as u16, 0]);
        let mut data = WIN32_FIND_DATAW::default();
        // Without the short names of old programs, and many items at a time.
        let found = unsafe {
            FindFirstFileExW(
                PCWSTR(pattern.as_ptr()),
                FindExInfoBasic,
                (&raw mut data).cast(),
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        let find = match found {
            Ok(handle) => Find(handle),
            // Only the root of an empty drive has nothing in it, not even itself.
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(()),
            Err(e) => return Err(reason(&e)),
        };
        loop {
            let end = data.cFileName.iter().position(|&c| c == 0);
            let name = &data.cFileName[..end.unwrap_or(data.cFileName.len())];
            let attributes = data.dwFileAttributes;
            let itself = matches!(name, [46] | [46, 46]);
            if !itself && (self.show_hidden || !listing::hidden(attributes)) {
                let both = |high: u32, low: u32| (high as u64) << 32 | low as u64;
                let time = |t: FILETIME| both(t.dwHighDateTime, t.dwLowDateTime);
                let mut facts = listing::facts_from(
                    attributes,
                    (time(data.ftLastWriteTime), time(data.ftCreationTime)),
                    both(data.nFileSizeHigh, data.nFileSizeLow),
                    name,
                );
                if self.only_here && listing::only_online(attributes) {
                    facts.size = 0;
                }
                let below = if facts.kind.is_file() || is_link(attributes, data.dwReserved0) {
                    Below::No
                } else if listing::only_online(attributes) {
                    Below::Online
                } else {
                    Below::Yes
                };
                if !each(name, facts, below) {
                    return Ok(());
                }
            }
            if let Err(e) = unsafe { FindNextFileW(find.0, &mut data) } {
                return if e.code() == ERROR_NO_MORE_FILES.to_hresult() {
                    Ok(())
                } else {
                    Err(reason(&e))
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        for (path, long) in [
            (r"C:\a", r"\\?\C:\a"),
            (r"\\nas\films\a", r"\\?\UNC\nas\films\a"),
            (r"\\?\C:\a", r"\\?\C:\a"),
        ] {
            assert_eq!(without_limit(&w(path)), w(long));
        }
    }

    #[test]
    fn links_are_not_followed() {
        // A mounted folder or junction, a symbolic link, and a folder of OneDrive.
        assert!(is_link(0x410, 0xA000_0003) && is_link(0x410, 0xA000_000C));
        assert!(!is_link(0x410, 0x9000_301A) && !is_link(0x10, 0xA000_0003));
    }
}
