//! Reading a folder into a compact list.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use crate::sort;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// The list of drives, above every drive root.
    Drives,
    Folder(PathBuf),
}

impl Location {
    pub fn parent(&self) -> Option<Location> {
        match self {
            Location::Drives => None,
            Location::Folder(p) => Some(match p.parent() {
                Some(up) if !up.as_os_str().is_empty() => Location::Folder(up.to_path_buf()),
                _ => Location::Drives,
            }),
        }
    }

    /// The name this location has inside its parent.
    pub fn name(&self) -> Option<Vec<u16>> {
        match self {
            Location::Drives => None,
            Location::Folder(p) => Some(wide(p.file_name().unwrap_or(p.as_os_str()))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drive,
    Folder,
    File,
}

/// Names share one buffer: a folder with 50,000 files needs two allocations, not 50,000.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    name_start: u32,
    name_len: u16,
    pub kind: Kind,
}

#[derive(Default, Debug)]
pub struct Listing {
    names: Vec<u16>,
    entries: Vec<Entry>,
}

impl Listing {
    pub fn push(&mut self, name: &[u16], kind: Kind) {
        self.entries.push(Entry {
            name_start: self.names.len() as u32,
            name_len: name.len() as u16,
            kind,
        });
        self.names.extend_from_slice(name);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn kind(&self, i: usize) -> Kind {
        self.entries[i].kind
    }

    pub fn name(&self, i: usize) -> &[u16] {
        self.name_of(&self.entries[i])
    }

    fn name_of(&self, e: &Entry) -> &[u16] {
        &self.names[e.name_start as usize..][..e.name_len as usize]
    }

    pub fn find(&self, name: &[u16]) -> Option<usize> {
        (0..self.len()).find(|&i| self.name(i) == name)
    }

    /// Folders first, then names in the order a person would expect.
    pub fn sort(&mut self) {
        let mut entries = std::mem::take(&mut self.entries);
        let mut keys = Vec::with_capacity(self.names.len());
        sort::fold_into(&self.names, &mut keys);
        let key = |e: &Entry| &keys[e.name_start as usize..][..e.name_len as usize];
        entries.sort_unstable_by(|a, b| {
            (a.kind == Kind::File)
                .cmp(&(b.kind == Kind::File))
                .then_with(|| sort::natural(key(a), key(b)))
                .then_with(|| self.name_of(a).cmp(self.name_of(b)))
        });
        self.entries = entries;
    }

    fn shrink(&mut self) {
        self.names.shrink_to_fit();
        self.entries.shrink_to_fit();
    }
}

/// Reads a folder. Returns `None` if `cancelled` became true on the way.
pub fn read_folder(
    path: &Path,
    show_hidden: bool,
    cancelled: impl Fn() -> bool,
) -> io::Result<Option<Listing>> {
    let mut list = Listing::default();
    for entry in std::fs::read_dir(path)? {
        if cancelled() {
            return Ok(None);
        }
        let entry = entry?;
        let (is_folder, hidden) = traits(&entry);
        if hidden && !show_hidden {
            continue;
        }
        let kind = if is_folder { Kind::Folder } else { Kind::File };
        list.push(&wide(&entry.file_name()), kind);
    }
    list.sort();
    list.shrink();
    Ok(Some(list))
}

#[cfg(windows)]
fn traits(e: &std::fs::DirEntry) -> (bool, bool) {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const DIRECTORY: u32 = 0x10;
    // On Windows this comes with the listing and costs no extra disk access.
    let attributes = e.metadata().map(|m| m.file_attributes()).unwrap_or(0);
    (attributes & DIRECTORY != 0, attributes & HIDDEN != 0)
}

#[cfg(not(windows))]
fn traits(e: &std::fs::DirEntry) -> (bool, bool) {
    (e.path().is_dir(), false)
}

#[cfg(windows)]
pub fn wide(s: &OsStr) -> Vec<u16> {
    std::os::windows::ffi::OsStrExt::encode_wide(s).collect()
}

#[cfg(not(windows))]
pub fn wide(s: &OsStr) -> Vec<u16> {
    s.to_string_lossy().encode_utf16().collect()
}

#[cfg(windows)]
pub fn os_string(w: &[u16]) -> std::ffi::OsString {
    std::os::windows::ffi::OsStringExt::from_wide(w)
}

#[cfg(not(windows))]
pub fn os_string(w: &[u16]) -> std::ffi::OsString {
    String::from_utf16_lossy(w).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn names(l: &Listing) -> Vec<String> {
        (0..l.len())
            .map(|i| String::from_utf16_lossy(l.name(i)))
            .collect()
    }

    #[test]
    fn folders_come_first_and_numbers_sort_by_value() {
        let mut l = Listing::default();
        for (n, k) in [
            ("photo10.jpg", Kind::File),
            ("photo2.jpg", Kind::File),
            ("Zoo", Kind::Folder),
            ("apple", Kind::Folder),
        ] {
            l.push(&w(n), k);
        }
        l.sort();
        assert_eq!(names(&l), ["apple", "Zoo", "photo2.jpg", "photo10.jpg"]);
        assert_eq!(l.find(&w("photo2.jpg")), Some(2));
    }

    #[test]
    fn reads_a_real_folder() {
        let dir = std::env::temp_dir().join(format!("fe-listing-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("è bello.txt"), "x").unwrap();
        let l = read_folder(&dir, false, || false).unwrap().unwrap();
        assert_eq!(names(&l), ["sub", "è bello.txt"]);
        assert_eq!(l.kind(0), Kind::Folder);
        assert!(read_folder(&dir, false, || true).unwrap().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read_folder(&dir, false, || false).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn drive_root_goes_up_to_the_drive_list() {
        let c = Location::Folder(r"C:\".into());
        assert_eq!(c.parent(), Some(Location::Drives));
        assert_eq!(c.name(), Some(w(r"C:\")));
        assert_eq!(Location::Folder(r"C:\Users".into()).parent(), Some(c));
    }
}
