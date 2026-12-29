//! Adding up what a folder takes, and what takes the most in it. One folder is read at a time, so that whoever counts can stop
//! or do something else in between.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::walk::{Below, Reader};

/// So many of the largest things are known at most,
pub const LARGEST: usize = 100;
/// and so many are shown to begin with.
pub const FEW: usize = 5;

/// Whoever goes through many folders with the keys wants to know nothing about them.
pub const RESTS: Duration = Duration::from_millis(250);
/// Counting that rests can go on from where it was for so long.
pub const KEEPS: Duration = Duration::from_secs(180);
/// So many folders wait at most to be counted further while nobody looks at them.
pub const MOST_WAITING: usize = 8;

/// What was counted is good for so long.
pub const FRESH: Duration = Duration::from_secs(60);
/// While someone looks at a folder in which something changes, it is counted again after this at the earliest,
const AGAIN: Duration = Duration::from_secs(5);
/// and after so many times the time that counting took.
const TIMES: u32 = 10;

/// How long to leave a folder alone in which something changes, after counting took so long.
pub fn rests(took: Duration) -> Duration {
    AGAIN.max(took * TIMES)
}

/// Something directly in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: Vec<u16>,
    pub bytes: u64,
    /// It is still being counted.
    pub counting: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub bytes: u64,
    /// Some of it may not be read, so that it is more.
    pub least: bool,
    /// Of what is directly in it, the largest ones, beginning with the first.
    largest: Vec<Part>,
    hidden: Hidden,
}

/// What is hidden directly in the folder. Kept apart, so that nothing is counted again when hidden files are shown or not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Hidden {
    bytes: u64,
    counting: bool,
    largest: Vec<Part>,
}

impl Weight {
    /// What takes the most space, beginning with the largest. What is hidden is named only while hidden files are shown. Otherwise
    /// all of it together is one part with the name `together`, if there is one.
    pub fn largest(&self, show_hidden: bool, together: Option<&str>) -> Vec<Part> {
        let mut out = self.largest.clone();
        if show_hidden {
            for part in &self.hidden.largest {
                insert(&mut out, part.clone());
            }
        } else if let Some(together) = together.filter(|_| self.hidden.bytes > 0) {
            let part = Part {
                name: together.encode_utf16().collect(),
                bytes: self.hidden.bytes,
                counting: self.hidden.counting,
            };
            insert(&mut out, part);
        }
        out
    }
}

/// The folders in one folder that are still to be read.
struct Level {
    /// Their names, each with a zero behind it.
    names: Vec<u16>,
    /// How long the path of the folder is.
    path: usize,
}

impl Level {
    fn next(&mut self) -> Option<Vec<u16>> {
        self.names.pop()?;
        let start = self
            .names
            .iter()
            .rposition(|&c| c == 0)
            .map_or(0, |i| i + 1);
        Some(self.names.split_off(start))
    }
}

/// A folder that is being counted. It remembers only the names beside the way to where it is, not all that it has seen.
#[derive(Default)]
pub struct Weighing {
    bytes: u64,
    least: bool,
    largest: Vec<Part>,
    hidden: Hidden,
    /// The folder directly in it that is being counted, and whether it is hidden.
    now: Option<(Part, bool)>,
    /// Which of the folders directly in it are hidden. They are read from the last to the first, like their names.
    veiled: Vec<bool>,
    /// Where it is, from the folder on.
    path: Vec<u16>,
    levels: Vec<Level>,
    begun: bool,
    pub folders: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    More,
    /// It was stopped in the middle of a folder, which is read again the next time.
    Stopped,
    Done,
    /// The folder itself cannot be read.
    Failed,
}

fn insert(largest: &mut Vec<Part>, part: Part) {
    let at = largest.partition_point(|p| p.bytes >= part.bytes);
    if at < LARGEST {
        largest.insert(at, part);
        largest.truncate(LARGEST);
    }
}

/// Whether a part of this size is one of the largest so far.
fn counts(largest: &[Part], bytes: u64) -> bool {
    largest.len() < LARGEST || largest.last().is_some_and(|p| p.bytes < bytes)
}

impl Hidden {
    fn add(&mut self, part: Part) {
        self.bytes += part.bytes;
        self.counting |= part.counting;
        insert(&mut self.largest, part);
    }
}

impl Weighing {
    /// Reads the next folder. Links to other folders do not count. `reader` tells what is only online as empty.
    pub fn step(&mut self, reader: &dyn Reader, stopped: &dyn Fn() -> bool) -> Step {
        if self.begun && !self.go_on() {
            return Step::Done;
        }
        let first = !self.begun;
        // Counted apart, so that a folder that was left in the middle does not count twice.
        let (mut bytes, mut names) = (0, Vec::new());
        let (mut largest, mut hidden, mut veiled) = (Vec::new(), Hidden::default(), Vec::new());
        let mut cut = false;
        let read = reader.read(&self.path, &mut |name, facts, below| {
            match below {
                Below::Yes => {
                    names.extend_from_slice(name);
                    names.push(0);
                    if first {
                        veiled.push(facts.hidden);
                    }
                }
                // A link to a folder has no size either.
                Below::No => {
                    bytes += facts.size;
                    // Most of many files are too small, and need no copy of their names.
                    let list = match facts.hidden {
                        true => &hidden.largest,
                        false => &largest,
                    };
                    if first && facts.hidden && !counts(list, facts.size) {
                        hidden.bytes += facts.size;
                    } else if first && facts.size > 0 && counts(list, facts.size) {
                        let part = Part {
                            name: name.to_vec(),
                            bytes: facts.size,
                            counting: false,
                        };
                        match facts.hidden {
                            true => hidden.add(part),
                            false => insert(&mut largest, part),
                        }
                    }
                }
                Below::Online => {}
            }
            // Remembered, because whoever says so may take it back at once.
            cut = stopped();
            !cut
        });
        if cut {
            if !first {
                self.back();
            }
            return Step::Stopped;
        }
        if read.is_err() {
            if first {
                return Step::Failed;
            }
            self.least = true;
        }
        self.begun = true;
        self.folders += 1;
        self.bytes += bytes;
        match &mut self.now {
            Some((now, _)) => now.bytes += bytes,
            None => (self.largest, self.hidden, self.veiled) = (largest, hidden, veiled),
        }
        self.levels.push(Level {
            names,
            path: self.path.len(),
        });
        Step::More
    }

    /// Goes to the next folder. Returns false if there is none.
    fn go_on(&mut self) -> bool {
        while let Some(level) = self.levels.last_mut() {
            let next = level.next();
            self.path.truncate(level.path);
            let direct = self.levels.len() == 1;
            if direct && let Some((done, hidden)) = self.now.take().filter(|n| n.0.bytes > 0) {
                match hidden {
                    true => self.hidden.add(done),
                    false => insert(&mut self.largest, done),
                }
            }
            let Some(name) = next else {
                self.levels.pop();
                continue;
            };
            if !self.path.is_empty() {
                self.path.push(b'\\' as u16);
            }
            self.path.extend_from_slice(&name);
            if direct {
                let part = Part {
                    name,
                    bytes: 0,
                    counting: false,
                };
                self.now = Some((part, self.veiled.pop().unwrap_or_default()));
            }
            return true;
        }
        false
    }

    /// Puts the folder that it went to last back to those that are still to be read.
    fn back(&mut self) {
        let direct = self.levels.len() == 1;
        if let Some(level) = self.levels.last_mut() {
            let start = match level.path {
                0 => 0,
                n => n + 1,
            };
            level.names.extend_from_slice(&self.path[start..]);
            level.names.push(0);
            self.path.truncate(level.path);
        }
        if direct && let Some((_, hidden)) = self.now.take() {
            self.veiled.push(hidden);
        }
    }

    /// What it has found by now.
    pub fn weight(&self) -> Weight {
        let (mut largest, mut hidden) = (self.largest.clone(), self.hidden.clone());
        if let Some((now, veiled)) = self.now.as_ref().filter(|n| n.0.bytes > 0) {
            let part = Part {
                counting: true,
                ..now.clone()
            };
            match veiled {
                true => hidden.add(part),
                false => insert(&mut largest, part),
            }
        }
        Weight {
            bytes: self.bytes,
            least: self.least,
            largest,
            hidden,
        }
    }
}

/// A folder that is being counted, or waits for that.
pub struct Count {
    pub ticket: u64,
    pub path: PathBuf,
    pub since: Instant,
    pub so_far: Option<Arc<Weight>>,
    /// Something in it has changed since it was begun.
    pub changed: bool,
    /// The preview is or was about it, and not only the mouse on it.
    beside: bool,
    /// Since when it is not counted further.
    rests: Option<Instant>,
}

/// What a worker is to count, beginning with the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub ticket: u64,
    pub path: PathBuf,
    /// Not before this.
    pub from: Instant,
    /// It rests, and what is known of it is dropped then.
    pub until: Option<Instant>,
}

/// All folders that are being counted. What is looked at comes first. What the preview was about goes on to its end by itself, and what only
/// the mouse was on rests for a while.
#[derive(Default)]
pub struct Queue {
    pub all: Vec<Count>,
    tickets: u64,
}

impl Queue {
    pub fn ask(&mut self, path: PathBuf, now: Instant) {
        self.tickets += 1;
        self.all.push(Count {
            ticket: self.tickets,
            path,
            since: now,
            so_far: None,
            changed: false,
            beside: false,
            rests: None,
        });
    }

    /// Drops what has rested for too long. Before anything is asked for, since a worker has dropped it too.
    pub fn drop_old(&mut self, now: Instant) {
        self.all
            .retain(|c| c.rests.is_none_or(|since| now - since < KEEPS));
    }

    pub fn has(&self, path: &std::path::Path) -> bool {
        self.all.iter().any(|c| c.path == *path)
    }

    /// Says what is looked at now, each with whether the preview is about it. `goes_on` is whether there is a preview at all.
    pub fn sees(&mut self, looks: &[(PathBuf, bool)], goes_on: bool, now: Instant) {
        self.all.retain_mut(|c| {
            if let Some(look) = looks.iter().find(|l| l.0 == c.path) {
                c.beside |= look.1;
                c.rests = None;
                return true;
            }
            if c.beside && goes_on {
                c.rests = None;
            } else if c.rests.is_none() {
                c.rests = Some(now);
            }
            let old = c.rests.is_some_and(|since| now - since >= KEEPS);
            // Nothing is known yet of one that was left at once.
            !old && (c.so_far.is_some() || now - c.since >= RESTS)
        });
        let looked = |c: &Count| looks.iter().any(|l| l.0 == c.path);
        while self.all.iter().filter(|c| !looked(c)).count() > MOST_WAITING {
            let old = self
                .all
                .iter()
                .position(|c| !looked(c) && c.rests.is_some());
            let old = old.or_else(|| self.all.iter().position(|c| !looked(c)));
            self.all.remove(old.unwrap_or(0));
        }
    }

    /// In the order in which they are to be counted.
    pub fn wanted(&self, looks: &[(PathBuf, bool)]) -> Vec<Wanted> {
        let looked = looks
            .iter()
            .filter_map(|l| self.all.iter().find(|c| c.path == l.0));
        let others = self
            .all
            .iter()
            .filter(|c| looks.iter().all(|l| l.0 != c.path));
        let wanted = |c: &Count| Wanted {
            ticket: c.ticket,
            path: c.path.clone(),
            from: c.since + RESTS,
            until: c.rests.map(|since| since + KEEPS),
        };
        looked.chain(others).map(wanted).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{Facts, Kind};
    use std::cell::Cell;
    use std::io;
    use std::sync::Mutex;

    /// What is in each folder: a size for a file, and nothing for a folder.
    type Inside = &'static [(&'static str, Option<u64>)];

    const TREE: &[(&str, Inside)] = &[
        (
            "",
            &[
                ("a", None),
                ("film.mp4", Some(500)),
                ("b", None),
                ("empty.txt", Some(0)),
                ("empty", None),
                ("note.txt", Some(3)),
                ("link", None),
                ("cloud", None),
            ],
        ),
        ("a", &[("x", None), ("one", Some(100)), ("y", None)]),
        (r"a\x", &[("two", Some(200))]),
        (r"a\y", &[("z", None)]),
        (r"a\y\z", &[("three", Some(300))]),
        ("b", &[("four", Some(40))]),
        ("empty", &[]),
    ];

    #[derive(Default)]
    struct Tree {
        locked: Option<&'static str>,
        /// These have the mark, wherever they are.
        hidden: &'static [&'static str],
        read: Mutex<Vec<String>>,
    }

    impl Reader for Tree {
        fn read(
            &self,
            folder: &[u16],
            each: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
        ) -> io::Result<()> {
            let text = String::from_utf16_lossy(folder);
            if self.locked == Some(&text) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let inside = TREE.iter().find(|t| t.0 == text);
            for (name, size) in inside.unwrap_or_else(|| panic!("{text} was read")).1 {
                let below = match (*name, size) {
                    ("link", _) => Below::No,
                    ("cloud", _) => Below::Online,
                    (_, None) => Below::Yes,
                    _ => Below::No,
                };
                let kind = size.map_or(Kind::Folder, |_| Kind::File);
                let facts = Facts {
                    size: size.unwrap_or(0),
                    hidden: self.hidden.contains(name),
                    ..Facts::new(kind)
                };
                let name: Vec<u16> = name.encode_utf16().collect();
                if !each(&name, facts, below) {
                    return Ok(());
                }
            }
            self.read.lock().unwrap().push(text);
            Ok(())
        }
    }

    fn largest(w: &Weight, show_hidden: bool) -> Vec<(String, u64, bool)> {
        let told = |p: &Part| (String::from_utf16_lossy(&p.name), p.bytes, p.counting);
        w.largest(show_hidden, Some("Hidden files"))
            .iter()
            .map(told)
            .collect()
    }

    fn whole(tree: &Tree) -> Weight {
        let mut w = Weighing::default();
        while w.step(tree, &|| false) == Step::More {}
        w.weight()
    }

    #[test]
    fn everything_below_counts_once() {
        let tree = Tree::default();
        let w = whole(&tree);
        assert_eq!((w.bytes, w.least), (1143, false));
        let expected = [("a", 600), ("film.mp4", 500), ("b", 40), ("note.txt", 3)];
        assert_eq!(
            largest(&w, false),
            expected.map(|(n, b)| (n.to_string(), b, false))
        );
        let mut read = tree.read.into_inner().unwrap();
        read.sort();
        assert_eq!(read, ["", "a", r"a\x", r"a\y", r"a\y\z", "b", "empty"]);
    }

    #[test]
    fn what_is_hidden_is_one_part_without_names() {
        let named = |hidden, show| {
            let tree = Tree {
                hidden,
                ..Tree::default()
            };
            let w = whole(&tree);
            assert_eq!(w.bytes, 1143);
            let told = largest(&w, show);
            told.into_iter().map(|t| (t.0, t.1)).collect::<Vec<_>>()
        };
        let is = |all: &[(&str, u64)]| -> Vec<_> {
            all.iter().map(|&(n, b)| (n.to_string(), b)).collect()
        };
        let all = is(&[("a", 600), ("film.mp4", 500), ("b", 40), ("note.txt", 3)]);
        // In between, a folder and a file together.
        let some: &[&str] = &["b", "note.txt"];
        let expected = is(&[("a", 600), ("film.mp4", 500), ("Hidden files", 43)]);
        assert_eq!(named(some, false), expected);
        assert_eq!(named(some, true), all);
        // Larger than everything else.
        let most: &[&str] = &["a", "film.mp4"];
        let expected = is(&[("Hidden files", 1100), ("b", 40), ("note.txt", 3)]);
        assert_eq!(named(most, false), expected);
        assert_eq!(named(most, true), all);
        // What is hidden deeper inside belongs to the folder that it is in, and nothing hidden says nothing.
        assert_eq!(named(&["x", "three", "empty.txt", "empty"], false), all);
        // The line can be left out.
        let tree = Tree {
            hidden: &["a"],
            ..Tree::default()
        };
        let left = whole(&tree).largest(false, None);
        assert_eq!(
            left.iter().map(|p| p.bytes).collect::<Vec<_>>(),
            [500, 40, 3]
        );
        // Everything.
        let every: &[&str] = &["a", "film.mp4", "b", "note.txt"];
        assert_eq!(named(every, false), is(&[("Hidden files", 1143)]));
    }

    #[test]
    fn many_small_hidden_things_can_be_the_most() {
        let mut hidden = Hidden::default();
        for bytes in [3, 9, 1, 7, 5, 8, 9, 2] {
            hidden.add(Part {
                name: vec![b'h' as u16],
                bytes,
                counting: bytes == 1,
            });
        }
        let w = Weight {
            largest: vec![Part {
                name: vec![b'v' as u16],
                bytes: 10,
                counting: false,
            }],
            hidden,
            ..Weight::default()
        };
        let told = |show| largest(&w, show).into_iter().map(|t| (t.1, t.2));
        assert_eq!(told(false).collect::<Vec<_>>(), [(44, true), (10, false)]);
        assert_eq!(
            told(true).map(|t| t.0).collect::<Vec<_>>(),
            [10, 9, 9, 8, 7, 5, 3, 2, 1]
        );
    }

    #[test]
    fn it_grows_and_never_shrinks() {
        let tree = Tree {
            hidden: &["a", "note.txt"],
            ..Tree::default()
        };
        let mut w = Weighing::default();
        let mut last = 0;
        while w.step(&tree, &|| false) == Step::More {
            let now = w.weight();
            assert!(now.bytes >= last);
            for show in [false, true] {
                let largest = now.largest(show, Some(""));
                assert!(largest.iter().filter(|p| p.counting).count() <= 1);
                assert!(largest.is_sorted_by(|a, b| a.bytes >= b.bytes));
            }
            last = now.bytes;
        }
        assert_eq!(last, 1143);
    }

    #[test]
    fn what_may_not_be_read_makes_it_at_least() {
        let locked = |folder| Tree {
            locked: Some(folder),
            ..Tree::default()
        };
        let w = whole(&locked(r"a\y"));
        assert_eq!((w.bytes, w.least), (843, true));
        let mut first = Weighing::default();
        assert_eq!(first.step(&locked(""), &|| false), Step::Failed);
    }

    #[test]
    fn stopping_anywhere_changes_nothing() {
        let tree = Tree {
            hidden: &["a", "note.txt"],
            ..Tree::default()
        };
        let right = whole(&tree);
        // Stops once, at every place there is, and goes on.
        for at in 1..40 {
            let mut w = Weighing::default();
            let seen = Cell::new(0);
            let mut times = 0;
            loop {
                let stopped = || {
                    seen.set(seen.get() + 1);
                    seen.get() == at
                };
                match w.step(&tree, &stopped) {
                    Step::Done => break,
                    Step::Failed => panic!(),
                    Step::Stopped => times += 1,
                    Step::More => {}
                }
            }
            // Whatever says stop in the last look after a folder is heard too.
            assert!(times <= 1 && w.weight() == right, "stopped at {at}");
        }
    }

    #[test]
    fn only_the_largest_are_kept() {
        let mut all = Vec::new();
        for n in 0..1000 {
            let part = Part {
                name: Vec::new(),
                bytes: n * 7 % 1000,
                counting: false,
            };
            let counts = counts(&all, part.bytes);
            let before = all.clone();
            insert(&mut all, part);
            assert_eq!(counts, before != all);
        }
        let right: Vec<_> = (900..1000).rev().collect();
        assert_eq!(all.iter().map(|p| p.bytes).collect::<Vec<_>>(), right);
    }

    /// Many files directly in the folder, every other one hidden.
    struct Many;

    impl Reader for Many {
        fn read(
            &self,
            _: &[u16],
            each: &mut dyn FnMut(&[u16], Facts, Below) -> bool,
        ) -> io::Result<()> {
            for n in 0..1000 {
                let facts = Facts {
                    size: n,
                    hidden: n % 2 == 1,
                    ..Facts::new(Kind::File)
                };
                each(&[n as u16], facts, Below::No);
            }
            Ok(())
        }
    }

    #[test]
    fn what_is_too_small_for_the_list_still_counts() {
        let mut w = Weighing::default();
        while w.step(&Many, &|| false) == Step::More {}
        let w = w.weight();
        assert_eq!(w.bytes, 499_500);
        assert_eq!(largest(&w, false)[0].1, 250_000);
        let named = largest(&w, true);
        assert_eq!((named.len(), named[0].1, named[99].1), (LARGEST, 999, 900));
    }

    fn at(now: Instant, millis: u64) -> Instant {
        now + Duration::from_millis(millis)
    }

    fn told(q: &Queue, looks: &[(PathBuf, bool)]) -> Vec<(String, bool)> {
        let path = |w: Wanted| (w.path.display().to_string(), w.until.is_some());
        q.wanted(looks).into_iter().map(path).collect()
    }

    fn is(all: &[(&str, bool)]) -> Vec<(String, bool)> {
        all.iter().map(|&(p, rests)| (p.into(), rests)).collect()
    }

    #[test]
    fn what_the_preview_was_about_goes_on() {
        let (mut q, t) = (Queue::default(), Instant::now());
        let look = |path: &str, beside| vec![(PathBuf::from(path), beside)];
        q.ask("a".into(), t);
        q.sees(&look("a", true), true, t);
        let ticket = q.all[0].ticket;
        // Another one comes first, and the old one goes on after it.
        q.ask("b".into(), at(t, 1000));
        q.sees(&look("b", true), true, at(t, 1000));
        assert_eq!(
            told(&q, &look("b", true)),
            is(&[("b", false), ("a", false)])
        );
        // However long that takes.
        q.sees(&look("b", true), true, at(t, 10_000_000));
        q.sees(&look("a", true), true, at(t, 10_000_001));
        assert_eq!(
            told(&q, &look("a", true)),
            is(&[("a", false), ("b", false)])
        );
        assert_eq!(q.all[0].ticket, ticket, "it is not begun again");
        // Without the preview all of them rest, and go on with it.
        q.sees(&[], false, at(t, 10_000_002));
        assert_eq!(told(&q, &[]), is(&[("a", true), ("b", true)]));
        q.sees(&look("b", true), true, at(t, 10_001_000));
        assert_eq!(
            told(&q, &look("b", true)),
            is(&[("b", false), ("a", false)])
        );
    }

    #[test]
    fn what_the_mouse_was_on_rests_for_a_while() {
        let (mut q, t) = (Queue::default(), Instant::now());
        let look = |path: &str| vec![(PathBuf::from(path), false)];
        q.ask("a".into(), t);
        q.sees(&look("a"), true, t);
        q.sees(&[], true, at(t, 1000));
        assert_eq!(told(&q, &[]), is(&[("a", true)]));
        // On it again.
        q.sees(&look("a"), true, at(t, 100_000));
        assert_eq!(told(&q, &look("a")), is(&[("a", false)]));
        q.sees(&[], true, at(t, 101_000));
        q.sees(&[], true, at(t, 280_999));
        assert_eq!(q.all.len(), 1);
        // Looked at after that, it is begun anew.
        let mut p = std::mem::take(&mut q);
        p.drop_old(at(t, 280_999));
        assert!(p.has(std::path::Path::new("a")));
        p.drop_old(at(t, 281_000));
        assert!(p.all.is_empty());
    }

    #[test]
    fn only_so_many_wait() {
        let (mut q, t) = (Queue::default(), Instant::now());
        // Going through many folders with the keys leaves nothing behind.
        for n in 0..50 {
            let now = at(t, n * 100);
            let looks = [(PathBuf::from(n.to_string()), true)];
            q.ask(looks[0].0.clone(), now);
            q.sees(&looks, true, now);
        }
        assert!(q.all.len() <= 3);
        // Those that rest are the first to go, then the oldest.
        let mut q = Queue::default();
        for n in 0..20 {
            let now = at(t, n * 1000);
            let looks = [(PathBuf::from(n.to_string()), n != 15)];
            q.ask(looks[0].0.clone(), now);
            q.sees(&looks, true, now);
            assert!(q.all.len() <= MOST_WAITING + 1);
        }
        let left: Vec<_> = q.all.iter().map(|c| c.path.display().to_string()).collect();
        assert_eq!(left, ["10", "11", "12", "13", "14", "16", "17", "18", "19"]);
    }

    #[test]
    fn a_folder_that_changes_all_the_time_is_mostly_left_alone() {
        assert_eq!(rests(Duration::from_millis(20)), Duration::from_secs(5));
        assert_eq!(rests(Duration::from_secs(12)), Duration::from_secs(120));
    }
}
