//! How many folders and files are in folders, which the preview, Home and the details of a folder tell. One worker counts one
//! folder at a time, only in those that lie on this PC, and only its list is read.

use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;

use super::{News, Post};
use file_explorer::words::{self, Text};
use file_explorer::{format, listing};

/// Then it is counted again.
const FRESH: Duration = Duration::from_secs(10);
/// More are not counted.
const MOST: usize = 100_000;
const MOST_KEPT: usize = 64;

/// Folders, and files.
pub type Count = (usize, usize);

/// In words, such as "9 folders, 1 file". What there is none of is left out.
pub fn told((folders, files): Count) -> String {
    use words::controls::{FILE_ONE, FILES, FOLDER_ONE, FOLDERS};
    let count = |n: usize, one: Text, more: Text| match n {
        0 => None,
        1 => Some(one.now().to_owned()),
        n => Some(more.with(format::grouped(n))),
    };
    let parts = [
        count(folders, FOLDER_ONE, FOLDERS),
        count(files, FILE_ONE, FILES),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    match parts.is_empty() {
        true => words::common::ITEMS.with(0),
        false => parts.join(", "),
    }
}

#[derive(Default)]
pub struct Counts {
    known: HashMap<PathBuf, (Instant, Option<Count>)>,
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
            (folders, files) if folders + files >= MOST => {
                Some(words::common::MANY_ITEMS.now().into())
            }
            count => Some(told(count)),
        }
    }

    pub fn counted(&mut self, path: PathBuf, number: Option<Count>) {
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

fn count(path: &Path, hidden: bool, stop: &AtomicBool) -> Option<Count> {
    let (mut folders, mut files) = (0, 0);
    for entry in std::fs::read_dir(path).ok()? {
        if stop.load(Relaxed) {
            return None;
        }
        // On Windows this comes with the list and costs no extra access.
        let attributes = entry.ok()?.metadata().map_or(0, |m| m.file_attributes());
        if !hidden && listing::hidden(attributes) {
            continue;
        }
        if attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
            folders += 1;
        } else {
            files += 1;
        }
        if folders + files >= MOST {
            break;
        }
    }
    Some((folders, files))
}
