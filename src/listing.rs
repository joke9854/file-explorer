//! Reading a folder into a compact list.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::details::{Details, Value};
use crate::groups::{self, Days, Label, Part};
use crate::marks::Marks;
use crate::sort;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// The page with the usual folders and the drives.
    Home,
    /// The list of drives, above every drive root.
    Drives,
    /// What was deleted, from all drives together.
    Bin,
    Folder(PathBuf),
}

impl Location {
    pub fn parent(&self) -> Option<Location> {
        match self {
            Location::Home | Location::Drives | Location::Bin => None,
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
            Location::Home | Location::Drives | Location::Bin => None,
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
    /// A file opened lately, below the favourites. Its name is a whole path as well.
    Recent,
    Drive,
    Folder,
    File,
}

impl Kind {
    /// Whether it opens in a program instead of in the app.
    pub fn is_file(self) -> bool {
        matches!(self, Kind::File | Kind::PinnedFile | Kind::Recent)
    }

    /// Whether it is on the Home page without being asked for.
    pub fn usual(self) -> bool {
        matches!(self, Kind::Place | Kind::Computer)
    }

    /// Whether it lies somewhere else and is only shown on the Home page.
    pub fn pinned(self) -> bool {
        self.favourite() || self == Kind::Recent
    }

    pub fn favourite(self) -> bool {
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
    /// Where something was found. Only results of a search have it.
    Folder,
    Created,
    /// Where a deleted file was, and when it was deleted. Only the Recycle Bin has them, and there `Facts::modified` is the latter.
    Where,
    Deleted,
    /// From here on they are in the files themselves, and have to be read from there: `details.rs`.
    Length,
    Pixels,
    Taken,
    Artist,
    Album,
    Title,
    /// How many pictures a second a film has.
    Rate,
}

impl Column {
    pub const COUNT: usize = 15;
    /// Those that are read from the files.
    pub const READ: [Column; 7] = [
        Column::Length,
        Column::Pixels,
        Column::Taken,
        Column::Artist,
        Column::Album,
        Column::Title,
        Column::Rate,
    ];

    pub fn is_read(self) -> bool {
        self as usize >= Column::Length as usize
    }
}

/// Where folders are among the files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dirs {
    #[default]
    First,
    Mixed,
    Last,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub by: Column,
    pub descending: bool,
    pub dirs: Dirs,
    /// What the files under one heading have in common.
    pub group: Option<Column>,
}

impl Order {
    /// Whether it needs what is in the files themselves.
    pub fn reads(self) -> bool {
        self.by.is_read() || self.group.is_some_and(Column::is_read)
    }

    /// The columns it goes by that are read from the files.
    pub fn read_columns(self) -> Vec<Column> {
        let both = [Some(self.by), self.group];
        both.into_iter().flatten().filter(|c| c.is_read()).collect()
    }

    /// The order to use for as long as the files were not read.
    pub fn unread(self) -> Order {
        let plain = Order {
            group: self.group.filter(|g| !g.is_read()),
            ..self
        };
        match self.by.is_read() {
            true => Order {
                by: Column::Name,
                descending: false,
                ..plain
            },
            false => plain,
        }
    }

    /// What clicking a column's title does: the same column again turns the order around.
    pub fn click(self, by: Column) -> Order {
        Order {
            by,
            descending: if self.by == by {
                !self.descending
            } else {
                // The newest and the largest are what people look for.
                groups::large_first(by)
            },
            ..self
        }
    }
}

/// What is known about an item besides its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub kind: Kind,
    /// It may have an icon of its own, so it cannot share the one of its type.
    pub own_icon: bool,
    /// It is only shown because someone asked for hidden files.
    pub hidden: bool,
    /// It carries the mark of files that belong to Windows.
    pub system: bool,
    /// In Windows' unit: 100 nanoseconds since 1601. Zero if unknown.
    pub modified: u64,
    /// The same for when it was made.
    pub created: u64,
    pub size: u64,
}

impl Facts {
    pub fn new(kind: Kind) -> Self {
        Facts {
            kind,
            own_icon: false,
            hidden: false,
            system: false,
            modified: 0,
            created: 0,
            size: 0,
        }
    }
}

/// Names share one buffer: a folder with 50,000 files needs two allocations, not 50,000.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    modified: u64,
    created: u64,
    size: u64,
    name_start: u32,
    name_len: u16,
    kind: Kind,
    marks: u8,
}

/// What `marks` of an entry says. Together they leave it at 32 bytes.
const OWN_ICON: u8 = 1;
const HIDDEN: u8 = 2;
const OF_SYSTEM: u8 = 4;

/// Cheap to copy: copies share their content, so a worker can sort one while another is shown.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Listing {
    names: Arc<Vec<u16>>,
    entries: Arc<Vec<Entry>>,
    /// Only for results of a search, which are from many folders. The names of one folder follow
    /// each other, so it is enough to know where they start, and an entry needs no more room.
    origins: Arc<Vec<Origin>>,
    /// The paths of those folders.
    paths: Arc<Vec<u16>>,
    /// Only for the Recycle Bin: where each deleted file is now, in the same way. There an origin is the whole path of where it was.
    bins: Arc<Vec<Origin>>,
    /// The groups, one after the other. There are none unless it was sorted that way.
    parts: Arc<Vec<Part>>,
}

/// From here on in the names, they are of items in this folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Origin {
    names_from: u32,
    path_start: u32,
    path_len: u16,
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

/// The folder in a path, without its last part.
pub fn folder_of(path: &[u16]) -> &[u16] {
    &path[..(path.len() - last_part(path).len()).saturating_sub(1)]
}

/// Gives the name people see for a type, from a folded extension; `None` means folders.
pub type TypeNames<'a> = &'a mut dyn FnMut(Option<&[u16]>) -> Vec<u16>;

/// What files are put in order by.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Sorting {
    Number(u64),
    Text(Vec<u16>),
}

impl Listing {
    pub fn push(&mut self, name: &[u16], facts: Facts) {
        let names = Arc::make_mut(&mut self.names);
        Arc::make_mut(&mut self.entries).push(Entry {
            modified: facts.modified,
            created: facts.created,
            size: facts.size,
            name_start: names.len() as u32,
            name_len: name.len() as u16,
            kind: facts.kind,
            marks: (facts.own_icon as u8 * OWN_ICON)
                | (facts.hidden as u8 * HIDDEN)
                | (facts.system as u8 * OF_SYSTEM),
        });
        names.extend_from_slice(name);
    }

    /// What is pushed next was found in this folder, a path from where the search began.
    pub fn start_folder(&mut self, path: &[u16]) {
        let origins = Arc::make_mut(&mut self.origins);
        let paths = Arc::make_mut(&mut self.paths);
        let names_from = self.names.len() as u32;
        // One in which nothing was found makes way for the next.
        if let Some(last) = origins.pop_if(|o| o.names_from == names_from) {
            paths.truncate(last.path_start as usize);
        }
        origins.push(Origin {
            names_from,
            path_start: paths.len() as u32,
            path_len: path.len() as u16,
        });
        paths.extend_from_slice(path);
    }

    /// Adds a deleted file or folder: the name it had, the folder it was in, and the whole path that it has now in the Recycle Bin.
    pub fn push_deleted(&mut self, name: &[u16], folder: &[u16], now: &[u16], facts: Facts) {
        let start = self.origins.last().map(|o| o.path_start as usize);
        let same = start.is_some_and(|s| {
            let last = self.origins[self.origins.len() - 1];
            &self.paths[s..s + last.path_len as usize] == folder
        });
        if !same {
            self.start_folder(folder);
        }
        let paths = Arc::make_mut(&mut self.paths);
        Arc::make_mut(&mut self.bins).push(Origin {
            names_from: self.names.len() as u32,
            path_start: paths.len() as u32,
            path_len: now.len() as u16,
        });
        paths.extend_from_slice(now);
        self.push(name, facts);
    }

    /// Whether these are deleted files, whose paths are not made of their names.
    pub fn is_bin(&self) -> bool {
        !self.bins.is_empty()
    }

    /// Adds more results behind the ones that are there.
    pub fn append(&mut self, more: &Listing) {
        // What comes later belongs anywhere in them.
        self.parts = Arc::default();
        let (names, paths) = (self.names.len() as u32, self.paths.len() as u32);
        Arc::make_mut(&mut self.names).extend_from_slice(&more.names);
        Arc::make_mut(&mut self.paths).extend_from_slice(&more.paths);
        Arc::make_mut(&mut self.entries).extend(more.entries.iter().map(|e| Entry {
            name_start: e.name_start + names,
            ..*e
        }));
        let moved = |o: &Origin| Origin {
            names_from: o.names_from + names,
            path_start: o.path_start + paths,
            ..*o
        };
        Arc::make_mut(&mut self.origins).extend(more.origins.iter().map(moved));
        Arc::make_mut(&mut self.bins).extend(more.bins.iter().map(moved));
    }

    /// How much memory it takes, about.
    pub fn bytes(&self) -> usize {
        size_of_val(&**self.names)
            + size_of_val(&**self.entries)
            + size_of_val(&**self.origins)
            + size_of_val(&**self.paths)
            + size_of_val(&**self.bins)
    }

    /// The items for which `keep` says yes. They share their names with this list.
    /// `None` if `cancelled` became true on the way.
    pub fn filter(
        &self,
        mut keep: impl FnMut(usize) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Listing> {
        let mut entries = Vec::new();
        let mut kept = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if i % 1024 == 0 && cancelled() {
                return None;
            }
            if keep(i) {
                entries.push(*e);
                if !self.parts.is_empty() {
                    kept.push(i as u32);
                }
            }
        }
        Some(Listing {
            entries: Arc::new(entries),
            parts: self.parts_with(&kept),
            ..self.clone()
        })
    }

    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The groups after only these items were kept. Those with nothing left are gone.
    fn parts_with(&self, kept: &[u32]) -> Arc<Vec<Part>> {
        let mut parts = Vec::new();
        let mut start = 0;
        for part in self.parts.iter() {
            let end = part.start + part.count;
            let count = kept[start..].partition_point(|&i| (i as usize) < end);
            if count > 0 {
                parts.push(Part {
                    start,
                    count,
                    ..part.clone()
                });
            }
            start += count;
        }
        Arc::new(parts)
    }

    /// The list without the items of these groups, whose headings stay.
    pub fn folded(&self, shut: &[Label]) -> Listing {
        let mut entries = Vec::with_capacity(self.len());
        let mut parts = Vec::with_capacity(self.parts.len());
        for part in self.parts.iter() {
            let folded = shut.contains(&part.label);
            parts.push(Part {
                start: entries.len(),
                folded,
                ..part.clone()
            });
            if !folded {
                entries.extend_from_slice(&self.entries[part.start..part.start + part.count]);
            }
        }
        Listing {
            entries: Arc::new(entries),
            parts: Arc::new(parts),
            ..self.clone()
        }
    }

    /// The same list after files were moved, renamed or deleted: `new` says what the path of an item
    /// has become, or `None` if it is gone, and answers nothing about those that stayed as they are.
    /// Everything keeps its place. `None` if nothing in the list has changed.
    #[allow(clippy::type_complexity)]
    pub fn remade(
        &self,
        mut new: impl FnMut(&[u16]) -> Option<Option<Vec<u16>>>,
    ) -> Option<Listing> {
        let answers: Vec<_> = (0..self.len()).map(|i| new(&self.path(i))).collect();
        if answers.iter().all(Option::is_none) {
            return None;
        }
        let kept: Vec<u32> = (0..self.len() as u32)
            .filter(|&i| answers[i as usize] != Some(None))
            .collect();
        if self.is_bin() {
            // What lies there never gets another name. It can only go, back to where it was or for good.
            let left = (0..self.len() as u32).filter(|&i| answers[i as usize].is_none());
            let parts = self.parts_with(&left.collect::<Vec<_>>());
            let stay = answers.iter().zip(self.entries.iter());
            let entries = stay.filter(|(answer, _)| answer.is_none()).map(|(_, e)| *e);
            return Some(Listing {
                entries: Arc::new(entries.collect()),
                parts,
                ..self.clone()
            });
        }
        let mut out = Listing {
            parts: self.parts_with(&kept),
            ..Listing::default()
        };
        let mut last = Vec::new();
        for (i, answer) in answers.into_iter().enumerate() {
            let path = match answer {
                Some(None) => continue,
                Some(Some(path)) => path,
                None => self.path(i).into_owned(),
            };
            let name = last_part(&path);
            let folder = &path[..(path.len() - name.len()).saturating_sub(1)];
            // On Home and This PC the names are whole paths.
            let (folder, name) = match self.origins.is_empty() {
                true => (&[][..], &path[..]),
                false => (folder, name),
            };
            if last != folder {
                out.start_folder(folder);
                last = folder.to_vec();
            }
            out.push(name, self.facts(i));
        }
        Some(out)
    }

    /// Sets or takes away the mark of hidden ones, and tells whether anything was different.
    pub fn mark_hidden(&mut self, hidden: bool, is: &dyn Fn(&[u16]) -> bool) -> bool {
        // What belongs to Windows is never changed.
        let other = |i: &usize| {
            let marks = self.entries[*i].marks;
            (marks & HIDDEN != 0) != hidden && marks & OF_SYSTEM == 0
        };
        let changed: Vec<usize> = (0..self.len())
            .filter(|i| other(i) && is(&self.path(*i)))
            .collect();
        if changed.is_empty() {
            return false;
        }
        let entries = Arc::make_mut(&mut self.entries);
        for i in changed {
            entries[i].marks ^= HIDDEN;
        }
        true
    }

    fn origin(&self, e: &Entry) -> &[u16] {
        self.path_in(&self.origins, e)
    }

    fn path_in(&self, all: &[Origin], e: &Entry) -> &[u16] {
        let after = all.partition_point(|o| o.names_from <= e.name_start);
        after.checked_sub(1).map_or(&[], |i| {
            let o = &all[i];
            &self.paths[o.path_start as usize..][..o.path_len as usize]
        })
    }

    /// The folder a result was found in, a path from where the search began. Empty for that
    /// folder itself, and for everything that is no result. In the Recycle Bin it is where a file was, empty if that is not known.
    pub fn folder(&self, i: usize) -> &[u16] {
        self.origin(&self.entries[i])
    }

    /// The path of an item from the folder that is shown: its name, unless it is a result. In the Recycle Bin it is the whole path of where
    /// it is now, which is not where it was, and no two have the same.
    pub fn path(&self, i: usize) -> Cow<'_, [u16]> {
        self.path_of(&self.entries[i])
    }

    fn path_of(&self, e: &Entry) -> Cow<'_, [u16]> {
        if self.is_bin() {
            return self.path_in(&self.bins, e).into();
        }
        let (folder, name) = (self.origin(e), self.name_of(e));
        if folder.is_empty() {
            name.into()
        } else {
            [folder, name].join(&(b'\\' as u16)).into()
        }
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
            own_icon: e.marks & OWN_ICON != 0,
            system: e.marks & OF_SYSTEM != 0,
            hidden: e.marks & HIDDEN != 0,
            modified: e.modified,
            created: e.created,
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
    /// then the favourites, and then recent files. Elsewhere everything is one group.
    pub fn groups(&self) -> [usize; 2] {
        let is = |test: fn(Kind) -> bool| self.entries.iter().take_while(move |e| test(e.kind));
        [
            is(Kind::usual).count(),
            is(|k| k.usual() || k.favourite()).count(),
        ]
    }

    /// Whether it is the Home page without any favourite.
    pub fn lacks_favourites(&self) -> bool {
        let [favourites, recent] = self.groups();
        favourites > 0 && favourites == recent
    }

    /// The item with this path from the folder that is shown.
    pub fn find(&self, path: &[u16]) -> Option<usize> {
        if self.is_bin() {
            return (0..self.len()).find(|&i| *self.path(i) == *path);
        }
        if self.origins.is_empty() {
            return (0..self.len()).find(|&i| self.name(i) == path);
        }
        let name = last_part(path);
        let folder = &path[..(path.len() - name.len()).saturating_sub(1)];
        (0..self.len()).find(|&i| self.name(i) == name && self.folder(i) == folder)
    }

    /// Where an item of another version of this list is now.
    pub fn find_from(&self, other: &Listing, i: usize) -> Option<usize> {
        if Arc::ptr_eq(&self.names, &other.names) {
            let start = other.entries[i].name_start;
            return self.entries.iter().position(|e| e.name_start == start);
        }
        self.find(&other.path(i))
    }

    /// Where these items of another version of this list are now. Those that are gone are left out.
    pub fn find_all(&self, other: &Listing, marks: &Marks) -> Marks {
        if marks.is_empty() {
            return Marks::default();
        }
        if Arc::ptr_eq(&self.names, &other.names) {
            let starts: HashSet<u32> = marks.iter().map(|i| other.entries[i].name_start).collect();
            let entries = self.entries.iter().enumerate();
            let there = entries.filter(|(_, e)| starts.contains(&e.name_start));
            return there.map(|(i, _)| i).collect();
        }
        let paths: HashSet<Cow<[u16]>> = marks.iter().map(|i| other.path(i)).collect();
        let there = (0..self.len()).filter(|&i| paths.contains(&self.path(i)));
        there.collect()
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

    /// Folders are where `order.dirs` says, whatever the rest; equal items are ordered by name, in the way a
    /// person would expect.
    /// `days` says what is today, for groups by date, and `details` what was read from the files. Those that say nothing about
    /// what they are ordered by come last, whichever way the others go.
    pub fn sort(
        &mut self,
        order: Order,
        type_names: TypeNames,
        days: &dyn Fn() -> Days,
        details: &Details,
    ) {
        let mut keys = Vec::with_capacity(self.names.len());
        sort::fold_into(&self.names, &mut keys);
        let key = |e: &Entry| &keys[e.name_start as usize..][..e.name_len as usize];
        let by_type = [Some(order.by), order.group].contains(&Some(Column::Type));
        let types = match by_type {
            true => self.type_ranks(&key, type_names),
            false => HashMap::new(),
        };
        let days = match order.group {
            Some(Column::Date | Column::Created | Column::Deleted) => days(),
            Some(Column::Taken) => days().by_the_clock(),
            _ => Days::default(),
        };
        let read = |column: Column| match column.is_read() {
            true => self.read_ranks(column, details),
            false => HashMap::new(),
        };
        let (said, said_by_group) = (read(order.by), order.group.map(read).unwrap_or_default());
        let of_group = |e: &Entry| said_by_group.get(&e.name_start).copied();
        // Of the group it is in, while the rest is put in order.
        let mut labels: HashMap<u32, Label> = HashMap::new();
        if let Some(by) = order.group.filter(|g| g.is_read()) {
            for e in self.entries.iter() {
                if said_by_group.contains_key(&e.name_start) {
                    let value = details.value(&self.path_of(e), by);
                    labels.insert(e.name_start, Label::of_value(by, value, &days));
                }
            }
        }
        let rank = |e: &Entry| match e.kind {
            Kind::File => types.get(extension(key(e))).copied(),
            _ => None,
        };
        // The place of a group among the others, which is also what tells two of them apart.
        let place = |e: &Entry| -> (i8, Option<Label>, Option<usize>) {
            let file = e.kind == Kind::File;
            let folders = || (groups::folders_at(order.dirs), Some(Label::Folders), None);
            match order.group {
                None | Some(Column::Folder | Column::Where) => (0, None, None),
                Some(Column::Name) => (0, Some(Label::of_name(key(e))), None),
                Some(Column::Date | Column::Deleted) => (0, Some(days.of(e.modified)), None),
                Some(Column::Size | Column::Type) if !file => folders(),
                Some(Column::Size) => (0, Some(Label::of_size(e.size)), None),
                Some(Column::Type) => (0, None, rank(e)),
                Some(Column::Created) => (0, Some(days.of(e.created)), None),
                Some(_) if !file => folders(),
                // After everything else, also after the folders.
                Some(_) if of_group(e).is_none() => (2, Some(Label::Unknown), None),
                Some(Column::Artist | Column::Album | Column::Rate) => (0, None, of_group(e)),
                Some(_) => (0, labels.get(&e.name_start).cloned(), None),
            }
        };
        let backwards = groups::reversed(order);
        let grouped = order
            .group
            .is_some_and(|g| !matches!(g, Column::Folder | Column::Where));
        let by_group = |a: &Entry, b: &Entry| {
            if !grouped {
                return Ordering::Equal;
            }
            let (a, b) = (place(a), place(b));
            let among = (&a.1, a.2).cmp(&(&b.1, b.2));
            let among = if backwards { among.reverse() } else { among };
            a.0.cmp(&b.0).then(among)
        };
        // Copies the entries only if someone else still shows them.
        let mut entries = std::mem::take(&mut self.entries);
        Arc::make_mut(&mut entries).sort_unstable_by(|a, b| {
            let by_name =
                || sort::natural(key(a), key(b)).then_with(|| self.name_of(a).cmp(self.name_of(b)));
            let chosen = match order.by {
                Column::Name => by_name(),
                Column::Date | Column::Deleted => a.modified.cmp(&b.modified),
                Column::Type => rank(a).cmp(&rank(b)),
                Column::Size => a.size.cmp(&b.size),
                Column::Folder => self.origin(a).cmp(self.origin(b)),
                Column::Where => {
                    let folded = |e| self.origin(e).iter().map(|&c| sort::fold(c));
                    folded(a).cmp(folded(b))
                }
                Column::Created => a.created.cmp(&b.created),
                _ => match (said.get(&a.name_start), said.get(&b.name_start)) {
                    (Some(a), Some(b)) => a.cmp(b),
                    // Turned around with the others, they are last either way.
                    (a, b) if order.descending => a.is_some().cmp(&b.is_some()),
                    (a, b) => b.is_some().cmp(&a.is_some()),
                },
            };
            let folders = (a.kind == Kind::File).cmp(&(b.kind == Kind::File));
            let folders = match order.dirs {
                Dirs::First => folders,
                Dirs::Mixed => Ordering::Equal,
                Dirs::Last => folders.reverse(),
            };
            by_group(a, b)
                .then(folders)
                .then(if order.descending {
                    chosen.reverse()
                } else {
                    chosen
                })
                .then_with(|| match order.by {
                    Column::Name => Ordering::Equal,
                    _ => by_name(),
                })
                // The same name in several folders.
                .then_with(|| self.origin(a).cmp(self.origin(b)))
        });
        let mut parts: Vec<Part> = Vec::new();
        let mut last = None;
        for (i, e) in entries.iter().enumerate().filter(|_| grouped) {
            let now = Some(place(e));
            if now != last {
                let label = match (&now, e.kind) {
                    (Some((_, Some(label), _)), _) => label.clone(),
                    _ if order.group.is_some_and(Column::is_read) => {
                        labels.get(&e.name_start).cloned().unwrap_or(Label::Unknown)
                    }
                    _ => Label::Type(type_names(Some(extension(key(e)))).into()),
                };
                parts.push(Part {
                    label,
                    start: i,
                    count: 0,
                    folded: false,
                });
                last = now;
            }
            if let Some(part) = parts.last_mut() {
                part.count += 1;
            }
        }
        self.parts = Arc::new(parts);
        self.entries = entries;
    }

    /// The place of each file when all are in order by what they say, by where its name starts. Those that say the same have the
    /// same place, and those that say nothing have none.
    fn read_ranks(&self, column: Column, details: &Details) -> HashMap<u32, usize> {
        let mut said: Vec<(Sorting, u32)> = Vec::new();
        for e in self.entries.iter().filter(|e| e.kind == Kind::File) {
            let key = match details.value(&self.path_of(e), column) {
                Some(Value::Number(n)) => Sorting::Number(n),
                Some(Value::Text(text)) => {
                    let mut folded = Vec::new();
                    sort::fold_into(text, &mut folded);
                    Sorting::Text(folded)
                }
                None => continue,
            };
            said.push((key, e.name_start));
        }
        said.sort_unstable_by(|a, b| match (&a.0, &b.0) {
            (Sorting::Text(a), Sorting::Text(b)) => sort::natural(a, b).then_with(|| a.cmp(b)),
            (a, b) => a.cmp(b),
        });
        let mut rank = 0;
        let mut ranks = HashMap::with_capacity(said.len());
        for i in 0..said.len() {
            rank += (i > 0 && said[i].0 != said[i - 1].0) as usize;
            ranks.insert(said[i].1, rank);
        }
        ranks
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

    pub fn shrink(&mut self) {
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
        let facts = facts(&entry, &name);
        if !facts.hidden || show_hidden {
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

const SYSTEM: u32 = 0x4;

/// Whether to ask Windows for the icon of this very item, which opens it.
pub fn has_own_icon(attributes: u32, name: &[u16]) -> bool {
    const READ_ONLY: u32 = 0x1;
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

/// What Windows says about an item in the list of a folder.
/// `times` are those of the last change and of when it was made.
pub fn facts_from(attributes: u32, times: (u64, u64), size: u64, name: &[u16]) -> Facts {
    const DIRECTORY: u32 = 0x10;
    let folder = attributes & DIRECTORY != 0;
    Facts {
        kind: if folder { Kind::Folder } else { Kind::File },
        own_icon: has_own_icon(attributes, name),
        hidden: hidden(attributes),
        system: attributes & SYSTEM != 0,
        modified: times.0,
        created: times.1,
        size: if folder { 0 } else { size },
    }
}

/// Whether someone has to ask for it to be shown.
pub fn hidden(attributes: u32) -> bool {
    attributes & 0x2 != 0
}

#[cfg(windows)]
fn facts(e: &std::fs::DirEntry, name: &[u16]) -> Facts {
    use std::os::windows::fs::MetadataExt;
    // On Windows this comes with the listing and costs no extra disk access.
    let Ok(m) = e.metadata() else {
        return Facts::new(Kind::File);
    };
    let attributes = m.file_attributes();
    let times = (m.last_write_time(), m.creation_time());
    facts_from(attributes, times, m.file_size(), name)
}

#[cfg(not(windows))]
fn facts(e: &std::fs::DirEntry, name: &[u16]) -> Facts {
    let folder = e.path().is_dir();
    Facts {
        own_icon: has_own_icon(if folder { 0x10 } else { 0 }, name),
        size: e.metadata().map_or(0, |m| if folder { 0 } else { m.len() }),
        ..Facts::new(if folder { Kind::Folder } else { Kind::File })
    }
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
        let order = Order {
            by,
            descending,
            ..Order::default()
        };
        l.sort(
            order,
            &mut |ext| match ext {
                Some(e) if e == w("jpg") || e == w("jpeg") => w("A picture"),
                Some(e) => e.to_vec(),
                None => vec![],
            },
            &Days::default,
            &Details::default(),
        );
        names(l)
    }

    #[test]
    fn deleted_files_have_their_old_names_and_real_paths() {
        let mut l = Listing::default();
        let now = |n: &str| w(&format!(r"C:\$Recycle.Bin\S-1-5-21-1\{n}"));
        for (name, folder, n, modified) in [
            ("a.jpg", r"C:\Photos", "$RBBB.jpg", 20),
            ("a.jpg", r"D:\Work", "$RAAA.jpg", 30),
            ("$RCCC", "", "$RCCC", 10),
        ] {
            let facts = facts_from(0, (modified, 0), 1, &w(name));
            l.push_deleted(&w(name), &w(folder), &now(n), facts);
        }
        assert_eq!(
            by(&mut l, Column::Deleted, true),
            ["a.jpg", "a.jpg", "$RCCC"]
        );
        assert_eq!(l.path(0), now("$RAAA.jpg"));
        assert_eq!(l.folder(0), w(r"D:\Work"));
        assert!(l.path(2) == now("$RCCC") && l.folder(2).is_empty());
        by(&mut l, Column::Where, false);
        assert_eq!(l.path(1), now("$RBBB.jpg"));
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
        for (dirs, expected) in [
            (
                Dirs::Mixed,
                ["new", "none", "b.txt", "c.JPG", "a.jpeg", "old"],
            ),
            (
                Dirs::Last,
                ["none", "b.txt", "c.JPG", "a.jpeg", "new", "old"],
            ),
        ] {
            let order = Order {
                by: Date,
                descending: true,
                dirs,
                group: None,
            };
            l.sort(order, &mut |_| vec![], &Days::default, &Details::default());
            assert_eq!(names(&l), expected, "{dirs:?}");
        }
        // Sorting a copy leaves the one on screen alone.
        assert_eq!(shown.name(0), w("b.txt"));
    }

    #[test]
    fn groups_have_headings_and_can_be_folded() {
        let mut l = Listing::default();
        for (n, kind, size) in [
            ("b.txt", Kind::File, 5),
            ("a.jpeg", Kind::File, 9 << 20),
            ("Be.jpg", Kind::File, 0),
            ("12.txt", Kind::File, 1),
            ("beta", Kind::Folder, 0),
        ] {
            let facts = Facts {
                size,
                ..Facts::new(kind)
            };
            l.push(&w(n), facts);
        }
        let mut sorted = |by, descending, group, dirs| {
            let order = Order {
                by,
                descending,
                dirs,
                group: Some(group),
            };
            l.sort(
                order,
                &mut |e| e.map_or(vec![], <[u16]>::to_vec),
                &Days::default,
                &Details::default(),
            );
            let parts = l.parts().iter();
            let heads: Vec<_> = parts.map(|p| (p.label.clone(), p.start, p.count)).collect();
            (names(&l), heads, l.clone())
        };
        let b = Label::Letter(b'b' as u16);
        let (all, heads, list) = sorted(Column::Name, false, Column::Name, Dirs::First);
        assert_eq!(all, ["12.txt", "a.jpeg", "beta", "b.txt", "Be.jpg"]);
        assert_eq!(heads[0], (Label::Digits, 0, 1));
        assert_eq!(heads[2], (b.clone(), 2, 3));

        // Files of a folded group are gone, its heading is not.
        let less = list.folded(&[Label::Letter(b'a' as u16)]);
        assert_eq!(names(&less), ["12.txt", "beta", "b.txt", "Be.jpg"]);
        let parts: Vec<_> = less
            .parts()
            .iter()
            .map(|p| (p.start, p.count, p.folded))
            .collect();
        assert_eq!(parts, [(0, 1, false), (1, 1, true), (1, 3, false)]);

        // Folders have no size. They are where the settings want them.
        let (all, heads, _) = sorted(Column::Name, false, Column::Size, Dirs::First);
        assert_eq!(all[0], "beta");
        assert_eq!(heads[0].0, Label::Folders);
        assert_eq!(heads.iter().map(|h| h.2).sum::<usize>(), 5);
        let (all, heads, _) = sorted(Column::Size, false, Column::Size, Dirs::Last);
        assert_eq!(all, ["Be.jpg", "12.txt", "b.txt", "a.jpeg", "beta"]);
        assert_eq!(heads.last().unwrap().0, Label::Folders);
        let (all, ..) = sorted(Column::Size, true, Column::Size, Dirs::Last);
        assert_eq!(all, ["a.jpeg", "b.txt", "12.txt", "Be.jpg", "beta"]);
    }

    #[test]
    fn files_go_by_what_they_say() {
        use crate::messages::Detail;
        let mut l = Listing::default();
        let mut d = Details::default();
        for (n, artist, seconds) in [
            ("1.mp3", "mina", 200.0),
            ("2.mp3", "", 0.0),
            ("3.mp3", "Lucio", 30.0),
            ("4.mp3", "Mina", 30.0),
            ("5.txt", "", 0.0),
        ] {
            l.push(&w(n), Facts::new(Kind::File));
            let artist = w(artist);
            let said = Detail {
                artist,
                seconds,
                ..Detail::default()
            };
            d.put(&w(n), (0, 0), &said);
        }
        l.push(&w("sub"), Facts::new(Kind::Folder));
        let mut sorted = |by, descending, group| {
            let order = Order {
                by,
                descending,
                group,
                ..Order::default()
            };
            l.sort(order, &mut |_| vec![], &Days::default, &d);
            let parts = l.parts().iter().map(|p| (p.label.text(), p.count));
            (names(&l), parts.collect::<Vec<_>>())
        };
        use Column::*;
        let (all, _) = sorted(Length, false, None);
        assert_eq!(all, ["sub", "3.mp3", "4.mp3", "1.mp3", "2.mp3", "5.txt"]);
        // Those that say nothing are last this way too.
        let (all, _) = sorted(Length, true, None);
        assert_eq!(all, ["sub", "1.mp3", "3.mp3", "4.mp3", "2.mp3", "5.txt"]);
        for descending in [false, true] {
            let (all, parts) = sorted(Artist, descending, Some(Artist));
            assert_eq!(all[4..], ["2.mp3", "5.txt"], "{all:?}");
            let counts: Vec<_> = parts.iter().map(|p| p.1).collect();
            let expected = if descending {
                [1, 2, 1, 2]
            } else {
                [1, 1, 2, 2]
            };
            assert_eq!(counts, expected, "{parts:?}");
            assert_eq!(parts[1 + !descending as usize].0.to_lowercase(), "mina");
        }
        let (_, parts) = sorted(Name, false, Some(Length));
        assert_eq!(parts.len(), 4);
        assert_eq!((parts[1].1, parts[2].1), (1, 2));

        let order = Order {
            by: Length,
            descending: true,
            group: Some(Size),
            ..Order::default()
        };
        assert!(order.reads() && !order.unread().reads());
        assert_eq!(
            (order.unread().by, order.unread().group),
            (Name, Some(Size))
        );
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
    fn results_know_their_folder() {
        let found = |parts: &[(&str, &[&str])]| {
            let mut l = Listing::default();
            for (folder, names) in parts {
                l.start_folder(&w(folder));
                for n in *names {
                    l.push(&w(n), Facts::new(Kind::File));
                }
            }
            l
        };
        let paths = |l: &Listing| -> Vec<String> {
            let path = |i| String::from_utf16_lossy(&l.path(i));
            (0..l.len()).map(path).collect()
        };
        let mut l = found(&[("", &["b", "a"]), ("none", &[]), (r"x\y", &["b"])]);
        assert_eq!((l.origins.len(), l.paths.len()), (2, 3));
        l.append(&found(&[("a", &["b"]), (r"x\y", &["c"])]));
        assert_eq!(paths(&l), ["b", "a", r"x\y\b", r"a\b", r"x\y\c"]);

        let before = l.clone();
        by(&mut l, Column::Name, false);
        assert_eq!(paths(&l), ["a", "b", r"a\b", r"x\y\b", r"x\y\c"]);
        by(&mut l, Column::Folder, false);
        assert_eq!(paths(&l), ["a", "b", r"a\b", r"x\y\b", r"x\y\c"]);
        assert_eq!(l.find(&w(r"x\y\b")), Some(3));
        assert_eq!(l.find(&w("b")), Some(1));
        assert_eq!(l.find(&w(r"y\b")), None);

        // Sorted, filtered, or found again: it is the same item.
        assert_eq!(l.find_from(&before, 4), Some(4));
        assert_eq!(before.find_from(&l, 3), Some(2));
        let bs = l.filter(|i| l.name(i) == w("b"), || false).unwrap();
        assert_eq!(paths(&bs), ["b", r"a\b", r"x\y\b"]);
        assert_eq!((bs.find_from(&l, 3), bs.find_from(&l, 0)), (Some(2), None));
        let again = found(&[(r"x\y", &["b"])]);
        assert_eq!(again.find_from(&l, 3), Some(0));
        assert!(l.filter(|_| true, || true).is_none());
        assert!(l.bytes() >= 5 * 32);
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
    fn hidden_ones_are_noted() {
        let mut l = Listing::default();
        for n in ["a", "b"] {
            l.push(&w(n), Facts::new(Kind::Folder));
        }
        let before = l.clone();
        let is_b = |n: &[u16]| n == w("b");
        assert!(l.mark_hidden(true, &is_b) && !l.mark_hidden(true, &is_b));
        assert!(!l.facts(0).hidden && l.facts(1).hidden && !before.facts(1).hidden);
        assert!(l.mark_hidden(false, &|_| true));
        assert_eq!(l, before);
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

    #[test]
    fn follows_what_was_done_to_files() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let mut list = Listing::default();
        for (folder, name) in [("", "a"), ("", "x"), ("x", "b"), ("x", "gone"), ("y", "c")] {
            list.start_folder(&w(folder));
            list.push(&w(name), Facts::new(Kind::File));
        }
        assert!(list.remade(|_| None).is_none());
        let new = list.remade(|path| match String::from_utf16_lossy(path).as_str() {
            "x" => Some(Some(w("new"))),
            r"x\b" => Some(Some(w(r"new\b"))),
            r"x\gone" => Some(None),
            _ => None,
        });
        let new = new.unwrap();
        let paths: Vec<_> = (0..new.len()).map(|i| new.path(i).into_owned()).collect();
        assert_eq!(paths, [w("a"), w("new"), w(r"new\b"), w(r"y\c")]);
    }
}
