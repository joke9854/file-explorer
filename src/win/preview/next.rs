//! The next picture for the preview is read while the present one is looked at: the one that follows in the direction last
//! gone. One at a time, only from drives of this PC, and the helper refuses one that is only online.

use std::path::PathBuf;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};

use super::super::{App, held};
use super::{Contents, Subject};
use file_explorer::listing::{self, Location};
use file_explorer::messages::{Ask, Pixels, Tell};
use file_explorer::preview;
use file_explorer::sidebar::DriveKind;

pub const TIMER_NEXT: usize = 29;
/// The present picture is on screen for so long before the next is read.
pub const AFTER: u32 = 80;

/// A picture that nobody has asked to see yet.
pub struct Next {
    path: PathBuf,
    /// When it was changed, and how large it is. A later one has to be read again.
    stamp: (u64, u64),
    pub room: (u32, u32),
    pub ticket: u64,
    pub began: bool,
    /// Its real size and its picture, as soon as they are there.
    pub ready: Option<((u32, u32), Pixels)>,
}

impl Next {
    pub fn is(&self, subject: &Subject) -> bool {
        self.path == subject.path
            && self.stamp == (subject.facts.modified, subject.facts.size)
            && subject.kind == preview::Kind::Picture
    }
}

/// Where the person went the last time.
#[derive(Default)]
pub struct Way {
    /// Which folder, and which of its items was selected.
    at: Option<(u64, usize)>,
    step: isize,
    /// How many pictures were there already, for the box with figures.
    pub used: u32,
}

impl App {
    /// Something else is selected.
    pub fn note_way(&mut self) {
        let pane = self.tabs.now.pane();
        let way = &mut self.preview.way;
        let now = pane.view.selected.map(|i| (pane.shown.0, i));
        let from = way.at.filter(|at| Some(at.0) == now.map(|n| n.0));
        let columns = pane.view.grid.columns();
        way.step = match now {
            Some(now) => preview::step(from.map(|f| f.1), now.1, columns, way.step),
            None => 1,
        };
        way.at = now;
    }

    /// The present picture has been there for a moment.
    pub fn read_next_picture(&mut self) {
        let p = &self.preview;
        let there = matches!(p.contents, Contents::Picture(_)) && p.waiting.is_none() && p.asked;
        if !there || p.next.is_some() || self.bench.is_some() || self.frame().preview().is_none() {
            return;
        }
        let arrows = [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_PRIOR, VK_NEXT];
        if arrows.into_iter().any(held) || self.gliding() || self.is_held() {
            return self.preview_timer(TIMER_NEXT, AFTER);
        }
        let Some((path, stamp)) = self.next_picture() else {
            return;
        };
        let room = self.preview.room;
        let p = &mut self.preview;
        p.tickets += 1;
        let ticket = p.tickets;
        let ask = Ask::Picture {
            ticket,
            path: listing::wide(path.as_os_str()),
            room,
        };
        p.next = Some(Next {
            path,
            stamp,
            room,
            ticket,
            began: false,
            ready: None,
        });
        self.tell_helper(ask);
    }

    fn next_picture(&self) -> Option<(PathBuf, (u64, u64))> {
        let pane = self.tabs.now.pane();
        let view = &pane.view;
        if !matches!(pane.here(), Location::Folder(_)) || pane.loading || view.count_selected() != 1
        {
            return None;
        }
        let i = view.selected?.checked_add_signed(self.preview.way.step)?;
        let (kind, path) = pane.item(i)?;
        let facts = view.items.facts(i);
        let picture = kind.is_file()
            && facts.modified != 0
            && preview::kind(view.items.name(i)) == preview::Kind::Picture;
        let drive = self.sidebar.drive_of(&path)?.kind;
        let near = matches!(drive, DriveKind::Fixed | DriveKind::Removable);
        let free = self.preview.held.as_ref() != Some(&listing::volume(&path));
        (picture && near && free).then_some((path, (facts.modified, facts.size)))
    }

    /// What the helper says about the next picture. Returns everything else.
    pub fn next_told(&mut self, tell: Tell) -> Option<Tell> {
        let p = &mut self.preview;
        let Some(next) = &mut p.next else {
            return Some(tell);
        };
        match tell {
            Tell::Began(ticket) if ticket == next.ticket => next.began = true,
            Tell::Picture {
                ticket,
                full,
                pixels,
            } if ticket == next.ticket => next.ready = Some((full, pixels)),
            // Why, it says when somebody wants to see it.
            Tell::Failed { ticket, .. } if ticket == next.ticket => p.next = None,
            other => return Some(other),
        }
        None
    }

    /// Something is about to happen to files or drives. While it is read, nobody could rename it.
    pub fn next_let_go(&mut self) {
        let p = &mut self.preview;
        if p.next.take().is_some_and(|next| next.ready.is_none()) {
            // Ending the helper closes its files at once. The present picture needs it no more.
            p.link = None;
            p.ready = false;
        }
    }
}
