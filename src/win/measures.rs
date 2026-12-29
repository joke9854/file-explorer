//! Dimensions of pictures and videos, and lengths of videos and sounds: for the details of a file, and for the
//! thumbnails of videos. Also the first page of a document as its thumbnail, where no program makes one. A helper with
//! few rights opens the files, one after the other, and only those on screen.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::App;
use super::icons::{Origin, Picture};
use super::preview::Link;
use super::thumbs::{Stamp, Thumb};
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

/// A document whose first page is wanted as a thumbnail.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub thumb: Thumb,
    pub stamp: Stamp,
    pub path: PathBuf,
}

/// What the helper has to do with one file.
#[derive(Clone, Debug, PartialEq)]
enum Job {
    Measure(Which),
    Cover(Cover),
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
    wanted: VecDeque<Job>,
    first: Option<Which>,
    /// The one that the helper looks at.
    asked: Option<Job>,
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
    pub fn measure(&mut self, wanted: Vec<Which>, covers: Vec<Cover>) {
        let wanted = wanted.into_iter().map(Job::Measure);
        self.measures.wanted = wanted.chain(covers.into_iter().map(Job::Cover)).collect();
        if !self.measures.wanted.is_empty() {
            self.measure_next();
        }
    }

    fn measure_next(&mut self) {
        let m = &mut self.measures;
        if m.asked.is_some() {
            return;
        }
        let first = m.first.take().map(Job::Measure);
        let next = first.or_else(|| m.wanted.pop_front());
        if let Some(next) = next {
            m.ticket += 1;
            let link = m.link.get_or_insert_with(|| {
                m.links += 1;
                Link::new(FIRST_LINK + m.links, self.post.clone())
            });
            let ticket = m.ticket;
            link.ask(match &next {
                Job::Measure(which) => {
                    let path = wide(which.path.as_os_str());
                    let picture = preview::kind(&path) == Kind::Picture;
                    Ask::Measure {
                        ticket,
                        picture,
                        path,
                    }
                }
                Job::Cover(cover) => Ask::Cover {
                    ticket,
                    path: wide(cover.path.as_os_str()),
                    room: cover.stamp.room,
                },
            });
            m.asked = Some(next);
        }
        let wait = if m.asked.is_some() { PATIENCE } else { REST };
        if m.link.is_some() {
            unsafe { SetTimer(Some(self.hwnd), TIMER_MEASURE, wait, None) };
        }
    }

    /// Gives back what came from another helper.
    pub fn measure_told(&mut self, id: u64, tell: Tell) -> Option<Tell> {
        if id < FIRST_LINK {
            return Some(tell);
        }
        let m = &self.measures;
        let now = m.link.as_ref().is_some_and(|l| l.id == id);
        match tell {
            Tell::Measured {
                ticket,
                size,
                seconds,
            } if now && ticket == m.ticket => {
                self.job_done(Measured { size, seconds }, None);
            }
            Tell::Picture { ticket, pixels, .. } if now && ticket == m.ticket => {
                let picture = Picture {
                    width: pixels.width,
                    height: pixels.height,
                    pixels: pixels.bytes,
                };
                self.job_done(Measured::default(), Some(picture));
            }
            Tell::Failed { ticket, .. } if now && ticket == m.ticket => {
                self.job_done(Measured::default(), None);
            }
            _ => {}
        }
        None
    }

    pub fn measure_ended(&mut self, id: u64) -> bool {
        if self.measures.link.as_ref().is_some_and(|l| l.id == id) {
            self.measures.link = None;
            // Whatever is in this file, it is not tried again.
            self.job_done(Measured::default(), None);
        }
        id >= FIRST_LINK
    }

    /// It took too long, or there was nothing to do for a while.
    pub fn measure_timer(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MEASURE) };
        self.measures.link = None;
        self.job_done(Measured::default(), None);
    }

    /// Closes all files at once. They are looked at again when they are still on screen.
    pub fn measure_let_go(&mut self) {
        self.measures.link = None;
        self.measures.asked = None;
    }

    /// Nothing is known, and there is no picture, when it did not work.
    fn job_done(&mut self, measured: Measured, picture: Option<Picture>) {
        let m = &mut self.measures;
        let Some(job) = m.asked.take() else { return };
        m.wanted.retain(|w| *w != job);
        match job {
            Job::Measure(which) => {
                if m.known.len() >= MOST_KEPT {
                    m.known.clear();
                }
                m.known.insert(which, measured);
                self.fill_card();
            }
            // One without a picture keeps its icon, and is not tried again.
            Job::Cover(cover) => self.thumb_is(cover.thumb, cover.stamp, picture, Origin::Made),
        }
        self.measure_next();
        self.redraw();
    }
}
