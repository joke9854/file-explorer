//! The right-click menu, as the window sees it. Another process makes and shows it (`menu/maker.rs`), because
//! entries of other programs run in it. The entries that we do ourselves come back here and take the same way
//! as the keys, with the same checks, questions and undo. If the other process fails or takes long, there is a
//! simple menu of our own.

pub mod maker;
mod store_apps;

use std::io::BufReader;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

use super::files::{Item, Task};
use super::render::{Hit, On};
use super::{App, BASIC_MENU, News, Post, TIMER_MENU, store, with_app};
use file_explorer::guard;
use file_explorer::history::Visit;
use file_explorer::listing::{Kind, Location, wide};
use file_explorer::menu::Own;
use file_explorer::messages::{MenuAsk, MenuTell, Message};
use file_explorer::words;

/// The simple menu comes after this time, in milliseconds.
const PATIENCE: u32 = 2500;

/// An entry of the simple menu, or a line.
type Entry = Option<(Own, &'static str)>;

/// The other process. It ends by itself when it is dropped, but first finishes what goes on in it.
struct Link {
    id: u64,
    asks: Sender<MenuAsk>,
    child: Arc<Mutex<Option<Child>>>,
    /// It has been making a menu since then and has not answered yet.
    makes: Option<Instant>,
    /// How many entries are running in it.
    runs: u32,
}

/// What a menu is about. That is fixed when it is asked for.
struct Asked {
    ticket: u64,
    items: Vec<Item>,
    /// The folder, when it is for the empty place in it.
    inside: Option<PathBuf>,
    /// Where the pane was, and which one.
    here: Location,
    pane: u64,
    at: POINT,
    more: bool,
    shown: bool,
    /// The process ended before it answered, and this is the second one.
    again: bool,
}

#[derive(Default)]
pub struct Menus {
    link: Option<Link>,
    asked: Option<Asked>,
    /// What the right button went down on.
    pressed: Option<Hit>,
}

impl Link {
    fn new(id: u64, post: Post) -> Link {
        let (asks, waiting) = channel();
        let child = Arc::new(Mutex::new(None));
        let theirs = child.clone();
        std::thread::spawn(move || {
            if run(id, &post, &theirs, waiting).is_none() {
                post.send(News::MenuEnded(id));
            }
        });
        Link {
            id,
            asks,
            child,
            makes: None,
            runs: 0,
        }
    }

    /// Ends it, unless something goes on in it that must not be cut off.
    fn give_up(self) {
        if self.runs == 0
            && let Some(child) = &mut *self.child.lock().unwrap()
        {
            let _ = child.kill();
        }
    }
}

fn run(id: u64, post: &Post, place: &Mutex<Option<Child>>, asks: Receiver<MenuAsk>) -> Option<()> {
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg(maker::MAKER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let process = child.id();
    let mut to = child.stdin.take()?;
    let from = child.stdout.take()?;
    *place.lock().unwrap() = Some(child);
    let news = post.clone();
    std::thread::spawn(move || {
        let mut from = BufReader::new(from);
        while let Ok(tell) = MenuTell::receive(&mut from) {
            if let MenuTell::Crashed(place, message) = tell {
                let text = |units: &[u16]| String::from_utf16_lossy(units);
                store::note_crash("menu helper", &text(&place), &text(&message));
                continue;
            }
            news.send(News::Menu(id, tell));
        }
        news.send(News::MenuEnded(id));
    });
    while let Ok(ask) = asks.recv() {
        if matches!(ask, MenuAsk::Show { .. }) {
            // The menu needs the keyboard, and only the program in front can hand it over.
            let _ = unsafe { AllowSetForegroundWindow(process) };
        }
        if ask.send(&mut to).is_err() {
            break;
        }
    }
    Some(())
}

impl App {
    /// The right button went down. What it is on is selected, and the other process starts already.
    pub fn right_down(&mut self, p: POINT) {
        let (x, y) = self.to_view(p);
        self.hide_tip();
        self.menu_dropped();
        self.menus.pressed = None;
        if self.mouse_is_down() || self.over_renaming(x, y) {
            return;
        }
        let hit = self.hit(x, y);
        self.side.pressed = self.frame().sidebar().contains(x, y) && self.hit_above(x, y).is_none();
        if self.side.pressed {
            self.close_menu();
            self.stop_editing();
        }
        let Some(Hit::Pane(p, on)) = hit else { return };
        if !matches!(
            on,
            On::Item(_)
                | On::Star(_)
                | On::Folder(_)
                | On::Empty
                | On::Heading(_)
                | On::StateButton
        ) {
            return;
        }
        self.stop_editing();
        if self.typing.take().is_some() {
            self.redraw();
        }
        self.activate(p);
        let view = &mut self.tabs.now.panes[p].view;
        match on {
            On::Item(i) | On::Star(i) | On::Folder(i) if !view.is_selected(i) => {
                view.select(Some(i));
                self.selection_changed(p, true);
            }
            On::Empty | On::Heading(_) if view.count_selected() > 0 => {
                view.select(None);
                self.selection_changed(p, true);
            }
            _ => {}
        }
        self.menus.pressed = hit;
        self.menu_link();
    }

    pub fn right_up(&mut self, p: POINT) {
        let (x, y) = self.to_view(p);
        if std::mem::take(&mut self.side.pressed) {
            return self.side_menu_at(x, y);
        }
        let Some(Hit::Pane(pressed, on)) = self.menus.pressed.take() else {
            return;
        };
        let same = matches!(self.hit(x, y), Some(Hit::Pane(p, _)) if p == pressed);
        if !same || pressed != self.tabs.now.active {
            return;
        }
        let mut at = p;
        let _ = unsafe { ClientToScreen(self.hwnd, &mut at) };
        self.ask_menu(
            matches!(on, On::Empty | On::Heading(_) | On::StateButton),
            at,
        );
    }

    /// The key for the menu, or Shift+F10.
    pub fn menu_key(&mut self) {
        if self.renaming.is_some() || self.typing.is_some() || self.edit.is_some() {
            return;
        }
        if self.side_menu_key() {
            return;
        }
        let p = self.tabs.now.active;
        let area = self.area(p).items;
        let view = &self.tabs.now.panes[p].view;
        let place = view.selected.map(|i| view.grid.tile(i, view.scroll));
        let (x, y) = match place {
            Some(r) => (r.x + r.w / 2.0, r.y + r.h / 2.0),
            None => (24.0, 24.0),
        };
        let (x, y) = (x.clamp(0.0, area.w), y.clamp(0.0, area.h));
        let scale = self.dpi() / 96.0;
        let mut at = POINT {
            x: ((area.x + x) * scale) as i32,
            y: ((area.y + y) * scale) as i32,
        };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut at) };
        self.ask_menu(place.is_none(), at);
    }

    fn ask_menu(&mut self, inside: bool, at: POINT) {
        let pane = self.tabs.now.pane();
        if pane.loading {
            return;
        }
        let here = pane.here().clone();
        let generation = pane.generation;
        let (items, folder) = if inside {
            let Location::Folder(folder) = &here else {
                return;
            };
            if pane.shows_results() {
                return;
            }
            (Vec::new(), Some(folder.clone()))
        } else {
            let marks = pane.view.all_selected();
            let mut kinds = marks.iter().filter_map(|i| pane.item(i));
            if kinds.any(|(kind, _)| kind == Kind::Computer) {
                return;
            }
            (self.chosen(), None)
        };
        let paths = items.iter().map(|i| &i.path).chain(&folder);
        let paths: Vec<Vec<u16>> = paths.map(|p| wide(p.as_os_str())).collect();
        if paths.is_empty() {
            return;
        }
        // Windows would make the menu for another file.
        if let Some(path) = paths.iter().find(|p| !guard::exact(p)) {
            let name = path.rsplit(|&c| c == b'\\' as u16).next();
            let name = String::from_utf16_lossy(name.unwrap_or_default());
            return self.notify(words::works::MENU_NOT_EXACT.with(name));
        }
        self.tickets += 1;
        self.menus.asked = Some(Asked {
            ticket: self.tickets,
            items,
            inside: folder,
            here,
            pane: generation,
            at,
            more: super::held(VK_SHIFT),
            shown: false,
            again: false,
        });
        // One that is stuck in another program does not get better by waiting.
        let late = Duration::from_millis(PATIENCE.into());
        let is_stuck = |l: &mut Link| l.makes.is_some_and(|since| since.elapsed() > late);
        if let Some(stuck) = self.menus.link.take_if(is_stuck) {
            stuck.give_up();
        }
        self.make_menu();
        unsafe { SetTimer(Some(self.hwnd), TIMER_MENU, PATIENCE, None) };
    }

    /// Something is being dragged or drawn with another button.
    pub fn mouse_is_down(&self) -> bool {
        self.framing.is_some()
            || self.grab.is_some()
            || self.drag.is_some()
            || self.tab_drag.is_some()
            || self.divider_drag.is_some()
            || self.side_dragging()
            || self.dragging.press.is_some()
            || self.is_held()
    }

    fn menu_link(&mut self) -> &mut Link {
        if self.menus.link.is_none() {
            self.tickets += 1;
            self.menus.link = Some(Link::new(self.tickets, self.post.clone()));
        }
        self.menus.link.as_mut().unwrap()
    }

    fn make_menu(&mut self) {
        let Some(asked) = &self.menus.asked else {
            return;
        };
        let paths = asked.items.iter().map(|i| &i.path).chain(&asked.inside);
        let ask = MenuAsk::Make {
            ticket: asked.ticket,
            paths: paths.map(|p| wide(p.as_os_str())).collect(),
            inside: asked.inside.is_some(),
            more: asked.more,
            x: asked.at.x,
            y: asked.at.y,
        };
        let link = self.menu_link();
        link.makes.get_or_insert_with(Instant::now);
        let _ = link.asks.send(ask);
    }

    /// Something else was done before the menu came, so it is no longer wanted.
    pub fn menu_dropped(&mut self) {
        if self.menus.asked.take_if(|a| !a.shown).is_some() {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MENU) };
        }
    }

    pub fn menu_tells(&mut self, id: u64, tell: MenuTell) {
        let ours = self.menus.link.as_mut().filter(|l| l.id == id);
        let waits = |m: &Menus, ticket| {
            let asked = m.asked.as_ref();
            asked.is_some_and(|a| a.ticket == ticket && !a.shown)
        };
        match tell {
            MenuTell::Made(ticket) => {
                let Some(link) = ours else { return };
                link.makes = None;
                if waits(&self.menus, ticket)
                    && let (Some(asked), Some(link)) = (&mut self.menus.asked, &self.menus.link)
                {
                    asked.shown = true;
                    let POINT { x, y } = asked.at;
                    let _ = link.asks.send(MenuAsk::Show { ticket, x, y });
                    let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MENU) };
                }
            }
            MenuTell::Failed(ticket) => {
                if let Some(link) = ours {
                    link.makes = None;
                }
                if waits(&self.menus, ticket) {
                    self.menu_late();
                }
            }
            MenuTell::Own(ticket, own, shift) => self.menu_does(ticket, own, shift),
            MenuTell::Runs(_) => {
                if let Some(link) = ours {
                    link.runs += 1;
                }
            }
            MenuTell::Closed(ticket) => {
                self.menus.asked.take_if(|a| a.ticket == ticket);
                if let Some(link) = ours.filter(|l| l.runs > 0) {
                    link.runs -= 1;
                    // The entry may have changed something.
                    self.refresh_where(super::pane::Pane::unwatched);
                }
            }
            MenuTell::Crashed(..) => {}
        }
    }

    pub fn menu_ended(&mut self, id: u64) {
        if self.menus.link.take_if(|l| l.id == id).is_none() {
            return;
        }
        match &mut self.menus.asked {
            // It may just have ended because it was not needed for long.
            Some(asked) if !asked.shown && !asked.again => {
                asked.again = true;
                self.make_menu();
            }
            Some(asked) if !asked.shown => self.menu_late(),
            _ => self.menus.asked = None,
        }
    }

    /// The menu of Windows does not come, or not in time.
    pub fn menu_late(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MENU) };
        if let Some(asked) = self.menus.asked.as_mut().filter(|a| !a.shown) {
            asked.shown = true;
            // It has a loop of its own, which must not begin in the middle of this.
            let _ = unsafe { PostMessageW(Some(self.hwnd), BASIC_MENU, WPARAM(0), LPARAM(0)) };
        }
    }

    /// The entries of the simple menu, with a line where there is none, and where it goes.
    fn basic_menu(&self) -> Option<(u64, POINT, Vec<Entry>)> {
        let asked = self.menus.asked.as_ref()?;
        let in_folder = matches!(asked.here, Location::Folder(_));
        let folder = asked.items.len() == 1 && asked.items[0].folder;
        let mut all = Vec::new();
        if asked.inside.is_some() {
            all.extend([
                Some((Own::Paste, words::common::PASTE.now())),
                None,
                Some((Own::NewFolder, words::common::NEW_FOLDER.now())),
            ]);
        } else {
            all.extend([Some((Own::Open, words::common::OPEN.now())), None]);
            if in_folder {
                all.push(Some((Own::Cut, words::common::CUT.now())));
            }
            all.push(Some((Own::Copy, words::common::COPY.now())));
            if folder {
                all.push(Some((Own::Paste, words::common::PASTE.now())));
            }
            if in_folder {
                all.extend([None, Some((Own::Delete, words::common::DELETE.now()))]);
                if asked.items.len() == 1 {
                    all.push(Some((Own::Rename, words::common::RENAME.now())));
                }
            }
        }
        Some((asked.ticket, asked.at, all))
    }

    /// Does what was chosen, with the items for which the menu was made and no others.
    fn menu_does(&mut self, ticket: u64, own: Own, shift: bool) {
        let Some(asked) = self.menus.asked.take_if(|a| a.ticket == ticket) else {
            return;
        };
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.works.pressed += 1;
        let Asked {
            items,
            inside,
            here,
            pane,
            ..
        } = asked;
        let now = self.tabs.now.pane();
        let still_here = now.generation == pane && *now.here() == here;
        let same = still_here && self.chosen() == items;
        let mut paths = items.iter().map(|i| i.path.clone());
        match own {
            Own::Open if items.len() == 1 && items[0].folder => {
                if let Some(path) = paths.next().filter(|_| still_here) {
                    let p = self.tabs.now.active;
                    self.go_in(p, Visit::new(Location::Folder(path)));
                }
            }
            Own::Open if same => self.enter_items(),
            Own::Open => {}
            Own::OpenTab => {
                if let Some(path) = paths.next() {
                    let end = self.tabs.len();
                    self.new_tab(end, Visit::new(Location::Folder(path)));
                }
            }
            Own::Rename if same => self.rename_selected(),
            Own::Rename => {}
            Own::Delete if items.is_empty() => {}
            Own::Delete => {
                if self.may_change(&here) {
                    self.start(if shift {
                        Task::Destroy(items)
                    } else {
                        Task::Recycle(items)
                    });
                }
            }
            Own::Cut if items.is_empty() || !self.may_change(&here) => {}
            Own::Cut | Own::Copy => {
                let paths: Vec<PathBuf> = paths.collect();
                if !paths.is_empty() {
                    self.copy_files(paths, own == Own::Cut);
                }
            }
            Own::Paste => {
                if let Some(to) = inside.or_else(|| paths.next().filter(|_| items[0].folder)) {
                    self.paste_files(to);
                }
            }
            Own::NewFolder => {
                if let Some(folder) = inside {
                    self.start(Task::NewFolder(folder));
                }
            }
            Own::Undo => self.undo(false),
            Own::Redo => self.undo(true),
        }
    }
}

/// Shows the simple menu and waits for an answer, so the app must not be in use.
pub fn basic(window: HWND) {
    let Some((ticket, at, entries)) = with_app(|app| app.basic_menu()).flatten() else {
        return;
    };
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (i, entry) in entries.iter().enumerate() {
            let _ = match entry {
                Some((_, text)) => AppendMenuW(menu, MF_STRING, i + 1, &HSTRING::from(*text)),
                None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            };
        }
        let how = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, how, at.x, at.y, None, window, None).0 as usize;
        let _ = DestroyMenu(menu);
        chosen
    };
    let own = chosen.checked_sub(1).and_then(|i| *entries.get(i)?);
    let shift = super::held(VK_SHIFT);
    with_app(|app| match own {
        Some((own, _)) => app.menu_does(ticket, own, shift),
        None => app.menus.asked = None,
    });
}
