//! What is remembered when the window closes, and how it is written down: a small text file with
//! one thing per line. Whatever cannot be understood is left out, never a reason not to start.

use std::fmt::Write;
use std::path::PathBuf;

use crate::choices::{self, COLUMNS, Choices, Look, Own, Owns};
use crate::favourites::Favourite;
use crate::frame::Widths;
use crate::light::Wallpaper;
use crate::listing::{Location, Order, os_string, wide};
use crate::sidebar::{self, Place, Section};

pub const FIRST_LINE: &str = "file-explorer settings 1";
const MOST_TABS: usize = 500;
const MOST_PLACES: usize = 50;
const MOST_FAVOURITES: usize = 5000;
/// Stands for the Home page. No path looks like this, because `<` is written as a number.
const HOME: &str = "<home>";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub window: Option<Window>,
    pub show_hidden: bool,
    /// Whether to start with these tabs instead of the Home page.
    pub restore: bool,
    /// Whether the preview pane is open, and its width if someone changed it.
    pub preview: bool,
    pub preview_width: Option<f32>,
    /// The usual folders as Windows named them the last time. Asking again takes a while, and
    /// the first picture does not wait for it.
    pub places: Vec<Place>,
    /// The width of the sidebar, if someone chose it, and its order.
    pub side_width: Option<f32>,
    pub side_order: sidebar::Order,
    pub choices: Choices,
    pub owns: Owns,
    /// The colours of the wallpaper, if a frosted theme was used.
    pub wallpaper: Option<Wallpaper>,
    pub favourites: Vec<Favourite>,
    /// The tab that is shown.
    pub shown: usize,
    pub tabs: Vec<Tab>,
}

/// Size and place in real pixels when the window is not maximised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Of the screen it was on; 96 is 100%.
    pub dpi: i32,
    pub maximized: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub split: f32,
    pub active: usize,
    /// One or two.
    pub panes: Vec<Pane>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    pub place: Location,
    /// How it looks. This follows from the choices and what the folder has of its own, and is only
    /// written for versions before 0.8.1, which know neither.
    pub look: Look,
    pub widths: Widths,
}

impl Default for Pane {
    fn default() -> Self {
        Pane {
            place: Location::Home,
            look: Look::default(),
            widths: Widths::default(),
        }
    }
}

const SECTIONS: [(Section, &str); 3] = [
    (Section::Places, "places"),
    (Section::Favourites, "favourites"),
    (Section::Drives, "drives"),
];

impl Session {
    /// The tabs to start with and which one to show. A place that was asked for, on the command
    /// line, gets a tab of its own if it has none yet.
    pub fn first_tabs(&self, asked: Option<Location>) -> (Vec<Tab>, usize) {
        let mut tabs = Vec::new();
        if self.restore {
            tabs.clone_from(&self.tabs);
        }
        if asked.is_none() && !tabs.is_empty() {
            return (tabs, self.shown);
        }
        let place = asked.unwrap_or(Location::Home);
        let there = |t: &Tab| t.panes.len() == 1 && t.panes[0].place == place;
        if let Some(i) = tabs.iter().position(there) {
            return (tabs, i);
        }
        // Its columns are those of the pane that was used last.
        let last = self.tabs.get(self.shown).map(|t| &t.panes[t.active]);
        let look = last.cloned().unwrap_or_default();
        tabs.push(Tab {
            split: 0.5,
            active: 0,
            panes: vec![Pane { place, ..look }],
        });
        let shown = tabs.len() - 1;
        (tabs, shown)
    }

    pub fn write(&self) -> String {
        let mut out = format!("{FIRST_LINE}\n");
        if let Some(w) = self.window {
            let how = if w.maximized { "maximized" } else { "normal" };
            let Window {
                x, y, w, h, dpi, ..
            } = w;
            let _ = writeln!(out, "window {x} {y} {w} {h} {dpi} {how}");
        }
        let hidden = if self.show_hidden { "yes" } else { "no" };
        let start = if self.restore { "tabs" } else { "home" };
        let _ = writeln!(out, "hidden {hidden}\nstart {start}");
        if self.preview || self.preview_width.is_some() {
            let how = if self.preview { "open" } else { "closed" };
            let _ = write!(out, "preview {how}");
            let _ = match self.preview_width {
                Some(w) => writeln!(out, " {w}"),
                None => writeln!(out),
            };
        }
        for p in &self.places {
            let name: Vec<u16> = p.name.encode_utf16().collect();
            let path = wide(p.path.as_os_str());
            let _ = writeln!(out, "place {}\t{}", escape(&name), escape(&path));
        }
        if let Some(w) = self.side_width {
            let _ = writeln!(out, "sidebar width {w}");
        }
        if !self.side_order.sections.is_empty() {
            let _ = write!(out, "sidebar sections");
            for s in &self.side_order.sections {
                let name = SECTIONS.iter().find(|n| n.0 == *s).map_or("", |n| n.1);
                let _ = write!(out, " {name}");
            }
            out.push('\n');
        }
        let (places, drives) = (&self.side_order.places, &self.side_order.drives);
        for (what, all) in [("place", places), ("drive", drives)] {
            for name in all {
                let _ = writeln!(out, "sidebar {what} {}", escape(name));
            }
        }
        self.choices.write(&mut out);
        self.owns.write(&mut out);
        if let Some(w) = &self.wallpaper {
            let _ = writeln!(out, "wallpaper {}", w.write());
        }
        for f in &self.favourites {
            let kind = if f.folder { "folder" } else { "file" };
            let _ = writeln!(out, "favourite {kind} {}", escape(&f.path));
        }
        let _ = writeln!(out, "shown {}", self.shown);
        for tab in &self.tabs {
            let _ = writeln!(out, "tab {} {}", tab.split, tab.active);
            for pane in &tab.panes {
                pane.write(&mut out);
            }
        }
        out
    }

    pub fn read(text: &str) -> Session {
        Session::understand(text).unwrap_or_default()
    }

    /// `None` if this is no settings file at all.
    pub fn understand(text: &str) -> Option<Session> {
        let mut out = Session::default();
        let mut lines = text.lines();
        let (mut new, mut standard, mut sizes) = (false, false, Vec::new());
        if lines.next() != Some(FIRST_LINE) {
            return None;
        }
        for line in lines {
            let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
            match what {
                "window" => out.window = Window::read(rest),
                "hidden" => out.show_hidden = rest == "yes",
                "start" => out.restore = rest == "tabs",
                "preview" => {
                    let (how, width) = rest.split_once(' ').unwrap_or((rest, ""));
                    out.preview = how == "open";
                    out.preview_width = number(width, 50.0, 10_000.0);
                }
                "place" if out.places.len() < MOST_PLACES => {
                    if let Some((name, path)) = rest.split_once('\t').filter(|p| !p.1.is_empty()) {
                        out.places.push(Place {
                            name: String::from_utf16_lossy(&unescape(name)),
                            path: PathBuf::from(os_string(&unescape(path))),
                        });
                    }
                }
                "sidebar" => out.read_sidebar(rest),
                "favourite" if out.favourites.len() < MOST_FAVOURITES => {
                    if let Some((kind, path)) = rest.split_once(' ').filter(|p| !p.1.is_empty()) {
                        out.favourites.push(Favourite {
                            path: unescape(path),
                            folder: kind == "folder",
                        });
                    }
                }
                "own" => out.owns.read(rest),
                "grouped" => out.owns.read_grouped(rest),
                "columns" => out.owns.read_columns(rest),
                "below" => out.owns.read_below(rest),
                "sized" => out.owns.read_sized(rest, false),
                "below-size" => out.owns.read_sized(rest, true),
                "wallpaper" => out.wallpaper = Wallpaper::read(rest),
                "shown" => out.shown = rest.parse().unwrap_or(0),
                "tab" if out.tabs.len() < MOST_TABS => {
                    let (split, active) = rest.split_once(' ').unwrap_or((rest, ""));
                    out.tabs.push(Tab {
                        split: number(split, 0.0, 1.0).unwrap_or(0.5),
                        active: active.parse().unwrap_or(0),
                        panes: Vec::new(),
                    });
                }
                "pane" => {
                    if let Some(tab) = out.tabs.last_mut().filter(|t| t.panes.len() < 2) {
                        tab.panes.extend(Pane::read(rest));
                    }
                }
                "size" => {
                    let tab = out.tabs.len().saturating_sub(1);
                    let pane = out
                        .tabs
                        .last()
                        .map_or(0, |t| t.panes.len().saturating_sub(1));
                    if let Some(size) = number(rest, 1.0, 1000.0) {
                        sizes.push(((tab, pane), size.round() as u32));
                    }
                }
                _ => {
                    new |= what == "look";
                    standard |= what == "standard";
                    out.choices.read(what, rest);
                }
            }
        }
        if !new {
            out.bring_over(&sizes);
        }
        if !standard {
            // Before 0.8.15 every pane had widths. Those of the one used last are what all folders begin with.
            let last = out.tabs.get(out.shown);
            let last = last.and_then(|t| t.panes.get(t.active));
            out.choices.columns.widths = last.map_or(Widths::default(), |p| p.widths);
        }
        out.tabs.retain(|t| !t.panes.is_empty());
        for tab in &mut out.tabs {
            tab.active = tab.active.min(tab.panes.len() - 1);
        }
        out.shown = out.shown.min(out.tabs.len().saturating_sub(1));
        Some(out)
    }

    fn read_sidebar(&mut self, rest: &str) {
        let (what, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        let order = &mut self.side_order;
        match what {
            "width" => self.side_width = number(rest, 50.0, 10_000.0),
            "sections" => {
                let known = |w| SECTIONS.iter().find(|n| n.1 == w).map(|n| n.0);
                order.sections = rest.split(' ').filter_map(known).collect();
            }
            "place" if order.places.len() < MOST_PLACES => order.places.push(unescape(rest)),
            "drive" if order.drives.len() < MOST_PLACES => order.drives.push(unescape(rest)),
            _ => {}
        }
    }

    /// Before 0.8.1 every pane had an order, a view and a size, and new ones looked like the one used last. So
    /// that nothing looks different, this is what all folders get, and those that are open keep theirs.
    fn bring_over(&mut self, sizes: &[((usize, usize), u32)]) {
        let last = self.tabs.get(self.shown).map(|t| (self.shown, t.active));
        let size = sizes.iter().find(|s| Some(s.0) == last);
        if let Some((_, size)) = size {
            self.choices.sizes = self.choices.sizes.with(false, *size);
        }
        let pane = last.and_then(|(tab, pane)| self.tabs[tab].panes.get(pane));
        let all = pane.map_or(Look::default(), |p| p.look);
        self.choices.look = all;
        for Pane { place, look, .. } in self.tabs.iter().flat_map(|t| &t.panes) {
            if *look != all {
                self.owns.keep(place, |own| {
                    let order = (look.order.by, look.order.descending);
                    *own = Own {
                        list: (look.list != all.list).then_some(look.list),
                        order: (look.order != all.order).then_some(order),
                        ..Own::default()
                    }
                });
            }
        }
    }
}

pub(crate) fn number(text: &str, least: f32, most: f32) -> Option<f32> {
    let n: f32 = text.parse().ok()?;
    (n >= least && n <= most).then_some(n)
}

impl Window {
    fn read(text: &str) -> Option<Window> {
        let mut words = text.split(' ');
        let mut next = |least: i32, most: i32| {
            let n: i32 = words.next()?.parse().ok()?;
            (least..=most).contains(&n).then_some(n)
        };
        const FAR: i32 = 1_000_000;
        Some(Window {
            x: next(-FAR, FAR)?,
            y: next(-FAR, FAR)?,
            w: next(1, 32_000)?,
            h: next(1, 32_000)?,
            dpi: next(48, 960)?,
            maximized: words.next() == Some("maximized"),
        })
    }

    /// Brings the window back to the nearest screen, unless enough of its title bar is there to
    /// drag it by. The room of that screen is given as left, top, right and bottom.
    pub fn on_screen(self, (left, top, right, bottom): (i32, i32, i32, i32)) -> Window {
        const ENOUGH: i32 = 120;
        const BAR: i32 = 30;
        let across = (self.x + self.w).min(right) - self.x.max(left);
        // A window at the top of the screen may have its invisible edge above it.
        if across >= ENOUGH.min(self.w) && self.y >= top - 10 && self.y + BAR <= bottom {
            return self;
        }
        let (w, h) = (self.w.min(right - left), self.h.min(bottom - top));
        Window {
            x: self.x.clamp(left, right - w),
            y: self.y.clamp(top, bottom - h),
            w,
            h,
            ..self
        }
    }
}

/// So many columns there were before 0.8.15.
const OLD: usize = 4;

impl Pane {
    fn write(&self, out: &mut String) {
        let view = if self.look.list { "list" } else { "grid" };
        // They would not know what to do with a pane in an order that is new to them.
        let by = choices::word(&COLUMNS[..OLD], &self.look.order.by);
        let way = if self.look.order.descending {
            "down"
        } else {
            "up"
        };
        let _ = write!(out, "pane {view} {by} {way}");
        // Since 0.8.15 every folder has its own. These are for older versions.
        for width in &self.widths.0[..OLD] {
            let _ = match width {
                Some(w) => write!(out, " {w}"),
                None => write!(out, " -"),
            };
        }
        // The path is last, because it may contain spaces. Without one it is the list of drives.
        out.push(' ');
        match &self.place {
            Location::Home => out.push_str(HOME),
            Location::Drives => {}
            Location::Bin => out.push_str(choices::BIN),
            Location::Folder(path) => out.push_str(&escape(&wide(path.as_os_str()))),
        }
        out.push('\n');
    }

    fn read(text: &str) -> Option<Pane> {
        let mut words = text.splitn(8, ' ');
        let list = words.next()? == "list";
        let by = words.next()?;
        let by = choices::meant(&COLUMNS, by)?;
        let descending = words.next()? == "down";
        let mut widths = Widths::default();
        for width in &mut widths.0[..OLD] {
            *width = number(words.next()?, 20.0, 10_000.0);
        }
        let place = match words.next()? {
            HOME => Location::Home,
            choices::BIN => Location::Bin,
            "" => Location::Drives,
            path => Location::Folder(PathBuf::from(os_string(&unescape(path)))),
        };
        Some(Pane {
            place,
            look: Look {
                list,
                order: Order {
                    by,
                    descending,
                    ..Order::default()
                },
            },
            widths,
        })
    }
}

/// Windows allows names that are not proper text. What cannot be written as it is becomes a
/// number between `<` and `>`, which no name can contain.
pub(crate) fn escape(path: &[u16]) -> String {
    let mut out = String::new();
    for c in char::decode_utf16(path.iter().copied()) {
        match c {
            Ok(c) if !c.is_control() && c != '<' => out.push(c),
            Ok(c) => {
                let _ = write!(out, "<{:X}>", c as u32);
            }
            Err(e) => {
                let _ = write!(out, "<{:X}>", e.unpaired_surrogate());
            }
        }
    }
    out
}

pub(crate) fn unescape(text: &str) -> Vec<u16> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.extend(rest[..start].encode_utf16());
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else {
            return out;
        };
        out.extend(u16::from_str_radix(&rest[..end], 16));
        rest = &rest[end + 1..];
    }
    out.extend(rest.encode_utf16());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::Column;

    fn pane(place: &str) -> Pane {
        Pane {
            place: Location::Folder(place.into()),
            ..Pane::default()
        }
    }

    fn session() -> Session {
        Session {
            window: Some(Window {
                x: -1200,
                y: 40,
                w: 1000,
                h: 700,
                dpi: 144,
                maximized: true,
            }),
            show_hidden: true,
            restore: true,
            preview: true,
            preview_width: Some(412.5),
            side_width: Some(260.0),
            side_order: sidebar::Order {
                sections: vec![Section::Drives, Section::Places, Section::Favourites],
                // The empty one is Home.
                places: vec!["C:\\a\nb".encode_utf16().collect(), Vec::new()],
                drives: vec!["E:\\".encode_utf16().collect()],
            },
            places: vec![Place {
                name: "Documenti è".into(),
                path: r"C:\Users\a b\Documents".into(),
            }],
            choices: Choices {
                sizes: crate::grid::Sizes {
                    grid: 113,
                    list: 17,
                },
                recent: true,
                ..Choices::default()
            },
            wallpaper: Some(Wallpaper::plain(0x336699)),
            owns: {
                let mut owns = Owns::default();
                let place = Location::Folder(r"D:\Foto  è".into());
                owns.keep(&place, |o| o.list = Some(true));
                owns.keep(&Location::Drives, |o| o.order = Some((Column::Size, true)));
                owns.keep_below(&place, choices::Inside::List(false));
                owns
            },
            favourites: vec![
                Favourite {
                    path: r"D:\foto  è\new".encode_utf16().collect(),
                    folder: true,
                },
                Favourite {
                    path: vec![0x44, 0x3A, 0x5C, 0xD800, 0x20],
                    folder: false,
                },
            ],
            shown: 1,
            tabs: vec![
                Tab {
                    split: 0.3,
                    active: 1,
                    panes: vec![
                        pane(r"C:\with  two spaces\è 日本 🎉 "),
                        Pane {
                            place: Location::Drives,
                            look: Look {
                                list: true,
                                order: Order {
                                    by: Column::Date,
                                    descending: true,
                                    ..Order::default()
                                },
                            },
                            widths: {
                                let mut widths = Widths::default();
                                (widths.0[1], widths.0[3]) = (Some(133.25), Some(61.0));
                                widths
                            },
                        },
                    ],
                },
                Tab {
                    split: 0.5,
                    active: 0,
                    panes: vec![pane(r"\\nas\films")],
                },
                Tab {
                    split: 0.5,
                    active: 0,
                    panes: vec![Pane::default()],
                },
            ],
        }
    }

    #[test]
    fn reads_back_what_was_written() {
        assert_eq!(Session::read(&session().write()), session());
        assert_eq!(
            Session::read(&Session::default().write()),
            Session::default()
        );
    }

    /// As version 0.3.0 wrote it.
    const OLD: &str = r"file-explorer settings 1
window 44 84 1000 660 96 normal
hidden yes
shown 1
tab 0.5 0
pane grid name up - - - - C:\first
tab 0.31788933 1
pane grid name up - 134 100 76 C:\left
pane list date down - 134 100 76 C:\right
";

    #[test]
    fn a_file_of_the_last_version() {
        let s = Session::read(OLD);
        assert!(!s.restore && s.show_hidden && s.places.is_empty());
        assert_eq!((s.window.unwrap().w, s.tabs.len(), s.shown), (1000, 2, 1));
        // Normally only the look comes back, that of the pane used last.
        let (tabs, shown) = s.first_tabs(None);
        assert_eq!((tabs.len(), tabs[0].panes.len(), shown), (1, 1, 0));
        let pane = &tabs[0].panes[0];
        assert_eq!(pane.place, Location::Home);
        assert_eq!(pane.widths.0[2], Some(100.0));
    }

    #[test]
    fn nothing_looks_different_after_the_update() {
        let folder = |p: &str| Location::Folder(p.into());
        let look = |s: &Session, p: &str| {
            let own = s.owns.of(&folder(p)).unwrap_or_default();
            own.over(s.choices.look)
        };
        let old = format!("{OLD}size 128\n");
        let s = Session::read(&old);
        let right = look(&s, r"C:\right");
        assert!(right.list && right.order.descending && right.order.by == Column::Date);
        assert_eq!(look(&s, r"C:\never opened"), right);
        assert_eq!(look(&s, r"C:\left"), Look::default());
        assert_eq!(s.choices.sizes.grid, 128);
        // Only the first time.
        let mut s = Session::read(&s.write());
        assert_eq!((s.owns.len(), look(&s, r"C:\right")), (2, right));
        s.owns = Owns::default();
        s.choices.look = Look::default();
        assert!(Session::read(&s.write()).owns.is_empty());
    }

    #[test]
    fn what_to_start_with() {
        let folder = |p: &str| Location::Folder(p.into());
        let mut s = Session::read(OLD);
        let (tabs, _) = s.first_tabs(Some(folder("C:\\asked")));
        assert_eq!(
            (tabs.len(), &tabs[0].panes[0].place),
            (1, &folder("C:\\asked"))
        );
        s.restore = true;
        assert_eq!(s.first_tabs(None), (s.tabs.clone(), 1));
        let (tabs, shown) = s.first_tabs(Some(folder("C:\\asked")));
        assert_eq!((tabs.len(), shown), (3, 2));
        // One that is there already is only shown, but not when it shares its tab.
        assert_eq!(s.first_tabs(Some(folder("C:\\first"))).1, 0);
        assert_eq!(s.first_tabs(Some(folder("C:\\left"))).1, 2);
        // Nothing to bring back.
        s.tabs.clear();
        assert_eq!(s.first_tabs(None).0[0].panes, [Pane::default()]);
    }

    #[test]
    fn names_that_are_not_proper_text() {
        let odd = [0x41, 0xD800, 0x42, 0xDC00, 0x0A, 0x3C, 0xD83C, 0xDF89];
        let text = escape(&odd);
        assert!(!text.contains('\n'));
        assert_eq!(unescape(&text), odd);
    }

    #[test]
    fn damage_never_does_harm() {
        let whole = session().write();
        assert_eq!(Session::read(""), Session::default());
        assert_eq!(Session::read("something else\ntab 1"), Session::default());
        // Cut off anywhere, or with any one character replaced, there is still a sound result.
        for (i, c) in whole.char_indices() {
            let after = &whole[i + c.len_utf8()..];
            let cases = ["", " ", "\n", "9", "-", "<", "\u{0}"]
                .map(|new| format!("{}{new}{after}", &whole[..i]));
            for text in cases.into_iter().chain([whole[..i].to_string()]) {
                let s = Session::read(&text);
                assert!(s.tabs.is_empty() || s.shown < s.tabs.len());
                for t in &s.tabs {
                    assert!((1..=2).contains(&t.panes.len()) && t.active < t.panes.len());
                    assert!((0.0..=1.0).contains(&t.split));
                }
            }
        }
        let bad = whole.replace("133.25", "NaN").replace("0.3", "inf");
        let s = Session::read(&bad);
        assert_eq!(
            (s.tabs[0].split, s.tabs[0].panes[1].widths.0[1]),
            (0.5, None)
        );
    }

    #[test]
    fn a_window_always_comes_back_on_a_screen() {
        let screen = (0, 0, 1920, 1040);
        let at = |x, y| Window {
            x,
            y,
            ..session().window.unwrap()
        };
        for (x, y) in [(100, 100), (-800, 0), (1700, 900), (0, -7)] {
            assert_eq!(at(x, y).on_screen(screen), at(x, y));
        }
        for (x, y) in [(-5000, 0), (3000, 100), (100, 1500), (100, -400)] {
            let w = at(x, y).on_screen(screen);
            assert!(w.x >= 0 && w.y >= 0 && w.x + w.w <= 1920 && w.y + w.h <= 1040);
        }
        let small = at(3000, 0).on_screen((0, 0, 800, 600));
        assert_eq!((small.x, small.w, small.h), (0, 800, 600));
    }
}
