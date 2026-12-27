//! Tabs: their order, and where they are in the title bar. All sizes are in 1/96 inch units.

use crate::grid::Rect;

/// How many closed tabs can be opened again.
const MOST_CLOSED: usize = 20;

/// A row of tabs, of which one is shown. There is always at least one.
pub struct Tabs<T> {
    /// The tab that is shown.
    pub now: T,
    before: Vec<T>,
    after: Vec<T>,
    /// Closed tabs with the place they had, the last one at the end.
    closed: Vec<(usize, T)>,
}

impl<T> Tabs<T> {
    pub fn new(only: T) -> Self {
        Tabs {
            now: only,
            before: Vec::new(),
            after: Vec::new(),
            closed: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.before.len() + 1 + self.after.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// The number of the tab that is shown.
    pub fn at(&self) -> usize {
        self.before.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.before
            .iter()
            .chain([&self.now])
            .chain(self.after.iter())
    }

    /// Does something with every tab except the one that is shown, also with those that were closed
    /// and may come back.
    pub fn for_others(&mut self, mut f: impl FnMut(&mut T)) {
        let closed = self.closed.iter_mut().map(|c| &mut c.1);
        let others = self.before.iter_mut().chain(&mut self.after);
        others.chain(closed).for_each(&mut f);
    }

    pub fn get(&self, i: usize) -> Option<&T> {
        self.iter().nth(i)
    }

    /// Shows another tab. Returns false if there is no such tab or it is shown already.
    pub fn show(&mut self, i: usize) -> bool {
        let at = self.at();
        if i == at || i >= self.len() {
            return false;
        }
        while self.at() > i {
            self.step_left();
        }
        while self.at() < i {
            self.step_right();
        }
        true
    }

    fn step_left(&mut self) {
        if let Some(tab) = self.before.pop() {
            let old = std::mem::replace(&mut self.now, tab);
            self.after.insert(0, old);
        }
    }

    fn step_right(&mut self) {
        if !self.after.is_empty() {
            let tab = self.after.remove(0);
            self.before.push(std::mem::replace(&mut self.now, tab));
        }
    }

    /// Puts a tab at a place, without showing it. The shown one stays shown.
    pub fn insert(&mut self, i: usize, tab: T) {
        let (i, at) = (i.min(self.len()), self.at());
        if i <= at {
            self.before.insert(i, tab);
        } else {
            self.after.insert(i - at - 1, tab);
        }
    }

    /// Takes out a tab that is not the shown one.
    fn remove(&mut self, i: usize) -> T {
        let at = self.at();
        if i < at {
            self.before.remove(i)
        } else {
            self.after.remove(i - at - 1)
        }
    }

    /// Closes a tab, keeping it for opening again. The one shown makes way for the one after it,
    /// or before it at the end. The last tab cannot be closed.
    pub fn close(&mut self, i: usize) -> bool {
        if self.len() == 1 || i >= self.len() {
            return false;
        }
        if i == self.at() {
            if self.after.is_empty() {
                self.step_left();
            } else {
                self.step_right();
            }
        }
        let tab = self.remove(i);
        self.closed.push((i, tab));
        if self.closed.len() > MOST_CLOSED {
            self.closed.remove(0);
        }
        true
    }

    /// Brings back the tab closed last, and says where it is now. It is not shown yet.
    pub fn reopen(&mut self) -> Option<usize> {
        let (i, tab) = self.closed.pop()?;
        let i = i.min(self.len());
        self.insert(i, tab);
        Some(i)
    }

    /// Moves a tab to another place in the row.
    pub fn move_to(&mut self, from: usize, to: usize) {
        if from >= self.len() || to >= self.len() {
            return;
        }
        if from != self.at() {
            let tab = self.remove(from);
            return self.insert(to, tab);
        }
        while self.at() > to {
            self.after.extend(self.before.pop());
            self.after.rotate_right(1);
        }
        while self.at() < to {
            self.before.push(self.after.remove(0));
        }
    }
}

/// The height of the title bar.
pub const TITLE: f32 = 36.0;
/// Free space above the tabs. It also makes the window larger or smaller when dragged.
const ABOVE: f32 = 4.0;
/// A tab, with as much below it as above.
pub const TAB: f32 = 28.0;
/// Between two tabs, and between the last one and the button for a new one.
const GAP: f32 = 4.0;
const LEFT: f32 = 8.0;
const WIDEST: f32 = 200.0;
/// Tabs never get narrower than this; beyond that they scroll.
const NARROWEST: f32 = 72.0;
const CROSS: f32 = 22.0;
const PLUS: f32 = 32.0;
/// Always kept free, to drag the window by.
const FREE: f32 = 48.0;
/// Of the buttons that minimise, maximise and close the window.
const BUTTON: f32 = 46.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Tab(usize),
    /// The cross on a tab.
    Cross(usize),
    New,
    Minimize,
    Maximize,
    Close,
}

/// Where everything in the title bar is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strip {
    pub width: f32,
    pub count: usize,
    pub scroll: f32,
}

impl Strip {
    /// Where the tabs may be drawn.
    pub fn room(&self) -> Rect {
        let w = self.width - LEFT - GAP - PLUS - FREE - 3.0 * BUTTON;
        Rect {
            x: LEFT,
            y: ABOVE,
            w: w.max(0.0),
            h: TAB,
        }
    }

    fn each(&self) -> f32 {
        let room = self.room().w;
        let count = self.count.max(1) as f32;
        ((room + GAP) / count - GAP).clamp(NARROWEST.min(room), WIDEST)
    }

    /// All tabs next to each other.
    fn all(&self) -> f32 {
        self.count as f32 * (self.each() + GAP) - GAP
    }

    pub fn tab(&self, i: usize) -> Rect {
        let w = self.each();
        Rect {
            x: LEFT + i as f32 * (w + GAP) - self.scroll,
            w,
            ..self.room()
        }
    }

    /// The cross that closes a tab.
    pub fn cross(tab: Rect) -> Rect {
        Rect {
            x: tab.x + tab.w - CROSS - 6.0,
            y: tab.y + (tab.h - CROSS) / 2.0,
            w: CROSS,
            h: CROSS,
        }
    }

    /// The button for a new tab.
    pub fn plus(&self) -> Rect {
        Rect {
            x: LEFT + self.all().min(self.room().w) + GAP,
            y: TITLE - 2.0 - PLUS,
            w: PLUS,
            h: PLUS,
        }
    }

    /// Minimise, maximise and close, from the left.
    pub fn button(&self, n: usize) -> Rect {
        Rect {
            x: self.width - (3 - n) as f32 * BUTTON,
            y: 0.0,
            w: BUTTON,
            h: TITLE,
        }
    }

    /// What is at a place in the title bar; `None` is where the window is dragged.
    pub fn hit(&self, x: f32, y: f32) -> Option<Part> {
        let buttons = [Part::Minimize, Part::Maximize, Part::Close];
        if let Some(n) = (0..3).find(|&n| self.button(n).contains(x, y)) {
            return Some(buttons[n]);
        }
        let room = self.room();
        // In a maximised window the mouse is stopped by the edge of the screen, so tabs and
        // buttons reach up to it.
        let y = y.max(room.y + 2.0);
        if self.plus().contains(x, y) {
            return Some(Part::New);
        }
        if !room.contains(x, y) {
            return None;
        }
        let i = (0..self.count).find(|&i| self.tab(i).contains(x, y))?;
        if Self::cross(self.tab(i)).contains(x, y) {
            return Some(Part::Cross(i));
        }
        Some(Part::Tab(i))
    }

    pub fn scroll_by(&mut self, dx: f32) {
        let most = self.all() - self.room().w;
        self.scroll = (self.scroll + dx).clamp(0.0, most.max(0.0));
    }

    /// Scrolls just enough to show all of a tab.
    pub fn reveal(&mut self, i: usize) {
        let (tab, room) = (self.tab(i), self.room());
        let before = (room.x - tab.x).max(0.0);
        let after = (tab.x + tab.w - room.x - room.w).max(0.0);
        self.scroll_by(after - before);
    }

    /// The place a dragged tab belongs, from where its left edge is.
    pub fn place(&self, left: f32) -> usize {
        let i = ((left + self.scroll - LEFT) / (self.each() + GAP)).round();
        (i.max(0.0) as usize).min(self.count.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(names: &str, at: usize) -> Tabs<char> {
        let mut names = names.chars();
        let mut tabs = Tabs::new(names.next().unwrap());
        names.enumerate().for_each(|(i, c)| tabs.insert(i + 1, c));
        tabs.show(at);
        tabs
    }

    fn all(tabs: &Tabs<char>) -> (String, char) {
        assert_eq!(tabs.get(tabs.at()), Some(&tabs.now));
        assert_eq!(tabs.iter().count(), tabs.len());
        (tabs.iter().collect(), tabs.now)
    }

    #[test]
    fn showing_and_adding() {
        let mut t = row("abcd", 2);
        assert_eq!(all(&t), ("abcd".into(), 'c'));
        assert!(t.show(0) && !t.show(0) && !t.show(4));
        assert_eq!(all(&t), ("abcd".into(), 'a'));
        t.insert(1, 'x');
        t.insert(0, 'y');
        t.insert(99, 'z');
        assert_eq!(all(&t), ("yaxbcdz".into(), 'a'));
    }

    #[test]
    fn closing_and_opening_again() {
        let mut t = row("abcd", 1);
        assert!(t.close(1));
        assert_eq!(all(&t), ("acd".into(), 'c'));
        assert!(t.close(0) && t.close(1));
        assert_eq!(all(&t), ("c".into(), 'c'));
        assert!(!t.close(0) && !t.close(5));
        assert_eq!(t.reopen(), Some(1));
        assert_eq!(t.reopen(), Some(0));
        assert_eq!(t.reopen(), Some(1));
        assert_eq!(all(&t), ("abcd".into(), 'c'));
        assert_eq!(t.reopen(), None);
        // The last one in the row makes way for the one before it.
        t.show(3);
        t.close(3);
        assert_eq!(all(&t), ("abc".into(), 'c'));
        for _ in 0..100 {
            t.insert(0, 'n');
            t.close(0);
        }
        assert_eq!(t.closed.len(), MOST_CLOSED);
    }

    #[test]
    fn moving_agrees_with_a_plain_list() {
        for at in 0..5 {
            for from in 0..5 {
                for to in 0..5 {
                    let mut t = row("abcde", at);
                    let shown = t.now;
                    let mut list: Vec<char> = "abcde".chars().collect();
                    let tab = list.remove(from);
                    list.insert(to, tab);
                    t.move_to(from, to);
                    assert_eq!(all(&t), (list.into_iter().collect(), shown));
                }
            }
        }
    }

    #[test]
    fn everything_in_the_title_bar_can_be_reached() {
        for (width, count) in [(1000.0, 1), (1000.0, 5), (1000.0, 40), (400.0, 3), (0.0, 1)] {
            let mut s = Strip {
                width,
                count,
                scroll: 0.0,
            };
            for i in 0..if width > 0.0 { count } else { 0 } {
                s.reveal(i);
                let t = s.tab(i);
                assert_eq!(s.hit(t.x + 5.0, 1.0), Some(Part::Tab(i)));
                let c = Strip::cross(t);
                assert_eq!(s.hit(c.x + 5.0, c.y + 5.0), Some(Part::Cross(i)));
                assert_eq!(s.place(t.x), i);
                assert!(t.x + t.w <= s.plus().x);
                assert!(i == 0 || t.x - s.tab(i - 1).x - t.w > GAP - 0.01);
            }
            if width > 0.0 {
                let p = s.plus();
                assert_eq!(s.hit(p.x + 1.0, p.y + 1.0), Some(Part::New));
                // There is always something left to drag the window by.
                let free = s.button(0).x - p.x - p.w;
                assert!(free >= FREE - 0.1);
                assert_eq!(s.hit(p.x + p.w + free / 2.0, 1.0), None);
            }
            assert_eq!(s.hit(width - 1.0, 0.0), Some(Part::Close));
        }
    }
}
