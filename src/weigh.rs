//! Adding up what a folder takes, and what takes the most in it. One folder is read at a time, so that whoever counts can stop
//! or do something else in between.

use std::time::Duration;

use crate::walk::{Below, Reader};

/// So many of the largest things are told.
pub const LARGEST: usize = 5;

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
    pub largest: Vec<Part>,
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
    /// The folder directly in it that is being counted.
    now: Option<Part>,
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

impl Weighing {
    /// Reads the next folder. Links to other folders do not count. `reader` tells what is only online as empty.
    pub fn step(&mut self, reader: &dyn Reader, stopped: &dyn Fn() -> bool) -> Step {
        if self.begun && !self.go_on() {
            return Step::Done;
        }
        let first = !self.begun;
        // Counted apart, so that a folder that was left in the middle does not count twice.
        let (mut bytes, mut names, mut largest) = (0, Vec::new(), Vec::new());
        let mut cut = false;
        let read = reader.read(&self.path, &mut |name, facts, below| {
            match below {
                Below::Yes => {
                    names.extend_from_slice(name);
                    names.push(0);
                }
                // A link to a folder has no size either.
                Below::No => {
                    bytes += facts.size;
                    if first && facts.size > 0 {
                        let (name, bytes) = (name.to_vec(), facts.size);
                        insert(
                            &mut largest,
                            Part {
                                name,
                                bytes,
                                counting: false,
                            },
                        );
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
            Some(now) => now.bytes += bytes,
            None => self.largest = largest,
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
            if direct && let Some(done) = self.now.take().filter(|p| p.bytes > 0) {
                insert(&mut self.largest, done);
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
                self.now = Some(Part {
                    name,
                    bytes: 0,
                    counting: false,
                });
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
        if direct {
            self.now = None;
        }
    }

    /// What it has found by now.
    pub fn weight(&self) -> Weight {
        let mut largest = self.largest.clone();
        if let Some(now) = self.now.as_ref().filter(|p| p.bytes > 0) {
            insert(
                &mut largest,
                Part {
                    counting: true,
                    ..now.clone()
                },
            );
        }
        Weight {
            bytes: self.bytes,
            least: self.least,
            largest,
        }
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

    fn largest(w: &Weight) -> Vec<(String, u64, bool)> {
        let told = |p: &Part| (String::from_utf16_lossy(&p.name), p.bytes, p.counting);
        w.largest.iter().map(told).collect()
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
            largest(&w),
            expected.map(|(n, b)| (n.to_string(), b, false))
        );
        let mut read = tree.read.into_inner().unwrap();
        read.sort();
        assert_eq!(read, ["", "a", r"a\x", r"a\y", r"a\y\z", "b", "empty"]);
    }

    #[test]
    fn it_grows_and_never_shrinks() {
        let tree = Tree::default();
        let mut w = Weighing::default();
        let mut last = 0;
        while w.step(&tree, &|| false) == Step::More {
            let now = w.weight();
            assert!(now.bytes >= last);
            assert!(now.largest.iter().filter(|p| p.counting).count() <= 1);
            assert!(now.largest.is_sorted_by(|a, b| a.bytes >= b.bytes));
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
        let tree = Tree::default();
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
        for bytes in [3, 9, 1, 7, 5, 8, 9, 2] {
            let part = Part {
                name: Vec::new(),
                bytes,
                counting: false,
            };
            insert(&mut all, part);
        }
        assert_eq!(
            all.iter().map(|p| p.bytes).collect::<Vec<_>>(),
            [9, 9, 8, 7, 5]
        );
    }

    #[test]
    fn a_folder_that_changes_all_the_time_is_mostly_left_alone() {
        assert_eq!(rests(Duration::from_millis(20)), Duration::from_secs(5));
        assert_eq!(rests(Duration::from_secs(12)), Duration::from_secs(120));
    }
}
