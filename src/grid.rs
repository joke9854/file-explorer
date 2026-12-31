//! Where each item sits, in the grid or in the list. All sizes are in 1/96 inch units, so
//! they do not depend on the screen's scaling.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use crate::glints::Shape;
use crate::groups::Parts;

/// How high pictures are in the grid and in the list. Any whole number will do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sizes {
    pub grid: u32,
    pub list: u32,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes { grid: 48, list: 24 }
    }
}

impl Sizes {
    pub fn of(&self, list: bool) -> u32 {
        if list { self.list } else { self.grid }
    }

    /// The same with another size for one of them.
    pub fn with(self, list: bool, size: u32) -> Sizes {
        let size = size.clamp(least(list), most(list));
        match list {
            true => Sizes { list: size, ..self },
            false => Sizes { grid: size, ..self },
        }
    }
}

/// Single numbers would take too long with the wheel and with keys, so those go from one of these to the next.
const GRID_STOPS: &[u32] = &[
    48, 60, 72, 84, 96, 112, 128, 152, 176, 216, 256, 320, 384, 448, 512,
];
const LIST_STOPS: &[u32] = &[16, 24, 32, 44, 60, 76, 96];

fn stops(list: bool) -> &'static [u32] {
    if list { LIST_STOPS } else { GRID_STOPS }
}

pub fn least(list: bool) -> u32 {
    stops(list)[0]
}

pub fn most(list: bool) -> u32 {
    stops(list)[stops(list).len() - 1]
}

/// The smallest size but one that the wheel stops at.
pub fn second(list: bool) -> u32 {
    stops(list)[1]
}

/// The size so many stops further, upwards or downwards.
pub fn stop_after(list: bool, size: u32, by: i32) -> u32 {
    let all = stops(list);
    let above = all.partition_point(|&s| s <= size) as i32;
    let below = all.partition_point(|&s| s < size) as i32;
    let at = if by > 0 { above + by - 1 } else { below + by };
    match by {
        0 => size,
        _ => all[at.clamp(0, all.len() as i32 - 1) as usize],
    }
}

/// Where a size is on a slider, from 0 to 1. Each step on it makes pictures larger by the same share.
pub fn part_of_slider(list: bool, size: u32) -> f32 {
    let (least, most) = (least(list) as f32, most(list) as f32);
    ((size as f32 / least).ln() / (most / least).ln()).clamp(0.0, 1.0)
}

pub fn size_at(list: bool, part: f32) -> u32 {
    let (least, most) = (least(list) as f32, most(list) as f32);
    (least * (most / least).powf(part.clamp(0.0, 1.0))).round() as u32
}

/// Pictures in the list have a little room above and below.
const ROW_MORE: f32 = 10.0;
const LEAST_ROW: f32 = 28.0;
/// The room for a picture there, by its height, so that all names begin at the same place.
const LIST_BOX: f32 = 1.35;
/// How much space there is between items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Space {
    Wide,
    Normal,
    #[default]
    Compact,
}

/// What that means.
struct Room {
    /// Tiles are never narrower than this, for the names.
    least: f32,
    /// How wide they are for a size: so many times that, and so much more.
    times: f32,
    more: f32,
    /// Between the edge of a tile and what is in it, and between its picture and the name.
    side: f32,
    above: f32,
    gap: f32,
    below: f32,
    /// How much lower the rows of the list are.
    lower: f32,
}

/// Unless there is much space, tiles get only so much wider to fill the rows, and the rest stays at the right.
const WIDER: f32 = 1.06;

impl Space {
    fn room(self) -> Room {
        let (least, times, more, [side, above, gap, below], lower) = match self {
            Space::Wide => (104.0, 1.4, 14.0, [8.0, 12.0, 7.0, 9.0], 0.0),
            Space::Normal => (94.0, 1.34, 10.0, [5.0, 7.0, 5.0, 5.0], 2.0),
            Space::Compact => (84.0, 1.34, 4.0, [2.0, 4.0, 4.0, 2.0], 6.0),
        };
        Room {
            least,
            times,
            more,
            side,
            above,
            gap,
            below,
            lower,
        }
    }
}

/// The free space between tiles.
const GAP: f32 = 2.0;
/// The usual size of names and columns, and how many lines a name has.
pub const USUAL_TEXT: f32 = 12.0;
pub const USUAL_LINES: usize = 3;

/// The box for selecting an item, when tiles and rows have room for all of it, and the least it keeps from their edges.
const TICK: f32 = 18.0;
const TICK_FREE: f32 = 2.0;
/// From the corner of a tile, and what a click may miss it by.
const TICK_IN: f32 = 5.0;
const TICK_NEAR: f32 = 3.0;
/// Between it and the picture in the list.
const TICK_AFTER: f32 = 8.0;

thread_local! {
    /// Whether there are boxes for selecting.
    static TICKS: Cell<bool> = const { Cell::new(false) };
    /// What was chosen for these three. Everything about the window happens in one thread.
    static CHOSEN: Cell<(f32, usize, Space)> =
        const { Cell::new((USUAL_TEXT, USUAL_LINES, Space::Wide)) };
}

/// Chooses how large names are, on how many lines, and the space between items. Returns whether the first is new, and
/// whether one of the others is.
pub fn choose_text(size: f32, lines: usize, space: Space) -> (bool, bool) {
    let was = CHOSEN.replace((size, lines, space));
    (was.0 != size, (was.1, was.2) != (lines, space))
}

/// Chooses whether items have a box for selecting. Returns whether that is new.
pub fn choose_ticks(on: bool) -> bool {
    TICKS.replace(on) != on
}

/// The room for it before every picture in the list.
pub fn tick_room() -> f32 {
    if TICKS.get() { TICK + TICK_AFTER } else { 0.0 }
}

fn space() -> Room {
    CHOSEN.get().2.room()
}

fn is_wide() -> bool {
    CHOSEN.get().2 == Space::Wide
}

/// How large icons in the grid are, for the size of thumbnails: at most as wide as our folder.
const ICON_PART: f32 = 0.79;

/// Above the picture in a tile.
pub fn icon_top() -> f32 {
    space().above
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
    list_row() + line_height() - 2.0 - space().lower
}

pub const LIST_MARGIN: f32 = 8.0;
const LIST_TOP: f32 = 3.0;
/// Icons in the list and in the sidebar.
pub const SMALL_ICON: f32 = 16.0;
/// Where a row starts, with the box for selecting or else with the icon.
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
    /// One item per row, as wide as the columns.
    pub list: bool,
    /// Of both, whichever is shown.
    pub sizes: Sizes,
    pub count: usize,
    /// Where the second and the third group of items start. Each group starts on a new row.
    pub groups: [usize; 2],
    pub width: f32,
    pub height: f32,
    /// Where the columns of the list end. Rows go over the full width while that is not known.
    pub row_end: Option<f32>,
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
    /// How many lines the longest name in the folder needs. 0 while that is not known.
    pub lines: usize,
}

impl Grid {
    /// How many lines are kept free for names.
    pub fn name_lines(&self) -> usize {
        match self.lines {
            0 => max_lines(),
            _ if is_wide() => max_lines(),
            lines => lines.min(max_lines()),
        }
    }

    /// Whether that depends on the names.
    pub fn asks_lines(&self) -> bool {
        !is_wide() && !self.list && !self.cards
    }

    /// Whether there is one item in each row.
    pub fn rows_only(&self) -> bool {
        self.list && !self.cards
    }

    /// The height of an item, without the space between two.
    pub fn row_height(&self) -> f32 {
        if self.cards {
            CARD_HEIGHT + (2.0 * grown()).round().max(0.0)
        } else if self.list {
            let row = (self.list_icon() + ROW_MORE).max(LEAST_ROW) - space().lower;
            let row = row + (2.0 * grown()).round();
            if self.below { row.max(tall_row()) } else { row }
        } else {
            self.fitted(self.name_lines())
        }
    }

    /// The height of a tile that ends below its name, which has so many lines. This much of it is highlighted, and only there it can be
    /// pressed.
    pub fn fitted(&self, lines: usize) -> f32 {
        // The folder of a result comes below the name.
        let lines = lines + self.below as usize;
        self.text_top() + lines as f32 * line_height() + space().below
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

    /// The size of what is no thumbnail and no folder of ours, in the grid.
    pub fn small_icon(&self) -> f32 {
        self.icon() * ICON_PART
    }

    /// The size of thumbnails in the grid.
    pub fn icon(&self) -> f32 {
        self.sizes.grid as f32
    }

    /// How high pictures in the list are.
    pub fn list_icon(&self) -> f32 {
        self.sizes.list as f32
    }

    /// How wide the room for them is.
    pub fn list_box(&self) -> f32 {
        (self.list_icon() * LIST_BOX).round()
    }

    /// The size that is chosen for what is shown now.
    pub fn size(&self) -> u32 {
        self.sizes.of(self.list)
    }

    fn least_width(&self) -> f32 {
        if self.cards {
            CARD_WIDTH
        } else {
            let room = space();
            (room.least).max((self.icon() * room.times + room.more).round())
        }
    }

    /// How wide a picture may be when it is `icon` high. It depends on that alone, so that pictures need not be
    /// made again for every width of the window.
    pub fn art_width(&self) -> f32 {
        self.least_width() - 2.0 * space().side
    }

    /// Whole units, so that all tiles are equal and their edges sharp.
    fn tile_width(&self) -> f32 {
        let columns = self.columns() as f32;
        let share = (self.room() + self.gap()) / columns - self.gap();
        let most = match self.cards || is_wide() {
            true => share,
            false => share.min(self.least_width() * WIDER),
        };
        most.floor().max(20.0)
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
        self.tile_width() - 2.0 * space().side
    }

    /// Where the name starts in a tile.
    pub fn text_top(&self) -> f32 {
        icon_top() + self.icon() + space().gap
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

    /// Right of the last column is no row any more, as in Windows Explorer.
    fn row_width(&self) -> f32 {
        // Sums of fractions are not exact.
        let end = self.row_end.filter(|end| *end < self.width - 0.5);
        (end.unwrap_or(self.width) - LIST_MARGIN).max(0.0)
    }

    /// The tile on screen, relative to the top left of the grid area.
    pub fn tile(&self, i: usize, scroll: f64) -> Rect {
        let y = (self.row_top(i) - scroll) as f32;
        if self.rows_only() {
            return Rect {
                x: LIST_MARGIN,
                y,
                w: self.row_width(),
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

    /// The same for all places of a group, for files on their way between them.
    pub fn shape(&self) -> Shape {
        let head = self.parts.as_ref().map_or(0.0, |_| self.head_step());
        let (x, w) = match self.rows_only() {
            true => (LIST_MARGIN, self.row_width()),
            false => (self.left(), self.tile_width()),
        };
        let h = self.row_height();
        Shape {
            columns: self.columns(),
            first: Rect { x, y: head, w, h },
            right: w + self.gap(),
            down: self.step(),
        }
    }

    /// Where a group begins on screen, with its heading if there is one.
    pub fn group_top(&self, k: usize, scroll: f64) -> f32 {
        match self.parts {
            Some(_) => self.head(k, scroll).y,
            None => (self.top() as f64 - scroll) as f32,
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

    /// The box that selects an item, in the corner of its tile or before its picture in the list. Home has none.
    pub fn tick(&self, tile: Rect) -> Option<Rect> {
        if !TICKS.get() || self.cards {
            return None;
        }
        let free = 2.0 * TICK_FREE;
        let size = TICK.min(tile.h - free).min(tile.w - free).max(0.0);
        let (x, y) = match self.list {
            true => (tile.x + ICON_LEFT, tile.y + (tile.h - size) / 2.0),
            false => (tile.x + TICK_IN, tile.y + TICK_IN),
        };
        let (w, h) = (size, size);
        Some(Rect { x, y, w, h })
    }

    /// Whether a click there is for that box.
    pub fn on_tick(&self, tile: Rect, x: f32, y: f32) -> bool {
        self.tick(tile).is_some_and(|r| {
            let more = 2.0 * TICK_NEAR;
            Rect {
                x: r.x - TICK_NEAR,
                y: r.y - TICK_NEAR,
                w: r.w + more,
                h: r.h + more,
            }
            .contains(x, y)
        })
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
    /// all contents, not of what is on screen, so it can be higher than the window. `height` says how much of an item is highlighted.
    pub fn under<'a>(
        &'a self,
        x: Range<f32>,
        y: Range<f64>,
        height: impl Fn(usize) -> f32 + 'a,
    ) -> impl Iterator<Item = usize> + 'a {
        const AIR: f32 = 1.0;
        let columns = self.columns();
        let rows = self.rows_between(y.start, y.end);
        let from = self.around(rows.start.min(self.rows()) * columns).0;
        let to = self.around((rows.end + 1).min(self.rows()) * columns).0;
        (from..to.min(self.count)).filter(move |&i| {
            let r = self.tile(i, 0.0);
            let top = self.row_top(i);
            x.start < r.x + r.w - AIR
                && x.end > r.x + AIR
                && y.start < top + (height(i) - AIR) as f64
                && y.end > top + AIR as f64
        })
    }

    pub fn page_rows(&self) -> usize {
        ((self.height / self.step()) as usize).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_for_selecting_has_room_everywhere() {
        for space in [Space::Wide, Space::Normal, Space::Compact] {
            for text in [11.0, 12.0, 15.0] {
                for (list, size) in [(false, 48), (false, 512), (true, 16), (true, 96)] {
                    choose_text(text, 3, space);
                    let g = Grid {
                        list,
                        sizes: Sizes::default().with(list, size),
                        width: 700.0,
                        height: 600.0,
                        count: 100,
                        ..Grid::default()
                    };
                    let tile = g.tile(1, 0.0);
                    choose_ticks(false);
                    assert_eq!((g.tick(tile), tick_room()), (None, 0.0));
                    assert!(!g.on_tick(tile, tile.x + 10.0, tile.y + 10.0));
                    assert!(choose_ticks(true) && !choose_ticks(true));
                    let r = g.tick(tile).unwrap();
                    assert!(r.w == r.h && (12.0..=TICK).contains(&r.w), "{r:?}");
                    assert!(r.x > tile.x && r.y > tile.y);
                    let below = if list {
                        tile.y + tile.h
                    } else {
                        tile.y + g.text_top()
                    };
                    assert!(r.y + r.h < below, "{r:?} in {tile:?}");
                    if list {
                        assert!(r.x + r.w < tile.x + ICON_LEFT + tick_room());
                    } else {
                        assert!(r.x + r.w < g.star(tile, 0.0).x);
                    }
                    assert!(g.on_tick(tile, r.x - 1.0, r.y + r.h / 2.0));
                    assert!(!g.on_tick(tile, r.x + r.w + 4.0, r.y));
                }
            }
        }
        let home = Grid {
            cards: true,
            ..Grid::default()
        };
        assert_eq!(home.tick(Rect::default()), None);
    }

    #[test]
    fn tiles_of_every_size() {
        for grid in 48..=512 {
            for width in [100.0, 777.0] {
                let g = Grid {
                    sizes: Sizes { grid, list: 24 },
                    width,
                    count: 1000,
                    height: 600.0,
                    ..Grid::default()
                };
                let r = g.tile(20, 1000.0);
                assert!((r.w >= g.icon() + 14.0 || g.columns() == 1) && r.w >= g.text_width());
                assert!(g.columns() == 1 || g.tile(1, 0.0).x >= g.tile(0, 0.0).x + r.w);
                let v = g.visible(1000.0);
                // Between two rows there is nothing.
                let hit = g.hit(g.tile(v.start, 1000.0).x + 1.0, 4.0, 1000.0);
                assert!(hit.is_none_or(|i| v.contains(&i)));
            }
        }
    }

    #[test]
    fn every_size_has_a_place_on_the_slider() {
        for list in [false, true] {
            for size in least(list)..=most(list) {
                assert_eq!(size_at(list, part_of_slider(list, size)), size);
            }
            let all: Vec<_> = stops(list).to_vec();
            assert!(all.windows(2).all(|w| stop_after(list, w[0], 1) == w[1]));
            assert!(all.windows(2).all(|w| stop_after(list, w[1], -1) == w[0]));
        }
        assert_eq!(
            (stop_after(false, 100, 1), stop_after(false, 100, -1)),
            (112, 96)
        );
        assert_eq!(
            (stop_after(false, 100, -9), stop_after(false, 100, 99)),
            (48, 512)
        );
        let rows = [16, 24, 32, 44, 60].map(|list| {
            let sizes = Sizes { grid: 48, list };
            Grid {
                list: true,
                sizes,
                ..Grid::default()
            }
            .row_height()
        });
        assert_eq!(rows, [28.0, 34.0, 42.0, 54.0, 70.0]);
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
        let all = |g: &Grid, x, y| g.under(x, y, |_| g.row_height()).collect::<Vec<_>>();
        let (first, last) = (g.tile(0, 0.0), g.tile(6, 0.0));
        let (x, y) = (first.x + 20.0..last.x + 20.0, 20.0..last.y as f64 + 20.0);
        assert_eq!(all(&g, x.clone(), y), [0, 1, 5, 6]);
        assert_eq!(all(&g, 0.0..560.0, 0.0..1e9).len(), 1000);
        assert_eq!(all(&g, 0.0..560.0, -50.0..1.0).len(), 0);
        assert_eq!(
            all(&g, first.x + first.w - 1.0..first.x + first.w, 0.0..90.0).len(),
            0
        );
        // Below its name a tile is not highlighted, so a frame there touches only those beside and below it that are.
        let r = g.tile(6, 0.0);
        let (from, short) = (r.y + g.fitted(1) + 2.0, |i| {
            g.fitted(if i == 6 { 1 } else { 3 })
        });
        assert!(from < r.y + r.h - 10.0 && g.fitted(g.name_lines()) == r.h);
        let y = from as f64..from as f64 + 6.0;
        let touched: Vec<_> = g.under(x.clone(), y, short).collect();
        assert_eq!(touched, [5]);
        g.groups = [7, 7];
        assert_eq!(all(&g, x, 20.0..g.row_top(7) + 20.0), [0, 1, 5, 6, 7, 8]);
        (g.list, g.sizes.list) = (true, 16);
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
    fn rows_end_with_the_columns() {
        let mut g = Grid {
            list: true,
            count: 100,
            width: 700.0,
            height: 600.0,
            ..Grid::default()
        };
        let y = g.tile(3, 0.0).y + 5.0;
        assert_eq!(g.hit(690.0, y, 0.0), Some(3));
        g.row_end = Some(400.0);
        assert_eq!(g.hit(395.0, y, 0.0), Some(3));
        assert_eq!(g.hit(405.0, y, 0.0), None);
        let beside = |x| g.under(x, 0.0..500.0, |_| g.row_height()).count();
        assert!(beside(390.0..600.0) > 5);
        assert_eq!(beside(420.0..600.0), 0);
        g.row_end = Some(699.9);
        assert_eq!(g.tile(0, 0.0).w, 700.0 - LIST_MARGIN);
        g.cards = true;
        g.row_end = Some(10.0);
        assert!(g.tile(0, 0.0).w > 100.0);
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
            let all: Vec<_> = g.under(0.0..width, 0.0..1e6, |_| g.row_height()).collect();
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
                assert_eq!(
                    g.under(0.0..width, 0.0..1e6, |_| g.row_height()).count(),
                    40
                );
            }
        }
    }

    #[test]
    fn tiles_fill_the_rows() {
        for width in [500.0, 777.0, 1100.0] {
            for grid in [48, 60, 113, 256, 512] {
                let g = Grid {
                    count: 100,
                    sizes: Sizes { grid, list: 24 },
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
                    sizes: Sizes { grid: 84, list: 24 },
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

    #[test]
    fn space_between_items() {
        let grid = |list, lines| Grid {
            list,
            lines,
            count: 100,
            width: 960.0,
            height: 600.0,
            ..Grid::default()
        };
        // Columns, width of a tile, height for one line and for three, and rows of the list.
        let seen = [Space::Wide, Space::Normal, Space::Compact].map(|space| {
            choose_text(USUAL_TEXT, USUAL_LINES, space);
            let g = grid(false, 1);
            let rows = [24, 16].map(|list| {
                let sizes = Sizes { grid: 48, list };
                Grid {
                    sizes,
                    ..grid(true, 1)
                }
                .row_height()
            });
            let last = g.tile(g.columns() - 1, 0.0);
            assert!(last.x + last.w <= g.width);
            assert_eq!(g.hit(last.x + last.w + 40.0, last.y + 9.0, 0.0), None);
            (
                (g.columns(), last.w, g.text_width()),
                (
                    g.row_height(),
                    grid(false, 9).row_height(),
                    grid(false, 0).row_height(),
                ),
                rows,
            )
        });
        choose_text(USUAL_TEXT, USUAL_LINES, Space::Wide);
        assert_eq!(
            seen,
            [
                ((8, 117.0, 101.0), (124.0, 124.0, 124.0), [34.0, 28.0]),
                ((9, 99.0, 89.0), (81.0, 113.0, 113.0), [32.0, 26.0]),
                ((11, 84.0, 80.0), (74.0, 106.0, 106.0), [28.0, 22.0]),
            ]
        );
    }
}
