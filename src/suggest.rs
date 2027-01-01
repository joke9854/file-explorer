//! What is suggested while a path is typed: the folders whose names begin as the last part of it.

use std::path::{Path, PathBuf};

use crate::grid::Rect;
use crate::listing::{Location, os_string, wide};
use crate::{path, sort};

/// How many names of a folder are kept at most. They go when the path is no longer typed.
pub const MOST_KEPT: usize = 10_000;
/// How many can be seen at once.
const MOST_SEEN: usize = 8;
const WIDEST: f32 = 480.0;
const PAD: f32 = 4.0;
/// Below the path, and above the lower edge of the window.
const GAP: f32 = 4.0;
/// As high as the rows of a menu.
const ROW: f32 = 30.0;
/// The handle of its scrollbar, in the middle of the edge.
const BAR: f32 = 3.0;

#[derive(Default)]
pub struct Suggestions {
    /// The text that they were last looked up for.
    text: Vec<u16>,
    /// Where the part that is being typed begins.
    from: usize,
    /// The folder whose names these are. They are missing while it is read.
    folder: Option<PathBuf>,
    names: Option<Vec<Vec<u16>>>,
    rows: Vec<usize>,
    chosen: Option<usize>,
    /// The first one that can be seen.
    first: usize,
}

impl Suggestions {
    /// Nothing is suggested for the path that is there at first.
    pub fn new(text: &[u16]) -> Suggestions {
        Suggestions {
            text: text.to_vec(),
            ..Default::default()
        }
    }

    /// Something was typed, or only the caret moved. Returns a folder whose names have to be read.
    /// `expand` fills in variables such as `%TEMP%`.
    pub fn typed(
        &mut self,
        text: &[u16],
        here: &Location,
        expand: impl Fn(&[u16]) -> Vec<u16>,
    ) -> Option<PathBuf> {
        if text == self.text {
            return None;
        }
        self.look(text, here, expand)
    }

    /// The same when nothing was typed, but the list was asked for.
    pub fn look(
        &mut self,
        text: &[u16],
        here: &Location,
        expand: impl Fn(&[u16]) -> Vec<u16>,
    ) -> Option<PathBuf> {
        self.text = text.to_vec();
        self.close();
        let (folder, from) = place_of(text, here, expand)?;
        self.from = from;
        if self.folder.as_ref() == Some(&folder) {
            self.find();
            return None;
        }
        self.folder = Some(folder.clone());
        self.names = None;
        Some(folder)
    }

    /// The names in a folder, sorted. They may come after something else was typed.
    pub fn came(&mut self, folder: &Path, names: Vec<Vec<u16>>) {
        if self.folder.as_deref() == Some(folder) && self.names.is_none() {
            self.names = Some(names);
            self.find();
        }
    }

    fn find(&mut self) {
        let start = &self.text[self.from..];
        let begins = |name: &[u16]| {
            let mut pairs = name.iter().zip(start);
            name.len() >= start.len() && pairs.all(|(a, b)| same(*a, *b))
        };
        let names = self.names.iter().flatten().enumerate();
        self.rows = names.filter(|n| begins(n.1)).map(|n| n.0).collect();
    }

    /// Returns whether there was a list.
    pub fn close(&mut self) -> bool {
        (self.chosen, self.first) = (None, 0);
        !std::mem::take(&mut self.rows).is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn name(&self, row: usize) -> &[u16] {
        let names = self.names.as_deref().unwrap_or_default();
        self.rows.get(row).map_or(&[], |&i| &names[i])
    }

    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    /// One down or up. Between the last and the first one none is chosen, and Enter is for what was typed.
    pub fn step(&mut self, down: bool, seen: usize) {
        let last = self.rows.len().checked_sub(1);
        self.chosen = match (self.chosen, down) {
            (None, true) => last.map(|_| 0),
            (None, false) => last,
            (at, true) if at == last => None,
            (Some(at), true) => Some(at + 1),
            (Some(at), false) => at.checked_sub(1),
        };
        if let Some(at) = self.chosen {
            self.first = self.first.clamp((at + 1).saturating_sub(seen), at);
        }
    }

    pub fn scroll(&mut self, rows: isize, seen: usize) {
        let most = self.rows.len().saturating_sub(seen);
        self.first = self.first.saturating_add_signed(rows).min(most);
    }

    /// The path with one of them in the place of what was typed of it.
    pub fn with(&self, row: usize) -> Vec<u16> {
        [&self.text[..self.from], self.name(row)].concat()
    }

    /// Where the list is, for a path bar at this place.
    pub fn place(&self, bar: Rect, window: (f32, f32)) -> List {
        let y = bar.y + bar.h + GAP;
        let room = ((window.1 - GAP - y - 2.0 * PAD) / ROW).max(1.0) as usize;
        let seen = self.rows.len().min(MOST_SEEN).min(room);
        List {
            all: Rect {
                y,
                w: bar.w.min(WIDEST),
                h: seen as f32 * ROW + 2.0 * PAD,
                ..bar
            },
            first: self.first.min(self.rows.len() - seen),
            seen,
        }
    }
}

/// Where the list is, and which part of it can be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct List {
    pub all: Rect,
    pub first: usize,
    pub seen: usize,
}

impl List {
    /// The handle of a scrollbar at the right, if there are more than can be seen.
    pub fn thumb(self, count: usize) -> Option<Rect> {
        let track = self.all.h - 2.0 * PAD;
        (count > self.seen).then(|| {
            let h = (track * self.seen as f32 / count as f32).clamp(16.0, track);
            let most = (count - self.seen) as f32;
            Rect {
                x: self.all.x + self.all.w - (PAD + BAR) / 2.0,
                y: self.all.y + PAD + (track - h) * self.first as f32 / most,
                w: BAR,
                h,
            }
        })
    }

    /// Those that can be seen, with their places.
    pub fn rows(self) -> impl Iterator<Item = (usize, Rect)> {
        (0..self.seen).map(move |i| {
            let place = Rect {
                x: self.all.x + PAD,
                y: self.all.y + PAD + i as f32 * ROW,
                w: self.all.w - 2.0 * PAD,
                h: ROW,
            };
            (self.first + i, place)
        })
    }
}

fn same(a: u16, b: u16) -> bool {
    a == b || sort::fold(a) == sort::fold(b)
}

/// The folder that the last part of a path is in, and where that part begins.
fn place_of(
    text: &[u16],
    here: &Location,
    expand: impl Fn(&[u16]) -> Vec<u16>,
) -> Option<(PathBuf, usize)> {
    let separates = |&c: &u16| c == u16::from(b'\\') || c == u16::from(b'/');
    let Some(last) = text.iter().rposition(separates) else {
        // A name in this folder, and not "C:".
        let usual = !text.is_empty() && !text.contains(&u16::from(b':'));
        return match here {
            Location::Folder(p) if usual => Some((p.clone(), 0)),
            _ => None,
        };
    };
    let text = expand(&text[..=last]);
    // Half of a place in the network would be taken for a folder of this drive.
    let quotes = |c: &&u16| [u16::from(b'"'), u16::from(b' ')].contains(c);
    let bare: Vec<u16> = text.iter().skip_while(quotes).copied().collect();
    if !may_read(Path::new(&os_string(&bare))) {
        return None;
    }
    let Some(Location::Folder(folder)) = path::typed(&text, here) else {
        return None;
    };
    (folder.is_absolute() && may_read(&folder)).then_some((folder, last + 1))
}

/// Whether a folder may be read while its path is still being typed. A PC in the network is not asked for anything
/// before the name of the share is typed out, or it would be asked for every letter.
fn may_read(folder: &Path) -> bool {
    let text = String::from_utf16_lossy(&wide(folder.as_os_str())).replace('/', r"\");
    let Some(rest) = text.strip_prefix(r"\\") else {
        return true;
    };
    let mut parts = rest.split('\\');
    let pc = parts.next().unwrap_or_default();
    let share = parts.next().unwrap_or_default();
    // Without one of these behind it, the share could still become longer.
    !["", ".", "?"].contains(&pc) && !share.is_empty() && parts.next().is_some()
}

/// The names of the folders in a folder, as the list has them. `None` when it is no longer wanted.
pub fn read(folder: &Path, hidden: bool, stop: impl Fn() -> bool) -> Option<Vec<Vec<u16>>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder).ok()?.map_while(Result::ok) {
        if stop() {
            return None;
        }
        if is_folder(&entry, hidden) {
            names.push(wide(&entry.file_name()));
            if names.len() == MOST_KEPT {
                break;
            }
        }
    }
    let folded = |name: &[u16]| name.iter().map(|&c| sort::fold(c)).collect::<Vec<_>>();
    let mut names: Vec<_> = names.into_iter().map(|n| (folded(&n), n)).collect();
    names.sort_by(|a, b| sort::natural(&a.0, &b.0));
    Some(names.into_iter().map(|n| n.1).collect())
}

/// On Windows all of this comes with the list and costs no further access.
#[cfg(windows)]
fn is_folder(entry: &std::fs::DirEntry, hidden: bool) -> bool {
    use std::os::windows::fs::MetadataExt;
    let attributes = entry.metadata().map_or(0, |m| m.file_attributes());
    attributes & 0x10 != 0 && (hidden || !crate::listing::hidden(attributes))
}

#[cfg(not(windows))]
fn is_folder(entry: &std::fs::DirEntry, _: bool) -> bool {
    entry.path().is_dir()
}

/// For the tests and for showing it.
pub fn text(units: &[u16]) -> String {
    os_string(units).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn with(names: &[&str], typed: &str) -> Suggestions {
        let here = Location::Folder("/here".into());
        let mut s = Suggestions::new(&w("/here"));
        assert_eq!(
            s.typed(&w(typed), &here, <[u16]>::to_vec),
            Some("/here".into())
        );
        assert!(s.is_empty());
        s.came(Path::new("/here"), names.iter().map(|n| w(n)).collect());
        s
    }

    fn shown(s: &Suggestions) -> Vec<String> {
        (0..s.len()).map(|i| text(s.name(i))).collect()
    }

    #[test]
    fn what_begins_so_is_suggested() {
        let here = Location::Folder("/here".into());
        let mut s = with(&["Alpha", "alps", "Beta", "Élan"], "AL");
        assert_eq!(shown(&s), ["Alpha", "alps"]);
        // The same folder is not read again.
        assert_eq!(s.typed(&w("alph"), &here, <[u16]>::to_vec), None);
        assert_eq!(shown(&s), ["Alpha"]);
        assert_eq!(s.with(0), w("Alpha"));
        assert!(s.typed(&w("é"), &here, <[u16]>::to_vec).is_none());
        assert_eq!(shown(&s), ["Élan"]);
        s.typed(&w("alphabet"), &here, <[u16]>::to_vec);
        assert!(s.is_empty());
        // Nothing typed, nothing suggested, and not for a drive either.
        for text in ["", "c:"] {
            assert!(s.typed(&w(text), &here, <[u16]>::to_vec).is_none());
            assert!(s.is_empty(), "{text}");
        }
        assert!(
            s.typed(&w("a"), &Location::Home, <[u16]>::to_vec).is_none(),
            "a name without a folder"
        );
    }

    #[test]
    fn closed_until_something_else_is_typed() {
        let here = Location::Folder("/here".into());
        let mut s = with(&["Alpha", "alps"], "al");
        assert!(s.close());
        assert!(!s.close());
        // The caret moved.
        assert!(s.typed(&w("al"), &here, <[u16]>::to_vec).is_none());
        assert!(s.is_empty());
        s.look(&w("al"), &here, <[u16]>::to_vec);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn what_comes_late_is_dropped() {
        let mut s = with(&["Alpha"], "a");
        s.came(Path::new("/other"), vec![w("Axe")]);
        s.came(Path::new("/here"), vec![w("Axe")]);
        assert_eq!(shown(&s), ["Alpha"]);
    }

    #[test]
    fn keys_choose_and_the_list_follows() {
        let names: Vec<String> = (0..12).map(|i| format!("a{i:02}")).collect();
        let mut s = with(&names.iter().map(|n| &**n).collect::<Vec<_>>(), "a");
        let bar = Rect {
            x: 100.0,
            y: 50.0,
            w: 900.0,
            h: 32.0,
        };
        let list = s.place(bar, (1000.0, 700.0));
        assert_eq!((list.seen, list.first), (MOST_SEEN, 0));
        // The handle goes from the top to the bottom.
        let thumb = list.thumb(12).unwrap();
        assert_eq!((thumb.y, thumb.h), (90.0, 160.0));
        assert_eq!(list.thumb(8), None);
        assert_eq!((list.all.w, list.all.y), (WIDEST, 86.0));
        // In a low window only what fits.
        assert_eq!(s.place(bar, (1000.0, 190.0)).seen, 3);
        s.step(true, 8);
        assert_eq!(s.chosen(), Some(0));
        (0..8).for_each(|_| s.step(true, 8));
        assert_eq!(s.chosen(), Some(8));
        let list = s.place(bar, (1000.0, 700.0));
        assert_eq!(list.rows().map(|r| r.0).collect::<Vec<_>>()[..2], [1, 2]);
        s.scroll(-5, 8);
        assert_eq!(s.place(bar, (1000.0, 700.0)).first, 0);
        s.scroll(50, 8);
        let list = s.place(bar, (1000.0, 700.0));
        assert_eq!((list.first, list.thumb(12).unwrap().y), (4, 170.0));
        (0..3).for_each(|_| s.step(true, 8));
        assert_eq!(s.chosen(), Some(11));
        s.step(true, 8);
        assert_eq!(s.chosen(), None);
        s.step(false, 8);
        assert_eq!(s.chosen(), Some(11));
        // Another letter starts anew.
        let here = Location::Folder("/here".into());
        s.typed(&w("a0"), &here, <[u16]>::to_vec);
        assert_eq!((s.len(), s.chosen(), s.first), (10, None, 0));
    }

    #[test]
    fn a_network_pc_is_asked_only_when_the_share_is_typed_out() {
        for (path, may) in [
            (r"C:\", true),
            (r"\\", false),
            (r"\\nas", false),
            (r"\\nas\", false),
            (r"\\nas\films", false),
            (r"\\nas\films\", true),
            (r"\\nas\films\new", true),
            (r"\\.\pipe\", false),
            (r"\\?\UNC\nas\", false),
            ("//nas/fil", false),
        ] {
            assert_eq!(may_read(Path::new(path)), may, "{path}");
        }
    }

    #[test]
    fn only_folders_are_read() {
        let folder = std::env::temp_dir().join(format!("suggest-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("b 10")).unwrap();
        for name in ["b 9", "SKB", "SchCache", "secure", "Élan"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("b.txt"), "x").unwrap();
        let names = read(&folder, false, || false).unwrap();
        assert!(read(&folder, false, || true).is_none());
        assert!(read(&folder.join("gone"), false, || false).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
        let names: Vec<String> = names.iter().map(|n| text(n)).collect();
        // Capitals and accents do not count, as in the list.
        let order = ["b 9", "b 10", "Élan", "SchCache", "secure", "SKB"];
        assert_eq!(names, order);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths() {
        let here = Location::Folder(r"C:\Users".into());
        let nas = Location::Folder(r"\\nas\films".into());
        let filled = |t: &[u16]| w(&text(t).replace("%TEMP%", r"D:\Temp"));
        for (typed, here, folder) in [
            (r"C:\Us", &here, Some((r"C:\", 3))),
            (r#""C:\Us"#, &here, Some((r"C:\", 4))),
            ("c:/users/", &here, Some((r"c:\users\", 9))),
            (r"me\do", &here, Some((r"C:\Users\me\", 3))),
            (r"%TEMP%\x", &here, Some((r"D:\Temp\", 7))),
            (r"\Win", &here, Some((r"C:\", 1))),
            (r"\\nas\fi", &here, None),
            (r#""\\nas\fi"#, &here, None),
            ("//nas/fi", &here, None),
            (r"\\nas\films\n", &here, Some((r"\\nas\films\", 12))),
            (r"a\b", &Location::Home, None),
            (r"c:", &here, None),
            // Here, the share is known.
            ("ne", &nas, Some((r"\\nas\films", 0))),
        ] {
            let found = place_of(&w(typed), here, filled);
            let wanted = folder.map(|(p, n)| (PathBuf::from(p), n));
            assert_eq!(found, wanted, "{typed}");
        }
    }
}
