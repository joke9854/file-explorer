//! What the window does around changing files: which items it is about, what is let go of before,
//! what to show afterwards, and undo. The changes themselves are made in `files.rs` only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

use super::files::{self, Desk, Done, Item, Step, Task};
use super::{App, News, TIMER_NOTICE, clipboard, shell};
use file_explorer::guard::{self, Steps};
use file_explorer::history::Visit;
use file_explorer::listing::{self, Location, os_string, wide};
use file_explorer::marks::Marks;

/// How long a message stays, in milliseconds.
const NOTICE: u32 = 8000;
/// How long the new items of an operation are looked for in their folder.
const EXPECTED: Duration = Duration::from_secs(4);
/// Enter opens at most this many files at once.
const MOST_OPENED: usize = 15;

const HOME_ITEMS: &str = "The Home page only shows where things are. Ctrl+D takes off a favourite.";
const DRIVE_ITEMS: &str = "Drives cannot be changed here.";
const NOT_HERE: &str = "This only works in a folder.";
const ONE_NAME: &str = "Only one item at a time can be renamed.";
const TOO_MANY: &str = "At most 15 files can be opened at once.";
const NOTHING_TO_UNDO: &str = "There is nothing to undo.";
const NOTHING_TO_REDO: &str = "There is nothing to do again.";
const WAIT: &str = "Something is still being done. Undo works when that is finished.";
const CLOSES_LATER: &str =
    "Files are still being changed. The window closes when that is finished.";
const SHUTDOWN: &str = "Files are still being copied, moved or deleted.";

#[derive(Clone, Copy, PartialEq)]
enum Way {
    New,
    Undo,
    Redo,
}

struct Running {
    id: u64,
    way: Way,
    /// The number of the pane it was started in.
    pane: u64,
    /// The name of what is new shall be typed next.
    name_it: bool,
}

/// New items to select as soon as they are in the list.
struct Expected {
    pane: u64,
    names: Vec<Vec<u16>>,
    name_it: bool,
    until: Instant,
}

#[derive(Default)]
pub struct Works {
    running: Vec<Running>,
    last: u64,
    undo: Steps<Step>,
    redo: Steps<Step>,
    expected: Option<Expected>,
    /// The window closes as soon as nothing is running any more.
    closing: bool,
    pub notice: Option<String>,
}

impl Works {
    /// The items of this task will not be selected when it is done.
    pub fn leave_selection(&mut self, id: u64) {
        let mut running = self.running.iter_mut();
        if let Some(r) = running.find(|r| r.id == id) {
            // No pane has this number.
            r.pane = 0;
        }
    }
}

impl App {
    pub fn notify(&mut self, text: impl Into<String>) {
        self.works.notice = Some(text.into());
        unsafe { SetTimer(Some(self.hwnd), TIMER_NOTICE, NOTICE, None) };
        self.redraw();
    }

    pub fn notice_ends(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_NOTICE) };
        self.works.notice = None;
        self.redraw();
    }

    // Closing ---------------------------------------------------------------

    /// Whether the window may close. While files are being changed, it does so afterwards.
    pub fn may_close(&mut self) -> bool {
        if self.works.running.is_empty() {
            return true;
        }
        self.works.closing = true;
        self.notify(CLOSES_LATER);
        false
    }

    /// Whether Windows may shut down now. It then shows the person what it is waiting for.
    pub fn may_shut_down(&self) -> bool {
        let idle = self.works.running.is_empty();
        if !idle {
            let _ = unsafe { ShutdownBlockReasonCreate(self.hwnd, &HSTRING::from(SHUTDOWN)) };
        }
        idle
    }

    // Starting --------------------------------------------------------------

    /// The selected items of the active pane, as they are now.
    pub fn chosen(&self) -> Vec<Item> {
        let pane = self.tabs.now.pane();
        let marks = pane.view.all_selected();
        let items = marks.iter().filter_map(|i| pane.item(i));
        items
            .map(|(kind, path)| Item {
                path,
                folder: !kind.is_file(),
            })
            .collect()
    }

    /// The folder that the active pane shows, or nothing and a message.
    fn this_folder(&mut self) -> Option<PathBuf> {
        let pane = self.tabs.now.pane();
        match pane.here() {
            Location::Folder(folder) if !pane.shows_results() && !pane.loading => {
                Some(folder.clone())
            }
            _ => {
                self.notify(NOT_HERE);
                None
            }
        }
    }

    /// Whether the items of the active pane are really there, and not only shown there.
    pub fn can_change(&mut self) -> bool {
        let why = match self.tabs.now.pane().here() {
            Location::Folder(_) => return true,
            Location::Home => HOME_ITEMS,
            Location::Drives => DRIVE_ITEMS,
        };
        self.notify(why);
        false
    }

    pub fn delete_selected(&mut self, for_good: bool) {
        if self.tabs.now.pane().view.selected.is_none() || !self.can_change() {
            return;
        }
        let items = self.chosen();
        if items.is_empty() {
            return;
        }
        self.start(if for_good {
            Task::Destroy(items)
        } else {
            Task::Recycle(items)
        });
    }

    pub fn new_folder(&mut self) {
        if let Some(folder) = self.this_folder() {
            self.start(Task::NewFolder(folder));
        }
    }

    pub fn copy_selected(&mut self, cut: bool) {
        if self.tabs.now.pane().view.selected.is_none() || (cut && !self.can_change()) {
            return;
        }
        let paths: Vec<PathBuf> = self.chosen().into_iter().map(|i| i.path).collect();
        if !paths.is_empty() {
            let taken = clipboard::put(self.hwnd, &paths, cut);
            self.cut = taken
                .filter(|_| cut)
                .map(|number| clipboard::Cut::new(number, &paths));
            self.items_look_different();
        }
    }

    /// Someone put something on the clipboard. What was cut here no longer waits.
    pub fn clipboard_changed(&mut self) {
        if self
            .cut
            .take_if(|c| c.number != clipboard::number())
            .is_some()
        {
            self.items_look_different();
        }
    }

    fn items_look_different(&mut self) {
        for p in 0..self.tabs.now.panes.len() {
            if let Some(r) = &mut self.renderer {
                r.forget_names(p);
            }
            self.measure_selection(p);
        }
        self.redraw();
    }

    pub fn paste(&mut self) {
        if let Some(folder) = self.this_folder() {
            self.start(Task::Paste(folder));
        }
    }

    pub fn undo(&mut self, again: bool) {
        if !self.works.running.is_empty() {
            return self.notify(WAIT);
        }
        let (steps, way, nothing) = match again {
            false => (&mut self.works.undo, Way::Undo, NOTHING_TO_UNDO),
            true => (&mut self.works.redo, Way::Redo, NOTHING_TO_REDO),
        };
        match steps.pop() {
            Some(step) => {
                self.start_as(Task::Back(step), way);
            }
            None => self.notify(nothing),
        }
    }

    pub fn start(&mut self, task: Task) -> u64 {
        self.start_as(task, Way::New)
    }

    fn start_as(&mut self, task: Task, way: Way) -> u64 {
        self.notice_ends();
        let works = &mut self.works;
        works.last += 1;
        let id = works.last;
        works.running.push(Running {
            id,
            way,
            pane: self.tabs.now.pane().generation,
            name_it: way == Way::New && matches!(task, Task::NewFolder(_)),
        });
        // Whatever is open would keep Windows from renaming or deleting it.
        let mut waits: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
        let sources = task.sources();
        let about = |path: &Path| {
            let path = wide(path.as_os_str());
            sources.iter().any(|s| guard::within(&path, s))
        };
        let preview = self.preview.subject.as_ref().map(|s| s.path.clone());
        if let Some(path) = preview.filter(|p| about(p)) {
            self.preview_let_go(listing::volume(&path));
        }
        for pane in &mut self.tabs.now.panes {
            if let Location::Folder(here) = pane.here()
                && about(here)
                && let Some(folder) = pane.folder.take()
            {
                waits.push(Box::new(|| folder.let_go()));
            }
        }
        if let Some(first) = sources.first()
            && let Some(loader) = &mut self.loader
        {
            let volume = listing::volume(Path::new(&os_string(first)));
            waits.push(Box::new(loader.pause(volume)));
        }
        let (post, window) = (self.post.clone(), self.hwnd.0 as usize);
        std::thread::spawn(move || {
            waits.into_iter().for_each(|wait| wait());
            let owner = HWND(window as *mut _);
            let desk = Desk {
                owner,
                ask: Box::new(move |question| ask(owner, question)),
            };
            let done = files::run(task, &desk);
            post.send(News::Done(id, done));
        });
        id
    }

    // Afterwards ------------------------------------------------------------

    pub fn done(&mut self, id: u64, done: Done) {
        let works = &mut self.works;
        let Some(at) = works.running.iter().position(|r| r.id == id) else {
            return;
        };
        let running = works.running.remove(at);
        let idle = works.running.is_empty();
        if running.way == Way::New && done.undo.is_some() {
            works.redo.clear();
        }
        if let Some((step, items)) = done.undo {
            match running.way {
                Way::Undo => works.redo.push(step, items),
                Way::New | Way::Redo => works.undo.push(step, items),
            }
        }
        if let Some(loader) = &mut self.loader {
            loader.resume();
        }
        self.preview_resume();
        let worked = !done.changes.is_empty();
        let shown = self.renaming_ends(id, done.message.as_deref(), worked);
        if let Some(message) = done.message.filter(|_| !shown) {
            self.notify(message);
        }
        self.follow(&done.changes);
        let mut names = Vec::new();
        if let Some(pane) = self.asked_by(running.pane).map(|p| &self.tabs.now.panes[p])
            && let Location::Folder(here) = pane.here()
        {
            for to in done.changes.iter().filter_map(|c| c.1.as_ref()) {
                if to.parent() == Some(here) {
                    names.extend(to.file_name().map(wide));
                }
            }
        }
        self.works.expected = (!names.is_empty()).then(|| Expected {
            pane: running.pane,
            names,
            name_it: running.name_it,
            until: Instant::now() + EXPECTED,
        });
        if !done.changes.is_empty() {
            self.refresh_where(super::pane::Pane::unwatched);
            self.drives_asked = None;
            self.ask_drives();
        }
        self.look_for_expected();
        if idle {
            let _ = unsafe { ShutdownBlockReasonDestroy(self.hwnd) };
            if self.works.closing {
                let nothing = Default::default();
                let _ =
                    unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, nothing, Default::default()) };
            }
        }
        self.redraw();
    }

    /// Selects the new items once they are in the list.
    pub fn look_for_expected(&mut self) {
        let Some(e) = &self.works.expected else {
            return;
        };
        let late = Instant::now() > e.until;
        let Some(p) = self.asked_by(e.pane) else {
            self.works.expected = None;
            return;
        };
        if self.tabs.now.panes[p].loading {
            return;
        }
        let view = &self.tabs.now.panes[p].view;
        let found: Marks = match e.names.as_slice() {
            [name] => view.items.find(name).into_iter().collect(),
            names => {
                let names: std::collections::HashSet<&[u16]> =
                    names.iter().map(Vec::as_slice).collect();
                let new = |i: &usize| names.contains(view.items.name(*i));
                (0..view.items.len()).filter(new).collect()
            }
        };
        if found.len() < e.names.len() && !late {
            return;
        }
        let name_it = e.name_it && found.len() == 1;
        self.works.expected = None;
        if found.is_empty() {
            return;
        }
        self.tabs.now.panes[p].view.select_these(found, 0);
        self.selection_changed(p, true);
        if name_it && p == self.tabs.now.active && self.edit.is_none() && self.typing.is_none() {
            self.rename_selected();
        }
    }

    /// Lets everything that knows the old paths know the new ones.
    fn follow(&mut self, changes: &[(Option<PathBuf>, Option<PathBuf>)]) {
        let wide_path = |p: &PathBuf| wide(p.as_os_str());
        let known = changes.iter().filter_map(|(from, to)| {
            let from = wide_path(from.as_ref()?);
            Some((guard::folded(&from), (from, to.as_ref().map(wide_path))))
        });
        type Names = (Vec<u16>, Option<Vec<u16>>);
        let known: HashMap<Vec<u16>, Names> = known.collect();
        if known.is_empty() {
            return;
        }
        // What a path has become, by itself or because of a folder it is in.
        let new = |path: &[u16]| -> Option<Option<Vec<u16>>> {
            let folded = guard::folded(path);
            let ends = (0..folded.len()).filter(|&i| folded[i] == b'\\' as u16);
            let mut above = ends.chain([folded.len()]).map(|end| &folded[..end]);
            let (from, to) = above.find_map(|a| known.get(a))?;
            match to {
                None => Some(None),
                Some(to) => guard::moved(path, from, to).map(Some),
            }
        };
        let place = |l: &Location| match l {
            Location::Folder(p) => {
                let now = new(&wide(p.as_os_str()))??;
                Some(Location::Folder(os_string(&now).into()))
            }
            _ => None,
        };
        for f in &mut self.sidebar.favourites {
            // Those that were deleted stay, and say that they lead nowhere.
            if let Some(Some(path)) = new(&f.path) {
                f.path = path;
            }
        }
        let mut again = Vec::new();
        for (p, pane) in self.tabs.now.panes.iter_mut().enumerate() {
            let here = pane.here().clone();
            pane.history.follow(place);
            if *pane.here() != here {
                again.push(p);
                continue;
            }
            let Location::Folder(here) = &here else {
                continue;
            };
            // Only names in this folder matter, unless these are results from many.
            let start = wide(here.join("x").as_os_str());
            let start = &start[..start.len() - 1];
            let folder = guard::folded(&wide(here.as_os_str()));
            let near = known.keys().any(|k| guard::within(k, &folder));
            if !near {
                continue;
            }
            pane.remake(|path| {
                Some(match new(&[start, path].concat())? {
                    // Out of this folder means gone from the list.
                    Some(now) => now.strip_prefix(start).map(<[u16]>::to_vec),
                    None => None,
                })
            });
        }
        self.tabs.for_others(|tab| {
            tab.panes.iter_mut().for_each(|p| p.history.follow(place));
        });
        for p in 0..self.tabs.now.panes.len() {
            if again.contains(&p) {
                self.tabs.now.panes[p].remember();
                self.load(p);
            } else {
                self.items_replaced(p);
                self.measure_selection(p);
            }
        }
        self.sidebar_changed();
    }

    // Opening ---------------------------------------------------------------

    /// Opens all selected files. Returns false if there are not several.
    pub fn open_several(&mut self) -> bool {
        let pane = self.tabs.now.pane();
        if pane.view.count_selected() < 2 {
            return false;
        }
        let generation = pane.generation;
        let files: Vec<Item> = self.chosen();
        if files.len() > MOST_OPENED {
            self.notify(TOO_MANY);
            return true;
        }
        let (folders, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|i| i.folder);
        for file in files {
            shell::open(file.path, self.post.clone(), generation);
        }
        // Folders go to tabs beside this one.
        for folder in folders.into_iter().rev() {
            let at = self.tabs.at() + 1;
            self.new_tab(at, Visit::new(Location::Folder(folder.path)));
        }
        true
    }

    pub fn only_one_name(&mut self) {
        self.notify(ONE_NAME);
    }
}

/// Only a clear yes counts: Enter and Esc mean no. Windows ignores Esc in boxes with "Yes" and "No".
fn ask(owner: HWND, question: &str) -> bool {
    let text = HSTRING::from(question);
    let look = MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2;
    unsafe { MessageBoxW(Some(owner), &text, w!("Delete permanently"), look) == IDOK }
}
