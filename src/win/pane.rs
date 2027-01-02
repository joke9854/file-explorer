//! One pane: a folder with its own history, selection, order and columns.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::folder::{self, Folder, Loaded, Results};
use super::gathering::{self, Store};
use super::grouping::with_folds;
use super::render::{self, On, State, glyph};
use super::{News, Post};
use file_explorer::choices::{self, Look};
use file_explorer::details::Round;
use file_explorer::field::Field;
use file_explorer::frame::{self, Area, Columns, Shown};
use file_explorer::grid::Rect;
use file_explorer::groups::{Label, Part};
use file_explorer::history::{self, History, Visit};
use file_explorer::listing::{self, Column, Kind, Listing, Location, Order};
use file_explorer::path;
use file_explorer::query::{Query, Scratch};
use file_explorer::session;
use file_explorer::sidebar::Sidebar;
use file_explorer::view::{Place, View};
use file_explorer::walk::{self, Counts, End};
use file_explorer::words::{self, Text};

/// Results of a search this large are only kept while they are one step away.
const LARGE: usize = 4 << 20;
/// Picking from this many items takes a fifth of a millisecond, so no worker is needed.
const FEW: usize = 2000;

pub struct Pane {
    pub view: View,
    pub history: History,
    pub order: Arc<Mutex<Order>>,
    /// The order of the items on screen, until they are sorted anew. `None` while they are only in
    /// the order in which a search found them.
    shown_order: Option<Order>,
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
    pub message: Option<Message>,
    /// Which columns there are and how wide. While loading they are still those of what is on screen.
    pub chosen: Columns,
    /// The columns of what is being loaded, and what is known about its files.
    coming: (Columns, Store),
    pub details: Store,
    /// The way through all files for an order that needs what is in them, with the version of the items it is about.
    pub round: Option<(u64, Round)>,
    /// Whether what is being loaded will be a list. What is on screen until then stays as it is.
    list: bool,
    /// How long reading the folder took, in milliseconds.
    pub took: f64,
    /// While its search box is open.
    pub search: Option<Search>,
    /// Results found while the others were being sorted.
    late: Vec<Listing>,
    /// The last results, for coming back to them.
    kept: Option<Kept>,
}

/// The search box of a pane: either it only shows part of the folder, or it searches the
/// subfolders too, and the results have taken the place of the folder.
pub struct Search {
    pub field: Field,
    /// Whether results are shown instead of the folder.
    pub results: bool,
    /// All items of the folder, or all results, while only some of them are shown.
    whole: Option<Listing>,
    /// Where the folder was before anything was typed.
    before: (Option<Place>, Option<Vec<u16>>),
    filter: Option<Filter>,
    /// A search of the subfolders starts as soon as nothing has been typed for a moment.
    pub due: bool,
    /// What the results were found with.
    query: Option<Query>,
    counts: Counts,
    /// `None` while it is running.
    pub end: Option<End>,
    /// Someone asked for an order while results were still coming.
    sorts: bool,
    /// Where these results were the last time.
    again: Option<(Place, Option<Vec<u16>>)>,
}

/// Picking the items that match, on a worker. Ends when dropped.
struct Filter {
    ticket: u64,
    how: How,
    stopped: Arc<AtomicBool>,
}

impl Drop for Filter {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

/// Why other items are shown. The most important is last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum How {
    /// Something in the folder changed.
    Updated,
    /// Something else was typed.
    Typed,
    /// The folder was opened.
    Opened,
}

struct Kept {
    id: u64,
    order: Option<Order>,
    items: Listing,
    counts: Counts,
    end: End,
    query: Query,
}

impl Search {
    fn new(text: &[u16], results: bool) -> Self {
        let mut field = Field::default();
        field.insert(text);
        Search {
            field,
            results,
            whole: None,
            before: (None, None),
            filter: None,
            due: false,
            query: None,
            counts: Counts::default(),
            end: None,
            sorts: false,
            again: None,
        }
    }

    pub fn running(&self) -> bool {
        self.results && (self.end.is_none() || self.due)
    }

    /// The part of the items to show: `None` means all.
    fn wanted(&self) -> Option<Query> {
        let query = Query::new(self.field.text())?;
        (!self.results || self.query.as_ref() != Some(&query)).then_some(query)
    }
}

/// What new contents mean for the window.
pub enum Change {
    Nothing,
    /// The same folder, with changes in it.
    Updated,
    /// More results behind the others.
    More,
    /// Another folder. Says whether to bring the selected item into view.
    Opened {
        reveal: bool,
    },
}

/// Why there are no files to see.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// It takes a while.
    Loading,
    Empty,
    Denied,
    Gone,
    /// A drive without anything in it.
    NotReady,
    Failed(String),
    NothingMatches,
    NothingFound,
}

impl Message {
    fn of(e: &std::io::Error) -> Message {
        const NOT_READY: i32 = 21;
        match e.kind() {
            std::io::ErrorKind::PermissionDenied => Message::Denied,
            std::io::ErrorKind::NotFound => Message::Gone,
            _ if e.raw_os_error() == Some(NOT_READY) => Message::NotReady,
            _ => Message::Failed(e.to_string()),
        }
    }
}

/// The usual folders are on the Home page anyway, and drives are in the sidebar.
pub fn can_be_pinned(kind: Kind) -> bool {
    !kind.usual() && kind != Kind::Drive
}

/// Where an item leads that is not a file.
pub fn leads_to(kind: Kind, path: PathBuf) -> Location {
    match kind {
        Kind::Computer => Location::Drives,
        _ => Location::Folder(path),
    }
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
            shown_order: Some(Order::default()),
            version: 0,
            shown: (0, Location::Drives),
            sorting: false,
            generation: 0,
            folder: None,
            loading: false,
            message: None,
            chosen: Columns::default(),
            coming: Default::default(),
            details: Default::default(),
            round: None,
            list: false,
            took: 0.0,
            search: None,
            late: Vec::new(),
            kept: None,
        }
    }

    pub fn restore(state: &session::Pane) -> Self {
        let mut pane = Pane::new(Visit::new(state.place.clone()));
        pane.set_columns(Columns {
            widths: state.widths,
            ..Columns::default()
        });
        pane.will_look(state.look, true);
        pane
    }

    pub fn saved(&self) -> session::Pane {
        session::Pane {
            place: self.here().clone(),
            look: Look {
                list: self.list,
                // Folders have no order by folder.
                order: Some(self.order())
                    .filter(|o| o.by != Column::Folder)
                    .unwrap_or_default(),
            },
            widths: self.chosen.widths,
        }
    }

    /// How the place looks that is about to be loaded, or, when it is not `new`, that is on screen.
    pub fn will_look(&mut self, look: Look, new: bool) {
        self.list = look.list;
        let mut order = self.order.lock().unwrap();
        let before = *order;
        *order = look.order;
        if self.shows_results() {
            // Not all files that a search finds are read only because the folder is in such an order. Whoever wants that can
            // still ask for it.
            *order = look.order.unread();
            let theirs = before.by == Column::Folder || !new && before.by.is_read();
            if theirs {
                // Only they can be in order by folder, and stay in it.
                order.by = before.by;
                order.descending = look.order.descending;
            }
            if !new && before.group.is_some_and(Column::is_read) && look.order.group == before.group
            {
                order.group = before.group;
            }
        }
    }

    /// The columns of what is on screen.
    pub fn set_columns(&mut self, columns: Columns) {
        self.chosen = columns;
        self.coming.0 = columns;
    }

    /// Those of what is about to be loaded.
    pub fn will_have(&mut self, columns: Columns) {
        self.coming.0 = columns;
    }

    /// What was being loaded is on screen from now on.
    fn arrives(&mut self) {
        self.view.grid.list = self.list;
        self.chosen = self.coming.0;
        self.details = self.coming.1.clone();
    }

    /// Lets what is on screen look different. Returns whether that changed anything but the order, which
    /// takes a moment.
    pub fn look_now(&mut self, look: Look, post: &Post) -> bool {
        self.will_look(look, false);
        self.sort_if_needed(post, false);
        let new = !self.loading && !self.view.grid.cards && self.view.grid.list != look.list;
        if new {
            self.view.set_list(look.list);
        }
        new
    }

    /// A new pane that looks like this one but starts elsewhere.
    pub fn like(&self, first: Visit) -> Self {
        Pane {
            history: History::new(first),
            ..Pane::restore(&self.saved())
        }
    }

    /// Gets ready to show these items, which are here already, as if a worker had read them.
    pub fn at_hand(&mut self, items: Listing, update: bool) -> Loaded {
        if !update {
            self.generation = number();
            self.loading = true;
            self.sorting = false;
            self.folder = None;
            self.coming.1 = Default::default();
        }
        Loaded {
            generation: self.generation,
            update,
            order: self.order(),
            result: Ok(items),
            took: Duration::ZERO,
            above: None,
        }
    }

    /// Keeps only what is needed to show it again: no items, and no eye on its folder.
    pub fn sleep(&mut self) {
        self.remember();
        self.folder = None;
        self.generation = number();
        self.loading = false;
        self.sorting = false;
        self.late = Vec::new();
        self.kept = None;
        if let Some(s) = &mut self.search {
            (s.whole, s.filter, s.due) = (None, None, false);
        }
        self.message = None;
        self.shown = (0, Location::Drives);
        (self.details, self.round) = Default::default();
        self.coming.1 = Default::default();
        self.view.show(Listing::default(), None, None);
    }

    pub fn here(&self) -> &Location {
        &self.history.current().location
    }

    pub fn order(&self) -> Order {
        *self.order.lock().unwrap()
    }

    /// The short name of what it shows.
    pub fn label(&self) -> String {
        let folder = path::label(self.here());
        match &self.history.current().search {
            Some(search) => {
                let text = String::from_utf16_lossy(&search.text);
                words::pane::RESULTS.fill(&[&text.trim(), &folder])
            }
            None => folder,
        }
    }

    /// What was looked for in the names on screen.
    pub fn looked_for(&self) -> Option<Query> {
        Query::new(self.search.as_ref()?.field.text())
    }

    /// Whether it shows what was found in subfolders too, instead of a folder.
    pub fn shows_results(&self) -> bool {
        self.history.current().search.is_some()
    }

    /// Whether its files are being put in another order.
    pub fn sorts(&self) -> bool {
        self.sorting
    }

    /// Whether nobody tells when its folder changes, although that is of interest.
    pub fn unwatched(&self) -> bool {
        self.folder.is_none() && !self.shows_results()
    }

    /// Starts reading the current folder, or the search in it. The last one stays on screen
    /// meanwhile. Returns results that are here already.
    pub fn load(&mut self, post: &Post, show_hidden: bool, known: bool) -> Option<Results> {
        self.generation = number();
        self.loading = true;
        self.sorting = false;
        self.late = Vec::new();
        self.round = None;
        // What was read of its files is still good when the same folder is only read again, or searched.
        self.coming.1 = match self.shown.1 == *self.here() {
            true => self.details.clone(),
            false => Store::default(),
        };
        let visit = self.history.current();
        let mut query = None;
        if let Some(wanted) = &visit.search {
            query = Query::new(&wanted.text);
            let again = visit.place.map(|p| (p, visit.selected.clone()));
            let search = self
                .search
                .get_or_insert_with(|| Search::new(&wanted.text, true));
            if search.field.text() != wanted.text {
                *search = Search::new(&wanted.text, true);
            }
            (search.end, search.again) = (None, again);
            (search.whole, search.filter, search.due) = (None, None, false);
            (search.counts, search.sorts) = (Counts::default(), false);
            search.query.clone_from(&query);
            if let Some(kept) = self.kept.take_if(|k| k.id == wanted.id) {
                self.folder = None;
                return Some(Results {
                    generation: self.generation,
                    order: kept.order,
                    items: kept.items,
                    counts: kept.counts,
                    end: Some(kept.end),
                    query: kept.query,
                    after: Duration::ZERO,
                    kept: true,
                });
            }
        }
        let request = folder::Request {
            generation: self.generation,
            before: match self.shown.1 {
                Location::Bin => self.whole().clone(),
                _ => Listing::default(),
            },
            location: self.here().clone(),
            show_hidden,
            order: self.order.clone(),
            details: self.coming.1.clone(),
            known,
            query,
        };
        // Replacing the old one stops it.
        self.folder = Folder::open(post.clone(), request).ok();
        None
    }

    /// Call after going somewhere else, before loading it. The search box closes, unless one comes
    /// back to results.
    pub fn arrived(&mut self) {
        let search = self.history.current().search.as_ref();
        self.search = search.map(|s| Search::new(&s.text, true));
    }

    /// Call before going on to somewhere new. Large results are not kept any further than that.
    pub fn leaving(&mut self) {
        if !self.shows_results() {
            self.kept.take_if(|k| k.items.bytes() > LARGE);
        }
        self.remember();
    }

    /// Notes where we are in this folder, for coming back to it.
    pub fn remember(&mut self) {
        // While loading, the view still shows the previous folder.
        if self.loading {
            return;
        }
        let selected = self.selected_path();
        let mut there = (Some(self.view.place()), selected);
        if let Some(s) = self.search.as_ref().filter(|s| !s.results) {
            // The place is about the whole folder. Coming back shows the item that was picked.
            if s.whole.is_some() {
                there = match there.1 {
                    Some(picked) => (None, Some(picked)),
                    None => s.before.clone(),
                };
            }
        }
        let visit = self.history.current_mut();
        (visit.place, visit.selected) = there;
        if let (Some(wanted), Some(s)) = (&visit.search, &self.search)
            && let (Some(end), Some(query)) = (&s.end, &s.query)
        {
            // Of a sorted list and a part of it, the part is easily made again.
            self.kept = Some(Kept {
                id: wanted.id,
                order: self.shown_order,
                items: s.whole.as_ref().unwrap_or(self.view.full()).clone(),
                counts: s.counts,
                end: end.clone(),
                query: query.clone(),
            });
        }
    }

    pub fn forget_results(&mut self) {
        self.kept = None;
    }

    fn selected_path(&self) -> Option<Vec<u16>> {
        let i = self.view.selected?;
        Some(self.view.items.path(i).into_owned())
    }

    /// Everything there is, also what the search box leaves out.
    pub fn whole(&self) -> &Listing {
        let whole = self.search.as_ref().and_then(|s| s.whole.as_ref());
        whole.unwrap_or(self.view.full())
    }

    /// Takes what a worker read for this pane.
    pub fn loaded(&mut self, loaded: Loaded, post: &Post, sidebar: &Sidebar) -> Change {
        self.took = loaded.took.as_secs_f64() * 1000.0;
        let (items, message) = match loaded.result {
            Ok(items) if items.is_empty() && *self.here() != Location::Home => {
                (items, Some(Message::Empty))
            }
            Ok(items) => (items, None),
            Err(e) => (Listing::default(), Some(Message::of(&e))),
        };
        let filtered = self.search.as_mut().filter(|s| s.wanted().is_some());
        if let Some(s) = filtered.filter(|_| !items.is_empty()) {
            if loaded.update && s.whole.as_ref() == Some(&items) {
                return Change::Nothing;
            }
            s.whole = Some(items);
            self.shown_order = Some(loaded.order);
            self.version = number();
            let how = if loaded.update {
                How::Updated
            } else {
                How::Opened
            };
            return self.filter(how, post, sidebar);
        }
        if loaded.update && items == *self.view.full() && message == self.message {
            return Change::Nothing;
        }
        if let Some(s) = &mut self.search {
            (s.whole, s.filter) = (None, None);
        }
        self.loading = false;
        self.message = message;
        self.shown_order = Some(loaded.order);
        self.version = number();
        if loaded.update {
            self.replace(|view| view.update(items));
            return Change::Updated;
        }
        // Read again, as after every operation. Then what is on screen stays where it is.
        let again = self.shows_here();
        let visit = self.history.current();
        self.shown = (loaded.generation, visit.location.clone());
        self.view.grid.below = false;
        self.arrives();
        let visit = self.history.current();
        let (place, selected) = (visit.place, visit.selected.clone());
        self.replace(|view| match again {
            true => view.update(items),
            false => view.show(items, place, selected.as_deref()),
        });
        Change::Opened {
            reveal: place.is_none(),
        }
    }

    /// Whether the files on screen are those of the folder it is at, even while that is being read again.
    pub fn shows_here(&self) -> bool {
        let folder = matches!(self.here(), Location::Folder(_));
        folder && self.shown.1 == *self.here() && !self.view.grid.below && !self.shows_results()
    }

    fn searching(&self) -> bool {
        let search = self.search.as_ref();
        search.is_some_and(|s| s.results || s.whole.is_some())
    }

    /// Lets the view show other items, with the groups folded that are so in this folder. What a search finds is not hidden.
    fn replace(&mut self, change: impl FnOnce(&mut View)) {
        let folder = choices::key(self.here()).filter(|_| !self.searching());
        with_folds(&mut self.view, folder, self.shown_order, change);
    }

    /// Folds groups or opens them.
    pub fn fold(&mut self, labels: &[Label], shut: bool, at: Option<usize>) {
        match self.searching() {
            true => self.view.fold(labels, shut, at),
            false => self.replace(|view| view.fold(labels, shut, at)),
        }
        self.version = number();
    }

    /// Opens the folded groups that these new files are in, by their names.
    pub fn open_groups_of(&mut self, names: &[Vec<u16>]) {
        let parts = self.view.grid.parts.as_ref();
        if !parts.is_some_and(|p| p.all.iter().any(|p| p.folded)) {
            return;
        }
        let full = self.view.full();
        let found: Vec<usize> = names.iter().filter_map(|n| full.find(n)).collect();
        let of = |p: &&Part| {
            found
                .iter()
                .any(|i| (p.start..p.start + p.count).contains(i))
        };
        let labels: Vec<Label> = full
            .parts()
            .iter()
            .filter(of)
            .map(|p| p.label.clone())
            .collect();
        if labels.iter().any(|l| self.view.shut.contains(l)) {
            self.fold(&labels, false, None);
        }
    }

    /// Shows what moving, renaming or deleting files has done to the list, before it is read again.
    /// Everything stays in its place. `new` is as in `Listing::remade`.
    pub fn remake(&mut self, mut new: impl FnMut(&[u16]) -> Option<Option<Vec<u16>>>) {
        if let Some(s) = &mut self.search
            && let Some(whole) = &s.whole
            && let Some(whole) = whole.remade(&mut new)
        {
            s.whole = Some(whole);
        }
        if let Some(items) = self.view.full().remade(&mut new) {
            self.replace(|view| view.update(items));
            self.version = number();
        }
    }

    /// Notes that these items are hidden now, or no longer. Folders are read again anyway, but what a search found is not.
    pub fn mark_hidden(&mut self, hidden: bool, is: impl Fn(&[u16]) -> bool) {
        if let Some(s) = &mut self.search
            && let Some(whole) = &mut s.whole
        {
            whole.mark_hidden(hidden, &is);
        }
        let mut items = self.view.full().clone();
        if items.mark_hidden(hidden, &is) {
            self.replace(|view| view.update(items));
            self.version = number();
        }
    }

    /// What an item is and where. Nothing while the items are still those of another folder.
    pub fn item(&self, i: usize) -> Option<(Kind, PathBuf)> {
        if self.loading || i >= self.view.items.len() {
            return None;
        }
        let name = PathBuf::from(listing::os_string(&self.view.items.path(i)));
        let path = match self.here() {
            // There the names are whole paths.
            Location::Home | Location::Drives | Location::Bin => name,
            Location::Folder(p) => p.join(name),
        };
        Some((self.view.items.kind(i), path))
    }

    /// The folder that a result is in, with the name of the result.
    pub fn folder_of(&self, i: usize) -> Option<Visit> {
        let Location::Folder(here) = self.here() else {
            return None;
        };
        if self.loading || i >= self.view.items.len() {
            return None;
        }
        let items = &self.view.items;
        let place = match items.folder(i) {
            [] => here.clone(),
            folder => here.join(listing::os_string(folder)),
        };
        Some(Visit {
            selected: Some(items.name(i).to_vec()),
            ..Visit::new(Location::Folder(place))
        })
    }

    // Searching -------------------------------------------------------------

    /// Opens the search box, if it is not open yet.
    pub fn open_search(&mut self) {
        if self.search.is_none() {
            let mut search = Search::new(&[], false);
            if !self.loading {
                search.before = (Some(self.view.place()), self.selected_path());
            }
            self.search = Some(search);
        }
    }

    /// Shows what matches the text in the box now. Returns whether the subfolders have to be
    /// searched again for it.
    pub fn typed(&mut self, post: &Post, sidebar: &Sidebar) -> (Change, bool) {
        let Some(s) = &mut self.search else {
            return (Change::Nothing, false);
        };
        if s.results {
            let Some(query) = Query::new(s.field.text()) else {
                // The results stay until there is something else to look for.
                s.due = false;
                return (self.stop_search(), false);
            };
            let enough = matches!(s.end, Some(End::Complete))
                && s.query.as_ref().is_some_and(|old| query.narrows(old));
            if !enough {
                if s.end.is_none() {
                    self.folder = None;
                    s.end = Some(End::Stopped);
                }
                s.due = true;
                return (Change::Nothing, true);
            }
            s.due = false;
            if let Some(visit) = &mut self.history.current_mut().search {
                visit.text = s.field.text().to_vec();
            }
        }
        (self.filter(How::Typed, post, sidebar), false)
    }

    /// Picks the items to show, on a worker if there are many.
    fn filter(&mut self, how: How, post: &Post, sidebar: &Sidebar) -> Change {
        let on_disk = matches!(self.here(), Location::Folder(_) | Location::Bin);
        let Some(s) = &mut self.search else {
            return Change::Nothing;
        };
        if s.whole.is_none() {
            // Nothing is here yet, or nothing at all, which has a message of its own.
            if self.loading || self.view.full().is_empty() {
                return Change::Nothing;
            }
            if !s.results && s.wanted().is_some() {
                let i = self.view.selected;
                let selected = i.map(|i| self.view.items.path(i).into_owned());
                s.before = (Some(self.view.place()), selected);
            }
        }
        let Some(s) = &mut self.search else {
            return Change::Nothing;
        };
        let how = s.filter.take().map_or(how, |f| f.how.max(how));
        let Some(query) = s.wanted() else {
            let Some(whole) = s.whole.take() else {
                return Change::Nothing;
            };
            if how == How::Typed && !s.results {
                return self.all_again(whole);
            }
            return self.show(whole, how);
        };
        let whole = s.whole.get_or_insert_with(|| self.view.full().clone());
        let mut scratch = Scratch::default();
        if whole.len() <= FEW {
            // On Home and This PC they are known by their titles.
            let title = |i| match on_disk {
                true => whole.name(i).into(),
                false => render::title_of(whole, sidebar, i),
            };
            let keep = |i| query.matches(&title(i), &mut scratch);
            let items = whole.filter(keep, || false).unwrap_or_default();
            return self.show(items, how);
        }
        let filter = Filter {
            ticket: number(),
            how,
            stopped: Arc::new(AtomicBool::new(false)),
        };
        let (whole, post) = (whole.clone(), post.clone());
        let (ticket, stopped) = (filter.ticket, filter.stopped.clone());
        s.filter = Some(filter);
        std::thread::spawn(move || {
            let started = Instant::now();
            let keep = |i| query.matches(whole.name(i), &mut scratch);
            if let Some(items) = whole.filter(keep, || stopped.load(Ordering::Relaxed)) {
                let took = started.elapsed();
                post.send(News::Filtered {
                    ticket,
                    items,
                    took,
                });
            }
        });
        Change::Nothing
    }

    /// Whether it is still picking items.
    pub fn filtering(&self) -> bool {
        self.search.as_ref().is_some_and(|s| s.filter.is_some())
    }

    /// Whether this pane still waits for these picked items.
    pub fn waits_for(&self, ticket: u64) -> bool {
        let filter = self.search.as_ref().and_then(|s| s.filter.as_ref());
        filter.is_some_and(|f| f.ticket == ticket)
    }

    pub fn filtered(&mut self, items: Listing) -> Change {
        let filter = self.search.as_mut().and_then(|s| s.filter.take());
        match filter {
            Some(f) => self.show(items, f.how),
            None => Change::Nothing,
        }
    }

    fn show(&mut self, items: Listing, how: How) -> Change {
        let empty = items.is_empty();
        let change = match how {
            How::Updated => {
                self.replace(|view| view.update(items));
                Change::Updated
            }
            How::Typed => {
                self.arrives();
                self.replace(|view| view.show_same(items));
                Change::Opened { reveal: true }
            }
            How::Opened => {
                let visit = self.history.current();
                let (place, selected) = (visit.place, visit.selected.clone());
                self.back_to(items, place, selected)
            }
        };
        // The hint about favourites is about all of the Home page.
        let part = self.search.as_ref().is_some_and(|s| s.whole.is_some());
        self.view.grid.hint &= !part;
        self.message = empty.then_some(Message::NothingMatches);
        change
    }

    /// Shows the whole folder as it was before something was typed. Whoever picked another item
    /// meanwhile was looking for that one, so it stays selected and comes into view.
    fn all_again(&mut self, whole: Listing) -> Change {
        let before = self.search.as_mut().map(|s| std::mem::take(&mut s.before));
        let (place, selected) = before.unwrap_or_default();
        match self.selected_path() {
            Some(picked) if selected.as_ref() != Some(&picked) => {
                self.back_to(whole, None, Some(picked))
            }
            _ => self.back_to(whole, place, selected),
        }
    }

    /// Shows items at the place where they were.
    fn back_to(
        &mut self,
        items: Listing,
        place: Option<Place>,
        selected: Option<Vec<u16>>,
    ) -> Change {
        self.loading = false;
        self.message = None;
        self.shown = (self.generation, self.here().clone());
        self.view.grid.below = self.shows_results();
        self.arrives();
        self.replace(|view| view.show(items, place, selected.as_deref()));
        Change::Opened {
            reveal: place.is_none(),
        }
    }

    /// Gets ready to search the subfolders too, for what is in the box. Returns false if there is
    /// nothing to look for or nowhere to look.
    pub fn search_below(&mut self) -> bool {
        let on_disk = matches!(self.here(), Location::Folder(_) | Location::Bin);
        let Some(s) = self.search.as_mut().filter(|_| on_disk) else {
            return false;
        };
        let text = s.field.text().to_vec();
        if Query::new(&text).is_none() {
            return false;
        }
        let search = Some(history::Search { text, id: number() });
        if s.results {
            *self.history.current_mut() = Visit {
                search,
                ..Visit::new(self.here().clone())
            };
        } else {
            s.results = true;
            let visit = self.history.current_mut();
            if !self.loading {
                (visit.place, visit.selected) = s.before.clone();
            }
            let location = visit.location.clone();
            self.history.go(Visit {
                search,
                ..Visit::new(location)
            });
        }
        self.kept = None;
        true
    }

    /// Takes results of the search that is running.
    pub fn results(&mut self, new: Results, post: &Post, sidebar: &Sidebar) -> Change {
        let Some(s) = self.search.as_mut().filter(|s| s.end.is_none()) else {
            return Change::Nothing;
        };
        s.counts = new.counts;
        s.end = new.end;
        s.query = Some(new.query);
        let first = self.loading;
        if first && s.end.is_some() && s.wanted().is_some() {
            // These are more than what was on screen the last time.
            (s.whole, s.again) = (Some(new.items), None);
            self.shown_order = new.order;
            self.version = number();
            return self.filter(How::Opened, post, sidebar);
        }
        let any = !new.items.is_empty();
        if first || (any && self.view.full().is_empty() && !self.sorting) {
            self.shown_order = new.order;
            self.version = number();
            self.back_to(new.items, None, None);
        } else if any {
            self.shown_order = None;
            if self.sorting {
                self.late.push(new.items);
            } else {
                self.view.append(&new.items);
            }
        }
        let Some(s) = &mut self.search else {
            return Change::Nothing;
        };
        match &s.end {
            Some(End::Failed(e)) => self.message = Some(Message::of(e)),
            Some(_) if self.view.full().is_empty() => self.message = Some(Message::NothingFound),
            _ => {}
        }
        if s.end.is_some()
            && (self.shown_order.is_some() || new.kept)
            && let Some((place, selected)) = s.again.take()
        {
            return self.back_to_results(place, selected);
        }
        if first {
            Change::Opened { reveal: false }
        } else {
            Change::More
        }
    }

    /// Puts all results in order once there are no more to come. Unless nobody has done anything
    /// with them yet, that is only done when it was asked for, because it moves them.
    pub fn sort_results(&mut self, untouched: bool, post: &Post) {
        let ended = self.search.as_ref().filter(|s| !s.running());
        if ended.is_some_and(|s| untouched || s.sorts || s.again.is_some()) {
            self.sort_if_needed(post, true);
        }
    }

    fn back_to_results(&mut self, place: Place, selected: Option<Vec<u16>>) -> Change {
        let (items, message) = (self.view.full().clone(), self.message.take());
        let change = self.back_to(items, Some(place), selected);
        self.message = message;
        change
    }

    /// Stops searching the subfolders. What was found stays.
    pub fn stop_search(&mut self) -> Change {
        let waiting = |s: &&mut Search| s.running() || (s.results && self.loading);
        let Some(s) = self.search.as_mut().filter(waiting) else {
            return Change::Nothing;
        };
        (s.end, s.due) = (Some(End::Stopped), false);
        self.folder = None;
        if self.loading {
            // The page still shows what was there before.
            self.back_to(Listing::default(), None, None);
            self.message = Some(Message::NothingFound);
            return Change::Opened { reveal: false };
        }
        Change::More
    }

    /// Closes the box, and brings back everything as it was. Returns whether the folder has to be
    /// loaded for that.
    pub fn close_search(&mut self) -> (Change, bool) {
        if self.shows_results() {
            let here = self.here();
            let folder = |v: &Visit| v.location == *here && v.search.is_none();
            if self.history.before().is_some_and(folder) {
                // Going forward leads to the results again.
                self.leaving();
                self.history.back();
            } else {
                *self.history.current_mut() = Visit::new(here.clone());
            }
            self.arrived();
            return (Change::Nothing, true);
        }
        let Some(mut s) = self.search.take() else {
            return (Change::Nothing, false);
        };
        match s.whole.take() {
            Some(whole) if self.loading => (self.show(whole, How::Opened), false),
            Some(whole) => {
                self.search = Some(s);
                let change = self.all_again(whole);
                self.search = None;
                (change, false)
            }
            None => (Change::More, false),
        }
    }

    /// From results back to only the folder, with the same text in the box.
    pub fn only_here(&mut self) {
        let text = self.search.as_ref().map(|s| s.field.text().to_vec());
        self.close_search();
        let visit = self.history.current();
        let mut search = Search::new(&text.unwrap_or_default(), false);
        search.before = (visit.place, visit.selected.clone());
        self.search = Some(search);
    }

    /// One quiet line about how the search goes.
    pub fn status(&self) -> String {
        match &self.search {
            Some(s) if s.due => walk::describe(&Counts::default(), None),
            Some(s) if s.results => walk::describe(&s.counts, s.end.as_ref()),
            Some(s) if self.button().is_some() && !s.field.text().is_empty() => {
                words::pane::ENTER_HINT.now().into()
            }
            _ => String::new(),
        }
    }

    /// How the search goes, with what its button does. `None` while there is nothing to say.
    pub fn note(&self) -> Option<(String, Option<Text>)> {
        let s = self.search.as_ref()?;
        let any = s.results || !s.field.text().is_empty();
        let button = self.button().filter(|_| any)?;
        Some((self.status(), Some(button)))
    }

    /// What is said in place of files, if there are none.
    pub fn state(&self) -> Option<State> {
        let name = || self.label();
        let typed = || {
            let field = self.search.as_ref().map(|s| s.field.text());
            String::from_utf16_lossy(field.unwrap_or_default())
        };
        let says = |icon: u16, title: String, text: String, button| {
            Some(State::Says {
                icon,
                title,
                text,
                button,
            })
        };
        match self.message.as_ref()? {
            Message::Loading => Some(State::Loading),
            Message::Empty if matches!(self.here(), Location::Folder(_)) => says(
                glyph::FOLDER,
                words::pane::EMPTY.now().into(),
                words::pane::EMPTY_HOW.now().into(),
                Some(words::common::NEW_FOLDER),
            ),
            Message::Empty if *self.here() == Location::Bin => says(
                glyph::DELETE,
                words::files::EMPTY_ALREADY.now().into(),
                String::new(),
                None,
            ),
            Message::Empty => says(
                glyph::PC,
                words::pane::NO_DRIVES.now().into(),
                String::new(),
                None,
            ),
            Message::Denied => {
                let why = words::pane::DENIED_WHY.with(name());
                says(
                    glyph::LOCK,
                    words::pane::DENIED.now().into(),
                    why,
                    Some(words::pane::GO_UP),
                )
            }
            Message::Gone => {
                let why = words::pane::GONE_WHY.with(name());
                says(
                    glyph::WARNING,
                    words::pane::GONE.now().into(),
                    why,
                    Some(words::pane::GO_HOME),
                )
            }
            Message::NotReady => says(
                glyph::DISC,
                words::pane::NOT_READY.now().into(),
                words::pane::NOT_READY_WHY.now().into(),
                Some(words::pane::TRY_AGAIN),
            ),
            Message::Failed(why) => {
                let why = words::pane::FAILED_WHY.with(why.clone());
                says(
                    glyph::WARNING,
                    words::pane::FAILED.now().into(),
                    why,
                    Some(words::pane::TRY_AGAIN),
                )
            }
            Message::NothingMatches => {
                let title = words::pane::NOTHING_IN.fill(&[&name(), &typed()]);
                if self.button() == Some(words::pane::SUBFOLDERS) {
                    says(
                        glyph::LENS,
                        title,
                        words::pane::WIDER.now().into(),
                        Some(words::pane::SEARCH_BELOW),
                    )
                } else {
                    says(glyph::LENS, title, words::pane::SPELLING.now().into(), None)
                }
            }
            Message::NothingFound => {
                let title = words::pane::NOTHING_IN.fill(&[&name(), &typed()]);
                says(glyph::LENS, title, words::pane::SPELLING.now().into(), None)
            }
        }
    }

    /// What the button beside the box does. Home and This PC have no subfolders to search.
    pub fn button(&self) -> Option<Text> {
        let s = self.search.as_ref()?;
        matches!(self.here(), Location::Folder(_)).then_some(if s.running() {
            words::pane::STOP
        } else if s.results {
            words::pane::ONLY_HERE
        } else {
            words::pane::SUBFOLDERS
        })
    }

    // Sorting ---------------------------------------------------------------

    /// Usual folders and drives have an order of their own.
    fn sortable(&self) -> bool {
        matches!(self.here(), Location::Folder(_) | Location::Bin)
    }

    pub fn sort_by(&mut self, column: Column, post: &Post) {
        if !self.sortable() {
            return;
        }
        {
            let mut order = self.order.lock().unwrap();
            // The first click on results that are in no order sorts them in the usual one.
            if self.shown_order.is_some() || self.sorting || order.by != column {
                *order = order.click(column);
            }
        }
        if let Some(s) = &mut self.search {
            s.sorts = true;
        }
        self.sort_if_needed(post, true);
    }

    /// Sorts in an order that was chosen in the menu.
    pub fn sort_as(&mut self, order: Order, post: &Post) {
        if !self.sortable() {
            return;
        }
        *self.order.lock().unwrap() = order;
        if let Some(s) = &mut self.search {
            s.sorts = true;
        }
        self.sort_if_needed(post, true);
    }

    /// The order that the items on screen are in.
    pub fn visible_order(&self) -> Option<Order> {
        // While files are read for the next one, they stay in this.
        let waits = self.waits_for_files();
        self.shown_order
            .map(|shown| if waits { shown } else { self.order() })
    }

    /// Whether they can only be put in order once more files were read.
    fn waits_for_files(&self) -> bool {
        let columns = self.order().read_columns();
        !columns.is_empty()
            && self.shown_order != Some(self.order())
            && !gathering::now(&self.details).is_settled(&columns)
    }

    /// How far that is, in words.
    pub fn progress(&self) -> Option<String> {
        let (_, round) = self.round.as_ref().filter(|_| self.waits_for_files())?;
        Some(round.progress())
    }

    /// Whether all its items are here, as far as they are known at all.
    pub fn is_complete(&self) -> bool {
        let search = self.search.as_ref();
        self.sortable() && !self.loading && search.is_none_or(|s| !s.running())
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// All files were read, and `new` says whether any of them since they were put in order the last time. Returns whether they
    /// are put in order now.
    pub fn sort_read(&mut self, new: bool, post: &Post) -> bool {
        if new && self.shown_order == Some(self.order()) {
            // With what is known by now, some have another place.
            self.start_sorting(post);
        } else {
            self.sort_if_needed(post, true);
        }
        self.sorting
    }

    /// Sorts in the background if the items are not in the order that was asked for. Those that are
    /// in no order are only sorted when `all` is true, because more may come behind them.
    pub fn sort_if_needed(&mut self, post: &Post, all: bool) {
        let order = self.order();
        let needed = self.shown_order.map_or(all, |shown| shown != order);
        if !needed || !self.sortable() || self.waits_for_files() {
            return;
        }
        self.start_sorting(post);
    }

    fn start_sorting(&mut self, post: &Post) {
        if self.loading || self.sorting {
            return;
        }
        let (order, details) = (self.order(), self.details.clone());
        self.sorting = true;
        let (generation, version) = (self.generation, self.version);
        let (mut items, post) = (self.whole().clone(), post.clone());
        std::thread::spawn(move || {
            let order = folder::sort(&mut items, order, &details);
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
    pub fn sorted(
        &mut self,
        version: u64,
        order: Order,
        items: Listing,
        post: &Post,
        sidebar: &Sidebar,
    ) -> Change {
        self.sorting = false;
        if version != self.version || self.loading {
            return Change::Nothing;
        }
        let before = std::mem::replace(&mut self.version, number());
        if let Some((version, _)) = self.round.as_mut().filter(|r| r.0 == before) {
            // They are the same files.
            *version = self.version;
        }
        self.shown_order = Some(order);
        if let Some(s) = self.search.as_mut().filter(|s| s.whole.is_some()) {
            s.whole = Some(items);
            return self.filter(How::Typed, post, sidebar);
        }
        self.replace(|view| view.show_same(items));
        for more in std::mem::take(&mut self.late) {
            self.view.append(&more);
            self.shown_order = None;
        }
        if self.shown_order.is_some()
            && let Some(s) = self.search.as_mut().filter(|s| s.end.is_some())
            && let Some((place, selected)) = s.again.take()
        {
            return self.back_to_results(place, selected);
        }
        Change::Opened { reveal: true }
    }

    // Places on screen ------------------------------------------------------

    /// The columns with their places from the left edge of the items; none in the grid.
    pub fn columns(&self) -> Vec<Shown> {
        let grid = &self.view.grid;
        if !grid.rows_only() {
            return Vec::new();
        }
        frame::columns(grid.width, &self.chosen)
    }

    /// What is at a place. `note` is the width of the button beside what is said about a search, and `state` where
    /// that of an empty folder is.
    pub fn hit(&self, area: &Area, x: f32, y: f32, note: f32, state: Option<Rect>) -> Option<On> {
        if area.title.contains(x, y) {
            let close = area.cross().contains(x, y);
            return Some(if close { On::Close } else { On::Title });
        }
        if area.note.contains(x, y) {
            let on = area.note_parts(note).1.contains(x, y);
            return Some(if on { On::NoteButton } else { On::Note });
        }
        if area.header.contains(x, y) {
            let x = x - area.header.x;
            let columns = self.columns();
            let near = |c: &&Shown| (x - (c.1 + c.2)).abs() <= 5.0;
            if let Some(line) = columns.iter().find(near) {
                return Some(On::Line(line.0));
            }
            let title = columns.into_iter().find(|c| x >= c.1 && x < c.1 + c.2);
            return title.map(|c| On::Column(c.0));
        }
        if self.message.is_some() && state.is_some_and(|r| r.contains(x, y)) {
            return Some(On::StateButton);
        }
        let items = area.items;
        if items.contains(x, y) {
            let grid = &self.view.grid;
            let head = grid.head_hit(x - items.x, y - items.y, self.view.scroll);
            if let Some(k) = head.filter(|_| !self.loading) {
                return Some(On::Heading(k));
            }
            let item = grid.hit(x - items.x, y - items.y, self.view.scroll);
            return Some(match item.filter(|_| !self.loading) {
                Some(i) => {
                    let tile = grid.tile(i, self.view.scroll);
                    if grid.on_tick(tile, x - items.x, y - items.y) {
                        return Some(On::Tick(i));
                    }
                    let star = grid.star(tile, frame::names_end(&self.columns()));
                    let on_star = star.contains(x - items.x, y - items.y);
                    if on_star && can_be_pinned(self.view.items.kind(i)) {
                        On::Star(i)
                    } else {
                        On::Item(i)
                    }
                }
                None => On::Empty,
            });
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
}
