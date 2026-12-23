//! Where each item sits, in the grid or in the list. All sizes are in 1/96 inch units, so
//! they do not depend on the screen's scaling.

use std::ops::Range;

/// Icons in the grid come in these sizes, which someone chooses for each pane.
pub const ICONS: [f32; 6] = [48.0, 72.0, 96.0, 128.0, 176.0, 256.0];
/// Tiles are never narrower than this, for the names.
const TILE_WIDTH: f32 = 124.0;
/// How much wider and higher a tile is than its icon.
const BESIDE_ICON: f32 = 20.0;
const BELOW_ICON: f32 = 6.0 + LINE_HEIGHT * MAX_LINES as f32 + 8.0;
pub const ICON_TOP: f32 = 12.0;
pub const LINE_HEIGHT: f32 = 16.0;
/// Of names and columns, and of the toolbar.
pub const TEXT_SIZE: f32 = 12.0;
pub const TOOLBAR_TEXT_SIZE: f32 = 13.0;
pub const MAX_LINES: usize = 3;
pub const SMALLEST_TILE_HEIGHT: f32 = ICON_TOP + ICONS[0] + BELOW_ICON;
pub const MARGIN: f32 = 10.0;
/// How wide a hint is in one line, with something to spare. It gets more lines in a narrow window.
const HINT_WIDTH: f32 = 700.0;
const HINT_GAP: f32 = 12.0;
const HINT_LEFT: f32 = 24.0;

/// In the list, one row per item.
pub const ROW_HEIGHT: f32 = 28.0;
pub const LIST_MARGIN: f32 = 4.0;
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

/// The star of an item, which makes it a favourite.
const STAR: f32 = 20.0;

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Grid {
    /// One item per row, over the full width.
    pub list: bool,
    /// Which of the sizes the icons in the grid have. Kept while the list is shown.
    pub level: usize,
    pub count: usize,
    /// Where the second and the third group of items start. Each group starts on a new row.
    pub groups: [usize; 2],
    pub width: f32,
    pub height: f32,
    /// Extra room below the last row, for a selected name that needs more lines.
    pub extra: f32,
    /// Whether tiles have another line below the name, for the folder of a result.
    pub below: bool,
    /// Whether there is a hint below everything else.
    pub hint: bool,
}

impl Grid {
    pub fn row_height(&self) -> f32 {
        if self.list {
            ROW_HEIGHT
        } else {
            let below = if self.below { LINE_HEIGHT } else { 0.0 };
            ICON_TOP + self.icon() + BELOW_ICON + below
        }
    }

    /// The size of icons in the grid.
    pub fn icon(&self) -> f32 {
        ICONS[self.level]
    }

    fn tile_width(&self) -> f32 {
        TILE_WIDTH.max(self.icon() + BESIDE_ICON)
    }

    /// Of names in the grid.
    pub fn text_width(&self) -> f32 {
        self.tile_width() - 14.0
    }

    /// Where the name starts in a tile.
    pub fn text_top(&self) -> f32 {
        ICON_TOP + self.icon() + 6.0
    }

    pub fn margin(&self) -> f32 {
        if self.list { LIST_MARGIN } else { MARGIN }
    }

    pub fn columns(&self) -> usize {
        if self.list {
            return 1;
        }
        (((self.width - 2.0 * MARGIN) / self.tile_width()) as usize).max(1)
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
        let starts = self.starts();
        let group = starts.iter().rfind(|s| s.0 <= i);
        group.map_or(i, |s| s.1 + i - s.0)
    }

    /// The first item at or after a place, and the last one at or before it.
    fn around(&self, slot: usize) -> (usize, usize) {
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
        let content = self.rows() as f64 * self.row_height() as f64
            + (2.0 * self.margin() + self.extra + self.hint_height()) as f64;
        (content - self.height as f64).max(0.0)
    }

    fn hint_height(&self) -> f32 {
        if !self.hint {
            return 0.0;
        }
        let lines = HINT_WIDTH / (self.width - 2.0 * HINT_LEFT).max(1.0);
        HINT_GAP + lines.ceil().min(5.0) * LINE_HEIGHT
    }

    /// Where the hint is, relative to the top left of the grid area.
    pub fn hint_place(&self, scroll: f64) -> Rect {
        let below = self.rows() as f64 * self.row_height() as f64 + self.margin() as f64;
        Rect {
            x: HINT_LEFT,
            y: (below - scroll) as f32 + self.extra + HINT_GAP,
            w: (self.width - 2.0 * HINT_LEFT).max(0.0),
            h: self.hint_height() - HINT_GAP,
        }
    }

    pub fn row_top(&self, i: usize) -> f64 {
        self.row(i) as f64 * self.row_height() as f64 + self.margin() as f64
    }

    /// The tile on screen, relative to the top left of the grid area.
    pub fn tile(&self, i: usize, scroll: f64) -> Rect {
        if self.list {
            return Rect {
                x: LIST_MARGIN,
                y: (self.row_top(i) - scroll) as f32,
                w: (self.width - 2.0 * LIST_MARGIN).max(0.0),
                h: ROW_HEIGHT,
            };
        }
        let columns = self.columns();
        let w = self.tile_width();
        let cell = (self.width - 2.0 * self.margin()).max(w) / columns as f32;
        Rect {
            x: self.margin() + (self.slot(i) % columns) as f32 * cell + (cell - w) / 2.0,
            y: (self.row_top(i) - scroll) as f32,
            w,
            h: self.row_height(),
        }
    }

    /// Where the star of an item can be clicked: in the corner of its tile, or at the end of its
    /// name in the list, where the column of names ends at `names`.
    pub fn star(&self, tile: Rect, names: f32) -> Rect {
        let (x, y) = if self.list {
            (names - STAR + 1.0, tile.y + (tile.h - STAR) / 2.0)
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
        let row = |y: f64| (y / self.row_height() as f64).max(0.0);
        let first = row(scroll - self.margin() as f64).floor() as usize;
        let last = row(scroll - self.margin() as f64 + self.height as f64).ceil() as usize;
        let at = |r: usize| self.around(r * self.columns()).0;
        at(first)..at(last)
    }

    pub fn hit(&self, x: f32, y: f32, scroll: f64) -> Option<usize> {
        self.visible(scroll)
            .find(|&i| self.tile(i, scroll).contains(x, y))
    }

    /// The items that a frame covers at least a little of. Its place is relative to the top left of
    /// all contents, not of what is on screen, so it can be higher than the window.
    pub fn under(&self, x: Range<f32>, y: Range<f64>) -> impl Iterator<Item = usize> + '_ {
        // Tiles have some air around their contents.
        let air = if self.list { 1.0 } else { 8.0 };
        let height = self.row_height() as f64;
        let row = move |y: f64| ((y - self.margin() as f64) / height).max(0.0) as usize;
        let columns = self.columns();
        let from = self.around(row(y.start).min(self.rows()) * columns).0;
        let to = self.around((row(y.end) + 1).min(self.rows()) * columns).0;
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
        ((self.height / self.row_height()) as usize).max(1)
    }
}

/// The size nearest to this one.
pub fn nearest_level(icon: f32) -> usize {
    let far = |i: &usize| (ICONS[*i] - icon).abs();
    let nearest = (0..ICONS.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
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
                assert!(r.w >= g.icon() + 14.0 && r.w >= g.text_width());
                assert!(g.columns() == 1 || g.tile(1, 0.0).x >= g.tile(0, 0.0).x + r.w);
                let v = g.visible(1000.0);
                assert!(v.contains(&g.hit(g.tile(v.start, 1000.0).x + 1.0, 1.0, 1000.0).unwrap()));
            }
        }
        assert_eq!((nearest_level(0.0), nearest_level(1e9)), (0, 5));
    }

    #[test]
    fn a_frame_covers_items() {
        let mut g = Grid {
            count: 1000,
            width: 660.0,
            height: 400.0,
            ..Grid::default()
        };
        assert_eq!(g.columns(), 5);
        let all = |g: &Grid, x, y| g.under(x, y).collect::<Vec<_>>();
        let (first, last) = (g.tile(0, 0.0), g.tile(6, 0.0));
        let (x, y) = (first.x + 20.0..last.x + 20.0, 20.0..last.y as f64 + 20.0);
        assert_eq!(all(&g, x.clone(), y), [0, 1, 5, 6]);
        assert_eq!(all(&g, 0.0..660.0, 0.0..1e9).len(), 1000);
        assert_eq!(all(&g, 0.0..660.0, -50.0..1.0).len(), 0);
        assert_eq!(
            all(&g, first.x + first.w - 1.0..first.x + first.w, 0.0..90.0).len(),
            0
        );
        g.groups = [7, 7];
        assert_eq!(all(&g, x, 20.0..g.row_top(7) + 20.0), [0, 1, 5, 6, 7, 8]);
        g.list = true;
        assert_eq!(all(&g, 5.0..6.0, 5.0..70.0), [0, 1, 2]);
        g.count = 2;
        g.groups = [0, 0];
        assert_eq!(all(&g, 5.0..6.0, 5.0..1e6), [0, 1]);
    }

    #[test]
    fn the_others_start_on_a_new_row() {
        // Rows of 5 and 2, and then 4.
        let g = Grid {
            count: 11,
            groups: [7, 7],
            width: 660.0,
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
            ..g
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
            ..g
        };
        assert_eq!((no_first.row(2), no_first.row(3)), (0, 1));
        // Only first ones, or none at all.
        assert_eq!(Grid { count: 7, ..g }.rows(), 2);
        assert_eq!(
            Grid {
                count: 0,
                groups: [0, 0],
                ..g
            }
            .rows(),
            0
        );
        assert_eq!(Grid { list: true, ..g }.rows(), 11);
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
            assert!(g.tile(v.start, scroll).y <= MARGIN);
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
}
