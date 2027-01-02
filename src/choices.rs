//! What the person chose in the settings, and the folders that have an order or a view of their own.

use crate::programs::{self, Program};
use crate::rows::Menus;
use crate::words::Language;
use std::collections::HashMap;
use std::fmt::Write;

use crate::bin;
use crate::folders::Looks;
use crate::frame::Columns;
use crate::grid::{self, Sizes, Space};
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

/// The language of all texts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speaks {
    /// The one of Windows, or English if there is no translation.
    #[default]
    Windows,
    Only(Language),
}

/// How usual folders and drives are drawn in the sidebar, on Home and in tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Icons {
    /// All in the colour for places.
    One,
    Lines,
    #[default]
    Full,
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

/// How tabs, folders and the preview move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Movement {
    Off,
    /// Our own way, which was the usual one until 0.8.10.
    Comet,
    #[default]
    Glint,
}

/// The kind of movement as in Glint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tempo {
    Quick,
    #[default]
    Usual,
    Slow,
    /// Goes a little past its place and back.
    Springy,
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
    /// The space between items.
    pub space: Space,
    /// The sizes of pictures, for every folder that has none of its own.
    pub sizes: Sizes,
    /// For every folder that has nothing of its own.
    pub look: Look,
    /// The standard view of the list, for every folder that has no columns of its own.
    pub columns: Columns,
    /// Recent files on Home.
    pub recent: bool,
    pub wheel: Wheel,
    /// Tabs, folders and the preview move. Never when animations are turned off in Windows.
    pub movement: Movement,
    pub tempo: Tempo,
    pub speaks: Speaks,
    /// How folders are drawn.
    pub folders: Looks,
    pub places: Icons,
    /// What other programs have had in the right-click menu, in the order of their entries.
    pub programs: Vec<Program>,
    /// The person has chosen among them, so nothing is chosen by itself any more.
    pub programs_chosen: bool,
    /// The rows of our own right-click menus.
    pub menus: Menus,
    /// Folders are counted when someone looks at them.
    pub weigh: bool,
    /// A bar below each of the largest things in a folder.
    pub bars: bool,
    /// While hidden files are not shown, they are one line among those things.
    pub hidden_line: bool,
    /// Items have a box for selecting several without a key.
    pub ticks: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Choices {
            theme: Theme::default(),
            accent: Accent::default(),
            text: USUAL_TEXT,
            lines: grid::USUAL_LINES,
            space: Space::default(),
            sizes: Sizes::default(),
            look: Look::default(),
            columns: Columns::default(),
            recent: false,
            wheel: Wheel::default(),
            movement: Movement::default(),
            tempo: Tempo::default(),
            speaks: Speaks::Windows,
            folders: Looks::default(),
            places: Icons::default(),
            programs: Vec::new(),
            programs_chosen: false,
            menus: Menus::default(),
            weigh: true,
            bars: false,
            hidden_line: true,
            ticks: true,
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
pub const SPACES: [(Space, &str); 3] = [
    (Space::Wide, "wide"),
    (Space::Normal, "normal"),
    (Space::Compact, "compact"),
];
const WHEELS: [(Wheel, &str); 4] = [
    (Wheel::Short, "short"),
    (Wheel::Normal, "normal"),
    (Wheel::Long, "long"),
    (Wheel::Windows, "windows"),
];
/// Every version until 0.8.10 wrote "movement yes" for whoever had never chosen, so that now means the new usual way.
/// Whoever chooses ours from 0.8.11 on gets a word of its own. Versions before 0.8.10 only look for "no".
const MOVEMENTS: [(Movement, &str); 4] = [
    (Movement::Off, "no"),
    (Movement::Comet, "comet"),
    (Movement::Glint, "glint"),
    (Movement::Glint, "yes"),
];
const TEMPOS: [(Tempo, &str); 4] = [
    (Tempo::Quick, "quick"),
    (Tempo::Usual, "usual"),
    (Tempo::Slow, "slow"),
    (Tempo::Springy, "springy"),
];
const FOLDERS: [(Looks, &str); 4] = [
    (Looks::Top, "top"),
    (Looks::Fan, "fan"),
    (Looks::Inside, "inside"),
    (Looks::Shut, "none"),
];
pub const PLACES: [(Icons, &str); 3] = [
    (Icons::One, "one"),
    (Icons::Lines, "lines"),
    (Icons::Full, "full"),
];
const SPEAKS: [(Speaks, &str); 3] = [
    (Speaks::Windows, "windows"),
    (Speaks::Only(Language::English), "en"),
    (Speaks::Only(Language::Italian), "it"),
];
const DIRS: [(Dirs, &str); 3] = [
    (Dirs::First, "first"),
    (Dirs::Mixed, "mixed"),
    (Dirs::Last, "last"),
];
/// Until 0.8.14 there were only the first four, and settings offer the first five: the others are not in every folder.
pub const COLUMNS: [(Column, &str); 14] = [
    (Column::Name, "name"),
    (Column::Date, "date"),
    (Column::Type, "type"),
    (Column::Size, "size"),
    (Column::Created, "created"),
    (Column::Length, "length"),
    (Column::Pixels, "dimensions"),
    (Column::Taken, "taken"),
    (Column::Artist, "artist"),
    (Column::Album, "album"),
    (Column::Title, "title"),
    (Column::Rate, "rate"),
    // Only in the Recycle Bin.
    (Column::Where, "where"),
    (Column::Deleted, "deleted"),
];
/// Those that every file has.
pub const EVERYWHERE: usize = 5;

/// Without groups, and then as in `COLUMNS`.
pub const GROUPS: [(Option<Column>, &str); 14] = [
    (None, "none"),
    (Some(Column::Name), "name"),
    (Some(Column::Date), "date"),
    (Some(Column::Type), "type"),
    (Some(Column::Size), "size"),
    (Some(Column::Created), "created"),
    (Some(Column::Length), "length"),
    (Some(Column::Pixels), "dimensions"),
    (Some(Column::Taken), "taken"),
    (Some(Column::Artist), "artist"),
    (Some(Column::Album), "album"),
    (Some(Column::Title), "title"),
    (Some(Column::Rate), "rate"),
    // Only in the Recycle Bin.
    (Some(Column::Deleted), "deleted"),
];

pub fn word<T: PartialEq>(all: &[(T, &'static str)], value: &T) -> &'static str {
    all.iter().find(|a| a.0 == *value).map_or(all[0].1, |a| a.1)
}

pub fn meant<T: Copy>(all: &[(T, &str)], word: &str) -> Option<T> {
    all.iter().find(|a| a.1 == word).map(|a| a.0)
}

const VIEWS: [(bool, &str); 2] = [(true, "list"), (false, "grid")];
/// Stands for the view in what a folder has of its own.
const PLAIN: &str = "settings";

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
            group,
        } = self.look.order;
        let _ = write!(
            out,
            "theme {}\naccent {}\ntext {}\nlines {}\npictures {}\nlook {} {} {} {}\nrecent {}\nwheel {}\nmovement {}\nlanguage {}\ngroups {}\nrows {}\nfolders {}\nplaces {}\nspace {}\nweigh {}\nbars {}\nhidden-line {}\ntempo {}\nboxes {}\n",
            word(&THEMES, &self.theme),
            word(&ACCENT_WORDS, &self.accent),
            TEXTS[self.text],
            self.lines,
            self.sizes.grid,
            view(self.look.list),
            word(&COLUMNS, &by),
            way(descending),
            word(&DIRS, &dirs),
            yes(self.recent),
            word(&WHEELS, &self.wheel),
            word(&MOVEMENTS, &self.movement),
            word(&SPEAKS, &self.speaks),
            word(&GROUPS, &group),
            self.sizes.list,
            word(&FOLDERS, &self.folders),
            word(&PLACES, &self.places),
            word(&SPACES, &self.space),
            yes(self.weigh),
            yes(self.bars),
            yes(self.hidden_line),
            word(&TEMPOS, &self.tempo),
            yes(self.ticks),
        );
        if self.programs_chosen {
            *out += "programs chosen\n";
        }
        // Always, since without it the widths of a pane are taken over.
        let _ = writeln!(out, "standard {}", write_columns(&self.columns));
        programs::write(&self.programs, out);
        self.menus.write(out);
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
                    self.sizes = self.sizes.with(false, size.round() as u32);
                }
            }
            "look" => {
                let own = Own::read(rest);
                self.look = own.over(self.look);
            }
            "recent" => self.recent = rest == "yes",
            "wheel" => self.wheel = meant(&WHEELS, rest).unwrap_or(self.wheel),
            "groups" => {
                self.look.order.group = meant(&GROUPS, rest).unwrap_or(self.look.order.group)
            }
            "language" => self.speaks = meant(&SPEAKS, rest).unwrap_or(self.speaks),
            "rows" => {
                if let Some(size) = number(rest, 1.0, 1000.0) {
                    self.sizes = self.sizes.with(true, size.round() as u32);
                }
            }
            "folders" => self.folders = meant(&FOLDERS, rest).unwrap_or(self.folders),
            "places" => self.places = meant(&PLACES, rest).unwrap_or(self.places),
            "space" => self.space = meant(&SPACES, rest).unwrap_or(self.space),
            // Before 0.8.5 pictures only looked out of folders under the mouse. Whoever had turned that off gets none now.
            "peek" if rest == "no" => self.folders = Looks::Shut,
            "program" => programs::read(&mut self.programs, rest),
            "menu" => self.menus.read(rest),
            "standard" => self.columns = read_columns(rest),
            "programs" => self.programs_chosen = rest == "chosen",
            "movement" => self.movement = meant(&MOVEMENTS, rest).unwrap_or(self.movement),
            "tempo" => self.tempo = meant(&TEMPOS, rest).unwrap_or(self.tempo),
            "weigh" => self.weigh = rest != "no",
            "bars" => self.bars = rest == "yes",
            "boxes" => self.ticks = rest != "no",
            "hidden-line" => self.hidden_line = rest != "no",
            _ => {}
        }
    }
}

fn write_columns(columns: &Columns) -> String {
    columns.write(|c| word(&COLUMNS, &c))
}

fn read_columns(text: &str) -> Columns {
    Columns::read(text, |name| meant(&COLUMNS, name))
}

/// The size of pictures that a folder has of its own, for the grid or for the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// None: that for all folders inside one above counts, or else that of the settings.
    #[default]
    Above,
    /// That of the settings, whatever was chosen for all folders inside one above.
    Settings,
    Is(u32),
}

impl Size {
    fn write(self) -> String {
        match self {
            Size::Above => "-".into(),
            Size::Settings => PLAIN.into(),
            Size::Is(size) => size.to_string(),
        }
    }

    fn read(word: &str, list: bool) -> Size {
        match word.parse::<u32>() {
            Ok(size) => Size::Is(size.clamp(grid::least(list), grid::most(list))),
            Err(_) if word == PLAIN => Size::Settings,
            Err(_) => Size::Above,
        }
    }
}

/// What a folder has of its own. The rest follows the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Own {
    pub list: Option<bool>,
    /// The view follows the settings, whatever was chosen for all folders inside one above.
    pub plain: bool,
    /// Changing one of them settles both, since a direction means something else for every column.
    pub order: Option<(Column, bool)>,
    pub dirs: Option<Dirs>,
    /// No groups are something of its own too.
    pub group: Option<Option<Column>>,
    /// In the grid and in the list.
    pub sizes: [Size; 2],
    /// Which ones and how wide.
    pub columns: Option<Columns>,
}

/// What was chosen for all folders inside one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Below {
    list: Option<bool>,
    sizes: [Option<u32>; 2],
}

/// One thing that can be chosen for all folders inside one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
    List(bool),
    /// The size of pictures, in the list or in the grid.
    Size(bool, u32),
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
                group: self.group.unwrap_or(look.order.group),
            },
        }
    }

    fn write(&self) -> String {
        let (by, down) = match self.order {
            Some((by, down)) => (word(&COLUMNS, &by), way(down)),
            None => ("-", "-"),
        };
        let list = self.list.map_or(if self.plain { PLAIN } else { "-" }, view);
        let dirs = self.dirs.map_or("-", |d| word(&DIRS, &d));
        format!("{list} {by} {down} {dirs}")
    }

    fn read(text: &str) -> Own {
        let mut words = text.split(' ');
        let mut next = || words.next().unwrap_or_default();
        let first = next();
        let list = meant(&VIEWS, first);
        let by = meant(&COLUMNS, next());
        let down = meant(&[(true, "down"), (false, "up")], next());
        Own {
            list,
            plain: first == PLAIN,
            order: by.zip(down),
            dirs: meant(&DIRS, next()),
            ..Own::default()
        }
    }
}

/// So many folders keep something of their own. Of more, those that were not opened for longest go.
const MOST: usize = 1000;

/// So many times a view for all folders inside is kept.
const MOST_BELOW: usize = 100;

/// The folders that have something of their own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owns {
    /// The one opened last is at the end.
    own: Vec<(Vec<u16>, Own)>,
    /// What was chosen for everything inside a folder, at every level, but not for that folder itself. One entry is enough for
    /// all of them. The nearest one above counts, and what a folder has of its own comes before.
    below: Vec<(Vec<u16>, Below)>,
}

/// What folders had of their own before something was changed, which can bring it back. Only those that it is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    own: Vec<(Vec<u16>, Own)>,
    below: Vec<(Vec<u16>, Below)>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.below.is_empty()
    }

    /// Lets it go back to before an `earlier` one too.
    pub fn join(&mut self, earlier: Change) {
        fn all<T>(now: &mut Vec<(Vec<u16>, T)>, earlier: Vec<(Vec<u16>, T)>) {
            now.retain(|n| !earlier.iter().any(|e| guard::same(&e.0, &n.0)));
            now.extend(earlier);
        }
        all(&mut self.own, earlier.own);
        all(&mut self.below, earlier.below);
    }
}

/// The first that is found for one of the folders above this, from the nearest to the farthest.
fn above<T>(key: &[u16], find: impl Fn(&[u16]) -> Option<T>) -> Option<T> {
    const BACKSLASH: u16 = b'\\' as u16;
    let mut path = guard::folded(key);
    while !path.is_empty() {
        let end = path.iter().rposition(|&c| c == BACKSLASH).unwrap_or(0);
        path.truncate(end);
        while path.last() == Some(&BACKSLASH) {
            path.pop();
        }
        if let Some(found) = find(&path) {
            return Some(found);
        }
    }
    None
}

/// The view of every folder, for looking up many of them.
pub struct Views {
    own: HashMap<Vec<u16>, Own>,
    below: HashMap<Vec<u16>, Below>,
}

impl Views {
    fn own(&self, key: &[u16]) -> Own {
        let own = self.own.get(&guard::folded(key));
        own.copied().unwrap_or_default()
    }

    fn above<T>(&self, key: &[u16], what: impl Fn(&Below) -> Option<T>) -> Option<T> {
        if self.below.is_empty() {
            return None;
        }
        above(key, |path| self.below.get(path).and_then(&what))
    }

    /// Whether this folder shows as a list, when that is what the settings say.
    pub fn list(&self, key: &[u16], settings: bool) -> bool {
        let own = self.own(key);
        let above = || self.above(key, |b| b.list).filter(|_| !own.plain);
        own.list.or_else(above).unwrap_or(settings)
    }

    /// The size of pictures in this folder, in the list or in the grid, when that is what the settings say.
    pub fn size(&self, key: &[u16], list: bool, settings: u32) -> u32 {
        let n = list as usize;
        match self.own(key).sizes[n] {
            Size::Is(size) => size,
            Size::Settings => settings,
            Size::Above => self.above(key, |b| b.sizes[n]).unwrap_or(settings),
        }
    }
}

/// Stands for the Recycle Bin here and in the settings file. No path can be called that.
pub const BIN: &str = ":bin";

/// What stands for a place here. Home has no order; the list of drives is the empty path.
pub fn key(place: &Location) -> Option<Vec<u16>> {
    match place {
        Location::Home => None,
        Location::Drives => Some(Vec::new()),
        Location::Bin => Some(BIN.encode_utf16().collect()),
        Location::Folder(path) => Some(wide(path.as_os_str())),
    }
}

impl Owns {
    pub fn len(&self) -> usize {
        self.own.len() + self.below.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What it takes to go back to how it was `before`.
    pub fn since(&self, before: &Owns) -> Change {
        /// Those that are other ones in `before`, or are not there.
        fn differ<T: Copy + Default + PartialEq>(
            now: &[(Vec<u16>, T)],
            before: &[(Vec<u16>, T)],
        ) -> Vec<(Vec<u16>, T)> {
            let of = |all: &[(Vec<u16>, T)]| -> HashMap<Vec<u16>, T> {
                all.iter().map(|o| (guard::folded(&o.0), o.1)).collect()
            };
            let (is, was) = (of(now), of(before));
            let mut out = Vec::new();
            for (path, what) in before {
                let now = is.get(&guard::folded(path)).copied().unwrap_or_default();
                if now != *what {
                    out.push((path.clone(), *what));
                }
            }
            for (path, what) in now {
                if *what != T::default() && !was.contains_key(&guard::folded(path)) {
                    out.push((path.clone(), T::default()));
                }
            }
            out
        }
        Change {
            own: differ(&self.own, &before.own),
            below: differ(&self.below, &before.below),
        }
    }

    /// Goes back. Returns what it takes to change it again.
    pub fn put_back(&mut self, change: Change) -> Change {
        fn all<T: Copy + Default>(now: &mut Vec<(Vec<u16>, T)>, change: Vec<(Vec<u16>, T)>) {
            for (path, what) in change {
                match now.iter_mut().find(|n| guard::same(&n.0, &path)) {
                    Some(n) => n.1 = what,
                    None => now.push((path, what)),
                }
            }
        }
        let before = self.clone();
        all(&mut self.own, change.own);
        all(&mut self.below, change.below);
        self.tidy();
        self.own.drain(..self.own.len().saturating_sub(MOST));
        let over = self.below.len().saturating_sub(MOST_BELOW);
        self.below.drain(..over);
        self.since(&before)
    }

    pub fn views(&self) -> Views {
        Views {
            own: self
                .own
                .iter()
                .map(|o| (guard::folded(&o.0), o.1))
                .collect(),
            below: self
                .below
                .iter()
                .map(|b| (guard::folded(&b.0), b.1))
                .collect(),
        }
    }

    /// How a folder looks, when this is what the settings say.
    pub fn look(&self, place: &Location, settings: Look) -> Look {
        let Some(key) = key(place) else {
            return settings;
        };
        // What the settings say about the order is for folders.
        let settings = match place {
            Location::Bin => Look {
                list: true,
                order: bin::order(),
            },
            _ => settings,
        };
        let own = self.own(&key);
        let above = || self.above(&key, |b| b.list).filter(|_| !own.plain);
        Look {
            list: own.list.or_else(above).unwrap_or(settings.list),
            ..own.over(settings)
        }
    }

    fn own(&self, key: &[u16]) -> Own {
        self.at(key).map_or(Own::default(), |at| self.own[at].1)
    }

    /// What was chosen for all folders inside one above this.
    fn above<T>(&self, key: &[u16], what: impl Fn(&Below) -> Option<T>) -> Option<T> {
        if self.below.is_empty() {
            return None;
        }
        above(key, |path| {
            let found = self.below.iter().find(|b| guard::same(&b.0, path));
            found.and_then(|b| what(&b.1))
        })
    }

    /// The columns of a folder, when these are the standard ones.
    pub fn columns(&self, place: &Location, standard: Columns) -> Columns {
        let own = key(place).and_then(|key| self.own(&key).columns);
        own.unwrap_or(match place {
            Location::Bin => bin::columns(),
            _ => standard,
        })
    }

    /// Folders have moved or have another name now, which `new` tells for every path. They keep what they had.
    pub fn follow(&mut self, new: impl Fn(&[u16]) -> Option<Vec<u16>>) {
        fn all<T>(now: &mut Vec<(Vec<u16>, T)>, new: impl Fn(&[u16]) -> Option<Vec<u16>>) {
            for i in (0..now.len()).rev() {
                let Some(path) = now.get(i).and_then(|n| new(&n.0)) else {
                    continue;
                };
                let (_, what) = now.remove(i);
                // One of that name that is gone since has nothing to say any more.
                let old = now.iter().position(|n| guard::same(&n.0, &path));
                now.insert(i, (path, what));
                if let Some(old) = old {
                    now.remove(old + (old >= i) as usize);
                }
            }
        }
        all(&mut self.own, &new);
        all(&mut self.below, &new);
    }

    /// Whether the settings are all that counts for this folder.
    pub fn follows(&self, place: &Location) -> bool {
        let Some(key) = key(place) else { return true };
        let own = self.own(&key);
        // The size is given up by itself.
        let bare = Own {
            plain: own.plain,
            sizes: own.sizes,
            ..Own::default()
        };
        own == bare && (own.plain || self.above(&key, |b| b.list).is_none())
    }

    /// How large pictures are in a folder, when this is what the settings say.
    pub fn sizes(&self, place: &Location, settings: Sizes) -> Sizes {
        let Some(key) = key(place) else {
            return settings;
        };
        let own = self.own(&key);
        let size = |n: usize, settings: u32| match own.sizes[n] {
            Size::Is(size) => size,
            Size::Settings => settings,
            Size::Above => self.above(&key, |b| b.sizes[n]).unwrap_or(settings),
        };
        Sizes {
            grid: size(0, settings.grid),
            list: size(1, settings.list),
        }
    }

    /// Whether the settings are all that counts for the size of pictures there.
    pub fn follows_size(&self, place: &Location, list: bool) -> bool {
        let Some(key) = key(place) else { return true };
        let n = list as usize;
        match self.own(&key).sizes[n] {
            Size::Is(_) => false,
            Size::Settings => true,
            Size::Above => self.above(&key, |b| b.sizes[n]).is_none(),
        }
    }

    /// Lets the size follow the settings again. Returns whether it did not before.
    pub fn give_up_size(&mut self, place: &Location, list: bool) -> bool {
        let Some(key) = key(place).filter(|_| !self.follows_size(place, list)) else {
            return false;
        };
        let n = list as usize;
        let above = self.above(&key, |b| b.sizes[n]).is_some();
        let size = if above { Size::Settings } else { Size::Above };
        self.keep(place, |own| own.sizes[n] = size);
        self.tidy();
        true
    }

    /// No folder has a size of its own any more. Returns how many had.
    pub fn forget_sizes(&mut self, list: bool) -> usize {
        let n = list as usize;
        let mut count = 0;
        for (_, own) in &mut self.own {
            count += (std::mem::take(&mut own.sizes[n]) != Size::Above) as usize;
        }
        for (_, below) in &mut self.below {
            count += below.sizes[n].take().is_some() as usize;
        }
        self.tidy();
        count
    }

    /// Without those that have nothing of their own any more.
    fn tidy(&mut self) {
        self.own.retain(|o| o.1 != Own::default());
        self.below.retain(|b| b.1 != Below::default());
    }

    /// Shows everything inside this folder in one way, and the folder itself too. What was chosen for the view of a folder in
    /// it no longer counts; its order stays.
    pub fn keep_below(&mut self, place: &Location, what: Inside) {
        let Some(key) = key(place) else { return };
        let inside = |path: &[u16]| key.is_empty() || guard::within(path, &key);
        for (path, own) in &mut self.own {
            if inside(path) {
                match what {
                    Inside::List(_) => (own.list, own.plain) = (None, false),
                    Inside::Size(list, _) => own.sizes[list as usize] = Size::Above,
                }
            }
        }
        for (path, below) in &mut self.below {
            if inside(path) {
                match what {
                    Inside::List(_) => below.list = None,
                    Inside::Size(list, _) => below.sizes[list as usize] = None,
                }
            }
        }
        // It becomes the latest, with whatever else was chosen for the same folder.
        let same = self.below.iter().position(|b| guard::same(&b.0, &key));
        let mut below = same.map_or(Below::default(), |at| self.below.remove(at).1);
        match what {
            Inside::List(list) => below.list = Some(list),
            Inside::Size(list, size) => below.sizes[list as usize] = Some(size),
        }
        self.tidy();
        self.below.push((key, below));
        let over = self.below.len().saturating_sub(MOST_BELOW);
        self.below.drain(..over);
        self.keep(place, |own| match what {
            Inside::List(list) => own.list = Some(list),
            Inside::Size(list, size) => own.sizes[list as usize] = Size::Is(size),
        });
    }

    fn at(&self, key: &[u16]) -> Option<usize> {
        // Nearly all differ in length already, which spares making a copy of each.
        self.own.iter().position(|o| guard::same(&o.0, key))
    }

    pub fn of(&self, place: &Location) -> Option<Own> {
        Some(self.own[self.at(&key(place)?)?].1)
    }

    /// The same, when the folder is being opened.
    pub fn open(&mut self, place: &Location) -> Option<Own> {
        let at = self.at(&key(place)?)?;
        self.own[at..].rotate_left(1);
        self.own.last().map(|o| o.1)
    }

    /// Lets a folder keep something of its own, besides what it has.
    pub fn keep(&mut self, place: &Location, change: impl FnOnce(&mut Own)) {
        let Some(key) = key(place) else { return };
        let mut own = self.open(place).unwrap_or_default();
        change(&mut own);
        match self.own.last_mut().filter(|o| guard::same(&o.0, &key)) {
            Some(last) => last.1 = own,
            None => self.own.push((key, own)),
        }
        let over = self.own.len().saturating_sub(MOST);
        self.own.drain(..over);
    }

    /// The folder has the standard columns from now on, whatever these are.
    pub fn give_up_columns(&mut self, place: &Location) {
        if self.of(place).is_some_and(|own| own.columns.is_some()) {
            self.keep(place, |own| own.columns = None);
            self.tidy();
        }
    }

    /// The folder follows the settings again. Returns whether it did not before.
    pub fn give_up(&mut self, place: &Location) -> bool {
        let Some(key) = key(place).filter(|_| !self.follows(place)) else {
            return false;
        };
        let above = self.above(&key, |b| b.list).is_some();
        self.keep(place, |own| {
            *own = Own {
                plain: above,
                sizes: own.sizes,
                ..Own::default()
            }
        });
        self.tidy();
        true
    }

    pub fn write(&self, out: &mut String) {
        for (path, own) in &self.own {
            let first = own.write();
            if first != Own::default().write() {
                let _ = writeln!(out, "own {first} {}", escape(path));
            }
            // On a line of its own, as versions before 0.8.4 know only the other one.
            if let Some(group) = own.group {
                let _ = writeln!(out, "grouped {} {}", word(&GROUPS, &group), escape(path));
            }
            // The same for versions before 0.8.7.
            if own.sizes != [Size::Above; 2] {
                let [grid, list] = own.sizes.map(Size::write);
                let _ = writeln!(out, "sized {grid} {list} {}", escape(path));
            }
            if let Some(columns) = &own.columns {
                let _ = writeln!(out, "columns {} {}", write_columns(columns), escape(path));
            }
        }
        for (path, below) in &self.below {
            if let Some(list) = below.list {
                let _ = writeln!(out, "below {} {}", view(list), escape(path));
            }
            if below.sizes != [None; 2] {
                let [grid, list] = below.sizes.map(|s| s.map_or(Size::Above, Size::Is).write());
                let _ = writeln!(out, "below-size {grid} {list} {}", escape(path));
            }
        }
    }

    /// Takes one line about a view for all folders inside.
    pub fn read_below(&mut self, rest: &str) {
        if let Some((list, path)) = rest.split_once(' ')
            && let Some(list) = meant(&VIEWS, list)
            && self.below.len() < MOST_BELOW
        {
            let below = Below {
                list: Some(list),
                ..Below::default()
            };
            self.below.push((unescape(path), below));
        }
    }

    /// Takes one line about the sizes in a folder, or in all folders inside it, which comes after those about the rest.
    pub fn read_sized(&mut self, rest: &str, inside: bool) {
        let mut parts = rest.splitn(3, ' ');
        let (Some(grid), Some(list), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let sizes = [Size::read(grid, false), Size::read(list, true)];
        let path = unescape(path);
        if inside {
            let sizes = sizes.map(|s| match s {
                Size::Is(size) => Some(size),
                _ => None,
            });
            let room = self.below.len() < MOST_BELOW && sizes != [None; 2];
            match self.below.last_mut().filter(|b| b.0 == path) {
                Some(below) => below.1.sizes = sizes,
                None if room => self.below.push((path, Below { list: None, sizes })),
                None => {}
            }
            return;
        }
        let room = self.own.len() < MOST && sizes != [Size::Above; 2];
        match self.own.last_mut().filter(|o| o.0 == path) {
            Some(own) => own.1.sizes = sizes,
            None if room => {
                let own = Own {
                    sizes,
                    ..Own::default()
                };
                self.own.push((path, own));
            }
            None => {}
        }
    }

    /// Takes one line about the columns of a folder, which comes last.
    pub fn read_columns(&mut self, rest: &str) {
        let Some((columns, path)) = rest.split_once(' ') else {
            return;
        };
        let (columns, path) = (Some(read_columns(columns)), unescape(path));
        if columns == Some(Columns::default()) {
            return;
        }
        let room = self.own.len() < MOST;
        match self.own.last_mut().filter(|o| o.0 == path) {
            Some(own) => own.1.columns = columns,
            None if room => {
                let own = Own {
                    columns,
                    ..Own::default()
                };
                self.own.push((path, own));
            }
            None => {}
        }
    }

    /// Takes one line about the groups of a folder, which comes after that about the rest.
    pub fn read_grouped(&mut self, rest: &str) {
        let Some((group, path)) = rest.split_once(' ') else {
            return;
        };
        let Some(group) = meant(&GROUPS, group) else {
            return;
        };
        let path = unescape(path);
        let room = self.own.len() < MOST;
        match self.own.last_mut().filter(|o| o.0 == path) {
            Some(own) => own.1.group = Some(group),
            None if room => {
                let own = Own {
                    group: Some(group),
                    ..Own::default()
                };
                self.own.push((path, own));
            }
            None => {}
        }
    }

    /// Takes one line of the settings file.
    pub fn read(&mut self, rest: &str) {
        // The path is last, because it may contain spaces.
        let Some((at, _)) = rest.match_indices(' ').nth(3) else {
            return;
        };
        let (mut own, path) = (Own::read(&rest[..at]), unescape(&rest[at + 1..]));
        // That about its columns usually comes after this, but whoever wrote it by hand may have turned them round.
        if let Some((_, before)) = self.own.pop_if(|o| o.0 == path) {
            own.columns = before.columns;
        }
        if own != Own::default() && self.own.len() < MOST {
            self.own.push((path, own));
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
    fn what_was_changed_can_be_brought_back() {
        let at = |p: &str| Location::Folder(p.into());
        let size = |n| move |own: &mut Own| own.sizes[0] = Size::Is(n);
        let mut owns = Owns::default();
        owns.keep(&at(r"C:\a"), size(60));
        owns.keep(&at(r"C:\a\b"), size(200));
        owns.keep(&at(r"C:\c"), |own| own.list = Some(true));
        let start = owns.clone();
        // The size of a folder, and then the same for all folders in it.
        owns.keep(&at(r"C:\a"), size(96));
        let first = owns.since(&start);
        let middle = owns.clone();
        owns.keep_below(&at(r"C:\A"), Inside::Size(false, 96));
        let mut both = owns.since(&middle);
        assert!(!first.is_empty() && !both.is_empty());
        both.join(first);
        let end = owns.clone();
        // Opening a folder changes only which one goes first when there are too many.
        owns.open(&at(r"C:\c"));
        assert!(owns.since(&end).is_empty());
        let again = owns.put_back(both);
        assert!(owns.since(&start).is_empty() && start.since(&owns).is_empty());
        assert_eq!(owns.sizes(&at(r"C:\a"), Sizes::default()).grid, 60);
        let back = owns.put_back(again);
        assert!(owns.since(&end).is_empty());
        // What came meanwhile elsewhere stays.
        owns.keep(&at(r"C:\d"), size(70));
        owns.put_back(back);
        assert_eq!(owns.sizes(&at(r"C:\d"), Sizes::default()).grid, 70);
        assert_eq!(owns.sizes(&at(r"C:\a\b"), Sizes::default()).grid, 200);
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
        for (speaks, _) in SPEAKS {
            c.speaks = speaks;
            check(&c);
        }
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
        for (movement, _) in MOVEMENTS {
            c.movement = movement;
            check(&c);
        }
        for (tempo, _) in TEMPOS {
            c.tempo = tempo;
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
        for grid in 48..=512 {
            c.sizes.grid = grid;
            check(&c);
        }
        for list in 16..=96 {
            c.sizes.list = list;
            check(&c);
        }
        for (look, _) in FOLDERS {
            c.folders = look;
            check(&c);
        }
        for (icons, _) in PLACES {
            c.places = icons;
            check(&c);
        }
        (c.recent, c.bars) = (true, true);
        check(&c);
        (c.weigh, c.hidden_line) = (false, false);
        check(&c);
        c.columns = Columns::read("~,date:133.5", |_| Some(Column::Date));
        check(&c);
        for (by, _) in COLUMNS {
            for (dirs, _) in DIRS {
                for (on, (group, _)) in [true, false].into_iter().zip(GROUPS) {
                    c.look = Look {
                        list: on,
                        order: Order {
                            by,
                            descending: !on,
                            dirs,
                            group,
                        },
                    };
                    check(&c);
                }
            }
        }
        for (group, _) in GROUPS {
            c.look.order.group = group;
            check(&c);
        }
    }

    #[test]
    fn whoever_never_chose_gets_the_new_usual_way() {
        let read = |rest| {
            let mut c = Choices::default();
            c.read("movement", rest);
            c.movement
        };
        assert_eq!(Movement::default(), Movement::Glint);
        // What every version until 0.8.10 wrote without a choice.
        assert_eq!(read("yes"), Movement::Glint);
        assert_eq!(read("comet"), Movement::Comet);
        assert_eq!(read("no"), Movement::Off);
        // There were two ways of loading pictures until 0.8.11.
        let mut c = Choices::default();
        c.read("loading", "own");
        assert_eq!(c, Choices::default());
    }

    #[test]
    fn pictures_that_were_off_stay_off() {
        let mut c = Choices::default();
        c.read("peek", "yes");
        assert_eq!(c.folders, Looks::Top);
        c.read("peek", "no");
        assert_eq!(c.folders, Looks::Shut);
    }

    #[test]
    fn nonsense_changes_nothing() {
        let mut c = Choices::default();
        for what in [
            "theme", "accent", "text", "lines", "pictures", "look", "wheel", "language", "groups",
            "peek", "rows", "folders", "places",
        ] {
            for rest in ["", " ", "x", "-1", "NaN", "inf", "4", "a b c d"] {
                if rest != "4" || !["text", "pictures", "rows"].contains(&what) {
                    c.read(what, rest);
                }
            }
        }
        assert_eq!(c, Choices::default());
        let mut owns = Owns::default();
        for rest in ["", "list", "list - - -", "- - - - C:\\a", "x y z w C:\\a"] {
            owns.read(rest);
        }
        for rest in ["", "name", "x C:\\a", "Name C:\\a"] {
            owns.read_grouped(rest);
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
            group: Some(Column::Date),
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
        // No groups can be what a folder has of its own, and all that it has.
        assert_eq!(look.order.group, Some(Column::Date));
        owns.keep(&photos, |o| o.group = Some(None));
        assert_eq!(owns.of(&photos).unwrap().over(general).order.group, None);
        owns.keep(&folder(r"D:\Musica"), |o| {
            o.group = Some(Some(Column::Type))
        });

        let mut text = String::new();
        owns.write(&mut text);
        let mut back = Owns::default();
        for line in text.lines() {
            match line.split_once(' ').unwrap() {
                ("own", rest) => back.read(rest),
                (_, rest) => back.read_grouped(rest),
            }
        }
        assert_eq!(back, owns);

        assert!(owns.give_up(&photos) && !owns.give_up(&photos));
        assert_eq!(owns.len(), 2);
    }

    #[test]
    fn one_view_for_all_folders_inside() {
        let grid = Look::default();
        let list = |owns: &Owns, path: &str| owns.look(&folder(path), grid).list;
        let mut owns = Owns::default();
        owns.keep(&folder(r"C:\a\b"), |o| {
            o.list = Some(false);
            o.order = Some((Column::Size, true));
        });
        owns.keep(&folder(r"C:\a\c"), |o| o.list = Some(false));
        owns.keep_below(&folder(r"C:\a"), Inside::List(true));
        // The order stays, and one that had only a view of its own needs no entry any more.
        assert_eq!(owns.len(), 3);
        assert_eq!(owns.look(&folder(r"C:\a\b"), grid).order.by, Column::Size);
        for path in [r"C:\a", r"c:\A\b\", r"C:\a\c", r"C:\a\new\deep\down"] {
            assert!(list(&owns, path), "{path}");
        }
        for path in [r"C:\", r"C:\ab", r"C:\b\a", r"\\server\share\a"] {
            assert!(!list(&owns, path), "{path}");
        }

        // One folder can be different, and then only that one.
        owns.keep(&folder(r"C:\a\c"), |o| o.list = Some(false));
        assert!(!list(&owns, r"C:\a\c") && list(&owns, r"C:\a\c\d"));
        // Further down, the nearest counts, until one above is chosen again.
        owns.keep_below(&folder(r"C:\a\c"), Inside::List(false));
        assert!(!list(&owns, r"C:\a\c\d") && list(&owns, r"C:\a\d"));
        owns.keep_below(&folder(r"C:\a"), Inside::List(true));
        assert!(list(&owns, r"C:\a\c\d") && list(&owns, r"C:\a\c"));

        // A folder inside can follow the settings again, all by itself.
        assert!(!owns.follows(&folder(r"C:\a\d")) && owns.follows(&folder(r"C:\d")));
        assert!(owns.give_up(&folder(r"C:\a\d")) && !owns.give_up(&folder(r"C:\a\d")));
        assert!(!list(&owns, r"C:\a\d") && list(&owns, r"C:\a\d\e"));
        owns.keep(&folder(r"C:\a\d"), |o| o.dirs = Some(Dirs::Last));
        assert!(!owns.follows(&folder(r"C:\a\d")) && !list(&owns, r"C:\a\d"));

        let mut text = String::new();
        owns.write(&mut text);
        let mut back = Owns::default();
        for line in text.lines() {
            match line.split_once(' ').unwrap() {
                ("own", rest) => back.read(rest),
                (_, rest) => back.read_below(rest),
            }
        }
        assert_eq!(back, owns);

        // For the list of drives it is everything there is.
        owns.keep_below(&Location::Drives, Inside::List(true));
        assert!(list(&owns, r"D:\x") && list(&owns, r"\\server\share") && list(&owns, r"C:\"));
        for n in 0..200 {
            owns.keep_below(&folder(&format!(r"D:\{n}")), Inside::List(false));
        }
        assert_eq!(owns.below.len(), MOST_BELOW);
    }

    #[test]
    fn columns_are_kept_for_a_folder_and_go_with_it() {
        use Column::*;
        let standard = Columns::default();
        let now = crate::frame::columns(1000.0, &standard);
        let photos = standard.toggle(&now, Taken).toggle(&now, Type);
        let wide = standard.drag(&now, Size, 133.333, 1000.0);
        let mut owns = Owns::default();
        owns.keep(&folder(r"C:\a\Foto  è"), |o| o.columns = Some(photos));
        owns.keep(&folder(r"C:\a"), |o| o.columns = Some(wide));
        owns.keep(&folder(r"C:\a"), |o| o.order = Some((Artist, false)));
        owns.keep_below(&folder(r"C:\a"), Inside::List(true));
        assert_eq!(owns.columns(&folder(r"c:\A\foto  è"), standard), photos);
        assert_eq!(owns.columns(&folder(r"C:\a\b"), standard), standard);

        let mut text = String::new();
        owns.write(&mut text);
        assert!(
            text.contains("columns name,date,size,taken C:\\a\\Foto  è\n"),
            "{text}"
        );
        assert!(
            text.contains(",size:") && !text.contains("- - - -"),
            "{text}"
        );
        let mut back = Owns::default();
        for line in text.lines() {
            match line.split_once(' ').unwrap() {
                ("own", rest) => back.read(rest),
                ("below", rest) => back.read_below(rest),
                ("columns", rest) => back.read_columns(rest),
                other => panic!("{other:?}"),
            }
        }
        let mut again = String::new();
        back.write(&mut again);
        assert_eq!((again, back.len()), (text, 3));
        for bad in ["", "x", r"x C:\x", r"~ C:\x", r",, C:\x"] {
            back.read_columns(bad);
        }
        assert_eq!(back.len(), 3);

        // Renamed by the program, a folder and those in it keep theirs. One that had the new name before is forgotten.
        owns.keep(&folder(r"C:\b"), |o| o.columns = Some(photos));
        let from: Vec<u16> = r"C:\A".encode_utf16().collect();
        let to: Vec<u16> = r"C:\b".encode_utf16().collect();
        owns.follow(|path| guard::moved(path, &from, &to));
        assert_eq!(owns.columns(&folder(r"C:\b"), standard), wide);
        assert_eq!(owns.columns(&folder(r"C:\b\foto  è"), standard), photos);
        assert!(owns.look(&folder(r"C:\b\new"), Look::default()).list);
        assert!(owns.follows(&folder(r"C:\a")) && owns.len() == 3);
        // Only the columns go when they become those of all folders, and what is left without anything goes too.
        owns.give_up_columns(&folder(r"C:\b"));
        assert_eq!(owns.columns(&folder(r"C:\b"), standard), standard);
        assert!(owns.of(&folder(r"C:\b")).unwrap().order.is_some());
        owns.give_up_columns(&folder(r"C:\b\foto  è"));
        assert_eq!(owns.len(), 2);
        assert!(owns.give_up(&folder(r"C:\b")) && owns.follows(&folder(r"C:\b")));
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

    #[test]
    fn sizes_apply_to_one_folder_to_those_inside_or_to_all() {
        let settings = Sizes::default();
        let mut owns = Owns::default();
        let of = |owns: &Owns, p: &str| owns.sizes(&folder(p), settings);
        let sizes = |grid, list| Sizes { grid, list };
        owns.keep(&folder(r"C:\a"), |own| own.sizes[0] = Size::Is(113));
        assert_eq!(of(&owns, r"C:\A"), sizes(113, 24));
        assert_eq!(of(&owns, r"C:\a\b"), settings);
        // The view and the order are something else.
        assert!(owns.follows(&folder(r"C:\a")) && !owns.follows_size(&folder(r"C:\a"), false));
        assert!(owns.follows_size(&folder(r"C:\a"), true));

        owns.keep(&folder(r"C:\a\b\c"), |own| {
            own.sizes = [Size::Is(60), Size::Is(17)]
        });
        owns.keep_below(&folder(r"C:\a"), Inside::Size(false, 300));
        owns.keep_below(&folder(r"C:\a"), Inside::List(true));
        assert_eq!(of(&owns, r"C:\a"), sizes(300, 24));
        assert_eq!(of(&owns, r"C:\a\b\c"), sizes(300, 17));
        assert_eq!(of(&owns, r"C:\ab"), settings);
        assert!(owns.look(&folder(r"C:\a\b"), Look::default()).list);

        // One of them follows the settings again, and goes on doing so for what is chosen for its view.
        assert!(owns.give_up_size(&folder(r"C:\a\b"), false));
        assert!(!owns.give_up_size(&folder(r"C:\a\b"), false));
        assert_eq!(of(&owns, r"C:\a\b"), settings);
        assert_eq!(of(&owns, r"C:\a\b\d"), sizes(300, 24));
        assert!(owns.give_up(&folder(r"C:\a\b")));
        assert_eq!(of(&owns, r"C:\a\b"), settings);

        let mut text = String::new();
        owns.write(&mut text);
        let mut back = Owns::default();
        for line in text.lines() {
            match line.split_once(' ').unwrap() {
                ("own", rest) => back.read(rest),
                ("below", rest) => back.read_below(rest),
                ("sized", rest) => back.read_sized(rest, false),
                ("below-size", rest) => back.read_sized(rest, true),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(back, owns, "{text}");
        // What cannot be right becomes something that is.
        back.read_sized(r"9999 1 C:\x", false);
        assert_eq!(of(&back, r"C:\x"), sizes(512, 16));

        assert!(owns.forget_sizes(false) > 0 && owns.forget_sizes(false) == 0);
        assert_eq!(of(&owns, r"C:\a\b\c"), sizes(48, 17));
        assert!(owns.look(&folder(r"C:\a\b\d"), Look::default()).list);
    }
}
