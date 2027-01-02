//! The list of programs that have files or folders in use: what is in it, where it is, and what keys and clicks do there.
//! It lies over the rest of the window, like the forms.

use crate::grid::{Rect, bar_text, line_height};
use crate::settings::lines;

/// A program in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    /// What it has in use.
    pub uses: String,
    /// Why nothing can be done here, or what came of the last click.
    pub says: String,
    /// Whether there are the buttons for going to its window and for asking it to close.
    pub go: bool,
    pub end: bool,
}

/// One of the buttons. The number is that of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Go(usize),
    End(usize),
    Done,
    Again,
}

/// What is at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Button(Button),
    /// Everything else, which does nothing.
    Beside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Next,
    Before,
    Up,
    Down,
    Press,
    Escape,
}

/// The words that are the same for all programs.
pub struct Words {
    pub go: String,
    pub end: String,
    pub done: String,
    pub again: String,
}

#[derive(Default)]
pub struct Placed {
    pub icon: Rect,
    pub name: Rect,
    pub uses: Rect,
    pub says: Rect,
    pub go: Option<Rect>,
    pub end: Option<Rect>,
}

pub struct Holders {
    pub title: String,
    pub words: Words,
    pub rows: Vec<Row>,
    /// Said below the list, or in its place.
    pub notes: Vec<String>,
    /// Looking again is of no use while it is still looking.
    pub looking: bool,
    pub focus: Button,
    /// The first program that is shown, in a window that is too low for all.
    pub top: usize,
    pub sheet: Rect,
    pub heading: Vec<(String, Rect)>,
    /// The places of the programs from `top` on, as far as there is room.
    pub placed: Vec<Placed>,
    /// Which part of the programs is shown, if there is no room for all. It only shows that.
    pub thumb: Option<Rect>,
    pub said: Vec<(String, Rect)>,
    pub foot: Rect,
    pub done: Rect,
    pub again: Rect,
}

const WIDEST: f32 = 560.0;
const PAD: (f32, f32) = (22.0, 18.0);
const TITLE_LINE: f32 = 24.0;
pub const ICON: f32 = 32.0;
const AFTER_ICON: f32 = 14.0;
const BUTTON: f32 = 32.0;
const SMALL_BUTTON: f32 = 28.0;
const FOOT: f32 = BUTTON + 26.0;
const BETWEEN: f32 = 14.0;
/// With less room than this for its words, the buttons of a program are below them.
const WORDS: f32 = 190.0;

/// How wide words are in the three fonts of the list.
pub struct Measure<'a> {
    pub title: &'a dyn Fn(&str) -> f32,
    pub bar: &'a dyn Fn(&str) -> f32,
    pub small: &'a dyn Fn(&str) -> f32,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Holders {
    pub fn new(title: String, words: Words) -> Holders {
        Holders {
            title,
            words,
            rows: Vec::new(),
            notes: Vec::new(),
            looking: true,
            focus: Button::Done,
            top: 0,
            sheet: Rect::default(),
            heading: Vec::new(),
            placed: Vec::new(),
            thumb: None,
            said: Vec::new(),
            foot: Rect::default(),
            done: Rect::default(),
            again: Rect::default(),
        }
    }

    /// Everything that can be pressed, in the order of the keys.
    fn buttons(&self) -> Vec<Button> {
        let mut all = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if row.go {
                all.push(Button::Go(i));
            }
            if row.end {
                all.push(Button::End(i));
            }
        }
        all.push(Button::Done);
        if !self.looking {
            all.push(Button::Again);
        }
        all
    }

    /// Call when the programs or what can be done with them have changed.
    pub fn renewed(&mut self) {
        if !self.buttons().contains(&self.focus) {
            self.focus = Button::Done;
        }
        self.top = self.top.min(self.rows.len().saturating_sub(1));
    }

    /// Finds the places of everything in a window of this size. `snap` gives the next whole point of the screen.
    pub fn arrange(&mut self, size: (f32, f32), m: &Measure, snap: &dyn Fn(f32) -> f32) {
        let w = (size.0 - 28.0).clamp(0.0, WIDEST);
        let inner = w - 2.0 * PAD.0;
        let wide = |words: &str| ((m.bar)(words) + 24.0).ceil();
        let (go, end) = (wide(&self.words.go), wide(&self.words.end));
        let x = PAD.0 + ICON + AFTER_ICON;
        let beside = inner - ICON - AFTER_ICON - go - end - 8.0 - 16.0;
        let below = beside < WORDS;
        let name = (bar_text() * 4.0 / 3.0).ceil() + 2.0;

        let heading = lines(&self.title, inner, m.title);
        let notes: Vec<Vec<String>> = self
            .notes
            .iter()
            .map(|n| lines(n, inner, m.small))
            .collect();
        let notes_h: f32 = notes
            .iter()
            .map(|n| n.len() as f32 * line_height() + BETWEEN / 2.0)
            .sum();
        let high = |row: &Row| {
            let words = name + line_height() * if row.says.is_empty() { 1.0 } else { 2.0 };
            let buttons = if below && (row.go || row.end) {
                SMALL_BUTTON + 6.0
            } else {
                0.0
            };
            words.max(ICON) + buttons + BETWEEN
        };
        let around = PAD.1 + heading.len() as f32 * TITLE_LINE + BETWEEN + notes_h + PAD.1 + FOOT;
        let room = size.1 - around - 16.0;
        // The list goes as far as there is room, and never ends with an empty place while there are programs before it.
        let count = |from: usize| {
            let mut left = room;
            let fits = self.rows[from..].iter().take_while(|r| {
                left -= high(r);
                left >= 0.0
            });
            fits.count().max(1).min(self.rows.len() - from)
        };
        let mut top = self.top.min(self.rows.len().saturating_sub(1));
        while top > 0 && top - 1 + count(top - 1) >= self.rows.len() {
            top -= 1;
        }
        let shown = if self.rows.is_empty() { 0 } else { count(top) };

        // First as if the corner was at 0.
        let mut y = PAD.1;
        self.heading.clear();
        for text in heading {
            self.heading.push((text, rect(PAD.0, y, inner, TITLE_LINE)));
            y += TITLE_LINE;
        }
        y += BETWEEN;
        self.placed.clear();
        let (first, all) = (y, self.rows.len() as f32);
        for row in &self.rows[top..top + shown] {
            let words = match below || !(row.go || row.end) {
                true => inner - ICON - AFTER_ICON,
                false => beside,
            };
            let mut p = Placed {
                icon: rect(PAD.0, y, ICON, ICON),
                name: rect(x, y, words, name),
                uses: rect(x, y + name, words, line_height()),
                says: rect(x, y + name + line_height(), words, line_height()),
                ..Placed::default()
            };
            let h = high(row) - BETWEEN;
            let (left, at) = match below {
                true => (x, y + h - SMALL_BUTTON),
                false => (w - PAD.0 - go - end - 8.0, y + (h - SMALL_BUTTON) / 2.0),
            };
            // Alone, it is where the last one is otherwise.
            let alone = if below || row.end { 0.0 } else { end + 8.0 };
            p.go = row.go.then_some(rect(left + alone, at, go, SMALL_BUTTON));
            p.end = row
                .end
                .then_some(rect(left + go + 8.0, at, end, SMALL_BUTTON));
            y += h + BETWEEN;
            self.placed.push(p);
        }
        let long = y - BETWEEN - first;
        let part = |n: usize| long * n as f32 / all;
        self.thumb =
            (shown < self.rows.len()).then(|| rect(w - 10.0, first + part(top), 4.0, part(shown)));
        self.said.clear();
        for note in notes {
            for text in note {
                self.said.push((text, rect(PAD.0, y, inner, line_height())));
                y += line_height();
            }
            y += BETWEEN / 2.0;
        }
        let h = y + PAD.1 + FOOT;
        let sheet = rect(
            snap((size.0 - w) / 2.0),
            snap(((size.1 - h) / 2.0).max(0.0)),
            w,
            h,
        );
        let to = |r: &mut Rect| {
            r.x = snap(r.x + sheet.x);
            r.y = snap(r.y + sheet.y);
        };
        self.heading.iter_mut().for_each(|h| to(&mut h.1));
        self.said.iter_mut().for_each(|h| to(&mut h.1));
        self.thumb.iter_mut().for_each(to);
        for p in &mut self.placed {
            for r in [&mut p.icon, &mut p.name, &mut p.uses, &mut p.says] {
                to(r);
            }
            p.go.iter_mut().chain(&mut p.end).for_each(to);
        }
        self.top = top;
        self.sheet = sheet;
        // In a very low window the buttons still are in it.
        let foot = (sheet.y + h).min(size.1.max(FOOT)) - FOOT;
        self.foot = rect(sheet.x, snap(foot), w, FOOT);
        let mut right = sheet.x + w - PAD.0;
        for (r, words) in [
            (&mut self.again, &self.words.again),
            (&mut self.done, &self.words.done),
        ] {
            let wide = ((m.bar)(words) + 28.0).ceil();
            right -= wide;
            *r = rect(right, self.foot.y + 13.0, wide, BUTTON);
            right -= 8.0;
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Part {
        let on = |r: Rect| r.contains(x, y);
        if on(self.done) {
            return Part::Button(Button::Done);
        }
        if on(self.again) && !self.looking {
            return Part::Button(Button::Again);
        }
        if on(self.foot) {
            return Part::Beside;
        }
        for (i, p) in self.placed.iter().enumerate() {
            if p.go.is_some_and(on) {
                return Part::Button(Button::Go(self.top + i));
            }
            if p.end.is_some_and(on) {
                return Part::Button(Button::End(self.top + i));
            }
        }
        Part::Beside
    }

    /// Shows others of the programs, if there is no room for all.
    pub fn scroll(&mut self, down: bool) {
        let more = self.top + self.placed.len() < self.rows.len();
        match down {
            true if more => self.top += 1,
            false => self.top = self.top.saturating_sub(1),
            _ => {}
        }
    }

    /// Returns what was pressed. Esc is the same as the button that ends it.
    pub fn key(&mut self, key: Key) -> Option<Button> {
        let all = self.buttons();
        let at = all.iter().position(|b| *b == self.focus).unwrap_or(0);
        match key {
            Key::Escape => return Some(Button::Done),
            Key::Press => return Some(self.focus),
            Key::Next => self.focus = all[(at + 1) % all.len()],
            Key::Before => self.focus = all[(at + all.len() - 1) % all.len()],
            Key::Up | Key::Down
                if all
                    .iter()
                    .all(|b| matches!(b, Button::Done | Button::Again)) =>
            {
                self.scroll(key == Key::Down);
                return None;
            }
            Key::Up => self.focus = all[at.saturating_sub(1)],
            Key::Down => self.focus = all[(at + 1).min(all.len() - 1)],
        }
        // What the keys are at is always there to see.
        if let Button::Go(i) | Button::End(i) = self.focus {
            if i < self.top {
                self.top = i;
            } else if i >= self.top + self.placed.len() {
                self.top = (i + 1).saturating_sub(self.placed.len().max(1));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(rows: usize) -> Holders {
        let words = Words {
            go: "Go to its window".into(),
            end: "Close".into(),
            done: "OK".into(),
            again: "Look again".into(),
        };
        let mut all = Holders::new("Who is using “a folder”?".into(), words);
        let row = |i: usize| Row {
            name: format!("Program {i}"),
            uses: "Uses “a.txt”".into(),
            go: i != 1,
            end: i.is_multiple_of(2),
            ..Row::default()
        };
        all.rows = (0..rows).map(row).collect();
        all.looking = false;
        all
    }

    fn arranged(mut list: Holders, size: (f32, f32)) -> Holders {
        let of = |s: &str| s.chars().count() as f32 * 7.0;
        let measure = Measure {
            title: &of,
            bar: &of,
            small: &of,
        };
        list.arrange(size, &measure, &|v| v.round());
        list
    }

    fn inside(r: Rect, of: Rect) -> bool {
        r.x >= of.x && r.y >= of.y && r.x + r.w <= of.x + of.w && r.y + r.h <= of.y + of.h
    }

    #[test]
    fn everything_has_its_place() {
        for size in [(900.0, 640.0), (500.0, 360.0), (380.0, 300.0)] {
            let mut l = list(8);
            l.notes = vec!["Windows does not say who is using some of it.".into()];
            let l = arranged(l, size);
            assert!(!l.placed.is_empty(), "{size:?}");
            for p in &l.placed {
                let mut buttons = Vec::new();
                buttons.extend(p.go);
                buttons.extend(p.end);
                for r in [p.icon, p.name, p.uses].iter().chain(&buttons) {
                    assert!(inside(*r, l.sheet) && r.y + r.h <= l.foot.y, "{size:?}");
                }
                for b in buttons {
                    let apart = b.y >= p.uses.y + p.uses.h || b.x >= p.uses.x + p.uses.w;
                    assert!(apart, "{size:?}");
                }
            }
            assert!(l.sheet.y + l.sheet.h <= size.1, "{size:?}");
            assert!(l.done.x + l.done.w < l.again.x);
            let thumb = l.thumb.filter(|_| l.placed.len() < 8);
            assert_eq!(thumb.is_some(), l.placed.len() < 8);
            assert!(thumb.is_none_or(|t| inside(t, l.sheet)), "{size:?}");
        }
    }

    #[test]
    fn a_click_is_for_the_program_that_is_there() {
        let mut l = arranged(list(8), (900.0, 420.0));
        assert!(l.placed.len() < 8);
        l.scroll(true);
        l.scroll(true);
        let l = arranged(l, (900.0, 420.0));
        assert_eq!(l.top, 2);
        assert!(l.thumb.unwrap().y > l.placed[0].icon.y);
        let (go, end) = (l.placed[0].go.unwrap(), l.placed[0].end.unwrap());
        assert_eq!(l.hit(go.x + 3.0, go.y + 3.0), Part::Button(Button::Go(2)));
        assert_eq!(
            l.hit(end.x + 3.0, end.y + 3.0),
            Part::Button(Button::End(2))
        );
        assert_eq!(l.hit(2.0, 2.0), Part::Beside);
    }

    #[test]
    fn keys_reach_every_button_and_show_it() {
        let mut l = arranged(list(8), (900.0, 420.0));
        let all = l.buttons();
        assert_eq!(l.focus, Button::Done);
        for _ in 0..all.len() {
            l.key(Key::Next);
            l = arranged(l, (900.0, 420.0));
            if let Button::Go(i) | Button::End(i) = l.focus {
                assert!((l.top..l.top + l.placed.len()).contains(&i));
            }
        }
        assert_eq!(l.focus, Button::Done);
        l.key(Key::Before);
        assert_eq!(l.key(Key::Press), Some(Button::Go(7)));
        assert_eq!(l.key(Key::Escape), Some(Button::Done));
    }

    #[test]
    fn what_is_gone_is_not_pressed() {
        let mut l = list(3);
        l.focus = Button::End(2);
        l.rows.truncate(1);
        l.renewed();
        assert_eq!(l.focus, Button::Done);
        l.looking = true;
        l.focus = Button::Again;
        l.renewed();
        assert_eq!(l.focus, Button::Done);
    }

    #[test]
    fn a_larger_window_shows_the_first_ones_again() {
        let mut l = list(8);
        l.top = 7;
        let l = arranged(l, (900.0, 2000.0));
        assert!(l.top == 0 && l.thumb.is_none());
    }
}
