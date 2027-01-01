//! Dragging files within the window, into it and out of it: when it begins, what is under the files, what
//! letting go would do, and the panels with subfolders. Windows is asked in `dropping.rs`, and the rules are
//! in `held.rs`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer};

use super::choose::SLIP;
use super::dropping::Load;
use super::files::{Deleted, Item, Task};
use super::render::{Hit, On, shown_name};
use super::shell::Com;
use super::{App, DRAG, News, TIMER_HELD, folder, icons};
use file_explorer::frame;
use file_explorer::grid::Rect;
use file_explorer::guard;
use file_explorer::held::{self, Does, HOLD, HOLD_TAB, Hold, Keys, Offer, Rows, SURPRISE};
use file_explorer::listing::{self, Kind, Listing, Location, Order, os_string, wide};
use file_explorer::path;
use file_explorer::sidebar::Spot as Side;
use file_explorer::tabs::Part;
use file_explorer::words::{self, Text};

/// While files are held over the window, it looks after itself this often, in milliseconds.
const LOOKS: u32 = 15;
/// Held this near to the edge of a page, files make it move, by so much each time.
const EDGE: f32 = 32.0;
const PULL: f32 = 14.0;
/// The picture at the mouse.
const PICTURE: f32 = 48.0;

/// What a click on an item does when it does not become a drag.
#[derive(Clone, Copy, PartialEq)]
pub enum After {
    Nothing,
    /// It becomes the only selected one.
    Only,
    /// It is taken out of the selection.
    Without,
}

/// The mouse is down on an item.
pub struct Press {
    pane: usize,
    item: usize,
    x: f32,
    y: f32,
    pub after: After,
}

/// What is dragged out of this window.
struct Out {
    items: Vec<Item>,
    /// On the Home page things are only shown and not kept, so they can only be copied.
    may_move: bool,
    /// The same when they lie in the Recycle Bin. Then they can only be restored to a folder.
    deleted: Vec<Deleted>,
}

/// What came over the window.
pub enum Carried {
    Ours,
    Files(Vec<Vec<u16>>),
}

/// What letting go would do now, and the words for it, with `%1` in the place of the name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub does: Option<Does>,
    pub message: String,
    pub name: String,
}

/// The files were let go here.
pub struct Dropped {
    pub does: Does,
    /// The number of the operation, if the source has to wait for it.
    pub wait_for: Option<u64>,
}

/// What the mouse is over.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    /// A pane itself.
    Pane(usize),
    /// Something on screen that leads to a folder.
    On(Hit),
    /// A panel itself, and a name in one.
    Panel(usize),
    Row(usize, usize),
}

/// The folder that would get the files.
#[derive(Clone, Debug, PartialEq)]
struct Goal {
    spot: Spot,
    folder: PathBuf,
    name: String,
    place: Rect,
}

impl Goal {
    /// The Recycle Bin has no folder.
    fn is_bin(&self) -> bool {
        self.spot == Spot::On(Hit::Side(Side::Bin))
    }
}

/// A list of the subfolders of a folder.
struct Panel {
    /// What it belongs to.
    of: Spot,
    folder: PathBuf,
    names: Listing,
    rows: Rows,
}

/// Files that are held over the window.
pub struct Over {
    paths: Vec<Vec<u16>>,
    ours: bool,
    /// They come out of the Recycle Bin.
    deleted: bool,
    /// The drive that all of them are on.
    drive: Option<String>,
    offer: Offer,
    keys: Keys,
    at: (f32, f32),
    goal: Option<Goal>,
    does: Option<Does>,
    /// Which question `does` is the answer to.
    asked: Option<(PathBuf, Option<Does>)>,
    /// When something else came under the mouse without it moving.
    surprised: Option<Instant>,
    hold: Hold<Option<Spot>>,
    /// How long they have been at the edge of a page.
    edge: Hold<bool>,
    panels: Vec<Panel>,
    /// The panel that is being read.
    opening: Option<(u64, Goal)>,
    /// Whether Windows writes the words at the mouse.
    words_shown: bool,
}

/// What is drawn of all this.
pub struct HeldScene<'a> {
    pub target: Option<Rect>,
    pub panels: Vec<PanelScene<'a>>,
    pub words: Option<(String, f32, f32)>,
}

pub struct PanelScene<'a> {
    pub names: &'a Listing,
    pub rows: Rows,
    /// The name whose own panel is open.
    pub open: Option<usize>,
}

#[derive(Default)]
pub struct Dragging {
    pub press: Option<Press>,
    /// Waits for a worker, with this number.
    waiting: Option<(u64, Out)>,
    /// Will be dragged as soon as the app is not in use.
    ready: Option<(Load, Out)>,
    out: Option<Out>,
    over: Option<Over>,
}

fn shared(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect {
        x,
        y,
        w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0),
        h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0),
    }
}

fn drive_of(paths: &[Vec<u16>]) -> Option<String> {
    let of = |path: &Vec<u16>| listing::volume(Path::new(&os_string(path)));
    let first = of(paths.first()?);
    paths.iter().all(|p| of(p) == first).then_some(first)
}

/// Whether the program that made them may delete them soon.
fn temporary(path: &[u16]) -> bool {
    let local = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Temp"));
    let mut folders = [Some(std::env::temp_dir()), local].into_iter().flatten();
    folders.any(|f| guard::within(path, &wide(f.as_os_str())))
}

impl App {
    // Out of the window -----------------------------------------------------

    /// The mouse went down on the icon or name of a selected item.
    pub fn press_on(&mut self, pane: usize, item: usize, x: f32, y: f32, after: After) {
        self.dragging.press = Some(Press {
            pane,
            item,
            x,
            y,
            after,
        });
        unsafe { SetCapture(self.hwnd) };
    }

    /// Returns whether the mouse has moved so far that this is no click any more.
    pub fn press_moved(&mut self, x: f32, y: f32) -> bool {
        let far = |p: &mut Press| (p.x - x).abs().max((p.y - y).abs()) >= SLIP;
        let Some(press) = self.dragging.press.take_if(far) else {
            return false;
        };
        self.pressed = None;
        self.lift(press.pane);
        true
    }

    /// The button is up, or another window has the mouse.
    pub fn press_ends(&mut self, clicked: bool) {
        let drag = &mut self.dragging;
        let waited = drag.waiting.take().is_some() | drag.ready.take().is_some();
        let press = drag.press.take();
        if waited || press.is_some() {
            let _ = unsafe { ReleaseCapture() };
        }
        let Some(press) = press else {
            return;
        };
        if !clicked || press.after == After::Nothing {
            return;
        }
        let Some(pane) = self.tabs.now.panes.get_mut(press.pane) else {
            return;
        };
        let view = &mut pane.view;
        if press.item >= view.items.len() {
            return;
        }
        match press.after {
            After::Without => view.toggle(press.item),
            _ => view.select(Some(press.item)),
        }
        self.selection_changed(press.pane, true);
    }

    /// Begins to drag the selected items. A worker finds out how the shell calls them.
    fn lift(&mut self, p: usize) {
        if p != self.tabs.now.active {
            return;
        }
        let may_move = match self.tabs.now.panes[p].here() {
            Location::Folder(_) => true,
            Location::Home => false,
            Location::Bin => return self.lift_deleted(),
            Location::Drives => return,
        };
        let items = self.chosen();
        let inexact = |i: &&Item| !guard::exact(&wide(i.path.as_os_str()));
        if let Some(item) = items.iter().find(inexact) {
            let why = match guard::ends_inexactly(&wide(item.path.as_os_str())) {
                true => words::dragging::ENDS_INEXACTLY,
                false => words::dragging::NOT_EXACT,
            };
            return self.cannot_drag(why, &item.path);
        }
        let Some(first) = items.first().cloned() else {
            return;
        };
        self.hide_tip();
        self.tickets += 1;
        let ticket = self.tickets;
        let (post, paths) = (self.post.clone(), items.iter().map(|i| i.path.clone()));
        let paths: Vec<PathBuf> = paths.collect();
        let pixels = (PICTURE * self.dpi() / 96.0).round() as u32;
        self.dragging.waiting = Some((
            ticket,
            Out {
                items,
                may_move,
                deleted: Vec::new(),
            },
        ));
        std::thread::spawn(move || {
            let _com = Com::start();
            let name = first.path.file_name().map(wide).unwrap_or_default();
            let picture = icons::plain(first.folder, &name, pixels);
            post.send(News::Lifted(ticket, Load::new(&paths, picture)));
        });
    }

    /// The same with what lies in the Recycle Bin.
    fn lift_deleted(&mut self) {
        let deleted = self.chosen_deleted();
        let Some(first) = deleted.first() else {
            return;
        };
        self.hide_tip();
        self.tickets += 1;
        let ticket = self.tickets;
        let (post, folder) = (self.post.clone(), first.item.folder);
        let name: Vec<u16> = first.name.encode_utf16().collect();
        let pixels = (PICTURE * self.dpi() / 96.0).round() as u32;
        let out = Out {
            items: deleted.iter().map(|d| d.item.clone()).collect(),
            may_move: true,
            deleted,
        };
        self.dragging.waiting = Some((ticket, out));
        std::thread::spawn(move || {
            let _com = Com::start();
            let load = Load::only_here(icons::plain(folder, &name, pixels));
            post.send(News::Lifted(ticket, Ok(load)));
        });
    }

    fn cannot_drag(&mut self, why: Text, path: &Path) {
        let name = path.file_name().unwrap_or(path.as_os_str());
        self.notify(why.with(name.to_string_lossy()));
    }

    /// The worker is done. If the button was let go meanwhile, nobody waits for it.
    pub fn lifted(&mut self, ticket: u64, load: Result<Load, PathBuf>) {
        let Some((_, out)) = self.dragging.waiting.take_if(|w| w.0 == ticket) else {
            return;
        };
        match load {
            Ok(load) => {
                self.dragging.ready = Some((load, out));
                // Dragging has a loop of its own, which must not begin in the middle of this.
                let _ = unsafe { PostMessageW(Some(self.hwnd), DRAG, WPARAM(0), LPARAM(0)) };
            }
            Err(path) => self.cannot_drag(words::dragging::NOT_FOUND, &path),
        }
    }

    pub fn takes_off(&mut self) -> Option<(Load, bool)> {
        let (load, out) = self.dragging.ready.take()?;
        let button = windows::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON;
        if !super::held(button) {
            return None;
        }
        // Windows does not let pages glide on meanwhile.
        self.tabs.now.panes.iter_mut().for_each(|p| p.view.finish());
        self.preview.scroll.finish();
        self.set_hover(None);
        let may_move = out.may_move;
        self.behind = false;
        self.dragging.out = Some(out);
        Some((load, may_move))
    }

    pub fn has_landed(&mut self) {
        self.dragging.out = None;
        self.held_leaves();
        // Another program may have moved them.
        self.refresh_where(super::pane::Pane::unwatched);
    }

    pub fn drags_out(&self) -> bool {
        self.dragging.out.is_some()
    }

    pub fn window(&self) -> HWND {
        self.hwnd
    }

    pub fn is_held(&self) -> bool {
        self.dragging.over.is_some()
    }

    // Over the window -------------------------------------------------------

    fn in_view(&self, mut p: POINT) -> (f32, f32) {
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        self.to_view(p)
    }

    pub fn held_enters(&mut self, carried: Carried, offer: Offer, keys: Keys, at: POINT) -> Answer {
        let (paths, ours) = match (carried, &self.dragging.out) {
            (Carried::Files(paths), _) => (paths, false),
            (Carried::Ours, Some(out)) => {
                let paths = out.items.iter().map(|i| wide(i.path.as_os_str()));
                (paths.collect(), true)
            }
            (Carried::Ours, None) => (Vec::new(), true),
        };
        self.hide_tip();
        self.set_hover(None);
        let now = Instant::now();
        self.dragging.over = Some(Over {
            drive: drive_of(&paths),
            paths,
            ours,
            deleted: ours
                && self
                    .dragging
                    .out
                    .as_ref()
                    .is_some_and(|o| !o.deleted.is_empty()),
            offer,
            keys,
            at: self.in_view(at),
            goal: None,
            does: None,
            asked: None,
            surprised: None,
            hold: Hold::new(now),
            edge: Hold::new(now),
            panels: Vec::new(),
            opening: None,
            words_shown: true,
        });
        unsafe { SetTimer(Some(self.hwnd), TIMER_HELD, LOOKS, None) };
        self.look_below(false)
    }

    /// Without the words of Windows at the mouse, the window writes them itself.
    pub fn words_are_shown(&mut self, shown: bool) {
        if let Some(over) = &mut self.dragging.over {
            over.words_shown = shown;
            self.redraw();
        }
    }

    pub fn held_moves(&mut self, offer: Offer, keys: Keys, at: POINT) -> Answer {
        let at = self.in_view(at);
        let Some(over) = &mut self.dragging.over else {
            return Answer::default();
        };
        (over.offer, over.keys) = (offer, keys);
        let still = over.at == at;
        over.at = at;
        if !still && !over.words_shown {
            self.redraw();
        }
        self.look_below(still)
    }

    pub fn held_leaves(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_HELD) };
        if self.dragging.over.take().is_some() {
            self.redraw();
        }
    }

    /// Finds out what the files are over now, and what letting go would do there. `still` tells that the
    /// mouse has not moved since the last time.
    fn look_below(&mut self, still: bool) -> Answer {
        let Some(at) = self.dragging.over.as_ref().map(|o| o.at) else {
            return Answer::default();
        };
        // While the window asks something, nothing can be dropped on it.
        let free = !self.asking.is_open() && !self.questions.is_open();
        let goal = self.goal_at(at.0, at.1).filter(|_| free);
        let Some(over) = &mut self.dragging.over else {
            return Answer::default();
        };
        let folder = |g: &Option<Goal>| g.as_ref().map(|g| g.folder.clone());
        if !still {
            over.surprised = None;
        } else if folder(&goal) != folder(&over.goal) {
            over.surprised = Some(Instant::now());
        }
        let mut changed = goal != over.goal;
        over.goal = goal;
        let does = match &over.goal {
            None => None,
            Some(goal) if goal.is_bin() => {
                over.asked = None;
                held::bins(over.keys, over.offer, &over.paths).then_some(Does::Bin)
            }
            Some(goal) => {
                let same_drive = over.drive.as_ref() == Some(&listing::volume(&goal.folder));
                let wanted = held::does(over.keys, over.offer, same_drive);
                let question = (goal.folder.clone(), wanted);
                if over.asked.as_ref() == Some(&question) {
                    over.does
                } else {
                    let to = wide(goal.folder.as_os_str());
                    over.asked = Some(question);
                    wanted.filter(|&does| held::fits(&over.paths, &to, does))
                }
            }
        };
        if over.goal.is_none() {
            over.asked = None;
        }
        changed |= does != over.does;
        over.does = does;
        let answer = over.answer();
        if changed {
            self.redraw();
        }
        answer
    }

    /// The folder that a place on screen stands for.
    fn goal_at(&self, x: f32, y: f32) -> Option<Goal> {
        let over = self.dragging.over.as_ref()?;
        for (n, panel) in over.panels.iter().enumerate().rev() {
            if !panel.rows.place.contains(x, y) {
                continue;
            }
            return Some(match panel.rows.hit(x, y) {
                Some(i) => {
                    let name = os_string(panel.names.name(i));
                    Goal {
                        spot: Spot::Row(n, i),
                        name: name.to_string_lossy().into_owned(),
                        folder: panel.folder.join(name),
                        place: shared(panel.rows.row(i), panel.rows.space()),
                    }
                }
                None => Goal {
                    spot: Spot::Panel(n),
                    name: path::label(&Location::Folder(panel.folder.clone())),
                    folder: panel.folder.clone(),
                    place: panel.rows.place,
                },
            });
        }
        let hit = self.hit(x, y)?;
        let (name, place, spot) = match hit {
            Hit::Title(Part::Tab(i) | Part::Cross(i)) => {
                let pane = self.tabs.get(i)?.pane();
                let Location::Folder(folder) = pane.here() else {
                    return None;
                };
                let strip = self.strip();
                return (!pane.shows_results()).then(|| Goal {
                    spot: Spot::On(Hit::Title(Part::Tab(i))),
                    folder: folder.clone(),
                    name: path::label(pane.here()),
                    place: shared(strip.tab(i), strip.room()),
                });
            }
            Hit::Part(i) => {
                let place = self.part_places.iter().find(|p| p.0 == i)?.1;
                (self.parts.get(i)?.0.clone(), place, hit)
            }
            Hit::Side(spot) => {
                let name = match spot {
                    Side::Place(i) => self.sidebar.places.get(i)?.name.clone(),
                    Side::Drive(i) => self.sidebar.drives.get(i)?.title(),
                    Side::Bin => words::common::BIN.now().into(),
                    Side::Favourite(i) => {
                        let path = &self.sidebar.favourites.get(i)?.path;
                        String::from_utf16_lossy(listing::last_part(path))
                    }
                    _ => return None,
                };
                let side = self.frame().sidebar();
                let spots = self.sidebar.spots(side.w);
                let mut place = spots.into_iter().find(|s| s.0 == spot)?.1;
                place.y += side.y;
                (name, shared(place, side), hit)
            }
            Hit::Pane(p, On::Item(i) | On::Star(i) | On::Tick(i) | On::Folder(i)) => {
                let pane = &self.tabs.now.panes[p];
                // Files stand for the folder they are in.
                let Some((kind, _)) = pane.item(i).filter(|(kind, _)| !kind.is_file()) else {
                    return self.pane_goal(p);
                };
                if kind == Kind::Computer {
                    return None;
                }
                let items = self.area(p).items;
                let mut place = self.marked_at(p, i);
                (place.x, place.y) = (place.x + items.x, place.y + items.y);
                let name = shown_name(&pane.view, &self.sidebar, i).0;
                let name = String::from_utf16_lossy(&name);
                (name, shared(place, items), Hit::Pane(p, On::Item(i)))
            }
            Hit::Pane(
                p,
                On::Empty
                | On::Heading(_)
                | On::Title
                | On::StateButton
                | On::Column(_)
                | On::Line(_),
            ) => {
                return self.pane_goal(p);
            }
            _ => return None,
        };
        let folder = match self.place_of(spot) {
            Some(Location::Folder(folder)) => folder,
            // It is no folder.
            _ if spot == Hit::Side(Side::Bin) => PathBuf::new(),
            _ => return None,
        };
        Some(Goal {
            spot: Spot::On(spot),
            folder,
            name,
            place,
        })
    }

    /// The folder that a pane shows. Results of a search are in many.
    fn pane_goal(&self, p: usize) -> Option<Goal> {
        let pane = &self.tabs.now.panes[p];
        let Location::Folder(folder) = pane.here() else {
            return None;
        };
        (!pane.loading && !pane.shows_results()).then(|| Goal {
            spot: Spot::Pane(p),
            folder: folder.clone(),
            name: path::label(pane.here()),
            place: self.area(p).items,
        })
    }

    /// The files are let go. Returns nothing if nothing is done with them.
    pub fn held_drops(
        &mut self,
        paths: Option<Vec<Vec<u16>>>,
        offer: Offer,
        keys: Keys,
        at: POINT,
    ) -> Option<Dropped> {
        if let (Some(paths), Some(over)) = (paths, &mut self.dragging.over)
            && over.paths != paths
        {
            // What counts is what is handed over in the end.
            over.drive = drive_of(&paths);
            (over.paths, over.asked) = (paths, None);
        }
        self.held_moves(offer, keys, at);
        let over = self.dragging.over.take()?;
        self.held_leaves();
        self.redraw();
        let (goal, does) = (over.goal?, over.does?);
        if over.surprised.is_some_and(|s| s.elapsed() < SURPRISE) {
            self.notify(words::dragging::SURPRISED.now());
            return None;
        }
        let wait = !over.ours && over.paths.iter().any(|p| temporary(p));
        let task = if over.ours {
            let out = self.dragging.out.as_ref()?;
            let (items, deleted) = (out.items.clone(), out.deleted.clone());
            match does {
                Does::Move if !deleted.is_empty() => Task::Restore(deleted, Some(goal.folder)),
                _ if !deleted.is_empty() => return None,
                Does::Copy => Task::Copy(items, goal.folder),
                Does::Move => Task::Move(items, goal.folder),
                Does::Bin => Task::Recycle(items),
            }
        } else {
            let paths = over.paths.iter().map(|p| os_string(p).into()).collect();
            match does {
                Does::Bin => Task::Discard(paths),
                _ => Task::Given(paths, goal.folder, does == Does::Move),
            }
        };
        self.works.pressed += 1;
        // What is new there will be selected.
        if let Spot::Pane(p) = goal.spot {
            self.activate(p);
        }
        let id = self.start(task);
        Some(Dropped {
            does,
            wait_for: wait.then_some(id),
        })
    }

    // While they are held ---------------------------------------------------

    /// Moves pages, opens folders and shows tabs. Returns the words if they may have changed.
    pub fn held_timed(&mut self) -> Option<Answer> {
        let now = Instant::now();
        let moved = self.pull_page(now);
        let over = self.dragging.over.as_mut()?;
        let spot = over.goal.as_ref().map(|g| g.spot);
        let long = match spot {
            Some(Spot::On(Hit::Title(_))) => HOLD_TAB,
            _ => HOLD,
        };
        let due = over.hold.at(spot, now, long);
        if due {
            self.held_long(spot);
        }
        (moved || due).then(|| self.look_below(true))
    }

    /// Files at the upper or lower edge of a page make it move. Returns whether it did.
    fn pull_page(&mut self, now: Instant) -> bool {
        let Some(over) = &self.dragging.over else {
            return false;
        };
        let (x, y) = over.at;
        let mut panels = over.panels.iter();
        let panel = panels.rposition(|p| p.rows.place.contains(x, y));
        let side = self.frame().sidebar();
        let panes = 0..self.tabs.now.panes.len();
        let pane = panes.map(|p| (p, self.area(p).items));
        let pane = pane.into_iter().find(|(_, items)| items.contains(x, y));
        let space = match (panel, pane) {
            (Some(n), _) => over.panels[n].rows.space(),
            (None, Some((_, items))) => items,
            (None, None) => side,
        };
        let by = held::pull(space, x, y, EDGE, PULL);
        let Some(over) = &mut self.dragging.over else {
            return false;
        };
        over.edge.at(by != 0.0, now, HOLD);
        if by == 0.0 || !over.edge.is_long() {
            return false;
        }
        let moved = match (panel, pane) {
            (Some(n), _) => {
                let moved = over.panels[n].rows.scroll_by(by);
                if moved {
                    over.close_after(n);
                }
                moved
            }
            (None, Some((p, _))) => {
                let view = &mut self.tabs.now.panes[p].view;
                let before = view.scroll;
                view.jump_by(by as f64);
                before != view.scroll
            }
            (None, None) => {
                let before = self.sidebar.scroll;
                self.scroll_sidebar(by);
                before != self.sidebar.scroll
            }
        };
        if moved {
            // A panel stays where it is, so it cannot stay when its folder goes.
            if let Some(over) = self.dragging.over.as_mut().filter(|_| panel.is_none()) {
                over.panels.clear();
                over.opening = None;
            }
            self.redraw();
        }
        moved
    }

    /// The files have been held over the same thing for a while.
    fn held_long(&mut self, spot: Option<Spot>) {
        let Some(over) = &mut self.dragging.over else {
            return;
        };
        let kept = match spot {
            Some(Spot::Panel(_)) => return,
            Some(Spot::Row(n, _)) => n + 1,
            _ => 0,
        };
        // Its own panel is open already.
        let open = over.panels.get(kept).is_some_and(|p| Some(p.of) == spot);
        over.panels.truncate(kept + open as usize);
        over.opening = None;
        self.redraw();
        if let Some(Spot::On(Hit::Title(Part::Tab(i)))) = spot {
            return self.show_tab(i);
        }
        let Some(over) = self.dragging.over.as_mut().filter(|_| !open) else {
            return;
        };
        let goal = over
            .goal
            .clone()
            .filter(|g| !matches!(g.spot, Spot::Pane(_)) && !g.is_bin());
        let Some(goal) = goal.filter(|_| !over.paths.is_empty()) else {
            return;
        };
        let to = wide(goal.folder.as_os_str());
        if over.paths.iter().any(|p| guard::within(&to, p)) {
            return;
        }
        self.tickets += 1;
        let (ticket, folder) = (self.tickets, goal.folder.clone());
        over.opening = Some((ticket, goal));
        let (post, hidden) = (self.post.clone(), self.show_hidden);
        std::thread::spawn(move || {
            let Ok(Some(all)) = listing::read_folder(&folder, hidden, || false) else {
                return;
            };
            let only_folders = all.filter(|i| all.kind(i) == Kind::Folder, || false);
            let mut names = only_folders.unwrap_or_default();
            folder::sort(&mut names, Order::default(), &Default::default());
            post.send(News::Below(ticket, names));
        });
    }

    /// The subfolders of the folder that the files are held over.
    pub fn below(&mut self, ticket: u64, names: Listing) {
        let frame = self.frame();
        let (Some(over), Some(r)) = (&mut self.dragging.over, &self.renderer) else {
            return;
        };
        let Some((_, goal)) = over.opening.take_if(|o| o.0 == ticket) else {
            return;
        };
        // The files have moved on.
        if over.goal.as_ref().map(|g| g.spot) != Some(goal.spot) {
            return;
        }
        let wide = names.longest(60).into_iter();
        let wide = wide
            .map(|i| r.name_width(names.name(i)))
            .fold(0.0, f32::max);
        let width = wide + frame::PANEL_NAME + frame::PANEL_END;
        let below = matches!(goal.spot, Spot::On(Hit::Part(_)));
        let window = (frame.width, frame.height);
        let Some(place) = held::panel(goal.place, names.len(), width, below, window) else {
            return;
        };
        over.panels.push(Panel {
            of: goal.spot,
            folder: goal.folder,
            rows: Rows {
                place,
                count: names.len(),
                scroll: 0.0,
            },
            names,
        });
        self.redraw();
    }
}

impl Dragging {
    /// Files are held over the window.
    pub fn is_over(&self) -> bool {
        self.over.is_some()
    }

    /// What is drawn while files are held over the window.
    pub fn scene(&self) -> Option<HeldScene<'_>> {
        let over = self.over.as_ref()?;
        let panels = over.panels.iter().enumerate().map(|(n, panel)| PanelScene {
            names: &panel.names,
            rows: panel.rows,
            open: over.panels.get(n + 1).and_then(|next| match next.of {
                Spot::Row(m, i) if m == n => Some(i),
                _ => None,
            }),
        });
        let goal = over.goal.as_ref().filter(|_| over.does.is_some());
        let words = goal.filter(|_| !over.words_shown).map(|_| {
            let answer = over.answer();
            let text = answer.message.replacen("%1", &answer.name, 1);
            (text, over.at.0, over.at.1)
        });
        Some(HeldScene {
            target: goal.map(|g| g.place),
            panels: panels.collect(),
            words,
        })
    }
}

impl Over {
    fn close_after(&mut self, n: usize) {
        self.panels.truncate(n + 1);
        self.opening = None;
    }

    fn answer(&self) -> Answer {
        let (Some(goal), Some(does)) = (&self.goal, self.does) else {
            return Answer::default();
        };
        let message = match (does, self.paths.len()) {
            (_, 1) if self.deleted => words::bin::RESTORE_ONE.now().into(),
            (_, n) if self.deleted => words::bin::RESTORE_MANY.with(n),
            (Does::Move, 1) => words::dragging::MOVE_ONE.now().into(),
            (Does::Copy, 1) => words::dragging::COPY_ONE.now().into(),
            (Does::Move, n) => words::dragging::MOVE_MANY.with(n),
            (Does::Copy, n) => words::dragging::COPY_MANY.with(n),
            (Does::Bin, 1) => words::dragging::BIN_ONE.now().into(),
            (Does::Bin, n) => words::dragging::BIN_MANY.with(n),
        };
        Answer {
            does: Some(does),
            message,
            name: goal.name.clone(),
        }
    }
}
