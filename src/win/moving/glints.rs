//! Movement in Glint's way, a choice beside ours: when it begins in the window. How long it takes and what it looks like is in
//! `src/glints.rs`.

use std::ops::Range;
use std::time::Instant;

use super::super::App;
use super::super::controls::Fresh;
use super::super::render::Taken;
use file_explorer::choices::{Movement, Tempo};
use file_explorer::glints::{self, Settle};
use file_explorer::grid::{Grid, Rect};
use file_explorer::listing::Location;

/// A row of the list before it changed: its name, its place, and how far beside that it was drawn.
type Rows = Vec<(Vec<u16>, f32, f32)>;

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

    /// Files may be about to come or go in one of these panes. Returns the rows as they are, of the first one that is a plain
    /// list.
    pub fn rows_before(&mut self, panes: Range<usize>) -> Option<(usize, Location, Rows)> {
        self.glints()
            .filter(|_| !self.hold && !self.gliding() && self.renaming.is_none())?;
        let plain = |p: &usize| {
            let pane = &self.tabs.now.panes[*p];
            let grid = &pane.view.grid;
            let usual = grid.list && !grid.below && !grid.cards && grid.parts.is_none();
            usual && !pane.loading && !pane.shows_results() && pane.state().is_none()
        };
        let p = panes.into_iter().find(plain)?;
        let settling = self.moving.moves.settles();
        if self.moving.moves.going() && settling.is_none() {
            return None;
        }
        let view = &self.tabs.now.panes[p].view;
        let same = self.moving.moves.pane() == Some(p);
        let settling = settling.filter(|_| same);
        let beside = |i| settling.map_or(0.0, |(rows, left)| rows.beside(i, left));
        let near = near(&view.grid, view.scroll, 2 * glints::MOST);
        let row = |i| {
            let y = view.grid.tile(i, view.scroll).y;
            (view.items.name(i).to_vec(), y, beside(i))
        };
        let rows = near.map(row).collect();
        let here = self.tabs.now.panes[p].here().clone();
        self.take_picture(Taken::Rows(p)).then_some((p, here, rows))
    }

    pub fn rows_settle(&mut self, before: Option<(usize, Location, Rows)>) {
        let Some((p, here, before)) = before else {
            return;
        };
        let pane = &self.tabs.now.panes[p];
        let grid = &pane.view.grid;
        let settle = (grid.list && !pane.loading && *pane.here() == here).then(|| {
            let near = near(grid, pane.view.scroll, glints::MOST);
            let first = near.start;
            let row = |i| {
                (
                    pane.view.items.name(i).to_vec(),
                    grid.tile(i, pane.view.scroll).y,
                )
            };
            let now: Vec<_> = near.map(row).collect();
            Settle::between(
                &before,
                &now,
                first,
                grid.row_height(),
                self.area(p).items.h,
            )
        });
        match settle.flatten() {
            Some(rows) => self.moving.moves.settle(p, rows),
            None => {
                self.moving.moves.end();
                self.moves_ended();
            }
        }
        self.redraw();
    }
}

/// The rows on screen and some beside it.
fn near(grid: &Grid, scroll: f64, more: usize) -> Range<usize> {
    let visible = grid.visible(scroll);
    visible.start.saturating_sub(more)..(visible.end + more).min(grid.count)
}
