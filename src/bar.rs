//! The row of buttons for files, and the menus of our own buttons: what is in them and where. All sizes are in 1/96
//! inch units.

use crate::frame::{BAR_PAD, BUTTON, Frame, rect};
use crate::grid::Rect;
use crate::listing::{Column, Dirs};
use crate::sidebar::Part;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    New,
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
    Undo,
    More,
    Sort,
    Group,
    Dual,
    Preview,
}

impl Tool {
    /// Whether it opens a menu.
    pub fn opens(self) -> bool {
        matches!(self, Tool::New | Tool::Sort | Tool::Group)
    }
}

/// How wide the words on buttons are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Words {
    pub new: f32,
    pub sort: f32,
    pub group: f32,
    pub dual: f32,
    pub preview: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub tool: Tool,
    pub place: Rect,
    pub word: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub buttons: Vec<Button>,
    /// The left edges of the lines between groups of buttons.
    pub lines: Vec<f32>,
}

/// The icon on a button, and the space around it and around the word.
pub const ICON: f32 = 20.0;
pub const PAD: f32 = 7.0;
/// The small arrow of a button that opens a menu.
pub const ARROW: f32 = 12.0;
const AFTER_WORD: f32 = 9.0;
const GAP: f32 = 1.0;
const LINE_GAP: f32 = 6.0;
/// Up to these widths of the window there are no words at the right, none on New, no preview, and nothing that is
/// used rarely.
const NO_WORDS: f32 = 1180.0;
const NO_NEW: f32 = 620.0;
const NO_PREVIEW: f32 = 860.0;
const NO_RARE: f32 = 480.0;

fn width(tool: Tool, word: Option<f32>) -> f32 {
    let arrow = if tool.opens() { PAD + ARROW } else { 0.0 };
    match word {
        Some(w) => {
            let after = if tool.opens() { PAD } else { AFTER_WORD };
            PAD + ICON + PAD + w.ceil() + arrow + after
        }
        None if tool.opens() => 6.0 + ICON + 2.0 + ARROW + 6.0,
        None => BUTTON,
    }
}

impl Bar {
    pub fn new(frame: &Frame, words: &Words) -> Bar {
        // Longer words of another language may need more room than there is. Then those at the right go first.
        let right = frame.width > NO_WORDS;
        let new = frame.width > NO_NEW;
        let group = frame.width > NO_RARE;
        let wishes = [
            (new, right, group),
            (new, false, group),
            (false, false, group),
            (false, false, false),
        ];
        let tried = wishes.map(|(new, right, group)| Self::with(frame, words, new, right, group));
        let last = tried[3].clone();
        tried.into_iter().find(Self::fits).unwrap_or(last)
    }

    fn fits(&self) -> bool {
        let end = |tool| {
            let mut all = self.buttons.iter();
            all.find(|b| b.tool == tool).map(|b| b.place)
        };
        match (end(Tool::More), end(Tool::Sort)) {
            (Some(a), Some(b)) => a.x + a.w <= b.x,
            _ => true,
        }
    }

    fn with(frame: &Frame, words: &Words, new: bool, right: bool, group: bool) -> Bar {
        use Tool::*;
        let rare = frame.width > NO_RARE;
        let y = frame.tools().y + (frame.tools().h - 1.0 - BUTTON) / 2.0;
        let mut bar = Bar::default();
        let mut x = BAR_PAD;
        let left: &[&[Tool]] = &[
            &[New],
            &[Cut, Copy, Paste, Rename, Delete],
            if rare { &[Undo, More] } else { &[More] },
        ];
        for (n, group) in left.iter().enumerate() {
            if n > 0 {
                x += LINE_GAP - GAP;
                bar.lines.push(x);
                x += 1.0 + LINE_GAP;
            }
            for &tool in *group {
                let word = tool == New && new;
                let w = width(tool, word.then_some(words.new));
                bar.buttons.push(Button {
                    tool,
                    place: rect(x, y, w, BUTTON),
                    word,
                });
                x += w + GAP;
            }
        }
        let mut x = frame.width - BAR_PAD;
        let put = |bar: &mut Bar, x: &mut f32, tool, w: f32| {
            let w = width(tool, right.then_some(w));
            *x -= w;
            bar.buttons.push(Button {
                tool,
                place: rect(*x, y, w, BUTTON),
                word: right,
            });
            *x -= GAP;
        };
        if frame.width > NO_PREVIEW {
            put(&mut bar, &mut x, Preview, words.preview);
        }
        if rare {
            put(&mut bar, &mut x, Dual, words.dual);
            x -= LINE_GAP;
            bar.lines.push(x);
            x -= LINE_GAP;
        }
        if group {
            put(&mut bar, &mut x, Group, words.group);
        }
        put(&mut bar, &mut x, Sort, words.sort);
        bar
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Tool> {
        let mut all = self.buttons.iter();
        all.find(|b| b.place.contains(x, y)).map(|b| b.tool)
    }

    pub fn place(&self, tool: Tool) -> Option<Rect> {
        let mut all = self.buttons.iter();
        all.find(|b| b.tool == tool).map(|b| b.place)
    }
}

/// What a menu of ours does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    NewFolder,
    /// Sorts by one of the columns, or in the other direction.
    SortBy(Column),
    Descending(bool),
    /// Where the folders are among the files.
    Folders(Dirs),
    /// Puts them under headings, or no longer.
    GroupBy(Option<Column>),
    /// Folds all groups, or opens them.
    FoldAll(bool),
    /// The folder follows the settings again.
    LikeAll,
    Favourite,
    SelectAll,
    Refresh,
    Hidden,
    Dual,
    Preview,
    Settings,
    /// Moves something in the sidebar up or down.
    SideMove(Part, bool),
    /// Gives the sidebar its usual width and order back.
    SideWidth,
    SideOrder,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Entry {
        act: Act,
        text: String,
        /// Shown at the right, such as "Ctrl+N".
        key: &'static str,
        /// Whether it has a check mark, for what can be turned on.
        check: Option<bool>,
        enabled: bool,
    },
    Line,
}

impl Row {
    pub fn new(act: Act, text: impl Into<String>, key: &'static str) -> Row {
        Row::Entry {
            act,
            text: text.into(),
            key,
            check: None,
            enabled: true,
        }
    }

    pub fn checked(self, on: bool) -> Row {
        match self {
            Row::Entry {
                act,
                text,
                key,
                enabled,
                ..
            } => Row::Entry {
                act,
                text,
                key,
                check: Some(on),
                enabled,
            },
            line => line,
        }
    }

    pub fn only_if(self, enabled: bool) -> Row {
        match self {
            Row::Entry {
                act,
                text,
                key,
                check,
                ..
            } => Row::Entry {
                act,
                text,
                key,
                check,
                enabled,
            },
            line => line,
        }
    }

    fn height(&self) -> f32 {
        if *self == Row::Line { 9.0 } else { 30.0 }
    }

    pub fn act(&self) -> Option<Act> {
        match self {
            Row::Entry {
                act, enabled: true, ..
            } => Some(*act),
            _ => None,
        }
    }
}

/// An open menu of one of our buttons, or that of the sidebar.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub of: Option<Tool>,
    pub rows: Vec<Row>,
    /// The one below the mouse, or chosen with the keys.
    pub chosen: Option<usize>,
    pub place: Rect,
}

const MENU_PAD: f32 = 4.0;
const MENU_LEAST: f32 = 200.0;
/// Between the button and its menu, and between that and the edges of the window.
const MENU_GAP: f32 = 4.0;
/// The room for the check mark, and that around the text of an entry.
pub const CHECK: f32 = 20.0;
pub const ROW_PAD: f32 = 10.0;
pub const CHECK_GAP: f32 = 11.0;
const KEY_GAP: f32 = 24.0;

impl Menu {
    /// Opens it at a place, or above that if there is no room below it.
    pub fn at(x: f32, y: f32, rows: Vec<Row>, text: f32, key: f32, window: Rect) -> Menu {
        let spot = rect(x, y - MENU_GAP, 0.0, 0.0);
        let mut menu = Menu {
            of: None,
            ..Menu::new(Tool::More, rows, spot, text, key, window)
        };
        let (m, most) = (&mut menu.place, window.h - MENU_GAP);
        if m.y + m.h > most {
            m.y = if y >= m.h + MENU_GAP {
                y - m.h
            } else {
                most - m.h
            };
            m.y = m.y.max(MENU_GAP);
        }
        menu
    }

    /// Opens it below a button. `text` and `key` are the widths of the widest ones.
    pub fn new(of: Tool, rows: Vec<Row>, button: Rect, text: f32, key: f32, window: Rect) -> Menu {
        let keys = if key > 0.0 { KEY_GAP + key } else { 0.0 };
        let wanted = 2.0 * (MENU_PAD + ROW_PAD) + CHECK + CHECK_GAP + text + keys;
        let w = wanted.ceil().max(MENU_LEAST).min(window.w - 2.0 * MENU_GAP);
        let h = 2.0 * MENU_PAD + rows.iter().map(Row::height).sum::<f32>();
        let most = window.x + window.w - w - MENU_GAP;
        let x = if button.x + w > window.w && button.x + button.w >= w {
            button.x + button.w - w
        } else {
            button.x
        };
        Menu {
            of: Some(of),
            rows,
            chosen: None,
            place: rect(
                x.min(most).max(MENU_GAP),
                button.y + button.h + MENU_GAP,
                w,
                h,
            ),
        }
    }

    pub fn row(&self, i: usize) -> Rect {
        let above: f32 = self.rows[..i].iter().map(Row::height).sum();
        let m = self.place;
        let y = m.y + MENU_PAD + above;
        rect(
            m.x + MENU_PAD,
            y,
            m.w - 2.0 * MENU_PAD,
            self.rows[i].height(),
        )
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.rows.len()).find(|&i| self.rows[i] != Row::Line && self.row(i).contains(x, y))
    }

    /// Goes to the next entry that can be used, or the one before.
    pub fn step(&mut self, back: bool) {
        let n = self.rows.len();
        let mut i = match self.chosen {
            Some(i) => i,
            None if back => 0,
            None => n.max(1) - 1,
        };
        for _ in 0..n {
            i = if back { i + n - 1 } else { i + 1 } % n;
            if self.rows[i].act().is_some() {
                self.chosen = Some(i);
                return;
            }
        }
    }

    pub fn act(&self) -> Option<Act> {
        self.rows.get(self.chosen?)?.act()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: Words = Words {
        new: 28.0,
        sort: 60.0,
        group: 64.0,
        dual: 62.0,
        preview: 46.0,
    };

    fn bar(width: f32, longer: f32) -> Bar {
        let frame = Frame {
            width,
            height: 700.0,
            ..Frame::default()
        };
        let words = Words {
            new: WORDS.new * longer,
            sort: WORDS.sort * longer,
            group: WORDS.group * longer,
            dual: WORDS.dual * longer,
            preview: WORDS.preview * longer,
        };
        Bar::new(&frame, &words)
    }

    #[test]
    fn buttons_never_overlap() {
        for longer in [1.0, 1.4, 3.0, 8.0] {
            for width in [440, 480, 481, 620, 621, 860, 861, 1180, 1181, 1536, 1920] {
                let width = width as f32;
                let mut all = bar(width, longer).buttons;
                all.sort_by(|a, b| a.place.x.total_cmp(&b.place.x));
                assert!(all[0].place.x >= 0.0);
                for two in all.windows(2) {
                    let (a, b) = (two[0].place, two[1].place);
                    assert!(a.x + a.w <= b.x, "{width} {two:?}");
                }
                let last = all[all.len() - 1].place;
                assert!(last.x + last.w <= width);
            }
        }
    }

    #[test]
    fn a_menu_at_the_mouse_stays_in_the_window() {
        let window = rect(0.0, 0.0, 400.0, 300.0);
        let rows = || vec![Row::Line, Row::new(Act::SideWidth, "Reset", "")];
        for (x, y) in [(10.0, 10.0), (390.0, 10.0), (10.0, 290.0), (395.0, 295.0)] {
            let m = Menu::at(x, y, rows(), 100.0, 0.0, window).place;
            assert!(m.x >= 0.0 && m.x + m.w <= 400.0 && m.y >= 0.0 && m.y + m.h <= 300.0);
            assert!(m.y == y || m.y + m.h == y, "{y} {m:?}");
        }
    }

    #[test]
    fn less_is_shown_in_a_narrow_window() {
        let has = |width, tool| bar(width, 1.0).place(tool).is_some();
        assert!(has(1000.0, Tool::Preview) && !has(860.0, Tool::Preview));
        assert!(has(500.0, Tool::Dual) && !has(480.0, Tool::Dual));
        assert!(has(1000.0, Tool::Group) && has(1000.0, Tool::Sort));
        assert!(!has(480.0, Tool::Undo) && has(480.0, Tool::Delete));
        let word = |width, longer, tool| {
            let all = bar(width, longer).buttons;
            all.iter().find(|b| b.tool == tool).unwrap().word
        };
        assert!(word(1200.0, 1.4, Tool::Dual) && !word(1180.0, 1.0, Tool::Dual));
        assert!(word(700.0, 1.4, Tool::New) && !word(620.0, 1.0, Tool::New));
        assert!(!word(1200.0, 8.0, Tool::Dual) && word(1200.0, 8.0, Tool::New));
        let b = bar(1000.0, 1.0);
        let delete = b.place(Tool::Delete).unwrap();
        assert_eq!(b.hit(delete.x + 1.0, delete.y + 1.0), Some(Tool::Delete));
        assert_eq!(b.hit(b.lines[0], delete.y + 1.0), None);
    }

    #[test]
    fn a_menu_stays_in_the_window_and_skips_what_cannot_be_used() {
        let rows = vec![
            Row::new(Act::Favourite, "Add", "Ctrl+D").only_if(false),
            Row::Line,
            Row::new(Act::Hidden, "Hidden files", "Ctrl+H").checked(true),
            Row::new(Act::Refresh, "Refresh", "F5"),
        ];
        let window = rect(0.0, 0.0, 500.0, 400.0);
        for x in [0.0, 200.0, 460.0] {
            let button = rect(x, 80.0, 32.0, 32.0);
            let mut m = Menu::new(Tool::More, rows.clone(), button, 150.0, 40.0, window);
            assert!(m.place.x >= 0.0 && m.place.x + m.place.w <= 500.0);
            for i in [0, 2, 3] {
                let r = m.row(i);
                assert_eq!(m.hit(r.x + 1.0, r.y + 1.0), Some(i));
            }
            let line = m.row(1);
            assert_eq!(m.hit(line.x + 1.0, line.y + 1.0), None);
            m.step(false);
            assert_eq!((m.chosen, m.act()), (Some(2), Some(Act::Hidden)));
            m.step(true);
            assert_eq!(m.chosen, Some(3));
            m.step(false);
            assert_eq!(m.chosen, Some(2));
            m.chosen = Some(0);
            assert_eq!(m.act(), None);
        }
        let mut none = Menu::new(Tool::New, Vec::new(), window, 0.0, 0.0, window);
        none.step(true);
        assert_eq!(none.chosen, None);
    }
}
