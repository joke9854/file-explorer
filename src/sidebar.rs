//! The places at the left: usual folders and drives. The Home page shows the same ones, and the
//! favourites between them.

use std::ops::Range;
use std::path::PathBuf;

use crate::favourites::Favourite;
use crate::grid::Rect;
use crate::listing::{Facts, Kind, Listing, wide};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Disc,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Such as `C:\`.
    pub root: String,
    pub kind: DriveKind,
    /// Empty until the drive has answered.
    pub name: String,
    /// Free and total bytes.
    pub space: Option<(u64, u64)>,
}

impl Drive {
    pub fn title(&self) -> String {
        let letter = self.root.trim_end_matches('\\');
        if self.name.is_empty() {
            letter.into()
        } else {
            format!("{} ({letter})", self.name)
        }
    }

    pub fn free(&self) -> String {
        match self.space {
            Some((free, _)) => format!("{} free", crate::format::bytes(free)),
            None => String::new(),
        }
    }

    /// How full it is, from 0 to 1.
    pub fn used(&self) -> Option<f32> {
        let (free, total) = self.space.filter(|s| s.1 > 0)?;
        Some((1.0 - free as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Default)]
pub struct Sidebar {
    pub places: Vec<Place>,
    pub drives: Vec<Drive>,
    /// Only on the Home page.
    pub favourites: Vec<Favourite>,
    pub scroll: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Home,
    Place(usize),
    /// The title above the drives, which leads to the list of them.
    Drives,
    Drive(usize),
}

const TOP: f32 = 8.0;
const PLACE: f32 = 30.0;
const TITLE: f32 = 34.0;
const DRIVE: f32 = 50.0;

impl Sidebar {
    /// Everything it shows, from its own top left corner.
    pub fn spots(&self, width: f32) -> impl Iterator<Item = (Spot, Rect)> {
        let row = move |y: f32, h: f32| Rect {
            x: 6.0,
            y,
            w: (width - 12.0).max(0.0),
            h,
        };
        let home = TOP - self.scroll;
        let top = home + PLACE;
        let title = top + self.places.len() as f32 * PLACE + 6.0;
        let drives = title + TITLE;
        let each = |r: Range<usize>| r.map(|i| (i, i as f32));
        [(Spot::Home, row(home, PLACE))]
            .into_iter()
            .chain(
                each(0..self.places.len())
                    .map(move |(i, n)| (Spot::Place(i), row(top + n * PLACE, PLACE))),
            )
            .chain([(Spot::Drives, row(title, TITLE - 4.0))])
            .chain(
                each(0..self.drives.len())
                    .map(move |(i, n)| (Spot::Drive(i), row(drives + n * DRIVE, DRIVE))),
            )
    }

    pub fn hit(&self, x: f32, y: f32, width: f32) -> Option<Spot> {
        self.spots(width)
            .find(|(_, r)| r.contains(x, y))
            .map(|(s, _)| s)
    }

    pub fn scroll_by(&mut self, dy: f32, height: f32) {
        let content = 2.0 * TOP
            + (1 + self.places.len()) as f32 * PLACE
            + 6.0
            + TITLE
            + self.drives.len() as f32 * DRIVE;
        self.scroll = (self.scroll + dy).clamp(0.0, (content - height).max(0.0));
    }

    /// Takes the drives that exist now, keeping what is already known about them.
    pub fn set_drives(&mut self, now: Vec<Drive>) {
        let old = std::mem::take(&mut self.drives);
        self.drives = now
            .into_iter()
            .map(|d| {
                old.iter()
                    .find(|o| o.root == d.root && o.kind == d.kind)
                    .cloned()
                    .unwrap_or(d)
            })
            .collect();
    }

    /// Fills in what a drive answered. Returns whether anything changed.
    pub fn learn(&mut self, drive: Drive) -> bool {
        match self.drives.iter_mut().find(|d| d.root == drive.root) {
            Some(d) if *d != drive => {
                *d = drive;
                true
            }
            _ => false,
        }
    }

    /// The items of the Home page.
    pub fn home(&self) -> Listing {
        let mut list = Listing::default();
        for place in &self.places {
            list.push(&wide(place.path.as_os_str()), Facts::new(Kind::Place));
        }
        for f in &self.favourites {
            // A usual folder is on the page already.
            if self.place(&f.path).is_none() {
                let kind = if f.folder {
                    Kind::PinnedFolder
                } else {
                    Kind::PinnedFile
                };
                list.push(&f.path, Facts::new(kind));
            }
        }
        for drive in &self.drives {
            let root: Vec<u16> = drive.root.encode_utf16().collect();
            list.push(&root, Facts::new(Kind::Drive));
        }
        list
    }

    pub fn place(&self, path: &[u16]) -> Option<&Place> {
        let mut places = self.places.iter();
        places.find(|p| wide(p.path.as_os_str()) == path)
    }

    pub fn drive(&self, root: &[u16]) -> Option<&Drive> {
        self.drives
            .iter()
            .find(|d| d.root.encode_utf16().eq(root.iter().copied()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(root: &str) -> Drive {
        Drive {
            root: root.into(),
            kind: DriveKind::Fixed,
            name: String::new(),
            space: None,
        }
    }

    #[test]
    fn drives_keep_what_is_known() {
        let mut s = Sidebar::default();
        s.set_drives(vec![drive("C:\\")]);
        let known = Drive {
            name: "Windows".into(),
            space: Some((25 << 30, 100 << 30)),
            ..drive("C:\\")
        };
        assert!(s.learn(known.clone()) && !s.learn(known.clone()));
        assert!(!s.learn(drive("X:\\")));
        s.set_drives(vec![drive("C:\\"), drive("E:\\")]);
        assert_eq!(s.drives, [known.clone(), drive("E:\\")]);
        assert_eq!(known.title(), "Windows (C:)");
        assert_eq!(known.free(), "25.0 GB free");
        assert_eq!(known.used(), Some(0.75));
        assert_eq!(s.drives[1].title(), "E:");
        let root: Vec<u16> = "E:\\".encode_utf16().collect();
        assert_eq!(s.drive(&root), Some(&s.drives[1]));
    }

    #[test]
    fn home_shows_the_folders_and_then_the_drives() {
        let mut s = Sidebar::default();
        assert!(s.home().is_empty());
        s.set_drives(vec![drive("C:\\")]);
        s.places.push(Place {
            name: "Documenti".into(),
            path: "docs".into(),
        });
        let home = s.home();
        assert_eq!((home.len(), home.groups()), (2, [1, 1]));
        assert_eq!(home.kind(1), Kind::Drive);
        assert_eq!(s.place(home.name(0)), Some(&s.places[0]));
        assert_eq!(s.drive(home.name(1)), Some(&s.drives[0]));
        for (path, folder) in [("docs", true), ("a\\b", true), ("c.txt", false)] {
            let path = path.encode_utf16().collect();
            s.favourites.push(Favourite { path, folder });
        }
        let home = s.home();
        assert_eq!((home.len(), home.groups()), (4, [1, 3]));
        assert_eq!(home.kind(2), Kind::PinnedFile);
    }

    #[test]
    fn finds_what_is_under_the_mouse_after_scrolling() {
        let mut s = Sidebar::default();
        for i in 0..7 {
            s.places.push(Place {
                name: i.to_string(),
                path: i.to_string().into(),
            });
        }
        s.set_drives(('C'..'M').map(|c| drive(&format!("{c}:\\"))).collect());
        assert_eq!(s.hit(20.0, 20.0, 200.0), Some(Spot::Home));
        s.scroll_by(1e6, 300.0);
        let last = s.spots(200.0).last().unwrap();
        assert!(last.1.y + last.1.h <= 300.0);
        for (spot, r) in s.spots(200.0).collect::<Vec<_>>() {
            assert_eq!(s.hit(r.x + 1.0, r.y + 1.0, 200.0), Some(spot));
        }
        s.scroll_by(-1e6, 300.0);
        assert_eq!(s.scroll, 0.0);
        s.scroll_by(50.0, 5000.0);
        assert_eq!(s.scroll, 0.0);
    }
}
