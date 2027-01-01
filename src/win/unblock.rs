//! "Unblock" in the right-click menu: finds out which of the files carry the mark of the internet while the menu is open already.
//! Taking it off is in `files.rs`.

use std::fs::File;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, Weak};

use super::files::{Item, part};
use super::{App, News};
use file_explorer::listing::only_online;
use file_explorer::mark;

/// So many menus may be waiting for a drive that does not answer. After that, no more are asked about.
const MOST: usize = 4;

impl App {
    /// Looks at the files of the menu that was just asked for. What is found comes as `News::Marked`.
    pub fn look_for_marks(&mut self) {
        let looks = &self.menus.looks;
        let Some(asked) = &mut self.menus.asked else {
            return;
        };
        if asked.items.iter().all(|i| i.folder) || Arc::weak_count(looks) >= MOST {
            return;
        }
        let (items, ticket, post) = (asked.items.clone(), asked.ticket, self.post.clone());
        let (wanted, counted) = (Arc::downgrade(&asked.open), Arc::downgrade(looks));
        std::thread::spawn(move || {
            let _counted: Weak<()> = counted;
            let mut marked = Vec::new();
            for item in items {
                // The menu is closed.
                if wanted.strong_count() == 0 {
                    return;
                }
                if !item.folder && is_marked(&item.path) {
                    marked.push(item);
                }
            }
            if !marked.is_empty() {
                post.send(News::Marked(ticket, marked));
            }
        });
    }

    pub fn marks_came(&mut self, ticket: u64, marked: Vec<Item>) {
        if let Some(asked) = self.menus.asked.as_mut().filter(|a| a.ticket == ticket) {
            asked.marked = marked;
            self.renew_menu();
        }
    }
}

/// Reads nothing but the mark, and nothing at all of a file that is only online.
fn is_marked(path: &Path) -> bool {
    let plain = |m: std::fs::Metadata| m.is_file() && !only_online(m.file_attributes());
    if !path.symlink_metadata().is_ok_and(plain) {
        return false;
    }
    // No links come here, so this is the file itself.
    let mut mark = Vec::new();
    let read =
        File::open(part(path)).and_then(|f| f.take(mark::MOST as u64 + 1).read_to_end(&mut mark));
    read.is_ok() && mark.len() <= mark::MOST && mark::zone(&mark).is_some()
}
