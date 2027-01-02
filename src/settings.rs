//! The window for the settings: its pages, where everything is in it, and what the keys do. What the rows are
//! about and what happens with them is in `win/settings.rs`.

use crate::frame::rect;
use crate::grid::{self, Rect, bar_text, grown, line_height};
use crate::in_place::Switch;
use crate::number::Number;

pub const SIZE: (f32, f32) = (740.0, 520.0);
pub const TITLE: f32 = 36.0;
/// The cross that closes it.
pub const CROSS: f32 = 46.0;
const LEAST_NAV: f32 = 190.0;
const NAV_ROW: f32 = 30.0;
const NAV_PAD: (f32, f32) = (6.0, 8.0);
/// Where the word of a page starts, and what is free after it.
pub const NAV_WORD: f32 = 40.0;
const NAV_AFTER: f32 = 14.0;
const PAGE_PAD: (f32, f32) = (24.0, 18.0);
const PAGE_END: f32 = 28.0;
const HEADING: f32 = 34.0;
/// Above a heading between rows, and below it.
const HEAD_ABOVE: f32 = 18.0;
const HEAD_BELOW: f32 = 6.0;
const ROW_PAD: f32 = 11.0;
const LEAST_ROW: f32 = 54.0;
/// The same in a list that can be put in order, which is longer.
const LISTED: (f32, f32) = (5.0, 38.0);
/// Before the words in such a list, for the dots that say that it can be dragged.
pub const GRIP: f32 = 20.0;
/// The mouse has to go so far before something is dragged.
const DRAG_FROM: f32 = 4.0;
/// So close to the ends of the page it moves while something is dragged, and so far each time.
const DRAG_EDGE: f32 = 28.0;
const DRAG_STEP: f32 = 9.0;
/// Between the words of a row and its control: beside each other, and below each other.
const BESIDE: f32 = 20.0;
const BELOW: f32 = 8.0;
/// Text of explanations is not wider than this, because long lines are hard to read.
const WIDEST: f32 = 400.0;
const PART_PAD: f32 = 12.0;
const PARTS: f32 = 30.0;
const SWATCH: f32 = 26.0;
const SWATCH_GAP: f32 = 6.0;
pub const SWITCH: (f32, f32) = (40.0, 20.0);
/// The buttons that move something up and down.
const STEP: f32 = 28.0;
const STEP_GAP: f32 = 10.0;
pub const PICKER: f32 = 32.0;
/// The slider for a size, how far the middle of its knob stays from the ends, and the field beside it.
const SLIDER: f32 = 150.0;
const KNOB: f32 = 8.0;
const SLIDER_GAP: f32 = 12.0;
const NUMBER: f32 = 56.0;
/// Beside the word in a picker, and for its arrow.
pub const PICKER_PAD: f32 = 10.0;
pub const PICKER_ARROW: f32 = 22.0;
/// Cards: how wide they are at least, the room between them, and in them above, between and below what they show.
const CARD: f32 = 112.0;
const CARD_GAP: f32 = 8.0;
pub const CARD_TOP: f32 = 12.0;
const CARD_WORDS: f32 = 8.0;
const CARD_END: f32 = 9.0;
/// How wide folders are in them.
pub const FOLDER: f32 = 58.0;
const LIST_PAD: f32 = 4.0;
const LIST_ROW: f32 = 30.0;
/// Before the words in an open picker, for the check mark.
pub const LIST_WORD: f32 = 34.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Look,
    Files,
    Order,
    Start,
    Windows,
    Menu,
    Mouse,
}

pub const PAGES: [Page; 7] = [
    Page::Look,
    Page::Files,
    Page::Order,
    Page::Start,
    Page::Windows,
    Page::Menu,
    Page::Mouse,
];

/// What a row is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Theme,
    Accent,
    Text,
    Movement,
    Tempo,
    Language,
    Lines,
    /// How large pictures are in all folders, in the list or in the grid.
    Pictures(bool),
    /// Between items.
    Space,
    /// Whether folders are counted.
    Weigh,
    Hidden,
    /// Whether those are one line among the largest things while they are not shown.
    HiddenLine,
    /// How folders are drawn, and the icons of places.
    Folders,
    Places,
    List,
    OrderBy,
    Direction,
    Dirs,
    Group,
    /// Folders give up what they have of their own.
    Reset,
    Start,
    Recent,
    /// How many programs are shown directly in the right-click menu, and one of them by its place in the list.
    Directly,
    Program(usize),
    /// Which list of the right-click menus is on the page, one of its rows by its place, and how it was to begin with.
    MenuOf,
    MenuRow(usize),
    MenuUsual,
    /// Being used in place of Windows Explorer, and that by this copy of the program and not by another.
    InPlace(Switch),
    ThisCopy,
    Wheel,
    Preview,
    /// Below the largest things in a folder.
    Bars,
    /// The boxes for selecting.
    Ticks,
}

/// What is shown in cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Samples {
    Folders,
    Places,
}

impl Samples {
    pub fn height(self) -> f32 {
        match self {
            Samples::Folders => (FOLDER * 40.0 / 48.0).round() + 5.0,
            Samples::Places => 20.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// All choices beside each other. If `wide`, they are below the words and fill the row.
    Parts {
        words: Vec<String>,
        on: usize,
        wide: bool,
    },
    /// One choice, and the others when it is opened.
    Picker {
        words: Vec<String>,
        on: usize,
    },
    Swatches {
        colours: Vec<u32>,
        on: usize,
    },
    /// Choices with a picture of what they do, below the words of the row.
    Cards {
        words: Vec<String>,
        on: usize,
        show: Samples,
    },
    Switch(bool),
    /// A switch that is off and cannot be used now. The row says why.
    NoSwitch,
    /// Something in a list that can be turned on. Its choices are moving it up, moving it down, and the switch.
    /// Nothing instead of whether it is on: it always is.
    Ordered {
        on: Option<bool>,
        up: bool,
        down: bool,
    },
    Button {
        word: String,
        usable: bool,
    },
    /// How large pictures are, with a slider and a field. Its choice is the size.
    Size {
        list: bool,
        size: u32,
        /// While it is being typed.
        typed: Option<Number>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub what: What,
    /// The heading above it, if something new starts here.
    pub head: String,
    pub title: String,
    /// An explanation. Empty if there is none.
    pub text: String,
    pub control: Control,
}

/// A row with all its places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    pub all: Rect,
    pub head: Rect,
    /// The name, on more than one line if need be.
    pub title: Vec<(String, Rect)>,
    pub text: Vec<(String, Rect)>,
    pub control: Rect,
    /// Of choices that can be seen.
    pub parts: Vec<Rect>,
    /// What is said in cards.
    pub words: Vec<(String, Rect)>,
}

/// How wide words are, in the size of what is pressed and in that of explanations.
pub struct Measure<'a> {
    pub bar: &'a dyn Fn(&str) -> f32,
    pub small: &'a dyn Fn(&str) -> f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Title,
    Close,
    Page(Page),
    /// The control of a row, and which of its choices.
    Row(usize, usize),
    /// A row that can be dragged, beside its control.
    Grip(usize),
    /// One of the choices of the picker that is open.
    Entry(usize),
}

/// What the keys are at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Pages,
    Row(usize),
}

/// An open picker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    pub row: usize,
    /// The one below the mouse or chosen with the keys.
    pub chosen: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    Tab,
    TabBack,
    /// Enter or the space bar.
    Press,
    Escape,
    Digit(u8),
    Back,
}

/// What a key or a click asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Nothing,
    Close,
    /// A choice in a row, or 0 for a switch or a button. For a size it is the size.
    Take(What, usize),
    /// A row of a list goes to another place in it.
    Move(What, usize),
}

/// A row that is being dragged to another place in its list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub row: usize,
    from: f32,
    /// Where the mouse is, once it has gone far enough.
    at: Option<f32>,
}

#[derive(Default)]
pub struct Window {
    pub page: Page,
    pub focus: Focus,
    pub open: Option<Open>,
    /// A size that is being typed.
    pub typed: Option<(What, Number)>,
    pub scroll: f32,
    pub drag: Option<Drag>,
    /// Which of the lists is on the page about the right-click menu.
    pub list: usize,
    pub size: (f32, f32),
    pub rows: Vec<Row>,
    /// Said above the rows.
    pub intro: String,
    pub nav: f32,
    /// How high the page is, with what is not on screen.
    height: f32,
    pub heading: Rect,
    pub said: Vec<(String, Rect)>,
    pub placed: Vec<Placed>,
}

/// Splits words over lines that are at most so wide.
pub(crate) fn lines(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let longer = out.last().map(|l| format!("{l} {word}"));
        match longer {
            Some(l) if measure(&l) <= width => *out.last_mut().unwrap() = l,
            _ => out.push(word.into()),
        }
    }
    out
}

/// Where the middle of the knob is on the slider for a size.
pub fn knob(slider: Rect, list: bool, size: u32) -> f32 {
    slider.x + KNOB + grid::part_of_slider(list, size) * (slider.w - 2.0 * KNOB)
}

impl Control {
    fn wide(&self) -> bool {
        matches!(
            self,
            Control::Parts { wide: true, .. } | Control::Cards { .. }
        )
    }

    fn count(&self) -> usize {
        match self {
            Control::Parts { words, .. }
            | Control::Cards { words, .. }
            | Control::Picker { words, .. } => words.len(),
            Control::Swatches { colours, .. } => colours.len(),
            _ => 1,
        }
    }

    /// The choice that is made. Nothing for a switch or a button.
    fn on(&self) -> Option<usize> {
        match self {
            Control::Parts { on, .. }
            | Control::Cards { on, .. }
            | Control::Picker { on, .. }
            | Control::Swatches { on, .. } => Some(*on),
            _ => None,
        }
    }

    fn usable(&self) -> bool {
        !matches!(
            self,
            Control::Button { usable: false, .. } | Control::NoSwitch
        )
    }

    /// The size, and how wide each part of it is.
    fn size(&self, m: &Measure) -> (f32, f32, Vec<f32>) {
        let word = |w: &String| (m.bar)(w).ceil();
        match self {
            Control::Parts { words, wide, .. } => {
                let pad = if *wide { 4.0 } else { PART_PAD };
                let parts: Vec<f32> = words.iter().map(|w| word(w) + 2.0 * pad).collect();
                (parts.iter().sum(), PARTS, parts)
            }
            Control::Picker { words, .. } => {
                let most = words.iter().map(word).fold(0.0, f32::max);
                (most + 2.0 * PICKER_PAD + PICKER_ARROW, PICKER, vec![])
            }
            Control::Swatches { colours, .. } => {
                let n = colours.len() as f32;
                (n * (SWATCH + SWATCH_GAP) - SWATCH_GAP, SWATCH, vec![])
            }
            // They take all the room there is.
            Control::Cards { .. } => (0.0, 0.0, vec![]),
            Control::Switch(_) | Control::NoSwitch => (SWITCH.0, SWITCH.1, vec![]),
            Control::Ordered { .. } => (2.0 * STEP + STEP_GAP + SWITCH.0, STEP, vec![]),
            Control::Size { .. } => (SLIDER + SLIDER_GAP + NUMBER, PICKER, vec![]),
            Control::Button { word: w, .. } => (word(w) + 28.0, PICKER, vec![]),
        }
    }
}

/// Cards from the corner of their control, and the lines of what is said in them.
fn cards(
    words: &[String],
    show: Samples,
    width: f32,
    m: &Measure,
) -> (Vec<Rect>, Vec<(String, Rect)>) {
    let many = ((width + CARD_GAP) / (CARD + CARD_GAP)).floor().max(1.0) as usize;
    let many = many.min(words.len().max(1));
    let w = (width + CARD_GAP) / many as f32 - CARD_GAP;
    let line = (bar_text() + 5.0).round();
    let said: Vec<_> = words.iter().map(|t| lines(t, w - 12.0, m.bar)).collect();
    let (mut out, mut texts, mut y) = (Vec::new(), Vec::new(), 0.0);
    for row in said.chunks(many) {
        let most = row.iter().map(Vec::len).max().unwrap_or(0);
        let top = CARD_TOP + show.height() + CARD_WORDS;
        let h = top + most as f32 * line + CARD_END;
        for (i, said) in row.iter().enumerate() {
            let x = i as f32 * (w + CARD_GAP);
            let (left, right) = (x.round(), (x + w).round());
            out.push(rect(left, y, right - left, h));
            for (n, text) in said.iter().enumerate() {
                let r = rect(left, y + top + n as f32 * line, right - left, line);
                texts.push((text.clone(), r));
            }
        }
        y += h + CARD_GAP;
    }
    (out, texts)
}

impl Window {
    /// Takes the rows as they are now. The keys stay with the one they are at, also when there are others above it.
    pub fn take_rows(&mut self, mut rows: Vec<Row>) {
        if let Some((what, number)) = &self.typed {
            for row in rows.iter_mut().filter(|r| r.what == *what) {
                if let Control::Size { typed, .. } = &mut row.control {
                    *typed = Some(number.clone());
                }
            }
        }
        if let Focus::Row(i) = self.focus {
            let was = self.rows.get(i).map(|r| r.what);
            let same = |r: &Row| Some(r.what) == was;
            // In a list that was ordered anew, the place counts: see `moved`.
            let program = matches!(was, Some(What::Program(_) | What::MenuRow(_)));
            if !program && !rows.get(i).is_some_and(same) {
                self.focus = rows.iter().position(same).map_or(Focus::Pages, Focus::Row);
            }
        }
        self.rows = rows;
    }

    /// Finds the places of everything on the page, from the corner of the window.
    pub fn arrange(&mut self, pages: &[&str], m: &Measure) {
        let widest = pages.iter().map(|p| (m.bar)(p).ceil()).fold(0.0, f32::max);
        self.nav = (NAV_PAD.0 * 2.0 + NAV_WORD + widest + NAV_AFTER).max(LEAST_NAV);
        let x = self.nav + PAGE_PAD.0;
        let w = (self.size.0 - x - PAGE_PAD.0).max(120.0);
        let big = bar_text() * 1.4;
        let mut y = PAGE_PAD.1;
        self.heading = rect(x, y, w, HEADING - 10.0);
        y += HEADING;
        self.said.clear();
        for line in lines(&self.intro, w, m.bar) {
            self.said.push((line, rect(x, y, w, big)));
            y += big;
        }
        if !self.said.is_empty() {
            y += 14.0;
        }
        self.placed.clear();
        for row in &self.rows {
            let mut head = Rect::default();
            if !row.head.is_empty() {
                head = rect(x, y + HEAD_ABOVE, w, big);
                y += HEAD_ABOVE + big + HEAD_BELOW;
            }
            let (cw, mut ch, parts) = row.control.size(m);
            let (mut shown, mut said) = (Vec::new(), Vec::new());
            if let Control::Cards { words, show, .. } = &row.control {
                (shown, said) = cards(words, *show, w, m);
                ch = shown.last().map_or(0.0, |r| r.y + r.h);
            }
            let wide = row.control.wide();
            let listed = matches!(row.control, Control::Ordered { .. });
            let (pad, least) = if listed { LISTED } else { (ROW_PAD, LEAST_ROW) };
            let start = if listed { x + GRIP } else { x };
            let room = if wide {
                w
            } else {
                w - cw - BESIDE - (start - x)
            };
            let title_height = (bar_text() + 5.0).round();
            let title = lines(&row.title, room, m.bar);
            let below_title = title.len() as f32 * title_height;
            let text = lines(&row.text, room.min(WIDEST + 30.0 * grown()), m.small);
            let words = below_title + text.len() as f32 * line_height();
            let inner = if wide {
                words + BELOW + ch
            } else {
                words.max(ch)
            };
            let h = (inner + 2.0 * pad).max(least).ceil();
            let top = if wide {
                y + ROW_PAD
            } else {
                y + (h - words) / 2.0
            };
            let control = if wide {
                rect(x, top + words + BELOW, w, ch)
            } else {
                rect(x + w - cw, y + (h - ch) / 2.0, cw, ch)
            };
            let there = |r: Rect| Rect {
                x: r.x + control.x,
                y: r.y + control.y,
                ..r
            };
            let places = match &row.control {
                Control::Cards { .. } => shown.into_iter().map(there).collect(),
                Control::Swatches { colours, .. } => (0..colours.len())
                    .map(|i| {
                        let left = control.x + i as f32 * (SWATCH + SWATCH_GAP);
                        rect(left, control.y, SWATCH, SWATCH)
                    })
                    .collect(),
                Control::Parts { .. } => {
                    // What is left over is shared.
                    let more = (control.w - cw) / parts.len() as f32;
                    let mut left = control.x;
                    let ends = parts.iter().map(|part| {
                        let start = left;
                        left += part + more;
                        (start.round(), left.round())
                    });
                    ends.map(|(a, b)| rect(a, control.y, b - a, ch)).collect()
                }
                Control::Ordered { .. } => vec![
                    rect(control.x, control.y, STEP, STEP),
                    rect(control.x + STEP, control.y, STEP, STEP),
                    rect(
                        control.x + control.w - SWITCH.0,
                        control.y + (STEP - SWITCH.1) / 2.0,
                        SWITCH.0,
                        SWITCH.1,
                    ),
                ],
                Control::Size { .. } => vec![
                    rect(control.x, control.y, SLIDER, ch),
                    rect(control.x + control.w - NUMBER, control.y, NUMBER, ch),
                ],
                _ => vec![control],
            };
            self.placed.push(Placed {
                all: rect(x, y, w, h),
                head,
                title: (title.into_iter().enumerate())
                    .map(|(i, l)| {
                        (
                            l,
                            rect(start, top + i as f32 * title_height, room, title_height),
                        )
                    })
                    .collect(),
                text: (text.into_iter().enumerate())
                    .map(|(i, l)| {
                        let below = top + below_title + i as f32 * line_height();
                        (l, rect(start, below, room, line_height()))
                    })
                    .collect(),
                control,
                parts: places,
                words: said.into_iter().map(|(l, r)| (l, there(r))).collect(),
            });
            y += h;
        }
        self.height = y + PAGE_END;
        self.scroll = self.scroll.clamp(0.0, self.most());
    }

    /// Where the page is seen.
    pub fn view(&self) -> Rect {
        let (w, h) = self.size;
        rect(self.nav, TITLE, w - self.nav, h - TITLE)
    }

    fn most(&self) -> f32 {
        (self.height - self.view().h).max(0.0)
    }

    pub fn scroll_by(&mut self, by: f32) {
        self.scroll = (self.scroll + by).clamp(0.0, self.most());
        self.open = None;
    }

    /// Something on the page, where it is seen now.
    pub fn seen(&self, r: Rect) -> Rect {
        Rect {
            y: r.y + TITLE - self.scroll,
            ..r
        }
    }

    /// The part of the edge that says where the page is, if not all of it can be seen.
    pub fn thumb(&self) -> Option<Rect> {
        let v = self.view();
        (self.most() > 0.0).then(|| {
            let h = (v.h * v.h / self.height).max(24.0);
            let y = v.y + (v.h - h) * self.scroll / self.most();
            rect(v.x + v.w - 9.0, y, 6.0, h)
        })
    }

    pub fn nav_row(&self, page: Page) -> Rect {
        let i = PAGES.iter().position(|&p| p == page).unwrap_or(0) as f32;
        let (x, y) = NAV_PAD;
        rect(x, TITLE + y + i * NAV_ROW, self.nav - 2.0 * x, NAV_ROW)
    }

    pub fn cross(&self) -> Rect {
        rect(self.size.0 - CROSS, 0.0, CROSS, TITLE)
    }

    /// The choices of the open picker: below it, or above if there is no room.
    pub fn list(&self) -> Option<Rect> {
        let open = self.open?;
        let r = self.seen(self.placed.get(open.row)?.control);
        let n = self.rows.get(open.row)?.control.count() as f32;
        let w = r.w + LIST_WORD - PICKER_PAD;
        let h = n * LIST_ROW + 2.0 * LIST_PAD;
        let below = r.y + r.h + 4.0;
        let y = if below + h > self.size.1 - 4.0 {
            (r.y - h - 4.0).max(TITLE)
        } else {
            below
        };
        Some(rect(r.x + r.w - w, y, w, h))
    }

    pub fn entry(&self, i: usize) -> Rect {
        let l = self.list().unwrap_or_default();
        let y = l.y + LIST_PAD + i as f32 * LIST_ROW;
        rect(l.x + LIST_PAD, y, l.w - 2.0 * LIST_PAD, LIST_ROW)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let (Some(open), Some(list)) = (self.open, self.list())
            && list.contains(x, y)
        {
            let n = self.rows[open.row].control.count();
            return (0..n)
                .find(|&i| self.entry(i).contains(x, y))
                .map(Hit::Entry);
        }
        if self.cross().contains(x, y) {
            return Some(Hit::Close);
        }
        if y < TITLE {
            return Some(Hit::Title);
        }
        if let Some(&page) = PAGES.iter().find(|&&p| self.nav_row(p).contains(x, y)) {
            return Some(Hit::Page(page));
        }
        if !self.view().contains(x, y) {
            return None;
        }
        self.placed.iter().enumerate().find_map(|(i, p)| {
            let control = &self.rows[i].control;
            if let Some(part) = p.parts.iter().position(|&r| self.seen(r).contains(x, y)) {
                return control.usable().then_some(Hit::Row(i, part));
            }
            let listed = matches!(control, Control::Ordered { .. });
            (listed && self.seen(p.all).contains(x, y)).then_some(Hit::Grip(i))
        })
    }

    // Dragging --------------------------------------------------------------

    /// The rows of the list that one is in.
    fn list_of(&self, row: usize) -> std::ops::Range<usize> {
        let listed = |r: &Row| matches!(r.control, Control::Ordered { .. });
        let before = self.rows[..row].iter().rev().take_while(|r| listed(r));
        let after = self.rows[row..].iter().take_while(|r| listed(r));
        row - before.count()..row + after.count()
    }

    pub fn drag_starts(&mut self, row: usize, y: f32) {
        self.focus = Focus::Row(row);
        self.drag = Some(Drag {
            row,
            from: y,
            at: None,
        });
    }

    /// The mouse is somewhere else. Returns whether something is being dragged.
    pub fn drag_goes(&mut self, y: f32) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        if drag.at.is_some() || (y - drag.from).abs() >= DRAG_FROM {
            drag.at = Some(y);
        }
        drag.at.is_some()
    }

    /// Moves the page on when the mouse rests near one of its ends. Returns whether it did.
    pub fn drag_scrolls(&mut self) -> bool {
        let Some(y) = self.drag.and_then(|d| d.at) else {
            return false;
        };
        let (v, was) = (self.view(), self.scroll);
        if y < v.y + DRAG_EDGE {
            self.scroll_by(-DRAG_STEP);
        } else if y > v.y + v.h - DRAG_EDGE {
            self.scroll_by(DRAG_STEP);
        }
        self.scroll != was
    }

    /// Before which row of the page it would go, and where the line is that says so.
    fn gap(&self) -> Option<(usize, f32)> {
        let drag = self.drag?;
        let (y, list) = (drag.at? - TITLE + self.scroll, self.list_of(drag.row));
        let below = |i: &usize| {
            self.placed
                .get(*i)
                .is_some_and(|p| y >= p.all.y + p.all.h / 2.0)
        };
        let gap = list.start + list.clone().take_while(below).count();
        let line = match self.placed.get(gap).filter(|_| gap < list.end) {
            Some(p) => p.all.y,
            None => {
                let last = self.placed.get(gap.checked_sub(1)?)?.all;
                last.y + last.h
            }
        };
        Some((gap, line))
    }

    /// The line that shows where it would go. None where it would stay.
    pub fn drop_line(&self) -> Option<Rect> {
        let (gap, y) = self.gap()?;
        let row = self.drag?.row;
        let all = self.placed.get(row)?.all;
        let stays = gap == row || gap == row + 1;
        (!stays).then(|| self.seen(rect(all.x, y - 1.0, all.w, 2.0)))
    }

    /// The button went up, or `drop` is false and everything stays as it was.
    pub fn drag_ends(&mut self, drop: bool) -> Ask {
        let gap = self.gap();
        let (Some(drag), Some((gap, _)), true) = (self.drag.take(), gap, drop) else {
            return Ask::Nothing;
        };
        let to = if gap > drag.row { gap - 1 } else { gap };
        match to == drag.row {
            true => Ask::Nothing,
            false => Ask::Move(self.rows[drag.row].what, to - self.list_of(drag.row).start),
        }
    }

    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.scroll = 0.0;
        }
        (self.open, self.typed, self.drag) = (None, None, None);
        self.focus = Focus::Pages;
    }

    /// The size at a place on the slider of a row.
    pub fn slide(&self, row: usize, x: f32) -> Ask {
        let (Some(r), Some(p)) = (self.rows.get(row), self.placed.get(row)) else {
            return Ask::Nothing;
        };
        let Control::Size { list, .. } = r.control else {
            return Ask::Nothing;
        };
        let s = p.parts[0];
        let part = (x - s.x - KNOB) / (s.w - 2.0 * KNOB);
        Ask::Take(r.what, grid::size_at(list, part) as usize)
    }

    pub fn is_slider(&self, row: usize) -> bool {
        let row = self.rows.get(row).map(|r| &r.control);
        matches!(row, Some(Control::Size { .. }))
    }

    /// Takes what was typed, when the keys go elsewhere.
    pub fn typing_ends(&mut self) -> Ask {
        match self.typed.take() {
            Some((what, number)) => match number.typed() {
                Some(size) => Ask::Take(what, size as usize),
                None => Ask::Nothing,
            },
            None => Ask::Nothing,
        }
    }

    pub fn click(&mut self, hit: Option<Hit>) -> Ask {
        let open = self.open.take();
        match hit {
            Some(Hit::Close) => return Ask::Close,
            Some(Hit::Page(page)) => self.go(page),
            Some(Hit::Entry(i)) => {
                if let Some(open) = open {
                    return Ask::Take(self.rows[open.row].what, i);
                }
            }
            Some(Hit::Row(row, part)) => {
                self.focus = Focus::Row(row);
                // A second click on the picker closes it.
                return match self.press(row, part) {
                    Ask::Nothing if open.is_some_and(|o| o.row == row) => {
                        self.open = None;
                        Ask::Nothing
                    }
                    ask => ask,
                };
            }
            _ => {}
        }
        Ask::Nothing
    }

    fn press(&mut self, row: usize, part: usize) -> Ask {
        let r = &self.rows[row];
        match &r.control {
            Control::Picker { on, .. } => {
                self.open = Some(Open { row, chosen: *on });
                Ask::Nothing
            }
            Control::Button { usable: false, .. } | Control::NoSwitch => Ask::Nothing,
            // The slider follows the mouse by itself.
            Control::Size { .. } if part == 0 => Ask::Nothing,
            Control::Size { size, .. } => {
                self.typed = Some((r.what, Number::new(*size)));
                Ask::Nothing
            }
            Control::Ordered { up: false, .. } if part == 0 => Ask::Nothing,
            Control::Ordered { down: false, .. } if part == 1 => Ask::Nothing,
            Control::Ordered { on: None, .. } if part == 2 => Ask::Nothing,
            _ => Ask::Take(r.what, part),
        }
    }

    pub fn key(&mut self, key: Key) -> Ask {
        if let Some(open) = &mut self.open {
            let n = self.rows[open.row].control.count();
            match key {
                Key::Up => open.chosen = (open.chosen + n - 1) % n,
                Key::Down => open.chosen = (open.chosen + 1) % n,
                Key::First => open.chosen = 0,
                Key::Last => open.chosen = n - 1,
                Key::Press => {
                    let (row, chosen) = (open.row, open.chosen);
                    self.open = None;
                    return Ask::Take(self.rows[row].what, chosen);
                }
                Key::Escape | Key::Tab | Key::TabBack => self.open = None,
                Key::Left | Key::Right | Key::Digit(_) | Key::Back => {}
            }
            return Ask::Nothing;
        }
        if self.typed.is_some() {
            match key {
                Key::Escape => {
                    self.typed = None;
                    return Ask::Nothing;
                }
                Key::Press => return self.typing_ends(),
                Key::Tab | Key::TabBack => {
                    let ask = self.typing_ends();
                    self.next(key == Key::TabBack);
                    return ask;
                }
                Key::Digit(_) | Key::Back => {}
                // The size goes on from what was typed.
                _ => {
                    if let Ask::Take(what, size) = self.typing_ends() {
                        return Ask::Take(what, size);
                    }
                }
            }
        }
        match (key, self.focus) {
            (Key::Escape, _) => return Ask::Close,
            (Key::Tab | Key::TabBack, _) => self.next(key == Key::TabBack),
            (_, Focus::Row(row))
                if let Control::Size { list, size, .. } = self.rows[row].control =>
            {
                let what = self.rows[row].what;
                let to = match key {
                    Key::Left | Key::Down => size - 1,
                    Key::Right | Key::Up => size + 1,
                    Key::First => grid::least(list),
                    Key::Last => grid::most(list),
                    Key::Press => return self.press(row, 1),
                    _ => {
                        let typed = self.typed.get_or_insert((what, Number::new(size)));
                        match key {
                            Key::Digit(digit) => typed.1.digit(digit),
                            _ => typed.1.back(),
                        }
                        return Ask::Nothing;
                    }
                };
                if (grid::least(list)..=grid::most(list)).contains(&to) {
                    return Ask::Take(what, to as usize);
                }
            }
            (Key::Digit(_) | Key::Back, _) => {}
            (Key::Up | Key::Down | Key::First | Key::Last, Focus::Pages) => {
                let at = PAGES.iter().position(|&p| p == self.page).unwrap_or(0);
                let last = PAGES.len() - 1;
                self.go(PAGES[match key {
                    Key::Up => at.saturating_sub(1),
                    Key::Down => (at + 1).min(last),
                    Key::First => 0,
                    _ => last,
                }]);
            }
            (_, Focus::Pages) => {}
            (_, Focus::Row(row)) if let Control::Ordered { .. } = self.rows[row].control => {
                return match key {
                    Key::Press => self.press(row, 2),
                    Key::Up | Key::Left => self.press(row, 0),
                    Key::Down | Key::Right => self.press(row, 1),
                    _ => Ask::Nothing,
                };
            }
            (Key::Press, Focus::Row(row)) => {
                let on = self.rows[row].control.on();
                // The choice that is made already needs nothing.
                if on.is_none() || matches!(self.rows[row].control, Control::Picker { .. }) {
                    return self.press(row, 0);
                }
            }
            (_, Focus::Row(row)) => {
                let r = &self.rows[row];
                let (Some(on), last) = (r.control.on(), r.control.count() - 1) else {
                    return Ask::Nothing;
                };
                let to = match key {
                    Key::Left | Key::Up => on.saturating_sub(1),
                    Key::Right | Key::Down => (on + 1).min(last),
                    Key::First => 0,
                    _ => last,
                };
                if to != on {
                    return Ask::Take(r.what, to);
                }
            }
        }
        Ask::Nothing
    }

    /// Goes to the next row, or the one before, and shows it.
    fn next(&mut self, back: bool) {
        let usable = (0..self.rows.len()).filter(|&i| self.rows[i].control.usable());
        let mut stops = vec![Focus::Pages];
        stops.extend(usable.map(Focus::Row));
        let at = stops.iter().position(|&f| f == self.focus).unwrap_or(0);
        let step = if back { stops.len() - 1 } else { 1 };
        self.focus = stops[(at + step) % stops.len()];
        self.show();
    }

    /// Scrolls to the row that the keys are at.
    fn show(&mut self) {
        if let Focus::Row(i) = self.focus {
            let (r, room) = (self.placed[i].all, self.view().h);
            // The first one brings the heading along.
            // So does any that has one of its own.
            let head = self.placed[i].head;
            let top = match i {
                0 => 0.0,
                _ if head.h > 0.0 => head.y - HEAD_ABOVE,
                _ => r.y,
            };
            self.scroll =
                (self.scroll.max(r.y + r.h + 8.0 - room).min(top)).clamp(0.0, self.most());
        } else {
            self.scroll = 0.0;
        }
    }

    /// Where the row is that the keys are at.
    pub fn focused(&self) -> Option<Rect> {
        match self.focus {
            Focus::Row(i) => self.placed.get(i).map(|p| p.all),
            Focus::Pages => None,
        }
    }

    /// A row went to the place of another one of its list, and the keys stay with it.
    pub fn moved(&mut self, from: What, to: What) {
        let at = |what| self.rows.iter().position(|r| r.what == what);
        if let (Some(from), Some(to)) = (at(from), at(to))
            && self.focus == Focus::Row(from)
        {
            self.focus = Focus::Row(to);
        }
    }

    /// Whether the keys are at a row that can be moved.
    pub fn can_move(&self) -> bool {
        let Focus::Row(i) = self.focus else {
            return false;
        };
        let row = self.rows.get(i).map(|r| &r.control);
        matches!(row, Some(Control::Ordered { .. }))
    }

    /// Keeps that row in sight when it is no longer where it was, as with larger text.
    pub fn keep(&mut self, was: Option<Rect>) {
        if was.is_some() && self.focused().is_some() && self.focused() != was {
            self.show();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_ordered_with_the_mouse_and_the_keys() {
        let ordered = |up, down| Control::Ordered {
            on: Some(true),
            up,
            down,
        };
        let mut w = window((740.0, 520.0), 7.0);
        w.rows = vec![
            row(What::Directly, Control::Switch(true)),
            row(What::Program(0), ordered(false, true)),
            row(What::Program(1), ordered(true, false)),
        ];
        let measure = |t: &str| t.chars().count() as f32 * 7.0;
        let m = Measure {
            bar: &measure,
            small: &measure,
        };
        w.arrange(&["Look"], &m);
        for (part, asks) in [
            (0, Ask::Nothing),
            (1, Ask::Take(What::Program(0), 1)),
            (2, Ask::Take(What::Program(0), 2)),
        ] {
            let r = w.seen(w.placed[1].parts[part]);
            let hit = w.hit(r.x + 2.0, r.y + 2.0);
            assert_eq!(hit, Some(Hit::Row(1, part)));
            assert_eq!(w.click(hit), asks);
        }
        assert_eq!(w.key(Key::Up), Ask::Nothing);
        assert_eq!(w.key(Key::Down), Ask::Take(What::Program(0), 1));
        w.moved(What::Program(0), What::Program(1));
        assert_eq!(w.key(Key::Up), Ask::Take(What::Program(1), 0));
        assert_eq!(w.key(Key::Press), Ask::Take(What::Program(1), 2));
    }

    #[test]
    fn a_row_is_dragged_within_its_list() {
        let ordered = |on| Control::Ordered {
            on,
            up: true,
            down: true,
        };
        let mut w = window((740.0, 400.0), 7.0);
        w.rows = vec![row(What::MenuOf, Control::Switch(true))];
        w.rows
            .extend((0..20).map(|i| row(What::MenuRow(i), ordered((i != 3).then_some(true)))));
        w.rows.push(row(What::MenuUsual, Control::Switch(true)));
        arrange(&mut w, 7.0);
        let middle = |w: &Window, i: usize| {
            let r = w.seen(w.placed[i].all);
            (r.x + 5.0, r.y + r.h / 2.0)
        };
        let (x, y) = middle(&w, 2);
        assert_eq!(w.hit(x, y), Some(Hit::Grip(2)));
        assert_eq!(w.hit(x, middle(&w, 0).1), None);
        // Only once the mouse has moved a little.
        w.drag_starts(2, y);
        assert!(!w.drag_goes(y + 2.0) && w.drop_line().is_none());
        assert_eq!(w.drag_ends(true), Ask::Nothing);
        // Down by two, and up to the top, and no further than the list goes.
        for (to, asks) in [
            (middle(&w, 4).1 + 2.0, Ask::Move(What::MenuRow(1), 3)),
            (middle(&w, 0).1, Ask::Move(What::MenuRow(1), 0)),
            (-500.0, Ask::Move(What::MenuRow(1), 0)),
            (9999.0, Ask::Move(What::MenuRow(1), 19)),
            (y + 8.0, Ask::Nothing),
        ] {
            w.drag_starts(2, y);
            assert!(w.drag_goes(to));
            assert_eq!(w.drop_line().is_some(), asks != Ask::Nothing);
            assert_eq!(w.drag_ends(true), asks);
            w.drag_starts(2, y);
            w.drag_goes(to);
            assert_eq!((w.drag_ends(false), w.drag), (Ask::Nothing, None));
        }
        // Near the end the page goes on.
        w.drag_starts(2, y);
        w.drag_goes(395.0);
        assert!(w.drag_scrolls() && w.scroll > 0.0);
        w.drag_ends(false);
        assert!(!w.drag_scrolls());
        // One that is always there has no switch.
        assert_eq!(w.click(Some(Hit::Row(4, 2))), Ask::Nothing);
        assert!(w.can_move());
        w.moved(What::MenuRow(3), What::MenuRow(4));
        assert_eq!(w.focus, Focus::Row(5));
    }

    #[test]
    fn the_keys_stay_with_their_row() {
        let on = || Control::Switch(true);
        let mut w = window((740.0, 520.0), 7.0);
        w.rows = vec![row(What::ThisCopy, on()), row(What::Recent, on())];
        w.focus = Focus::Row(1);
        w.take_rows(vec![row(What::Recent, on()), row(What::Start, on())]);
        assert_eq!(w.focus, Focus::Row(0));
        w.take_rows(vec![row(What::Start, on())]);
        assert_eq!(w.focus, Focus::Pages);
    }

    fn row(what: What, control: Control) -> Row {
        Row {
            what,
            head: String::new(),
            title: "What happens when the program starts".into(),
            text: "“Same as Windows” changes between dark and light together with Windows.".into(),
            control,
        }
    }

    fn words(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("Choice {i}")).collect()
    }

    fn window(size: (f32, f32), letter: f32) -> Window {
        let (words, on) = (words(5), 1);
        let picker = Control::Picker {
            words: words.clone(),
            on,
        };
        let parts = |wide| Control::Parts {
            words: words.clone(),
            on,
            wide,
        };
        let cards = |show| Control::Cards {
            words: words.clone(),
            on,
            show,
        };
        let button = |usable| Control::Button {
            word: "Reset all".into(),
            usable,
        };
        let colours = vec![0; 5];
        let mut w = Window {
            size,
            rows: vec![
                row(What::Theme, parts(true)),
                row(What::Accent, Control::Swatches { colours, on: 0 }),
                row(What::Hidden, Control::Switch(false)),
                row(What::Reset, button(false)),
                row(What::Wheel, picker),
                row(What::Folders, cards(Samples::Folders)),
                row(What::Places, cards(Samples::Places)),
                row(What::Reset, button(true)),
            ],
            ..Window::default()
        };
        arrange(&mut w, letter);
        w
    }

    fn arrange(w: &mut Window, letter: f32) {
        let width = |s: &str| s.chars().count() as f32 * letter;
        let m = Measure {
            bar: &width,
            small: &width,
        };
        w.arrange(&["Look", "Mouse and preview"], &m);
    }

    #[test]
    fn everything_has_its_place() {
        // The second one has much longer words, as in another language.
        for letter in [6.0, 8.4] {
            let w = window(SIZE, letter);
            let v = w.view();
            let mut end = 0.0;
            for p in &w.placed {
                assert!(p.all.y >= end && p.all.x >= v.x && p.all.x + p.all.w <= v.x + v.w);
                end = p.all.y + p.all.h;
                let control = p.control;
                assert!(control.y >= p.all.y && control.y + control.h <= end);
                assert!(control.x + control.w <= p.all.x + p.all.w + 0.5);
                for (words, line) in &p.title {
                    assert!(words.chars().count() as f32 * letter <= line.w);
                    assert!(line.y >= p.all.y && line.y + line.h <= end);
                }
                for (_, line) in p.title.iter().chain(&p.text) {
                    let beside = line.x + line.w <= control.x;
                    assert!(beside || line.y + line.h <= control.y);
                }
                for (said, line) in &p.words {
                    assert!(said.chars().count() as f32 * letter <= line.w);
                    let within = |r: &&Rect| r.contains(line.x + 1.0, line.y + line.h - 1.0);
                    assert_eq!(p.parts.iter().filter(within).count(), 1);
                }
                for (a, b) in p.parts.iter().zip(&p.parts[1..]) {
                    // Cards may take more than one row.
                    assert!(a.x + a.w <= b.x || a.y + a.h <= b.y);
                }
            }
        }
    }

    #[test]
    fn clicks_find_what_they_are_on() {
        let mut w = window(SIZE, 6.0);
        for i in [0, 1, 2, 4, 5, 6] {
            w.scroll = if i > 4 { w.placed[i].all.y } else { 0.0 };
            for (n, &r) in w.placed[i].parts.iter().enumerate() {
                let r = w.seen(r);
                let hit = w.hit(r.x + r.w / 2.0, r.y + r.h / 2.0);
                assert_eq!(hit, Some(Hit::Row(i, n)));
            }
        }
        w.scroll_by(-9999.0);
        assert_eq!(w.click(Some(Hit::Row(0, 3))), Ask::Take(What::Theme, 3));
        assert_eq!(w.hit(735.0, 5.0), Some(Hit::Close));
        assert_eq!(w.hit(300.0, 5.0), Some(Hit::Title));
        let r = w.nav_row(Page::Order);
        assert_eq!(w.hit(r.x + 5.0, r.y + 5.0), Some(Hit::Page(Page::Order)));
        // What cannot be used now cannot be clicked either.
        let r = w.seen(w.placed[3].control);
        assert_eq!(w.hit(r.x + 5.0, r.y + 5.0), None);
        // The open picker lies above the rest, and a second click closes it.
        assert_eq!(w.click(Some(Hit::Row(4, 0))), Ask::Nothing);
        let e = w.entry(2);
        assert_eq!(w.hit(e.x + 5.0, e.y + 5.0), Some(Hit::Entry(2)));
        let l = w.list().unwrap();
        assert!(l.y >= TITLE && l.y + l.h <= SIZE.1 && l.x + l.w <= SIZE.0);
        w.click(Some(Hit::Row(4, 0)));
        assert_eq!(w.open, None);
        w.click(Some(Hit::Row(4, 0)));
        assert_eq!(w.click(Some(Hit::Entry(2))), Ask::Take(What::Wheel, 2));
        w.click(Some(Hit::Row(4, 0)));
        assert_eq!((w.click(None), w.open), (Ask::Nothing, None));
    }

    #[test]
    fn everything_can_be_reached_with_keys() {
        let mut w = window((740.0, 360.0), 6.0);
        w.key(Key::Down);
        assert_eq!((w.page, w.focus), (Page::Files, Focus::Pages));
        assert_eq!(w.key(Key::Press), Ask::Nothing);
        let mut seen = Vec::new();
        for _ in 0..8 {
            w.key(Key::Tab);
            let Focus::Row(i) = w.focus else { break };
            let (r, v) = (w.seen(w.placed[i].all), w.view());
            assert!(r.y >= v.y - 0.1 && r.y + r.h <= v.y + v.h + 0.1, "{i}");
            seen.push(i);
        }
        assert_eq!((seen, w.focus), (vec![0, 1, 2, 4, 5, 6, 7], Focus::Pages));
        w.key(Key::TabBack);
        assert_eq!(w.key(Key::Press), Ask::Take(What::Reset, 0));
        w.key(Key::TabBack);
        assert_eq!(w.key(Key::Right), Ask::Take(What::Places, 2));
        w.focus = Focus::Row(0);
        assert_eq!(w.key(Key::Right), Ask::Take(What::Theme, 2));
        assert_eq!(w.key(Key::Left), Ask::Take(What::Theme, 0));
        assert_eq!(w.key(Key::Press), Ask::Nothing);
        w.focus = Focus::Row(1);
        assert_eq!(w.key(Key::Left), Ask::Nothing);
        w.focus = Focus::Row(4);
        w.key(Key::Press);
        assert!(w.open.is_some());
        w.key(Key::Down);
        // Esc closes only the picker at first.
        assert_eq!(w.key(Key::Press), Ask::Take(What::Wheel, 2));
        w.key(Key::Press);
        assert_eq!(w.key(Key::Escape), Ask::Nothing);
        assert_eq!(w.key(Key::Escape), Ask::Close);
    }
}
