//! Files in groups: which one a file belongs to, what it is called, and which ones are folded.

use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;

use crate::details::{self, Value};
use crate::guard;
use crate::listing::{Column, Dirs, Order};
use crate::sort;
use crate::words::{Text, columns, groups as words};

/// What a heading says.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Label {
    Digits,
    Letter(u16),
    /// Names that begin with anything else.
    Other,
    /// Without a date, or with one from before there were such files.
    Undated,
    Year(u16),
    ThisYear,
    ThisMonth,
    LastWeek,
    ThisWeek,
    Yesterday,
    Today,
    Folders,
    /// From these numbers of bytes on: a place in `SIZES`.
    Size(u8),
    Type(Arc<[u16]>),
    /// Places in `LENGTHS` and `PIXELS`.
    Length(u8),
    Pixels(u8),
    /// Who made it, or what it belongs to.
    Text(Arc<[u16]>),
    /// In thousandths of pictures a second.
    Rate(u32),
    /// The files say nothing about it.
    Unknown,
}

const MB: u64 = 1 << 20;
const SIZES: [(u64, Text); 6] = [
    (0, words::EMPTY),
    (1, words::UNDER_1_MB),
    (MB, words::UNDER_10_MB),
    (10 * MB, words::UNDER_100_MB),
    (100 * MB, words::UNDER_1_GB),
    (1024 * MB, words::OVER_1_GB),
];

const MINUTE: u64 = 60_000;
const LENGTHS: [(u64, Text); 5] = [
    (0, columns::UNDER_1_MIN),
    (MINUTE, columns::UNDER_5_MIN),
    (5 * MINUTE, columns::UNDER_20_MIN),
    (20 * MINUTE, columns::UNDER_1_H),
    (60 * MINUTE, columns::OVER_1_H),
];
const PIXELS: [(u64, Text); 4] = [
    (0, columns::UNDER_1_MP),
    (1_000_000, columns::UNDER_5_MP),
    (5_000_000, columns::UNDER_15_MP),
    (15_000_000, columns::OVER_15_MP),
];

/// The last one that begins at this number or before.
fn step(all: &[(u64, Text)], number: u64) -> u8 {
    all.partition_point(|s| s.0 <= number).saturating_sub(1) as u8
}

impl Label {
    pub fn text(&self) -> String {
        let text = match self {
            Label::Digits => words::DIGITS,
            Label::Letter(c) => return String::from_utf16_lossy(&[*c]).to_uppercase(),
            Label::Other => words::OTHER,
            Label::Undated => words::UNDATED,
            Label::Year(year) => return year.to_string(),
            Label::ThisYear => words::THIS_YEAR,
            Label::ThisMonth => words::THIS_MONTH,
            Label::LastWeek => words::LAST_WEEK,
            Label::ThisWeek => words::THIS_WEEK,
            Label::Yesterday => words::YESTERDAY,
            Label::Today => words::TODAY,
            Label::Folders => words::FOLDERS,
            Label::Size(n) => SIZES[*n as usize].1,
            Label::Type(name) | Label::Text(name) => return String::from_utf16_lossy(name),
            Label::Length(n) => LENGTHS[*n as usize].1,
            Label::Pixels(n) => PIXELS[*n as usize].1,
            Label::Rate(n) => return details::rate(*n),
            Label::Unknown => columns::UNKNOWN,
        };
        text.now().into()
    }

    pub fn of_name(folded: &[u16]) -> Label {
        match folded.first() {
            Some(0x30..=0x39) => Label::Digits,
            Some(&c @ 0x61..=0x7A) => Label::Letter(c),
            _ => Label::Other,
        }
    }

    pub fn of_size(bytes: u64) -> Label {
        Label::Size(step(&SIZES, bytes))
    }

    /// For what was read from a file.
    pub fn of_value(by: Column, value: Option<Value>, days: &Days) -> Label {
        match (by, value) {
            (Column::Length, Some(Value::Number(n))) => Label::Length(step(&LENGTHS, n)),
            (Column::Pixels, Some(Value::Number(n))) => Label::Pixels(step(&PIXELS, n)),
            (Column::Rate, Some(Value::Number(n))) => Label::Rate(n as u32),
            (Column::Taken, Some(Value::Number(n))) => days.of(n),
            (Column::Title, Some(Value::Text(text))) => {
                let mut folded = Vec::new();
                sort::fold_into(&text[..1], &mut folded);
                Label::of_name(&folded)
            }
            (_, Some(Value::Text(text))) => Label::Text(text.into()),
            _ => Label::Unknown,
        }
    }
}

/// The groups of one kind, by their beginnings in Windows' time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Days {
    /// The earliest first.
    starts: Vec<(u64, Label)>,
    today: Day,
}

/// Dates from before this year are of files that have none, more likely than not.
const FIRST_YEAR: u16 = 1980;

/// A day as people write it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Day {
    /// Days since the first of January 1601, which was a Monday.
    pub fn number(self) -> i64 {
        // Years that begin in March have the odd day at their end.
        let (y, m) = (self.year as i64, self.month as i64);
        let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
        let before = |y: i64| 365 * y + y / 4 - y / 100 + y / 400;
        before(y) - before(1600) + (153 * m + 2) / 5 + self.day as i64 - 1 - 306
    }

    pub fn from_number(n: i64) -> Day {
        // Never less than what it really is, and at most two years off.
        let mut year = (1601 + n.max(0) / 365) as u16;
        let first = |year| Day {
            year,
            month: 1,
            day: 1,
        };
        while first(year).number() > n {
            year -= 1;
        }
        let month = |month| Day {
            month,
            ..first(year)
        };
        let last = (1..=12).rfind(|&m| month(m).number() <= n);
        let month = month(last.unwrap_or(1));
        Day {
            day: (n - month.number() + 1) as u8,
            ..month
        }
    }
}

impl Days {
    /// `begins` says when a day begins, in Windows' time.
    pub fn new(today: Day, begins: impl Fn(Day) -> u64) -> Days {
        let now = today.number();
        let monday = now - now.rem_euclid(7);
        let on = |n: i64| begins(Day::from_number(n));
        let mut starts = vec![(0, Label::Undated)];
        let first = |year, month| Day {
            year,
            month,
            day: 1,
        };
        starts.extend((FIRST_YEAR..today.year).map(|y| (begins(first(y, 1)), Label::Year(y))));
        starts.push((begins(first(today.year, 1)), Label::ThisYear));
        for (start, label) in [
            (begins(first(today.year, today.month)), Label::ThisMonth),
            (on(monday - 7), Label::LastWeek),
            (on(monday), Label::ThisWeek),
            (on(now - 1), Label::Yesterday),
            (on(now), Label::Today),
        ] {
            // Where the days of two overlap, the one that says it more exactly is right.
            while starts.last().is_some_and(|s| s.0 >= start) {
                starts.pop();
            }
            starts.push((start, label));
        }
        Days { starts, today }
    }

    /// The same for times that were written down by the clock of wherever that was, as cameras do.
    pub fn by_the_clock(&self) -> Days {
        const DAY: i64 = 864_000_000_000;
        Days::new(self.today, |day| (day.number() * DAY) as u64)
    }

    pub fn of(&self, modified: u64) -> Label {
        let n = self.starts.partition_point(|s| s.0 <= modified);
        let found = self.starts.get(n.saturating_sub(1));
        found.map_or(Label::Undated, |s| s.1.clone())
    }
}

/// One group in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub label: Label,
    /// The place of its first item among those that are shown.
    pub start: usize,
    /// How many items belong to it, whether they are shown or not.
    pub count: usize,
    pub folded: bool,
}

/// Whether groups go from the last to the first: what is new or large comes first, unless the files themselves are in order by
/// the same thing.
pub fn reversed(order: Order) -> bool {
    match order.group {
        Some(by) if by == order.by => order.descending,
        by => by.is_some_and(large_first),
    }
}

/// Whether people look for the newest or the largest first.
pub fn large_first(by: Column) -> bool {
    use Column::*;
    matches!(by, Date | Created | Taken | Size | Length | Pixels | Rate)
}

/// Where a group of nothing but folders goes, before or after all others, whichever way those go. Zero is among them.
pub fn folders_at(dirs: Dirs) -> i8 {
    match dirs {
        Dirs::First => -1,
        Dirs::Mixed => 0,
        Dirs::Last => 1,
    }
}

/// The groups on screen, with what is needed to find the place of each. Copies share it.
#[derive(Debug, Default)]
pub struct Parts {
    pub all: Vec<Part>,
    /// For how many columns the rows were counted, and how many there are above each group. The last number is that of all rows.
    rows: RefCell<(usize, Vec<usize>)>,
}

impl Parts {
    pub fn new(all: Vec<Part>) -> Parts {
        Parts {
            all,
            rows: RefCell::default(),
        }
    }

    /// The first item after a group.
    pub fn end(&self, k: usize) -> usize {
        let part = &self.all[k];
        part.start + if part.folded { 0 } else { part.count }
    }

    /// The group of an item, or the last one for what comes after all of them.
    pub fn of(&self, i: usize) -> usize {
        // Of several that begin at the same place, only the last one has items.
        self.all.partition_point(|p| p.start <= i).max(1) - 1
    }

    /// How many rows are above each group.
    pub fn rows(&self, columns: usize) -> Ref<'_, Vec<usize>> {
        if self.rows.borrow().0 != columns {
            let mut above = 0;
            let mut rows = vec![0];
            for k in 0..self.all.len() {
                above += (self.end(k) - self.all[k].start).div_ceil(columns);
                rows.push(above);
            }
            *self.rows.borrow_mut() = (columns, rows);
        }
        Ref::map(self.rows.borrow(), |r| &r.1)
    }
}

/// For so many folders it is known which groups are folded.
const MOST: usize = 100;

/// Which groups are folded, for each folder and each kind of group, until the program ends.
#[derive(Debug, Default)]
pub struct Folds {
    /// The one changed last is at the end.
    all: VecDeque<(Vec<u16>, Column, Vec<Label>)>,
}

impl Folds {
    fn at(&self, folder: &[u16], by: Column) -> Option<usize> {
        let mut all = self.all.iter();
        all.position(|f| f.1 == by && guard::same(&f.0, folder))
    }

    pub fn of(&self, folder: &[u16], by: Column) -> Vec<Label> {
        let at = self.at(folder, by);
        at.map_or(Vec::new(), |at| self.all[at].2.clone())
    }

    pub fn keep(&mut self, folder: &[u16], by: Column, folded: &[Label]) {
        if let Some(at) = self.at(folder, by) {
            self.all.remove(at);
        }
        if !folded.is_empty() {
            self.all.push_back((folder.to_vec(), by, folded.to_vec()));
        }
        if self.all.len() > MOST {
            self.all.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: u16, month: u8, day: u8) -> Day {
        Day { year, month, day }
    }

    /// As if every day began at midnight in Greenwich.
    fn begins(d: Day) -> u64 {
        d.number() as u64 * 864_000_000_000
    }

    #[test]
    fn days_are_counted_right() {
        assert_eq!(day(1601, 1, 1).number(), 0);
        assert_eq!(day(1970, 1, 1).number(), 134_774);
        for n in (0..200_000).step_by(17) {
            assert_eq!(Day::from_number(n).number(), n);
        }
        for d in [day(2024, 2, 29), day(2000, 12, 31), day(2100, 3, 1)] {
            assert_eq!(Day::from_number(d.number()), d);
        }
        // A Monday.
        assert_eq!(day(2026, 12, 21).number() % 7, 0);
    }

    #[test]
    fn dates_have_the_group_that_says_most() {
        let of = |today: Day, d: Day| Days::new(today, begins).of(begins(d) + 5);
        let wednesday = day(2026, 12, 23);
        for (d, label) in [
            (day(2027, 5, 1), Label::Today),
            (wednesday, Label::Today),
            (day(2026, 12, 22), Label::Yesterday),
            (day(2026, 12, 21), Label::ThisWeek),
            (day(2026, 12, 20), Label::LastWeek),
            (day(2026, 12, 14), Label::LastWeek),
            (day(2026, 12, 13), Label::ThisMonth),
            (day(2026, 11, 30), Label::ThisYear),
            (day(2026, 1, 1), Label::ThisYear),
            (day(2025, 12, 31), Label::Year(2025)),
            (day(1980, 1, 1), Label::Year(1980)),
            (day(1970, 1, 1), Label::Undated),
        ] {
            assert_eq!(of(wednesday, d), label, "{d:?}");
        }
        // On a Monday, yesterday was last week. Early in a month and a year, last week began before both.
        let monday = day(2024, 1, 1);
        assert_eq!(of(monday, day(2023, 12, 31)), Label::Yesterday);
        assert_eq!(of(monday, day(2023, 12, 30)), Label::LastWeek);
        assert_eq!(of(monday, day(2023, 12, 24)), Label::Year(2023));
        assert_eq!(of(day(2024, 1, 3), day(2024, 1, 1)), Label::ThisWeek);
        assert_eq!(Days::default().of(7), Label::Undated);
    }

    #[test]
    fn names_and_sizes() {
        let name = |s: &str| Label::of_name(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(name("2 apples"), Label::Digits);
        assert_eq!(name("apple").text(), "A");
        assert_eq!(name("_draft"), Label::Other);
        assert_eq!(name("日本"), Label::Other);
        for (bytes, n) in [
            (0, 0),
            (1, 1),
            (MB - 1, 1),
            (MB, 2),
            (10 * MB, 3),
            (100 * MB, 4),
            (1024 * MB, 5),
            (u64::MAX, 5),
        ] {
            assert_eq!(Label::of_size(bytes), Label::Size(n));
        }
    }

    #[test]
    fn folded_groups_are_known_for_some_folders() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let mut f = Folds::default();
        f.keep(&w(r"C:\Foto"), Column::Name, &[Label::Digits]);
        assert_eq!(f.of(&w(r"c:\foto"), Column::Name), [Label::Digits]);
        assert!(f.of(&w(r"C:\Foto"), Column::Size).is_empty());
        for n in 0..MOST - 1 {
            f.keep(&w(&n.to_string()), Column::Name, &[Label::Other]);
        }
        assert!(!f.of(&w(r"C:\Foto"), Column::Name).is_empty());
        f.keep(&w("more"), Column::Name, &[Label::Other]);
        assert!(f.of(&w(r"C:\Foto"), Column::Name).is_empty());
        f.keep(&w("more"), Column::Name, &[]);
        assert_eq!(f.all.len(), MOST - 1);
    }
}
