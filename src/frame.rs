//! How the window is divided. All sizes are in 1/96 inch units.

use crate::grid::{ICON_LEFT, LIST_MARGIN, Rect, SMALL_ICON, SMALLEST_TILE_HEIGHT};
use crate::listing::Column;
use crate::tabs::TITLE;

pub const TOOLBAR: f32 = 44.0;
/// Where the toolbar ends.
pub const TOP: f32 = TITLE + TOOLBAR;
pub const HEADER: f32 = 28.0;
pub const SCROLLBAR: f32 = 14.0;
const SIDEBAR: f32 = 200.0;
/// Below this width the items need the room more than the sidebar does.
const SIDEBAR_FROM: f32 = 620.0;
/// How much wider it must be for two panes.
const SECOND_PANE: f32 = 220.0;
const PANE_TITLE: f32 = 28.0;
const DIVIDER: f32 = 7.0;
const NARROWEST_PANE: f32 = 150.0;
const BUTTON: f32 = 32.0;
const PATH_LEFT: f32 = 124.0;
/// The question below the items of the Home page: a line of text and two answers.
const FOOTER: f32 = 92.0;
const FOOTER_LEFT: f32 = 20.0;
const FOOTER_TOP: f32 = 8.0;
const FOOTER_TEXT: f32 = 24.0;
const ANSWER: f32 = 26.0;
const ANSWER_WIDTH: f32 = 280.0;
/// The circle before an answer.
pub const CIRCLE: f32 = 14.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
    /// The part of the room that the left one of two panes gets; `None` with a single pane.
    pub split: Option<f32>,
}

/// Where the parts of one pane are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// The name of the folder; without height when there is a single pane.
    pub title: Rect,
    /// The titles of the columns.
    pub header: Rect,
    /// The items, without the scrollbar at their right.
    pub items: Rect,
    /// Below the items; without height nearly everywhere.
    pub footer: Rect,
}

impl Area {
    /// For items that cannot be sorted: gives them the room of the column titles.
    pub fn without_header(mut self) -> Area {
        self.items.y -= self.header.h;
        self.items.h += self.header.h;
        self.header.h = 0.0;
        self
    }

    /// Makes room for the question, unless the items need it more.
    pub fn with_footer(mut self) -> Area {
        if self.items.h >= FOOTER + SMALLEST_TILE_HEIGHT {
            self.items.h -= FOOTER;
            let y = self.items.y + self.items.h;
            self.footer = rect(self.header.x, y, self.header.w, FOOTER);
        }
        self
    }

    /// The text of the question.
    pub fn question(&self) -> Rect {
        let f = self.footer;
        let w = f.w - 2.0 * FOOTER_LEFT;
        rect(f.x + FOOTER_LEFT, f.y + FOOTER_TOP, w, FOOTER_TEXT)
    }

    /// The two answers, or `None` where there is no question.
    pub fn answers(&self) -> Option<[Rect; 2]> {
        let q = self.question();
        let w = q.w.min(ANSWER_WIDTH);
        let answer = |n: f32| rect(q.x, q.y + q.h + n * ANSWER, w, ANSWER);
        (self.footer.h > 0.0).then(|| [answer(0.0), answer(1.0)])
    }

    pub fn scrollbar(&self) -> Rect {
        Rect {
            x: self.items.x + self.items.w,
            w: SCROLLBAR,
            ..self.items
        }
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
    }
}

impl Frame {
    pub fn sidebar(&self) -> Rect {
        let more = if self.split.is_some() {
            SECOND_PANE
        } else {
            0.0
        };
        let w = if self.width >= SIDEBAR_FROM + more {
            SIDEBAR
        } else {
            0.0
        };
        rect(0.0, TOP, w, self.height - TOP)
    }

    /// Everything the panes share.
    fn room(&self) -> Rect {
        let x = self.sidebar().w;
        rect(x, TOP, self.width - x, self.height - TOP)
    }

    /// The width for both panes together, without the line between them.
    fn both(&self) -> f32 {
        (self.room().w - DIVIDER).max(0.0)
    }

    fn left_width(&self, split: f32) -> f32 {
        let least = NARROWEST_PANE.min(self.both() / 2.0);
        (self.both() * split)
            .round()
            .clamp(least, self.both() - least)
    }

    /// The space between two panes, which can be dragged.
    pub fn divider(&self) -> Option<Rect> {
        let room = self.room();
        let x = room.x + self.left_width(self.split?);
        Some(rect(x, room.y, DIVIDER, room.h))
    }

    /// How the room is divided when the left edge of the divider is at `x`.
    pub fn split_at(&self, x: f32) -> f32 {
        let part = (x - self.room().x) / self.both().max(1.0);
        self.left_width(part) / self.both().max(1.0)
    }

    /// The left pane is 0 and the right one 1.
    pub fn pane(&self, p: usize) -> Area {
        let room = self.room();
        let (x, w, title) = match self.split {
            None => (room.x, room.w, 0.0),
            Some(split) => {
                let left = self.left_width(split);
                if p == 0 {
                    (room.x, left, PANE_TITLE)
                } else {
                    (room.x + left + DIVIDER, self.both() - left, PANE_TITLE)
                }
            }
        };
        let y = room.y + title + HEADER;
        Area {
            title: rect(x, room.y, w, title),
            header: rect(x, room.y + title, w, HEADER),
            items: rect(x, y, w - SCROLLBAR, self.height - y),
            footer: Rect::default(),
        }
    }

    /// Back, forward and up.
    pub fn button(&self, n: usize) -> Rect {
        rect(8.0 + n as f32 * 36.0, TITLE + 7.0, BUTTON, 30.0)
    }

    /// Switches between grid and list.
    pub fn switch(&self) -> Rect {
        rect(self.width - BUTTON - 8.0, TITLE + 7.0, BUTTON, 30.0)
    }

    /// Shows one or two panes.
    pub fn dual(&self) -> Rect {
        let next = self.switch();
        Rect {
            x: next.x - BUTTON - 4.0,
            ..next
        }
    }

    /// The path bar, with room for the number of items beside it.
    pub fn path(&self, count_width: f32) -> Rect {
        let right = self.dual().x - 12.0 - count_width;
        rect(PATH_LEFT, TITLE + 7.0, right - 12.0 - PATH_LEFT, 30.0)
    }
}

/// Widths someone chose for the columns of the list. The others are automatic.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Widths(pub(crate) [Option<f32>; 4]);

/// A column that is shown, with its place from the left edge of the items.
pub type Shown = (Column, f32, f32);

fn at_least(column: Column) -> f32 {
    match column {
        Column::Name => 120.0,
        Column::Date | Column::Type => 60.0,
        Column::Size => 50.0,
    }
}

/// The columns that fit. In the grid they are only titles to sort by, so they stand close
/// together.
pub fn columns(list: bool, width: f32, chosen: &Widths) -> Vec<Shown> {
    if !list {
        let mut x = LIST_MARGIN;
        return [
            (Column::Name, 80.0),
            (Column::Date, 130.0),
            (Column::Type, 80.0),
            (Column::Size, 80.0),
        ]
        .into_iter()
        .map(|(column, w)| {
            x += w;
            (column, x - w, w)
        })
        .collect();
    }
    let width = room(width);
    // Someone who made another column wider accepts a shorter name.
    let name_at_least = if *chosen == Widths::default() {
        200.0
    } else {
        at_least(Column::Name)
    };
    let of = |column: Column, automatic: f32| chosen.0[column as usize].unwrap_or(automatic);
    let date = of(Column::Date, 134.0);
    let size = of(Column::Size, 76.0);
    // The longest texts are here, so this one grows with the window.
    let kind = of(Column::Type, (width * 0.22).clamp(110.0, 200.0));
    // Half a unit of tolerance, because sums of fractions are not exact.
    let left = width - name_at_least + 0.5;
    let shown = [
        (Column::Date, date, left >= size + date),
        (Column::Type, kind, left >= size + date + kind),
        (Column::Size, size, left >= size),
    ];
    let others = shown.iter().filter(|s| s.2);
    let rest = width - others.clone().map(|s| s.1).sum::<f32>();
    let name = of(Column::Name, rest).min(rest);
    let mut x = LIST_MARGIN + name;
    let mut out = vec![(Column::Name, LIST_MARGIN, name)];
    for (column, w, _) in others {
        out.push((*column, x, *w));
        x += w;
    }
    out
}

fn room(width: f32) -> f32 {
    (width - 2.0 * LIST_MARGIN).max(0.0)
}

impl Widths {
    /// The widths after dragging the line at the right of a column until it is `wanted` wide.
    /// The columns behind it move along, and give up room when they reach the edge.
    /// `now` is what was shown when the dragging began.
    pub fn drag(&self, now: &[Shown], column: Column, wanted: f32, width: f32) -> Widths {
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
            out.0[c.0 as usize] = Some(c.2);
        }
        out.0[column as usize] = Some(w);
        for c in behind {
            out.0[c.0 as usize] = Some(c.2 - (c.2 - at_least(c.0).min(c.2)) * part);
        }
        // While everything fills the window, the name keeps following the window's size.
        if before + w + needed - missing >= room(width) - 1.0 {
            out.0[Column::Name as usize] = None;
        }
        out
    }

    /// Makes a column as wide as its contents, as far as there is room. For a long name the
    /// type, which has room to spare, becomes narrower; date and size stay readable.
    pub fn fit(&self, now: &[Shown], column: Column, contents: f32, width: f32) -> Widths {
        const SHORT_TYPE: f32 = 100.0;
        let mut out = *self;
        let others = now.iter().filter(|c| c.0 != column && c.0 != Column::Name);
        let mut most = room(width) - others.map(|c| c.2).sum::<f32>();
        if column != Column::Name {
            most -= at_least(Column::Name);
        } else if contents > most {
            if let Some(kind) = now.iter().find(|c| c.0 == Column::Type) {
                let given = (contents - most).min(kind.2 - SHORT_TYPE).max(0.0);
                out.0[Column::Type as usize] = Some(kind.2 - given);
            }
            out.0[Column::Name as usize] = None;
            return out;
        }
        out.0[column as usize] = Some(contents.min(most).max(at_least(column)));
        out
    }
}

/// Room for the text of a name in the list.
pub fn list_name_width(columns: &[Shown]) -> f32 {
    let name = columns.first().map_or(0.0, |c| c.2);
    (name - NAME_BESIDES).max(20.0)
}

/// Where the column of names ends.
pub fn names_end(columns: &[Shown]) -> f32 {
    columns.first().map_or(0.0, |c| c.1 + c.2)
}

/// What a name takes besides its text: the icon and the space around it.
pub const NAME_BESIDES: f32 = ICON_LEFT + SMALL_ICON + 8.0 + 16.0;
/// The space kept free at the right of the other columns.
pub const CELL_BESIDES: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_leaves_room_for_the_items() {
        let of = |height: f32| {
            let frame = Frame {
                width: 900.0,
                height,
                split: Some(0.2),
            };
            frame.pane(0).without_header().with_footer()
        };
        let area = of(700.0);
        assert_eq!(area.items.y, area.title.y + area.title.h);
        assert_eq!(area.items.y + area.items.h, area.footer.y);
        assert_eq!(area.footer.y + area.footer.h, 700.0);
        for a in area.answers().unwrap() {
            assert!(a.x >= area.footer.x && a.x + a.w <= area.footer.x + area.footer.w);
            assert!(a.y > area.question().y && a.y + a.h <= 700.0);
        }
        assert_eq!(of(260.0).answers(), None);
        assert!(of(260.0).items.h > 0.0);
    }

    #[test]
    fn columns_fill_the_width_and_hide_when_narrow() {
        for (width, count) in [
            (1200.0, 4),
            (620.0, 4),
            (500.0, 3),
            (540.0, 4),
            (290.0, 2),
            (100.0, 1),
            (0.0, 1),
        ] {
            let c = columns(true, width, &Widths::default());
            assert_eq!(c.len(), count, "{width}");
            let last = c[c.len() - 1];
            assert!((last.1 + last.2 - (width - LIST_MARGIN).max(LIST_MARGIN)).abs() < 0.01);
            assert!(
                c.windows(2)
                    .all(|p| (p[0].1 + p[0].2 - p[1].1).abs() < 0.01)
            );
            assert!(list_name_width(&c) > 0.0);
        }
        assert_eq!(columns(false, 100.0, &Widths::default()).len(), 4);
    }

    fn end(c: &[Shown]) -> f32 {
        c.last().map_or(0.0, |c| c.1 + c.2)
    }

    #[test]
    fn dragging_a_line_moves_what_is_behind_it() {
        let auto = Widths::default();
        let now = columns(true, 1008.0, &auto);
        let name = now[0].2;

        // Narrower: the others keep their width, and room is left at the end.
        let w = auto.drag(&now, Column::Name, name - 200.0, 1008.0);
        let c = columns(true, 1008.0, &w);
        assert!((c[0].2 - (name - 200.0)).abs() < 0.1 && (c[1].2 - now[1].2).abs() < 0.1);
        assert!((end(&now) - end(&c) - 200.0).abs() < 0.1);
        // A smaller window takes that from the name, a larger one does not stretch it.
        assert!((end(&columns(true, 708.0, &w)) - 704.0).abs() < 0.1);
        assert!((columns(true, 1500.0, &w)[0].2 - c[0].2).abs() < 0.1);

        // Wider: the others give room, but never disappear or go past the edge.
        for extra in [50.0, 5000.0] {
            let w = auto.drag(&now, Column::Name, name + extra, 1008.0);
            let c = columns(true, 1008.0, &w);
            assert_eq!(c.len(), 4);
            assert!((end(&c) - 1004.0).abs() < 0.6);
            assert!(c[0].2 > name && c.iter().all(|c| c.2 >= at_least(c.0) - 0.1));
        }

        // Dragged to nothing, a column stays wide enough to grab again.
        for column in [Column::Name, Column::Date, Column::Type, Column::Size] {
            let c = columns(true, 1008.0, &auto.drag(&now, column, -50.0, 1008.0));
            let own = c.iter().find(|c| c.0 == column).unwrap();
            assert!((own.2 - at_least(column)).abs() < 0.1);
        }
        assert_eq!(auto.drag(&now[..1], Column::Size, 90.0, 1008.0), auto);
    }

    #[test]
    fn fitting_a_column_to_its_contents() {
        let auto = Widths::default();
        let now = columns(true, 808.0, &auto);
        let fit = |column, contents| {
            let c = columns(true, 808.0, &auto.fit(&now, column, contents, 808.0));
            assert!(c.len() == 4 && end(&c) < 804.6);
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
    fn no_part_has_a_negative_size() {
        for (width, height) in [(0.0, 0.0), (150.0, 60.0), (619.0, 400.0), (1920.0, 1080.0)] {
            for split in [None, Some(0.0), Some(0.3), Some(1.0)] {
                let f = Frame {
                    width,
                    height,
                    split,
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
                    f.path(80.0),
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
        };
        for x in [-100.0, 420.0, 700.0, 5000.0] {
            f.split = Some(f.split_at(x));
            let (a, line, b) = (f.pane(0), f.divider().unwrap(), f.pane(1));
            assert!(a.header.w >= NARROWEST_PANE && b.header.w >= NARROWEST_PANE);
            assert_eq!(a.header.x + a.header.w, line.x);
            assert_eq!(line.x + line.w, b.header.x);
            assert!((b.header.x + b.header.w - 1200.0).abs() < 0.01);
            assert!((f.split_at(line.x) - f.split.unwrap()).abs() < 0.01);
        }
        f.split = Some(f.split_at(700.0));
        assert_eq!(f.divider().unwrap().x, 700.0);
        f.split = None;
        assert_eq!((f.divider(), f.pane(0).title.h), (None, 0.0));
    }
}
