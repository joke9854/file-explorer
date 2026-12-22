//! Where each item sits in the grid. All sizes are in 1/96 inch units, so
//! they do not depend on the screen's scaling.

use std::ops::Range;

pub const TILE_WIDTH: f32 = 124.0;
pub const TEXT_WIDTH: f32 = TILE_WIDTH - 14.0;
pub const ICON: f32 = 56.0;
pub const ICON_TOP: f32 = 10.0;
pub const TEXT_TOP: f32 = ICON_TOP + ICON + 6.0;
pub const LINE_HEIGHT: f32 = 16.0;
pub const MAX_LINES: usize = 3;
pub const TILE_HEIGHT: f32 = TEXT_TOP + LINE_HEIGHT * MAX_LINES as f32 + 8.0;
pub const MARGIN: f32 = 10.0;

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

#[derive(Clone, Copy, Debug, Default)]
pub struct Grid {
    pub count: usize,
    pub width: f32,
    pub height: f32,
    /// Extra room below the last row, for a selected name that needs more lines.
    pub extra: f32,
}

impl Grid {
    pub fn columns(&self) -> usize {
        (((self.width - 2.0 * MARGIN) / TILE_WIDTH) as usize).max(1)
    }

    pub fn rows(&self) -> usize {
        self.count.div_ceil(self.columns())
    }

    // Positions use f64: with hundreds of thousands of files, f32 would make scrolling jitter.
    pub fn max_scroll(&self) -> f64 {
        let content = self.rows() as f64 * TILE_HEIGHT as f64 + (2.0 * MARGIN + self.extra) as f64;
        (content - self.height as f64).max(0.0)
    }

    pub fn row_top(&self, i: usize) -> f64 {
        (i / self.columns()) as f64 * TILE_HEIGHT as f64 + MARGIN as f64
    }

    /// The tile on screen, relative to the top left of the grid area.
    pub fn tile(&self, i: usize, scroll: f64) -> Rect {
        let columns = self.columns();
        let cell = (self.width - 2.0 * MARGIN).max(TILE_WIDTH) / columns as f32;
        Rect {
            x: MARGIN + (i % columns) as f32 * cell + (cell - TILE_WIDTH) / 2.0,
            y: (self.row_top(i) - scroll) as f32,
            w: TILE_WIDTH,
            h: TILE_HEIGHT,
        }
    }

    pub fn visible(&self, scroll: f64) -> Range<usize> {
        let row = |y: f64| (y / TILE_HEIGHT as f64).max(0.0);
        let first = row(scroll - MARGIN as f64).floor() as usize;
        let last = row(scroll - MARGIN as f64 + self.height as f64).ceil() as usize;
        let at = |r: usize| (r * self.columns()).min(self.count);
        at(first)..at(last)
    }

    pub fn hit(&self, x: f32, y: f32, scroll: f64) -> Option<usize> {
        self.visible(scroll)
            .find(|&i| self.tile(i, scroll).contains(x, y))
    }

    pub fn page_rows(&self) -> usize {
        ((self.height / TILE_HEIGHT) as usize).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_items_near_the_screen_are_visible() {
        let g = Grid {
            count: 50_000,
            width: 900.0,
            height: 600.0,
            extra: 0.0,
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
            extra: 0.0,
        };
        for i in g.visible(1234.0) {
            let r = g.tile(i, 1234.0);
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            assert_eq!(g.hit(x, y, 1234.0), Some(i));
        }
        assert_eq!(g.hit(1.0, 1.0, 0.0), None);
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
                extra: 0.0,
            };
            assert!(g.columns() * g.rows() >= count);
            let _ = (g.visible(0.0), g.hit(5.0, 5.0, 0.0), g.max_scroll());
        }
    }
}
