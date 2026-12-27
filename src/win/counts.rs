//! How many things are in folders, which the preview, Home and the details of a folder tell. One worker counts one
//! folder at a time, only in those that lie on this PC, and only its list is read.

use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::{News, Post};
use file_explorer::words;
use file_explorer::{format, listing};

/// Then it is counted again.
const FRESH: Duration = Duration::from_secs(10);
/// More are not counted.
const MOST: usize = 100_000;
const MOST_KEPT: usize = 64;

#[derive(Default)]
pub struct Counts {
    known: HashMap<PathBuf, (Instant, Option<usize>)>,
    waits: Option<(PathBuf, Arc<AtomicBool>)>,
}

impl Counts {
    /// What is known about a folder. If that is nothing or old, it is found out.
    pub fn of(&mut self, path: &Path, hidden: bool, post: &Post) -> Option<String> {
        let known = self.known.get(path);
        if known.is_none_or(|k| k.0.elapsed() > FRESH) && self.waits.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            self.waits = Some((path.to_owned(), stop.clone()));
            let (path, post) = (path.to_owned(), post.clone());
            std::thread::spawn(move || {
                let number = count(&path, hidden, &stop);
                post.send(News::Counted(path, number));
            });
        }
        match known?.1? {
            1 => Some(words::common::ONE_ITEM.now().into()),
            n if n >= MOST => Some(words::common::MANY_ITEMS.now().into()),
            n => Some(words::common::ITEMS.with(format::grouped(n))),
        }
    }

    pub fn counted(&mut self, path: PathBuf, number: Option<usize>) {
        self.waits = None;
        if self.known.len() >= MOST_KEPT {
            self.known.clear();
        }
        self.known.insert(path, (Instant::now(), number));
    }

    /// Everything is counted again when it is next on screen.
    pub fn forget(&mut self) {
        self.stop();
        self.known.clear();
    }

    /// Lets go of the folder at once: while it is read, nobody can rename those above it.
    pub fn stop(&self) {
        if let Some((_, stop)) = &self.waits {
            stop.store(true, Relaxed);
        }
    }
}

fn count(path: &Path, hidden: bool, stop: &AtomicBool) -> Option<usize> {
    let mut n = 0;
    for entry in std::fs::read_dir(path).ok()? {
        if stop.load(Relaxed) {
            return None;
        }
        // On Windows this comes with the list and costs no extra access.
        let attributes = entry.ok()?.metadata().map_or(0, |m| m.file_attributes());
        n += (hidden || !listing::hidden(attributes)) as usize;
        if n >= MOST {
            break;
        }
    }
    Some(n)
}
