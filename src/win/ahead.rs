//! Reads the list of a folder that may be opened next, so that it is there by then: the one the mouse rests on, at once the one that is
//! clicked, and the one where the arrow keys stop. One folder at a time, only on
//! drives of this PC, and only its list. The folder is read once more when it is opened, so nothing can be missing for long.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, KillTimer, SetTimer};

use super::render::{Hit, On};
use super::system::attributes;
use super::{App, News, folder, shell};
use file_explorer::cache;
use file_explorer::listing::{self, Listing, Location, Order};
use file_explorer::sidebar::Spot;

pub const TIMER_REST: usize = 26;
pub const TIMER_OLD: usize = 27;
/// The mouse has to rest for so long.
const RESTS: u32 = 60;
/// After that the list may no longer be right.
const FRESH: Duration = Duration::from_secs(2);
/// So many folders are kept, and so many items in all of them. The last one is always kept.
const MOST: usize = 8;
const MOST_ITEMS: usize = 10_000;

/// A list that was read in advance.
pub struct Read {
    path: PathBuf,
    hidden: bool,
    pub order: Order,
    pub items: Listing,
    pub took: Duration,
    at: Instant,
}

#[derive(Default)]
pub struct Ahead {
    /// What is being read. It is stopped by the flag.
    reads: Option<Arc<AtomicBool>>,
    reading: Option<PathBuf>,
    /// What to read after that.
    next: Option<PathBuf>,
    /// The newest is at the end.
    ready: Vec<Read>,
    /// Whether the arrow keys chose the folder that is waited for, and not the mouse.
    keys: bool,
    /// How many were opened, for the box with figures.
    pub used: u32,
}

impl Ahead {
    /// Lets go of the folder at once: while it is read, nobody can rename those above it.
    pub fn stop(&mut self) {
        self.next = None;
        if let Some(stop) = &self.reads {
            stop.store(true, Relaxed);
        }
    }

    /// The list of a folder that is opened now, if it was read a moment ago.
    pub fn take(&mut self, path: &Path, hidden: bool) -> Option<Read> {
        self.stop();
        let n = self.ready.iter().position(|r| r.path == path)?;
        let ready = self.ready.remove(n);
        let fits = ready.hidden == hidden && ready.at.elapsed() < FRESH;
        self.used += fits as u32;
        fits.then_some(ready)
    }

    fn keep(&mut self, read: Read) {
        self.ready.retain(|r| r.path != read.path);
        self.ready.push(read);
        let sizes: Vec<usize> = self.ready.iter().map(|r| r.items.len()).collect();
        self.ready.drain(..cache::spare(&sizes, MOST, MOST_ITEMS));
    }

    /// Nothing is read or kept any more.
    pub fn forget(&mut self) {
        self.stop();
        self.ready = Vec::new();
    }
}

/// Only what Windows can tell without asking anybody else: a folder that is only online would be fetched, and a link can lead
/// anywhere.
pub fn may_be_read(path: &Path) -> bool {
    const LINK: u32 = 0x400;
    let letter = Location::Folder(path.into()).drive();
    letter.is_some_and(shell::on_this_pc)
        && attributes(path).is_some_and(|a| !listing::only_online(a) && a & LINK == 0)
}

impl App {
    /// Something else is under the mouse now.
    pub fn hover_changed(&mut self) {
        self.ahead.keys = false;
        unsafe {
            if self.folder_below_mouse().is_some() {
                SetTimer(Some(self.hwnd), TIMER_REST, RESTS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_REST);
            }
        }
    }

    /// The arrow keys moved on to another item. While one of them is held, this comes again and again.
    pub fn keys_moved(&mut self) {
        self.ahead.keys = true;
        unsafe { SetTimer(Some(self.hwnd), TIMER_REST, RESTS, None) };
    }

    /// An item was clicked, and a second click opens it.
    pub fn read_clicked(&mut self, p: usize, i: usize) {
        if let Some(Location::Folder(path)) = self.place_of(Hit::Pane(p, On::Item(i))) {
            self.read_soon(path);
        }
    }

    fn folder_below_mouse(&self) -> Option<PathBuf> {
        let hit = self.hover?;
        let folder = matches!(
            hit,
            Hit::Part(_)
                | Hit::Pane(_, On::Item(_))
                | Hit::Side(Spot::Place(_) | Spot::Favourite(_))
        );
        if !folder {
            return None;
        }
        match self.place_of(hit)? {
            Location::Folder(path) => Some(path),
            _ => None,
        }
    }

    fn folder_of_keys(&self) -> Option<PathBuf> {
        let p = self.tabs.now.active;
        let i = self.tabs.now.pane().view.selected?;
        match self.place_of(Hit::Pane(p, On::Item(i)))? {
            Location::Folder(path) => Some(path),
            _ => None,
        }
    }

    /// The mouse or the arrow keys have rested there for a moment.
    pub fn rests(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_REST) };
        let keys = std::mem::take(&mut self.ahead.keys);
        // With the keys the view may still be gliding there.
        if self.is_held() || (self.gliding() && !keys) {
            return;
        }
        let path = match keys {
            true => self.folder_of_keys(),
            false => self.folder_below_mouse(),
        };
        if let Some(path) = path {
            self.read_soon(path);
        }
    }

    fn read_soon(&mut self, path: PathBuf) {
        let front = unsafe { GetForegroundWindow() } == self.hwnd;
        if !front || self.bench.is_some() || self.tabs.now.loading() {
            return;
        }
        let known = |r: &Read| r.path == path && r.at.elapsed() < FRESH / 2;
        if self.ahead.ready.iter().any(known) {
            return;
        }
        if self.ahead.reading.as_ref() == Some(&path) && self.ahead.reads.is_some() {
            self.ahead.next = None;
            return;
        }
        self.ahead.stop();
        self.ahead.next = Some(path);
        self.read_next();
    }

    fn read_next(&mut self) {
        if self.ahead.reads.is_some() {
            return;
        }
        let Some(path) = self.ahead.next.take() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.ahead.reads = Some(stop.clone());
        self.ahead.reading = Some(path.clone());
        let order = self.look_of(&Location::Folder(path.clone())).order;
        let (hidden, post) = (self.show_hidden, self.post.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            let stopped = || stop.load(Relaxed);
            let items = (!stopped() && may_be_read(&path))
                .then(|| listing::read_folder(&path, hidden, stopped).ok().flatten());
            let read = items.flatten().map(|mut items| {
                // Nobody reads files for a folder that may never be opened.
                let order = folder::sort(&mut items, order, &Default::default());
                Read {
                    path,
                    hidden,
                    order,
                    items,
                    took: started.elapsed(),
                    at: started,
                }
            });
            post.send(News::Ahead(read));
        });
    }

    pub fn read_ahead(&mut self, read: Option<Read>) {
        self.ahead.reads = None;
        if self.ahead.next.is_some() {
            return self.read_next();
        }
        // In the background nothing is kept.
        let front = unsafe { GetForegroundWindow() } == self.hwnd;
        if let Some(read) = read.filter(|_| front) {
            self.ahead.keep(read);
            unsafe { SetTimer(Some(self.hwnd), TIMER_OLD, FRESH.as_millis() as u32, None) };
        }
    }

    /// Nobody opened them. Those that came later are older than that soon, and then this is called again.
    pub fn ahead_is_old(&mut self) {
        self.ahead.ready.retain(|r| r.at.elapsed() < FRESH);
        if self.ahead.ready.is_empty() {
            self.ahead.ready = Vec::new();
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_OLD) };
        }
    }
}
