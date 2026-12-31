//! Reads the list of a folder while the mouse rests on it, so that it is there when it is clicked. One folder at a time, only on
//! drives of this PC, and only its list. The folder is read once more when it is opened, so nothing can be missing for long.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::render::{Hit, On};
use super::system::attributes;
use super::{App, News, folder, shell};
use file_explorer::listing::{self, Listing, Location, Order};
use file_explorer::sidebar::Spot;

pub const TIMER_REST: usize = 26;
pub const TIMER_OLD: usize = 27;
/// The mouse has to rest for so long.
const RESTS: u32 = 60;
/// After that the list may no longer be right.
const FRESH: Duration = Duration::from_secs(2);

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
    /// What to read after that.
    next: Option<PathBuf>,
    ready: Option<Read>,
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
        let ready = self.ready.take()?;
        let fits = ready.path == path && ready.hidden == hidden && ready.at.elapsed() < FRESH;
        self.used += fits as u32;
        fits.then_some(ready)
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
        unsafe {
            if self.folder_below_mouse().is_some() {
                SetTimer(Some(self.hwnd), TIMER_REST, RESTS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_REST);
            }
        }
    }

    fn folder_below_mouse(&self) -> Option<PathBuf> {
        let hit = self.hover?;
        let folder = matches!(
            hit,
            Hit::Part(_) | Hit::Pane(_, On::Item(_)) | Hit::Side(Spot::Place(_))
        );
        if !folder || self.bench.is_some() {
            return None;
        }
        match self.place_of(hit)? {
            Location::Folder(path) => Some(path),
            _ => None,
        }
    }

    /// The mouse has rested there for a moment.
    pub fn mouse_rests(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_REST) };
        let Some(path) = self.folder_below_mouse() else {
            return;
        };
        if self.is_held() || self.gliding() || self.tabs.now.loading() {
            return;
        }
        let ready = self.ahead.ready.as_ref();
        if ready.is_some_and(|r| r.path == path && r.at.elapsed() < FRESH / 2) {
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
        if read.is_some() {
            self.ahead.ready = read;
            unsafe { SetTimer(Some(self.hwnd), TIMER_OLD, FRESH.as_millis() as u32, None) };
        }
    }

    /// Nobody opened it.
    pub fn ahead_is_old(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_OLD) };
        self.ahead.ready = None;
    }
}
