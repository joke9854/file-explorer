//! How things move in Glint, as a choice beside our own way: how long, along which curves, and where everything is meanwhile. Times
//! are in seconds.
//!
//! Adapted from Glint 1.1.0 (`glint-kit/src/theme/motion.rs`, `stage.rs`, `kit/presence.rs` and
//! `glint-views/src/components/file_list/settle.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
//! `licences/glint.txt`.

use std::collections::HashMap;
use std::hash::Hash;

use crate::choices::Tempo;
use crate::grid::Rect;
use crate::moves::{Pose, bezier};

/// What is selected, and submenus.
pub const FAST: f64 = 0.11;
/// Menus, another place, the preview, rows that glide.
pub const BASE: f64 = 0.17;
/// Questions, and when there is no larger or smaller size.
pub const SLOW: f64 = 0.24;
/// What goes away.
pub const LEAVE: f64 = 0.09;
/// Into a folder and out of it.
const DIVE: f64 = 0.19;
/// Between list and grid.
pub const MORPH: f64 = 0.34;
/// So far the first picture of everything is on its way already.
pub const HEAD_START: f64 = 0.016;

/// How much larger the picture of a tile is below the mouse, and while the button is down.
pub const LIFT: f32 = 1.04;
pub const PRESS: f32 = 0.97;
/// How large menus and questions are at first, and how solid everything is that comes.
const POP: f32 = 0.97;
const DIM: f32 = 0.35;
/// How much larger everything gets on the way into a folder, and where nothing leads anywhere.
const STEP: f32 = 1.06;
const NUDGE: f32 = 1.035;
/// So far beside its place the preview is at first, and so far below it a card.
pub const ASIDE: f32 = 10.0;
pub const BELOW: f32 = 4.0;

/// A turn of the wheel ends after such a pause.
pub const SPIN: f64 = 0.4;
/// At most so many files come or go for the others to glide to their places, and so many rows far.
pub const MOST: usize = 8;
/// More that are selected at once do not fade in.
pub const MOST_EASED: usize = 200;

impl Tempo {
    /// How many times as long everything takes.
    pub fn times(self) -> f64 {
        match self {
            Tempo::Quick => 0.5,
            Tempo::Usual => 1.0,
            Tempo::Slow => 1.9,
            Tempo::Springy => 1.7,
        }
    }

    /// How far something is that comes.
    pub fn enter(self, part: f64) -> f32 {
        match self {
            Tempo::Springy => bezier((0.3, 1.7), (0.45, 1.0), part),
            _ => bezier((0.16, 1.0), (0.3, 1.0), part),
        }
    }

    /// How far something is that goes from one place to another.
    pub fn glide(self, part: f64) -> f32 {
        match self {
            Tempo::Springy => bezier((0.3, 1.45), (0.4, 1.0), part),
            _ => bezier((0.2, 0.0), (0.0, 1.0), part),
        }
    }
}

/// How solid something still is that goes away.
pub fn going(part: f64) -> f32 {
    let left = 1.0 - part.clamp(0.0, 1.0);
    (left * left) as f32
}

/// Something that appears: how large and how solid it is, and which part of its way is left.
pub fn arrives(tempo: Tempo, part: f64) -> (f32, f32, f32) {
    let there = tempo.enter(part);
    let solid = (DIM + (1.0 - DIM) * there).min(1.0);
    (POP + (1.0 - POP) * there, solid, 1.0 - there)
}

/// The same for what went away: how large and how solid.
pub fn departs(part: f64) -> (f32, f32) {
    let left = going(part);
    (POP + (1.0 - POP) * left, left)
}

/// One view gives way to another, as if a camera went from the one to the other. A point stays where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// How many times larger the old view is at the end.
    scale: f32,
    around: (f32, f32),
    pub lasts: f64,
    /// By which part of the time the old view is gone, and the new one wholly there.
    gone_by: f64,
    here_by: f64,
    /// How solid the new one is at first.
    dim: f32,
    /// There and back, and nothing goes away.
    bump: bool,
}

impl Camera {
    fn across(scale: f32, around: (f32, f32), lasts: f64) -> Self {
        Camera {
            scale,
            around,
            lasts,
            gone_by: 0.5,
            here_by: 0.5,
            dim: 0.0,
            bump: false,
        }
    }

    /// Into a folder, or out of it.
    pub fn step(into: bool, around: (f32, f32)) -> Self {
        Self::across(if into { STEP } else { 1.0 / STEP }, around, DIVE)
    }

    /// To another place.
    pub fn swap(middle: (f32, f32)) -> Self {
        Self::across(NUDGE, middle, BASE)
    }

    /// To another tab with the same folder in the same view. Only what differs is seen to change.
    pub fn twin(middle: (f32, f32)) -> Self {
        Camera {
            here_by: 0.01,
            dim: 1.0,
            ..Self::across(1.0, middle, BASE)
        }
    }

    /// The same files so many times larger.
    pub fn size(ratio: f32, around: (f32, f32)) -> Self {
        Camera {
            here_by: 0.6,
            dim: 0.2,
            ..Self::across(ratio.clamp(0.25, 4.0), around, BASE * 1.25)
        }
    }

    /// There is no larger or no smaller size.
    pub fn bump(larger: bool, around: (f32, f32)) -> Self {
        Camera {
            scale: if larger { NUDGE } else { 1.0 / NUDGE },
            dim: 1.0,
            bump: true,
            ..Self::across(1.0, around, SLOW)
        }
    }

    fn pose(&self, scale: f32, solid: f32) -> Pose {
        Pose {
            scale,
            around: self.around,
            beside: (0.0, 0.0),
            solid,
        }
    }

    /// How large the old view is after a part of the time. Equal times make it larger by equal ratios.
    fn grown(&self, tempo: Tempo, part: f64) -> f32 {
        self.scale.powf(tempo.glide(part))
    }

    /// Where the new view is.
    pub fn comes(&self, tempo: Tempo, part: f64) -> Pose {
        let part = part.clamp(0.0, 1.0);
        if self.bump {
            let give = (part * std::f64::consts::PI).sin().max(0.0) as f32;
            return self.pose(1.0 + (self.scale - 1.0) * give, 1.0);
        }
        let solid = self.dim + (1.0 - self.dim) * (1.0 - going(part / self.here_by));
        self.pose(self.grown(tempo, part) / self.scale, solid)
    }

    /// Where the old view is, until it is gone.
    pub fn leaves(&self, tempo: Tempo, part: f64) -> Option<Pose> {
        let solid = going(part / self.gone_by);
        (!self.bump && solid > 0.004).then(|| self.pose(self.grown(tempo, part), solid))
    }
}

/// How solid the old view still is over the files that fly from it to their new places.
pub fn uncovers(part: f64) -> Option<f32> {
    Some(going(part / 0.25)).filter(|solid| *solid > 0.004)
}

/// How something is drawn that flies from where a picture of it was to where that is now: `part` of the way is done. Nothing comes
/// from further off than `reach`.
pub fn flown(from: Rect, to: Rect, part: f32, reach: f32) -> Pose {
    let left = 1.0 - part.clamp(0.0, 1.0);
    let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let (a, b) = (middle(from), middle(to));
    let off = |from: f32, to: f32| (from - to).clamp(-reach, reach) * left;
    Pose {
        scale: (from.h / to.h.max(1.0)).clamp(0.05, 20.0).powf(left),
        around: b,
        beside: (off(a.0, b.0), off(a.1, b.1)),
        solid: 1.0,
    }
}

/// A row on its way to its place, or one that is new there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Was {
    /// So far below its place, and where it was at rest.
    Off(f32, f32),
    New,
}

/// A row that went. It goes where the one above it goes, and the one that was below it comes up over it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gone {
    /// Where it was at rest, and where it was drawn.
    was: f32,
    top: f32,
    /// How far the one above it goes.
    above: f32,
    /// Where the one below it ends, and how far above that it was.
    under: Option<(f32, f32)>,
}

/// Rows that glide to their places, because a few files came or went.
#[derive(Clone, Debug, PartialEq)]
pub struct Settle {
    /// The first of the rows, where each of them ends, and how high they are.
    first: usize,
    rows: Vec<(f32, Was)>,
    height: f32,
    gone: Vec<Gone>,
}

/// How a row is drawn while others glide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    /// So far below its place.
    Off(f32),
    /// In its place, but only what the others have uncovered of it: from here to there.
    Between(f32, f32),
}

impl Settle {
    /// `before` and `now` are the rows on screen and some beside it with their places, `now` beginning with the row `first`. Of
    /// those before it is also told how far beside its place each was drawn. Nothing if too much is different, or nothing at all.
    pub fn between<K: Eq + Hash>(
        before: &[(K, f32, f32)],
        now: &[(K, f32)],
        first: usize,
        height: f32,
        room: f32,
    ) -> Option<Settle> {
        let inside = |y: f32| y + height > 0.0 && y < room;
        let far = MOST as f32 * height + 0.5;
        let old: HashMap<&K, (f32, f32)> = before
            .iter()
            .map(|(name, y, off)| (name, (y + off, *y)))
            .collect();
        let rows: Vec<(f32, Was)> = now
            .iter()
            .map(|(name, y)| {
                let was = old.get(name).map(|(drawn, rest)| (drawn - y, *rest));
                let was = was.filter(|w| w.0.abs() <= far);
                (*y, was.map_or(Was::New, |w| Was::Off(w.0, w.1)))
            })
            .collect();
        let new = rows.iter().filter(|r| r.1 == Was::New).count();
        if new > MOST || new == rows.len() {
            return None;
        }
        let there: HashMap<&K, f32> = now.iter().map(|(name, y)| (name, *y)).collect();
        let drawn = |i: usize| before[i].1 + before[i].2;
        let goes = |i: usize| there.get(&before[i].0).map(|y| (*y, drawn(i)));
        let gone: Vec<Gone> = (0..before.len())
            .filter(|&i| goes(i).is_none() && inside(drawn(i)))
            .map(|i| {
                let above = (0..i)
                    .rev()
                    .find_map(goes)
                    .map_or(0.0, |(to, was)| to - was);
                let under = (i + 1..before.len()).find_map(goes);
                Gone {
                    was: before[i].1,
                    top: drawn(i),
                    above,
                    under: under.map(|(to, was)| (to, was - to)),
                }
            })
            .collect();
        let moves = rows.iter().any(|r| match r.1 {
            Was::Off(off, _) => off.abs() > 0.25,
            Was::New => true,
        });
        ((moves || !gone.is_empty()) && gone.len() <= MOST).then_some(Settle {
            first,
            rows,
            height,
            gone,
        })
    }

    /// Where a row is while `left` of the way is left.
    pub fn row(&self, i: usize, left: f32) -> Option<Row> {
        let at = i.checked_sub(self.first)?;
        let (y, was) = *self.rows.get(at)?;
        if let Was::Off(off, _) = was {
            return Some(Row::Off(off * left));
        }
        let edge = |(y, was): &(f32, Was)| match was {
            Was::Off(off, _) => Some(y + off * left),
            Was::New => None,
        };
        let above = self.rows[..at].iter().rev().find_map(edge);
        let below = self.rows[at + 1..].iter().find_map(edge);
        let end = y + self.height;
        let top = above.map_or(y, |a| (a + self.height).clamp(y, end));
        Some(Row::Between(top, below.map_or(end, |b| b.clamp(top, end))))
    }

    /// How far each row is beside its place while `left` of the way is left, for the ones that come after this.
    pub fn beside(&self, i: usize, left: f32) -> f32 {
        match self.row(i, left) {
            Some(Row::Off(off)) => off,
            _ => 0.0,
        }
    }

    /// Where a row was before, at rest: there it is in a picture from then.
    pub fn was(&self, i: usize) -> Option<f32> {
        match self.rows.get(i.checked_sub(self.first)?)?.1 {
            Was::Off(_, rest) => Some(rest),
            Was::New => None,
        }
    }

    /// The rows on screen and beside it.
    pub fn rows(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.rows.len()
    }

    /// The rows that went: where each was, where it is, and how much of it can still be seen from its top.
    pub fn gone(&self, left: f32) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
        self.gone.iter().map(move |gone| {
            let top = gone.top + gone.above * (1.0 - left);
            let seen = match gone.under {
                Some((to, off)) => (to + off * left - top).clamp(0.0, self.height),
                None => self.height * left.clamp(0.0, 1.0),
            };
            (gone.was, top, seen)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Tempo; 4] = [Tempo::Quick, Tempo::Usual, Tempo::Slow, Tempo::Springy];

    #[test]
    fn the_curves_end_where_they_should() {
        for tempo in ALL {
            for curve in [Tempo::enter, Tempo::glide] {
                assert!(curve(tempo, 0.0).abs() < 1e-3 && (curve(tempo, 1.0) - 1.0).abs() < 1e-3);
                let furthest = (0..=40).map(|n| curve(tempo, n as f64 / 40.0));
                let furthest = furthest.fold(0.0, f32::max);
                match tempo {
                    Tempo::Springy => assert!((1.02..1.25).contains(&furthest), "{furthest}"),
                    _ => assert!(furthest <= 1.001, "{furthest}"),
                }
            }
        }
        // As a browser has them.
        assert!((Tempo::Usual.enter(0.5) - 0.9718).abs() < 0.005);
        assert!((Tempo::Usual.glide(0.5) - 0.8778).abs() < 0.005);
    }

    #[test]
    fn the_old_view_begins_and_the_new_one_ends_in_its_place() {
        let at = (300.0, 200.0);
        for camera in [
            Camera::step(true, at),
            Camera::step(false, at),
            Camera::swap(at),
            Camera::twin(at),
            Camera::size(1.5, at),
        ] {
            for tempo in ALL {
                let old = camera.leaves(tempo, 0.0).unwrap();
                assert!((old.scale - 1.0).abs() < 1e-3 && old.solid == 1.0);
                let new = camera.comes(tempo, 1.0);
                assert!((new.scale - 1.0).abs() < 1e-3 && (new.solid - 1.0).abs() < 1e-3);
                assert!(camera.leaves(tempo, 0.51).is_none());
            }
        }
        // Two texts are never both there to be read.
        let camera = Camera::swap(at);
        for n in 0..=10 {
            let part = n as f64 / 20.0;
            let old = camera.leaves(Tempo::Usual, part).map_or(0.0, |p| p.solid);
            let new = camera.comes(Tempo::Usual, part).solid;
            assert!((old + new - 1.0).abs() < 0.01);
        }
        // Nothing goes away where there is nowhere to go.
        let bump = Camera::bump(true, at);
        assert!(bump.leaves(Tempo::Usual, 0.0).is_none());
        let sizes = [0.0, 0.5, 1.0].map(|part| bump.comes(Tempo::Usual, part).scale);
        assert!(sizes[0] == 1.0 && sizes[1] > 1.03 && (sizes[2] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_picture_flies_from_its_row_to_its_tile() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        let (row, tile) = (r(12.0, 500.0, 20.0, 20.0), r(318.0, 211.0, 64.0, 64.0));
        let start = flown(row, tile, 0.0, 2000.0).place(tile);
        assert!((start.x - 12.0).abs() < 0.01 && (start.y - 500.0).abs() < 0.01);
        assert!((start.w - 20.0).abs() < 0.01);
        assert_eq!(flown(row, tile, 1.0, 2000.0).place(tile), tile);
        // From far down the list it comes from the edge.
        let far = flown(r(12.0, 90_000.0, 20.0, 20.0), tile, 0.0, 800.0);
        assert_eq!(far.beside.1, 800.0);
    }

    fn rows(names: &str) -> Vec<(char, f32)> {
        let row = |(i, c)| (c, i as f32 * 10.0);
        names.chars().enumerate().map(row).collect()
    }

    fn were(names: &str) -> Vec<(char, f32, f32)> {
        rows(names).into_iter().map(|(c, y)| (c, y, 0.0)).collect()
    }

    #[test]
    fn rows_make_room_for_a_new_one() {
        let s = Settle::between(&were("abde"), &rows("abcde"), 5, 10.0, 90.0).unwrap();
        assert_eq!(s.row(6, 1.0), Some(Row::Off(0.0)));
        // At first the next row is still in the place of the new one, and half way it shows half of it.
        assert_eq!(s.row(7, 1.0), Some(Row::Between(20.0, 20.0)));
        assert_eq!(s.row(7, 0.5), Some(Row::Between(20.0, 25.0)));
        assert_eq!(s.row(7, 0.0), Some(Row::Between(20.0, 30.0)));
        assert_eq!(s.row(8, 0.5), Some(Row::Off(-5.0)));
        assert_eq!((s.row(4, 0.5), s.row(10, 0.5)), (None, None));
        assert_eq!(s.gone(0.5).count(), 0);
    }

    #[test]
    fn rows_close_the_gap_of_one_that_went() {
        let s = Settle::between(&were("abcde"), &rows("abde"), 0, 10.0, 90.0).unwrap();
        assert_eq!(s.row(2, 1.0), Some(Row::Off(10.0)));
        let gone = |left| s.gone(left).collect::<Vec<_>>();
        assert_eq!(gone(1.0), [(20.0, 20.0, 10.0)]);
        assert_eq!(gone(0.5), [(20.0, 20.0, 5.0)]);
        assert_eq!(gone(0.0), [(20.0, 20.0, 0.0)]);
    }

    #[test]
    fn rows_go_on_from_where_they_are_drawn() {
        let mut before = were("abde");
        // "d" was still half way to its place when "e" went too.
        before[2].2 = 5.0;
        let s = Settle::between(&before, &rows("abd"), 0, 10.0, 90.0).unwrap();
        assert_eq!(
            (s.row(2, 1.0), s.beside(2, 0.5)),
            (Some(Row::Off(5.0)), 2.5)
        );
        assert_eq!(s.gone(1.0).collect::<Vec<_>>(), [(30.0, 30.0, 10.0)]);
        // What was not on screen has not gone from it.
        assert!(Settle::between(&were("abcde"), &rows("abcd"), 0, 10.0, 40.0).is_none());
    }

    #[test]
    fn much_that_is_different_just_appears() {
        let between = |a: &str, b: &str| Settle::between(&were(a), &rows(b), 0, 10.0, 900.0);
        assert!(between("abc", "abc").is_none());
        assert!(between("abc", "xyz").is_none());
        assert!(between("abc", "abc123456789").is_none());
        assert!(between("abc123456789", "abc").is_none());
        assert!(between("", "abc").is_none() && between("abc", "").is_none());
        // Another name in the same place.
        assert!(between("abc", "axc").is_some());
    }
}
