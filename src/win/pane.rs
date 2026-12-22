//! One pane: a folder with its own history, selection, order and columns.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::folder::{self, Folder, Loaded};
use super::render::{LINE_BEFORE, On};
use super::{News, Post, explain};
use file_explorer::frame::{self, Area, Shown, Widths};
use file_explorer::grid::Rect;
use file_explorer::history::{History, Visit};
use file_explorer::listing::{self, Column, Kind, Listing, Location, Order};
use file_explorer::session;
use file_explorer::view::View;

pub struct Pane {
    pub view: View,
    pub history: History,
    pub order: Arc<Mutex<Order>>,
    /// The order of the items on screen, until they are sorted anew.
    shown_order: Order,
    /// Changes when the items are replaced.
    version: u64,
    /// The folder the items came from, and its number. While loading that is still the last one.
    pub shown: (u64, Location),
    sorting: bool,
    /// The number of the last request. No two panes ever use the same one, so results of older
    /// requests, or for a pane that is gone, find nobody.
    pub generation: u64,
    /// Reads the folder and follows its changes.
    pub folder: Option<Folder>,
    pub loading: bool,
    pub message: Option<String>,
    pub widths: Widths,
    /// How long reading the folder took, in milliseconds.
    pub took: f64,
    last_tick: Instant,
}

/// What new contents mean for the window.
pub enum Change {
    Nothing,
    /// The same folder, with changes in it.
    Updated,
    /// Another folder. Says whether to bring the selected item into view.
    Opened {
        reveal: bool,
    },
}

/// The usual folders and the drives are on the Home page anyway.
pub fn can_be_pinned(kind: Kind) -> bool {
    !matches!(kind, Kind::Place | Kind::Drive)
}

/// A number that was never given before.
fn number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl Pane {
    pub fn new(first: Visit) -> Self {
        Pane {
            view: View::default(),
            history: History::new(first),
            order: Default::default(),
            shown_order: Order::default(),
            version: 0,
            shown: (0, Location::Drives),
            sorting: false,
            generation: 0,
            folder: None,
            loading: false,
            message: None,
            widths: Widths::default(),
            took: 0.0,
            last_tick: Instant::now(),
        }
    }

    pub fn restore(state: &session::Pane) -> Self {
        let mut pane = Pane::new(Visit::new(state.place.clone()));
        pane.view.grid.list = state.list;
        pane.view.grid.level = state.level;
        pane.widths = state.widths;
        *pane.order.lock().unwrap() = state.order;
        pane
    }

    pub fn state(&self) -> session::Pane {
        session::Pane {
            place: self.here().clone(),
            list: self.view.grid.list,
            level: self.view.grid.level,
            order: self.order(),
            widths: self.widths,
        }
    }

    /// A new pane that looks like this one but starts elsewhere.
    pub fn like(&self, first: Visit) -> Self {
        Pane {
            history: History::new(first),
            ..Pane::restore(&self.state())
        }
    }

    /// Gets ready to show these items, which are here already, as if a worker had read them.
    pub fn at_hand(&mut self, items: Listing, update: bool) -> Loaded {
        if !update {
            self.generation = number();
            self.loading = true;
            self.sorting = false;
            self.folder = None;
        }
        Loaded {
            generation: self.generation,
            update,
            order: self.order(),
            result: Ok(items),
            took: Duration::ZERO,
        }
    }

    /// Keeps only what is needed to show it again: no items, and no eye on its folder.
    pub fn sleep(&mut self) {
        self.remember();
        self.folder = None;
        self.generation = number();
        self.loading = false;
        self.sorting = false;
        self.message = None;
        self.shown = (0, Location::Drives);
        self.view.show(Listing::default(), None, None);
    }

    pub fn here(&self) -> &Location {
        &self.history.current().location
    }

    pub fn order(&self) -> Order {
        *self.order.lock().unwrap()
    }

    /// Starts reading the current folder. The last one stays on screen meanwhile.
    pub fn load(&mut self, post: &Post, show_hidden: bool) {
        self.generation = number();
        self.loading = true;
        self.sorting = false;
        let request = folder::Request {
            generation: self.generation,
            location: self.here().clone(),
            show_hidden,
            order: self.order.clone(),
        };
        // Replacing the old one stops it.
        self.folder = Folder::open(post.clone(), request).ok();
    }

    /// Notes where we are in this folder, for coming back to it.
    pub fn remember(&mut self) {
        // While loading, the view still shows the previous folder.
        if self.loading {
            return;
        }
        let selected = self.selected_name();
        let place = self.view.place();
        let visit = self.history.current_mut();
        (visit.place, visit.selected) = (Some(place), selected);
    }

    fn selected_name(&self) -> Option<Vec<u16>> {
        self.view.selected.map(|i| self.view.items.name(i).to_vec())
    }

    /// Takes what a worker read for this pane.
    pub fn loaded(&mut self, loaded: Loaded) -> Change {
        self.took = loaded.took.as_secs_f64() * 1000.0;
        let (items, message) = match loaded.result {
            Ok(items) if items.is_empty() && *self.here() != Location::Home => {
                (items, Some("This folder is empty.".into()))
            }
            Ok(items) => (items, None),
            Err(e) => (Listing::default(), Some(explain(&e))),
        };
        if loaded.update && items == self.view.items && message == self.message {
            return Change::Nothing;
        }
        self.loading = false;
        self.message = message;
        self.shown_order = loaded.order;
        self.version = number();
        if loaded.update {
            self.view.update(items);
            return Change::Updated;
        }
        let visit = self.history.current();
        self.shown = (loaded.generation, visit.location.clone());
        self.view
            .show(items, visit.place, visit.selected.as_deref());
        Change::Opened {
            reveal: visit.place.is_none(),
        }
    }

    /// What an item is and where. Nothing while the items are still those of another folder.
    pub fn item(&self, i: usize) -> Option<(Kind, PathBuf)> {
        if self.loading || i >= self.view.items.len() {
            return None;
        }
        let name = PathBuf::from(listing::os_string(self.view.items.name(i)));
        let path = match self.here() {
            // There the names are whole paths.
            Location::Home | Location::Drives => name,
            Location::Folder(p) => p.join(name),
        };
        Some((self.view.items.kind(i), path))
    }

    // Sorting ---------------------------------------------------------------

    /// Usual folders and drives have an order of their own.
    fn sortable(&self) -> bool {
        matches!(self.here(), Location::Folder(_))
    }

    pub fn sort_by(&mut self, column: Column, post: &Post) {
        if !self.sortable() {
            return;
        }
        {
            let mut order = self.order.lock().unwrap();
            *order = order.click(column);
        }
        self.sort_if_needed(post);
    }

    /// Sorts in the background if the items are not in the order that was asked for.
    pub fn sort_if_needed(&mut self, post: &Post) {
        let order = self.order();
        if self.loading || self.sorting || !self.sortable() || order == self.shown_order {
            return;
        }
        self.sorting = true;
        let (generation, version) = (self.generation, self.version);
        let (mut items, post) = (self.view.items.clone(), post.clone());
        std::thread::spawn(move || {
            folder::sort(&mut items, order);
            post.send(News::Sorted {
                generation,
                version,
                order,
                items,
            });
        });
    }

    /// Takes sorted items. Returns false if the items changed meanwhile, so that these are
    /// about the past.
    pub fn sorted(&mut self, version: u64, order: Order, items: Listing) -> bool {
        self.sorting = false;
        if version != self.version || self.loading {
            return false;
        }
        self.version = number();
        self.shown_order = order;
        let selected = self.selected_name();
        self.view.show(items, None, selected.as_deref());
        true
    }

    // Places on screen ------------------------------------------------------

    /// The columns with their places from the left edge of the items.
    pub fn columns(&self) -> Vec<Shown> {
        frame::columns(self.view.grid.list, self.view.grid.width, &self.widths)
    }

    pub fn hit(&self, area: &Area, x: f32, y: f32) -> Option<On> {
        if area.title.contains(x, y) {
            return Some(On::Title);
        }
        if area.header.contains(x, y) {
            let x = x - area.header.x;
            let columns = self.columns();
            let near = |c: &&Shown| (x - (c.1 + c.2 - LINE_BEFORE)).abs() <= 5.0;
            if self.view.grid.list
                && let Some(line) = columns.iter().find(near)
            {
                return Some(On::Line(line.0));
            }
            if *self.here() == Location::Home {
                return None;
            }
            let title = columns.into_iter().find(|c| x >= c.1 && x < c.1 + c.2);
            return title.map(|c| On::Column(c.0));
        }
        let items = area.items;
        if items.contains(x, y) {
            let item = self
                .view
                .grid
                .hit(x - items.x, y - items.y, self.view.scroll);
            let Some(i) = item.filter(|_| !self.loading) else {
                return Some(On::Empty);
            };
            let grid = &self.view.grid;
            let tile = grid.tile(i, self.view.scroll);
            let star = grid.star(tile, frame::names_end(&self.columns()));
            let on_star =
                can_be_pinned(self.view.items.kind(i)) && star.contains(x - items.x, y - items.y);
            return Some(if on_star { On::Star(i) } else { On::Item(i) });
        }
        if let Some(answers) = area.answers() {
            let on = |n: usize| answers[n].contains(x, y);
            if on(0) || on(1) {
                return Some(On::Start(on(1)));
            }
        }
        area.scrollbar().contains(x, y).then_some(On::Scrollbar)
    }

    /// The handle of the scrollbar.
    pub fn thumb(&self, area: &Area) -> Option<Rect> {
        let g = &self.view.grid;
        let max = g.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let h = (g.height as f64 * g.height as f64 / (g.height as f64 + max)).max(32.0) as f32;
        let h = h.min(g.height);
        let bar = area.scrollbar();
        Some(Rect {
            x: bar.x + 3.0,
            y: bar.y + ((g.height - h) as f64 * self.view.scroll / max) as f32,
            w: 8.0,
            h,
        })
    }

    // Movement --------------------------------------------------------------

    pub fn start_moving(&mut self) {
        self.last_tick = Instant::now();
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        self.view.tick((now - self.last_tick).as_secs_f64());
        self.last_tick = now;
    }
}
