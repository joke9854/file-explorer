//! Files held over the window while they are dragged: what letting go would do, what opens when they
//! are held still, and where the panels with subfolders go.
//!
//! The rules in `does` are those of File Explorer. That files are copied when the source does not let
//! them be moved comes from Glint, Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
//! `licences/glint.txt`.

use std::time::{Duration, Instant};

use crate::grid::{Rect, list_row};
use crate::guard;

/// Folders open, and tabs are shown, when files are held over them this long.
pub const HOLD: Duration = Duration::from_millis(300);
pub const HOLD_TAB: Duration = Duration::from_millis(600);
/// Letting go does nothing this soon after something else came under a mouse that did not move.
pub const SURPRISE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Copy,
    Move,
    /// Into the Recycle Bin.
    Bin,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
}

/// What the program that the files come from lets others do with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub copy: bool,
    pub moves: bool,
    /// What it asks for while no key says anything else.
    pub prefers: Option<Does>,
    /// Dragged with the right button. File Explorer asks then; here they are copied, which loses nothing.
    pub right: bool,
}

/// What letting go does. Files are never moved when they were to be copied, but copied when they
/// cannot be moved.
pub fn does(keys: Keys, offer: Offer, same_drive: bool) -> Option<Does> {
    // In Windows these keys make shortcuts, which this program does not do.
    if keys.alt || keys.control && keys.shift {
        return None;
    }
    let wanted = if keys.control {
        Does::Copy
    } else if keys.shift {
        Does::Move
    } else if let Some(prefers) = offer.prefers {
        prefers
    } else if same_drive && !offer.right {
        Does::Move
    } else {
        Does::Copy
    };
    match wanted {
        Does::Move if offer.moves => Some(Does::Move),
        _ => offer.copy.then_some(Does::Copy),
    }
}

/// What letting go over the Recycle Bin does: the same as the key Del. A key that is held asks for something else, and
/// what may only be copied has to stay where it is.
pub fn bins(keys: Keys, offer: Offer, items: &[Vec<u16>]) -> bool {
    let free = keys == Keys::default() && offer.moves && !offer.right;
    free && !items.is_empty() && !items.iter().any(|i| guard::in_bin(i))
}

/// Whether these items can go to this folder: none of them into itself, and moving has to change something.
pub fn fits(items: &[Vec<u16>], to: &[u16], does: Does) -> bool {
    let into_itself = |item: &Vec<u16>| guard::within(to, item);
    let already_there = |item: &Vec<u16>| {
        let name = item.iter().rposition(|&c| c == b'\\' as u16);
        name.is_some_and(|at| {
            guard::same(&item[..at], to.strip_suffix(&[b'\\' as u16]).unwrap_or(to))
        })
    };
    !items.is_empty()
        && !items.iter().any(into_itself)
        && !(does == Does::Move && items.iter().all(already_there))
}

/// The paths in what another program hands over (`DROPFILES` and what follows it). Nothing unless every
/// part of it is where it has to be.
pub fn paths(bytes: &[u8]) -> Option<Vec<Vec<u16>>> {
    const HEAD: usize = 20;
    let number = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let start = number(0)? as usize;
    // Otherwise the names are in the old way, which cannot hold every name.
    let wide = number(16)? != 0;
    if !wide || start < HEAD {
        return None;
    }
    let units = bytes.get(start..)?.as_chunks::<2>().0;
    let mut units = units.iter().map(|&u| u16::from_le_bytes(u));
    let mut all = Vec::new();
    loop {
        let mut path = Vec::new();
        loop {
            match units.next()? {
                0 => break,
                unit => path.push(unit),
            }
        }
        if path.is_empty() {
            return (!all.is_empty()).then_some(all);
        }
        all.push(path);
    }
}

/// Tells when the mouse has been over the same thing long enough.
#[derive(Debug)]
pub struct Hold<S> {
    on: Option<S>,
    since: Instant,
    told: bool,
}

impl<S: PartialEq> Hold<S> {
    pub fn new(now: Instant) -> Self {
        Hold {
            on: None,
            since: now,
            told: true,
        }
    }

    /// Says what is under the mouse now. Returns true once for each thing it stays on.
    pub fn at(&mut self, on: S, now: Instant, long: Duration) -> bool {
        if self.on.as_ref() != Some(&on) {
            (self.on, self.since, self.told) = (Some(on), now, false);
        }
        let due = !self.told && now.duration_since(self.since) >= long;
        self.told |= due;
        due
    }

    /// Whether it has been there long enough.
    pub fn is_long(&self) -> bool {
        self.told
    }
}

// Panels --------------------------------------------------------------------

/// Room above and below the names, where the files go to the folder of the panel itself.
pub const PANEL_PAD: f32 = 10.0;
const NARROWEST: f32 = 140.0;
pub const WIDEST: f32 = 360.0;
const MOST_ROWS: usize = 14;
/// Between a panel and what it belongs to.
const GAP: f32 = 2.0;
/// It keeps this distance from the edges of the window.
const EDGE: f32 = 6.0;

/// Where a panel goes that belongs to `name`, which it never covers. `below` is for the path bar. Nothing
/// if there is no room.
pub fn panel(name: Rect, rows: usize, width: f32, below: bool, window: (f32, f32)) -> Option<Rect> {
    if rows == 0 {
        return None;
    }
    let width = width.clamp(NARROWEST, WIDEST);
    let height = |room: f32| {
        let fit = ((room - 2.0 * PANEL_PAD) / list_row()).floor().max(0.0) as usize;
        let rows = rows.min(MOST_ROWS).min(fit);
        (rows > 0).then_some(rows as f32 * list_row() + 2.0 * PANEL_PAD)
    };
    // Where it begins, pushed in from the end of the window.
    let along = |at: f32, long: f32, end: f32| at.min(end - EDGE - long).max(EDGE);
    let (right, bottom) = (name.x + name.w + GAP, name.y + name.h + GAP);
    let beside = |x: f32, room: f32, left: bool| {
        let w = width.min(room);
        let h = height(window.1 - 2.0 * EDGE).filter(|_| w >= NARROWEST)?;
        let x = if left { x - w } else { x };
        // The first name is next to the one it belongs to.
        let y = along(name.y - PANEL_PAD, h, window.1);
        Some(Rect { x, y, w, h })
    };
    let to_the_right = || beside(right, window.0 - EDGE - right, false);
    let to_the_left = || beside(name.x - GAP, name.x - GAP - EDGE, true);
    let under = || {
        let w = width.min(window.0 - 2.0 * EDGE);
        let h = height(window.1 - EDGE - bottom).filter(|_| w >= NARROWEST)?;
        let x = along(name.x, w, window.0);
        Some(Rect { x, y: bottom, w, h })
    };
    if below {
        under()
    } else {
        // Cut names on the right are worse than whole ones on the left.
        let whole = to_the_right().filter(|r| r.w == width);
        whole
            .or_else(|| to_the_left().filter(|r| r.w == width))
            .or_else(to_the_right)
            .or_else(to_the_left)
            .or_else(under)
    }
}

/// The names in a panel, which can be more than there is room for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rows {
    pub place: Rect,
    pub count: usize,
    pub scroll: f32,
}

impl Rows {
    /// Where the names are, without the room above and below.
    pub fn space(&self) -> Rect {
        Rect {
            y: self.place.y + PANEL_PAD,
            h: self.place.h - 2.0 * PANEL_PAD,
            ..self.place
        }
    }

    pub fn row(&self, i: usize) -> Rect {
        let space = self.space();
        Rect {
            y: space.y + i as f32 * list_row() - self.scroll,
            h: list_row(),
            ..space
        }
    }

    /// The name at a place in the panel, or none in the empty room.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let space = self.space();
        let i = ((y - space.y + self.scroll) / list_row()) as usize;
        (space.contains(x, y) && i < self.count).then_some(i)
    }

    pub fn visible(&self) -> std::ops::Range<usize> {
        let first = (self.scroll / list_row()) as usize;
        let last = ((self.scroll + self.space().h) / list_row()).ceil() as usize;
        first.min(self.count)..last.min(self.count)
    }

    /// Returns whether that moved anything.
    pub fn scroll_by(&mut self, dy: f32) -> bool {
        let before = self.scroll;
        let most = self.count as f32 * list_row() - self.space().h;
        self.scroll = (self.scroll + dy).clamp(0.0, most.max(0.0));
        self.scroll != before
    }
}

/// How far a page moves in a moment while files are held near its upper or lower edge.
pub fn pull(space: Rect, x: f32, y: f32, edge: f32, most: f32) -> f32 {
    if !space.contains(x, y) {
        return 0.0;
    }
    let edge = edge.min(space.h / 4.0).max(1.0);
    let above = (space.y + edge - y).max(0.0) / edge;
    let below = (y - (space.y + space.h - edge)).max(0.0) / edge;
    (below - above) * most
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    const ANY: Offer = Offer {
        copy: true,
        moves: true,
        prefers: None,
        right: false,
    };

    fn keys(control: bool, shift: bool, alt: bool) -> Keys {
        Keys {
            shift,
            control,
            alt,
        }
    }

    #[test]
    fn the_recycle_bin_takes_what_may_be_moved() {
        let item = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let all = [item(r"C:\a"), item(r"C:\b")];
        let offer = Offer {
            copy: true,
            moves: true,
            ..Offer::default()
        };
        let none = Keys::default();
        assert!(bins(none, offer, &all));
        for keys in [
            Keys {
                control: true,
                ..none
            },
            Keys {
                shift: true,
                ..none
            },
        ] {
            assert!(!bins(keys, offer, &all));
        }
        let only_copies = Offer {
            moves: false,
            ..offer
        };
        assert!(!bins(none, only_copies, &all) && !bins(none, offer, &[]));
        // Windows would delete those for good.
        let there = [item(r"C:\$Recycle.Bin\S-1\$RA.txt")];
        assert!(!bins(none, offer, &there));
    }

    #[test]
    fn moves_on_a_drive_and_copies_to_another() {
        let none = Keys::default();
        assert_eq!(does(none, ANY, true), Some(Does::Move));
        assert_eq!(does(none, ANY, false), Some(Does::Copy));
        for same in [true, false] {
            assert_eq!(does(keys(true, false, false), ANY, same), Some(Does::Copy));
            assert_eq!(does(keys(false, true, false), ANY, same), Some(Does::Move));
            assert_eq!(does(keys(true, true, false), ANY, same), None);
            assert_eq!(does(keys(false, false, true), ANY, same), None);
        }
    }

    #[test]
    fn never_moves_what_was_to_be_copied() {
        let every = [false, true];
        for (copy, moves, right, same) in every
            .iter()
            .flat_map(|&a| every.map(|b| (a, b)))
            .flat_map(|(a, b)| every.map(|c| (a, b, c)))
            .flat_map(|(a, b, c)| every.map(|d| (a, b, c, d)))
        {
            for prefers in [None, Some(Does::Copy), Some(Does::Move)] {
                let offer = Offer {
                    copy,
                    moves,
                    prefers,
                    right,
                };
                let ctrl = does(keys(true, false, false), offer, same);
                assert_eq!(ctrl, copy.then_some(Does::Copy));
                let plain = does(Keys::default(), offer, same);
                if prefers == Some(Does::Copy) || prefers.is_none() && (right || !same) {
                    assert_ne!(plain, Some(Does::Move), "{offer:?}");
                }
                assert!(plain != Some(Does::Move) || moves);
                assert!(plain != Some(Does::Copy) || copy);
            }
        }
    }

    #[test]
    fn nothing_goes_into_itself() {
        let items = [w(r"C:\a\Photos"), w(r"C:\a\x.txt")];
        for does in [Does::Copy, Does::Move] {
            assert!(!fits(&items, &w(r"C:\a\photos"), does));
            assert!(!fits(&items, &w(r"C:\a\Photos\2024"), does));
            assert!(fits(&items, &w(r"C:\a\Photos 2"), does));
            assert!(!fits(&[], &w(r"C:\a"), does));
        }
        // To where they are already only a copy makes sense.
        assert!(!fits(&items, &w(r"C:\A"), Does::Move));
        assert!(fits(&items, &w(r"C:\a"), Does::Copy));
        assert!(!fits(&[w(r"C:\x")], &w(r"C:\"), Does::Move));
        // Some come from somewhere else, as from the results of a search.
        let more = [w(r"C:\a\x.txt"), w(r"C:\b\y.txt")];
        assert!(fits(&more, &w(r"C:\a"), Does::Move));
    }

    #[test]
    fn what_others_hand_over_is_checked() {
        let list = |start: u32, wide: u32, text: &str| {
            let mut bytes = start.to_le_bytes().to_vec();
            bytes.extend([0; 12]);
            bytes.extend(wide.to_le_bytes());
            bytes.extend(w(text).into_iter().flat_map(u16::to_le_bytes));
            bytes
        };
        let good = list(20, 1, "C:\\a.txt\0D:\\è\0\0");
        assert_eq!(paths(&good), Some(vec![w("C:\\a.txt"), w("D:\\è")]));
        for end in 0..good.len() {
            assert_eq!(paths(&good[..end]), None);
        }
        assert_eq!(paths(&list(20, 0, "C:\\a\0\0")), None);
        assert_eq!(paths(&list(4, 1, "C:\\a\0\0")), None);
        assert_eq!(paths(&list(u32::MAX, 1, "C:\\a\0\0")), None);
        assert_eq!(paths(&list(20, 1, "\0\0")), None);
    }

    #[test]
    fn holding_counts_once_and_from_the_start() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut hold = Hold::new(start);
        assert!(!hold.at(Some(1), after(0), HOLD));
        assert!(!hold.at(Some(1), after(299), HOLD));
        assert!(hold.at(Some(1), after(300), HOLD));
        assert!(!hold.at(Some(1), after(900), HOLD));
        assert!(!hold.at(Some(2), after(901), HOLD));
        assert!(!hold.at(Some(1), after(1000), HOLD));
        assert!(!hold.at(Some(1), after(1299), HOLD));
        assert!(hold.at(Some(1), after(1300), HOLD));
        assert!(!hold.at(None, after(1301), HOLD));
        assert!(hold.at(None, after(1700), HOLD));
    }

    #[test]
    fn a_panel_never_covers_its_name() {
        let apart = |a: Rect, b: Rect| {
            a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
        };
        let mut some = 0;
        for window in [
            (1000.0, 700.0),
            (420.0, 300.0),
            (260.0, 160.0),
            (150.0, 60.0),
        ] {
            for (w, h) in [(124.0, 126.0), (190.0, 28.0), (60.0, 44.0), (700.0, 28.0)] {
                for n in 0..400 {
                    let x = (n % 20) as f32 / 19.0 * (window.0 - w);
                    let y = (n / 20) as f32 / 19.0 * (window.1 - h);
                    let name = Rect { x, y, w, h };
                    for (rows, width, below) in
                        [(1, 90.0, false), (8, 200.0, true), (90, 999.0, false)]
                    {
                        let Some(r) = panel(name, rows, width, below, window) else {
                            continue;
                        };
                        some += 1;
                        assert!(apart(r, name), "{r:?} covers {name:?}");
                        assert!(r.x >= 0.0 && r.y >= 0.0 && r.w >= NARROWEST, "{r:?}");
                        assert!(r.x + r.w <= window.0 && r.y + r.h <= window.1, "{r:?}");
                        let rows_fit = (r.h - 2.0 * PANEL_PAD) / list_row();
                        assert!(rows_fit >= 1.0 && rows_fit.fract() < 0.01);
                    }
                }
            }
        }
        assert!(some > 1000);
        assert!(panel(Rect::default(), 0, 200.0, false, (1000.0, 700.0)).is_none());
    }

    #[test]
    fn rows_of_a_panel() {
        let place = panel(Rect::default(), 40, 200.0, false, (1000.0, 700.0)).unwrap();
        let mut rows = Rows {
            place,
            count: 40,
            scroll: 0.0,
        };
        assert_eq!(rows.visible(), 0..MOST_ROWS);
        let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        for _ in 0..200 {
            for i in rows.visible() {
                let (x, y) = middle(rows.row(i));
                if rows.space().contains(x, y) {
                    assert_eq!(rows.hit(x, y), Some(i));
                }
            }
            rows.scroll_by(7.0);
        }
        assert_eq!(rows.visible().end, 40);
        assert!(!rows.scroll_by(1.0));
        assert_eq!(rows.hit(place.x + 5.0, place.y + 3.0), None);
        assert_eq!(rows.hit(place.x + 5.0, place.y + place.h - 3.0), None);
    }

    #[test]
    fn pages_move_near_their_edges() {
        let space = Rect {
            x: 10.0,
            y: 100.0,
            w: 200.0,
            h: 400.0,
        };
        let at = |y| pull(space, 50.0, y, 30.0, 12.0);
        assert_eq!(at(300.0), 0.0);
        assert_eq!(at(130.0), 0.0);
        assert!(at(110.0) < 0.0 && at(101.0) < at(110.0));
        assert!(at(490.0) > 0.0 && at(499.0) <= 12.0);
        assert_eq!(at(99.0), 0.0);
        assert_eq!(pull(space, 5.0, 101.0, 30.0, 12.0), 0.0);
    }
}
