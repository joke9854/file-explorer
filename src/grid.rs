//! Where each item sits, in the grid or in the list. All sizes are in 1/96 inch units, so
//! they do not depend on the screen's scaling.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use crate::groups::Parts;

/// Icons in the grid come in these sizes, one for all folders.
pub const ICONS: [f32; 11] = [
    48.0, 60.0, 72.0, 84.0, 96.0, 112.0, 128.0, 152.0, 176.0, 216.0, 256.0,
];
/// The list has sizes of its own: how high the pictures are, and the rows.
pub const LIST_SIZES: [(f32, f32); 5] = [
    (16.0, 28.0),
    (24.0, 34.0),
    (32.0, 42.0),
    (44.0, 54.0),
    (60.0, 70.0),
];
pub const USUAL_LIST: usize = 1;
/// The room for a picture there, by its height, so that all names begin at the same place.
const LIST_BOX: f32 = 1.35;
/// Tiles are never narrower than this, for the names. They get wider to fill the rows.
const TILE_WIDTH: f32 = 104.0;
/// Between the edge of a tile and what is in it, and between its picture and the name.
const TILE_PAD: f32 = 8.0;
pub const ART_GAP: f32 = 7.0;
const TILE_BOTTOM: f32 = 9.0;
pub const ICON_TOP: f32 = 12.0;
/// The free space between tiles.
const GAP: f32 = 2.0;
/// The usual size of names and columns, and how many lines a name has.
pub const USUAL_TEXT: f32 = 12.0;
pub const USUAL_LINES: usize = 3;

thread_local! {
    /// What was chosen for these two. Everything about the window happens in one thread.
    static CHOSEN: Cell<(f32, usize)> = const { Cell::new((USUAL_TEXT, USUAL_LINES)) };
}

/// Chooses how large names are and on how many lines. Returns whether each of them is new.
pub fn choose_text(size: f32, lines: usize) -> (bool, bool) {
    let was = CHOSEN.replace((size, lines));
    (was.0 != size, was.1 != lines)
}

/// Of names and columns.
pub fn text_size() -> f32 {
    CHOSEN.get().0
}

/// How much larger all text is than usual.
pub fn grown() -> f32 {
    text_size() - USUAL_TEXT
}

/// Of the toolbar and everything else that is pressed.
pub fn bar_text() -> f32 {
    text_size() + 1.0
}

pub fn line_height() -> f32 {
    (text_size() * 4.0 / 3.0).round()
}

/// How many lines a name has in the grid while it is not selected.
pub fn max_lines() -> usize {
    CHOSEN.get().1
}
/// Around the tiles. There is more room at the right already, for the scrollbar.
const LEFT: f32 = 10.0;
const TOP: f32 = 7.0;
/// Free space below the last ones, where a click or a drop is for the folder itself.
const AFTER: f32 = 60.0;

/// The Home page: cards in groups with a title each.
const HOME_LEFT: f32 = 26.0;
const HOME_TOP: f32 = 22.0;
const HOME_RIGHT: f32 = 12.0;
pub const HOME_TITLE: f32 = 20.0;
const HOME_TITLE_GAP: f32 = 9.0;
const HOME_BETWEEN: f32 = 28.0;
const CARD_WIDTH: f32 = 168.0;
const CARD_HEIGHT: f32 = 54.0;
const CARD_GAP: f32 = 4.0;
pub const CARD_PAD: f32 = 10.0;
/// The icon of a card, in the middle of a box.
pub const CARD_ICON: f32 = 28.0;
pub const CARD_BOX: f32 = 40.0;
/// The star of an item, which makes it a favourite.
const STAR: f32 = 22.0;
/// How wide a hint is in one line, with something to spare. It gets more lines in a narrow window.
const HINT_WIDTH: f32 = 700.0;

/// Above the heading of a group, except for the first.
const HEAD_ABOVE: f32 = 6.0;

/// The heading of a group.
pub fn head_height() -> f32 {
    32.0 + (2.0 * grown()).round()
}

/// In the list, one row per item.
pub fn list_row() -> f32 {
    28.0 + (2.0 * grown()).round()
}

/// Rows of results have the folder below the name.
fn tall_row() -> f32 {
    list_row() + line_height() - 2.0
}

/// How many sizes there are in the list or in the grid.
pub fn sizes(list: bool) -> usize {
    if list { LIST_SIZES.len() } else { ICONS.len() }
}

pub const LIST_MARGIN: f32 = 8.0;
const LIST_TOP: f32 = 3.0;
/// Icons in the list and in the sidebar.
pub const SMALL_ICON: f32 = 16.0;
/// Where the icon starts in a row.
pub const ICON_LEFT: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// One item per row, over the full width.
    pub list: bool,
    /// Which of the sizes the icons in the grid have. Kept while the list is shown.
    pub level: usize,
    /// The same for the list, one of `LIST_SIZES`.
    pub list_level: usize,
    pub count: usize,
    /// Where the second and the third group of items start. Each group starts on a new row.
    pub groups: [usize; 2],
    pub width: f32,
    pub height: f32,
    /// Extra room below the last row, for a selected name that needs more lines.
    pub extra: f32,
    /// Whether tiles have another line below the name, for the folder of a result.
    pub below: bool,
    /// The Home page. It shows cards, whatever the other settings are.
    pub cards: bool,
    /// The headings over the files, if they are in groups.
    pub parts: Option<Rc<Parts>>,
    /// Whether there is a hint in place of the favourites.
    pub hint: bool,
}

impl Grid {
    /// Whether there is one item in each row.
    pub fn rows_only(&self) -> bool {
        self.list && !self.cards
    }

    /// The height of an item, without the space between two.
    pub fn row_height(&self) -> f32 {
        if self.cards {
            CARD_HEIGHT + (2.0 * grown()).round().max(0.0)
        } else if self.list {
            let row = LIST_SIZES[self.list_level].1 + (2.0 * grown()).round();
            if self.below { row.max(tall_row()) } else { row }
        } else {
            // The name, and the folder of a result.
            let lines = max_lines() + self.below as usize;
            self.text_top() + lines as f32 * line_height() + TILE_BOTTOM
        }
    }

    fn gap(&self) -> f32 {
        match (self.cards, self.list) {
            (true, _) => CARD_GAP,
            (_, true) => 0.0,
            _ => GAP,
        }
    }

    /// From the top of a row to that of the next.
    fn step(&self) -> f32 {
        self.row_height() + self.gap()
    }

    /// The size of icons in the grid.
    pub fn icon(&self) -> f32 {
        ICONS[self.level]
    }

    /// How high pictures in the list are.
    pub fn list_icon(&self) -> f32 {
        LIST_SIZES[self.list_level].0
    }

    /// How wide the room for them is.
    pub fn list_box(&self) -> f32 {
        (self.list_icon() * LIST_BOX).round()
    }

    /// The size that is chosen for what is shown now, as a number among `sizes`.
    pub fn size(&self) -> usize {
        if self.list {
            self.list_level
        } else {
            self.level
        }
    }

    fn least_width(&self) -> f32 {
        if self.cards {
            CARD_WIDTH
        } else {
            TILE_WIDTH.max((self.icon() * 1.4 + 14.0).round())
        }
    }

    /// How wide a picture may be when it is `icon` high. It depends on that alone, so that pictures need not be
    /// made again for every width of the window.
    pub fn art_width(&self) -> f32 {
        self.least_width() - 2.0 * TILE_PAD
    }

    /// Whole units, so that all tiles are equal and their edges sharp.
    fn tile_width(&self) -> f32 {
        let columns = self.columns() as f32;
        ((self.room() + self.gap()) / columns - self.gap())
            .floor()
            .max(20.0)
    }

    fn left(&self) -> f32 {
        if self.cards { HOME_LEFT } else { LEFT }
    }

    fn room(&self) -> f32 {
        let right = if self.cards { HOME_RIGHT } else { 0.0 };
        self.width - self.left() - right
    }

    /// Of names in the grid.
    pub fn text_width(&self) -> f32 {
        if self.cards {
            return (self.tile_width() - 2.0 * CARD_PAD - CARD_BOX - 11.0).max(10.0);
        }
        self.tile_width() - 2.0 * TILE_PAD
    }

    /// Where the name starts in a tile.
    pub fn text_top(&self) -> f32 {
        ICON_TOP + self.icon() + ART_GAP
    }

    /// Above the first item.
    fn top(&self) -> f32 {
        match (self.cards, self.list) {
            (true, _) => HOME_TOP + HOME_TITLE + HOME_TITLE_GAP,
            (_, true) => LIST_TOP,
            _ => TOP,
        }
    }

    pub fn columns(&self) -> usize {
        if self.rows_only() {
            return 1;
        }
        let least = self.least_width();
        (((self.room() + self.gap()) / (least + self.gap())) as usize).max(1)
    }

    /// From the top of a heading to that of what comes below it.
    fn head_step(&self) -> f32 {
        head_height() + self.gap()
    }

    /// The same for so many groups, with the space between them.
    fn heads(&self, groups: usize) -> f64 {
        let between = groups.saturating_sub(1) as f64 * HEAD_ABOVE as f64;
        groups as f64 * self.head_step() as f64 + between
    }

    /// Where the heading of a group is, relative to the top left of all contents.
    fn head_top(&self, parts: &Parts, k: usize) -> f64 {
        let rows = parts.rows(self.columns())[k] as f64;
        self.top() as f64 + rows * self.step() as f64 + self.heads(k + 1) - self.head_step() as f64
    }

    /// The heading of a group on screen, relative to the top left of the grid area.
    pub fn head(&self, k: usize, scroll: f64) -> Rect {
        let top = self
            .parts
            .as_ref()
            .map_or(0.0, |parts| self.head_top(parts, k));
        let x = if self.list { LIST_MARGIN } else { LEFT };
        Rect {
            x,
            y: (top - scroll) as f32,
            w: (self.width - x).max(0.0),
            h: head_height(),
        }
    }

    /// The last group whose heading begins at or above a place, among all contents.
    fn part_at(&self, parts: &Parts, y: f64) -> usize {
        let (mut from, mut to) = (0, parts.all.len());
        while to - from > 1 {
            let middle = (from + to) / 2;
            if self.head_top(parts, middle) <= y {
                from = middle;
            } else {
                to = middle;
            }
        }
        from
    }

    /// The groups whose headings are on screen.
    pub fn heads_visible(&self, scroll: f64) -> Range<usize> {
        let Some(parts) = &self.parts else {
            return 0..0;
        };
        let first = self.part_at(parts, scroll);
        let hidden = self.head_top(parts, first) + head_height() as f64 <= scroll;
        let last = self.part_at(parts, scroll + self.height as f64) + 1;
        (first + hidden as usize).min(last)..last
    }

    pub fn head_hit(&self, x: f32, y: f32, scroll: f64) -> Option<usize> {
        self.heads_visible(scroll)
            .find(|&k| self.head(k, scroll).contains(x, y))
    }

    /// The room for titles above the group of an item, besides that of the first one.
    fn titles_above(&self, i: usize) -> f32 {
        let [second, third] = self.groups;
        if !self.cards || i < second {
            0.0
        } else if i < third {
            self.title_step()
        } else {
            self.title_step() + self.third_title()
        }
    }

    /// The room for the title of the third group, and for what stands in place of an empty second one.
    fn third_title(&self) -> f32 {
        if self.count == self.groups[1] {
            0.0
        } else if self.hint {
            self.hint_height() + CARD_GAP + self.title_step()
        } else {
            self.title_step()
        }
    }

    fn title_step(&self) -> f32 {
        HOME_BETWEEN - CARD_GAP + HOME_TITLE + HOME_TITLE_GAP
    }

    /// The titles on the Home page: of the places, the favourites and the recent files.
    pub fn titles(&self, scroll: f64) -> [Rect; 3] {
        let title = |y: f32| Rect {
            x: HOME_LEFT,
            y: y - scroll as f32,
            w: self.room().max(0.0),
            h: HOME_TITLE,
        };
        let rows = self.groups[0].div_ceil(self.columns()) as f32;
        let second = self.top() + rows * self.step() - CARD_GAP + HOME_BETWEEN;
        let first = self.row_top(self.groups[1]) as f32;
        let third = first - HOME_TITLE_GAP - HOME_TITLE;
        [title(HOME_TOP), title(second), title(third)]
    }

    /// The first item of each group and its place, when places are counted along the rows, also
    /// those left empty at the end of a group.
    fn starts(&self) -> [(usize, usize); 3] {
        let columns = self.columns();
        let [second, third] = self.groups;
        let slot = second.next_multiple_of(columns);
        let next = slot + (third - second).next_multiple_of(columns);
        [(0, 0), (second, slot), (third, next)]
    }

    /// The place of an item.
    pub fn slot(&self, i: usize) -> usize {
        if let Some(parts) = &self.parts {
            let (k, columns) = (parts.of(i), self.columns());
            return parts.rows(columns)[k] * columns + i - parts.all[k].start;
        }
        let starts = self.starts();
        let group = starts.iter().rfind(|s| s.0 <= i);
        group.map_or(i, |s| s.1 + i - s.0)
    }

    /// The first item at or after a place, and the last one at or before it.
    fn around(&self, slot: usize) -> (usize, usize) {
        if let Some(parts) = &self.parts {
            let columns = self.columns();
            let rows = parts.rows(columns);
            let all = &rows[..parts.all.len()];
            // Groups without rows begin where the next one does.
            let k = all.partition_point(|&r| r * columns <= slot).max(1) - 1;
            let i = parts.all[k].start + slot - rows[k] * columns;
            let end = parts.end(k);
            return (i.min(end).min(self.count), i.min(end.max(1) - 1));
        }
        let starts = self.starts();
        let group = starts.iter().rposition(|s| s.1 <= slot).unwrap_or(0);
        let i = starts[group].0 + slot - starts[group].1;
        let end = starts.get(group + 1).map_or(self.count, |s| s.0);
        (i.min(end).min(self.count), i.min(end.max(1) - 1))
    }

    /// The item in a place, or the last one before it when it is empty.
    pub fn at_slot(&self, slot: usize) -> usize {
        self.around(slot).1
    }

    pub fn row(&self, i: usize) -> usize {
        self.slot(i) / self.columns()
    }

    pub fn rows(&self) -> usize {
        self.count
            .checked_sub(1)
            .map_or(0, |last| self.row(last) + 1)
    }

    // Positions use f64: with hundreds of thousands of files, f32 would make scrolling jitter.
    pub fn max_scroll(&self) -> f64 {
        let end = match self.count.checked_sub(1) {
            _ if self.parts.is_some() => self.end_of_parts(),
            Some(last) => self.row_top(last) + self.row_height() as f64,
            None => self.top() as f64,
        };
        let hint = if self.hint {
            let r = self.hint_place(0.0);
            (r.y + r.h) as f64
        } else {
            0.0
        };
        let after = if self.cards { HOME_TOP } else { AFTER };
        let content = end.max(hint) + (after + self.extra) as f64;
        (content - self.height as f64).max(0.0)
    }

    fn end_of_parts(&self) -> f64 {
        let Some(parts) = &self.parts else {
            return 0.0;
        };
        let rows = parts.rows(self.columns())[parts.all.len()] as f64;
        self.top() as f64 + rows * self.step() as f64 + self.heads(parts.all.len())
            - self.gap() as f64
    }

    /// Where the hint is, relative to the top left of the grid area.
    pub fn hint_place(&self, scroll: f64) -> Rect {
        let title = self.titles(scroll)[1];
        Rect {
            y: title.y + title.h + HOME_TITLE_GAP,
            h: self.hint_height(),
            ..title
        }
    }

    fn hint_height(&self) -> f32 {
        let lines = HINT_WIDTH / self.room().max(1.0);
        lines.ceil().min(5.0) * line_height()
    }

    pub fn row_top(&self, i: usize) -> f64 {
        if let Some(parts) = &self.parts {
            let heads = self.heads(parts.of(i) + 1);
            return self.top() as f64 + self.row(i) as f64 * self.step() as f64 + heads;
        }
        self.row(i) as f64 * self.step() as f64 + (self.top() + self.titles_above(i)) as f64
    }

    /// How far to scroll so that an item is the first one, with what is above it when that is the start.
    pub fn scroll_to(&self, i: usize) -> f64 {
        if self.row(i) == 0 && self.parts.as_ref().is_none_or(|p| p.of(i) == 0) {
            0.0
        } else if let Some(parts) = &self.parts
            && let k = parts.of(i)
            && self.row(i) == parts.rows(self.columns())[k]
        {
            // With the heading, so that one sees where the group begins.
            self.head_top(parts, k) - self.gap().max(LIST_TOP) as f64
        } else {
            self.row_top(i) - self.gap().max(LIST_TOP) as f64
        }
    }

    /// The tile on screen, relative to the top left of the grid area.
    pub fn tile(&self, i: usize, scroll: f64) -> Rect {
        let y = (self.row_top(i) - scroll) as f32;
        if self.rows_only() {
            return Rect {
                x: LIST_MARGIN,
                y,
                w: (self.width - LIST_MARGIN).max(0.0),
                h: self.row_height(),
            };
        }
        let w = self.tile_width();
        let column = (self.slot(i) % self.columns()) as f32;
        Rect {
            x: self.left() + column * (w + self.gap()),
            y,
            w,
            h: self.row_height(),
        }
    }

    /// The first row that can reach below `y`, and the first one that surely begins after `end`. Titles
    /// between the rows can make this a row too many, never one too few.
    fn rows_between(&self, y: f64, end: f64) -> Range<usize> {
        if let Some(parts) = &self.parts {
            let rows = parts.rows(self.columns());
            let row = |y: f64, whole: fn(f64) -> f64| {
                let k = self.part_at(parts, y);
                let below = y - self.head_top(parts, k) - self.head_step() as f64;
                let row = whole(below / self.step() as f64).max(0.0) as usize;
                (rows[k] + row).min(rows[k + 1])
            };
            return row(y, f64::floor)..row(end, f64::ceil);
        }
        let titles = self.titles_above(self.count);
        let row = |y: f64| ((y - self.top() as f64) / self.step() as f64).max(0.0);
        row(y - titles as f64).floor() as usize..row(end).ceil() as usize
    }

    /// Where the star of an item can be clicked: in the corner of its tile, or at the end of its
    /// name in the list, where the column of names ends at `names`.
    pub fn star(&self, tile: Rect, names: f32) -> Rect {
        let (x, y) = if self.rows_only() {
            (names - STAR - 4.0, tile.y + (tile.h - STAR) / 2.0)
        } else {
            (tile.x + tile.w - STAR - 4.0, tile.y + 4.0)
        };
        Rect {
            x,
            y,
            w: STAR,
            h: STAR,
        }
    }

    pub fn visible(&self, scroll: f64) -> Range<usize> {
        let rows = self.rows_between(scroll, scroll + self.height as f64);
        let at = |r: usize| self.around(r.min(self.rows()) * self.columns()).0;
        at(rows.start)..at(rows.end)
    }

    pub fn hit(&self, x: f32, y: f32, scroll: f64) -> Option<usize> {
        self.visible(scroll)
            .find(|&i| self.tile(i, scroll).contains(x, y))
    }

    /// The items that a frame covers at least a little of. Its place is relative to the top left of
    /// all contents, not of what is on screen, so it can be higher than the window.
    pub fn under(&self, x: Range<f32>, y: Range<f64>) -> impl Iterator<Item = usize> + '_ {
        // Tiles have some air around their contents.
        let air = if self.rows_only() { 1.0 } else { 8.0 };
        let height = self.row_height() as f64;
        let columns = self.columns();
        let rows = self.rows_between(y.start, y.end);
        let from = self.around(rows.start.min(self.rows()) * columns).0;
        let to = self.around((rows.end + 1).min(self.rows()) * columns).0;
        (from..to.min(self.count)).filter(move |&i| {
            let r = self.tile(i, 0.0);
            let top = self.row_top(i);
            x.start < r.x + r.w - air
                && x.end > r.x + air
                && y.start < top + height - air as f64
                && y.end > top + air as f64
        })
    }

    pub fn page_rows(&self) -> usize {
        ((self.height / self.step()) as usize).max(1)
    }
}

/// The size nearest to this one.
pub fn nearest_level(icon: f32) -> usize {
    nearest(ICONS, icon)
}

pub fn nearest_list_level(icon: f32) -> usize {
    nearest(LIST_SIZES.map(|s| s.0), icon)
}

fn nearest<const N: usize>(all: [f32; N], icon: f32) -> usize {
    let far = |i: &usize| (all[*i] - icon).abs();
    let nearest = (0..N).min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_of_every_size() {
        for level in 0..ICONS.len() {
            for width in [100.0, 777.0] {
                let g = Grid {
                    level,
                    width,
                    count: 1000,
                    height: 600.0,
                    ..Grid::default()
                };
                assert_eq!(nearest_level(g.icon()), level);
                let r = g.tile(20, 1000.0);
                assert!((r.w >= g.icon() + 14.0 || g.columns() == 1) && r.w >= g.text_width());
                assert!(g.columns() == 1 || g.tile(1, 0.0).x >= g.tile(0, 0.0).x + r.w);
                let v = g.visible(1000.0);
                assert!(v.contains(&g.hit(g.tile(v.start, 1000.0).x + 1.0, 4.0, 1000.0).unwrap()));
            }
        }
        assert_eq!(
            (nearest_level(0.0), nearest_level(1e9)),
            (0, ICONS.len() - 1)
        );
    }

    #[test]
    fn a_frame_covers_items() {
        let mut g = Grid {
            count: 1000,
            width: 560.0,
            height: 400.0,
            ..Grid::default()
        };
        assert_eq!(g.columns(), 5);
        let all = |g: &Grid, x, y| g.under(x, y).collect::<Vec<_>>();
        let (first, last) = (g.tile(0, 0.0), g.tile(6, 0.0));
        let (x, y) = (first.x + 20.0..last.x + 20.0, 20.0..last.y as f64 + 20.0);
        assert_eq!(all(&g, x.clone(), y), [0, 1, 5, 6]);
        assert_eq!(all(&g, 0.0..560.0, 0.0..1e9).len(), 1000);
        assert_eq!(all(&g, 0.0..560.0, -50.0..1.0).len(), 0);
        assert_eq!(
            all(&g, first.x + first.w - 1.0..first.x + first.w, 0.0..90.0).len(),
            0
        );
        g.groups = [7, 7];
        assert_eq!(all(&g, x, 20.0..g.row_top(7) + 20.0), [0, 1, 5, 6, 7, 8]);
        g.list = true;
        assert_eq!(all(&g, 15.0..16.0, 5.0..70.0), [0, 1, 2]);
        g.count = 2;
        g.groups = [0, 0];
        assert_eq!(all(&g, 15.0..16.0, 5.0..1e6), [0, 1]);
    }

    #[test]
    fn the_others_start_on_a_new_row() {
        // Rows of 5 and 2, and then 4.
        let g = Grid {
            count: 11,
            groups: [7, 7],
            width: 560.0,
            height: 1000.0,
            ..Grid::default()
        };
        assert_eq!((g.columns(), g.rows()), (5, 3));
        assert_eq!((g.row(6), g.row(7), g.row(10)), (1, 2, 2));
        assert_eq!(g.tile(7, 0.0).x, g.tile(0, 0.0).x);
        assert_eq!(g.visible(0.0), 0..11);
        assert_eq!(g.visible(g.row_top(7) + 1.0).start, 7);
        assert_eq!(g.visible(g.row_top(5) + 1.0).start, 5);
        for i in 0..11 {
            let r = g.tile(i, 0.0);
            assert_eq!(g.hit(r.x + 1.0, r.y + 1.0, 0.0), Some(i));
            assert_eq!(g.at_slot(g.slot(i)), i);
        }
        // Beside the last of the first ones there is nothing.
        let (beside, below) = (g.tile(3, 0.0), g.tile(5, 0.0));
        assert_eq!(g.hit(beside.x + 1.0, below.y + 1.0, 0.0), None);
        assert_eq!((g.at_slot(8), g.at_slot(99)), (6, 10));
        // Three groups: rows of 5 and 2, then 1, then 3.
        let three = Grid {
            groups: [7, 8],
            ..g.clone()
        };
        assert_eq!((three.row(6), three.row(7), three.row(8)), (1, 2, 3));
        assert_eq!(
            (three.rows(), three.at_slot(13), three.at_slot(16)),
            (4, 7, 9)
        );
        assert_eq!(three.visible(three.row_top(8) + 1.0).start, 8);
        for i in 0..11 {
            let r = three.tile(i, 0.0);
            assert_eq!(three.hit(r.x + 1.0, r.y + 1.0, 0.0), Some(i));
            assert_eq!(three.at_slot(three.slot(i)), i);
        }
        // Nothing before the second group, or before the third.
        let no_first = Grid {
            groups: [0, 3],
            ..g.clone()
        };
        assert_eq!((no_first.row(2), no_first.row(3)), (0, 1));
        // Only first ones, or none at all.
        assert_eq!(
            Grid {
                count: 7,
                ..g.clone()
            }
            .rows(),
            2
        );
        assert_eq!(
            Grid {
                count: 0,
                groups: [0, 0],
                ..g.clone()
            }
            .rows(),
            0
        );
        assert_eq!(
            Grid {
                list: true,
                ..g.clone()
            }
            .rows(),
            11
        );
    }

    #[test]
    fn only_items_near_the_screen_are_visible() {
        let g = Grid {
            count: 50_000,
            width: 900.0,
            height: 600.0,
            ..Grid::default()
        };
        for scroll in [0.0, 5_000.0, g.max_scroll()] {
            let v = g.visible(scroll);
            assert!(v.len() <= g.columns() * 7, "{v:?}");
            assert!(g.tile(v.start, scroll).y <= TOP);
        }
        assert_eq!(g.visible(g.max_scroll()).end, 50_000);
        assert_eq!(g.visible(0.0).start, 0);
    }

    #[test]
    fn hit_finds_the_tile_it_draws() {
        let g = Grid {
            count: 1000,
            width: 777.0,
            height: 600.0,
            ..Grid::default()
        };
        for i in g.visible(1234.0) {
            let r = g.tile(i, 1234.0);
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            assert_eq!(g.hit(x, y, 1234.0), Some(i));
        }
        assert_eq!(g.hit(1.0, 1.0, 0.0), None);
    }

    #[test]
    fn the_list_has_one_item_per_row() {
        let g = Grid {
            list: true,
            count: 50_000,
            width: 700.0,
            height: 600.0,
            ..Grid::default()
        };
        assert_eq!(g.rows(), 50_000);
        for scroll in [0.0, 777.0, g.max_scroll()] {
            let v = g.visible(scroll);
            assert!(v.len() <= 23, "{v:?}");
            let r = g.tile(v.start + 3, scroll);
            assert_eq!(g.hit(r.x + 5.0, r.y + 1.0, scroll), Some(v.start + 3));
        }
        assert_eq!(g.visible(g.max_scroll()).end, 50_000);
    }

    #[test]
    fn home_has_a_title_above_each_group() {
        for width in [120.0, 400.0, 900.0, 1500.0] {
            let g = Grid {
                cards: true,
                list: true,
                count: 40,
                groups: [6, 40],
                width,
                height: 300.0,
                ..Grid::default()
            };
            let titles = g.titles(0.0);
            assert!(titles[0].y + titles[0].h < g.tile(0, 0.0).y);
            let last = g.tile(5, 0.0);
            assert!(last.y + last.h < titles[1].y);
            assert!(titles[1].y + titles[1].h < g.tile(6, 0.0).y);
            for scroll in [0.0, 130.0, g.max_scroll()] {
                let shown = g.visible(scroll);
                for i in 0..40 {
                    let r = g.tile(i, scroll);
                    if r.y + r.h > 0.0 && r.y < 300.0 {
                        assert!(shown.contains(&i));
                        assert_eq!(g.hit(r.x + 1.0, r.y + 1.0, scroll), Some(i));
                    }
                }
            }
            let all: Vec<_> = g.under(0.0..width, 0.0..1e6).collect();
            assert_eq!(all.len(), 40);
            let empty = Grid {
                count: 6,
                groups: [6, 6],
                hint: true,
                ..g.clone()
            };
            let hint = empty.hint_place(0.0);
            assert_eq!(hint.y, g.tile(6, 0.0).y);
            // Recent files below favourites, and below the hint in place of them.
            for (second, hint) in [(20, false), (6, true)] {
                let g = Grid {
                    groups: [6, second],
                    hint,
                    ..g.clone()
                };
                let title = g.titles(0.0)[2];
                let above = match hint {
                    true => g.hint_place(0.0),
                    false => g.tile(second - 1, 0.0),
                };
                assert!(above.y + above.h < title.y);
                assert!(title.y + title.h < g.tile(second, 0.0).y);
                for scroll in [0.0, 130.0, 400.0, g.max_scroll()] {
                    let shown = g.visible(scroll);
                    for i in 0..40 {
                        let r = g.tile(i, scroll);
                        if r.y + r.h > 0.0 && r.y < 300.0 {
                            assert!(shown.contains(&i));
                            assert_eq!(g.hit(r.x + 1.0, r.y + 1.0, scroll), Some(i));
                        }
                    }
                }
                assert_eq!(g.under(0.0..width, 0.0..1e6).count(), 40);
            }
        }
    }

    #[test]
    fn tiles_fill_the_rows() {
        for width in [500.0, 777.0, 1100.0] {
            for level in 0..ICONS.len() {
                let g = Grid {
                    count: 100,
                    level,
                    width,
                    height: 600.0,
                    ..Grid::default()
                };
                let last = g.tile(g.columns() - 1, 0.0);
                let left = width - last.x - last.w;
                assert!((0.0..g.columns() as f32).contains(&left), "{left}");
            }
        }
    }

    #[test]
    fn tiny_and_empty_windows_are_safe() {
        for (count, width, height) in [
            (0, 0.0, 0.0),
            (5, 0.0, 0.0),
            (5, 10.0, 5.0),
            (0, 900.0, 600.0),
        ] {
            let g = Grid {
                count,
                width,
                height,
                ..Grid::default()
            };
            assert!(g.columns() * g.rows() >= count);
            let _ = (g.visible(0.0), g.hit(5.0, 5.0, 0.0), g.max_scroll());
        }
    }

    /// Every place that is computed for groups agrees with counting one after the other.
    #[test]
    fn groups_lie_one_below_the_other() {
        use crate::groups::{Label, Part, Parts};
        for list in [false, true] {
            for counts in [
                vec![5, 0, 1, 12, 0, 0, 7],
                vec![0, 0],
                vec![3],
                vec![0, 90, 200],
            ] {
                let mut start = 0;
                let part = |(k, &count): (usize, &usize)| {
                    start += count;
                    Part {
                        label: Label::Size(k as u8),
                        start: start - count,
                        count,
                        folded: count == 0,
                    }
                };
                let all: Vec<Part> = counts.iter().enumerate().map(part).collect();
                let g = Grid {
                    width: 700.0,
                    height: 400.0,
                    count: start,
                    list,
                    level: 3,
                    parts: Some(Rc::new(Parts::new(all.clone()))),
                    ..Grid::default()
                };
                let columns = g.columns();
                let mut bottom = 0.0_f32;
                let mut rows = 0;
                for (k, p) in all.iter().enumerate() {
                    let head = g.head(k, 0.0);
                    assert!(head.y >= bottom && head.y < bottom + 20.0, "{counts:?} {k}");
                    bottom = head.y + head.h;
                    for i in p.start..p.start + p.count {
                        let n = i - p.start;
                        let r = g.tile(i, 0.0);
                        assert_eq!(g.slot(i), (rows + n / columns) * columns + n % columns);
                        assert!(r.y >= bottom - 0.1 || n % columns > 0);
                        let hit = g.hit(r.x + r.w / 2.0, 10.0, r.y as f64);
                        assert_eq!(hit, Some(i));
                        if n % columns == columns - 1 || n == p.count - 1 {
                            bottom = r.y + r.h;
                        }
                    }
                    rows += p.count.div_ceil(columns);
                }
                let end = (bottom + AFTER - 400.0).max(0.0) as f64;
                assert!((g.max_scroll() - end).abs() < 1.0, "{counts:?} {end}");
                // What is on screen, wherever one is.
                let mut y = 0.0;
                while y <= g.max_scroll() {
                    let seen = |r: Rect| r.y + r.h > 0.0 && r.y < 400.0;
                    let visible = g.visible(y);
                    for i in 0..start {
                        assert!(
                            !seen(g.tile(i, y)) || visible.contains(&i),
                            "{counts:?} {i} {y}"
                        );
                    }
                    assert!(visible.len() <= (400.0 / g.step()) as usize * columns + 3 * columns);
                    for k in 0..all.len() {
                        assert_eq!(
                            seen(g.head(k, y)),
                            g.heads_visible(y).contains(&k),
                            "{k} {y}"
                        );
                    }
                    y += 13.0;
                }
            }
        }
    }
}
