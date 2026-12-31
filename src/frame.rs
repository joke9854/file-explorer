//! How the window is divided. All sizes are in 1/96 inch units.

use crate::grid::{self, Grid, LIST_MARGIN, Rect};
use crate::listing::Column;
use crate::tabs::TITLE;

/// Where one is, with the search at its right.
pub const PATH_ROW: f32 = 42.0;
/// The row of buttons for files.
pub const TOOLS: f32 = 40.0;
/// Where everything between the bars begins.
pub const TOP: f32 = TITLE + PATH_ROW + TOOLS;
/// The line of text at the bottom of the window.
pub const STATUS: f32 = 28.0;
/// The titles of the columns, above a list.
pub const HEADER: f32 = 30.0;
pub const SCROLLBAR: f32 = 14.0;
/// Room at the sides of the bars, and all their buttons.
pub const BAR_PAD: f32 = 8.0;
pub const BUTTON: f32 = 32.0;
/// It grows with the words in it.
fn sidebar_width() -> f32 {
    208.0 + 16.0 * grid::grown()
}

/// How narrow and how wide it can be made. The files keep most of the window.
pub const SIDE_LEAST: f32 = 150.0;
const SIDE_MOST: f32 = 480.0;
const SIDE_PART: f32 = 0.4;

/// Up to this width of the window the sidebar is gone, and of two panes only the active one is shown.
const NARROW: f32 = 620.0;
/// Up to this width there is no preview, and the search is a button.
const MEDIUM: f32 = 860.0;
/// Up to this width there is no preview beside two panes.
const PREVIEW_AND_TWO: f32 = 1000.0;
/// Up to this width the preview gets less, unless someone chose its width.
const WIDE: f32 = 1180.0;
/// Up to this width only the last part of the path is shown, and nothing that is used rarely.
const NARROWEST: f32 = 480.0;
const PANE_TITLE: f32 = 32.0;
/// What is said about a search, with a button.
const NOTE: f32 = 40.0;
/// Lines between parts are thin, but can be grabbed this much beside them.
const LINE: f32 = 1.0;
const GRAB: f32 = 3.0;
/// The preview pane when nobody has changed its width.
pub const PREVIEW: f32 = 330.0;
const PREVIEW_LESS: f32 = 290.0;
const NARROWEST_PREVIEW: f32 = 180.0;
/// The items get this much at least; with less, there is no preview.
const LEAST_ITEMS: f32 = 220.0;
/// A message in the corner: its text, the lines of it, and the room around it.
pub fn notice_line() -> f32 {
    18.0 + (1.5 * grid::grown()).round()
}

pub const NOTICE_WIDEST: f32 = 480.0;
/// Where the names begin in a panel with subfolders, and the room after them.
pub const PANEL_NAME: f32 = 32.0;
pub const PANEL_END: f32 = 16.0;
const NARROWEST_PANE: f32 = 150.0;
const SEARCH: f32 = 250.0;
const SEARCH_LESS: f32 = 220.0;
const SEARCH_BUTTON: f32 = 36.0;
const SLIDER: f32 = 96.0;
/// Room for three digits beside it, also with larger text.
const SIZE_BOX: f32 = 36.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// The width that was chosen for the sidebar.
    pub side: Option<f32>,
    pub width: f32,
    pub height: f32,
    /// The part of the room that the left one of two panes gets; `None` with a single pane.
    pub split: Option<f32>,
    /// The width someone wants for the preview pane, while that is open.
    pub preview: Option<f32>,
    /// The pane that is used. In a narrow window it is the only one that is shown.
    pub active: usize,
    /// Whether the search is in use, which gives it room where it is a button otherwise.
    pub searching: bool,
}

/// Where the parts of one pane are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// The name of the folder; without height when there is a single pane.
    pub title: Rect,
    /// What is said about a search; without height unless there is one.
    pub note: Rect,
    /// The titles of the columns.
    pub header: Rect,
    /// The items, without the scrollbar at their right.
    pub items: Rect,
}

impl Area {
    /// Without column titles: gives the items their room.
    pub fn without_header(mut self) -> Area {
        self.items.y -= self.header.h;
        self.items.h += self.header.h;
        self.header.h = 0.0;
        self
    }

    /// Makes room for what is said about a search.
    pub fn with_note(mut self) -> Area {
        let h = NOTE.min(self.items.h);
        self.note = Rect { h, ..self.header };
        self.header.y += h;
        self.items.y += h;
        self.items.h -= h;
        self
    }

    /// The text about the search, and its button when that is `button` wide.
    pub fn note_parts(&self, button: f32) -> (Rect, Rect) {
        let n = self.note;
        let (x, w) = (n.x + 12.0, (n.w - 24.0).max(0.0));
        let button = if n.h < NOTE { 0.0 } else { button.min(w) };
        let gap = if button > 0.0 { 10.0 } else { 0.0 };
        (
            rect(x, n.y, w - button - gap, n.h - LINE),
            rect(x + w - button, n.y + 6.0, button, n.h - LINE - 12.0),
        )
    }

    /// The cross that closes this one of two panes.
    pub fn cross(&self) -> Rect {
        let t = self.title;
        let h = 22.0_f32.min(t.h);
        rect(t.x + t.w - 28.0, t.y + (t.h - h) / 2.0, h.min(t.w), h)
    }

    pub fn scrollbar(&self) -> Rect {
        Rect {
            x: self.items.x + self.items.w,
            w: SCROLLBAR.min(self.header.w),
            ..self.items
        }
    }
}

/// The parts of the search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchParts {
    /// All of the box.
    pub field: Rect,
    /// The text in it, between the lens and the cross that ends the search.
    pub text: Rect,
    pub cross: Rect,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
    }
}

impl Frame {
    /// The room between the bars.
    fn middle(&self, x: f32, w: f32) -> Rect {
        rect(x, TOP, w, self.height - TOP - STATUS)
    }

    pub fn sidebar(&self) -> Rect {
        let w = match self.side {
            _ if self.width <= NARROW => 0.0,
            None => sidebar_width(),
            Some(w) => w.round().clamp(SIDE_LEAST, self.side_most()),
        };
        self.middle(0.0, w)
    }

    /// The widest that the sidebar can be made now.
    pub fn side_most(&self) -> f32 {
        (self.width * SIDE_PART)
            .floor()
            .clamp(SIDE_LEAST, SIDE_MOST)
    }

    /// Where the sidebar can be grabbed to make it wider.
    pub fn side_edge(&self) -> Option<Rect> {
        let s = self.sidebar();
        (s.w > 0.0).then(|| rect(s.w - 1.0 - GRAB, s.y, LINE + 2.0 * GRAB, s.h))
    }

    /// Whether the other one of two panes is hidden.
    pub fn one_hidden(&self) -> bool {
        self.split.is_some() && self.width <= NARROW
    }

    /// How the panes are divided, if both are shown.
    fn shown_split(&self) -> Option<f32> {
        self.split.filter(|_| !self.one_hidden())
    }

    /// Everything the panes share.
    fn room(&self) -> Rect {
        let x = self.sidebar().w;
        let end = self.preview().map_or(self.width, |r| r.x);
        self.middle(x, end - x)
    }

    /// Whether a preview can be shown in a window of this width.
    pub fn previews(&self) -> bool {
        let from = if self.split.is_some() {
            PREVIEW_AND_TWO
        } else {
            MEDIUM
        };
        self.width > from
    }

    fn preview_width(&self) -> Option<f32> {
        let least = match self.split {
            Some(_) => 2.0 * NARROWEST_PANE + LINE,
            None => LEAST_ITEMS,
        };
        let most = self.width - self.sidebar().w - least;
        let mut wanted = self.preview.filter(|_| self.previews())?;
        if wanted == PREVIEW && self.width <= WIDE {
            wanted = PREVIEW_LESS;
        }
        (most >= NARROWEST_PREVIEW).then(|| wanted.round().clamp(NARROWEST_PREVIEW, most))
    }

    /// The preview pane, if it is open and there is room for it. The line at its left belongs to it.
    pub fn preview(&self) -> Option<Rect> {
        let w = self.preview_width()?;
        Some(self.middle(self.width - w, w))
    }

    /// Where the line at the left of the preview pane can be grabbed.
    pub fn preview_edge(&self) -> Option<Rect> {
        let x = self.width - self.preview_width()?;
        Some(self.middle(x - GRAB, 2.0 * GRAB + LINE))
    }

    /// The width of the preview pane when what can be grabbed of its edge is dragged to `x`.
    pub fn preview_at(&self, x: f32) -> f32 {
        let mut wanted = Frame {
            preview: Some(self.width - x - GRAB),
            ..*self
        };
        if wanted.preview == Some(PREVIEW) && self.width <= WIDE {
            wanted.preview = Some(PREVIEW + 1.0);
        }
        wanted.preview_width().unwrap_or(PREVIEW)
    }

    /// The width for both panes together, without the line between them.
    fn both(&self) -> f32 {
        (self.room().w - LINE).max(0.0)
    }

    fn left_width(&self, split: f32) -> f32 {
        let least = NARROWEST_PANE.min(self.both() / 2.0);
        (self.both() * split)
            .round()
            .clamp(least, self.both() - least)
    }

    /// Where the line between two panes can be grabbed. The line is in the middle of it.
    pub fn divider(&self) -> Option<Rect> {
        let room = self.room();
        let x = room.x + self.left_width(self.shown_split()?);
        Some(self.middle(x - GRAB, 2.0 * GRAB + LINE))
    }

    /// How the room is divided when the left edge of the divider is at `x`.
    pub fn split_at(&self, x: f32) -> f32 {
        let part = (x + GRAB - self.room().x) / self.both().max(1.0);
        self.left_width(part) / self.both().max(1.0)
    }

    /// The left pane is 0 and the right one 1. One that is hidden has no width.
    pub fn pane(&self, p: usize) -> Area {
        let room = self.room();
        let title = if self.split.is_some() {
            PANE_TITLE.min(room.h)
        } else {
            0.0
        };
        let (x, w) = match self.shown_split() {
            None if self.split.is_some() && p != self.active => (room.x, 0.0),
            None => (room.x, room.w),
            Some(split) => {
                let left = self.left_width(split);
                if p == 0 {
                    (room.x, left)
                } else {
                    (room.x + left + LINE, self.both() - left)
                }
            }
        };
        let header = HEADER.min(room.h - title);
        let y = room.y + title + header;
        Area {
            title: rect(x, room.y, w, title),
            note: rect(x, room.y + title, w, 0.0),
            header: rect(x, room.y + title, w, header),
            items: rect(x, y, w - SCROLLBAR, room.y + room.h - y),
        }
    }

    /// Back, forward, up and refresh.
    pub fn button(&self, n: usize) -> Rect {
        let x = BAR_PAD + n as f32 * (BUTTON + 2.0);
        rect(x, TITLE + (PATH_ROW - BUTTON) / 2.0, BUTTON, BUTTON)
    }

    /// The bar with the path.
    pub fn path(&self) -> Rect {
        let last = self.button(3);
        let x = last.x + last.w + 8.0;
        rect(x, last.y, self.search().field.x - 8.0 - x, last.h)
    }

    /// Whether only the last part of the path has room.
    pub fn short_path(&self) -> bool {
        self.width <= NARROWEST
    }

    /// Whether the search is only a button at this moment.
    pub fn search_is_button(&self) -> bool {
        self.width <= MEDIUM && !self.searching
    }

    pub fn search(&self) -> SearchParts {
        let w = match self.width {
            w if w > MEDIUM => SEARCH,
            _ if self.searching => SEARCH_LESS,
            _ => SEARCH_BUTTON,
        };
        let last = self.button(3);
        let f = rect(self.width - BAR_PAD - w, last.y, w, last.h);
        let cross = f.h - 8.0;
        SearchParts {
            field: f,
            text: rect(f.x + 33.0, f.y, f.w - 33.0 - cross - 6.0, f.h),
            cross: rect(f.x + f.w - cross - 4.0, f.y + 4.0, cross.min(f.w), cross),
        }
    }

    /// The row of buttons for files.
    pub fn tools(&self) -> Rect {
        rect(0.0, TITLE + PATH_ROW, self.width, TOOLS)
    }

    pub fn status(&self) -> Rect {
        rect(0.0, self.height - STATUS, self.width, STATUS)
    }

    /// Changes the size of the pictures. Its ends are where the middle of the knob can go.
    pub fn slider(&self) -> Option<Rect> {
        let s = self.status();
        let x = s.x + s.w - BAR_PAD - SIZE_BOX - 4.0 - SLIDER;
        (self.width > NARROWEST).then(|| rect(x, s.y + 1.0, SLIDER, s.h - 1.0))
    }

    /// The size as a number, beside the slider. A click on it opens a menu.
    pub fn size_box(&self) -> Option<Rect> {
        let s = self.slider()?;
        Some(rect(s.x + s.w + 4.0, s.y + 2.0, SIZE_BOX, s.h - 5.0))
    }

    /// Where the knob is, for a part of the slider from 0 to 1.
    pub fn knob(&self, part: f32) -> Option<f32> {
        let s = self.slider()?;
        Some(s.x + 6.0 + part * (s.w - 12.0))
    }

    /// The part of the slider at a place.
    pub fn part_at(&self, x: f32) -> Option<f32> {
        let s = self.slider()?;
        Some(((x - s.x - 6.0) / (s.w - 12.0)).clamp(0.0, 1.0))
    }

    /// Shows the files as a grid or as a list.
    pub fn views(&self) -> [Rect; 2] {
        let s = self.status();
        let end = self.slider().map_or(s.x + s.w - BAR_PAD, |r| r.x - 6.0);
        let one = |n: f32| rect(end - 54.0 + n * 28.0, s.y + 2.0, 26.0, 24.0);
        [one(0.0), one(1.0)]
    }
}

/// Widths someone chose for the columns of the list. The others are automatic.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Widths(pub(crate) [Option<f32>; Column::COUNT]);

/// Some of the columns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Set(u16);

impl Set {
    pub fn of(columns: impl IntoIterator<Item = Column>) -> Set {
        Set(columns.into_iter().fold(0, |set, c| set | 1 << c as u16))
    }

    pub fn has(self, column: Column) -> bool {
        self.0 & (1 << column as u16) != 0
    }
}

/// The columns of a list as someone chose them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Columns {
    /// `None` for the usual ones, of which those are left out that have no room.
    pub set: Option<Set>,
    pub widths: Widths,
}

/// All columns that can be chosen, in the order in which they are shown.
pub const CHOOSABLE: [Column; 14] = [
    Column::Name,
    // These two only in the Recycle Bin.
    Column::Where,
    Column::Deleted,
    Column::Date,
    Column::Type,
    Column::Size,
    Column::Created,
    Column::Length,
    Column::Pixels,
    Column::Taken,
    Column::Artist,
    Column::Album,
    Column::Title,
    Column::Rate,
];

/// A column that is shown, with its place from the left edge of the items.
pub type Shown = (Column, f32, f32);

fn at_least(column: Column) -> f32 {
    match column {
        Column::Name => 120.0,
        Column::Folder | Column::Where => 80.0,
        Column::Size | Column::Length => 50.0,
        _ => 60.0,
    }
}

/// How wide a column is with text of the usual size, until someone changes it.
fn automatic(column: Column) -> f32 {
    match column {
        Column::Name => 140.0,
        Column::Type => 146.0,
        Column::Size => 100.0,
        Column::Length => 90.0,
        Column::Pixels => 120.0,
        Column::Rate => 130.0,
        Column::Artist | Column::Album | Column::Folder => 150.0,
        Column::Where => 220.0,
        Column::Title => 180.0,
        Column::Date | Column::Created | Column::Taken | Column::Deleted => 142.0,
    }
}

/// The columns that fit in a list of this width.
pub fn columns(width: f32, chosen: &Columns) -> Vec<Shown> {
    let pane = width + SCROLLBAR;
    let width = room(width);
    let larger = grid::text_size() / grid::USUAL_TEXT;
    let of = |column: Column| {
        let own = chosen.widths.0[column as usize];
        own.unwrap_or_else(|| (automatic(column) * larger).round())
    };
    let others = match chosen.set {
        Some(set) => {
            let names =
                match set == Set::of(crate::bin::COLUMNS) && chosen.widths == Widths::default() {
                    true => 200.0,
                    false => at_least(Column::Name),
                };
            all_that_fit(width, for_the_bin(pane, set), names, of)
        }
        None => usual_that_fit(pane, width, chosen, of),
    };
    let rest = width - others.iter().map(|s| s.1).sum::<f32>();
    let name = chosen.widths.0[Column::Name as usize];
    let name = name.unwrap_or(rest).min(rest);
    let mut x = LIST_MARGIN + name;
    let mut out = vec![(Column::Name, LIST_MARGIN, name)];
    for (column, w) in others {
        out.push((column, x, w));
        x += w;
    }
    out
}

/// The Recycle Bin as nobody has changed it leaves out what matters least there, as the usual columns do elsewhere.
fn for_the_bin(pane: f32, set: Set) -> Set {
    let leave_out = |c: &Column| match c {
        Column::Type => pane <= 980.0,
        Column::Size => pane <= 600.0,
        _ => false,
    };
    match set == Set::of(crate::bin::COLUMNS) {
        true => Set::of(crate::bin::COLUMNS.into_iter().filter(|c| !leave_out(c))),
        false => set,
    }
}

/// Whoever chose the columns sees all of them for as long as there is any room: they become narrower, and only then the last ones
/// are left out.
fn all_that_fit(
    width: f32,
    set: Set,
    names: f32,
    of: impl Fn(Column) -> f32,
) -> Vec<(Column, f32)> {
    let chosen = CHOOSABLE[1..].iter().filter(|c| set.has(**c));
    let mut all: Vec<_> = chosen.map(|&c| (c, of(c))).collect();
    let room = (width - at_least(Column::Name)).max(0.0);
    let narrow = |c: &(Column, f32)| at_least(c.0).min(c.1);
    while all.iter().map(narrow).sum::<f32>() > room + 0.5 {
        all.pop();
    }
    // Names get this much if the others can do with less.
    let least: f32 = all.iter().map(narrow).sum();
    let room = (width - names).max(least).min(room);
    // The place of a deleted file can do with less before a date is cut off.
    let mut wanted: f32 = all.iter().map(|c| c.1).sum();
    if let Some(place) = all.iter_mut().find(|c| c.0 == Column::Where) {
        let less = (wanted - room).clamp(0.0, place.1 - narrow(place));
        place.1 -= less;
        wanted -= less;
    }
    if wanted > room {
        let least: f32 = all.iter().map(narrow).sum();
        let part = (wanted - room) / (wanted - least).max(0.01);
        for c in &mut all {
            c.1 -= (c.1 - narrow(c)) * part;
        }
    }
    all
}

fn usual_that_fit(
    pane: f32,
    width: f32,
    chosen: &Columns,
    of: impl Fn(Column) -> f32,
) -> Vec<(Column, f32)> {
    // Someone who made another column wider accepts a shorter name.
    let name_at_least = if chosen.widths == Widths::default() {
        140.0
    } else {
        at_least(Column::Name)
    };
    let date = of(Column::Date);
    let kind = of(Column::Type);
    let size = of(Column::Size);
    // Half a unit of tolerance, because sums of fractions are not exact.
    let left = width - name_at_least + 0.5;
    let shown = [
        (Column::Date, date, pane > 420.0 && left >= size + date),
        (
            Column::Type,
            kind,
            pane > 980.0 && left >= size + date + kind,
        ),
        (Column::Size, size, pane > 300.0 && left >= size),
    ];
    let shown = shown.into_iter().filter(|s| s.2);
    shown.map(|s| (s.0, s.1)).collect()
}

fn room(width: f32) -> f32 {
    (width - LIST_MARGIN).max(0.0)
}

impl Columns {
    /// The widths after dragging the line at the right of a column until it is `wanted` wide.
    /// The columns behind it move along, and give up room when they reach the edge.
    /// `now` is what was shown when the dragging began.
    pub fn drag(&self, now: &[Shown], column: Column, wanted: f32, width: f32) -> Columns {
        let Some(k) = now.iter().position(|c| c.0 == column) else {
            return *self;
        };
        let before: f32 = now[..k].iter().map(|c| c.2).sum();
        let behind = &now[k + 1..];
        let needed: f32 = behind.iter().map(|c| c.2).sum();
        let least: f32 = behind.iter().map(|c| at_least(c.0).min(c.2)).sum();
        let most = room(width) - before - least;
        let w = wanted.min(most).max(at_least(column).min(now[k].2));
        let missing = (needed - (room(width) - before - w)).max(0.0);
        let part = missing / (needed - least).max(0.01);
        let mut out = *self;
        for c in &now[..k] {
            out.widths.0[c.0 as usize] = Some(c.2);
        }
        out.widths.0[column as usize] = Some(w);
        for c in behind {
            out.widths.0[c.0 as usize] = Some(c.2 - (c.2 - at_least(c.0).min(c.2)) * part);
        }
        // While everything fills the window, the name keeps following the window's size.
        if before + w + needed - missing >= room(width) - 1.0 {
            out.widths.0[Column::Name as usize] = None;
        }
        out
    }

    /// Makes a column as wide as its contents, as far as there is room. For a long name the
    /// type, which has room to spare, becomes narrower; date and size stay readable.
    pub fn fit(&self, now: &[Shown], column: Column, contents: f32, width: f32) -> Columns {
        const SHORT_TYPE: f32 = 100.0;
        let mut out = *self;
        let others = now.iter().filter(|c| c.0 != column && c.0 != Column::Name);
        let mut most = room(width) - others.map(|c| c.2).sum::<f32>();
        if column != Column::Name {
            most -= at_least(Column::Name);
        } else if contents > most {
            if let Some(kind) = now.iter().find(|c| c.0 == Column::Type) {
                let given = (contents - most).min(kind.2 - SHORT_TYPE).max(0.0);
                out.widths.0[Column::Type as usize] = Some(kind.2 - given);
            }
            out.widths.0[Column::Name as usize] = None;
            return out;
        }
        out.widths.0[column as usize] = Some(contents.min(most).max(at_least(column)));
        out
    }

    /// Makes all columns as wide as their contents. The name gets what is left when that is less, and if even that is too little,
    /// the others give up room, too.
    pub fn fit_all(&self, now: &[Shown], contents: &[f32], width: f32) -> Columns {
        let mut out = *self;
        let wanted = |i: usize| contents[i].max(at_least(now[i].0));
        let others: f32 = (1..now.len()).map(wanted).sum();
        let least: f32 = now[1..].iter().map(|c| at_least(c.0)).sum();
        // As much as the usual columns need to all be shown.
        let most = (room(width) - automatic(Column::Name)).max(least);
        let part = ((others - most) / (others - least).max(0.01)).clamp(0.0, 1.0);
        let mut taken = 0.0;
        for (i, c) in now.iter().enumerate().skip(1) {
            let w = wanted(i) - (wanted(i) - at_least(c.0)) * part;
            out.widths.0[c.0 as usize] = Some(w);
            taken += w;
        }
        let name = wanted(0);
        out.widths.0[Column::Name as usize] = (name <= room(width) - taken).then_some(name);
        out
    }

    /// Shows a column, or no longer. The first time, it begins with those that are shown `now`.
    pub fn toggle(&self, now: &[Shown], column: Column) -> Columns {
        let mut out = *self;
        let set = self.set.unwrap_or(Set::of(now.iter().map(|c| c.0)));
        if column != Column::Name {
            out.set = Some(Set(set.0 ^ (1 << column as u16)));
            out.widths.0[column as usize] = None;
        }
        out
    }

    /// Whether a column was chosen, even when it has no room now.
    pub fn chosen(&self, now: &[Shown], column: Column) -> bool {
        match self.set {
            Some(set) => set.has(column),
            None => now.iter().any(|c| c.0 == column),
        }
    }

    /// For the settings file: the names of the columns with the widths that were chosen.
    pub(crate) fn write(&self, name: impl Fn(Column) -> &'static str) -> String {
        let mut parts = Vec::new();
        if self.set.is_none() {
            parts.push(USUAL.to_owned());
        }
        for column in CHOOSABLE {
            let width = self.widths.0[column as usize];
            let there = self.set.is_some_and(|s| s.has(column));
            match width {
                Some(w) if there || self.set.is_none() => {
                    parts.push(format!("{}:{}", name(column), (w * 10.0).round() / 10.0));
                }
                _ if there => parts.push(name(column).into()),
                _ => {}
            }
        }
        parts.join(",")
    }

    pub(crate) fn read(text: &str, meant: impl Fn(&str) -> Option<Column>) -> Columns {
        let mut out = Columns::default();
        let mut set = vec![Column::Name];
        let mut usual = false;
        for part in text.split(',') {
            let (name, width) = part.split_once(':').unwrap_or((part, ""));
            usual |= name == USUAL;
            if let Some(column) = meant(name) {
                set.push(column);
                let width = width.parse().ok().filter(|w| (20.0..=10_000.0).contains(w));
                out.widths.0[column as usize] = width;
            }
        }
        // Only the name is what is left when nothing of it is understood.
        out.set = (!usual && set.len() > 1).then(|| Set::of(set));
        out
    }
}

/// Stands for the usual columns in the settings file.
const USUAL: &str = "~";

/// Room for the text of a name in the list.
pub fn list_name_width(columns: &[Shown], grid: &Grid) -> f32 {
    let name = columns.first().map_or(0.0, |c| c.2);
    (name - name_besides(grid)).max(20.0)
}

/// Where the last column ends, and with it what is highlighted of a row. `None` without columns.
pub fn columns_end(columns: &[Shown]) -> Option<f32> {
    columns.last().map(|c| c.1 + c.2)
}

/// Where the column of names ends.
pub fn names_end(columns: &[Shown]) -> f32 {
    columns.first().map_or(0.0, |c| c.1 + c.2)
}

/// Where the room for the picture starts in a row, behind the box for selecting.
pub fn picture_left() -> f32 {
    CELL_PAD + grid::tick_room()
}

/// Where a name starts in a row, behind the picture.
pub fn name_left(grid: &Grid) -> f32 {
    picture_left() + grid.list_box() + 9.0
}

/// What a name takes besides its text: the picture and the space around it.
pub fn name_besides(grid: &Grid) -> f32 {
    name_left(grid) + CELL_PAD
}

/// Room at the sides of what is in a column.
pub const CELL_PAD: f32 = 8.0;
/// The space kept free at the right of the other columns.
pub const CELL_BESIDES: f32 = 2.0 * CELL_PAD;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bin_keeps_names_and_dates_in_a_narrow_list() {
        let of = |width: f32| columns(width, &crate::bin::columns());
        let kinds = |width: f32| of(width).iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(kinds(1100.0), crate::bin::COLUMNS);
        assert_eq!(kinds(760.0).len(), 4);
        assert!(!kinds(760.0).contains(&Column::Type) && of(760.0)[0].2 > 250.0);
        let narrow = of(400.0);
        assert_eq!(kinds(400.0), [Column::Name, Column::Where, Column::Deleted]);
        assert!(narrow[0].2 > 150.0 && of(530.0)[0].2 >= 199.0);
        for width in 150..1400 {
            let end = columns_end(&of(width as f32)).unwrap();
            assert!(end <= width as f32 + 0.5, "{width}: {end}");
        }
    }

    #[test]
    fn columns_fill_the_width_and_hide_when_narrow() {
        for (width, count) in [
            (1200.0, 4),
            (960.0, 3),
            (620.0, 3),
            (410.0, 3),
            (400.0, 2),
            (290.0, 2),
            (100.0, 1),
            (0.0, 1),
        ] {
            let c = columns(width, &Columns::default());
            assert_eq!(c.len(), count, "{width}");
            let last = c[c.len() - 1];
            assert!((last.1 + last.2 - width.max(LIST_MARGIN)).abs() < 0.01);
            assert!(
                c.windows(2)
                    .all(|p| (p[0].1 + p[0].2 - p[1].1).abs() < 0.01)
            );
            assert!(list_name_width(&c, &Grid::default()) > 0.0);
        }
    }

    fn end(c: &[Shown]) -> f32 {
        c.last().map_or(0.0, |c| c.1 + c.2)
    }

    #[test]
    fn dragging_a_line_moves_what_is_behind_it() {
        let auto = Columns::default();
        let now = columns(1008.0, &auto);
        let name = now[0].2;

        // Narrower: the others keep their width, and room is left at the end.
        let w = auto.drag(&now, Column::Name, name - 200.0, 1008.0);
        let c = columns(1008.0, &w);
        assert!((c[0].2 - (name - 200.0)).abs() < 0.1 && (c[1].2 - now[1].2).abs() < 0.1);
        assert!((end(&now) - end(&c) - 200.0).abs() < 0.1);
        // A smaller window takes that from the name, a larger one does not stretch it.
        assert!((end(&columns(600.0, &w)) - 600.0).abs() < 0.1);
        assert!((columns(1500.0, &w)[0].2 - c[0].2).abs() < 0.1);

        // Wider: the others give room, but never disappear or go past the edge.
        for extra in [50.0, 5000.0] {
            let w = auto.drag(&now, Column::Name, name + extra, 1008.0);
            let c = columns(1008.0, &w);
            assert_eq!(c.len(), 4);
            assert!((end(&c) - 1008.0).abs() < 0.6);
            assert!(c[0].2 > name && c.iter().all(|c| c.2 >= at_least(c.0) - 0.1));
        }

        // Dragged to nothing, a column stays wide enough to grab again.
        for column in [Column::Name, Column::Date, Column::Type, Column::Size] {
            let c = columns(1008.0, &auto.drag(&now, column, -50.0, 1008.0));
            let own = c.iter().find(|c| c.0 == column).unwrap();
            assert!((own.2 - at_least(column)).abs() < 0.1);
        }
        assert_eq!(auto.drag(&now[..1], Column::Size, 90.0, 1008.0), auto);
    }

    #[test]
    fn fitting_a_column_to_its_contents() {
        let auto = Columns::default();
        let now = columns(1008.0, &auto);
        let fit = |column, contents| {
            let c = columns(1008.0, &auto.fit(&now, column, contents, 1008.0));
            assert!(c.len() == 4 && end(&c) < 1008.6);
            c.into_iter().find(|c| c.0 == column).unwrap().2
        };
        assert_eq!(fit(Column::Name, 150.0), 150.0);
        let spare = now[2].2 - 100.0;
        assert!(spare > 20.0);
        assert!((fit(Column::Name, now[0].2 + 20.0) - now[0].2 - 20.0).abs() < 0.1);
        assert!((fit(Column::Name, 5000.0) - now[0].2 - spare).abs() < 0.1);
        assert_eq!(fit(Column::Type, 260.0), 260.0);
        assert!(fit(Column::Type, 5000.0) > 260.0);
        assert_eq!(fit(Column::Size, 1.0), 50.0);
    }

    #[test]
    fn chosen_columns_stay_for_as_long_as_there_is_room() {
        use Column::*;
        let shown = |c: &[Shown]| c.iter().map(|c| c.0).collect::<Vec<_>>();
        let auto = Columns::default();
        let now = columns(700.0, &auto);
        assert_eq!(shown(&now), [Name, Date, Size]);
        let more = auto.toggle(&now, Artist).toggle(&now, Length);
        assert_eq!(
            shown(&columns(700.0, &more)),
            [Name, Date, Size, Length, Artist]
        );
        // A wider window does not bring others by itself.
        assert_eq!(columns(1900.0, &more).len(), 5);
        for width in [0.0, 100.0, 200.0, 330.0, 345.0, 400.0, 500.0] {
            let c = columns(width, &more);
            assert!((end(&c) - width.max(LIST_MARGIN)).abs() < 0.6, "{width}");
            assert!(c.iter().skip(1).all(|c| c.2 >= at_least(c.0) - 0.1));
        }
        assert_eq!(columns(400.0, &more).len(), 5);
        assert_eq!(shown(&columns(300.0, &more)), [Name, Date, Size, Length]);
        assert!(more.chosen(&columns(300.0, &more), Artist));
        // The name stays whatever happens.
        assert_eq!(auto.toggle(&now, Name), auto);
        let none = auto.toggle(&now, Date).toggle(&now, Size);
        assert_eq!(shown(&columns(1900.0, &none)), [Name]);

        let now = columns(1000.0, &more);
        let c = columns(
            1000.0,
            &more.fit_all(&now, &[200.0, 80.0, 9.0, 70.0, 90.0], 1000.0),
        );
        let widths: Vec<f32> = c.iter().map(|c| c.2).collect();
        assert_eq!(widths, [200.0, 80.0, 50.0, 70.0, 90.0]);
        let c = columns(1000.0, &more.fit_all(&now, &[5000.0; 5], 1000.0));
        assert!(c.len() == 5 && c[0].2 >= 139.0 && (end(&c) - 1000.0).abs() < 0.6);
        let now = columns(1008.0, &auto);
        let c = columns(1008.0, &auto.fit_all(&now, &[5000.0; 4], 1008.0));
        assert_eq!(c.len(), 4);
    }

    #[test]
    fn a_search_has_its_place() {
        for (width, height) in [
            (1200.0, 700.0),
            (900.0, 700.0),
            (400.0, 300.0),
            (90.0, 130.0),
        ] {
            for split in [None, Some(0.5)] {
                let f = Frame {
                    width,
                    height,
                    split,
                    ..Frame::default()
                };
                let before = f.pane(0);
                let a = before.with_note();
                assert_eq!(a.header.y, a.note.y + a.note.h);
                assert_eq!(a.items.y + a.items.h, before.items.y + before.items.h);
                for wanted in [0.0, 90.0, 900.0] {
                    let (text, button) = a.note_parts(wanted);
                    assert!(text.w >= 0.0 && button.w >= 0.0);
                    assert!(text.x + text.w <= button.x + 0.01);
                    assert!(button.x + button.w <= a.note.x + a.note.w.max(24.0));
                }
                for searching in [false, true] {
                    let f = Frame { searching, ..f };
                    let s = f.search();
                    assert!(f.path().x + f.path().w <= s.field.x.max(f.path().x));
                    assert_eq!(s.field.x + s.field.w, width - BAR_PAD);
                    assert!(s.text.x + s.text.w <= s.cross.x || f.search_is_button());
                }
            }
        }
    }

    #[test]
    fn a_narrow_window_shows_the_active_pane_only() {
        let of = |width, active| Frame {
            width,
            height: 700.0,
            split: Some(0.3),
            active,
            ..Frame::default()
        };
        for p in [0, 1] {
            let f = of(600.0, p);
            assert_eq!(f.pane(p).header.w, 600.0);
            assert_eq!((f.pane(1 - p).header.w, f.pane(1 - p).items.w), (0.0, 0.0));
            assert_eq!(f.divider(), None);
            assert!(of(640.0, p).pane(1 - p).header.w >= NARROWEST_PANE);
        }
    }

    #[test]
    fn the_sidebar_leaves_room_for_the_files() {
        let of = |width, side| Frame {
            width,
            side,
            height: 700.0,
            ..Frame::default()
        };
        for (width, wanted, gets) in [
            (1000.0, Some(300.0), 300.0),
            (1000.0, Some(20.0), 150.0),
            (1000.0, Some(900.0), 400.0),
            (1920.0, Some(900.0), 480.0),
            (700.0, Some(480.0), 280.0),
            (600.0, Some(300.0), 0.0),
            (1000.0, None, sidebar_width()),
        ] {
            assert_eq!(of(width, wanted).sidebar().w, gets, "{width} {wanted:?}");
        }
        assert_eq!(of(600.0, None).side_edge(), None);
        let edge = of(1000.0, Some(300.0)).side_edge().unwrap();
        assert!(edge.contains(299.0, 300.0) && !edge.contains(290.0, 300.0));
    }

    #[test]
    fn the_slider_has_a_place_for_every_size() {
        let f = Frame {
            width: 900.0,
            height: 700.0,
            ..Frame::default()
        };
        for part in [0.0, 0.3, 1.0] {
            let back = f.part_at(f.knob(part).unwrap()).unwrap();
            assert!((back - part).abs() < 1e-3);
        }
        assert_eq!((f.part_at(0.0), f.part_at(5000.0)), (Some(0.0), Some(1.0)));
        let number = f.size_box().unwrap();
        assert!(number.x + number.w <= f.width && number.y + number.h <= f.height);
        assert!(f.views()[1].x + f.views()[1].w <= f.slider().unwrap().x);
        assert_eq!(Frame { width: 400.0, ..f }.slider(), None);
    }

    #[test]
    fn no_part_has_a_negative_size() {
        for (width, height) in [(0.0, 0.0), (150.0, 60.0), (619.0, 400.0), (1920.0, 1080.0)] {
            for split in [None, Some(0.0), Some(0.3), Some(1.0)] {
                let f = Frame {
                    width,
                    height,
                    split,
                    ..Frame::default()
                };
                let (a, b) = (f.pane(0), f.pane(1));
                for r in [
                    f.sidebar(),
                    a.title,
                    a.header,
                    a.items,
                    b.title,
                    b.header,
                    b.items,
                    f.path(),
                ] {
                    assert!(r.w >= 0.0 && r.h >= 0.0);
                }
                assert_eq!(a.items.x, f.sidebar().w);
            }
        }
    }

    #[test]
    fn two_panes_share_the_room() {
        let mut f = Frame {
            width: 1200.0,
            height: 700.0,
            split: Some(0.5),
            ..Frame::default()
        };
        for x in [-100.0, 420.0, 700.0, 5000.0] {
            f.split = Some(f.split_at(x));
            let (a, line, b) = (f.pane(0), f.divider().unwrap(), f.pane(1));
            assert!(a.header.w >= NARROWEST_PANE && b.header.w >= NARROWEST_PANE);
            assert_eq!(a.header.x + a.header.w, line.x + GRAB);
            assert_eq!(line.x + line.w - GRAB, b.header.x);
            assert!((b.header.x + b.header.w - 1200.0).abs() < 0.01);
            assert!((f.split_at(line.x) - f.split.unwrap()).abs() < 0.01);
        }
        f.split = Some(f.split_at(700.0));
        assert_eq!(f.divider().unwrap().x, 700.0);
        f.split = None;
        assert_eq!((f.divider(), f.pane(0).title.h), (None, 0.0));
    }

    #[test]
    fn the_preview_takes_its_room_from_the_items() {
        let of = |width, split, preview| Frame {
            width,
            height: 700.0,
            split,
            preview,
            active: split.is_some() as usize,
            ..Frame::default()
        };
        for split in [None, Some(0.5)] {
            for width in [400.0, 860.0, 900.0, 1010.0, 1536.0] {
                for wanted in [0.0, PREVIEW, 5000.0] {
                    let f = of(width, split, Some(wanted));
                    let last = f.pane(split.is_some() as usize);
                    let end = last.header.x + last.header.w;
                    let Some(r) = f.preview() else {
                        assert!(!f.previews() && end == width);
                        continue;
                    };
                    let edge = f.preview_edge().unwrap();
                    assert!(f.previews());
                    assert_eq!((end, edge.x + GRAB, r.x + r.w), (r.x, r.x, width));
                    assert!(r.w >= NARROWEST_PREVIEW && f.pane(0).header.w >= NARROWEST_PANE);
                    assert_eq!(f.preview_at(edge.x), r.w);
                }
            }
        }
        assert_eq!(
            of(1536.0, None, Some(PREVIEW)).preview().unwrap().w,
            PREVIEW
        );
        assert_eq!(
            of(1100.0, None, Some(PREVIEW)).preview().unwrap().w,
            PREVIEW_LESS
        );
        assert_eq!(of(1536.0, None, None).preview(), None);
        assert_eq!(of(1536.0, None, Some(PREVIEW)).sidebar().w, sidebar_width());
    }
}
