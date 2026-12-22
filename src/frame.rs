//! How the window is divided. All sizes are in 1/96 inch units.

use crate::grid::{ICON_LEFT, LIST_MARGIN, Rect};
use crate::listing::Column;

pub const TOOLBAR: f32 = 44.0;
pub const HEADER: f32 = 28.0;
pub const SCROLLBAR: f32 = 14.0;
const SIDEBAR: f32 = 200.0;
/// Below this width the items need the room more than the sidebar does.
const SIDEBAR_FROM: f32 = 620.0;
const BUTTON: f32 = 32.0;
const PATH_LEFT: f32 = 124.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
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
        let w = if self.width >= SIDEBAR_FROM {
            SIDEBAR
        } else {
            0.0
        };
        rect(0.0, TOOLBAR, w, self.height - TOOLBAR)
    }

    /// The titles of the columns.
    pub fn header(&self) -> Rect {
        let x = self.sidebar().w;
        rect(x, TOOLBAR, self.width - x, HEADER)
    }

    /// Where the items go, without the scrollbar at its right.
    pub fn items(&self) -> Rect {
        let x = self.sidebar().w;
        let y = TOOLBAR + HEADER;
        rect(x, y, self.width - x - SCROLLBAR, self.height - y)
    }

    /// Back, forward and up.
    pub fn button(&self, n: usize) -> Rect {
        rect(8.0 + n as f32 * 36.0, 7.0, BUTTON, 30.0)
    }

    /// Switches between grid and list.
    pub fn switch(&self) -> Rect {
        rect(self.width - BUTTON - 8.0, 7.0, BUTTON, 30.0)
    }

    /// The path bar, with room for the number of items beside it.
    pub fn path(&self, count_width: f32) -> Rect {
        let right = self.switch().x - 12.0 - count_width;
        rect(PATH_LEFT, 7.0, right - 12.0 - PATH_LEFT, 30.0)
    }
}

/// The columns that fit, with their place from the left edge of the items. In the grid they
/// are only titles to sort by, so they stand close together.
pub fn columns(list: bool, width: f32) -> Vec<(Column, f32, f32)> {
    const NAME_AT_LEAST: f32 = 200.0;
    let mut out = Vec::with_capacity(4);
    if !list {
        let mut x = LIST_MARGIN;
        for (column, w) in [
            (Column::Name, 80.0),
            (Column::Date, 130.0),
            (Column::Type, 80.0),
            (Column::Size, 80.0),
        ] {
            out.push((column, x, w));
            x += w;
        }
        return out;
    }
    let width = (width - 2.0 * LIST_MARGIN).max(0.0);
    let (date, size) = (134.0, 76.0);
    // The longest texts are here, so this one grows with the window.
    let kind = (width * 0.22).clamp(110.0, 200.0);
    let shown = [
        (Column::Date, date, NAME_AT_LEAST + size + date),
        (Column::Type, kind, NAME_AT_LEAST + size + date + kind),
        (Column::Size, size, NAME_AT_LEAST + size),
    ];
    let others = shown.iter().filter(|s| width >= s.2);
    let name = width - others.clone().map(|s| s.1).sum::<f32>();
    out.push((Column::Name, LIST_MARGIN, name));
    let mut x = LIST_MARGIN + name;
    for (column, w, _) in others {
        out.push((*column, x, *w));
        x += w;
    }
    out
}

/// Room for the text of a name in the list.
pub fn list_name_width(width: f32) -> f32 {
    (columns(true, width)[0].2 - ICON_LEFT - 24.0 - 16.0).max(20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let c = columns(true, width);
            assert_eq!(c.len(), count, "{width}");
            let last = c[c.len() - 1];
            assert!((last.1 + last.2 - (width - LIST_MARGIN).max(LIST_MARGIN)).abs() < 0.01);
            assert!(
                c.windows(2)
                    .all(|p| (p[0].1 + p[0].2 - p[1].1).abs() < 0.01)
            );
            assert!(list_name_width(width) > 0.0);
        }
        assert_eq!(columns(false, 100.0).len(), 4);
    }

    #[test]
    fn no_part_has_a_negative_size() {
        for (width, height) in [(0.0, 0.0), (150.0, 60.0), (619.0, 400.0), (1920.0, 1080.0)] {
            let f = Frame { width, height };
            for r in [f.sidebar(), f.header(), f.items(), f.path(80.0)] {
                assert!(r.w >= 0.0 && r.h >= 0.0);
            }
            assert_eq!(f.items().x, f.sidebar().w);
        }
    }
}
