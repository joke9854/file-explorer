//! Up to three pictures look out of a folder while the mouse rests on it. One worker looks at the first items of one folder,
//! only on drives of this PC, and only at the thumbnails that Windows has already. No file is opened for it.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::ahead::may_be_read;
use super::icons::Picture;
use super::render::{Hit, On, folded_extension};
use super::shell::Com;
use super::thumbs::{self, Effort, Found, Source};
use super::{App, News};
use file_explorer::grid::PEEKS_FROM;
use file_explorer::listing::{self, Kind};
use file_explorer::preview;

pub const TIMER_PEEK: usize = 28;
/// The mouse has to rest for so long.
const RESTS: u32 = 150;
/// So many items are looked at.
const FIRST: usize = 128;
/// So many pictures look out.
const MOST: usize = 3;

/// Which folder: the number of the opened folder it is in, and its path there.
#[derive(Clone, Debug, PartialEq)]
pub struct Which {
    pub shown: u64,
    pub path: Vec<u16>,
}

/// The worker, which is stopped by the flag.
#[derive(Default)]
pub struct Peek {
    of: Option<(Which, Arc<AtomicBool>)>,
}

impl Peek {
    /// Lets go of the folder at once: while it is read, nobody can rename those above it.
    pub fn stop(&mut self) {
        if let Some((_, stop)) = self.of.take() {
            stop.store(true, Relaxed);
        }
    }
}

/// The pictures of the first files that have one.
fn look(path: &Path, hidden: bool, room: (u32, u32), stop: &AtomicBool) -> Option<Vec<Picture>> {
    if !may_be_read(path) {
        return None;
    }
    let mut files = Vec::new();
    // On Windows the attributes come with the list and cost no extra access.
    for entry in std::fs::read_dir(path).ok()?.take(FIRST) {
        if stop.load(Relaxed) {
            return None;
        }
        let entry = entry.ok()?;
        let Ok(facts) = entry.metadata() else {
            continue;
        };
        let attributes = facts.file_attributes();
        let shown = hidden || !listing::hidden(attributes);
        let name = listing::wide(&entry.file_name());
        let picture = matches!(
            preview::kind(&name),
            preview::Kind::Picture | preview::Kind::Video
        );
        if picture && shown && !facts.is_dir() && !listing::only_online(attributes) {
            files.push((entry.path(), folded_extension(&name)));
        }
    }
    let _com = Com::start();
    let mut source = Source::default();
    let mut out = Vec::new();
    for (path, ext) in files {
        if stop.load(Relaxed) {
            return None;
        }
        if thumbs::known_type(&ext).is_none() {
            thumbs::find_type(&ext);
        }
        if thumbs::known_type(&ext) == Some(true)
            && let Found::Picture(picture) = source.load(&path, room, Effort::Look)
        {
            out.push(picture);
            if out.len() == MOST {
                break;
            }
        }
    }
    Some(out)
}

impl App {
    /// Something else is under the mouse now.
    pub fn peek_hover(&mut self) {
        let now = self.folder_to_peek();
        let same = |of: &Which| now.as_ref().is_some_and(|n| n.0 == *of);
        if self.peek.of.as_ref().is_some_and(|(of, _)| same(of)) {
            return;
        }
        self.peek.stop();
        let moves = self.may_move();
        if let Some(r) = &mut self.renderer
            && r.peek_ends(moves)
        {
            self.redraw();
        }
        unsafe {
            if now.is_some() {
                SetTimer(Some(self.hwnd), TIMER_PEEK, RESTS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_PEEK);
            }
        }
    }

    /// The folder under the mouse, if pictures can look out of it. One with an icon of its own keeps that.
    fn folder_to_peek(&self) -> Option<(Which, PathBuf)> {
        let Some(Hit::Pane(p, On::Item(i))) = self.hover else {
            return None;
        };
        let pane = &self.tabs.now.panes[p];
        let grid = &pane.view.grid;
        if !self.choices.peek
            || self.bench.is_some()
            || grid.list
            || grid.cards
            || grid.icon() < PEEKS_FROM
        {
            return None;
        }
        let (kind, path) = pane.item(i)?;
        let plain = kind == Kind::Folder && !pane.view.items.facts(i).own_icon;
        let which = Which {
            shown: pane.shown.0,
            path: pane.view.items.path(i).into_owned(),
        };
        plain.then_some((which, path))
    }

    /// The mouse has rested there for a moment.
    pub fn peek_now(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_PEEK) };
        let Some((which, path)) = self.folder_to_peek() else {
            return;
        };
        if self.is_held() || self.mouse_is_down() || self.gliding() || self.tabs.now.loading() {
            return;
        }
        let Some(r) = &self.renderer else { return };
        let Some(pane) = self
            .tabs
            .now
            .panes
            .iter()
            .find(|p| p.shown.0 == which.shown)
        else {
            return;
        };
        let room = r.peek_room(pane.view.grid.icon());
        self.peek.stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.peek.of = Some((which.clone(), stop.clone()));
        let (hidden, post) = (self.show_hidden, self.post.clone());
        std::thread::spawn(move || {
            if let Some(pictures) = look(&path, hidden, room, &stop)
                && !pictures.is_empty()
            {
                post.send(News::Peek(which, pictures));
            }
        });
    }

    /// The pictures are there.
    pub fn peek_is(&mut self, which: Which, pictures: Vec<Picture>) {
        if self.peek.of.as_ref().is_none_or(|(of, _)| *of != which) || self.is_held() {
            return;
        }
        let moves = self.may_move();
        if let Some(r) = &mut self.renderer
            && r.peek_begins(which, &pictures, moves).is_ok()
        {
            self.redraw();
        }
    }
}
