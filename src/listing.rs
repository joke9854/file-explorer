//! Reading a folder into a compact list.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::sort;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// The page with the usual folders and the drives.
    Home,
    /// The list of drives, above every drive root.
    Drives,
    Folder(PathBuf),
}

impl Location {
    pub fn parent(&self) -> Option<Location> {
        match self {
            Location::Home | Location::Drives => None,
            Location::Folder(p) => Some(match p.parent() {
                Some(up) if !up.as_os_str().is_empty() => Location::Folder(up.to_path_buf()),
                _ => Location::Drives,
            }),
        }
    }

    /// The letter of the drive it is on; network places have none.
    pub fn drive(&self) -> Option<char> {
        let Location::Folder(p) = self else {
            return None;
        };
        let text = p.to_string_lossy();
        let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
        let mut chars = text.chars();
        let letter = chars.next().filter(char::is_ascii_alphabetic)?;
        (chars.next() == Some(':')).then_some(letter.to_ascii_uppercase())
    }

    /// The name this location has inside its parent.
    pub fn name(&self) -> Option<Vec<u16>> {
        match self {
            Location::Home | Location::Drives => None,
            Location::Folder(p) => Some(wide(p.file_name().unwrap_or(p.as_os_str()))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One of the usual folders. Its name in the list is its whole path.
    Place,
    /// The way to This PC. It has no path.
    Computer,
    /// Favourites on the Home page. Their names are whole paths too.
    PinnedFolder,
    PinnedFile,
    Drive,
    Folder,
    File,
}

impl Kind {
    /// Whether it opens in a program instead of in the app.
    pub fn is_file(self) -> bool {
        matches!(self, Kind::File | Kind::PinnedFile)
    }

    /// Whether it is on the Home page without being asked for.
    pub fn usual(self) -> bool {
        matches!(self, Kind::Place | Kind::Computer)
    }

    pub fn pinned(self) -> bool {
        matches!(self, Kind::PinnedFolder | Kind::PinnedFile)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    #[default]
    Name,
    Date,
    Type,
    Size,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub by: Column,
    pub descending: bool,
}

impl Order {
    /// What clicking a column's title does: the same column again turns the order around.
    pub fn click(self, by: Column) -> Order {
        Order {
            by,
            descending: if self.by == by {
                !self.descending
            } else {
                // The newest and the largest are what people look for.
                matches!(by, Column::Date | Column::Size)
            },
        }
    }
}

/// What is known about an item besides its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub kind: Kind,
    /// It may have an icon of its own, so it cannot share the one of its type.
    pub own_icon: bool,
    /// In Windows' unit: 100 nanoseconds since 1601. Zero if unknown.
    pub modified: u64,
    pub size: u64,
}

impl Facts {
    pub fn new(kind: Kind) -> Self {
        Facts {
            kind,
            own_icon: false,
            modified: 0,
            size: 0,
        }
    }
}

/// Names share one buffer: a folder with 50,000 files needs two allocations, not 50,000.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    modified: u64,
    size: u64,
    name_start: u32,
    name_len: u16,
    kind: Kind,
    own_icon: bool,
}

/// Cheap to copy: copies share their content, so a worker can sort one while another is shown.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Listing {
    names: Arc<Vec<u16>>,
    entries: Arc<Vec<Entry>>,
}

/// The part after the last dot, unless the name starts with that dot.
pub fn extension(name: &[u16]) -> &[u16] {
    match name.iter().rposition(|&c| c == b'.' as u16) {
        Some(dot) if dot > 0 => &name[dot + 1..],
        _ => &[],
    }
}

/// The drive or network share a path is on. What is slow or gone is so as a whole.
pub fn volume(path: &Path) -> String {
    if let Some(letter) = Location::Folder(path.to_path_buf()).drive() {
        return letter.into();
    }
    let text = path.to_string_lossy();
    let parts = text.split('\\').filter(|p| !p.is_empty()).take(2);
    parts.collect::<Vec<_>>().join("\\").to_lowercase()
}

/// The last part of a path.
pub fn last_part(path: &[u16]) -> &[u16] {
    let slash = path.iter().rposition(|&c| c == b'\\' as u16);
    slash.map_or(path, |at| &path[at + 1..])
}

/// Gives the name people see for a type, from a folded extension; `None` means folders.
pub type TypeNames<'a> = &'a mut dyn FnMut(Option<&[u16]>) -> Vec<u16>;

impl Listing {
    pub fn push(&mut self, name: &[u16], facts: Facts) {
        let names = Arc::make_mut(&mut self.names);
        Arc::make_mut(&mut self.entries).push(Entry {
            modified: facts.modified,
            size: facts.size,
            name_start: names.len() as u32,
            name_len: name.len() as u16,
            kind: facts.kind,
            own_icon: facts.own_icon,
        });
        names.extend_from_slice(name);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn facts(&self, i: usize) -> Facts {
        let e = &self.entries[i];
        Facts {
            kind: e.kind,
            own_icon: e.own_icon,
            modified: e.modified,
            size: e.size,
        }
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

    /// Where the second and the third group of the Home page start: the usual folders come first,
    /// and then the favourites. Elsewhere everything is one group.
    pub fn groups(&self) -> [usize; 2] {
        let is = |test: fn(Kind) -> bool| self.entries.iter().take_while(move |e| test(e.kind));
        [
            is(Kind::usual).count(),
            is(|k| k.usual() || k.pinned()).count(),
        ]
    }

    /// Whether it is the Home page without any favourite.
    pub fn lacks_favourites(&self) -> bool {
        !self.is_empty() && self.groups()[0] == self.len()
    }

    pub fn find(&self, name: &[u16]) -> Option<usize> {
        (0..self.len()).find(|&i| self.name(i) == name)
    }

    /// The items with the most characters in their names, in no particular order.
    pub fn longest(&self, count: usize) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.len()).collect();
        if count < found.len() {
            let length = |i: &usize| std::cmp::Reverse(self.entries[*i].name_len);
            found.select_nth_unstable_by_key(count, length);
            found.truncate(count);
        }
        found
    }

    /// Folders first, whatever the order; equal items are ordered by name, in the way a
    /// person would expect.
    pub fn sort(&mut self, order: Order, type_names: TypeNames) {
        let mut keys = Vec::with_capacity(self.names.len());
        sort::fold_into(&self.names, &mut keys);
        let key = |e: &Entry| &keys[e.name_start as usize..][..e.name_len as usize];
        let types = match order.by {
            Column::Type => self.type_ranks(&key, type_names),
            _ => HashMap::new(),
        };
        let rank = |e: &Entry| match e.kind {
            Kind::File => types.get(extension(key(e))).copied(),
            _ => None,
        };
        // Copies the entries only if someone else still shows them.
        let mut entries = std::mem::take(&mut self.entries);
        Arc::make_mut(&mut entries).sort_unstable_by(|a, b| {
            let by_name =
                || sort::natural(key(a), key(b)).then_with(|| self.name_of(a).cmp(self.name_of(b)));
            let chosen = match order.by {
                Column::Name => by_name(),
                Column::Date => a.modified.cmp(&b.modified),
                Column::Type => rank(a).cmp(&rank(b)),
                Column::Size => a.size.cmp(&b.size),
            };
            (a.kind == Kind::File)
                .cmp(&(b.kind == Kind::File))
                .then(if order.descending {
                    chosen.reverse()
                } else {
                    chosen
                })
                .then_with(|| match order.by {
                    Column::Name => Ordering::Equal,
                    _ => by_name(),
                })
        });
        self.entries = entries;
    }

    /// The place of each extension when their type names are in order.
    fn type_ranks<'a>(
        &self,
        key: &impl Fn(&Entry) -> &'a [u16],
        type_names: TypeNames,
    ) -> HashMap<&'a [u16], usize> {
        let mut named = HashMap::new();
        for e in self.entries.iter().filter(|e| e.kind == Kind::File) {
            let ext = extension(key(e));
            named.entry(ext).or_insert_with(|| {
                let mut folded = Vec::new();
                sort::fold_into(&type_names(Some(ext)), &mut folded);
                folded
            });
        }
        let mut order: Vec<_> = named.into_iter().collect();
        order.sort_unstable_by(|a, b| sort::natural(&a.1, &b.1).then_with(|| a.1.cmp(&b.1)));
        // Extensions with the same type name (jpg and jpeg) belong together.
        let mut rank = 0;
        let mut ranks = HashMap::with_capacity(order.len());
        for i in 0..order.len() {
            rank += (i > 0 && order[i].1 != order[i - 1].1) as usize;
            ranks.insert(order[i].0, rank);
        }
        ranks
    }

    fn shrink(&mut self) {
        Arc::make_mut(&mut self.names).shrink_to_fit();
        Arc::make_mut(&mut self.entries).shrink_to_fit();
    }
}

/// Reads a folder, in no particular order. Returns `None` if `cancelled` became true on the way.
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
        let name = wide(&entry.file_name());
        let (facts, hidden) = facts(&entry, &name);
        if !hidden || show_hidden {
            list.push(&name, facts);
        }
    }
    list.shrink();
    Ok(Some(list))
}

/// Files that carry their own icon instead of the one of their type.
pub fn carries_icon(name: &[u16]) -> bool {
    let ext = extension(name);
    [
        "exe",
        "lnk",
        "url",
        "ico",
        "cur",
        "ani",
        "scr",
        "appref-ms",
        "website",
    ]
    .iter()
    .any(|e| e.len() == ext.len() && e.bytes().zip(ext).all(|(a, &b)| a as u16 == sort::fold(b)))
}

/// Whether the contents are somewhere else, such as in OneDrive, so that opening them would
/// download them.
pub fn only_online(attributes: u32) -> bool {
    // Offline, recall on open, recall on data access.
    attributes & (0x1000 | 0x4_0000 | 0x40_0000) != 0
}

/// Whether to ask Windows for the icon of this very item, which opens it.
pub fn has_own_icon(attributes: u32, name: &[u16]) -> bool {
    const READ_ONLY: u32 = 0x1;
    const SYSTEM: u32 = 0x4;
    const DIRECTORY: u32 = 0x10;
    if only_online(attributes) {
        false
    } else if attributes & DIRECTORY != 0 {
        // Windows marks folders that have settings of their own with one of these.
        attributes & (READ_ONLY | SYSTEM) != 0
    } else {
        carries_icon(name)
    }
}

#[cfg(windows)]
fn facts(e: &std::fs::DirEntry, name: &[u16]) -> (Facts, bool) {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const DIRECTORY: u32 = 0x10;
    // On Windows this comes with the listing and costs no extra disk access.
    let Ok(m) = e.metadata() else {
        return (Facts::new(Kind::File), false);
    };
    let has = |bits| m.file_attributes() & bits != 0;
    let folder = has(DIRECTORY);
    let facts = Facts {
        kind: if folder { Kind::Folder } else { Kind::File },
        own_icon: has_own_icon(m.file_attributes(), name),
        modified: m.last_write_time(),
        size: if folder { 0 } else { m.file_size() },
    };
    (facts, has(HIDDEN))
}

#[cfg(not(windows))]
fn facts(e: &std::fs::DirEntry, name: &[u16]) -> (Facts, bool) {
    let folder = e.path().is_dir();
    let facts = Facts {
        own_icon: has_own_icon(if folder { 0x10 } else { 0 }, name),
        size: e.metadata().map_or(0, |m| if folder { 0 } else { m.len() }),
        ..Facts::new(if folder { Kind::Folder } else { Kind::File })
    };
    (facts, false)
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

    fn by(l: &mut Listing, by: Column, descending: bool) -> Vec<String> {
        l.sort(Order { by, descending }, &mut |ext| match ext {
            Some(e) if e == w("jpg") || e == w("jpeg") => w("A picture"),
            Some(e) => e.to_vec(),
            None => vec![],
        });
        names(l)
    }

    #[test]
    fn sorts_by_any_column_with_folders_first() {
        let mut l = Listing::default();
        for (n, kind, modified, size) in [
            ("b.txt", Kind::File, 30, 5),
            ("a.jpeg", Kind::File, 10, 9),
            ("c.JPG", Kind::File, 20, 5),
            ("none", Kind::File, 40, 1),
            ("old", Kind::Folder, 1, 0),
            ("new", Kind::Folder, 99, 0),
        ] {
            let facts = Facts {
                modified,
                size,
                ..Facts::new(kind)
            };
            l.push(&w(n), facts);
        }
        let shown = l.clone();
        use Column::*;
        for (column, descending, expected) in [
            (
                Name,
                true,
                ["old", "new", "none", "c.JPG", "b.txt", "a.jpeg"],
            ),
            (
                Date,
                false,
                ["old", "new", "a.jpeg", "c.JPG", "b.txt", "none"],
            ),
            (
                Date,
                true,
                ["new", "old", "none", "b.txt", "c.JPG", "a.jpeg"],
            ),
            (
                Size,
                false,
                ["new", "old", "none", "b.txt", "c.JPG", "a.jpeg"],
            ),
            (
                Size,
                true,
                ["new", "old", "a.jpeg", "b.txt", "c.JPG", "none"],
            ),
            (
                Type,
                false,
                ["new", "old", "none", "a.jpeg", "c.JPG", "b.txt"],
            ),
            (
                Type,
                true,
                ["new", "old", "b.txt", "a.jpeg", "c.JPG", "none"],
            ),
        ] {
            assert_eq!(by(&mut l, column, descending), expected, "{column:?}");
        }
        // Sorting a copy leaves the one on screen alone.
        assert_eq!(shown.name(0), w("b.txt"));
    }

    #[test]
    fn clicking_a_column_twice_turns_it_around() {
        let o = Order::default().click(Column::Date);
        assert!(o.descending && !o.click(Column::Date).descending);
        assert!(!o.click(Column::Name).descending);
        assert!(Order::default().click(Column::Name).descending);
    }

    #[test]
    fn files_that_are_only_online_are_never_opened_for_an_icon() {
        let (file, folder) = (w("Setup.exe"), w("Pictures"));
        assert!(has_own_icon(0x20, &file) && !has_own_icon(0x20, &w("a.txt")));
        assert!(has_own_icon(0x11, &folder) && has_own_icon(0x14, &folder));
        assert!(!has_own_icon(0x10, &folder));
        for online in [0x1000, 0x4_0000, 0x40_0000] {
            assert!(!has_own_icon(0x20 | online, &file));
            assert!(!has_own_icon(0x11 | online, &folder));
        }
    }

    #[test]
    fn finds_the_longest_names() {
        let mut l = Listing::default();
        for n in [3, 9, 1, 7, 5] {
            l.push(&w(&"x".repeat(n)), Facts::new(Kind::File));
        }
        let mut two = l.longest(2);
        two.sort();
        assert_eq!(two, [1, 3]);
        assert_eq!(l.longest(99).len(), 5);
    }

    #[test]
    fn the_drive_a_folder_is_on() {
        let of = |p: &str| Location::Folder(p.into()).drive();
        assert_eq!(of(r"f:\photos"), Some('F'));
        assert_eq!(of(r"\\?\C:\x"), Some('C'));
        assert_eq!(of(r"\\nas\films"), None);
        assert_eq!(volume(r"f:\photos\a".as_ref()), "F");
        assert_eq!(volume(r"\\NAS\Films\a".as_ref()), r"nas\films");
        assert_eq!(Location::Drives.drive(), None);
    }

    #[test]
    fn extensions() {
        for (name, ext) in [
            ("a.tar.gz", "gz"),
            (".gitignore", ""),
            ("a.", ""),
            ("a", ""),
            ("", ""),
        ] {
            assert_eq!(extension(&w(name)), w(ext));
        }
        assert_eq!(last_part(&w(r"C:\a.b\c")), w("c"));
        assert_eq!(last_part(&w("c")), w("c"));
        assert!(carries_icon(&w("Setup.EXE")) && !carries_icon(&w("exe")));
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
            l.push(&w(n), Facts::new(k));
        }
        by(&mut l, Column::Name, false);
        assert_eq!(names(&l), ["apple", "Zoo", "photo2.jpg", "photo10.jpg"]);
        assert_eq!(l.find(&w("photo2.jpg")), Some(2));
    }

    #[test]
    fn reads_a_real_folder() {
        let dir = std::env::temp_dir().join(format!("fe-listing-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("è bello.txt"), "x").unwrap();
        let mut l = read_folder(&dir, false, || false).unwrap().unwrap();
        assert_eq!(l, read_folder(&dir, false, || false).unwrap().unwrap());
        by(&mut l, Column::Name, false);
        assert_eq!(l.facts(1).size, 1);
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
