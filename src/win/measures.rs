//! Dimensions of pictures and videos, and lengths of videos and sounds: for the details of a file, and for the
//! thumbnails of videos. A helper with few rights opens the files, one after the other, and only those on screen.

use std::collections::HashMap;
use std::path::PathBuf;

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::App;
use super::preview::Link;
use file_explorer::listing::wide;
use file_explorer::messages::{Ask, Tell};
use file_explorer::preview::{self, Kind};

/// Other helpers have smaller numbers, or much larger ones.
const FIRST_LINK: u64 = 1 << 62;
pub const TIMER_MEASURE: usize = 22;
/// A file that takes longer is given up.
const PATIENCE: u32 = 5000;
/// So long after the last file, the helper ends.
const REST: u32 = 15_000;
const MOST_KEPT: usize = 1000;

/// A file as it was when it was looked at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Which {
    pub path: PathBuf,
    pub modified: u64,
    pub size: u64,
}

/// Zero for whatever is not known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measured {
    pub size: (u32, u32),
    pub seconds: f64,
}

#[derive(Default)]
pub struct Measures {
    known: HashMap<Which, Measured>,
    /// On screen and not yet known, and the one whose details are shown, which comes first.
    wanted: Vec<Which>,
    first: Option<Which>,
    /// The one that the helper looks at.
    asked: Option<Which>,
    link: Option<Link>,
    links: u64,
    ticket: u64,
}

impl Measures {
    pub fn get(&self, which: &Which) -> Option<Measured> {
        self.known.get(which).copied()
    }
}

impl App {
    /// For the details of a file, if its kind has any of this.
    pub fn measured(&mut self, which: Which) -> Option<Measured> {
        let name = wide(which.path.as_os_str());
        if !matches!(
            preview::kind(&name),
            Kind::Picture | Kind::Video | Kind::Sound
        ) {
            return None;
        }
        let known = self.measures.get(&which);
        if known.is_none() {
            self.measures.first = Some(which);
            self.measure_next();
        }
        known
    }

    /// What the last frame would have liked to know.
    pub fn measure(&mut self, wanted: Vec<Which>) {
        self.measures.wanted = wanted;
        if !self.measures.wanted.is_empty() {
            self.measure_next();
        }
    }

    fn measure_next(&mut self) {
        let m = &mut self.measures;
        if m.asked.is_some() {
            return;
        }
        let next = m.first.take().or_else(|| match m.wanted.is_empty() {
            true => None,
            false => Some(m.wanted.remove(0)),
        });
        if let Some(next) = next {
            m.ticket += 1;
            let link = m.link.get_or_insert_with(|| {
                m.links += 1;
                Link::new(FIRST_LINK + m.links, self.post.clone())
            });
            let path = wide(next.path.as_os_str());
            link.ask(Ask::Measure {
                ticket: m.ticket,
                picture: preview::kind(&path) == Kind::Picture,
                path,
            });
            m.asked = Some(next);
        }
        let wait = if m.asked.is_some() { PATIENCE } else { REST };
        if m.link.is_some() {
            unsafe { SetTimer(Some(self.hwnd), TIMER_MEASURE, wait, None) };
        }
    }

    /// Whether this came from this helper, or one before it.
    pub fn measure_told(&mut self, id: u64, tell: &Tell) -> bool {
        if id < FIRST_LINK {
            return false;
        }
        let m = &self.measures;
        if let Tell::Measured {
            ticket,
            size,
            seconds,
        } = *tell
            && ticket == m.ticket
            && m.link.as_ref().is_some_and(|l| l.id == id)
        {
            self.keep_measured(Measured { size, seconds });
        }
        true
    }

    pub fn measure_ended(&mut self, id: u64) -> bool {
        if self.measures.link.as_ref().is_some_and(|l| l.id == id) {
            self.measures.link = None;
            // Whatever is in this file, it is not tried again.
            self.keep_measured(Measured::default());
        }
        id >= FIRST_LINK
    }

    /// It took too long, or there was nothing to do for a while.
    pub fn measure_timer(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MEASURE) };
        self.measures.link = None;
        self.keep_measured(Measured::default());
    }

    /// Closes all files at once. They are looked at again when they are still on screen.
    pub fn measure_let_go(&mut self) {
        self.measures.link = None;
        self.measures.asked = None;
    }

    fn keep_measured(&mut self, measured: Measured) {
        let m = &mut self.measures;
        let Some(which) = m.asked.take() else { return };
        if m.known.len() >= MOST_KEPT {
            m.known.clear();
        }
        m.wanted.retain(|w| *w != which);
        m.known.insert(which, measured);
        self.fill_card();
        self.measure_next();
        self.redraw();
    }
}
