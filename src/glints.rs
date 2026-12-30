//! How things move in Glint, as a choice beside our own way: how long, along which curves, and where everything is meanwhile. Times
//! are in seconds.
//!
//! Adapted from Glint 1.1.0 (`glint-kit/src/theme/motion.rs`, `stage.rs`, `kit/presence.rs` and
//! `settle.rs` of `file_list` and `file_grid` in `glint-views/src/components`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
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

/// Where files are drawn that are on their way between two places, in rows of so many beside each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub columns: usize,
    /// The first place of a group, relative to the top of the group.
    pub first: Rect,
    /// From one place to the next, and from one row to the next.
    pub right: f32,
    pub down: f32,
}

impl Shape {
    /// Where the place `at` is in a group that begins at `top`, `at` being between two places while a file goes from one to the
    /// other. In the grid it goes along its row, and what leaves that at the end comes in at the other end of the next.
    pub fn spots(&self, at: f32, top: f32) -> (Rect, Option<Rect>) {
        let spot = |row: f32, column: f32| Rect {
            x: self.first.x + column * self.right,
            y: top + self.first.y + row * self.down,
            ..self.first
        };
        if self.columns == 1 {
            return (spot(at, 0.0), None);
        }
        let columns = self.columns as f32;
        let row = (at / columns).floor().max(0.0);
        let column = at - row * columns;
        let over = (column > columns - 1.0).then(|| spot(row + 1.0, column - columns));
        (spot(row, column), over)
    }

    /// A part of a file, from its beginning to its end in the direction in which files follow each other.
    pub fn slice(&self, r: Rect, from: f32, to: f32) -> Rect {
        let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0).max(from));
        if self.columns == 1 {
            let (from, to) = (from * self.down, (to * self.down).min(r.h));
            return Rect {
                y: r.y + from,
                h: (to - from).max(0.0),
                ..r
            };
        }
        let (from, to) = (from * self.right, (to * self.right).min(r.w));
        Rect {
            x: r.x + from,
            w: (to - from).max(0.0),
            ..r
        }
    }
}

/// A group on screen or near it. Without groups all files are one.
#[derive(Clone, Debug, PartialEq)]
pub struct Band<L> {
    pub label: L,
    /// Which one of all groups it is.
    pub k: usize,
    pub top: f32,
    /// How many files of it are shown.
    pub count: usize,
    pub folded: bool,
    /// How far below its place it was drawn, because it was on its way already.
    pub off: f32,
}

/// A file on screen or near it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot<K> {
    pub name: K,
    /// Which one of the bands told of it is in, and at which place there.
    pub band: usize,
    pub at: usize,
    /// How many places further on it was drawn.
    pub off: f32,
}

/// What a pane shows: the groups and files on screen, and some beside them.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen<K, L> {
    pub shape: Shape,
    pub room: f32,
    pub bands: Vec<Band<L>>,
    /// The first of these files among all.
    pub first: usize,
    pub spots: Vec<Spot<K>>,
}

/// Where a file was: at which place, in a group that began there, and how many places further on it is drawn at first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Was {
    at: usize,
    top: f32,
    off: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Comes {
    band: usize,
    at: usize,
    /// Nothing for one that is new.
    was: Option<Was>,
}

/// A file that went. It goes where the one before it goes, and the one after it comes over it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gone {
    band: usize,
    was: Was,
    /// How many places on the one before it goes, and where the one after it ends and how far from there it was.
    goes: f32,
    next: (f32, f32),
}

/// Where a group is, or was if it went.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Group {
    /// Which one it is now.
    k: Option<usize>,
    /// How many files it has, and how many more it had before.
    count: f32,
    more: f32,
    /// How far below its place it is drawn at first.
    off: f32,
    /// Where it was before, and whether it was folded. Nothing for a new one.
    was: Option<f32>,
    folded: Option<bool>,
}

/// Files that glide to their places, because a few came or went.
#[derive(Clone, Debug, PartialEq)]
pub struct Settle {
    shape: Shape,
    groups: Vec<Group>,
    first: usize,
    files: Vec<Comes>,
    gone: Vec<Gone>,
    /// Whether groups were folded or opened, and where the last one ends then and how far below that it ended.
    folds: bool,
    end: Option<(f32, f32)>,
}

/// How a file is drawn while others glide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// So many places further on than its own.
    Off(f32),
    /// In its place, but only what the others have uncovered of it: from here to there.
    Between(f32, f32),
}

/// One that went: its group, where it was in the picture from before, at which place it is, and how much of it can be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Going {
    pub group: usize,
    pub was: (usize, f32),
    pub at: f32,
    pub seen: f32,
}

/// A group on its way: which one it is, where it was in the picture from before, and how far below its place it is. For one that
/// went, the last is where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub k: Option<usize>,
    pub was: Option<f32>,
    pub off: f32,
}

impl Settle {
    /// How the files get from where they were before to where they are now. Nothing if too much is different, or nothing at all.
    /// If groups were folded or opened (`folds`), any number of files may come or go, and the next heading goes over them.
    pub fn between<K: Eq + Hash, L: PartialEq>(
        before: &Seen<K, L>,
        now: &Seen<K, L>,
        folds: bool,
    ) -> Option<Settle> {
        let shape = now.shape;
        if before.shape != shape {
            return None;
        }
        // Where each group was, by where it is.
        let old_band = |label: &L| before.bands.iter().position(|b| b.label == *label);
        let from: Vec<Option<usize>> = now.bands.iter().map(|b| old_band(&b.label)).collect();
        let old: HashMap<(usize, &K), usize> = (before.spots.iter().enumerate())
            .map(|(i, s)| ((s.band, &s.name), i))
            .collect();
        let far = MOST as f32 + 0.5;
        let files: Vec<Comes> = (now.spots.iter())
            .map(|s| {
                let was = from[s.band].and_then(|b| {
                    let old = &before.spots[*old.get(&(b, &s.name))?];
                    Some(Was {
                        at: old.at,
                        top: before.bands[b].top,
                        off: old.at as f32 + old.off - s.at as f32,
                    })
                });
                Comes {
                    band: s.band,
                    at: s.at,
                    was: was.filter(|w| w.off.abs() <= far),
                }
            })
            .collect();
        let new = files.iter().filter(|f| f.was.is_none()).count();
        if !folds && (new > MOST || new == files.len()) {
            return None;
        }

        let mut groups: Vec<Group> = (now.bands.iter().zip(&from))
            .map(|(band, from)| {
                let was = from.map(|b| &before.bands[b]);
                Group {
                    k: Some(band.k),
                    count: band.count as f32,
                    more: was.map_or(0.0, |b| b.count as f32 - band.count as f32),
                    off: was.map_or(0.0, |b| b.top + b.off - band.top),
                    was: was.map(|b| b.top),
                    folded: was.map(|b| b.folded),
                }
            })
            .collect();
        // Those that went stay below the one above them, until the next one has come over them.
        let mut order: Vec<usize> = (0..groups.len()).collect();
        let mut place_of = vec![0; before.bands.len()];
        for (b, band) in before.bands.iter().enumerate() {
            if let Some(i) = from.iter().position(|f| *f == Some(b)) {
                place_of[b] = i;
                continue;
            }
            let above = (0..b).rev().find(|a| from.contains(&Some(*a)));
            let after = above.map_or(0, |a| {
                let at = order.iter().position(|&i| i == place_of[a]);
                at.map_or(0, |at| at + 1)
            });
            let shift = above.map_or(0.0, |a| -groups[place_of[a]].off);
            place_of[b] = groups.len();
            order.insert(after, groups.len());
            groups.push(Group {
                k: None,
                count: band.count as f32,
                more: 0.0,
                off: shift,
                was: Some(band.top + band.off),
                folded: Some(band.folded),
            });
        }

        // Where the end of a group was, and where it is.
        let there: HashMap<(usize, usize), (usize, f32)> = (files.iter())
            .filter_map(|f| f.was.map(|w| ((f.band, w.at), (f.at, w.off))))
            .collect();
        let inside = |r: Rect| r.y + r.h > 0.0 && r.y < before.room;
        let mut gone = Vec::new();
        for (i, s) in before.spots.iter().enumerate() {
            let group = place_of[s.band];
            // One of a group that went goes with it.
            if groups[group].k.is_none() || there.contains_key(&(group, s.at)) {
                continue;
            }
            let band = &before.bands[s.band];
            let drawn = shape.spots(s.at as f32 + s.off, band.top + band.off);
            if !inside(drawn.0) && !drawn.1.is_some_and(inside) {
                continue;
            }
            let stays = |o: &&Spot<K>| there.get(&(place_of[o.band], o.at)).copied();
            let same = |o: &&Spot<K>| o.band == s.band;
            let goes = (before.spots[..i].iter().rev().take_while(same))
                .find_map(|o| stays(&o))
                .map_or(0.0, |(_, off)| -off);
            let next = (before.spots[i + 1..].iter().take_while(same)).find_map(|o| stays(&o));
            let next = next.map(|(at, off)| (at as f32, off));
            let end = (groups[group].count, groups[group].more);
            gone.push(Gone {
                band: group,
                was: Was {
                    at: s.at,
                    top: band.top,
                    off: s.off,
                },
                goes,
                next: next.unwrap_or(end),
            });
        }
        let moves = (files.iter()).any(|f| f.was.is_none_or(|w| w.off.abs() > 0.01))
            || groups.iter().any(|g| g.off.abs() > 0.25 || g.k.is_none());
        if !folds && gone.len() > MOST || !moves && gone.is_empty() {
            return None;
        }
        // Nothing comes from further off than the edges of the screen.
        for group in groups.iter_mut().filter(|_| folds) {
            group.off = group.off.clamp(-before.room, before.room);
        }
        let ends = |seen: &Seen<K, L>| {
            let last = seen.bands.last()?;
            let rows = last.count.div_ceil(shape.columns) as f32;
            Some((last.top + last.off + shape.first.y + rows * shape.down).min(seen.room))
        };
        let end = (ends(now).filter(|_| folds).zip(ends(before)))
            .map(|(is, was)| (is, was - is))
            .filter(|end| end.1 != 0.0);
        // In the order in which they are on screen.
        let place = |i: usize| order.iter().position(|&o| o == i).unwrap_or(0);
        let files = files.into_iter().map(|f| Comes {
            band: place(f.band),
            ..f
        });
        let gone = gone.into_iter().map(|g| Gone {
            band: place(g.band),
            ..g
        });
        Some(Settle {
            shape,
            folds,
            end,
            first: now.first,
            files: files.collect(),
            gone: gone.collect(),
            groups: order.iter().map(|&i| groups[i]).collect(),
        })
    }

    /// The groups in their order on screen while `left` of the way is left.
    pub fn groups(&self, left: f32) -> impl Iterator<Item = Moved> + '_ {
        self.groups.iter().map(move |g| Moved {
            k: g.k,
            was: g.was,
            off: match g.k {
                Some(_) => g.off * left,
                None => g.was.unwrap_or(0.0) + g.off * (1.0 - left),
            },
        })
    }

    /// Which of them a file is in, and how it is drawn while `left` of the way is left.
    pub fn file(&self, i: usize, left: f32) -> Option<(usize, usize, Way)> {
        let n = i.checked_sub(self.first)?;
        let file = self.files.get(n)?;
        if let Some(was) = file.was {
            return Some((file.band, file.at, Way::Off(was.off * left)));
        }
        if self.folds {
            return Some((file.band, file.at, Way::Between(0.0, 1.0)));
        }
        let same = |f: &&Comes| f.band == file.band;
        let drawn = |f: &Comes| f.was.map(|w| f.at as f32 + w.off * left);
        let above = (self.files[..n].iter().rev().take_while(same)).find_map(drawn);
        let below = (self.files[n + 1..].iter().take_while(same)).find_map(drawn);
        // As if something followed the last one.
        let group = &self.groups[file.band];
        let end = group.count + group.more * left;
        let at = file.at as f32;
        let from = above.map_or(0.0, |a| (a + 1.0 - at).clamp(0.0, 1.0));
        let to = (below.unwrap_or(end) - at).clamp(from, 1.0);
        Some((file.band, file.at, Way::Between(from, to)))
    }

    /// How many places beside its own a file is drawn, for the movement that comes after this.
    pub fn beside(&self, i: usize, left: f32) -> f32 {
        match self.file(i, left) {
            Some((_, _, Way::Off(off))) => off,
            _ => 0.0,
        }
    }

    /// The same for a group.
    pub fn below(&self, k: usize, left: f32) -> f32 {
        let group = self.groups.iter().find(|g| g.k == Some(k));
        group.map_or(0.0, |g| g.off * left)
    }

    /// At which place of its group a file was before, and where that began: there it is in a picture from then.
    pub fn was(&self, i: usize) -> Option<(usize, f32)> {
        let was = self.files.get(i.checked_sub(self.first)?)?.was?;
        Some((was.at, was.top))
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Whether groups were folded or opened.
    pub fn folds(&self) -> bool {
        self.folds
    }

    /// Whether a group was folded before.
    pub fn was_folded(&self, k: usize) -> Option<bool> {
        self.groups.iter().find(|g| g.k == Some(k))?.folded
    }

    /// Where the last group ends then, if nothing below it covers its files.
    pub fn end(&self, left: f32) -> Option<f32> {
        self.end.map(|(is, off)| is + off * left)
    }

    /// Those told of, by their places among all.
    pub fn files(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.files.len()
    }

    /// The files that went.
    pub fn gone(&self, left: f32) -> impl Iterator<Item = Going> + '_ {
        self.gone.iter().map(move |g| {
            let at = g.was.at as f32 + g.was.off * left + g.goes * (1.0 - left);
            Going {
                group: g.band,
                was: (g.was.at, g.was.top),
                at,
                seen: match self.folds {
                    true => 1.0,
                    false => (g.next.0 + g.next.1 * left - at).clamp(0.0, 1.0),
                },
            }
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

    /// Files in groups, each group in words of its own, in so many columns. A heading is 20 high, a row 10, a tile 30 wide.
    fn seen(groups: &[(char, &str)], columns: usize) -> Seen<char, char> {
        let shape = Shape {
            columns,
            first: Rect {
                x: 0.0,
                y: 20.0,
                w: 30.0,
                h: 10.0,
            },
            right: 30.0,
            down: 10.0,
        };
        let (mut bands, mut spots, mut top) = (Vec::new(), Vec::new(), 0.0);
        for (k, (label, names)) in groups.iter().enumerate() {
            let count = names.chars().count();
            bands.push(Band {
                label: *label,
                k,
                top,
                count,
                folded: false,
                off: 0.0,
            });
            top += 20.0 + count.div_ceil(columns) as f32 * 10.0;
            spots.extend(names.chars().enumerate().map(|(at, name)| Spot {
                name,
                band: k,
                at,
                off: 0.0,
            }));
        }
        Seen {
            shape,
            room: 900.0,
            bands,
            first: 0,
            spots,
        }
    }

    fn list(names: &str) -> Seen<char, char> {
        seen(&[('-', names)], 1)
    }

    fn way(s: &Settle, i: usize, left: f32) -> Way {
        s.file(i, left).unwrap().2
    }

    #[test]
    fn files_make_room_for_a_new_one() {
        let s = Settle::between(&list("abde"), &list("abcde"), false).unwrap();
        assert_eq!(way(&s, 1, 1.0), Way::Off(0.0));
        // At first the next one is still in the place of the new one, and half way it shows half of it.
        assert_eq!(way(&s, 2, 1.0), Way::Between(0.0, 0.0));
        assert_eq!(way(&s, 2, 0.5), Way::Between(0.0, 0.5));
        assert_eq!(way(&s, 2, 0.0), Way::Between(0.0, 1.0));
        assert_eq!(way(&s, 3, 0.5), Way::Off(-0.5));
        assert_eq!((s.file(5, 0.5), s.gone(0.5).count()), (None, 0));
        // The last one is uncovered as if one after it went down.
        let s = Settle::between(&list("ab"), &list("abc"), false).unwrap();
        assert_eq!(way(&s, 2, 0.75), Way::Between(0.0, 0.25));
    }

    #[test]
    fn files_close_the_gap_of_one_that_went() {
        let gone = |a: &str, b: &str, left| {
            let s = Settle::between(&list(a), &list(b), false).unwrap();
            let gone: Vec<_> = s.gone(left).map(|g| (g.was.0, g.at, g.seen)).collect();
            gone
        };
        for left in [1.0, 0.5, 0.0] {
            assert_eq!(gone("abcde", "abde", left), [(2, 2.0, left)]);
            assert_eq!(gone("abc", "ab", left), [(2, 2.0, left)]);
        }
        // Another name in the same place is there at once.
        let s = Settle::between(&list("abc"), &list("abx"), false).unwrap();
        assert_eq!(way(&s, 2, 1.0), Way::Between(0.0, 1.0));
    }

    #[test]
    fn tiles_go_along_their_rows() {
        let s = Settle::between(
            &seen(&[('-', "abde")], 3),
            &seen(&[('-', "abcde")], 3),
            false,
        )
        .unwrap();
        // "d" goes out at the end of the first row and comes in at the beginning of the second.
        assert_eq!(way(&s, 3, 0.5), Way::Off(-0.5));
        let (out, comes) = s.shape().spots(2.5, 0.0);
        assert_eq!((out.x, out.y), (75.0, 20.0));
        assert_eq!(comes.map(|r| (r.x, r.y)), Some((-15.0, 30.0)));
        assert_eq!(s.shape().spots(2.0, 0.0).1, None);
        // What a list uncovers from above, the grid uncovers from the side.
        let tile = s.shape().spots(1.0, 0.0).0;
        assert_eq!(s.shape().slice(tile, 0.0, 0.5).w, 15.0);
        let row = Shape {
            columns: 1,
            ..*s.shape()
        };
        assert_eq!(row.slice(tile, 0.5, 1.0).h, 5.0);
    }

    #[test]
    fn groups_make_room_and_go() {
        let (one, two) = (("x", "ab"), ("y", "cd"));
        let of = |g: (&str, &'static str)| (g.0.chars().next().unwrap(), g.1);
        let (x, y) = (of(one), of(two));
        // One more file in the first group: the second one goes down as a whole.
        let s = Settle::between(&seen(&[x, y], 1), &seen(&[('x', "abn"), y], 1), false).unwrap();
        let offs = |s: &Settle, left| s.groups(left).map(|g| g.off).collect::<Vec<_>>();
        assert_eq!(offs(&s, 1.0), [0.0, -10.0]);
        assert_eq!(way(&s, 3, 1.0), Way::Off(0.0));
        // A new group, which is wholly there but still covered by the one below it.
        let s = Settle::between(&seen(&[x, y], 1), &seen(&[x, ('n', "e"), y], 1), false).unwrap();
        assert_eq!(offs(&s, 1.0), [0.0, 0.0, -30.0]);
        assert_eq!(way(&s, 2, 1.0), Way::Between(0.0, 1.0));
        // One that goes with its only file stays until the next has covered it.
        let s = Settle::between(&seen(&[x, ('n', "e"), y], 1), &seen(&[x, y], 1), false).unwrap();
        let all: Vec<_> = s.groups(1.0).map(|g| (g.k, g.off)).collect();
        assert_eq!(all, [(Some(0), 0.0), (None, 40.0), (Some(1), 30.0)]);
        assert_eq!(
            (offs(&s, 0.0), s.gone(1.0).count()),
            (vec![0.0, 40.0, 0.0], 0)
        );
        assert_eq!(s.below(1, 0.5), 15.0);
        // The same file in another group.
        let s = Settle::between(
            &seen(&[x, y], 1),
            &seen(&[('x', "a"), ('y', "bcd")], 1),
            false,
        )
        .unwrap();
        assert_eq!(way(&s, 1, 0.5), Way::Between(0.0, 0.5));
        assert_eq!(
            s.gone(0.5).map(|g| (g.group, g.seen)).collect::<Vec<_>>(),
            [(0, 0.5)]
        );
    }

    #[test]
    fn files_go_on_from_where_they_are_drawn() {
        let mut before = list("abde");
        // "d" was still half way to its place when "e" went too.
        before.spots[2].off = 0.5;
        let s = Settle::between(&before, &list("abd"), false).unwrap();
        assert_eq!((way(&s, 2, 1.0), s.beside(2, 0.5)), (Way::Off(0.5), 0.25));
        // What was not on screen has not gone from it.
        let mut before = list("abcde");
        before.room = 60.0;
        assert!(Settle::between(&before, &list("abcd"), false).is_none());
        // Files that are told of from further down.
        let mut now = list("abcde");
        now.first = 5;
        let s = Settle::between(&list("abde"), &now, false).unwrap();
        assert_eq!((s.files(), s.file(4, 0.5)), (5..10, None));
        assert_eq!(s.was(8), Some((2, 0.0)));
    }

    #[test]
    fn much_that_is_different_just_appears() {
        let between = |a: &str, b: &str| Settle::between(&list(a), &list(b), false);
        assert!(between("abc", "abc").is_none());
        assert!(between("abc", "xyz").is_none());
        assert!(between("abc", "abc123456789").is_none());
        assert!(between("abc123456789", "abc").is_none());
        assert!(between("", "abc").is_none() && between("abc", "").is_none());
        // Another width, so other rows.
        assert!(
            Settle::between(&seen(&[('-', "ab")], 2), &seen(&[('-', "abc")], 3), false).is_none()
        );
    }

    #[test]
    fn groups_fold_and_open() {
        let (open, shut) = (
            [('x', "abcdefghijklmn"), ('y', "op")],
            [('x', ""), ('y', "op")],
        );
        let s = Settle::between(&seen(&open, 1), &seen(&shut, 1), true).unwrap();
        assert!(s.folds() && s.gone(0.5).all(|g| g.seen == 1.0) && s.gone(0.5).count() == 14);
        let offs = |s: &Settle| s.groups(1.0).map(|g| g.off).collect::<Vec<_>>();
        assert_eq!((offs(&s), s.end(1.0)), (vec![0.0, 140.0], Some(200.0)));
        let s = Settle::between(&seen(&shut, 1), &seen(&open, 1), true).unwrap();
        assert_eq!(
            (offs(&s), way(&s, 9, 0.3)),
            (vec![0.0, -140.0], Way::Between(0.0, 1.0))
        );
        // Below the last one there is no heading that could cover its files.
        let (open, shut) = ([('x', "a"), ('y', "op")], [('x', "a"), ('y', "")]);
        let s = Settle::between(&seen(&open, 1), &seen(&shut, 1), true).unwrap();
        assert_eq!(
            [1.0, 0.5, 0.0].map(|left| s.end(left)),
            [Some(70.0), Some(60.0), Some(50.0)]
        );
        // From far below the screen they come from its edge.
        let mut before = seen(&open, 1);
        before.room = 15.0;
        let s = Settle::between(&before, &seen(&[('x', ""), ('y', "op")], 1), true).unwrap();
        assert_eq!(offs(&s), [0.0, 10.0]);
    }
}
