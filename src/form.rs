//! The windows with options for compressing and extracting: what is in them, where it is, and what keys and clicks do there.
//! A few lines with choices, over the rest of the window, and two buttons.

use crate::field::Field;
use crate::grid::{Rect, bar_text, line_height};
use crate::settings::{Control, lines};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Name,
    Format,
    Strength,
    To,
    Own,
    Show,
}

/// One line of a form. The name is typed in `Form::field`.
pub struct Line {
    pub what: What,
    pub label: String,
    /// `Picker`, `Switch`, or a button without words for the name.
    pub control: Control,
    /// Said below it.
    pub note: String,
    pub usable: bool,
}

impl Line {
    pub fn new(what: What, label: &str, control: Control) -> Line {
        Line {
            what,
            label: label.into(),
            control,
            note: String::new(),
            usable: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Line(usize),
    /// The button that does it, or the one that does nothing.
    Button(bool),
}

/// What is at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Line(usize),
    /// In the list that is open.
    Entry(usize),
    Button(bool),
    /// Everything else, which does nothing.
    Beside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    /// Opens or closes a list.
    Open,
    Tab,
    TabBack,
    Enter,
    Space,
    Escape,
}

/// What a key or a click asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Nothing,
    /// Another choice was made here.
    Changed(What),
    /// It is over: does it, or not.
    Over(bool),
}

#[derive(Default)]
pub struct Placed {
    pub label: Rect,
    pub control: Rect,
    pub note: Vec<(String, Rect)>,
}

pub struct Form {
    pub title: String,
    pub lines: Vec<Line>,
    /// The words of the buttons: the one that does it, and the other one.
    pub buttons: [String; 2],
    pub focus: Focus,
    /// The choice that is marked in the list that is open.
    pub open: Option<usize>,
    /// The name, and what comes after it.
    pub field: Option<(Field, String)>,
    pub caret: bool,
    pub selecting: bool,
    /// Why it cannot be done like this.
    pub problem: Option<&'static str>,
    /// Where everything is, since the last time that it was arranged.
    size: (f32, f32),
    pub sheet: Rect,
    pub heading: Vec<(String, Rect)>,
    pub placed: Vec<Placed>,
    pub foot: Rect,
    pub answers: [Rect; 2],
}

const WIDEST: f32 = 460.0;
const PAD: (f32, f32) = (22.0, 18.0);
const TITLE_LINE: f32 = 24.0;
const CONTROL: f32 = 32.0;
const BETWEEN: f32 = 12.0;
const BUTTON: f32 = 32.0;
const FOOT: f32 = BUTTON + 26.0;
const SWITCH: (f32, f32) = (40.0, 20.0);
const LIST_PAD: f32 = 4.0;
const LIST_ROW: f32 = 30.0;

/// How wide words are in the three fonts of a form.
pub struct Measure<'a> {
    pub title: &'a dyn Fn(&str) -> f32,
    pub bar: &'a dyn Fn(&str) -> f32,
    pub small: &'a dyn Fn(&str) -> f32,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Form {
    pub fn new(title: String, lines: Vec<Line>, buttons: [&str; 2]) -> Form {
        Form {
            title,
            lines,
            buttons: buttons.map(str::to_owned),
            focus: Focus::Line(0),
            open: None,
            field: None,
            caret: true,
            selecting: false,
            problem: None,
            size: (0.0, 0.0),
            sheet: Rect::default(),
            heading: Vec::new(),
            placed: Vec::new(),
            foot: Rect::default(),
            answers: [Rect::default(); 2],
        }
    }

    pub fn line(&mut self, what: What) -> Option<&mut Line> {
        self.lines.iter_mut().find(|l| l.what == what)
    }

    /// Which choice is made in a list, or whether a switch is on.
    pub fn chosen(&self, what: What) -> usize {
        let line = self.lines.iter().find(|l| l.what == what);
        match line.map(|l| &l.control) {
            Some(Control::Picker { on, .. }) => *on,
            Some(Control::Switch(on)) => usize::from(*on),
            _ => 0,
        }
    }

    /// Whether the keys are for the name.
    pub fn typing(&self) -> bool {
        matches!(self.focus, Focus::Line(i) if self.lines[i].what == What::Name)
    }

    pub fn is_name(&self, part: Part) -> bool {
        matches!(part, Part::Line(i) if self.lines[i].what == What::Name)
    }

    /// Finds the places of everything in a window of this size. `snap` gives the next whole point of the screen.
    pub fn arrange(&mut self, size: (f32, f32), m: &Measure, snap: &dyn Fn(f32) -> f32) {
        self.size = size;
        let w = (size.0 - 28.0).min(WIDEST);
        let inner = w - 2.0 * PAD.0;
        let label = (bar_text() + 6.0).round();
        // First as if the corner was at 0.
        let mut y = PAD.1;
        self.heading.clear();
        for text in lines(&self.title, inner, m.title) {
            self.heading.push((text, rect(PAD.0, y, inner, TITLE_LINE)));
            y += TITLE_LINE;
        }
        self.placed.clear();
        for line in &self.lines {
            let mut p = Placed::default();
            y += BETWEEN;
            if let Control::Switch(_) = line.control {
                p.control = rect(PAD.0, y + (label - SWITCH.1) / 2.0, SWITCH.0, SWITCH.1);
                p.label = rect(PAD.0 + SWITCH.0 + 10.0, y, inner - SWITCH.0 - 10.0, label);
                y += label;
            } else {
                p.label = rect(PAD.0, y, inner, label);
                p.control = rect(PAD.0, y + label + 3.0, inner, CONTROL);
                y += label + 3.0 + CONTROL;
            }
            let note = match (line.what, self.problem) {
                (What::Name, Some(problem)) => problem,
                _ => line.note.as_str(),
            };
            if !note.is_empty() {
                y += 3.0;
            }
            for text in lines(note, inner, m.small) {
                p.note.push((text, rect(PAD.0, y, inner, line_height())));
                y += line_height();
            }
            self.placed.push(p);
        }
        let h = y + PAD.1 + FOOT;
        let sheet = rect(
            snap((size.0 - w) / 2.0),
            snap(((size.1 - h) / 2.0).max(0.0)),
            w,
            h,
        );
        let to = |r: &mut Rect| {
            r.x += sheet.x;
            r.y = snap(r.y + sheet.y);
        };
        self.heading.iter_mut().for_each(|h| to(&mut h.1));
        for p in &mut self.placed {
            to(&mut p.label);
            to(&mut p.control);
            p.note.iter_mut().for_each(|n| to(&mut n.1));
        }
        self.sheet = sheet;
        // In a very low window the buttons still are in it.
        let foot = (sheet.y + h).min(size.1.max(FOOT)) - FOOT;
        self.foot = rect(sheet.x, snap(foot), w, FOOT);
        let mut right = sheet.x + w - PAD.0;
        // The one that does nothing is at the right, as in the other questions.
        for n in [1, 0] {
            let wide = ((m.bar)(&self.buttons[n]) + 28.0).ceil();
            right -= wide;
            self.answers[n] = rect(right, self.foot.y + 13.0, wide, BUTTON);
            right -= 8.0;
        }
    }

    /// The choices of the list that is open: its place, and the places of all of them.
    pub fn list(&self) -> Option<(Rect, Vec<Rect>)> {
        self.open?;
        let Focus::Line(i) = self.focus else {
            return None;
        };
        let Control::Picker { words, .. } = &self.lines[i].control else {
            return None;
        };
        let r = self.placed.get(i)?.control;
        let h = words.len() as f32 * LIST_ROW + 2.0 * LIST_PAD;
        let below = r.y + r.h + 4.0;
        let y = match below + h > self.size.1 - 4.0 {
            true => (r.y - h - 4.0).max(0.0),
            false => below,
        };
        let row = |n: usize| {
            let y = y + LIST_PAD + n as f32 * LIST_ROW;
            rect(r.x + LIST_PAD, y, r.w - 2.0 * LIST_PAD, LIST_ROW)
        };
        Some((rect(r.x, y, r.w, h), (0..words.len()).map(row).collect()))
    }

    pub fn hit(&self, x: f32, y: f32) -> Part {
        if let Some((list, entries)) = self.list()
            && list.contains(x, y)
        {
            let on = entries.iter().position(|r| r.contains(x, y));
            return on.map_or(Part::Beside, Part::Entry);
        }
        if let Some(n) = self.answers.iter().position(|r| r.contains(x, y)) {
            return Part::Button(n == 0);
        }
        if self.foot.contains(x, y) {
            return Part::Beside;
        }
        let on = |(p, l): (&Placed, &Line)| {
            let words = matches!(l.control, Control::Switch(_)) && p.label.contains(x, y);
            l.usable && (p.control.contains(x, y) || words)
        };
        let line = self.placed.iter().zip(&self.lines).position(on);
        line.map_or(Part::Beside, Part::Line)
    }

    fn choose(&mut self, i: usize, n: usize) -> Ask {
        let line = &mut self.lines[i];
        match &mut line.control {
            Control::Picker { on, .. } if *on != n => *on = n,
            _ => return Ask::Nothing,
        }
        Ask::Changed(line.what)
    }

    /// A click, or a key that does the same.
    pub fn press(&mut self, part: Part) -> Ask {
        let was = self.open.take();
        match part {
            Part::Entry(n) => match self.focus {
                Focus::Line(i) => self.choose(i, n),
                _ => Ask::Nothing,
            },
            Part::Button(true) if self.problem.is_some() => Ask::Nothing,
            Part::Button(yes) => Ask::Over(yes),
            Part::Beside => Ask::Nothing,
            Part::Line(i) => {
                let same = self.focus == Focus::Line(i);
                self.focus = Focus::Line(i);
                let line = &mut self.lines[i];
                match &mut line.control {
                    Control::Switch(on) => {
                        *on = !*on;
                        Ask::Changed(line.what)
                    }
                    // Again on the same one closes its list.
                    Control::Picker { on, .. } if was.is_none() || !same => {
                        self.open = Some(*on);
                        Ask::Nothing
                    }
                    _ => Ask::Nothing,
                }
            }
        }
    }

    fn step(&mut self, back: bool) {
        let lines = (0..self.lines.len()).filter(|&i| self.lines[i].usable);
        let mut stops: Vec<Focus> = lines.map(Focus::Line).collect();
        if self.problem.is_none() {
            stops.push(Focus::Button(true));
        }
        stops.push(Focus::Button(false));
        let at = stops.iter().position(|&s| s == self.focus).unwrap_or(0);
        let by = if back { stops.len() - 1 } else { 1 };
        self.focus = stops[(at + by) % stops.len()];
    }

    pub fn key(&mut self, key: Key) -> Ask {
        let choices = match self.focus {
            Focus::Line(i) => match &self.lines[i].control {
                Control::Picker { words, on } => Some((i, words.len(), *on)),
                _ => None,
            },
            _ => None,
        };
        let next = |n: usize, all: usize| match key {
            Key::Up => n.saturating_sub(1),
            _ => (n + 1).min(all - 1),
        };
        if let (Some(marked), Some((i, all, _))) = (self.open, choices) {
            match key {
                Key::Up | Key::Down => self.open = Some(next(marked, all)),
                Key::Enter | Key::Space => {
                    self.open = None;
                    return self.choose(i, marked);
                }
                Key::Escape | Key::Open => self.open = None,
                Key::Tab | Key::TabBack => {
                    self.open = None;
                    self.step(key == Key::TabBack);
                    return self.choose(i, marked);
                }
            }
            return Ask::Nothing;
        }
        match (key, self.focus) {
            (Key::Tab | Key::TabBack, _) => self.step(key == Key::TabBack),
            (Key::Escape, _) => return Ask::Over(false),
            (Key::Up | Key::Down, Focus::Line(_)) => {
                if let Some((i, all, on)) = choices {
                    return self.choose(i, next(on, all));
                }
            }
            (Key::Open, Focus::Line(_)) => self.open = choices.map(|c| c.2),
            (Key::Space, Focus::Line(i)) => return self.press(Part::Line(i)),
            (Key::Enter | Key::Space, Focus::Button(yes)) => return self.press(Part::Button(yes)),
            // As in Windows, Enter is for the main button wherever the keys are.
            (Key::Enter, Focus::Line(_)) => return self.press(Part::Button(true)),
            (Key::Up | Key::Down | Key::Open, Focus::Button(_)) => {}
        }
        Ask::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(words: &[&str]) -> Control {
        Control::Picker {
            words: words.iter().map(|w| w.to_string()).collect(),
            on: 0,
        }
    }

    fn form() -> Form {
        let name = Control::Button {
            word: String::new(),
            usable: true,
        };
        let lines = vec![
            Line::new(What::Name, "Name", name),
            Line::new(What::Format, "Format", picker(&["ZIP", "7z", "TAR"])),
            Line::new(
                What::Strength,
                "Compression",
                picker(&["Fastest", "Normal"]),
            ),
            Line::new(What::Show, "Show", Control::Switch(true)),
        ];
        Form::new("Compress".into(), lines, ["Compress", "Cancel"])
    }

    fn arranged(mut f: Form, size: (f32, f32)) -> Form {
        let wide = |s: &str| s.chars().count() as f32 * 7.0;
        let m = Measure {
            title: &wide,
            bar: &wide,
            small: &wide,
        };
        f.arrange(size, &m, &f32::round);
        f
    }

    #[test]
    fn everything_has_its_own_place() {
        let f = arranged(form(), (900.0, 640.0));
        let mut last = f.heading[0].1.y;
        for p in &f.placed {
            assert!(p.label.y > last && p.control.y >= p.label.y);
            last = p.control.y;
        }
        assert!(last < f.foot.y);
        assert!(f.answers[0].x < f.answers[1].x);
        for (i, p) in f.placed.iter().enumerate() {
            assert_eq!(f.hit(p.control.x + 5.0, p.control.y + 5.0), Part::Line(i));
        }
        // The words beside a switch are for it as well.
        let words = f.placed[3].label;
        assert_eq!(f.hit(words.x + 5.0, words.y + 5.0), Part::Line(3));
        assert_eq!(f.hit(1.0, 1.0), Part::Beside);
        let low = arranged(form(), (500.0, 200.0));
        assert!(low.answers[0].y + BUTTON <= 200.0);
    }

    #[test]
    fn keys_go_from_one_to_the_next() {
        let mut f = form();
        f.lines[2].usable = false;
        assert!(f.typing());
        let mut seen = Vec::new();
        for _ in 0..5 {
            f.key(Key::Tab);
            seen.push(f.focus);
        }
        let expected = [
            Focus::Line(1),
            Focus::Line(3),
            Focus::Button(true),
            Focus::Button(false),
            Focus::Line(0),
        ];
        assert_eq!(seen, expected);
        f.key(Key::TabBack);
        assert_eq!(f.focus, Focus::Button(false));
        assert_eq!(f.key(Key::Enter), Ask::Over(false));
    }

    #[test]
    fn a_choice_is_made_with_or_without_its_list() {
        let mut f = arranged(form(), (900.0, 640.0));
        f.key(Key::Tab);
        assert_eq!(f.key(Key::Down), Ask::Changed(What::Format));
        assert_eq!(f.chosen(What::Format), 1);
        assert_eq!(f.key(Key::Space), Ask::Nothing);
        assert_eq!(f.open, Some(1));
        f.key(Key::Down);
        f.key(Key::Down);
        // Esc only closes the list, and what was marked does not count.
        assert_eq!(f.key(Key::Escape), Ask::Nothing);
        assert_eq!((f.open, f.chosen(What::Format)), (None, 1));
        assert_eq!(f.press(Part::Line(1)), Ask::Nothing);
        let (_, entries) = f.list().unwrap();
        let part = f.hit(entries[2].x + 5.0, entries[2].y + 5.0);
        assert_eq!(part, Part::Entry(2));
        assert_eq!(f.press(part), Ask::Changed(What::Format));
        assert_eq!((f.open, f.chosen(What::Format)), (None, 2));
        // A click beside an open list closes it and does nothing else.
        f.press(Part::Line(1));
        assert_eq!(f.press(Part::Beside), Ask::Nothing);
        assert_eq!(f.open, None);
        assert_eq!(f.key(Key::Escape), Ask::Over(false));
    }

    #[test]
    fn with_a_wrong_name_it_cannot_be_done() {
        let mut f = form();
        assert_eq!(f.key(Key::Enter), Ask::Over(true));
        f.problem = Some("no");
        assert_eq!(f.key(Key::Enter), Ask::Nothing);
        assert_eq!(f.press(Part::Button(true)), Ask::Nothing);
        f.key(Key::TabBack);
        f.key(Key::TabBack);
        assert_eq!(f.focus, Focus::Line(3), "its button is left out");
        assert_eq!(f.press(Part::Button(false)), Ask::Over(false));
    }
}
