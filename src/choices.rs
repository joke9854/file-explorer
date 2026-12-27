//! What the person chose in the settings, and the folders that have an order or a view of their own.

use std::fmt::Write;

use crate::grid::{self, ICONS};
use crate::guard;
use crate::listing::{Column, Dirs, Location, Order, wide};
use crate::session::{escape, number, unescape};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Dark or light, whatever Windows is set to.
    #[default]
    Windows,
    Dark,
    Light,
    FrostedLight,
    FrostedDark,
}

/// The accent colour: that of Windows or one of ours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    Windows,
    Amber,
    Green,
    Pink,
    Violet,
}

/// How far one click of the wheel goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wheel {
    Short,
    #[default]
    Normal,
    Long,
    /// As many lines as Windows is set to.
    Windows,
}

impl Wheel {
    /// How many lines one click is, unless that is for Windows to say.
    pub fn lines(self) -> Option<u32> {
        match self {
            Wheel::Short => Some(2),
            Wheel::Normal => Some(3),
            Wheel::Long => Some(4),
            Wheel::Windows => None,
        }
    }
}

/// The sizes for names and facts. What is pressed or typed in is always 1 larger.
pub const TEXTS: [f32; 7] = [11.0, 12.0, 12.5, 13.0, 13.5, 14.0, 15.0];
const USUAL_TEXT: usize = 1;
/// How many lines a name in the grid may have while it is not selected.
pub const LINES: [usize; 3] = [2, 3, 5];

/// How the files of a folder are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub list: bool,
    pub order: Order,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub theme: Theme,
    pub accent: Accent,
    /// A number in `TEXTS`.
    pub text: usize,
    pub lines: usize,
    /// The size of the pictures in the grid, as a number in `ICONS`.
    pub level: usize,
    /// For every folder that has nothing of its own.
    pub look: Look,
    /// Recent files on Home.
    pub recent: bool,
    pub wheel: Wheel,
    /// Tabs, folders and the preview move. Never when animations are turned off in Windows.
    pub movement: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Choices {
            theme: Theme::default(),
            accent: Accent::default(),
            text: USUAL_TEXT,
            lines: grid::USUAL_LINES,
            level: 0,
            look: Look::default(),
            recent: false,
            wheel: Wheel::default(),
            movement: true,
        }
    }
}

const THEMES: [(Theme, &str); 5] = [
    (Theme::Windows, "windows"),
    (Theme::Dark, "dark"),
    (Theme::Light, "light"),
    (Theme::FrostedLight, "frosted-light"),
    (Theme::FrostedDark, "frosted-dark"),
];
pub const ACCENTS: [Accent; 5] = [
    Accent::Windows,
    Accent::Amber,
    Accent::Green,
    Accent::Pink,
    Accent::Violet,
];
const ACCENT_WORDS: [(Accent, &str); 5] = [
    (Accent::Windows, "windows"),
    (Accent::Amber, "amber"),
    (Accent::Green, "green"),
    (Accent::Pink, "pink"),
    (Accent::Violet, "violet"),
];
const WHEELS: [(Wheel, &str); 4] = [
    (Wheel::Short, "short"),
    (Wheel::Normal, "normal"),
    (Wheel::Long, "long"),
    (Wheel::Windows, "windows"),
];
const DIRS: [(Dirs, &str); 3] = [
    (Dirs::First, "first"),
    (Dirs::Mixed, "mixed"),
    (Dirs::Last, "last"),
];
pub const COLUMNS: [(Column, &str); 4] = [
    (Column::Name, "name"),
    (Column::Date, "date"),
    (Column::Type, "type"),
    (Column::Size, "size"),
];

pub fn word<T: PartialEq>(all: &[(T, &'static str)], value: &T) -> &'static str {
    all.iter().find(|a| a.0 == *value).map_or(all[0].1, |a| a.1)
}

pub fn meant<T: Copy>(all: &[(T, &str)], word: &str) -> Option<T> {
    all.iter().find(|a| a.1 == word).map(|a| a.0)
}

fn view(list: bool) -> &'static str {
    if list { "list" } else { "grid" }
}

fn way(descending: bool) -> &'static str {
    if descending { "down" } else { "up" }
}

impl Choices {
    /// Every choice is written, so that a later version with other usual ones changes nothing here.
    pub fn write(&self, out: &mut String) {
        let yes = |on: bool| if on { "yes" } else { "no" };
        let Order {
            by,
            descending,
            dirs,
        } = self.look.order;
        let _ = write!(
            out,
            "theme {}\naccent {}\ntext {}\nlines {}\npictures {}\nlook {} {} {} {}\nrecent {}\nwheel {}\nmovement {}\n",
            word(&THEMES, &self.theme),
            word(&ACCENT_WORDS, &self.accent),
            TEXTS[self.text],
            self.lines,
            ICONS[self.level],
            view(self.look.list),
            word(&COLUMNS, &by),
            way(descending),
            word(&DIRS, &dirs),
            yes(self.recent),
            word(&WHEELS, &self.wheel),
            yes(self.movement),
        );
    }

    /// Takes one line of the settings file. Whatever cannot be understood leaves things as they are.
    pub fn read(&mut self, what: &str, rest: &str) {
        match what {
            "theme" => self.theme = meant(&THEMES, rest).unwrap_or(self.theme),
            "accent" => self.accent = meant(&ACCENT_WORDS, rest).unwrap_or(self.accent),
            "text" => {
                if let Some(size) = number(rest, 1.0, 100.0) {
                    let far = |i: &usize| (TEXTS[*i] - size).abs();
                    let near = (0..TEXTS.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
                    self.text = near.unwrap_or(USUAL_TEXT);
                }
            }
            "lines" => {
                let lines = rest.parse().ok().filter(|n| LINES.contains(n));
                self.lines = lines.unwrap_or(self.lines);
            }
            "pictures" => {
                if let Some(size) = number(rest, 1.0, 1000.0) {
                    self.level = grid::nearest_level(size);
                }
            }
            "look" => {
                let own = Own::read(rest);
                self.look = own.over(self.look);
            }
            "recent" => self.recent = rest == "yes",
            "wheel" => self.wheel = meant(&WHEELS, rest).unwrap_or(self.wheel),
            "movement" => self.movement = rest != "no",
            _ => {}
        }
    }
}

/// What a folder has of its own. The rest follows the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    pub list: Option<bool>,
    /// Changing one of them settles both, since a direction means something else for every column.
    pub order: Option<(Column, bool)>,
    pub dirs: Option<Dirs>,
}

impl Own {
    pub fn over(self, look: Look) -> Look {
        let (by, descending) = self.order.unwrap_or((look.order.by, look.order.descending));
        Look {
            list: self.list.unwrap_or(look.list),
            order: Order {
                by,
                descending,
                dirs: self.dirs.unwrap_or(look.order.dirs),
            },
        }
    }

    fn write(&self) -> String {
        let (by, down) = match self.order {
            Some((by, down)) => (word(&COLUMNS, &by), way(down)),
            None => ("-", "-"),
        };
        let list = self.list.map_or("-", view);
        let dirs = self.dirs.map_or("-", |d| word(&DIRS, &d));
        format!("{list} {by} {down} {dirs}")
    }

    fn read(text: &str) -> Own {
        let mut words = text.split(' ');
        let mut next = || words.next().unwrap_or_default();
        let list = meant(&[(true, "list"), (false, "grid")], next());
        let by = meant(&COLUMNS, next());
        let down = meant(&[(true, "down"), (false, "up")], next());
        Own {
            list,
            order: by.zip(down),
            dirs: meant(&DIRS, next()),
        }
    }
}

/// So many folders keep something of their own. Of more, those that were not opened for longest go.
const MOST: usize = 500;

/// The folders that have something of their own, the one opened last at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owns(Vec<(Vec<u16>, Own)>);

/// What stands for a place here. Home has no order; the list of drives is the empty path.
pub fn key(place: &Location) -> Option<Vec<u16>> {
    match place {
        Location::Home => None,
        Location::Drives => Some(Vec::new()),
        Location::Folder(path) => Some(wide(path.as_os_str())),
    }
}

impl Owns {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn at(&self, key: &[u16]) -> Option<usize> {
        // Nearly all differ in length already, which spares making a copy of each.
        self.0.iter().position(|o| guard::same(&o.0, key))
    }

    pub fn of(&self, place: &Location) -> Option<Own> {
        Some(self.0[self.at(&key(place)?)?].1)
    }

    /// The same, when the folder is being opened.
    pub fn open(&mut self, place: &Location) -> Option<Own> {
        let at = self.at(&key(place)?)?;
        self.0[at..].rotate_left(1);
        self.0.last().map(|o| o.1)
    }

    /// Lets a folder keep something of its own, besides what it has.
    pub fn keep(&mut self, place: &Location, change: impl FnOnce(&mut Own)) {
        let Some(key) = key(place) else { return };
        let mut own = self.open(place).unwrap_or_default();
        change(&mut own);
        match self.0.last_mut().filter(|o| guard::same(&o.0, &key)) {
            Some(last) => last.1 = own,
            None => self.0.push((key, own)),
        }
        let over = self.0.len().saturating_sub(MOST);
        self.0.drain(..over);
    }

    /// The folder follows the settings again. Returns what it had.
    pub fn give_up(&mut self, place: &Location) -> Option<Own> {
        let at = self.at(&key(place)?)?;
        Some(self.0.remove(at).1)
    }

    pub fn write(&self, out: &mut String) {
        for (path, own) in &self.0 {
            let _ = writeln!(out, "own {} {}", own.write(), escape(path));
        }
    }

    /// Takes one line of the settings file.
    pub fn read(&mut self, rest: &str) {
        // The path is last, because it may contain spaces.
        let Some((at, _)) = rest.match_indices(' ').nth(3) else {
            return;
        };
        let own = Own::read(&rest[..at]);
        if own != Own::default() && self.0.len() < MOST {
            self.0.push((unescape(&rest[at + 1..]), own));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> Location {
        Location::Folder(path.into())
    }

    #[test]
    fn every_choice_comes_back() {
        let mut c = Choices::default();
        let check = |c: &Choices| {
            let mut text = String::new();
            c.write(&mut text);
            let mut back = Choices::default();
            for line in text.lines() {
                let (what, rest) = line.split_once(' ').unwrap();
                back.read(what, rest);
            }
            assert_eq!(&back, c);
        };
        check(&c);
        for theme in THEMES {
            c.theme = theme.0;
            check(&c);
        }
        for accent in ACCENTS {
            c.accent = accent;
            check(&c);
        }
        for wheel in WHEELS {
            c.wheel = wheel.0;
            check(&c);
        }
        for text in 0..TEXTS.len() {
            c.text = text;
            check(&c);
        }
        for lines in LINES {
            c.lines = lines;
            check(&c);
        }
        for level in 0..ICONS.len() {
            c.level = level;
            check(&c);
        }
        c.recent = true;
        for (by, _) in COLUMNS {
            for (dirs, _) in DIRS {
                for on in [true, false] {
                    c.look = Look {
                        list: on,
                        order: Order {
                            by,
                            descending: !on,
                            dirs,
                        },
                    };
                    check(&c);
                }
            }
        }
    }

    #[test]
    fn nonsense_changes_nothing() {
        let mut c = Choices::default();
        for what in [
            "theme", "accent", "text", "lines", "pictures", "look", "wheel",
        ] {
            for rest in ["", " ", "x", "-1", "NaN", "inf", "4", "a b c d"] {
                if (what, rest) != ("text", "4") && (what, rest) != ("pictures", "4") {
                    c.read(what, rest);
                }
            }
        }
        assert_eq!(c, Choices::default());
        let mut owns = Owns::default();
        for rest in ["", "list", "list - - -", "- - - - C:\\a", "x y z w C:\\a"] {
            owns.read(rest);
        }
        assert!(owns.is_empty());
    }

    #[test]
    fn a_folder_keeps_only_what_was_changed_there() {
        let general = Look::default();
        let mut owns = Owns::default();
        let photos = folder(r"D:\Foto");
        assert_eq!(owns.of(&photos), None);
        owns.keep(&photos, |o| o.list = Some(true));
        let look = owns.of(&folder(r"d:\foto\")).unwrap().over(general);
        assert!(look.list && look.order == general.order);
        // The settings still say the rest.
        let by_date = Order {
            by: Column::Date,
            descending: true,
            dirs: Dirs::Mixed,
        };
        let general = Look {
            list: false,
            order: by_date,
        };
        let look = owns.of(&photos).unwrap().over(general);
        assert!(look.list && look.order == by_date);
        owns.keep(&photos, |o| o.order = Some((Column::Size, true)));
        let look = owns.of(&photos).unwrap().over(general);
        assert!(look.list && look.order.by == Column::Size && look.order.dirs == Dirs::Mixed);

        // The list of drives is a place like others, Home is none.
        owns.keep(&Location::Drives, |o| o.list = Some(true));
        owns.keep(&Location::Home, |o| o.list = Some(true));
        assert_eq!(owns.len(), 2);

        let mut text = String::new();
        owns.write(&mut text);
        let mut back = Owns::default();
        for line in text.lines() {
            back.read(line.strip_prefix("own ").unwrap());
        }
        assert_eq!(back, owns);

        assert!(owns.give_up(&photos).is_some() && owns.give_up(&photos).is_none());
        assert_eq!(owns.len(), 1);
    }

    #[test]
    fn those_not_opened_for_longest_go_first() {
        let mut owns = Owns::default();
        let place = |n: usize| folder(&format!(r"C:\{n} with spaces"));
        for n in 0..MOST {
            owns.keep(&place(n), |o| o.dirs = Some(Dirs::Last));
        }
        assert!(owns.open(&place(0)).is_some());
        owns.keep(&place(MOST), |o| o.dirs = Some(Dirs::Last));
        assert_eq!(owns.len(), MOST);
        assert!(owns.of(&place(0)).is_some() && owns.of(&place(1)).is_none());
        assert!(owns.of(&place(2)).is_some() && owns.of(&place(MOST)).is_some());
    }
}
