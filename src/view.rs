//! What the folder view shows: items, selection and scrolling.

use std::rc::Rc;

use crate::grid::{self, Grid, Sizes, stop_after};
use crate::groups::{Label, Parts};
use crate::listing::{Kind, Listing};
use crate::marks::Marks;
use crate::motion;
use crate::sort;

/// Kept free below an item that is scrolled into view.
const BELOW: f32 = 8.0;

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
    /// How many of the items are not files.
    pub folders: usize,
    pub items: Listing,
    pub grid: Grid,
    pub scroll: f64,
    target: f64,
    /// The selected item, or the last one of several. The preview is about it.
    pub selected: Option<usize>,
    /// All selected items, but only while there are several; empty otherwise.
    marks: Marks,
    /// Where a range begins when Shift is held.
    anchor: Option<usize>,
    /// All items, while some of them are in folded groups and so not among the others.
    full: Option<Listing>,
    /// The groups that are folded. They stay so when the items are replaced.
    pub shut: Vec<Label>,
    /// Several items that were selected before a click, an arrow key or Esc let go of them.
    lost: Marks,
    /// Changes with the items.
    version: u64,
    /// What the number of lines that are kept free was found out for.
    fitted: Option<Fitted>,
}

#[derive(Clone, Copy, PartialEq)]
struct Fitted {
    version: u64,
    width: f32,
    text: f32,
    most: usize,
}

/// What is selected, for people to read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total {
    pub items: usize,
    pub folders: usize,
    /// Of the files; what is in folders is not known.
    pub bytes: u64,
}

fn folders(items: &Listing) -> usize {
    (0..items.len())
        .filter(|&i| !items.kind(i).is_file())
        .count()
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
        self.open_for(&items, selected.and_then(|n| items.find(n)));
        self.lost.clear();
        self.grid.extra = 0.0;
        // Until the names are looked at.
        self.grid.lines = 0;
        self.take(items);
        self.select(selected.and_then(|n| self.items.find(n)));
        self.lost.clear();
        self.jump(place.map_or(0.0, |p| self.grid.row_top(p.first) + p.offset));
    }

    /// Everything there is, also what is in folded groups.
    pub fn full(&self) -> &Listing {
        self.full.as_ref().unwrap_or(&self.items)
    }

    /// Opens the folded group of an item of these: what is selected is never hidden.
    fn open_for(&mut self, items: &Listing, i: Option<usize>) {
        if let Some(i) = i.filter(|_| !self.shut.is_empty()) {
            let within = |start: usize, count: usize| (start..start + count).contains(&i);
            if let Some(part) = items.parts().iter().find(|p| within(p.start, p.count)) {
                self.shut.retain(|label| *label != part.label);
            }
        }
    }

    fn take(&mut self, full: Listing) {
        self.version += 1;
        let any = full.parts().iter().any(|p| self.shut.contains(&p.label));
        let items = match any {
            true => full.folded(&self.shut),
            false => full.clone(),
        };
        self.grid.parts = match items.parts() {
            [] => None,
            parts => Some(Rc::new(Parts::new(parts.to_vec()))),
        };
        self.full = any.then_some(full);
        self.grid.count = items.len();
        self.grid.groups = items.groups();
        self.grid.cards = self.grid.groups[1] > 0;
        self.grid.hint = items.lacks_favourites();
        self.folders = folders(self.full.as_ref().unwrap_or(&items));
        self.items = items;
    }

    /// Shows other items from the top, with those selected that were and are still there.
    pub fn show_same(&mut self, items: Listing) {
        let before = self.items.clone();
        let (selected, anchor) = (self.selected, self.anchor);
        let marks = std::mem::take(&mut self.marks);
        let lost = std::mem::take(&mut self.lost);
        self.open_for_all(&items, &before, selected, &marks);
        self.show(items, None, None);
        self.selected = selected.and_then(|i| self.items.find_from(&before, i));
        self.anchor = anchor.and_then(|i| self.items.find_from(&before, i));
        self.marks = self.items.find_all(&before, &marks);
        self.lost = self.items.find_all(&before, &lost);
        self.tidy();
    }

    /// The same for all that were selected in another version of the list.
    fn open_for_all(
        &mut self,
        items: &Listing,
        before: &Listing,
        selected: Option<usize>,
        marks: &Marks,
    ) {
        if self.shut.is_empty() || items.parts().is_empty() {
            return;
        }
        self.open_for(items, selected.and_then(|i| items.find_from(before, i)));
        for i in items.find_all(before, marks).iter() {
            self.open_for(items, Some(i));
        }
    }

    /// Folds groups or opens them. What was selected in those that are folded no longer is. The heading that the mouse is at, or
    /// the first one on screen, stays where it is.
    pub fn fold(&mut self, labels: &[Label], shut: bool, at: Option<usize>) {
        let Some(parts) = self.grid.parts.clone() else {
            return;
        };
        let k = at.unwrap_or(self.grid.heads_visible(self.scroll).start);
        let k = k.min(parts.all.len() - 1);
        let y = (self.grid.head(k, self.scroll).y).max(0.0);
        self.shut.retain(|l| !labels.contains(l));
        if shut {
            self.shut.extend_from_slice(labels);
            let gone = |i: usize| labels.contains(&parts.all[parts.of(i)].label);
            let left: Marks = self.marks.iter().filter(|&i| !gone(i)).collect();
            self.marks = left;
            self.lost.clear();
            self.selected = self.selected.filter(|&i| !gone(i));
            self.anchor = self.anchor.filter(|&i| !gone(i));
            self.tidy();
        }
        let before = self.items.clone();
        let full = self.full().clone();
        let marks = std::mem::take(&mut self.marks);
        self.take(full);
        self.selected = self.selected.and_then(|i| self.items.find_from(&before, i));
        self.anchor = self.anchor.and_then(|i| self.items.find_from(&before, i));
        self.marks = self.items.find_all(&before, &marks);
        self.lost = Marks::default();
        self.grid.extra = 0.0;
        self.jump(self.grid.head(k, 0.0).y as f64 - y as f64);
    }

    /// Adds items at the end, so that nothing on screen moves.
    pub fn append(&mut self, more: &Listing) {
        if self.grid.parts.is_some() {
            // In groups they are in no order, so there are none until all are here.
            let top = self.scroll;
            let mut all = self.full().clone();
            all.append(more);
            self.show_same(all);
            return self.jump(top);
        }
        self.items.append(more);
        self.grid.count = self.items.len();
        self.folders += folders(more);
    }

    /// The first item on screen, and how much of its row is above the edge.
    /// Finds out how many lines are kept free for names, if that may be different now. While the files are being moved
    /// about (`busy`), rows must keep their height. `count` looks at the names.
    pub fn fit_lines(&mut self, busy: bool, count: impl FnOnce(&View) -> usize) {
        if !self.grid.asks_lines() {
            return;
        }
        let now = Fitted {
            version: self.version,
            width: self.grid.text_width(),
            text: grid::text_size(),
            most: grid::max_lines(),
        };
        let known = self.grid.lines > 0;
        if known && (busy || self.fitted == Some(now)) {
            return;
        }
        let mut lines = count(self);
        // Rows do not get lower only because a file has gone.
        let same = |f: &Fitted| {
            Fitted {
                version: self.version,
                ..*f
            } == now
        };
        if known && self.fitted.as_ref().is_some_and(same) {
            lines = lines.max(self.grid.lines);
        }
        self.fitted = Some(now);
        if lines != self.grid.lines {
            let top = self.top_item();
            self.grid.lines = lines;
            self.keep_top(top);
        }
    }

    pub fn top_item(&self) -> (usize, f64) {
        let first = self.grid.visible(self.scroll).start;
        (first, self.scroll - self.grid.row_top(first))
    }

    /// Puts it back there after rows got another height.
    pub fn keep_top(&mut self, (first, offset): (usize, f64)) {
        if first < self.grid.count {
            self.jump(self.grid.row_top(first) + offset);
        } else {
            self.jump(self.scroll);
        }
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
    pub fn update(&mut self, full: Listing) {
        let (before, marks) = (self.items.clone(), self.marks.clone());
        self.open_for_all(&full, &before, self.selected, &marks);
        let items = match full.parts() {
            [] => full.clone(),
            _ => full.folded(&self.shut),
        };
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
        let marks = items.find_all(&self.items, &self.marks);
        self.lost = items.find_all(&self.items, &self.lost);
        self.anchor = self.anchor.and_then(|i| items.find_from(&self.items, i));
        self.selected = selected.map(|(_, new)| new);
        self.marks = marks;
        self.tidy();
        self.take(full);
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

    /// Makes the pictures larger or smaller, in the grid or in the list. The item `at` stays where it is, if possible.
    /// Returns whether anything changed.
    pub fn zoom(&mut self, by: i32, at: Option<usize>) -> bool {
        if self.grid.cards {
            return false;
        }
        let list = self.grid.list;
        let new = stop_after(list, self.grid.size(), by);
        self.set_size(new, at)
    }

    /// The same for any size.
    pub fn set_size(&mut self, size: u32, at: Option<usize>) -> bool {
        let sizes = self.grid.sizes.with(self.grid.list, size);
        let new = sizes != self.grid.sizes;
        if new {
            self.reshape(at, |grid| grid.sizes = sizes);
        }
        new
    }

    /// Takes the sizes for the grid and for the list. Returns whether anything on screen changed.
    pub fn set_sizes(&mut self, sizes: Sizes) -> bool {
        let new = self.grid.size() != sizes.of(self.grid.list);
        if new {
            self.reshape(None, |grid| grid.sizes = sizes);
        }
        // The other one is for when the view is changed.
        self.grid.sizes = sizes;
        new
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
        let top = self.grid.scroll_to(i);
        let bottom = self.grid.row_top(i) + (self.grid.row_height() + overflow + BELOW) as f64;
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

    // Selecting -------------------------------------------------------------

    /// Selects one item or nothing.
    pub fn select(&mut self, i: Option<usize>) {
        self.lose();
        self.selected = i;
        self.anchor = i;
    }

    /// Lets go of what is selected. Several items can be selected again.
    fn lose(&mut self) {
        if self.marks.is_empty() {
            return;
        }
        self.lost = std::mem::take(&mut self.marks);
    }

    /// Selects the items again that were let go of the last time. Returns false if there are none.
    pub fn select_lost(&mut self) -> bool {
        if self.lost.is_empty() {
            return false;
        }
        let lost = std::mem::take(&mut self.lost);
        let near = self.selected.unwrap_or(0);
        self.lose();
        self.select_these(lost, near);
        true
    }

    pub fn is_selected(&self, i: usize) -> bool {
        self.selected == Some(i) || self.marks.contains(i)
    }

    /// How many items are selected.
    pub fn count_selected(&self) -> usize {
        self.marks.len().max(self.selected.is_some() as usize)
    }

    /// All selected items, in the order in which they are shown.
    pub fn all_selected(&self) -> Marks {
        if self.marks.is_empty() {
            self.selected.into_iter().collect()
        } else {
            self.marks.clone()
        }
    }

    /// Selects one more item, or takes it out of the selection.
    pub fn toggle(&mut self, i: usize) {
        self.marks = self.all_selected();
        let on = !self.marks.contains(i);
        self.marks.set(i, on);
        self.selected = if on { Some(i) } else { self.marks.nearest(i) };
        self.anchor = Some(i);
        self.tidy();
    }

    /// Selects everything from where the selection began up to this item. What else was selected
    /// stays so only when asked for.
    pub fn select_to(&mut self, i: usize, more: bool) {
        let from = self.anchor.or(self.selected).unwrap_or(0);
        let from = from.min(self.items.len().saturating_sub(1));
        self.marks = if more {
            self.all_selected()
        } else {
            Marks::default()
        };
        self.marks.add(from.min(i)..=from.max(i));
        self.anchor = Some(from);
        self.selected = Some(i);
        self.tidy();
    }

    pub fn select_all(&mut self) {
        let Some(last) = self.items.len().checked_sub(1) else {
            return;
        };
        self.marks.add(0..=last);
        self.selected = self.selected.or(Some(0));
        self.anchor = self.anchor.or(self.selected);
        self.tidy();
    }

    /// Selects exactly these. The last one is the one nearest to `near`.
    pub fn select_these(&mut self, marks: Marks, near: usize) {
        self.selected = marks.nearest(near);
        self.anchor = self.selected;
        self.marks = marks;
        self.tidy();
    }

    /// Sees to it that the last item is one of the selected ones, and that nothing is kept for a
    /// selection of one.
    fn tidy(&mut self) {
        if self.marks.is_empty() {
            return;
        }
        if self.selected.is_none_or(|i| !self.marks.contains(i)) {
            self.selected = self.marks.iter().next();
        }
        if self.marks.len() == 1 {
            self.marks.clear();
        }
    }

    /// Adds up what is selected.
    pub fn total(&self) -> Total {
        let mut total = Total::default();
        let mut add = |i: usize| {
            let facts = self.items.facts(i);
            total.items += 1;
            total.folders += (facts.kind != Kind::File) as usize;
            // Windows has noted how large the folders in the Recycle Bin are.
            total.bytes += if facts.kind == Kind::File || self.items.is_bin() {
                facts.size
            } else {
                0
            };
        };
        if self.marks.is_empty() {
            self.selected.into_iter().for_each(&mut add);
        } else {
            self.marks.iter().for_each(&mut add);
        }
        total
    }

    /// Goes to another item, or with `extend` selects everything on the way too.
    pub fn go(&mut self, m: Move, extend: bool) {
        if extend {
            self.marks.clear();
        } else {
            self.lose();
        }
        let before = self.selected;
        self.step(m);
        if extend && before.is_some() {
            if let Some(i) = self.selected {
                self.select_to(i, false);
            }
        } else {
            self.anchor = self.selected;
        }
    }

    fn step(&mut self, m: Move) {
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
        if found.is_some() {
            self.select(found);
        }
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
        v.resize(560.0, 400.0); // five columns
        v.show(items, None, None);
        assert_eq!(v.grid.columns(), 5);
        v
    }

    fn walk(v: &mut View, m: Move) -> usize {
        v.step(m);
        v.selected.unwrap()
    }

    /// Files with these names in groups by name.
    fn grouped(names: &[&str]) -> Listing {
        let mut items = Listing::default();
        for n in names {
            items.push(&w(n), Facts::new(Kind::File));
        }
        let order = crate::listing::Order {
            group: Some(crate::listing::Column::Name),
            ..Default::default()
        };
        items.sort(
            order,
            &mut |_| vec![],
            &Default::default,
            &Default::default(),
        );
        items
    }

    #[test]
    fn folding_groups_never_hides_what_is_selected() {
        let label = |c: u8| Label::Letter(c as u16);
        let names = ["a1", "a2", "b1", "b2", "b3", "c1"];
        let mut v = View::default();
        v.resize(560.0, 400.0);
        v.show(grouped(&names), None, None);
        assert_eq!((v.items.len(), v.grid.count), (6, 6));
        v.select(Some(2));
        v.fold(&[label(b'a')], true, Some(0));
        assert_eq!((v.items.len(), v.full().len()), (4, 6));
        assert_eq!(v.folders, 0);
        assert_eq!(v.selected, Some(0));
        assert_eq!(v.items.name(0), w("b1"));
        // What goes away is no longer selected.
        v.fold(&[label(b'b')], true, Some(1));
        assert_eq!(
            (v.items.len(), v.selected, v.count_selected()),
            (1, None, 0)
        );

        // The list was read again: the same groups stay folded, unless what is selected is in one.
        v.show_same(grouped(&["a1", "a2", "a3", "b1", "c1"]));
        assert_eq!((v.items.len(), v.full().len()), (1, 5));
        v.update(grouped(&names));
        assert_eq!((v.items.len(), v.full().len()), (1, 6));
        v.show(grouped(&names), None, Some(&w("b2")));
        assert_eq!(v.items.len(), 4);
        assert_eq!(v.items.name(v.selected.unwrap()), w("b2"));

        v.update(grouped(&["a1", "a2", "b1", "b3", "c1"]));
        v.fold(&[label(b'a'), label(b'b'), label(b'c')], true, None);
        assert_eq!((v.items.len(), v.scroll), (0, 0.0));
        v.fold(&[label(b'a'), label(b'b'), label(b'c')], false, None);
        assert_eq!(v.items.len(), 5);

        // Without groups everything can be seen.
        v.fold(&[label(b'a')], true, None);
        v.show_same(View::plain(&names));
        assert_eq!(v.items.len(), 6);
    }

    impl View {
        fn plain(names: &[&str]) -> Listing {
            let mut items = Listing::default();
            names
                .iter()
                .for_each(|n| items.push(&w(n), Facts::new(Kind::File)));
            items
        }
    }

    #[test]
    fn arrows_go_from_one_group_to_the_next() {
        let mut v = View::default();
        v.resize(560.0, 400.0);
        v.show(
            grouped(&["a1", "a2", "a3", "a4", "b1", "c1", "c2"]),
            None,
            None,
        );
        v.select(Some(3));
        assert_eq!(walk(&mut v, Move::Down), 4);
        assert_eq!(walk(&mut v, Move::Down), 5);
        assert_eq!(walk(&mut v, Move::Down), 5);
        assert_eq!(walk(&mut v, Move::Right), 6);
        assert_eq!(walk(&mut v, Move::Up), 4);
        assert_eq!(walk(&mut v, Move::Up), 0);
        assert_eq!(walk(&mut v, Move::Last), 6);
        assert_eq!(walk(&mut v, Move::First), 0);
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
        v.resize(950.0, 400.0);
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
    fn a_lost_selection_comes_back() {
        let mut v = view(20);
        let all = |v: &View| v.all_selected().iter().collect::<Vec<_>>();
        v.select(Some(3));
        v.select(Some(4));
        assert!(!v.select_lost(), "one item is no loss");
        for lose in [
            |v: &mut View| v.select(None),
            |v: &mut View| v.select(Some(9)),
            |v: &mut View| v.go(Move::Down, false),
        ] {
            v.select_these([2, 4, 6].into_iter().collect(), 6);
            lose(&mut v);
            assert!(v.count_selected() < 2);
            // What is done with one item afterwards does not matter.
            v.select(Some(11));
            assert!(v.select_lost());
            assert_eq!(all(&v), [2, 4, 6]);
        }
        // Growing or shrinking a selection loses nothing.
        v.go(Move::Down, true);
        assert!(!v.select_lost());
        // Two of them are gone, and the other one is somewhere else.
        v.select_these([2, 4, 6].into_iter().collect(), 6);
        v.select(None);
        v.update(without(&v, 0..5));
        assert!(v.select_lost());
        assert_eq!((all(&v), v.selected), (vec![1], Some(1)));
        // Another folder.
        v.select_these([1, 2].into_iter().collect(), 1);
        v.select(None);
        let items = v.items.clone();
        v.show(items, None, None);
        assert!(!v.select_lost());
        // Both can be had in turn.
        v.select_these([1, 2].into_iter().collect(), 1);
        v.select(None);
        v.select_these([5, 6].into_iter().collect(), 5);
        assert!(v.select_lost());
        assert_eq!(all(&v), [1, 2]);
        assert!(v.select_lost());
        assert_eq!(all(&v), [5, 6]);
    }

    #[test]
    fn several_items() {
        let mut v = view(20);
        let all = |v: &View| v.all_selected().iter().collect::<Vec<_>>();
        assert_eq!((all(&v).len(), v.count_selected()), (0, 0));
        v.select(Some(3));
        assert_eq!((all(&v), v.count_selected()), (vec![3], 1));
        v.toggle(7);
        v.toggle(5);
        assert_eq!((all(&v), v.selected), (vec![3, 5, 7], Some(5)));
        v.toggle(5);
        assert_eq!((all(&v), v.selected), (vec![3, 7], Some(3)));
        // From the item touched last, also when it was taken out.
        v.select_to(8, true);
        assert_eq!((all(&v), v.selected), (vec![3, 5, 6, 7, 8], Some(8)));
        v.select_to(4, false);
        assert_eq!((all(&v), v.selected), (vec![4, 5], Some(4)));
        v.toggle(5);
        assert_eq!((all(&v), v.selected), (vec![4], Some(4)));
        v.toggle(4);
        assert_eq!((all(&v), v.selected), (vec![], None));
        v.select(Some(6));
        v.go(Move::Right, true);
        v.go(Move::Right, true);
        assert_eq!((all(&v), v.selected), (vec![6, 7, 8], Some(8)));
        v.go(Move::First, true);
        assert_eq!(all(&v), (0..=6).collect::<Vec<_>>());
        v.go(Move::Down, false);
        assert_eq!((all(&v), v.selected), (vec![5], Some(5)));
        v.select_all();
        assert_eq!((v.count_selected(), v.selected), (20, Some(5)));
        assert_eq!(v.total().items, 20);
        // Fewer items: only what is still there stays selected.
        v.select_these([2, 4, 6].into_iter().collect(), 5);
        assert_eq!(v.selected, Some(4));
        v.update(without(&v, 0..5));
        assert_eq!((all(&v), v.selected), (vec![1], Some(1)));
        v.select_these([1, 2].into_iter().collect(), 2);
        let part = v.items.filter(|i| i != 1, || false).unwrap();
        v.show_same(part);
        assert_eq!((all(&v), v.selected), (vec![1], Some(1)));
        v.type_ahead(&w("file 9"), &[]);
        assert_eq!(v.count_selected(), 1);
        view(0).select_all();
        assert!(!view(0).select_lost());
        view(0).go(Move::Down, true);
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
        for _ in 1..15 {
            assert!(v.zoom(1, Some(502)));
            assert!((y(&v) - before).abs() < 0.01);
        }
        assert!(!v.zoom(1, None) && v.zoom(-99, None) && !v.zoom(-1, None));
        // The list has sizes of its own, and the other ones stay as they are.
        v.zoom(3, None);
        v.set_list(true);
        for _ in 1..6 {
            assert!(v.zoom(1, None));
        }
        assert!(!v.zoom(1, None));
        let sizes = |grid, list| Sizes { grid, list };
        assert_eq!(v.grid.sizes, sizes(84, 96));
        assert_eq!(v.grid.row_height(), 106.0);
        assert!(!v.set_sizes(sizes(113, 96)) && v.set_sizes(sizes(113, 16)));
        assert_eq!((v.grid.row_height(), v.grid.list_box()), (28.0, 22.0));
        v.set_list(false);
        assert_eq!(v.grid.size(), 113);
        // From a number in between to the next stop, and never too far.
        assert!(v.zoom(1, None) && v.grid.size() == 128);
        assert!(v.set_size(129, None) && v.zoom(-1, None) && v.grid.size() == 128);
        assert!(v.set_size(9999, None) && v.grid.size() == 512 && !v.set_size(600, None));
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

    #[test]
    fn pulling_the_slider_keeps_the_file_at_the_top() {
        let mut v = view(5000);
        v.resize(960.0, 600.0);
        v.select(None);
        v.jump(v.grid.row_top(2400));
        let top = v.grid.visible(v.scroll).start;
        for size in (48..=512).chain((48..512).rev()) {
            v.set_size(size, Some(top));
            assert!(v.grid.visible(v.scroll).contains(&top), "{size}");
        }
        let now = v.grid.visible(v.scroll).start;
        assert!(now.abs_diff(top) < v.grid.columns(), "{now} {top}");
    }

    #[test]
    fn rows_keep_their_height_while_something_is_held() {
        let mut v = view(5000);
        grid::choose_text(grid::USUAL_TEXT, grid::USUAL_LINES, grid::Space::Compact);
        v.resize(960.0, 600.0);
        v.fit_lines(true, |_| 1);
        // At first there is no height to be kept.
        assert_eq!(v.grid.lines, 1);
        v.jump(v.grid.row_top(1200) + 10.0);
        let top = v.top_item();
        v.version += 1;
        v.fit_lines(true, |_| 2);
        assert_eq!(v.grid.lines, 1);
        v.fit_lines(false, |_| 2);
        assert_eq!((v.grid.lines, v.top_item()), (2, top));
        // It is known now, and does not get less because a file has gone.
        v.fit_lines(false, |_| panic!("the names were looked at again"));
        v.version += 1;
        v.fit_lines(false, |_| 1);
        assert_eq!(v.grid.lines, 2);
        // With another width it does.
        v.resize(760.0, 600.0);
        v.fit_lines(false, |_| 1);
        assert_eq!(v.grid.lines, 1);
        grid::choose_text(grid::USUAL_TEXT, grid::USUAL_LINES, grid::Space::Wide);
        v.version += 1;
        v.fit_lines(false, |_| panic!("they do not matter"));
        assert_eq!(v.grid.name_lines(), 3);
    }
}
