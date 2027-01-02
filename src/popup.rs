//! Menus: what is in them and where. A menu can open another one beside it, and shows a part of itself when the window is
//! too low for all of it. All sizes are in 1/96 inch units.

use crate::archive::Kind;
use crate::bar::Tool;
use crate::frame::rect;
use crate::grid::{self, Rect};
use crate::listing::{Column, Dirs};
use crate::menu::Own;
use crate::number::Number;
use crate::programs::Known;
use crate::sidebar::Part;

/// What an entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    NewFolder,
    /// A file of this kind, by its number in the list that the menu was made from.
    NewFile(u16),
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
    /// Shows a column of the list, or no longer.
    Toggle(Column),
    /// Makes one as wide as what is in it, or all of them.
    Fit(Column),
    FitAll,
    /// All folders have these columns from now on, except those with their own.
    Everywhere,
    Favourite,
    SelectAll,
    Refresh,
    Hidden,
    /// Whether folders are counted.
    Weigh,
    Dual,
    Preview,
    Settings,
    /// Moves something in the sidebar up or down.
    SideMove(Part, bool),
    /// Gives the sidebar its usual width and order back.
    SideWidth,
    SideOrder,
    /// Shows the Recycle Bin, or empties it after a question.
    OpenBin,
    EmptyBin,
    /// Something for exactly those files that the menu was opened on.
    Own(Own),
    /// Opens the folder that it was opened on here, in a new tab or in the other pane.
    OpenPlace,
    OpenTab,
    OpenOther,
    ShowIn,
    CopyPath,
    /// Puts the files of the menu in a new folder beside them.
    Enclose,
    /// Takes the mark of the internet off those files of the menu that have it.
    Unblock,
    /// Hides those files of the menu that are not, or shows those again that are.
    Hide(bool),
    /// Which programs have the files of the menu in use.
    WhoUses,
    Pin,
    /// An entry of Windows that has a row of its own here.
    Known(Known),
    /// Compresses or extracts.
    Archive(Archive),
    /// The page of the settings about other programs.
    Programs,
    /// Where the size of pictures applies.
    Size(SizeFor),
    /// The list or the grid.
    View(bool),
    /// Opens another menu beside this one.
    Sub(Sub),
    /// An entry of Windows or another program, by its number in its menu.
    Theirs(u32),
    /// The menu of Windows, with everything that is in it.
    Whole,
    NewTab,
    /// One of the tabs, or all others.
    CloseTab(usize),
    CloseOthers(usize),
}

impl Act {
    /// Whether its words hold a name that we did not write: of another program, a file or a tab. Those can be of any length.
    fn has_a_name(self) -> bool {
        matches!(
            self,
            Act::Theirs(_)
                | Act::Sub(Sub::Theirs(_))
                | Act::Archive(_)
                | Act::CloseTab(_)
                | Act::NewFile(_)
        )
    }

    /// How much of the words of a row a menu makes room for. Names end in an ellipsis at some point, our own words never do.
    pub fn room_for(self, words: f32) -> f32 {
        match self.has_a_name() {
            true => words.min(MOST_WORDS * grid::text_size() / grid::USUAL_TEXT),
            false => words,
        }
    }

    /// Whether it is for what the menu was opened on, and not for what is selected or shown by now.
    pub fn is_fixed(self) -> bool {
        matches!(
            self,
            Act::Own(_)
                | Act::OpenPlace
                | Act::OpenTab
                | Act::OpenOther
                | Act::ShowIn
                | Act::CopyPath
                | Act::Enclose
                | Act::Unblock
                | Act::Hide(_)
                | Act::WhoUses
                | Act::Pin
                | Act::Known(_)
                | Act::Archive(_)
                | Act::Theirs(_)
                | Act::Whole
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeFor {
    /// All folders inside this one too.
    Inside,
    All,
    /// This folder gives up its own.
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Archive {
    Pack(Kind),
    /// With name and strength.
    PackMore,
    /// Everything goes where the archive is, or into a new folder there.
    Here,
    Own,
    UnpackMore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    /// Compressing, or extracting.
    Pack,
    Unpack,
    New,
    Sort,
    Group,
    Columns,
    /// The programs for a file.
    OpenWith,
    /// What Windows and other programs have for these files.
    Programs,
    /// A menu in the menu of another program, by its number.
    Theirs(u32),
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
        /// Only its picture is shown, beside others.
        small: bool,
    },
    Line,
    /// Words above the entries that belong together.
    Title(String),
    /// Where `Menu::number` is typed, with words before it.
    Number(String),
}

impl Row {
    pub fn new(act: Act, text: impl Into<String>, key: &'static str) -> Row {
        Row::Entry {
            act,
            text: text.into(),
            key,
            check: None,
            enabled: true,
            small: false,
        }
    }

    pub fn checked(mut self, on: bool) -> Row {
        if let Row::Entry { check, .. } = &mut self {
            *check = Some(on);
        }
        self
    }

    pub fn only_if(mut self, can: bool) -> Row {
        if let Row::Entry { enabled, .. } = &mut self {
            *enabled = can;
        }
        self
    }

    /// As a picture in the row at the top.
    pub fn as_picture(mut self) -> Row {
        if let Row::Entry { small, .. } = &mut self {
            *small = true;
        }
        self
    }

    fn height(&self) -> f32 {
        match self {
            Row::Line => 9.0,
            Row::Title(_) => 26.0,
            Row::Number(_) => 40.0,
            Row::Entry { small: true, .. } => SMALL_HIGH,
            Row::Entry { .. } => 30.0,
        }
    }

    pub fn is_small(&self) -> bool {
        matches!(self, Row::Entry { small: true, .. })
    }

    fn is_entry(&self) -> bool {
        matches!(self, Row::Entry { .. })
    }

    pub fn act(&self) -> Option<Act> {
        match self {
            Row::Entry {
                act, enabled: true, ..
            } => Some(*act),
            _ => None,
        }
    }

    /// The menu that it opens.
    pub fn sub(&self) -> Option<Sub> {
        match self.act()? {
            Act::Sub(sub) => Some(sub),
            _ => None,
        }
    }
}

/// An open menu of one of our buttons, or one at the mouse.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub of: Option<Tool>,
    pub rows: Vec<Row>,
    /// The one below the mouse, or chosen with the keys.
    pub chosen: Option<usize>,
    pub place: Rect,
    /// How far down it is, when not everything fits.
    pub scroll: f32,
    /// The one that was opened from an entry of this one.
    pub inner: Option<(Sub, Box<Menu>)>,
    pub number: Option<Number>,
}

/// The field for a number in a menu.
pub const NUMBER: (f32, f32) = (56.0, 28.0);

const MENU_PAD: f32 = 4.0;
const MENU_LEAST: f32 = 200.0;
/// With the usual size of text, this makes a menu 320 wide.
const MOST_WORDS: f32 = 320.0 - 2.0 * (MENU_PAD + ROW_PAD) - CHECK - CHECK_GAP;
/// Between the button and its menu, and between that and the edges of the window.
const MENU_GAP: f32 = 4.0;
/// How far a menu lies over the one it was opened from.
const OVER: f32 = 3.0;
/// The room for the check mark, and that around the text of an entry.
pub const CHECK: f32 = 20.0;
pub const ROW_PAD: f32 = 10.0;
pub const CHECK_GAP: f32 = 11.0;
/// At least so much is between the words of an entry and its key, or the arrow to another menu.
pub const KEY_GAP: f32 = 24.0;
pub const TO_ANOTHER: f32 = 14.0;
/// The pictures at the top.
const SMALL_WIDE: f32 = 40.0;
const SMALL_HIGH: f32 = 36.0;

impl Menu {
    fn sized(rows: Vec<Row>, words: f32, window: Rect) -> Menu {
        let wanted = 2.0 * (MENU_PAD + ROW_PAD) + CHECK + CHECK_GAP + words;
        let small = rows.iter().filter(|r| r.is_small()).count() as f32;
        let wanted = wanted.max(small * SMALL_WIDE + 2.0 * MENU_PAD);
        let w = wanted.ceil().max(MENU_LEAST).min(window.w - 2.0 * MENU_GAP);
        let mut menu = Menu {
            of: None,
            rows,
            chosen: None,
            place: rect(0.0, 0.0, w, 0.0),
            scroll: 0.0,
            inner: None,
            number: None,
        };
        menu.place.h = menu.full().min(window.h - 2.0 * MENU_GAP).max(0.0);
        menu
    }

    /// How high it would be with everything in it.
    fn full(&self) -> f32 {
        let all = self.places();
        2.0 * MENU_PAD + all.last().map_or(0.0, |r| r.y + r.h)
    }

    /// Opens it at a place, or above that if there is no room below it.
    pub fn at(x: f32, y: f32, rows: Vec<Row>, words: f32, window: Rect) -> Menu {
        let mut menu = Menu::sized(rows, words, window);
        let (m, most) = (&mut menu.place, window.h - MENU_GAP);
        m.x = x.min(window.w - m.w - MENU_GAP).max(MENU_GAP);
        m.y = y;
        if m.y + m.h > most {
            let above = y >= m.h + MENU_GAP;
            m.y = if above { y - m.h } else { most - m.h }.max(MENU_GAP);
        }
        menu
    }

    /// Opens it below a button. `words` is how wide the widest row is, with its key.
    pub fn new(of: Tool, rows: Vec<Row>, button: Rect, words: f32, window: Rect) -> Menu {
        let mut menu = Menu::sized(rows, words, window);
        let m = &mut menu.place;
        let most = window.x + window.w - m.w - MENU_GAP;
        let right = button.x + button.w;
        let x = if button.x + m.w > window.w && right >= m.w {
            right - m.w
        } else {
            button.x
        };
        m.x = x.min(most).max(MENU_GAP);
        m.y = button.y + button.h + MENU_GAP;
        m.h = m.h.min((window.h - MENU_GAP - m.y).max(0.0));
        menu.of = Some(of);
        menu
    }

    /// Opens another one beside an entry: at the right, at the left if there is no room, or over it.
    pub fn open(&mut self, i: usize, rows: Vec<Row>, words: f32, window: Rect) {
        let Some(sub) = self.rows.get(i).and_then(Row::sub) else {
            return;
        };
        let from = self.row(i);
        let mut menu = Menu::sized(rows, words, window);
        let (m, p) = (&mut menu.place, self.place);
        let (right, left) = (p.x + p.w - OVER, p.x - m.w + OVER);
        let most = window.w - MENU_GAP - m.w;
        m.x = if right <= most {
            right
        } else if left >= MENU_GAP {
            left
        } else {
            most.max(MENU_GAP)
        };
        let lowest = window.h - MENU_GAP - m.h;
        m.y = (from.y - MENU_PAD).min(lowest).max(MENU_GAP);
        self.inner = Some((sub, Box::new(menu)));
    }

    /// The places of all rows, from the first one on and without scrolling.
    fn places(&self) -> Vec<Rect> {
        let w = self.place.w - 2.0 * MENU_PAD;
        let (mut x, mut y) = (0.0, 0.0);
        let mut all = Vec::with_capacity(self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            let h = row.height();
            if row.is_small() {
                all.push(rect(x, y, SMALL_WIDE.min(w), h));
                x += SMALL_WIDE;
                if !self.rows.get(i + 1).is_some_and(Row::is_small) {
                    (x, y) = (0.0, y + h);
                }
            } else {
                all.push(rect(0.0, y, w, h));
                y += h;
            }
        }
        all
    }

    /// The places of all rows in the window. Some may be above or below what is shown.
    pub fn rows_at(&self) -> Vec<Rect> {
        let (x, y) = (
            self.place.x + MENU_PAD,
            self.place.y + MENU_PAD - self.scroll,
        );
        let mut all = self.places();
        for r in &mut all {
            r.x += x;
            r.y += y;
        }
        all
    }

    pub fn row(&self, i: usize) -> Rect {
        self.rows_at()[i]
    }

    /// What is shown of it, without its edges.
    pub fn shown(&self) -> Rect {
        let m = self.place;
        rect(m.x, m.y + MENU_PAD, m.w, (m.h - 2.0 * MENU_PAD).max(0.0))
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if !self.shown().contains(x, y) {
            return None;
        }
        let all = self.rows_at();
        (0..self.rows.len()).find(|&i| self.rows[i].is_entry() && all[i].contains(x, y))
    }

    pub fn scroll_by(&mut self, by: f32) {
        let most = (self.full() - self.place.h).max(0.0);
        self.scroll = (self.scroll + by).clamp(0.0, most);
    }

    /// Whether there is more above, and below.
    pub fn more(&self) -> (bool, bool) {
        let below = self.full() - self.place.h - self.scroll;
        (self.scroll > 0.5, below > 0.5)
    }

    /// Scrolls until the chosen one can be seen.
    fn follow(&mut self) {
        let Some(i) = self.chosen else { return };
        let (r, shown) = (self.row(i), self.shown());
        let above = (r.y - shown.y).min(0.0);
        let below = (r.y + r.h - shown.y - shown.h).max(0.0);
        self.scroll_by(above + below);
    }

    /// Goes to the next entry that can be used, or the one before. The pictures at the top count as one.
    pub fn step(&mut self, back: bool) {
        let n = self.rows.len();
        let from = self.chosen;
        let mut i = match from {
            Some(i) => i,
            None if back => 0,
            None => n.max(1) - 1,
        };
        let was_small = from.is_some_and(|i| self.rows[i].is_small());
        for _ in 0..n {
            i = if back { i + n - 1 } else { i + 1 } % n;
            if self.rows[i].act().is_none() || (was_small && self.rows[i].is_small()) {
                continue;
            }
            if self.rows[i].is_small() {
                // Always to the first of them.
                let first = |r: &Row| r.is_small() && r.act().is_some();
                i = self.rows.iter().position(first).unwrap_or(i);
            }
            self.chosen = Some(i);
            return self.follow();
        }
    }

    /// Goes to the picture beside the chosen one. Returns whether it is one of the pictures at the top.
    pub fn step_beside(&mut self, back: bool) -> bool {
        let Some(at) = self.chosen.filter(|&i| self.rows[i].is_small()) else {
            return false;
        };
        let can = |i: &usize| self.rows[*i].is_small() && self.rows[*i].act().is_some();
        let all: Vec<usize> = (0..self.rows.len()).filter(can).collect();
        if let Some(k) = all.iter().position(|&i| i == at) {
            let n = all.len();
            self.chosen = Some(all[if back { k + n - 1 } else { k + 1 } % n]);
        }
        true
    }

    /// Goes to the next entry whose words begin with this letter or digit.
    pub fn step_to(&mut self, letter: char) {
        let n = self.rows.len();
        let from = self.chosen.map_or(0, |i| i + 1);
        let begins = |row: &Row| match row {
            Row::Entry { text, .. } => {
                let first = text.chars().next().into_iter();
                row.act().is_some() && first.flat_map(char::to_uppercase).eq([letter])
            }
            _ => false,
        };
        let mut all = (from..from + n).map(|i| i % n.max(1));
        if let Some(i) = all.find(|&i| begins(&self.rows[i])) {
            self.chosen = Some(i);
            self.follow();
        }
    }

    pub fn act(&self) -> Option<Act> {
        self.rows.get(self.chosen?)?.act()
    }

    // Those that were opened from it ----------------------------------------

    /// The one at this depth, 0 being this one.
    pub fn at_depth(&self, depth: usize) -> Option<&Menu> {
        match depth {
            0 => Some(self),
            _ => self.inner.as_ref()?.1.at_depth(depth - 1),
        }
    }

    pub fn at_depth_mut(&mut self, depth: usize) -> Option<&mut Menu> {
        match depth {
            0 => Some(self),
            _ => self.inner.as_mut()?.1.at_depth_mut(depth - 1),
        }
    }

    /// How many are open beside this one.
    pub fn depth(&self) -> usize {
        self.inner.as_ref().map_or(0, |i| 1 + i.1.depth())
    }

    /// The topmost one at a place, and the entry there.
    pub fn find(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        if let Some((_, inner)) = &self.inner
            && let Some((depth, i)) = inner.find(x, y)
        {
            return Some((depth + 1, i));
        }
        self.place.contains(x, y).then(|| (0, self.hit(x, y)))
    }

    /// Gives a menu that is open other entries, because they came later. What was chosen stays chosen, and so does the
    /// place of what was chosen, as far as the window has room: otherwise a click would be for another entry.
    pub fn renew(&mut self, rows: Vec<Row>, words: f32, window: Rect) {
        let old = self.chosen.and_then(|i| self.rows.get(i)?.act());
        let was = self.place;
        let before = self.chosen.and_then(|i| self.rows_at().get(i).copied());
        let new = Menu::sized(rows, words, window);
        self.rows = new.rows;
        let width = new.place.w.max(was.w);
        self.place = rect(was.x, was.y, width, new.place.h);
        self.place.x = was.x.min(window.w - width - MENU_GAP).max(MENU_GAP);
        self.chosen = old.and_then(|act| self.rows.iter().position(|r| r.act() == Some(act)));
        let now = self.chosen.and_then(|i| self.rows_at().get(i).copied());
        let moved = before
            .zip(now)
            .map_or(0.0, |(before, now)| now.y - before.y);
        let lowest = window.h - MENU_GAP - self.place.h;
        self.place.y = (was.y - moved).min(lowest).max(MENU_GAP);
        self.scroll_by(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_are_cut() {
        assert_eq!(Act::CopyPath.room_for(900.0), 900.0);
        assert_eq!(Act::Theirs(3).room_for(100.0), 100.0);
        assert_eq!(Act::Theirs(3).room_for(900.0), MOST_WORDS);
        assert_eq!(Act::Sub(Sub::New).room_for(900.0), 900.0);
        assert_eq!(Act::Sub(Sub::Theirs(3)).room_for(900.0), MOST_WORDS);
    }

    #[test]
    fn a_menu_at_the_mouse_stays_in_the_window() {
        let window = rect(0.0, 0.0, 400.0, 300.0);
        let rows = || vec![Row::Line, Row::new(Act::SideWidth, "Reset", "")];
        for (x, y) in [(10.0, 10.0), (390.0, 10.0), (10.0, 290.0), (395.0, 295.0)] {
            let m = Menu::at(x, y, rows(), 100.0, window).place;
            assert!(m.x >= 0.0 && m.x + m.w <= 400.0 && m.y >= 0.0 && m.y + m.h <= 300.0);
            assert!(m.y == y || m.y + m.h == y, "{y} {m:?}");
        }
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
            let mut m = Menu::new(Tool::More, rows.clone(), button, 214.0, window);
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
        let mut none = Menu::new(Tool::New, Vec::new(), window, 0.0, window);
        none.step(true);
        assert_eq!(none.chosen, None);
    }

    fn some() -> Vec<Row> {
        let mut rows = vec![
            Row::new(Act::Own(Own::Cut), "Cut", "").as_picture(),
            Row::new(Act::Own(Own::Copy), "Copy", "").as_picture(),
            Row::new(Act::Own(Own::Delete), "Delete", "")
                .as_picture()
                .only_if(false),
            Row::Line,
            Row::new(Act::Own(Own::Open), "Open", "Enter"),
            Row::new(Act::Sub(Sub::Programs), "More", ""),
            Row::Title("Others".into()),
        ];
        rows.extend((0..12).map(|n| Row::new(Act::Theirs(n), format!("Entry {n}"), "")));
        rows
    }

    #[test]
    fn pictures_lie_beside_each_other_and_are_one_step() {
        let window = rect(0.0, 0.0, 900.0, 900.0);
        let mut m = Menu::at(10.0, 10.0, some(), 154.0, window);
        let (a, b, line) = (m.row(0), m.row(1), m.row(3));
        assert!(a.y == b.y && b.x == a.x + a.w && line.y == a.y + a.h);
        assert_eq!(m.hit(b.x + 1.0, b.y + 1.0), Some(1));
        m.step(false);
        assert_eq!(m.chosen, Some(0));
        assert!(m.step_beside(false) && m.chosen == Some(1));
        assert!(m.step_beside(false) && m.chosen == Some(0));
        assert!(m.step_beside(true) && m.chosen == Some(1));
        m.step(false);
        assert_eq!(m.chosen, Some(4));
        assert!(!m.step_beside(false));
        m.step_to('O');
        assert_eq!(m.chosen, Some(4));
        m.step_to('E');
        m.step_to('E');
        assert_eq!(m.chosen, Some(8));
        m.step_to('C');
        assert_eq!(m.chosen, Some(0));
        // One that cannot be used is left out.
        m.step_to('D');
        assert_eq!(m.chosen, Some(0));
        m.chosen = Some(4);
        m.step(true);
        assert_eq!(m.chosen, Some(0));
        // From the first one to the last one.
        m.step(true);
        assert_eq!(m.chosen, Some(m.rows.len() - 1));
        m.step(false);
        assert_eq!(m.chosen, Some(0));
    }

    #[test]
    fn what_does_not_fit_can_be_reached() {
        let window = rect(0.0, 0.0, 400.0, 200.0);
        let mut m = Menu::at(10.0, 150.0, some(), 100.0, window);
        assert!(m.place.y >= 0.0 && m.place.y + m.place.h <= 200.0);
        assert_eq!(m.more(), (false, true));
        for _ in 0..2 * m.rows.len() {
            m.step(false);
            let (r, all) = (m.row(m.chosen.unwrap()), m.shown());
            assert!(r.y >= all.y - 0.01 && r.y + r.h <= all.y + all.h + 0.01);
            assert_eq!(m.hit(r.x + 1.0, r.y + r.h / 2.0), m.chosen);
        }
        m.scroll_by(10_000.0);
        assert_eq!(m.more(), (true, false));
        // Those that are scrolled away cannot be clicked, wherever they would be.
        assert_eq!(m.hit(20.0, m.place.y - 5.0), None);
    }

    #[test]
    fn one_opens_beside_the_other() {
        for (wide, x) in [(900.0, 10.0), (900.0, 700.0), (300.0, 50.0)] {
            let window = rect(0.0, 0.0, wide, 400.0);
            let mut m = Menu::at(x, 300.0, some(), 60.0, window);
            m.open(4, some(), 60.0, window);
            assert_eq!(m.depth(), 0, "only an entry for it opens one");
            m.open(5, some(), 60.0, window);
            assert_eq!(m.depth(), 1);
            let r = m.at_depth(1).unwrap().place;
            assert!(r.x >= 0.0 && r.x + r.w <= wide && r.y >= 0.0 && r.y + r.h <= 400.0);
            assert_eq!(m.find(r.x + 20.0, r.y + 6.0), Some((1, Some(0))));
            assert_eq!(m.find(-5.0, 0.0), None);
        }
    }

    #[test]
    fn entries_that_come_later_leave_the_chosen_one() {
        let window = rect(0.0, 0.0, 900.0, 900.0);
        let mut rows = some();
        rows.truncate(6);
        let mut m = Menu::at(10.0, 300.0, rows, 100.0, window);
        m.chosen = Some(5);
        let before = m.rows_at()[5];
        let mut more = some();
        more.insert(4, Row::new(Act::NewTab, "New", ""));
        m.renew(more, 120.0, window);
        assert_eq!(m.act(), Some(Act::Sub(Sub::Programs)));
        // It is still under the mouse, and the menu begins higher up instead.
        let now = m.rows_at()[m.chosen.unwrap()];
        assert_eq!((m.place.x, now.y), (10.0, before.y));
        assert!(m.place.y < 300.0);
        m.chosen = None;
        let was = m.place.y;
        m.renew(some(), 120.0, window);
        assert_eq!(m.place.y, was);
        m.renew(vec![Row::Line], 0.0, window);
        assert_eq!((m.chosen, m.act()), (None, None));
    }
}
