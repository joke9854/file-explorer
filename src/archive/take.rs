//! Taking things out of an archive: from a list and a stream, or one after the other as they come. Here is looked at
//! what everything is, whether it is whole and whether there is room.

use std::io::Read;

use super::names::Namer;
use super::{Fault, Result, Time};

/// Where the contents go. Paths are below the folder for them, with `\` between the names, and always new ones.
pub trait Sink {
    fn folder(&mut self, path: &str) -> Result<()>;
    /// Starts a file. What is written next is for it, until `end`.
    fn file(&mut self, path: &str) -> Result<()>;
    fn write(&mut self, bytes: &[u8]) -> Result<()>;
    fn end(&mut self, time: Time) -> Result<()>;
    /// Whether there is room for so many more bytes in so many files.
    fn room(&mut self, bytes: u64, files: u64) -> Result<()>;
}

/// One thing in an archive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub path: String,
    pub folder: bool,
    /// A link to somewhere else, or anything else that is no ordinary file. It is left out.
    pub link: bool,
    pub size: Option<u64>,
    pub crc: Option<u32>,
    pub time: Time,
    pub locked: bool,
}

/// What came of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub files: u64,
    pub folders: u64,
    /// Links that were left out.
    pub links: u64,
    /// Left out because their path leads out of the folder or is too long.
    pub outside: u64,
    /// Have another name than in the archive.
    pub renamed: u64,
}

impl Count {
    pub fn add(&mut self, other: Count) {
        self.files += other.files;
        self.folders += other.folders;
        self.links += other.links;
        self.outside += other.outside;
        self.renamed += other.renamed;
    }
}

/// More than this in one archive is not made for people, and its list alone would fill the memory.
pub const MOST: usize = 3_000_000;

pub struct Take<'a> {
    sink: &'a mut dyn Sink,
    /// Told how many bytes are done, and stops everything when it says so.
    told: &'a mut dyn FnMut(u64) -> Result<()>,
    namer: Namer,
    count: Count,
    done: u64,
    buffer: Vec<u8>,
}

impl<'a> Take<'a> {
    pub fn new(sink: &'a mut dyn Sink, told: &'a mut dyn FnMut(u64) -> Result<()>) -> Take<'a> {
        Take {
            sink,
            told,
            namer: Namer::default(),
            count: Count::default(),
            done: 0,
            buffer: vec![0; 256 << 10],
        }
    }

    pub fn count(&self) -> Count {
        Count {
            renamed: self.namer.renamed,
            ..self.count
        }
    }

    /// Looks at the whole list before anything is written. Returns how many bytes there are.
    pub fn check(&mut self, all: &[Entry]) -> Result<u64> {
        if all.is_empty() {
            return Err(Fault::Empty);
        }
        if all.iter().any(|e| e.locked) {
            return Err(Fault::Password);
        }
        let files = || all.iter().filter(|e| !e.folder && !e.link);
        let sizes = files().filter_map(|e| e.size);
        let bytes = sizes.fold(0, u64::saturating_add);
        self.sink.room(bytes, files().count() as u64)?;
        Ok(bytes)
    }

    /// Everything of an archive as one stream, in the order of its list.
    pub fn cut(&mut self, from: &mut dyn Read, all: &[Entry]) -> Result<()> {
        for entry in all {
            self.one(entry, from)?;
        }
        // What nobody spoke of does not belong there, and the places before may be wrong too.
        match read(from, &mut self.buffer[..1])? {
            0 => Ok(()),
            _ => Err(Fault::Damaged),
        }
    }

    /// The next thing, with its contents at the start of `from`.
    pub fn one(&mut self, entry: &Entry, from: &mut dyn Read) -> Result<()> {
        if self.count.files + self.count.folders + self.count.links > MOST as u64 {
            return Err(Fault::Memory);
        }
        (self.told)(self.done)?;
        if entry.locked {
            return Err(Fault::Password);
        }
        let mut made = Ok(());
        let sink = &mut *self.sink;
        let folders = &mut self.count.folders;
        let mut new = |path: &str| {
            if made.is_ok() {
                made = sink.folder(path);
                *folders += 1;
            }
        };
        let place = if entry.link {
            self.count.links += 1;
            None
        } else if entry.folder {
            if !self.namer.folder(&entry.path, &mut new) {
                self.count.outside += 1;
            }
            None
        } else {
            let place = self.namer.file(&entry.path, &mut new);
            match place {
                Some(_) => self.count.files += 1,
                None => self.count.outside += 1,
            }
            place
        };
        made?;
        if entry.folder {
            return Ok(());
        }
        if let Some(path) = &place {
            self.sink.file(path)?;
        }
        self.contents(entry, from, place.is_some())?;
        match place {
            Some(_) => self.sink.end(entry.time),
            None => Ok(()),
        }
    }

    fn contents(&mut self, entry: &Entry, from: &mut dyn Read, keep: bool) -> Result<()> {
        let mut left = entry.size.unwrap_or(u64::MAX);
        let mut crc = crc32fast::Hasher::new();
        let mut unasked = 0;
        while left > 0 {
            let most = self.buffer.len().min(left.try_into().unwrap_or(usize::MAX));
            let n = read(from, &mut self.buffer[..most])?;
            if n == 0 {
                match entry.size {
                    None => break,
                    Some(_) => return Err(Fault::Damaged),
                }
            }
            left -= n as u64;
            self.done += n as u64;
            crc.update(&self.buffer[..n]);
            if keep {
                self.sink.write(&self.buffer[..n])?;
            }
            (self.told)(self.done)?;
            unasked += n as u64;
            // Others write to the drive too, and nobody knows the size of everything before.
            if unasked >= STEP {
                unasked = 0;
                self.sink
                    .room(if entry.size.is_some() { left } else { STEP }, 1)?;
            }
        }
        match entry.crc {
            Some(wanted) if wanted != crc.finalize() => Err(Fault::Damaged),
            _ => Ok(()),
        }
    }
}

/// Reading from an archive fails when it is damaged. If it is the drive, the words of Windows say more.
pub fn read(from: &mut dyn Read, buffer: &mut [u8]) -> Result<usize> {
    loop {
        match from.read(buffer) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            other => return other.map_err(damaged),
        }
    }
}

pub fn damaged(e: std::io::Error) -> Fault {
    match e.raw_os_error() {
        Some(_) => Fault::Other(e.to_string()),
        None => Fault::Damaged,
    }
}

/// After so many bytes the room is looked at again. Few enough that a small drive does not get full in between.
const STEP: u64 = 8 << 20;

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Keeps all in memory.
    #[derive(Default)]
    pub struct Kept {
        pub folders: Vec<String>,
        pub files: Vec<(String, Vec<u8>, Time)>,
        pub free: Option<u64>,
        pub open: Option<(String, Vec<u8>)>,
    }

    impl Sink for Kept {
        fn folder(&mut self, path: &str) -> Result<()> {
            self.folders.push(path.into());
            Ok(())
        }

        fn file(&mut self, path: &str) -> Result<()> {
            assert!(self.open.is_none());
            self.open = Some((path.into(), Vec::new()));
            Ok(())
        }

        fn write(&mut self, bytes: &[u8]) -> Result<()> {
            self.open.as_mut().unwrap().1.extend(bytes);
            Ok(())
        }

        fn end(&mut self, time: Time) -> Result<()> {
            let (path, bytes) = self.open.take().unwrap();
            self.files.push((path, bytes, time));
            Ok(())
        }

        fn room(&mut self, bytes: u64, _: u64) -> Result<()> {
            match self.free {
                Some(free) if bytes > free => Err(Fault::NoRoom),
                _ => Ok(()),
            }
        }
    }

    pub fn take(
        kept: &mut Kept,
        what: impl FnOnce(&mut Take) -> Result<()>,
    ) -> (Result<()>, Count) {
        let mut told = |_| Ok(());
        let mut take = Take::new(kept, &mut told);
        let result = what(&mut take);
        (result, take.count())
    }

    fn entry(path: &str, size: u64, crc: Option<u32>) -> Entry {
        Entry {
            path: path.into(),
            size: Some(size),
            crc,
            ..Entry::default()
        }
    }

    #[test]
    fn a_stream_is_cut_as_the_list_says() {
        let folder = Entry {
            folder: true,
            ..entry("d", 0, None)
        };
        let link = Entry {
            link: true,
            ..entry("link", 3, None)
        };
        let abc = crc32fast::hash(b"abc");
        let all = [
            folder,
            entry("a", 3, Some(abc)),
            link,
            entry("../x", 2, None),
            entry("d/b", 0, Some(0)),
            entry("A", 1, None),
        ];
        let mut kept = Kept::default();
        let (result, count) = take(&mut kept, |t| t.cut(&mut &b"abclnkxxz"[..], &all));
        assert_eq!(result, Ok(()));
        let files: Vec<_> = kept.files.iter().map(|f| (&*f.0, &*f.1)).collect();
        assert_eq!(
            files,
            [("a", &b"abc"[..]), (r"d\b", &b""[..]), ("A (2)", &b"z"[..])]
        );
        assert_eq!(kept.folders, ["d"]);
        let wanted = Count {
            files: 3,
            folders: 1,
            links: 1,
            outside: 1,
            renamed: 1,
        };
        assert_eq!(count, wanted);
    }

    #[test]
    fn what_does_not_match_the_list_is_damaged() {
        let abc = crc32fast::hash(b"abc");
        for stream in ["ab", "abd", "abcd", ""] {
            let all = [entry("a", 3, Some(abc))];
            let result = take(&mut Kept::default(), |t| {
                t.cut(&mut stream.as_bytes(), &all)
            });
            assert_eq!(result.0, Err(Fault::Damaged), "{stream}");
        }
    }

    #[test]
    fn the_list_is_looked_at_first() {
        let mut kept = Kept {
            free: Some(100),
            ..Kept::default()
        };
        let check = |all: &[Entry], kept: &mut Kept| {
            let mut bytes = 0;
            let result = take(kept, |t| t.check(all).map(|b| bytes = b)).0;
            result.map(|()| bytes)
        };
        let two = [entry("a", 60, None), entry("b", 40, None)];
        assert_eq!(check(&two, &mut kept), Ok(100));
        let huge = [entry("a", u64::MAX, None), entry("b", 40, None)];
        assert_eq!(check(&huge, &mut kept), Err(Fault::NoRoom));
        assert_eq!(check(&[], &mut kept), Err(Fault::Empty));
        let locked = Entry {
            locked: true,
            ..entry("a", 1, None)
        };
        assert_eq!(check(&[locked], &mut kept), Err(Fault::Password));
    }

    #[test]
    fn it_stops_when_it_is_told_to() {
        let mut kept = Kept::default();
        let mut told = |done| match done {
            0 => Ok(()),
            _ => Err(Fault::Stopped),
        };
        let mut take = Take::new(&mut kept, &mut told);
        let all = [entry("a", 1 << 20, None)];
        let result = take.cut(&mut std::io::repeat(7), &all);
        assert_eq!(result, Err(Fault::Stopped));
    }
}
