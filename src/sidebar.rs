//! The places at the left: usual folders and drives. The Home page shows most of the folders, and
//! the favourites below them; folders among those are here too.

use crate::words::common as words;
use std::path::{Path, PathBuf};

use crate::art;
use crate::choices::BIN;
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
            Some((free, _)) => words::FREE.with(crate::format::bytes(free)),
            None => String::new(),
        }
    }

    /// Below its bar.
    pub fn free_of(&self) -> String {
        use crate::format::bytes;
        match self.space {
            Some((free, total)) => words::FREE_OF.fill(&[&bytes(free), &bytes(total)]),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Places,
    Favourites,
    Drives,
}

pub const SECTIONS: [Section; 3] = [Section::Places, Section::Favourites, Section::Drives];

/// The order the person chose. Lists are empty until something was moved in them; what they do not know comes last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    pub sections: Vec<Section>,
    /// Paths, an empty one for Home, and `BIN`.
    pub places: Vec<Vec<u16>>,
    pub drives: Vec<Vec<u16>>,
}

/// What is in the Recycle Bin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InBin {
    pub items: u64,
    pub bytes: u64,
}

/// What can be moved to another place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Section(Section),
    Entry(Spot),
}

/// Something that stays the same when the order changes: the title of a section, or an entry by its path.
pub type Mark = (Section, Option<Vec<u16>>);

/// All that is needed to go back to an order.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    order: Order,
    favourites: Vec<Vec<u16>>,
}

/// Where everything is, from the top left corner of the sidebar.
#[derive(Debug, Default)]
pub struct Layout {
    pub spots: Vec<(Spot, Rect)>,
    /// That of the drives is among the spots too, because it leads somewhere.
    pub titles: Vec<(Section, Rect)>,
    /// The upper edges of the sections that are shown.
    starts: Vec<(Section, f32)>,
    end: f32,
}

#[derive(Default)]
pub struct Sidebar {
    pub order: Order,
    pub places: Vec<Place>,
    pub drives: Vec<Drive>,
    pub favourites: Vec<Favourite>,
    /// Files opened lately, the last one first. Empty unless the person wants to see them.
    pub recent: Vec<Vec<u16>>,
    /// The person's own folder, which is not on the Home page unless it is a favourite.
    pub own: Option<PathBuf>,
    /// Unknown until it was looked at.
    pub bin: Option<InBin>,
    pub scroll: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Home,
    Place(usize),
    /// The Recycle Bin, which is a place of its own and no folder.
    Bin,
    /// The title above the drives, which leads to the list of them.
    Drives,
    Drive(usize),
    /// One of the favourites, always a folder.
    Favourite(usize),
}

const TOP: f32 = 7.0;
const SIDE: f32 = 6.0;
const BOTTOM: f32 = 12.0;
const ROW: f32 = 30.0;
/// A title with the room above and below it.
const TITLE: f32 = 36.0;
pub const TITLE_ABOVE: f32 = 13.0;
pub const DRIVE: f32 = 56.0;

impl Sidebar {
    /// The folders among the favourites. A file is only on the Home page: one click here would start a program.
    fn folders(&self) -> impl Iterator<Item = usize> {
        let all = self.favourites.iter().enumerate();
        all.filter(|(_, f)| f.folder && self.place(&f.path).is_none())
            .map(|(i, _)| i)
    }

    /// All sections, also those without anything in them.
    fn sections(&self) -> Vec<Section> {
        let mut all = SECTIONS.to_vec();
        let last = self.order.sections.len();
        let place = |s: &Section| self.order.sections.iter().position(|o| o == s);
        all.sort_by_key(|s| place(s).unwrap_or(last));
        all
    }

    /// What is in a section, in its order.
    fn entries(&self, section: Section) -> Vec<Spot> {
        let (mut all, order): (Vec<Spot>, _) = match section {
            Section::Places => {
                let places = (0..self.places.len()).map(Spot::Place);
                (
                    std::iter::once(Spot::Home)
                        .chain(places)
                        .chain([Spot::Bin])
                        .collect(),
                    &self.order.places,
                )
            }
            Section::Favourites => return self.folders().map(Spot::Favourite).collect(),
            Section::Drives => (
                (0..self.drives.len()).map(Spot::Drive).collect(),
                &self.order.drives,
            ),
        };
        all.sort_by_key(|&s| {
            let name = self.name(s);
            order.iter().position(|o| *o == name).unwrap_or(order.len())
        });
        all
    }

    /// What stays the same of an entry. Empty for Home, and for what is not there.
    fn name(&self, spot: Spot) -> Vec<u16> {
        match spot {
            Spot::Home | Spot::Drives => Vec::new(),
            Spot::Bin => BIN.encode_utf16().collect(),
            Spot::Place(i) => (self.places.get(i)).map_or(Vec::new(), |p| wide(p.path.as_os_str())),
            Spot::Favourite(i) => self
                .favourites
                .get(i)
                .map_or(Vec::new(), |f| f.path.clone()),
            Spot::Drive(i) => {
                let drive = self.drives.get(i);
                drive.map_or(Vec::new(), |d| d.root.encode_utf16().collect())
            }
        }
    }

    fn section_of(spot: Spot) -> Section {
        match spot {
            Spot::Home | Spot::Place(_) | Spot::Bin => Section::Places,
            Spot::Favourite(_) => Section::Favourites,
            Spot::Drive(_) | Spot::Drives => Section::Drives,
        }
    }

    pub fn mark(&self, spot: Spot) -> Mark {
        let name = (spot != Spot::Drives).then(|| self.name(spot));
        (Self::section_of(spot), name)
    }

    /// Where every title and entry is.
    pub fn marks(&self, width: f32) -> Vec<(Mark, f32)> {
        let now = self.layout(width);
        let titles = now.titles.iter().map(|t| ((t.0, None), t.1.y));
        let entries = now.spots.iter().filter(|s| s.0 != Spot::Drives);
        titles
            .chain(entries.map(|s| (self.mark(s.0), s.1.y)))
            .collect()
    }

    /// Whether anything is in another order than usual. Favourites have none that is usual.
    pub fn arranged(&self) -> bool {
        let usual = Sidebar {
            places: self.places.clone(),
            drives: self.drives.clone(),
            ..Sidebar::default()
        };
        let differs = |s| self.entries(s) != usual.entries(s);
        self.sections() != SECTIONS || differs(Section::Places) || differs(Section::Drives)
    }

    pub fn before(&self) -> Before {
        Before {
            order: self.order.clone(),
            favourites: self.favourites.iter().map(|f| f.path.clone()).collect(),
        }
    }

    /// Goes back to an earlier order. Favourites that came since then are last.
    pub fn put_back(&mut self, before: Before) {
        self.order = before.order;
        let last = before.favourites.len();
        let place = |f: &Favourite| before.favourites.iter().position(|b| *b == f.path);
        self.favourites.sort_by_key(|f| place(f).unwrap_or(last));
    }

    /// The parts that `part` is one of, as they are shown, and which one it is.
    fn beside(&self, part: Part) -> Option<(Vec<Part>, usize)> {
        let all: Vec<Part> = match part {
            Part::Section(_) => {
                let shown = self.layout(0.0).starts;
                shown.iter().map(|s| Part::Section(s.0)).collect()
            }
            Part::Entry(spot) => {
                let all = self.entries(Self::section_of(spot));
                all.into_iter().map(Part::Entry).collect()
            }
        };
        let at = all.iter().position(|p| *p == part)?;
        Some((all, at))
    }

    /// Where `part` could go: the places between those beside it, at the start and at the end.
    pub fn gaps(&self, part: Part, width: f32) -> Vec<f32> {
        let now = self.layout(width);
        match part {
            Part::Section(_) => {
                let starts = now.starts.iter().map(|s| s.1);
                starts.chain([now.end - self.scroll - BOTTOM]).collect()
            }
            Part::Entry(spot) => {
                let section = Self::section_of(spot);
                let here =
                    |s: &&(Spot, Rect)| s.0 != Spot::Drives && Self::section_of(s.0) == section;
                let all: Vec<Rect> = now.spots.iter().filter(here).map(|s| s.1).collect();
                let end = all.last().map(|r| r.y + r.h);
                all.iter().map(|r| r.y).chain(end).collect()
            }
        }
    }

    /// The gap that is nearest to a place.
    pub fn gap_at(&self, part: Part, y: f32, width: f32) -> usize {
        let gaps = self.gaps(part, width);
        let far = |i: &usize| (gaps[*i] - y).abs();
        let nearest = (0..gaps.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        nearest.unwrap_or(0)
    }

    /// Moves something into a gap. Returns whether that changed anything.
    pub fn put(&mut self, part: Part, gap: usize) -> bool {
        let Some((mut all, at)) = self.beside(part) else {
            return false;
        };
        if gap == at || gap == at + 1 || gap > all.len() {
            return false;
        }
        all.insert(gap, part);
        all.remove(if gap < at { at + 1 } else { at });
        match part {
            Part::Section(_) => {
                let shown = all.iter().filter_map(|p| match p {
                    Part::Section(s) => Some(*s),
                    Part::Entry(_) => None,
                });
                let mut order: Vec<Section> = shown.collect();
                // One that is not shown now stays behind the one it was behind.
                let old = self.sections();
                for (i, &s) in old.iter().enumerate() {
                    if !order.contains(&s) {
                        let before = i.checked_sub(1).map(|i| old[i]);
                        let at = order.iter().position(|&o| Some(o) == before);
                        order.insert(at.map_or(0, |at| at + 1), s);
                    }
                }
                self.order.sections = order;
            }
            Part::Entry(spot) => {
                let spots = all.iter().filter_map(|p| match p {
                    Part::Entry(s) => Some(*s),
                    Part::Section(_) => None,
                });
                let names: Vec<_> = spots.map(|s| self.name(s)).collect();
                match Self::section_of(spot) {
                    Section::Places => self.order.places = names,
                    Section::Drives => self.order.drives = names,
                    Section::Favourites => {
                        // Files among them, which are only on the Home page, stay where they are.
                        let slots: Vec<usize> = self.folders().collect();
                        let old = self.favourites.clone();
                        for (slot, name) in slots.into_iter().zip(names) {
                            if let Some(f) = old.iter().find(|f| f.path == name) {
                                self.favourites[slot] = f.clone();
                            }
                        }
                    }
                }
            }
        }
        true
    }

    /// The gap for one step up or down, if there is one.
    pub fn step(&self, part: Part, up: bool) -> Option<usize> {
        let (all, at) = self.beside(part)?;
        if up {
            at.checked_sub(1)
        } else {
            Some(at + 2).filter(|&gap| gap <= all.len())
        }
    }

    /// What is under this place, to be moved.
    pub fn part_at(&self, x: f32, y: f32, width: f32) -> Option<Part> {
        match self.hit(x, y, width) {
            Some(Spot::Drives) => Some(Part::Section(Section::Drives)),
            Some(spot) => Some(Part::Entry(spot)),
            None => self.title_at(x, y, width).map(Part::Section),
        }
    }

    pub fn title_at(&self, x: f32, y: f32, width: f32) -> Option<Section> {
        let all = self.layout(width).titles;
        all.iter().find(|t| t.1.contains(x, y)).map(|t| t.0)
    }

    /// The section that something belongs to.
    pub fn section(part: Part) -> Section {
        match part {
            Part::Section(s) => s,
            Part::Entry(spot) => Self::section_of(spot),
        }
    }

    pub fn layout(&self, width: f32) -> Layout {
        let mut y = TOP - self.scroll;
        let mut out = Layout::default();
        let mut next = |h: f32| {
            y += h;
            Rect {
                x: SIDE,
                y: y - h,
                w: (width - 2.0 * SIDE).max(0.0),
                h,
            }
        };
        for section in self.sections() {
            let entries = self.entries(section);
            if entries.is_empty() && section == Section::Favourites {
                continue;
            }
            out.starts.push((section, next(0.0).y));
            // The places need no title at the top.
            if section != Section::Places || out.starts.len() > 1 {
                let title = next(TITLE);
                out.titles.push((section, title));
                if section == Section::Drives {
                    out.spots.push((Spot::Drives, title));
                }
            }
            let high = if section == Section::Drives {
                DRIVE
            } else {
                ROW
            };
            for spot in entries {
                out.spots.push((spot, next(high)));
            }
        }
        out.end = next(0.0).y + self.scroll + BOTTOM;
        out
    }

    /// Everything that can be clicked, from its own top left corner.
    pub fn spots(&self, width: f32) -> Vec<(Spot, Rect)> {
        self.layout(width).spots
    }

    pub fn hit(&self, x: f32, y: f32, width: f32) -> Option<Spot> {
        self.spots(width)
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(s, _)| s)
    }

    pub fn scroll_by(&mut self, dy: f32, height: f32) {
        let content = self.layout(0.0).end;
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

    /// The items of the Home page. `alone` is when the sidebar has no room: then there must be
    /// another way to the drives.
    pub fn home(&self, alone: bool) -> Listing {
        let mut list = Listing::default();
        let own = self.own.as_ref().map(|p| p.as_os_str());
        let on_page =
            |p: &&Place| !own.is_some_and(|own| p.path.as_os_str().eq_ignore_ascii_case(own));
        for place in self.places.iter().filter(on_page) {
            list.push(&wide(place.path.as_os_str()), Facts::new(Kind::Place));
        }
        if alone {
            let name: Vec<u16> = words::THIS_PC.now().encode_utf16().collect();
            list.push(&name, Facts::new(Kind::Computer));
        }
        for f in &self.favourites {
            // A usual folder is on the page already.
            if self.place(&f.path).filter(on_page).is_none() {
                let kind = if f.folder {
                    Kind::PinnedFolder
                } else {
                    Kind::PinnedFile
                };
                list.push(&f.path, Facts::new(kind));
            }
        }
        for path in &self.recent {
            if !self.favourites.iter().any(|f| f.path == *path) {
                list.push(path, Facts::new(Kind::Recent));
            }
        }
        list
    }

    pub fn place(&self, path: &[u16]) -> Option<&Place> {
        let mut places = self.places.iter();
        places.find(|p| wide(p.path.as_os_str()) == path)
    }

    /// The drive that something lies on.
    pub fn drive_of(&self, path: &std::path::Path) -> Option<&Drive> {
        let letter = crate::listing::Location::Folder(path.into()).drive()?;
        let is = |d: &&Drive| {
            d.root
                .chars()
                .next()
                .is_some_and(|c| c.eq_ignore_ascii_case(&letter))
        };
        self.drives.iter().find(is)
    }

    pub fn drive(&self, root: &[u16]) -> Option<&Drive> {
        self.drives
            .iter()
            .find(|d| d.root.encode_utf16().eq(root.iter().copied()))
    }

    /// The icon of one of the usual folders, if this is one of those in the sidebar. Another with the same name is none.
    pub fn usual(&self, path: &Path) -> Option<art::Place> {
        let place = self.places.iter().find(|p| p.path == path)?;
        art::Place::of(&place.path.file_name()?.to_string_lossy())
    }

    /// Empty until it is known what is in it.
    pub fn bin_icon(&self) -> art::Place {
        match self.bin.is_some_and(|b| b.items > 0) {
            true => art::Place::FullBin,
            false => art::Place::Bin,
        }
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
    fn usual_folders_are_known_by_their_path() {
        // On other systems `\` does not part a path.
        let at = |name: &str| PathBuf::from("/Users/me").join(name);
        let place = |name: &str| Place {
            name: name.into(),
            path: at(name),
        };
        let mut s = Sidebar {
            places: vec![place(""), place("Downloads"), place("Pictures")],
            ..Sidebar::default()
        };
        assert_eq!(s.usual(&at("Downloads")), Some(art::Place::Downloads));
        assert_eq!(s.usual(&at("Pictures")), Some(art::Place::Pictures));
        for other in ["Downloads/Music", "Downloads/Downloads", "Music", ""] {
            assert_eq!(s.usual(&at(other)), None, "{other}");
        }
        assert_eq!(s.bin_icon(), art::Place::Bin);
        for (items, icon) in [(0, art::Place::Bin), (3, art::Place::FullBin)] {
            s.bin = Some(InBin { items, bytes: 9 });
            assert_eq!(s.bin_icon(), icon);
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
    fn home_shows_the_folders_and_then_the_favourites() {
        let mut s = Sidebar::default();
        assert!(s.home(false).is_empty());
        s.set_drives(vec![drive("C:\\")]);
        s.own = Some("me".into());
        for path in ["me", "docs"] {
            s.places.push(Place {
                name: path.to_uppercase(),
                path: path.into(),
            });
        }
        let home = s.home(false);
        assert_eq!((home.len(), home.groups()), (1, [1, 1]));
        assert_eq!(s.place(home.name(0)), Some(&s.places[1]));
        assert!(home.lacks_favourites());
        // The own folder can be a favourite; the other usual ones are there anyway.
        for (path, folder) in [("docs", true), ("me", true), ("c.txt", false)] {
            let path = path.encode_utf16().collect();
            s.favourites.push(Favourite { path, folder });
        }
        let home = s.home(false);
        assert_eq!((home.len(), home.groups()), (3, [1, 3]));
        assert_eq!(home.kind(1), Kind::PinnedFolder);
        assert_eq!(home.kind(2), Kind::PinnedFile);
        assert!(!home.lacks_favourites());
        // Recent files come last, but not those that are favourites.
        s.recent = ["c.txt", "d.txt"]
            .map(|p| p.encode_utf16().collect())
            .into();
        let with = s.home(false);
        assert_eq!((with.len(), with.groups()), (4, [1, 3]));
        assert_eq!(with.kind(3), Kind::Recent);
        s.recent.clear();
        // Without the sidebar there is another way to the drives.
        let home = s.home(true);
        assert_eq!((home.kind(1), home.groups()), (Kind::Computer, [2, 4]));
    }

    fn full() -> Sidebar {
        let mut s = Sidebar::default();
        for name in ["me", "docs", "music"] {
            s.places.push(Place {
                name: name.into(),
                path: name.into(),
            });
        }
        s.set_drives(vec![drive("C:\\"), drive("E:\\")]);
        for (path, folder) in [("a", true), ("f.txt", false), ("b", true), ("c", true)] {
            let path = path.encode_utf16().collect();
            s.favourites.push(Favourite { path, folder });
        }
        s
    }

    fn shown(s: &Sidebar) -> String {
        let spots = s.spots(200.0);
        let mut out: Vec<String> = Vec::new();
        for (spot, r) in spots {
            assert_eq!(s.hit(r.x + 1.0, r.y + 1.0, 200.0), Some(spot));
            out.push(match spot {
                Spot::Home => "home".into(),
                Spot::Drives => "|".into(),
                _ => String::from_utf16_lossy(&s.name(spot)),
            });
        }
        out.join(" ")
    }

    #[test]
    fn everything_can_be_moved() {
        use Part::{Entry, Section as Whole};
        let mut s = full();
        assert_eq!(shown(&s), "home me docs music :bin a b c | C:\\ E:\\");
        assert!(!s.arranged());
        let before = s.before();
        // Music in front of Home, and nothing for the places on both sides of where it is.
        assert!(!s.put(Entry(Spot::Place(2)), 3) && !s.put(Entry(Spot::Place(2)), 4));
        assert!(s.put(Entry(Spot::Place(2)), 0));
        assert_eq!(shown(&s), "music home me docs :bin a b c | C:\\ E:\\");
        assert!(s.put(Entry(Spot::Home), 4));
        assert_eq!(shown(&s), "music me docs home :bin a b c | C:\\ E:\\");
        // Files among the favourites stay where they are.
        assert!(s.put(Entry(Spot::Favourite(0)), 3));
        assert_eq!(shown(&s), "music me docs home :bin b c a | C:\\ E:\\");
        assert_eq!(
            s.favourites[1].path,
            "f.txt".encode_utf16().collect::<Vec<_>>()
        );
        assert!(s.put(Entry(Spot::Drive(1)), 0));
        assert!(s.put(Whole(Section::Drives), 0));
        assert_eq!(shown(&s), "| E:\\ C:\\ music me docs home :bin b c a");
        assert!(s.arranged());
        // Further down the places have a title.
        let titles: Vec<_> = s.layout(200.0).titles.iter().map(|t| t.0).collect();
        assert_eq!(
            titles,
            [Section::Drives, Section::Places, Section::Favourites]
        );
        // One that comes later is last, and one that went away does no harm.
        s.set_drives(vec![drive("C:\\"), drive("D:\\")]);
        assert!(shown(&s).starts_with("| C:\\ D:\\ music"));
        s.set_drives(vec![drive("C:\\"), drive("E:\\")]);
        s.put_back(before);
        assert_eq!(shown(&s), "home me docs music :bin a b c | C:\\ E:\\");
        assert!(!s.put(Entry(Spot::Drive(7)), 0));
    }

    #[test]
    fn steps_end_at_the_ends() {
        let mut s = full();
        let c = Part::Entry(Spot::Drive(0));
        assert_eq!((s.step(c, true), s.step(c, false)), (None, Some(2)));
        assert!(s.put(c, 2));
        assert_eq!((s.step(c, true), s.step(c, false)), (Some(0), None));
        // Without favourites there is no section for them, but it keeps its place.
        s.favourites.clear();
        let drives = Part::Section(Section::Drives);
        let up = s.step(drives, true).unwrap();
        assert!(s.put(drives, up));
        assert_eq!(
            s.sections(),
            [Section::Drives, Section::Places, Section::Favourites]
        );
        assert_eq!(s.step(drives, true), None);
    }

    #[test]
    fn gaps_are_where_things_can_go() {
        let s = full();
        let part = Part::Entry(Spot::Place(0));
        let gaps = s.gaps(part, 200.0);
        assert_eq!(gaps, [7.0, 37.0, 67.0, 97.0, 127.0, 157.0]);
        assert_eq!(s.gap_at(part, 60.0, 200.0), 2);
        assert_eq!(
            (s.gap_at(part, -9.0, 200.0), s.gap_at(part, 900.0, 200.0)),
            (0, 5)
        );
        let gaps = s.gaps(Part::Section(Section::Places), 200.0);
        assert_eq!(gaps, [7.0, 157.0, 283.0, 431.0]);
        let title = s.part_at(20.0, 170.0, 200.0);
        assert_eq!(title, Some(Part::Section(Section::Favourites)));
        assert_eq!(s.marks(200.0).len(), 5 + 1 + 3 + 1 + 2);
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
        let last = *s.spots(200.0).last().unwrap();
        assert!(last.1.y + last.1.h <= 300.0);
        for (spot, r) in s.spots(200.0) {
            assert_eq!(s.hit(r.x + 1.0, r.y + 1.0, 200.0), Some(spot));
        }
        s.scroll_by(-1e6, 300.0);
        assert_eq!(s.scroll, 0.0);
        s.scroll_by(50.0, 5000.0);
        assert_eq!(s.scroll, 0.0);
    }
}
