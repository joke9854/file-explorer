//! Which rows our right-click menus have, in which order, and where lines are between them. What the rows say and do is in
//! `win/popup.rs`. The person can hide rows and put them in another order, for each of the three menus.

/// For what a menu is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    /// Files, also with folders among them.
    #[default]
    Files,
    /// Only folders, and drives.
    Folders,
    /// The empty place in a folder.
    Place,
}

pub const ALL: [Which; 3] = [Which::Files, Which::Folders, Which::Place];

/// A row, or what stands together as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Open,
    OpenTab,
    OpenOther,
    OpenWith,
    Admin,
    Eject,
    ShowIn,
    Paste,
    CopyPath,
    Pin,
    Enclose,
    /// Compressing, or extracting.
    Archive,
    New,
    Undo,
    Sort,
    Group,
    Grid,
    List,
    LikeAll,
    SelectAll,
    Refresh,
    EmptyBin,
    /// Everything of other programs.
    Programs,
    Unblock,
    Hide,
    ShowAgain,
    WhoUses,
    Properties,
    /// The menu of Windows. It is always there, so that nothing gets out of reach.
    Whole,
}

use Entry::*;

/// How they are called in the settings file. That must never change.
const NAMES: [(Entry, &str); 29] = [
    (Open, "open"),
    (OpenTab, "tab"),
    (OpenOther, "pane"),
    (OpenWith, "with"),
    (Admin, "admin"),
    (Eject, "eject"),
    (ShowIn, "show-in"),
    (Paste, "paste"),
    (CopyPath, "path"),
    (Pin, "favourite"),
    (Enclose, "enclose"),
    (Archive, "archive"),
    (New, "new"),
    (Undo, "undo"),
    (Sort, "sort"),
    (Group, "group"),
    (Grid, "grid"),
    (List, "list"),
    (LikeAll, "like-all"),
    (SelectAll, "select-all"),
    (Refresh, "refresh"),
    (EmptyBin, "empty-bin"),
    (Programs, "programs"),
    (Unblock, "unblock"),
    (Hide, "hide"),
    (ShowAgain, "show"),
    (WhoUses, "who"),
    (Properties, "properties"),
    (Whole, "windows"),
];

/// The usual order, in groups with a line between them.
const FILES: [&[Entry]; 5] = [
    &[Open, OpenWith, Admin, ShowIn],
    &[CopyPath, Pin],
    &[Enclose, Archive],
    &[Programs],
    &[Unblock, Hide, ShowAgain, WhoUses, Properties, Whole],
];
const FOLDERS: [&[Entry]; 5] = [
    &[Open, OpenTab, OpenOther, Eject, ShowIn],
    &[Paste, CopyPath, Pin],
    &[Enclose, Archive],
    &[Programs],
    &[Hide, ShowAgain, WhoUses, Properties, Whole],
];
const PLACE: [&[Entry]; 6] = [
    &[New, Paste, Undo],
    &[Sort, Group, Grid, List, LikeAll],
    &[SelectAll, Refresh],
    &[EmptyBin],
    &[Programs],
    &[Properties, Whole],
];

impl Which {
    fn groups(self) -> &'static [&'static [Entry]] {
        match self {
            Which::Files => &FILES,
            Which::Folders => &FOLDERS,
            Which::Place => &PLACE,
        }
    }

    fn usual(self) -> impl Iterator<Item = Entry> {
        self.groups().iter().flat_map(|g| g.iter().copied())
    }

    fn group_of(self, entry: Entry) -> usize {
        let of = self.groups().iter().position(|g| g.contains(&entry));
        of.unwrap_or(usize::MAX)
    }

    fn name(self) -> &'static str {
        match self {
            Which::Files => "files",
            Which::Folders => "folders",
            Which::Place => "place",
        }
    }
}

/// One of the menus: its rows in their order, and whether each is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Rows {
    which: Which,
    all: Vec<(Entry, bool)>,
}

impl Rows {
    pub fn usual(which: Which) -> Rows {
        Rows {
            which,
            all: which.usual().map(|e| (e, true)).collect(),
        }
    }

    pub fn all(&self) -> &[(Entry, bool)] {
        &self.all
    }

    pub fn is_usual(&self) -> bool {
        *self == Rows::usual(self.which)
    }

    /// Hides a row or shows it again.
    pub fn switch(&mut self, i: usize) {
        if let Some((entry, on)) = self.all.get_mut(i)
            && *entry != Whole
        {
            *on = !*on;
        }
    }

    /// Takes a row to another place among the others.
    pub fn take_to(&mut self, from: usize, to: usize) {
        if from < self.all.len() && to < self.all.len() {
            let row = self.all.remove(from);
            self.all.insert(to, row);
        }
    }

    /// The rows that are shown, each with the number of its group. Where that changes, there is a line.
    ///
    /// A row belongs to its usual group as long as it stands beside another one of it. If it was moved away from them, it belongs to
    /// the row above it, so that it does not get a line on both sides.
    pub fn grouped(&self) -> Vec<(Entry, usize)> {
        let of = |i: usize| self.all.get(i).map(|e| self.which.group_of(e.0));
        let programs = self.which.group_of(Programs);
        let mut groups: Vec<Option<usize>> = (0..self.all.len())
            .map(|i| {
                let own = of(i);
                let alone = own.is_some_and(|g| self.which.groups()[g].len() == 1);
                let beside = i > 0 && of(i - 1) == own || of(i + 1) == own;
                own.filter(|_| alone || beside)
            })
            .collect();
        // What programs have stays by itself.
        let gives = |g: &usize| *g != programs;
        for i in 0..groups.len() {
            if groups[i].is_none() {
                let above = i.checked_sub(1).and_then(|i| groups[i]).filter(gives);
                let below = || groups[i..].iter().flatten().next().copied().filter(gives);
                groups[i] = above.or_else(below).or(of(i));
            }
        }
        let shown = self.all.iter().zip(groups).filter(|(e, _)| e.1);
        shown.map(|(e, g)| (e.0, g.unwrap_or(0))).collect()
    }

    /// A line for the settings file, if anything was changed.
    pub fn write(&self, out: &mut String) {
        if self.is_usual() {
            return;
        }
        *out += "menu ";
        *out += self.which.name();
        for (entry, on) in &self.all {
            let name = NAMES.iter().find(|n| n.0 == *entry).map_or("", |n| n.1);
            *out += if *on { " " } else { " -" };
            *out += name;
        }
        *out += "\n";
    }

    /// Takes such a line. Rows that it does not name, because they are new, come after the one that is usually before them.
    fn read(which: Which, text: &str) -> Rows {
        let mut all: Vec<(Entry, bool)> = Vec::new();
        for word in text.split_whitespace() {
            let name = word.strip_prefix('-').unwrap_or(word);
            let entry = NAMES.iter().find(|n| n.1 == name).map(|n| n.0);
            let Some(entry) = entry.filter(|&e| which.usual().any(|u| u == e)) else {
                continue;
            };
            if !all.iter().any(|a| a.0 == entry) {
                all.push((entry, name.len() == word.len() || entry == Whole));
            }
        }
        let mut before = None;
        for entry in which.usual() {
            if !all.iter().any(|a| a.0 == entry) {
                let at = before.and_then(|b| all.iter().position(|a| a.0 == b));
                all.insert(at.map_or(0, |at| at + 1), (entry, true));
            }
            before = Some(entry);
        }
        Rows { which, all }
    }
}

/// All menus.
#[derive(Clone, Debug, PartialEq)]
pub struct Menus([Rows; 3]);

impl Default for Menus {
    fn default() -> Self {
        Menus(ALL.map(Rows::usual))
    }
}

impl Menus {
    pub fn of(&self, which: Which) -> &Rows {
        &self.0[which as usize]
    }

    pub fn of_mut(&mut self, which: Which) -> &mut Rows {
        &mut self.0[which as usize]
    }

    pub fn write(&self, out: &mut String) {
        self.0.iter().for_each(|rows| rows.write(out));
    }

    /// Takes a line of the settings file without its first word.
    pub fn read(&mut self, text: &str) {
        let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
        if let Some(&which) = ALL.iter().find(|w| w.name() == name) {
            *self.of_mut(which) = Rows::read(which, rest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(rows: &Rows) -> String {
        let mut out = String::new();
        rows.write(&mut out);
        out
    }

    fn at(rows: &Rows, entry: Entry) -> usize {
        rows.all().iter().position(|e| e.0 == entry).unwrap()
    }

    /// The rows with "|" where a line is.
    fn lines(rows: &Rows) -> Vec<Vec<Entry>> {
        let mut out: Vec<(usize, Vec<Entry>)> = Vec::new();
        for (entry, group) in rows.grouped() {
            match out.last_mut().filter(|l| l.0 == group) {
                Some(last) => last.1.push(entry),
                None => out.push((group, vec![entry])),
            }
        }
        out.into_iter().map(|l| l.1).collect()
    }

    #[test]
    fn the_usual_ones_are_as_they_were() {
        for which in ALL {
            let rows = Rows::usual(which);
            assert_eq!(lines(&rows), which.groups());
            assert!(rows.is_usual() && line(&rows).is_empty());
            // Every row has a name, and no two the same.
            for entry in which.usual() {
                assert_eq!(NAMES.iter().filter(|n| n.0 == entry).count(), 1);
                assert_eq!(which.usual().filter(|e| *e == entry).count(), 1);
            }
        }
        let mut names: Vec<_> = NAMES.iter().map(|n| n.1).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), NAMES.len());
    }

    #[test]
    fn what_is_changed_is_kept() {
        let mut menus = Menus::default();
        let mut nothing = String::new();
        menus.write(&mut nothing);
        assert!(nothing.is_empty());
        let files = menus.of_mut(Which::Files);
        files.take_to(at(files, Hide), 0);
        files.switch(at(files, Pin));
        let place = menus.of_mut(Which::Place);
        place.switch(at(place, Undo));
        let mut out = String::new();
        menus.write(&mut out);
        assert_eq!(out.lines().count(), 2);
        assert!(out.starts_with("menu files hide open with"));
        assert!(out.contains(" -favourite ") && out.contains(" -undo "));
        let mut read = Menus::default();
        out.lines()
            .for_each(|l| read.read(l.strip_prefix("menu ").unwrap()));
        assert_eq!(read, menus);
        *read.of_mut(Which::Files) = Rows::usual(Which::Files);
        assert!(read.of(Which::Files).is_usual() && !read.of(Which::Place).is_usual());
    }

    #[test]
    fn a_file_that_says_something_else_is_no_harm() {
        let all = Rows::usual(Which::Folders);
        for text in ["", "what -ever - --open", "-windows"] {
            let read = Rows::read(Which::Folders, text);
            assert_eq!(read.all().len(), all.all().len(), "{text}");
            assert!(read.all().contains(&(Whole, true)));
        }
        // Twice, and one that is not in this menu.
        let read = Rows::read(Which::Folders, "open open -refresh undo -open tab");
        assert!(read.is_usual(), "{read:?}");
        let mut menus = Menus::default();
        for text in ["", "files", "elsewhere open", " "] {
            menus.read(text);
        }
        assert_eq!(menus, Menus::default());
    }

    #[test]
    fn a_new_row_comes_to_its_usual_place() {
        // As an older version wrote it, without "who" and "open".
        let old = "windows properties -hide show unblock programs archive enclose favourite path show-in admin with";
        let read = Rows::read(Which::Files, old);
        assert_eq!(at(&read, WhoUses), at(&read, ShowAgain) + 1);
        assert_eq!(at(&read, Open), 0);
        assert_eq!(at(&read, Whole), 1);
        assert!(!read.all()[at(&read, Hide)].1);
    }

    #[test]
    fn lines_go_along() {
        let usual = Rows::usual(Which::Files);
        // The only one of its group here belongs to the row above it.
        let mut rows = usual.clone();
        rows.take_to(at(&rows, Properties), 1);
        let all = lines(&rows);
        assert_eq!(all.len(), 5);
        assert_eq!(all[0], [Open, Properties, OpenWith, Admin, ShowIn]);
        // At the top there is none above.
        let mut rows = usual.clone();
        rows.take_to(at(&rows, Hide), 0);
        assert_eq!(lines(&rows)[0], [Hide, Open, OpenWith, Admin, ShowIn]);
        // What programs have stays by itself, wherever it is.
        let mut rows = usual.clone();
        rows.take_to(at(&rows, Programs), 0);
        rows.take_to(at(&rows, Pin), 1);
        let all = lines(&rows);
        assert_eq!(all[0], [Programs]);
        // What is left of a group of two has no line of its own either.
        assert_eq!(all[1], [Pin, Open, OpenWith, Admin, ShowIn, CopyPath]);
        // A whole group leaves no line behind, and neither does all of it.
        let mut rows = usual.clone();
        rows.switch(at(&rows, CopyPath));
        rows.switch(at(&rows, Pin));
        assert_eq!(lines(&rows).len(), 4);
        for i in 0..rows.all().len() {
            if rows.all()[i].1 {
                rows.switch(i);
            }
        }
        assert_eq!(lines(&rows), [[Whole]]);
    }

    #[test]
    fn no_order_has_lines_that_mean_nothing() {
        // Everything to everywhere: groups may be many, but never more than rows, and none is empty.
        for which in ALL {
            let n = Rows::usual(which).all().len();
            for from in 0..n {
                for to in 0..n {
                    let mut rows = Rows::usual(which);
                    rows.take_to(from, to);
                    let all = lines(&rows);
                    assert!(all.iter().all(|l| !l.is_empty()));
                    assert_eq!(all.iter().map(Vec::len).sum::<usize>(), n);
                    // One that is moved makes at most one group more: it can part another group only with programs.
                    assert!(all.len() <= which.groups().len() + 1, "{all:?}");
                    let moved = rows.all()[to].0;
                    rows.take_to(at(&rows, moved), from);
                    assert!(rows.is_usual());
                }
            }
        }
        let mut rows = Rows::usual(Which::Place);
        rows.take_to(99, 0);
        rows.switch(99);
        assert!(rows.is_usual());
    }
}
