//! Movement in Glint's way, a choice beside ours: when it begins in the window. How long it takes and what it looks like is in
//! `src/glints.rs`.

use std::time::Instant;

use super::super::App;
use super::super::controls::Fresh;
use super::super::render::Taken;
use file_explorer::choices::{Movement, Tempo};
use file_explorer::glints::{self, Band, Seen, Settle, Spot};
use file_explorer::grid::{Grid, Rect};
use file_explorer::groups::Label;
use file_explorer::listing::Location;

/// What a pane shows, by the names of the files and the headings of the groups.
type Files = Seen<Vec<u16>, Option<Label>>;
/// The same from before something changed, with the pane and the folder in it.
pub type Before = (usize, Location, Files);

/// What a tab shows: in each pane the folder, and whether as a list.
pub type Shown = Vec<(Location, bool)>;

impl App {
    /// The kind of movement, if things move in Glint's way now.
    pub fn glints(&self) -> Option<Tempo> {
        let chosen = self.choices.movement == Movement::Glint && self.may_move();
        chosen.then_some(self.choices.tempo)
    }

    /// Before each picture of the window. What still moves in another way than the one chosen ends.
    pub fn follow_movement(&mut self) {
        let tempo = self.glints();
        if self.moving.moves.tempo() != tempo {
            self.moving.moves.like_glint(tempo);
            self.moves_ended();
        }
    }

    /// Something above the files is about to go away. A picture of it fades.
    pub fn goes(&mut self, what: Fresh) {
        if self.glints().is_some() {
            self.take_picture(Taken::Sheet(what));
        }
    }

    // Another tab ------------------------------------------------------------

    fn shows(&self) -> Shown {
        let panes = self.tabs.now.panes.iter();
        panes
            .map(|p| (p.here().clone(), p.view.grid.list))
            .collect()
    }

    /// Another tab is about to be shown.
    pub fn tab_leaves(&mut self) -> Option<Shown> {
        self.glints().filter(|_| !self.hold)?;
        self.moves_end();
        let shown = self.shows();
        self.take_picture(Taken::Tab).then_some(shown)
    }

    pub fn tab_comes(&mut self, before: Option<Shown>) {
        let Some(before) = before else { return };
        let same = before == self.shows();
        let frame = self.frame();
        let last = self.area(self.tabs.now.panes.len() - 1).items;
        let first = self.area(0).items;
        let middle = ((first.x + last.x + last.w) / 2.0, frame.height / 2.0);
        self.moving.moves.another_tab(same, middle);
        self.moving.changed.set(true);
    }

    // Another size ------------------------------------------------------------

    /// The point of the files that stays where it is: below the mouse, or their middle.
    fn pivot(&self, p: usize) -> (f32, f32) {
        let area = self.area(p).items;
        match area.contains(self.mouse.0, self.mouse.1) {
            true => self.mouse,
            false => (area.x + area.w / 2.0, area.y + area.h / 2.0),
        }
    }

    /// The tiles of a pane are about to have this size. Returns how large their pictures were. The tiles themselves often stay as
    /// wide as they were, to fill the page.
    pub fn size_leaves(&mut self, p: usize, size: u32) -> Option<f32> {
        self.glints().filter(|_| !self.hold)?;
        let grid = &self.tabs.now.panes[p].view.grid;
        if grid.list || grid.cards || grid.count == 0 || grid.sizes.with(false, size) == grid.sizes
        {
            return None;
        }
        let large = grid.icon();
        self.moves_end();
        self.take_picture(Taken::Files(p)).then_some(large)
    }

    pub fn size_comes(&mut self, p: usize, before: Option<f32>) {
        let Some(before) = before else { return };
        let ratio = self.tabs.now.panes[p].view.grid.icon() / before.max(1.0);
        let around = self.pivot(p);
        self.moving.moves.sized(p, ratio, around);
        self.moving.changed.set(true);
    }

    /// The wheel or a key asked for a larger or smaller size, and there may be none. Returns whether that is worth showing: once
    /// for each turn of the wheel.
    pub fn wheel_ends(&mut self, by: i32, ends: bool) -> bool {
        let (now, larger) = (Instant::now(), by > 0);
        let last = self.moving.spin.filter(|(at, way, _)| {
            now.duration_since(*at).as_secs_f64() < glints::SPIN && *way == larger
        });
        let gave = last.is_some_and(|l| l.2);
        self.moving.spin = Some((now, larger, gave || ends));
        ends && !gave
    }

    /// There is no such size, so the page gives a little and comes back.
    pub fn gives(&mut self, p: usize, larger: bool) {
        if self.glints().is_some() && !self.hold {
            self.moves_end();
            let around = self.pivot(p);
            self.moving.moves.bump(p, larger, around);
            self.moving.changed.set(true);
        }
    }

    // Between list and grid ----------------------------------------------------

    pub fn view_leaves(&mut self, p: usize) -> Option<Vec<(Grid, f64, Rect)>> {
        let pane = &self.tabs.now.panes[p];
        self.glints()
            .filter(|_| !self.hold && !pane.loading && pane.state().is_none())?;
        self.moves_end();
        let places = self.places_of_files();
        self.take_picture(Taken::Files(p)).then_some(places)
    }

    pub fn view_comes(&mut self, p: usize, before: Option<Vec<(Grid, f64, Rect)>>) {
        let Some(before) = before else { return };
        let grid = &self.tabs.now.panes[p].view.grid;
        if before[p].0.list != grid.list && before[p].0.count == grid.count {
            self.moving.moves.fly(p);
            self.moving.places = before;
            self.moving.changed.set(true);
        } else {
            self.moves_ended();
        }
    }

    // Files that come and go -----------------------------------------------------

    /// Files may be about to come or go in one of these panes. Returns what the first one shows that is a usual folder.
    pub fn files_before(&mut self, panes: impl IntoIterator<Item = usize>) -> Option<Before> {
        self.glints().filter(|_| !self.hold && !self.gliding())?;
        let usual = |p: &usize| {
            let pane = &self.tabs.now.panes[*p];
            pane.shows_here() && !pane.view.grid.cards && pane.state().is_none()
        };
        let p = panes.into_iter().find(usual)?;
        let settling = self.moving.moves.settles();
        if self.moving.moves.going() && settling.is_none() {
            return None;
        }
        let same = self.moving.moves.pane() == Some(p);
        let seen = self.seen(p, 2, settling.filter(|_| same), false);
        let here = self.tabs.now.panes[p].here().clone();
        self.take_picture(Taken::Rows(p)).then_some((p, here, seen))
    }

    /// What a pane shows, with so many times as many rows beside it as can move there. If they are on their way, where they are
    /// drawn. `all` groups are told of when some are folded or opened, since those come from anywhere.
    fn seen(&self, p: usize, more: usize, on_way: Option<(&Settle, f32)>, all: bool) -> Files {
        let view = &self.tabs.now.panes[p].view;
        let (grid, scroll) = (&view.grid, view.scroll);
        let shape = grid.shape();
        let beside = more * (glints::MOST + shape.columns);
        let visible = grid.visible(scroll);
        let near = visible.start.saturating_sub(beside)..(visible.end + beside).min(grid.count);
        let parts = grid.parts.as_deref();
        let of = |i: usize| parts.map_or(0, |parts| parts.of(i));
        let heads = grid.heads_visible(scroll);
        let some = if all {
            grid.count + heads.end
        } else {
            more * glints::MOST
        };
        let first = of(near.start).min(heads.start.saturating_sub(some));
        let last = match parts {
            Some(parts) => {
                (of(near.end.max(1) - 1) + 1).max((heads.end + some).min(parts.all.len()))
            }
            None => 1,
        };
        let band = |k: usize| Band {
            label: parts.map(|parts| parts.all[k].label.clone()),
            k,
            top: grid.group_top(k, scroll),
            count: parts.map_or(grid.count, |parts| parts.end(k) - parts.all[k].start),
            folded: parts.is_some_and(|parts| parts.all[k].folded),
            off: on_way.map_or(0.0, |(settle, left)| settle.below(k, left)),
        };
        let spot = |i: usize| {
            let k = of(i);
            Spot {
                name: view.items.name(i).to_vec(),
                band: k - first,
                at: i - parts.map_or(0, |parts| parts.all[k].start),
                off: on_way.map_or(0.0, |(settle, left)| settle.beside(i, left)),
            }
        };
        Seen {
            shape,
            room: self.area(p).items.h,
            bands: (first..last).map(band).collect(),
            first: near.start,
            spots: near.map(spot).collect(),
        }
    }

    pub fn files_settle(&mut self, before: Option<Before>) {
        self.settle(before, false);
    }

    /// Groups are about to be folded or opened.
    pub fn groups_before(&mut self, p: usize) -> Option<Before> {
        let mut before = self.files_before([p])?;
        before.2 = self.seen(p, 2, None, true);
        Some(before)
    }

    pub fn groups_settle(&mut self, before: Before) {
        self.settle(Some(before), true);
    }

    fn settle(&mut self, before: Option<Before>, folds: bool) {
        let Some((p, here, before)) = before else {
            return;
        };
        let pane = &self.tabs.now.panes[p];
        let same = pane.shows_here() && pane.shown.1 == here;
        let settle = same.then(|| Settle::between(&before, &self.seen(p, 1, None, folds), folds));
        match settle.flatten() {
            Some(files) => self.moving.moves.settle(p, files),
            None => {
                self.moving.moves.end();
                self.moves_ended();
            }
        }
        self.redraw();
    }
}
