//! Tabs, folders and the preview move when they are opened or closed: when that begins and ends in the window. How it looks is
//! in `moves.rs`. Everything can be used at once; the next key or click ends what still moves.

pub mod bench;
mod glints;

use std::cell::Cell;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::pane::Pane;
use super::render::{TabIcon, Taken};
use super::{App, system};
use file_explorer::choices::Movement;
use file_explorer::grid::{Grid, Rect};
use file_explorer::listing::{Location, os_string};
use file_explorer::motion::{Pace, Patient};
use file_explorer::moves::{Moves, Row, Way};
use std::path::PathBuf;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

/// A folder that took longer to read just appears.
const QUICK: Duration = Duration::from_millis(250);
/// A movement that was ended by the key or click that begins the next one goes on from where it was.
const JUST_NOW: Duration = Duration::from_millis(50);

/// Until then everything handed to the screen can be seen, and Windows tells about it.
pub const SEEN_BY_THEN: u32 = 80;
pub const TIMER_SEEN: usize = 32;
/// While something moves, pictures that come and fade in are seen at every third refresh.
const PICTURES_EVERY: u32 = 3;

/// How one went away from a folder, which it was, and where on screen the next one was in it.
type Left = (Way, Location, Option<(f32, f32)>);

#[derive(Default)]
pub struct Moving {
    pub moves: Moves,
    /// Something in the window has changed, so that the pictures of what moves are drawn again.
    pub changed: Cell<bool>,
    /// Only a picture came, which can wait for a moment, and how many steps ago the files were drawn.
    pub came: Cell<bool>,
    pub steps: Cell<u32>,
    /// The tab that was closed: its words, its icon, and where it was.
    pub closed: Option<(String, TabIcon, f32, f32)>,
    /// Where the files were, while they go to new places.
    pub places: Vec<(Grid, f64, Rect)>,
    clock: Patient,
    pub pace: Pace,
    /// How many times slower than usual everything moves.
    slowed: f64,
    /// The last turn of the wheel that changed sizes: when, which way, and whether the page gave already.
    spin: Option<(Instant, bool, bool)>,
    /// Where the raised tab was when the last movement was ended.
    broken_off: Option<(Instant, (f32, f32))>,
    /// When the panes were told to show something else.
    pub asked: [Option<Instant>; 2],
    /// A folder is there but was not on screen yet: when it was asked for.
    opening: Option<Instant>,
    /// How long the last one took from there until it could be seen, in milliseconds.
    pub opened: f64,
}

/// How many times as long everything takes in tests that take pictures of what is on its way.
pub fn slowly() -> f64 {
    static TIMES: OnceLock<f64> = OnceLock::new();
    let times = || std::env::var("FILE_EXPLORER_TEST_SLOW_MOVES").ok();
    *TIMES.get_or_init(|| times().and_then(|v| v.parse().ok()).unwrap_or(1.0))
}

impl App {
    pub fn may_move(&self) -> bool {
        self.choices.movement != Movement::Off
            && !self.controls.look.still
            && self
                .bench
                .as_ref()
                .is_none_or(|b| b.moves.as_ref().is_some_and(|m| m.moves()))
            && self.renderer.is_some()
    }

    /// Whether something moves now. It waits while nothing is drawn because a tab is being read.
    pub fn moving(&self) -> bool {
        self.moving.moves.going() && !self.hold
    }

    /// Everything is where it belongs, at once.
    pub fn moves_end(&mut self) {
        if !self.moving.moves.going() {
            return;
        }
        let at = self.tab_row().raised;
        self.moving.broken_off = Some((Instant::now(), at));
        self.moving.moves.end();
        self.moves_ended();
        self.redraw();
    }

    fn moves_ended(&mut self) {
        self.moving.closed = None;
        self.moving.places.clear();
        if let Some(r) = &mut self.renderer {
            r.moves_end();
        }
    }

    /// Goes on by one refresh of the screen.
    pub fn moves_step(&mut self) {
        if !self.moving() {
            return;
        }
        let test = |name| std::env::var(name).ok().and_then(|v| v.parse().ok());
        let mut waits = 0.0;
        let said = self.screen_period();
        let period = self.moving.pace.period(said);
        let (now, rate) = system::ticks();
        let now = now as f64 / rate;
        if self.moving.moves.starts() {
            // Files that glide are there already, and are only looked at again.
            if self.tabs.now.loading() && self.moving.moves.settles().is_none() {
                self.moving.moves.without_files();
            }
            // Tests take pictures of what is on the way.
            self.moving.slowed = slowly();
            // And try a first picture that takes long to draw.
            waits = test("FILE_EXPLORER_TEST_SLOW_FIRST").unwrap_or(0.0);
            self.moving.clock.start();
            self.moves_seen();
            let frames = self.renderer.as_ref().map_or(0, |r| r.frames());
            self.moving.pace.start_short(frames);
        }
        let passed = self.moving.clock.next(now, period);
        self.moving.moves.tick(passed / self.moving.slowed);
        std::thread::sleep(Duration::from_secs_f64(waits / 1000.0));
        if !self.moving.moves.going() {
            self.moves_ended();
        }
    }

    /// A picture is there that belongs to the files. While something moves, the files are not drawn again for each of them.
    pub fn picture_seen(&self) {
        if self.moving() {
            self.moving.came.set(true);
        } else {
            self.redraw();
        }
    }

    /// Whether this step draws the files again, because of pictures that came or are fading in. Drawing all of them takes much longer
    /// than moving what was drawn, so a movement would miss refreshes if every step did.
    pub fn pictures_due(&self, fading: bool) -> bool {
        let steps = self.moving.steps.get() + 1;
        self.moving.steps.set(steps);
        let due = !self.moving() || steps >= PICTURES_EVERY;
        due && (fading || self.moving.came.get())
    }

    /// A picture was handed to the screen while something moved.
    pub fn moves_shown(&mut self) {
        if let Some(r) = &self.renderer {
            let (now, rate) = system::ticks();
            let shown = r.shown();
            let now = now as f64 / rate;
            self.moving.clock.shown(now);
            self.moving.pace.frame(now, shown, rate, self.period);
        }
        if !self.moving.moves.going() {
            unsafe { SetTimer(Some(self.hwnd), TIMER_SEEN, SEEN_BY_THEN, None) };
        }
    }

    /// The last pictures of a movement can be seen by now, so Windows can tell about them too.
    pub fn moves_seen(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_SEEN) };
        if let Some(r) = self.renderer.as_ref().filter(|_| self.moving.pace.waits()) {
            let rate = system::ticks().1;
            self.moving.pace.ends(r.shown(), rate, self.period);
        }
    }

    /// Where the tabs are.
    pub fn tab_row(&self) -> Row {
        let strip = self.strip();
        let shown = self.tabs.at();
        let tab = strip.tab(shown);
        let raised = self.moving.moves.raised((tab.x, tab.w));
        let just = self.moving.broken_off.filter(|b| b.0.elapsed() < JUST_NOW);
        Row {
            lefts: (0..strip.count).map(|i| strip.tab(i).x).collect(),
            raised: just.map_or(raised, |b| b.1),
            shown,
            plus: strip.plus().x,
        }
    }

    /// Another tab is shown, or one was closed.
    pub fn tabs_moved(&mut self, before: Row, closed: Option<(usize, String, TabIcon)>) {
        self.moving.broken_off = None;
        if !self.may_move() {
            return;
        }
        let strip = self.strip();
        let gone = closed.as_ref().map(|c| c.0);
        let width = strip.tab(0).w;
        self.moving.closed = closed.and_then(|(i, title, icon)| {
            let left = *before.lefts.get(i)?;
            Some((title, icon, left, width))
        });
        self.moving.moves.tabs(before, self.tabs.at(), gone);
        self.moving.changed.set(true);
    }

    /// Draws a part of the window as it is now, to show how it goes away.
    pub fn take_picture(&mut self, what: Taken) -> bool {
        self.may_move() && self.draw_what(None, Some(what)).is_ok()
    }

    /// The contents of a pane are about to be replaced. Returns the way from there to what comes, and where that is, if
    /// it is on screen.
    pub fn folder_leaves(&mut self, p: usize) -> Option<Left> {
        let pane = &self.tabs.now.panes[p];
        let (generation, from) = pane.shown.clone();
        let quick = self.moving.asked[p].is_some_and(|t| t.elapsed() < QUICK);
        let asked = self.moving.asked[p].take();
        // Refreshing is no opening.
        if let Some(asked) = asked.filter(|_| from != *pane.here()) {
            self.filling.of_folder(asked);
        }
        self.moving.opening = asked;
        let usual = generation != 0 && !pane.view.grid.below && !pane.shows_results();
        if !usual || !quick || self.hold || !self.may_move() {
            return None;
        }
        let to = pane.here().clone();
        let way = Way::between(&from, &to)?;
        let at = (way == Way::In).then(|| self.place_in(p, &from, &to));
        self.take_picture(Taken::Files(p))
            .then_some((way, from, at.flatten()))
    }

    /// The new contents are there.
    pub fn folder_comes(&mut self, p: usize, left: Left) {
        let (way, from, at) = left;
        let here = self.tabs.now.panes[p].here().clone();
        let at = match way {
            Way::Out => self.place_in(p, &here, &from),
            _ => at,
        };
        let area = self.area(p);
        let room = area.items;
        let middle = (room.x + room.w / 2.0, room.y + room.h / 2.0);
        self.moving.moves.folder(p, way, at.unwrap_or(middle));
        self.moving.changed.set(true);
    }

    /// The middle of the selected item of a pane, if it is what one comes from or goes to.
    fn place_in(&self, p: usize, shown: &Location, what: &Location) -> Option<(f32, f32)> {
        let (pane, area) = (&self.tabs.now.panes[p], self.area(p));
        let i = pane.view.selected?;
        let name = PathBuf::from(os_string(&pane.view.items.path(i)));
        let path = match shown {
            Location::Folder(folder) => folder.join(name),
            _ => name,
        };
        if *what != Location::Folder(path) {
            return None;
        }
        let r = pane.view.grid.tile(i, pane.view.scroll);
        let y = (r.y + r.h / 2.0).clamp(0.0, area.items.h);
        Some((area.items.x + r.x + r.w / 2.0, area.items.y + y))
    }

    /// Where the files are, before there are other columns.
    pub fn places_of_files(&self) -> Vec<(Grid, f64, Rect)> {
        let panes = self.tabs.now.panes.iter().enumerate();
        let place = |(p, pane): (usize, &Pane)| {
            (pane.view.grid.clone(), pane.view.scroll, self.area(p).items)
        };
        panes.map(place).collect()
    }

    /// The preview was opened or closed. When it closes, its picture was taken before.
    pub fn preview_moves(&mut self, opens: bool, places: Vec<(Grid, f64, Rect)>) {
        if self.may_move() {
            // In Glint's way the files are at their new places at once.
            if self.glints().is_none() {
                self.moving.places = places;
            }
            self.moving.moves.preview(opens);
            self.moving.changed.set(true);
        }
    }

    /// Groups were folded or opened. A picture of the files before was taken.
    pub fn groups_move(&mut self, p: usize, places: Vec<(Grid, f64, Rect)>) {
        if self.may_move() {
            self.moving.places = places;
            self.moving.moves.fold(p);
            self.moving.changed.set(true);
        } else if let Some(r) = &mut self.renderer {
            r.moves_end();
        }
    }

    /// The window was drawn.
    pub fn opened_shown(&mut self) {
        if !self.tabs.now.loading()
            && let Some(asked) = self.moving.opening.take()
        {
            self.moving.opened = asked.elapsed().as_secs_f64() * 1000.0;
        }
    }

    pub fn moving_text(&self) -> String {
        let s = self.moving.pace.summary();
        let opened = format!(
            "Last folder on screen after: {:.0} ms\nRead in advance: {} folders, {} pictures",
            self.moving.opened, self.ahead.used, self.preview.way.used
        );
        let opened = match self.archives.used {
            Some((by, took, (stored, all))) => {
                let mb = |bytes: u64| bytes >> 20;
                let stored = match all {
                    0 => String::new(),
                    _ => format!(", {} of {} MB only stored", mb(stored), mb(all)),
                };
                format!(
                    "{opened}\nLast archive: {by}, {:.1} s{stored}",
                    took.as_secs_f64()
                )
            }
            None => opened,
        };
        let opened = match self.weights.last {
            Some((folders, took)) => format!(
                "{opened}\nLast folder counted: {folders} folders, {:.1} s",
                took.as_secs_f64()
            ),
            None => opened,
        };
        if s.refreshes == 0 {
            return format!("Moving: none yet\n{opened}");
        }
        format!(
            "Moving: {} of {} missed, longest {:.0} ms\n{opened}",
            s.missed,
            s.refreshes,
            s.longest * 1000.0
        )
    }
}
