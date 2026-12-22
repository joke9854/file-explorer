//! What is remembered when the window closes, and how it is written down: a small text file with
//! one thing per line. Whatever cannot be understood is left out, never a reason not to start.

use std::fmt::Write;
use std::path::PathBuf;

use crate::frame::Widths;
use crate::listing::{Column, Location, Order, os_string, wide};

const FIRST_LINE: &str = "file-explorer settings 1";
const MOST_TABS: usize = 500;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub window: Option<Window>,
    pub show_hidden: bool,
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
    pub list: bool,
    pub order: Order,
    pub widths: Widths,
}

const COLUMNS: [(Column, &str); 4] = [
    (Column::Name, "name"),
    (Column::Date, "date"),
    (Column::Type, "type"),
    (Column::Size, "size"),
];

impl Session {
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
        let _ = writeln!(out, "hidden {hidden}\nshown {}", self.shown);
        for tab in &self.tabs {
            let _ = writeln!(out, "tab {} {}", tab.split, tab.active);
            for pane in &tab.panes {
                pane.write(&mut out);
            }
        }
        out
    }

    pub fn read(text: &str) -> Session {
        let mut out = Session::default();
        let mut lines = text.lines();
        if lines.next() != Some(FIRST_LINE) {
            return out;
        }
        for line in lines {
            let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
            match what {
                "window" => out.window = Window::read(rest),
                "hidden" => out.show_hidden = rest == "yes",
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
                _ => {}
            }
        }
        out.tabs.retain(|t| !t.panes.is_empty());
        for tab in &mut out.tabs {
            tab.active = tab.active.min(tab.panes.len() - 1);
        }
        out.shown = out.shown.min(out.tabs.len().saturating_sub(1));
        out
    }
}

fn number(text: &str, least: f32, most: f32) -> Option<f32> {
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

impl Pane {
    fn write(&self, out: &mut String) {
        let view = if self.list { "list" } else { "grid" };
        let by = COLUMNS.iter().find(|c| c.0 == self.order.by);
        let by = by.map_or("name", |c| c.1);
        let way = if self.order.descending { "down" } else { "up" };
        let _ = write!(out, "pane {view} {by} {way}");
        for width in self.widths.0 {
            let _ = match width {
                Some(w) => write!(out, " {w}"),
                None => write!(out, " -"),
            };
        }
        // The path is last, because it may contain spaces. Without one it is the list of drives.
        out.push(' ');
        if let Location::Folder(path) = &self.place {
            out.push_str(&escape(&wide(path.as_os_str())));
        }
        out.push('\n');
    }

    fn read(text: &str) -> Option<Pane> {
        let mut words = text.splitn(8, ' ');
        let list = words.next()? == "list";
        let by = words.next()?;
        let by = COLUMNS.iter().find(|c| c.1 == by)?.0;
        let descending = words.next()? == "down";
        let mut widths = Widths::default();
        for width in &mut widths.0 {
            *width = number(words.next()?, 20.0, 10_000.0);
        }
        let path = unescape(words.next()?);
        Some(Pane {
            place: if path.is_empty() {
                Location::Drives
            } else {
                Location::Folder(PathBuf::from(os_string(&path)))
            },
            list,
            order: Order { by, descending },
            widths,
        })
    }
}

/// Windows allows names that are not proper text. What cannot be written as it is becomes a
/// number between `<` and `>`, which no name can contain.
fn escape(path: &[u16]) -> String {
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

fn unescape(text: &str) -> Vec<u16> {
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

    fn pane(place: &str) -> Pane {
        Pane {
            place: Location::Folder(place.into()),
            list: false,
            order: Order::default(),
            widths: Widths::default(),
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
            shown: 1,
            tabs: vec![
                Tab {
                    split: 0.3,
                    active: 1,
                    panes: vec![
                        pane(r"C:\with  two spaces\è 日本 🎉 "),
                        Pane {
                            place: Location::Drives,
                            list: true,
                            order: Order {
                                by: Column::Date,
                                descending: true,
                            },
                            widths: Widths([None, Some(133.25), None, Some(61.0)]),
                        },
                    ],
                },
                Tab {
                    split: 0.5,
                    active: 0,
                    panes: vec![pane(r"\\nas\films")],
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
