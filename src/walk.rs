//! Looking through a folder and everything below it, with a few threads.
//!
//! How a folder is read is up to a `Reader`, so this can be tested without Windows.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::format::grouped;
use crate::listing::{Facts, Listing};
use crate::query::{Query, Scratch};

/// More results than this are of no use to anyone, and take too much memory.
pub const MOST_BYTES: usize = 16 << 20;
/// Results are looked for this often until there are some, and then a little less often.
const FIRST: Duration = Duration::from_millis(60);
const AGAIN: Duration = Duration::from_millis(150);
/// With more folders waiting than this, the deepest go first, so that they do not pile up.
const MANY: usize = 20_000;
/// Results of one folder are handed over in portions, in case it is huge or slow.
const PORTION: usize = 1000;

/// Whether to look inside an item as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Below {
    /// It is a file, or only leads to another place, so that one could go round in circles.
    No,
    Yes,
    /// Reading this folder would fetch it from the internet.
    Online,
}

pub trait Reader: Sync {
    /// Called once on every thread before it reads.
    fn begin(&self) {}

    /// Reads the folder at this path from where the search began, and calls `each` for what is in
    /// it until that returns false.
    fn read(
        &self,
        folder: &[u16],
        each: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
    ) -> io::Result<()>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Folders looked through.
    pub folders: usize,
    /// Those that could not be read, and those left out because they exist only online.
    pub unreadable: usize,
    pub online: usize,
}

#[derive(Clone, Debug)]
pub enum End {
    Complete,
    /// There were too many results.
    Full,
    /// Someone stopped it.
    Stopped,
    /// The very first folder could not be read.
    Failed(Arc<io::Error>),
}

/// What was found since the last time.
pub struct Part {
    pub items: Listing,
    pub counts: Counts,
    pub end: Option<End>,
}

/// Folders waiting to be read that are in the same folder. Together they take little more room than
/// their names.
struct Batch {
    parent: Arc<[u16]>,
    names: Vec<u16>,
    ends: Vec<u32>,
    /// The next one.
    at: usize,
}

impl Batch {
    fn next(&mut self) -> Vec<u16> {
        let start = match self.at {
            0 => 0,
            n => self.ends[n - 1] as usize,
        };
        let name = &self.names[start..self.ends[self.at] as usize];
        self.at += 1;
        if self.parent.is_empty() {
            return name.to_vec();
        }
        [&self.parent, name].join(&(b'\\' as u16))
    }

    fn is_done(&self) -> bool {
        self.at == self.ends.len()
    }
}

#[derive(Default)]
struct State {
    batches: VecDeque<Batch>,
    waiting: usize,
    /// How many folders are being read.
    busy: usize,
    found: Listing,
    /// Of everything found, also what was handed on already.
    bytes: usize,
    counts: Counts,
    failed: Option<io::Error>,
    /// Threads that have ended.
    ended: usize,
}

struct Shared {
    state: Mutex<State>,
    /// There is more to read, or nothing any more.
    more: Condvar,
    /// The last thread has ended.
    end: Condvar,
    full: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// The next folder. Waits while others may still find more of them.
    fn next(&self, stopped: &(dyn Fn() -> bool + Sync)) -> Option<Vec<u16>> {
        let mut s = self.lock();
        loop {
            if stopped() || self.full.load(Ordering::Relaxed) {
                return None;
            }
            // Near ones first, since what is near is what people look for.
            let near = s.waiting <= MANY;
            let batch = if near {
                s.batches.front_mut()
            } else {
                s.batches.back_mut()
            };
            if let Some(batch) = batch {
                let folder = batch.next();
                if batch.is_done() {
                    if near {
                        s.batches.pop_front();
                    } else {
                        s.batches.pop_back();
                    }
                }
                s.waiting -= 1;
                s.busy += 1;
                return Some(folder);
            }
            if s.busy == 0 {
                return None;
            }
            s = self.more.wait(s).unwrap();
        }
    }

    fn hand_over(&self, found: &mut Listing) {
        if found.is_empty() {
            return;
        }
        let mut s = self.lock();
        s.bytes += found.bytes();
        s.found.append(found);
        if s.bytes >= MOST_BYTES {
            self.full.store(true, Ordering::Relaxed);
        }
        *found = Listing::default();
    }

    fn work(&self, reader: &dyn Reader, query: &Query, stopped: &(dyn Fn() -> bool + Sync)) {
        let mut scratch = Scratch::default();
        reader.begin();
        while let Some(folder) = self.next(stopped) {
            let mut found = Listing::default();
            let (mut names, mut ends) = (Vec::new(), Vec::new());
            let mut online = 0;
            let result = reader.read(&folder, &mut |name, facts, below| {
                if query.matches(name, &mut scratch) {
                    if found.is_empty() {
                        found.start_folder(&folder);
                    }
                    found.push(name, facts);
                    if found.len() == PORTION {
                        self.hand_over(&mut found);
                    }
                }
                match below {
                    Below::Yes => {
                        names.extend_from_slice(name);
                        ends.push(names.len() as u32);
                    }
                    Below::Online => online += 1,
                    Below::No => {}
                }
                !stopped() && !self.full.load(Ordering::Relaxed)
            });
            self.hand_over(&mut found);
            let mut s = self.lock();
            s.busy -= 1;
            s.counts.online += online;
            match result {
                Ok(()) => s.counts.folders += 1,
                Err(e) if folder.is_empty() => s.failed = Some(e),
                // Deleted while searching.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => s.counts.unreadable += 1,
            }
            if !ends.is_empty() {
                s.waiting += ends.len();
                s.batches.push_back(Batch {
                    parent: folder.into(),
                    names,
                    ends,
                    at: 0,
                });
            }
            self.more.notify_all();
        }
        self.lock().ended += 1;
        self.more.notify_all();
        self.end.notify_all();
    }
}

/// Searches until the end, calling `report` now and then with what is new. Returns when no thread
/// reads anything any more; after `stopped` became true that is very soon, unless a drive is slow.
pub fn run(
    reader: &dyn Reader,
    query: &Query,
    threads: usize,
    stopped: &(dyn Fn() -> bool + Sync),
    report: &mut dyn FnMut(Part),
) {
    let state = State {
        batches: [Batch {
            parent: [].into(),
            names: Vec::new(),
            ends: vec![0],
            at: 0,
        }]
        .into(),
        waiting: 1,
        ..State::default()
    };
    let shared = Shared {
        state: Mutex::new(state),
        more: Condvar::new(),
        end: Condvar::new(),
        full: AtomicBool::new(false),
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| shared.work(reader, query, stopped));
        }
        let mut next = Instant::now() + FIRST;
        let mut last = None;
        let mut any = false;
        let mut s = shared.lock();
        loop {
            while s.ended < threads {
                let left = next.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                s = shared.end.wait_timeout(s, left).unwrap().0;
            }
            let end = (s.ended == threads).then(|| match s.failed.take() {
                _ if stopped() => End::Stopped,
                Some(e) => End::Failed(Arc::new(e)),
                None if shared.full.load(Ordering::Relaxed) => End::Full,
                None => End::Complete,
            });
            let (items, counts) = (std::mem::take(&mut s.found), s.counts);
            let done = end.is_some();
            any |= !items.is_empty();
            if done || last != Some(counts) || !items.is_empty() {
                // Sorting and sending must not hold up the search.
                drop(s);
                report(Part { items, counts, end });
                s = shared.lock();
            }
            if done {
                break;
            }
            last = Some(counts);
            next = Instant::now() + if any { AGAIN } else { FIRST };
        }
    });
}

/// What to say about a search, in one quiet line.
pub fn describe(counts: &Counts, end: Option<&End>) -> String {
    let folders = |n: usize| match n {
        1 => "1 folder".into(),
        n => format!("{} folders", grouped(n)),
    };
    let mut out = match end {
        None => format!("Searching… {} so far.", folders(counts.folders)),
        Some(End::Complete) => format!("Searched {}.", folders(counts.folders)),
        Some(End::Full) => "Too many results, so it stopped. Type more to find fewer.".into(),
        Some(End::Stopped) => format!("Stopped after {}.", folders(counts.folders)),
        Some(End::Failed(_)) => return String::new(),
    };
    if counts.unreadable > 0 {
        out += &format!(" {} not readable.", grouped(counts.unreadable));
    }
    if counts.online > 0 {
        out += &format!(" {} only online.", grouped(counts.online));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::Kind;
    use std::collections::HashSet;
    use std::sync::atomic::AtomicUsize;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// Every folder down to a depth has this many folders and files. Some are special.
    struct Tree {
        folders: usize,
        files: usize,
        depth: usize,
        read: AtomicUsize,
        delay: Duration,
    }

    impl Tree {
        fn new(folders: usize, files: usize, depth: usize) -> Tree {
            Tree {
                folders,
                files,
                depth,
                read: AtomicUsize::new(0),
                delay: Duration::ZERO,
            }
        }
    }

    impl Reader for Tree {
        fn read(
            &self,
            folder: &[u16],
            each: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
        ) -> io::Result<()> {
            self.read.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(self.delay);
            let text = String::from_utf16_lossy(folder);
            if text.ends_with("secret") {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if text.ends_with("deleted") {
                return Err(io::ErrorKind::NotFound.into());
            }
            assert!(!text.ends_with("link") && !text.ends_with("cloud"));
            let depth = if text.is_empty() {
                0
            } else {
                text.split('\\').count()
            };
            for i in 0..self.files {
                if !each(
                    &w(&format!("file {i}.txt")),
                    Facts::new(Kind::File),
                    Below::No,
                ) {
                    return Ok(());
                }
            }
            let mut folder = |name: &str, below| each(&w(name), Facts::new(Kind::Folder), below);
            if depth == self.depth {
                return Ok(());
            }
            let special = [
                ("secret", Below::Yes),
                ("deleted", Below::Yes),
                ("link", Below::No),
                ("cloud", Below::Online),
            ];
            for (name, below) in special {
                folder(name, below);
            }
            for i in 0..self.folders {
                folder(&format!("folder {i}"), Below::Yes);
            }
            Ok(())
        }
    }

    fn search(tree: &Tree, typed: &str, threads: usize) -> (Vec<String>, Counts, End) {
        let query = Query::new(&w(typed)).unwrap();
        let mut all = Listing::default();
        let mut last = None;
        run(tree, &query, threads, &|| false, &mut |part| {
            assert!(last.is_none());
            all.append(&part.items);
            last = part.end.map(|end| (part.counts, end));
        });
        let paths = (0..all.len()).map(|i| String::from_utf16_lossy(&all.path(i)));
        let (counts, end) = last.unwrap();
        (paths.collect(), counts, end)
    }

    #[test]
    fn finds_everything_once() {
        let folders = 1 + 3 + 9 + 27;
        for threads in [1, 4] {
            let tree = Tree::new(3, 5, 3);
            let (found, counts, end) = search(&tree, "file 4", threads);
            assert!(matches!(end, End::Complete));
            let inside = 1 + 3 + 9;
            let expected = Counts {
                folders,
                unreadable: inside,
                online: inside,
            };
            assert_eq!(counts, expected);
            assert_eq!(found.len(), folders);
            assert_eq!(found.iter().collect::<HashSet<_>>().len(), folders);
            assert_eq!(found[0], "file 4.txt");
            assert!(found.contains(&r"folder 2\folder 0\folder 1\file 4.txt".into()));
        }
        let (found, ..) = search(&Tree::new(1, 0, 2), "link", 2);
        assert_eq!(found, ["link", r"folder 0\link"]);
    }

    #[test]
    fn a_single_huge_folder_and_nothing_at_all() {
        let (found, ..) = search(&Tree::new(0, 5432, 0), "txt", 3);
        assert_eq!(found.len(), 5432);
        let (found, counts, end) = search(&Tree::new(0, 0, 0), "txt", 3);
        assert!(found.is_empty() && matches!(end, End::Complete));
        assert_eq!(counts.folders, 1);
    }

    #[test]
    fn stops_when_there_are_too_many() {
        let tree = Tree::new(100, 1000, 3);
        let query = Query::new(&w("file")).unwrap();
        let (mut bytes, mut end) = (0, None);
        run(&tree, &query, 4, &|| false, &mut |part| {
            bytes += part.items.bytes();
            end = part.end;
        });
        assert!(matches!(end, Some(End::Full)));
        assert!(
            (MOST_BYTES..MOST_BYTES * 11 / 10).contains(&bytes),
            "{bytes}"
        );
    }

    #[test]
    fn stops_soon_when_told_to() {
        let tree = Tree {
            delay: Duration::from_millis(2),
            ..Tree::new(50, 10, 9)
        };
        let query = Query::new(&w("file")).unwrap();
        let stop = AtomicBool::new(false);
        let (mut parts, mut told, mut end) = (0, None, None);
        run(
            &tree,
            &query,
            4,
            &|| stop.load(Ordering::Relaxed),
            &mut |part| {
                parts += 1;
                if parts == 2 {
                    stop.store(true, Ordering::Relaxed);
                    told = Some(Instant::now());
                }
                end = part.end;
            },
        );
        assert!(matches!(end, Some(End::Stopped)));
        assert!(told.unwrap().elapsed() < Duration::from_millis(100));
        assert!(tree.read.into_inner() < 5000);
    }

    #[test]
    fn the_first_folder_cannot_be_read() {
        struct Gone;
        impl Reader for Gone {
            fn read(
                &self,
                _: &[u16],
                _: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
            ) -> io::Result<()> {
                Err(io::ErrorKind::NotFound.into())
            }
        }
        let mut end = None;
        let query = Query::new(&w("x")).unwrap();
        run(&Gone, &query, 4, &|| false, &mut |p| end = p.end);
        assert!(matches!(end, Some(End::Failed(e)) if e.kind() == io::ErrorKind::NotFound));
    }

    #[test]
    fn says_how_it_went() {
        let mut c = Counts {
            folders: 1200,
            ..Counts::default()
        };
        assert_eq!(
            describe(&c, None),
            "Searching… 1\u{202F}200 folders so far."
        );
        c.unreadable = 1;
        c.online = 2;
        assert_eq!(
            describe(&c, Some(&End::Complete)),
            "Searched 1\u{202F}200 folders. 1 not readable. 2 only online."
        );
    }
}
