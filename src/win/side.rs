//! The sidebar can be made wider, and what is in it can be put in another order: with the mouse, in its menu and with keys.

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

use super::App;
use super::files::Item;
use super::render::{Hit, SideMoves};
use super::works::{Joins, Kept};
use file_explorer::bar::{Act, Row};
use file_explorer::frame::SIDE_LEAST;
use file_explorer::listing::{self, Location};
use file_explorer::moves::ease;
use file_explorer::sidebar::{Mark, Part, Section, Sidebar, Spot};
use file_explorer::words::controls as words;
use file_explorer::words::{bin, common, keys};

/// Less than this is a click.
const STARTS_AFTER: f32 = 4.0;
/// How far an arrow key moves the edge.
const STEP: f32 = 16.0;
const SLIDES: Duration = Duration::from_millis(280);

/// The mouse button went down on something.
enum Drag {
    /// The edge: where the mouse was, how wide the sidebar was, and whether it has moved.
    Edge { from: f32, width: f32, moved: bool },
    /// What would go into which gap, once the mouse has moved.
    Part {
        part: Part,
        from: (f32, f32),
        gap: Option<usize>,
    },
}

#[derive(Default)]
pub struct Side {
    /// The width that was chosen.
    pub width: Option<f32>,
    drag: Option<Drag>,
    /// Where everything was before the order changed, and when that was.
    slides: Option<(Instant, Vec<(Mark, f32)>)>,
    /// What was in it, and in which order, when the button went down or its menu opened. A drive may come or go meanwhile.
    was: Vec<Mark>,
    /// The right button went down in it.
    pub pressed: bool,
}

impl Side {
    pub fn new(width: Option<f32>) -> Side {
        Side {
            width,
            ..Side::default()
        }
    }
}

impl App {
    pub fn side_dragging(&self) -> bool {
        self.side.drag.is_some()
    }

    pub fn side_dragging_edge(&self) -> bool {
        matches!(self.side.drag, Some(Drag::Edge { .. }))
    }

    fn side_marks(&self) -> Vec<Mark> {
        let all = self.sidebar.marks(self.frame().sidebar().w);
        all.into_iter().map(|m| m.0).collect()
    }

    /// Whether the sidebar has the same in it as when the button went down or its menu opened.
    pub fn side_same(&self) -> bool {
        self.side.was == self.side_marks()
    }

    /// The part under the mouse, in the window.
    fn side_part(&self, x: f32, y: f32) -> Option<Part> {
        let side = self.frame().sidebar();
        if !side.contains(x, y) {
            return None;
        }
        self.sidebar.part_at(x, y - side.y, side.w)
    }

    /// The button went down. A click does what it always did.
    pub fn side_down(&mut self, hit: Hit, x: f32, y: f32) {
        self.side.was = self.side_marks();
        self.side.drag = match hit {
            Hit::SideEdge => Some(Drag::Edge {
                from: x,
                width: self.frame().sidebar().w,
                moved: false,
            }),
            _ => self.side_part(x, y).map(|part| Drag::Part {
                part,
                from: (x, y),
                gap: None,
            }),
        };
        if self.side.drag.is_some() {
            unsafe { SetCapture(self.hwnd) };
        }
    }

    /// Returns whether the mouse is about this.
    pub fn side_moved(&mut self, x: f32, y: f32) -> bool {
        let side = self.frame().sidebar();
        match &mut self.side.drag {
            None => return false,
            Some(Drag::Edge { from, width, moved }) => {
                *moved |= (x - *from).abs() >= STARTS_AFTER;
                if *moved {
                    let wanted = *width + x - *from;
                    self.side_wide(wanted);
                }
            }
            Some(Drag::Part { part, from, gap }) => {
                let far = (x - from.0).hypot(y - from.1) >= STARTS_AFTER;
                if gap.is_some() || far {
                    let new = Some(self.sidebar.gap_at(*part, y - side.y, side.w));
                    if *gap != new {
                        *gap = new;
                        self.hover = None;
                        self.redraw();
                    }
                }
            }
        }
        true
    }

    /// The button went up. Returns whether that was no click.
    pub fn side_up(&mut self) -> bool {
        let Some(drag) = self.side.drag.take() else {
            return false;
        };
        let _ = unsafe { ReleaseCapture() };
        self.redraw();
        match drag {
            Drag::Edge { .. } => true,
            Drag::Part { gap: None, .. } => false,
            Drag::Part {
                part,
                gap: Some(gap),
                ..
            } => {
                if self.side_same() {
                    self.side_put(part, gap);
                } else {
                    self.has_changed();
                }
                true
            }
        }
    }

    /// Leaves everything as it was. Returns whether something was being dragged.
    pub fn side_cancel(&mut self) -> bool {
        let Some(drag) = self.side.drag.take() else {
            return false;
        };
        if let Drag::Edge {
            width, moved: true, ..
        } = drag
        {
            self.side_wide(width);
        }
        let _ = unsafe { ReleaseCapture() };
        self.pressed = None;
        self.redraw();
        true
    }

    /// Windows took the mouse away.
    pub fn side_lost(&mut self) {
        if self.side.drag.take().is_some() {
            self.redraw();
        }
    }

    fn side_wide(&mut self, wanted: f32) {
        let most = self.frame().side_most();
        self.side.width = Some(wanted.round().clamp(SIDE_LEAST, most));
        self.save_soon();
        self.redraw();
    }

    /// With the arrow keys, while the keys are at the edge.
    pub fn side_step(&mut self, wider: bool) {
        let now = self.frame().sidebar().w;
        self.side_wide(if wider { now + STEP } else { now - STEP });
    }

    pub fn side_end(&mut self, widest: bool) {
        let most = self.frame().side_most();
        self.side_wide(if widest { most } else { SIDE_LEAST });
    }

    pub fn side_usual(&mut self) {
        self.side.width = None;
        self.save_soon();
        self.redraw();
    }

    // The order -------------------------------------------------------------

    /// Changes the order, and lets everything slide to its new place.
    pub fn arrange_side(&mut self, change: impl FnOnce(&mut Sidebar)) {
        let width = self.frame().sidebar().w;
        let before = self.sidebar.marks(width);
        let focus = match self.controls.focus {
            Some(Hit::Side(spot)) => Some(self.sidebar.mark(spot)),
            _ => None,
        };
        change(&mut self.sidebar);
        self.side.slides = self.may_move().then(|| (Instant::now(), before));
        if let Some(mark) = focus {
            // Favourites have other numbers now.
            let spots = self.sidebar.spots(width);
            let same = spots.iter().find(|s| self.sidebar.mark(s.0) == mark);
            self.controls.focus = same.map(|s| Hit::Side(s.0));
        }
        self.sidebar_changed();
        self.save_soon();
        if let Some(hit) = self.controls.focus {
            self.focus_on(hit);
        }
        self.redraw();
    }

    fn side_put(&mut self, part: Part, gap: usize) {
        let before = self.sidebar.before();
        let name = self.side_name(part);
        let mut changed = false;
        self.arrange_side(|side| changed = side.put(part, gap));
        if changed {
            self.notify_kept(
                &words::SIDE_MOVED.with(name),
                Kept::Side(before),
                Joins::Nothing,
            );
        }
    }

    fn side_name(&self, part: Part) -> String {
        let side = &self.sidebar;
        let name = match part {
            Part::Section(Section::Places) => Some(words::PLACES.now().into()),
            Part::Section(Section::Favourites) => Some(words::FAVOURITES.now().into()),
            Part::Section(Section::Drives) | Part::Entry(Spot::Drives) => {
                Some(common::THIS_PC.now().into())
            }
            Part::Entry(Spot::Home) => Some(common::HOME.now().into()),
            Part::Entry(Spot::Bin) => Some(common::BIN.now().into()),
            Part::Entry(Spot::Place(i)) => side.places.get(i).map(|p| p.name.clone()),
            Part::Entry(Spot::Drive(i)) => side.drives.get(i).map(|d| d.title()),
            Part::Entry(Spot::Favourite(i)) => side
                .favourites
                .get(i)
                .map(|f| String::from_utf16_lossy(file_explorer::listing::last_part(&f.path))),
        };
        name.unwrap_or_default()
    }

    /// One step up or down.
    pub fn side_shift(&mut self, part: Part, up: bool) {
        if let Some(gap) = self.sidebar.step(part, up) {
            self.side_put(part, gap);
        }
    }

    /// The same for what the keys are at. Returns whether that is in the sidebar.
    pub fn side_shift_focus(&mut self, up: bool) -> bool {
        let Some(Hit::Side(spot)) = self.controls.focus else {
            return false;
        };
        self.side_shift(part_of(spot), up);
        true
    }

    pub fn side_reset_order(&mut self) {
        let before = self.sidebar.before();
        self.arrange_side(|side| side.order = Default::default());
        self.notify_kept(words::SIDE_RESET.now(), Kept::Side(before), Joins::Nothing);
    }

    // Its menu --------------------------------------------------------------

    /// The right button went up again.
    pub fn side_menu_at(&mut self, x: f32, y: f32) {
        if self.frame().sidebar().contains(x, y) {
            self.side_menu(self.side_part(x, y), x, y, false);
        }
    }

    /// The key for the menu was pressed. Returns whether the keys are in the sidebar.
    pub fn side_menu_key(&mut self) -> bool {
        let Some(hit @ (Hit::Side(_) | Hit::SideEdge)) = self.controls.focus else {
            return false;
        };
        let part = match hit {
            Hit::Side(spot) => Some(part_of(spot)),
            _ => None,
        };
        if let Some(r) = self.place_of_hit(hit) {
            self.side_menu(part, r.x + r.w.min(40.0), r.y + r.h.min(40.0), true);
        }
        true
    }

    fn side_menu(&mut self, part: Option<Part>, x: f32, y: f32, by_key: bool) {
        let mut rows = match part {
            Some(Part::Entry(spot)) => self.spot_rows(spot),
            Some(Part::Section(Section::Drives)) => self.spot_rows(Spot::Drives),
            _ => Vec::new(),
        };
        let mut steps =
            |part: Part, up: &'static str, down: &'static str, keys: [&'static str; 2]| {
                for (text, up, key) in [(up, true, keys[0]), (down, false, keys[1])] {
                    let can = self.sidebar.step(part, up).is_some();
                    rows.push(Row::new(Act::SideMove(part, up), text, key).only_if(can));
                }
                rows.push(Row::Line);
            };
        if let Some(part) = part {
            let keys = [keys::MOVE_UP.now(), keys::MOVE_DOWN.now()];
            let section = Part::Section(Sidebar::section(part));
            if part != section {
                let (up, down) = (words::MOVE_UP.now(), words::MOVE_DOWN.now());
                steps(part, up, down, keys);
            }
            let (up, down) = (words::SECTION_UP.now(), words::SECTION_DOWN.now());
            steps(section, up, down, [""; 2]);
        }
        let width = Row::new(Act::SideWidth, words::RESET_WIDTH.now(), "");
        rows.push(width.only_if(self.side.width.is_some()));
        let order = Row::new(Act::SideOrder, words::RESET_ORDER.now(), "");
        rows.push(order.only_if(self.sidebar.arranged()));
        self.side.was = self.side_marks();
        self.open_menu_at(x, y, rows, by_key);
    }

    /// The file, folder or drive that something in the sidebar leads to, if it is one.
    pub fn item_of(&self, spot: Spot) -> Option<Item> {
        if let Spot::Favourite(i) = spot {
            let f = self.sidebar.favourites.get(i)?;
            return Some(Item {
                path: listing::os_string(&f.path).into(),
                folder: f.folder,
            });
        }
        match self.place_of(Hit::Side(spot))? {
            Location::Folder(path) => Some(Item { path, folder: true }),
            _ => None,
        }
    }

    /// The rows for the place that something in the sidebar leads to.
    fn spot_rows(&mut self, spot: Spot) -> Vec<Row> {
        if spot == Spot::Bin {
            // Grey only when it is known to be empty.
            let some = self.sidebar.bin.is_none_or(|b| b.items > 0);
            let mut rows = self.place_only(Some(Location::Bin), None);
            rows.extend([
                Row::new(Act::OpenBin, bin::IN_EXPLORER.now(), ""),
                Row::Line,
                Row::new(Act::EmptyBin, words::EMPTY_BIN.now(), "").only_if(some),
                Row::Line,
            ]);
            return rows;
        }
        let favourite = match spot {
            Spot::Favourite(i) => self.sidebar.favourites.get(i),
            _ => None,
        };
        let item = favourite.map(|f| Item {
            path: listing::os_string(&f.path).into(),
            folder: f.folder,
        });
        let file = item.as_ref().is_some_and(|i| !i.folder);
        let place = self.place_of(Hit::Side(spot)).filter(|_| !file);
        let pinned = item.is_some();
        let mut rows = self.place_only(place, item);
        if pinned {
            rows.push(Row::new(Act::Pin, words::UNPIN.now(), ""));
        }
        rows.push(Row::Line);
        rows
    }

    // Drawing ---------------------------------------------------------------

    /// Where things still are on their way, and where the line is.
    pub fn side_moves(&mut self) -> SideMoves {
        let over = |s: &mut (Instant, _)| s.0.elapsed() >= SLIDES;
        self.side.slides.take_if(over);
        let slides = self.side.slides.as_ref().map(|(since, before)| {
            let part = since.elapsed().as_secs_f64() / SLIDES.as_secs_f64();
            (before.clone(), 1.0 - ease(part))
        });
        let line = match self.side.drag {
            Some(Drag::Part {
                part,
                gap: Some(gap),
                ..
            }) => {
                let gaps = self.sidebar.gaps(part, self.frame().sidebar().w);
                gaps.get(gap).copied()
            }
            _ => None,
        };
        SideMoves {
            slides,
            line,
            edge: self.side_dragging_edge(),
        }
    }
}

/// What the keys are at, as something that can be moved.
fn part_of(spot: Spot) -> Part {
    match spot {
        Spot::Drives => Part::Section(Section::Drives),
        spot => Part::Entry(spot),
    }
}
