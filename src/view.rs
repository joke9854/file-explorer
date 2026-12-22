//! What the folder view shows: items, selection and scrolling.

use crate::grid::{Grid, ICONS};
use crate::listing::Listing;
use crate::motion;
use crate::sort;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

/// What is at the top, in a way that also holds when the window gets another size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    first: usize,
    /// How far the top of that item is above the edge.
    offset: f64,
}

#[derive(Default)]
pub struct View {
    pub items: Listing,
    pub grid: Grid,
    pub scroll: f64,
    target: f64,
    pub selected: Option<usize>,
}

impl View {
    pub fn place(&self) -> Place {
        let first = self.grid.visible(self.scroll).start;
        Place {
            first,
            offset: self.scroll - self.grid.row_top(first),
        }
    }

    pub fn show(&mut self, items: Listing, place: Option<Place>, selected: Option<&[u16]>) {
        self.selected = selected.and_then(|n| items.find(n));
        self.grid.extra = 0.0;
        self.take(items);
        self.jump(place.map_or(0.0, |p| self.grid.row_top(p.first) + p.offset));
    }

    fn take(&mut self, items: Listing) {
        self.grid.count = items.len();
        self.grid.groups = items.groups();
        self.grid.hint = items.lacks_favourites();
        self.items = items;
    }

    /// Adds items at the end, so that nothing on screen moves.
    pub fn append(&mut self, more: &Listing) {
        self.items.append(more);
        self.grid.count = self.items.len();
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        if (self.grid.width, self.grid.height) == (width, height) {
            return;
        }
        // Keep the row at the top in place when the number of columns changes.
        let columns = self.grid.columns();
        let first = self.grid.visible(self.scroll).start;
        let offset = self.scroll - self.grid.row_top(first);
        self.grid.width = width;
        self.grid.height = height;
        let scroll = if self.grid.columns() == columns {
            self.scroll
        } else {
            self.grid.row_top(first) + offset
        };
        self.jump(scroll);
    }

    /// Replaces the items with newer or reordered ones, disturbing as little as possible:
    /// the same item stays selected, and what was on screen stays where it was.
    pub fn update(&mut self, items: Listing) {
        let find = |i: usize| Some((i, items.find_from(&self.items, i)?));
        let visible = self.grid.visible(self.scroll);
        let selected = self.selected.and_then(find);
        // At the very top, new items should appear rather than push the rest up out of sight.
        let anchor = if self.scroll == 0.0 {
            None
        } else {
            selected
                .filter(|(old, _)| visible.contains(old))
                .or_else(|| visible.clone().take(50).find_map(find))
        };
        let before = anchor.map(|(old, _)| self.grid.row_top(old));
        self.selected = selected.map(|(_, new)| new);
        self.take(items);
        let moved = match (anchor, before) {
            (Some((_, new)), Some(before)) => self.grid.row_top(new) - before,
            _ => 0.0,
        };
        self.target = self.clamp(self.target + moved);
        self.scroll = self.clamp(self.scroll + moved);
    }

    /// Switches between grid and list, staying at the same place in the folder.
    pub fn set_list(&mut self, list: bool) {
        self.reshape(None, |grid| grid.list = list);
    }

    /// Makes the tiles larger or smaller. Below the smallest ones there is the list.
    /// The item `at` stays where it is, if possible. Returns whether anything changed.
    pub fn zoom(&mut self, by: i32, at: Option<usize>) -> bool {
        let now = if self.grid.list {
            -1
        } else {
            self.grid.level as i32
        };
        let new = (now + by).clamp(-1, ICONS.len() as i32 - 1);
        if new != now {
            self.reshape(at, |grid| {
                grid.list = new < 0;
                grid.level = new.max(0) as usize;
            });
        }
        new != now
    }

    fn reshape(&mut self, at: Option<usize>, change: impl FnOnce(&mut Grid)) {
        let visible = self.grid.visible(self.scroll);
        let first = at
            .or(self.selected)
            .filter(|i| visible.contains(i))
            .unwrap_or(visible.start);
        let offset = (self.grid.row_top(first) - self.scroll).max(0.0);
        change(&mut self.grid);
        self.jump(self.grid.row_top(first) - offset);
    }

    fn clamp(&self, y: f64) -> f64 {
        y.clamp(0.0, self.grid.max_scroll())
    }

    /// Scrolls at once.
    pub fn jump(&mut self, y: f64) {
        self.scroll = self.clamp(y);
        self.target = self.scroll;
    }

    pub fn jump_by(&mut self, dy: f64) {
        self.jump(self.scroll + dy);
    }

    /// Scrolls smoothly over the next frames.
    pub fn glide_by(&mut self, dy: f64) {
        self.target = self.clamp(self.target + dy);
    }

    pub fn moving(&self) -> bool {
        self.scroll != self.target
    }

    pub fn finish(&mut self) {
        self.scroll = self.target;
    }

    pub fn tick(&mut self, seconds: f64) {
        self.scroll = self.target - motion::glide(self.target - self.scroll, seconds);
    }

    /// Reserves room below the last row for a selected name that needs more than its tile.
    pub fn set_overflow(&mut self, overflow: f32) {
        let in_last_row = self
            .selected
            .is_some_and(|i| self.grid.row(i) + 1 == self.grid.rows());
        self.grid.extra = if in_last_row { overflow } else { 0.0 };
        self.target = self.clamp(self.target);
        self.scroll = self.clamp(self.scroll);
    }

    pub fn reveal(&mut self, overflow: f32, smooth: bool) {
        let Some(i) = self.selected else { return };
        let top = self.grid.row_top(i) - self.grid.margin() as f64;
        let bottom =
            self.grid.row_top(i) + (self.grid.row_height() + overflow + self.grid.margin()) as f64;
        let lowest = bottom - self.grid.height as f64;
        let y = if self.target > top {
            top
        } else if self.target < lowest {
            lowest.min(top)
        } else {
            return;
        };
        if smooth {
            self.target = self.clamp(y);
        } else {
            self.jump(y);
        }
    }

    pub fn step(&mut self, m: Move) {
        let count = self.items.len();
        if count == 0 {
            return;
        }
        let last = count - 1;
        let Some(i) = self.selected else {
            self.selected = Some(if m == Move::Last { last } else { 0 });
            return;
        };
        let grid = &self.grid;
        let columns = grid.columns();
        let page = columns * grid.page_rows();
        let slot = grid.slot(i);
        let down = |by: usize| {
            // Going down past the end of a short row lands on its last item.
            if grid.row(i) == grid.row(last) {
                i
            } else {
                grid.at_slot(slot + by)
            }
        };
        let up = |by: usize| slot.checked_sub(by).map(|s| grid.at_slot(s));
        self.selected = Some(match m {
            Move::Left => i.saturating_sub(1),
            Move::Right => (i + 1).min(last),
            Move::Up => up(columns).unwrap_or(i),
            Move::Down => down(columns),
            Move::PageUp => up(page).unwrap_or(grid.at_slot(slot % columns)),
            Move::PageDown => down(page),
            Move::First => 0,
            Move::Last => last,
        });
    }

    /// Selects the next item starting with `typed`. Typing one letter again moves on.
    /// `titles` are what the first items are called, if that is not their name in the list.
    pub fn type_ahead(&mut self, typed: &[u16], titles: &[Vec<u16>]) -> bool {
        let count = self.items.len();
        if typed.is_empty() || count == 0 {
            return false;
        }
        let repeated = typed.iter().all(|c| sort::fold(*c) == sort::fold(typed[0]));
        let starts_with = |i: usize, t: &[u16]| {
            let n = titles.get(i).map_or(self.items.name(i), |t| t);
            n.len() >= t.len()
                && n.iter()
                    .zip(t)
                    .all(|(a, b)| sort::fold(*a) == sort::fold(*b))
        };
        let from = self.selected.unwrap_or(0);
        let search = |start: usize, t: &[u16]| {
            (0..count)
                .map(|k| (start + k) % count)
                .find(|&i| starts_with(i, t))
        };
        let after = if self.selected.is_some() {
            from + 1
        } else {
            from
        };
        let found = if typed.len() == 1 {
            search(after, typed)
        } else {
            search(from, typed).or_else(|| repeated.then(|| search(after, &typed[..1])).flatten())
        };
        self.selected = found.or(self.selected);
        found.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{Facts, Kind};

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn view(count: usize) -> View {
        let mut items = Listing::default();
        for i in 0..count {
            items.push(&w(&format!("file {i}")), Facts::new(Kind::File));
        }
        let mut v = View::default();
        v.resize(660.0, 400.0); // five columns
        v.show(items, None, None);
        assert_eq!(v.grid.columns(), 5);
        v
    }

    fn walk(v: &mut View, m: Move) -> usize {
        v.step(m);
        v.selected.unwrap()
    }

    #[test]
    fn arrows_move_through_the_grid() {
        let mut v = view(12); // rows of 5, 5 and 2
        assert_eq!(walk(&mut v, Move::Down), 0);
        assert_eq!(walk(&mut v, Move::Right), 1);
        assert_eq!(walk(&mut v, Move::Down), 6);
        assert_eq!(walk(&mut v, Move::Down), 11);
        assert_eq!(walk(&mut v, Move::Down), 11);
        assert_eq!(walk(&mut v, Move::Right), 11);
        assert_eq!(walk(&mut v, Move::First), 0);
        assert_eq!(walk(&mut v, Move::Up), 0);
        assert_eq!(walk(&mut v, Move::Last), 11);
        assert_eq!(walk(&mut v, Move::PageUp), 1);
        view(0).step(Move::Down);
    }

    #[test]
    fn arrows_on_the_home_page() {
        let mut items = Listing::default();
        for i in 0..11 {
            let kind = if i < 7 { Kind::Place } else { Kind::Drive };
            items.push(&w(&format!("path {i}")), Facts::new(kind));
        }
        let mut v = view(0);
        v.show(items, None, None); // rows of 5 and 2, and then 4
        assert_eq!(walk(&mut v, Move::Down), 0);
        assert_eq!(walk(&mut v, Move::Down), 5);
        assert_eq!(walk(&mut v, Move::Down), 7);
        assert_eq!(walk(&mut v, Move::Last), 10);
        assert_eq!(walk(&mut v, Move::Up), 6);
        assert_eq!(walk(&mut v, Move::Right), 7);
        assert_eq!(walk(&mut v, Move::Left), 6);
        v.selected = Some(4);
        assert_eq!(walk(&mut v, Move::Down), 6);
        assert!(v.type_ahead(&w("mus"), &[w("Home"), w("Music")]));
        assert_eq!(v.selected, Some(1));
        assert!(!v.type_ahead(&w("path 1x"), &[]));
    }

    #[test]
    fn selection_is_scrolled_into_view() {
        let mut v = view(1000);
        v.selected = Some(500);
        v.reveal(0.0, false);
        let r = v.grid.tile(500, v.scroll);
        assert!(r.y >= 0.0 && r.y + r.h <= 400.0, "{r:?}");
        let before = v.scroll;
        v.reveal(0.0, false);
        assert_eq!(v.scroll, before);
        v.selected = Some(999);
        v.set_overflow(100.0);
        v.reveal(100.0, false);
        let r = v.grid.tile(999, v.scroll);
        assert!(r.y + r.h + 100.0 <= 400.0, "{r:?}");
    }

    #[test]
    fn gliding_ends_exactly_on_target() {
        let mut v = view(1000);
        v.glide_by(300.0);
        v.glide_by(300.0);
        let mut frames = 0;
        while v.moving() {
            v.tick(1.0 / 60.0);
            frames += 1;
            assert!(frames < 60);
        }
        assert_eq!(v.scroll, 600.0);
        // Turning around in the middle goes back at once, and every click counts in full.
        v.glide_by(300.0);
        v.tick(1.0 / 60.0);
        let there = v.scroll;
        v.glide_by(-600.0);
        v.tick(1.0 / 60.0);
        assert!(there > 600.0 && v.scroll < there);
        v.finish();
        assert_eq!(v.scroll, 300.0);
        v.glide_by(-1e9);
        v.finish();
        assert_eq!(v.scroll, 0.0);
    }

    #[test]
    fn resizing_keeps_the_top_item() {
        let mut v = view(1000);
        v.jump(v.grid.row_top(500));
        v.resize(1000.0, 400.0);
        assert!(v.grid.visible(v.scroll).contains(&500));
    }

    #[test]
    fn comes_back_to_the_same_place() {
        let mut v = view(1000);
        v.jump(v.grid.row_top(500) + 7.0);
        let (place, scroll) = (v.place(), v.scroll);
        let items = v.items.clone();
        v.show(items.clone(), Some(place), None);
        assert_eq!(v.scroll, scroll);
        // Also when the window became wider meanwhile, or the folder nearly empty.
        v.show(Listing::default(), None, None);
        v.resize(1000.0, 400.0);
        v.show(items, Some(place), None);
        assert!(v.grid.visible(v.scroll).take(8).any(|i| i == 500));
        let few = view(3).items;
        v.show(few, Some(place), None);
        assert_eq!(v.scroll, 0.0);
    }

    fn without(v: &View, gone: std::ops::Range<usize>) -> Listing {
        let mut items = Listing::default();
        for i in (0..v.items.len()).filter(|i| !gone.contains(i)) {
            items.push(v.items.name(i), v.items.facts(i));
        }
        items
    }

    #[test]
    fn live_changes_keep_selection_and_place() {
        for list in [false, true] {
            let mut v = view(1000);
            v.set_list(list);
            v.selected = Some(500);
            v.reveal(0.0, false);
            let y = v.grid.tile(500, v.scroll).y;
            v.update(without(&v, 0..20));
            assert_eq!(v.selected, Some(480));
            assert_eq!(v.grid.tile(480, v.scroll).y, y);

            // The selection is far away: what is on screen decides.
            v.jump(1000.0);
            let first = v.grid.visible(v.scroll).start;
            let y = v.grid.tile(first, v.scroll).y;
            v.update(without(&v, 0..5));
            assert_eq!(v.grid.tile(first - 5, v.scroll).y, y);

            // The selected item went away, then everything did.
            v.update(without(&v, v.selected.unwrap()..v.selected.unwrap() + 1));
            assert_eq!(v.selected, None);
            v.update(Listing::default());
            assert_eq!((v.scroll, v.moving()), (0.0, false));
        }
    }

    #[test]
    fn more_results_move_nothing() {
        let mut v = view(1000);
        v.selected = Some(500);
        v.reveal(0.0, false);
        v.glide_by(5000.0);
        let (scroll, target) = (v.scroll, v.target);
        let more = v.items.clone();
        v.append(&more);
        assert_eq!((v.items.len(), v.grid.count), (2000, 2000));
        assert_eq!(
            (v.selected, v.scroll, v.target),
            (Some(500), scroll, target)
        );
        assert_eq!(v.items.name(1500), v.items.name(500));
    }

    #[test]
    fn switching_views_stays_in_place() {
        let mut v = view(1000);
        v.jump(v.grid.row_top(500));
        v.set_list(true);
        assert!(v.grid.visible(v.scroll).contains(&500));
        v.set_list(false);
        assert!(v.grid.visible(v.scroll).contains(&500));
    }

    #[test]
    fn zooming_keeps_an_item_in_place() {
        let mut v = view(1000);
        v.jump(v.grid.row_top(500) - 30.0);
        let y = |v: &View| v.grid.tile(502, v.scroll).y;
        let before = y(&v);
        for _ in 0..5 {
            assert!(v.zoom(1, Some(502)));
            assert!((y(&v) - before).abs() < 0.01);
        }
        assert!(!v.zoom(1, None) && v.zoom(-99, None));
        assert!(v.grid.list && !v.zoom(-1, None) && v.zoom(1, None));
        assert_eq!((v.grid.list, v.grid.level), (false, 0));
    }

    #[test]
    fn typing_finds_names() {
        let mut v = View::default();
        let mut items = Listing::default();
        for n in ["Alpha", "beta", "Élan", "ember", "eve"] {
            items.push(&w(n), Facts::new(Kind::File));
        }
        v.show(items, None, None);
        assert!(v.type_ahead(&w("e"), &[]) && v.selected == Some(2));
        assert!(v.type_ahead(&w("ee"), &[]) && v.selected == Some(3));
        assert!(v.type_ahead(&w("ev"), &[]) && v.selected == Some(4));
        assert!(!v.type_ahead(&w("zz"), &[]) && v.selected == Some(4));
    }
}
