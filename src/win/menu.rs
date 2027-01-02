//! The right-click menu, as the window sees it. Another process makes and shows it (`menu/maker.rs`), because
//! entries of other programs run in it. The entries that we do ourselves come back here and take the same way
//! as the keys, with the same checks, questions and undo.
//!
//! What the person sees is a menu of ours (`popup.rs`), which opens at once. The other process sends what programs have for it,
//! and can still show the menu of Windows. If that takes long, there is a simple one.

pub mod maker;
mod sharing;
pub mod store_apps;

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
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

use super::files::{Deleted, Item, Task};
use super::render::{Hit, On};
use super::{App, BASIC_MENU, News, Post, SHARE, TIMER_MENU, look, store, with_app};
use file_explorer::guard;
use file_explorer::history::Visit;
use file_explorer::listing::{Kind, Location, wide};
use file_explorer::menu::Own;
use file_explorer::messages::{MenuAsk, MenuTell, Message, Pick};
use file_explorer::popup::Act;
use file_explorer::programs::{self, Known, Offer};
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
pub struct Asked {
    pub ticket: u64,
    pub items: Vec<Item>,
    /// The same when they lie in the Recycle Bin.
    pub deleted: Vec<Deleted>,
    /// The folder, when it is for the empty place in it.
    pub inside: Option<PathBuf>,
    /// The place, when it is for one in the sidebar or the path. No program is asked then.
    only: Option<Location>,
    /// Where the pane was, and which one.
    pub here: Location,
    /// The items are results of a search or in folders further down.
    pub below: bool,
    pub pane: u64,
    at: POINT,
    more: bool,
    /// The menu of Windows is wanted, or the simple one.
    whole: bool,
    /// The other process shows its menu or runs an entry, so ours is done with.
    pub shown: bool,
    /// What it was told to run and has not begun yet.
    pick: Option<Pick>,
    /// The process ended before it answered, and this is the second one.
    again: bool,
    /// The list has come, with what of it has a row of its own.
    pub made: bool,
    /// The other process had nothing, or ended twice.
    failed: bool,
    pub known: Vec<Known>,
    /// Those of the files that carry the mark of the internet, once that is known.
    pub marked: Vec<Item>,
    /// Those that can be hidden, and those that are hidden and can be shown again.
    pub can_hide: Vec<Item>,
    pub can_show: Vec<Item>,
    /// Gone as soon as the menu is.
    pub open: Arc<()>,
    pub offers: Vec<Offer>,
    /// What is in the menus of it that were opened. One that is asked for and has not come is in `asks`.
    pub inner: Vec<(u32, Vec<Offer>)>,
    asks: Vec<u32>,
}

impl Asked {
    /// For a place that is not among the files.
    pub fn about(place: Option<Location>, item: Option<Item>) -> Asked {
        Asked {
            ticket: 0,
            items: item.into_iter().collect(),
            deleted: Vec::new(),
            inside: None,
            only: place,
            here: Location::Home,
            below: false,
            pane: 0,
            at: POINT::default(),
            more: false,
            whole: false,
            shown: false,
            pick: None,
            again: false,
            made: false,
            failed: false,
            known: Vec::new(),
            marked: Vec::new(),
            can_hide: Vec::new(),
            can_show: Vec::new(),
            open: Arc::new(()),
            offers: Vec::new(),
            inner: Vec::new(),
            asks: Vec::new(),
        }
    }

    /// The folder it is about, to show it somewhere.
    pub fn place(&self) -> Option<Location> {
        let folder = |i: &Item| Location::Folder(i.path.clone());
        let item = self.items.first().filter(|i| i.folder).map(folder);
        self.only.clone().or(item)
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        if let (true, Some(Location::Folder(path))) = (self.items.is_empty(), &self.only) {
            return vec![path.clone()];
        }
        let items = self.items.iter().map(|i| &i.path);
        items.chain(&self.inside).cloned().collect()
    }

    /// The name of the first file, which some programs put into their entries.
    pub fn file(&self) -> String {
        let name = self.items.first().and_then(|i| i.path.file_name());
        name.unwrap_or_default().to_string_lossy().into_owned()
    }
}

#[derive(Default)]
pub struct Menus {
    link: Option<Link>,
    pub asked: Option<Asked>,
    /// The process that finds out what can be chosen in the settings, since when, and how long the last one took.
    learns: Option<(Link, Instant)>,
    learned: Option<Duration>,
    pub sharing: Option<sharing::Ready>,
    /// Known to every thread that looks for marks, so that they can be counted.
    pub looks: Arc<()>,
    /// What the right button went down on.
    pressed: Option<Hit>,
}

impl Link {
    fn new(id: u64, post: Post, light: Option<bool>) -> Link {
        let (asks, waiting) = channel();
        let _ = asks.send(MenuAsk::Light(light));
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
        if matches!(ask, MenuAsk::Show { .. } | MenuAsk::Run { .. }) {
            // The menu, or what an entry opens, needs the keyboard, and only the program in front can hand it over.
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
        // Beside an open menu this closes it, and may open the next one.
        if matches!(self.hit_above(x, y), Some(Hit::Entry(..) | Hit::Menu)) {
            return;
        }
        self.close_menu();
        let hit = self.hit(x, y);
        self.menus.pressed = hit.filter(|h| {
            let title = matches!(h, Hit::Pane(_, On::Column(_) | On::Line(_)));
            title || matches!(h, Hit::Title(_) | Hit::Part(_) | Hit::Path)
        });
        if self.menus.pressed.is_some() {
            return;
        }
        self.side.pressed = self.frame().sidebar().contains(x, y) && self.hit_above(x, y).is_none();
        if self.side.pressed {
            self.stop_editing();
        }
        let Some(Hit::Pane(p, on)) = hit else { return };
        if !matches!(
            on,
            On::Item(_)
                | On::Star(_)
                | On::Tick(_)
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
            On::Item(i) | On::Star(i) | On::Tick(i) | On::Folder(i) if !view.is_selected(i) => {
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
        let (pressed, on) = match self.menus.pressed.take() {
            Some(Hit::Pane(pressed, on)) if !matches!(on, On::Column(_) | On::Line(_)) => {
                (pressed, on)
            }
            Some(hit) if self.hit(x, y) == Some(hit) && self.edit.is_none() => {
                self.bar_menu(hit, x, y);
                return;
            }
            _ => return,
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
            false,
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
        let (at, inside) = self.place_for_keys();
        self.ask_menu(inside, at, true);
    }

    /// Where a menu opens with the keys, on the screen, and whether it is for the folder because nothing is selected.
    fn place_for_keys(&self) -> (POINT, bool) {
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
        (at, place.is_none())
    }

    /// Alt+Enter: "Properties" of what is selected, of the folder when nothing is, or of the place in the sidebar that the keys are
    /// at. Without our menu, but in the same way as from there.
    pub fn show_properties(&mut self) {
        if self.renaming.is_some() || self.typing.is_some() || self.edit.is_some() {
            return;
        }
        let (at, mut inside) = self.place_for_keys();
        let beside = match self.controls.focus {
            Some(Hit::Side(spot)) => Some(self.item_of(spot)),
            _ => None,
        };
        // The keys can rest on something that is not chosen.
        inside |= self.chosen().is_empty();
        let pane = self.tabs.now.pane();
        let (items, folder) = match beside {
            Some(None) => return self.notify(words::menus::NOT_THERE.now()),
            Some(Some(item)) => {
                inside = false;
                (vec![item], None)
            }
            None if pane.loading => return,
            None if *pane.here() == Location::Bin => {
                return self.notify(words::menus::NOT_THERE.now());
            }
            None if inside => match pane.here() {
                Location::Folder(folder) if !pane.shows_results() => {
                    (Vec::new(), Some(folder.clone()))
                }
                _ => return self.notify(words::works::NOT_HERE.now()),
            },
            None => (self.chosen(), None),
        };
        self.close_menu();
        self.menus.asked = None;
        let paths = items.iter().map(|i| &i.path).chain(&folder);
        let paths: Vec<Vec<u16>> = paths.map(|p| wide(p.as_os_str())).collect();
        if paths.is_empty() {
            return self.notify(words::menus::NOT_THERE.now());
        }
        if self.not_exact(&paths) {
            return;
        }
        self.tickets += 1;
        let mut asked = Asked {
            ticket: self.tickets,
            inside: folder.filter(|_| inside),
            at,
            ..Asked::about(None, None)
        };
        asked.items = items;
        self.menus.asked = Some(asked);
        self.make_menu_anew();
        if let Some(asked) = self.menus.asked.take() {
            self.menu_runs(Act::Known(Known::Properties), asked, false);
        }
    }

    /// Windows would make the menu for another file. Says so and returns true.
    fn not_exact(&mut self, paths: &[Vec<u16>]) -> bool {
        let Some(path) = paths.iter().find(|p| !guard::exact(p)) else {
            return false;
        };
        let name = path.rsplit(|&c| c == b'\\' as u16).next();
        let name = String::from_utf16_lossy(name.unwrap_or_default());
        let why = match guard::ends_inexactly(path) {
            true => words::works::MENU_ENDS_INEXACTLY,
            false => words::works::MENU_NOT_EXACT,
        };
        self.notify(why.with(name));
        true
    }

    fn make_menu_anew(&mut self) {
        // One that is stuck in another program does not get better by waiting.
        let late = Duration::from_millis(PATIENCE.into());
        let is_stuck = |l: &mut Link| l.makes.is_some_and(|since| since.elapsed() > late);
        if let Some(stuck) = self.menus.link.take_if(is_stuck) {
            stuck.give_up();
        }
        self.make_menu();
    }

    fn ask_menu(&mut self, inside: bool, at: POINT, by_key: bool) {
        self.close_menu();
        self.menus.asked = None;
        let pane = self.tabs.now.pane();
        if pane.loading {
            return;
        }
        let here = pane.here().clone();
        let generation = pane.generation;
        let below = pane.shows_results() || pane.view.grid.below;
        let (items, folder) = if inside {
            if here == Location::Bin {
                return self.open_right_click(at, by_key);
            }
            let Location::Folder(folder) = &here else {
                return;
            };
            if pane.shows_results() {
                return self.open_right_click(at, by_key);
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
        let deleted = self.chosen_deleted();
        let hides = self.chosen_by_mark();
        let paths = items.iter().map(|i| &i.path).chain(&folder);
        let paths: Vec<Vec<u16>> = paths.map(|p| wide(p.as_os_str())).collect();
        if paths.is_empty() {
            return;
        }
        if self.not_exact(&paths) {
            return;
        }
        self.tickets += 1;
        self.menus.asked = Some(Asked {
            ticket: self.tickets,
            inside: folder,
            here,
            below,
            pane: generation,
            at,
            more: super::held(VK_SHIFT),
            ..Asked::about(None, None)
        });
        if let Some(asked) = &mut self.menus.asked {
            (asked.items, asked.deleted) = (items, deleted);
            (asked.can_hide, asked.can_show) = hides;
            // No other program has anything to do with those.
            if !asked.deleted.is_empty() {
                asked.made = true;
                return self.open_right_click(at, by_key);
            }
        }
        self.look_for_marks();
        self.make_menu_anew();
        self.open_right_click(at, by_key);
    }

    /// Asks what is in a menu of another program, once.
    pub fn menu_asks(&mut self, number: u32) {
        let Some(asked) = &mut self.menus.asked else {
            return;
        };
        if asked.asks.contains(&number) {
            return;
        }
        asked.asks.push(number);
        if let Some(link) = &self.menus.link {
            let _ = link.asks.send(MenuAsk::Inner {
                ticket: asked.ticket,
                menu: number,
            });
        }
    }

    /// Lets the other process run an entry or show the menu of Windows. The menu it made is still there.
    pub fn menu_runs(&mut self, act: Act, mut asked: Asked, shift: bool) {
        let (ticket, POINT { x, y }) = (asked.ticket, asked.at);
        let pick = match act {
            Act::Theirs(number) => Pick::Number(number),
            Act::Known(known) => Pick::Known(known),
            _ => {
                asked.whole = true;
                let failed = std::mem::take(&mut asked.failed);
                if failed {
                    // Once more, since the person asks for it. If that fails too, the simple menu comes.
                    (asked.made, asked.again) = (false, true);
                }
                let made = asked.made;
                self.menus.asked = Some(asked);
                if made {
                    self.show_whole();
                } else {
                    if failed {
                        self.make_menu();
                    }
                    unsafe { SetTimer(Some(self.hwnd), TIMER_MENU, PATIENCE, None) };
                }
                return;
            }
        };
        asked.shown = true;
        asked.pick = Some(pick);
        self.menus.asked = Some(asked);
        unsafe { SetTimer(Some(self.hwnd), TIMER_MENU, PATIENCE, None) };
        let _ = self.menu_link().asks.send(MenuAsk::Run {
            ticket,
            entry: pick,
            x,
            y,
            shift,
            control: super::held(VK_CONTROL),
        });
    }

    fn show_whole(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MENU) };
        if let (Some(asked), Some(link)) = (&mut self.menus.asked, &self.menus.link) {
            asked.shown = true;
            let POINT { x, y } = asked.at;
            let ticket = asked.ticket;
            let _ = link.asks.send(MenuAsk::Show { ticket, x, y });
        }
    }

    /// Our menu was closed. Nothing is kept for it, unless something of it goes on.
    pub fn menu_not_used(&mut self) {
        self.menus.asked.take_if(|a| !a.shown && !a.whole);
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
            let light = self.look().for_windows();
            self.menus.link = Some(Link::new(self.tickets, self.post.clone(), light));
        }
        self.menus.link.as_mut().unwrap()
    }

    /// What Windows shows for us goes with our colours.
    pub fn dress_windows(&self) {
        let light = self.look().for_windows();
        look::set_windows(light);
        if let Some(link) = &self.menus.link {
            let _ = link.asks.send(MenuAsk::Light(light));
        }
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
        if self.menus.asked.take_if(|a| a.whole && !a.shown).is_some() {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MENU) };
        }
    }

    /// Asks in the background for all programs that can be chosen, once. A process of its own does it, so that a right-click
    /// menu does not have to wait for it.
    pub fn learn_programs(&mut self) {
        if self.menus.learns.is_some() || self.menus.learned.is_some() {
            return;
        }
        self.tickets += 1;
        let light = self.look().for_windows();
        let link = Link::new(self.tickets, self.post.clone(), light);
        let _ = link.asks.send(MenuAsk::Learn);
        self.menus.learns = Some((link, Instant::now()));
    }

    fn learn(&mut self, offers: &[Offer], file: &str) {
        let chosen = self.choices.programs_chosen;
        if programs::learn(&mut self.choices.programs, offers, file, chosen) {
            self.save_soon();
            self.settings_changed();
        }
    }

    fn learnt(&mut self) {
        if let Some((link, since)) = self.menus.learns.take() {
            self.menus.learned = Some(since.elapsed());
            link.give_up();
        }
    }

    /// For the box with figures.
    pub fn learned_text(&self) -> String {
        let took = |t: Duration| format!("in {:.1} s", t.as_secs_f32());
        let took = self.menus.learned.map_or("not asked yet".into(), took);
        let known = self.choices.programs.len();
        format!("Programs for the menu: {known}, asked for {took}")
    }

    pub fn menu_tells(&mut self, id: u64, tell: MenuTell) {
        if self.menus.learns.as_ref().is_some_and(|l| l.0.id == id) {
            match tell {
                MenuTell::Learned(name, offers) => {
                    self.learn(&offers, &String::from_utf16_lossy(&name));
                }
                MenuTell::LearnedAll => self.learnt(),
                _ => {}
            }
            return;
        }
        let ours = self.menus.link.as_mut().filter(|l| l.id == id);
        let waits = |m: &Menus, ticket| {
            let asked = m.asked.as_ref();
            asked.is_some_and(|a| a.ticket == ticket && !a.shown)
        };
        match tell {
            MenuTell::Made(ticket, known, offers) => {
                let Some(link) = ours else { return };
                link.makes = None;
                if !waits(&self.menus, ticket) {
                    return;
                }
                let Some(asked) = &mut self.menus.asked else {
                    return;
                };
                (asked.made, asked.again) = (true, false);
                (asked.known, asked.offers) = (known, offers);
                if asked.whole {
                    return self.show_whole();
                }
                if let Some(r) = &mut self.renderer {
                    r.keep_menu_pictures(&asked.offers);
                }
                let (file, offers) = (asked.file(), asked.offers.clone());
                self.learn(&offers, &file);
                self.renew_menu();
            }
            MenuTell::Inner(ticket, number, offers) => {
                if !waits(&self.menus, ticket) {
                    return;
                }
                if let Some(r) = &mut self.renderer {
                    r.keep_menu_pictures(&offers);
                }
                if let Some(asked) = &mut self.menus.asked {
                    asked.inner.push((number, offers));
                }
                self.renew_menu();
            }
            MenuTell::Failed(ticket) => {
                if let Some(link) = ours {
                    link.makes = None;
                }
                if waits(&self.menus, ticket) {
                    return self.menu_without();
                }
                if self.menus.asked.take_if(|a| a.ticket == ticket).is_some() {
                    self.notify(words::menus::NOT_THERE.now());
                }
            }
            MenuTell::Own(ticket, own, shift) => self.menu_does(ticket, own, shift),
            MenuTell::Runs(_) => {
                if let Some(asked) = self.menus.asked.as_mut().filter(|a| a.shown) {
                    asked.pick = None;
                }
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
            MenuTell::Crashed(..) | MenuTell::Learned(..) | MenuTell::LearnedAll => {}
        }
    }

    pub fn menu_ended(&mut self, id: u64) {
        if self.menus.learns.as_ref().is_some_and(|l| l.0.id == id) {
            return self.learnt();
        }
        if self.menus.link.take_if(|l| l.id == id).is_none() {
            return;
        }
        match &mut self.menus.asked {
            Some(asked) if asked.ticket == 0 => {}
            // It may just have ended because it was not needed for long.
            Some(asked) if !asked.shown && !asked.again => {
                asked.again = true;
                asked.made = false;
                asked.inner.clear();
                let asks = std::mem::take(&mut asked.asks);
                self.make_menu();
                asks.into_iter().for_each(|n| self.menu_asks(n));
            }
            Some(asked) if !asked.shown => self.menu_without(),
            Some(asked) => {
                // Another number would not surely mean the same in a new process, so nothing is tried again.
                let lost = asked.pick.is_some();
                self.menus.asked = None;
                if lost {
                    self.notify(words::menus::NO_ANSWER.now());
                }
            }
            None => {}
        }
    }

    /// The other process has nothing for this. Ours goes on without it.
    fn menu_without(&mut self) {
        let Some(asked) = &mut self.menus.asked else {
            return;
        };
        if asked.whole {
            return self.menu_late();
        }
        (asked.made, asked.failed) = (true, true);
        for number in std::mem::take(&mut asked.asks) {
            if !asked.inner.iter().any(|i| i.0 == number) {
                asked.inner.push((number, Vec::new()));
            }
        }
        self.renew_menu();
    }

    /// The menu of Windows does not come, or not in time.
    pub fn menu_late(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_MENU) };
        if self.menus.asked.as_ref().is_some_and(|a| a.pick.is_some()) {
            return self.notify(words::menus::SLOW.now());
        }
        if let Some(asked) = self.menus.asked.as_mut().filter(|a| a.whole && !a.shown) {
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
    pub fn menu_does(&mut self, ticket: u64, own: Own, shift: bool) {
        let Some(asked) = self.menus.asked.take_if(|a| a.ticket == ticket) else {
            return;
        };
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.works.pressed += 1;
        let Asked {
            items,
            deleted,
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
            Own::Restore if !deleted.is_empty() => {
                self.start(Task::Restore(deleted, None));
            }
            Own::Restore => {}
            Own::Delete if !deleted.is_empty() => {
                self.start(Task::Purge(deleted));
            }
            Own::Cut if !deleted.is_empty() => self.cut_deleted(deleted),
            Own::Open => self.open_items(items, still_here, pane),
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

pub type Shared = windows::core::Result<sharing::Ready>;

impl App {
    /// Files of the menu, in the window that Windows has for it.
    pub fn share(&mut self, asked: Asked) {
        let (paths, post) = (asked.paths(), self.post.clone());
        std::thread::spawn(move || post.send(News::Share(sharing::prepare(paths))));
    }

    pub fn share_ready(&mut self, ready: Shared) {
        match ready {
            Ok(ready) => {
                self.menus.sharing = Some(ready);
                let _ = unsafe { PostMessageW(Some(self.hwnd), SHARE, WPARAM(0), LPARAM(0)) };
            }
            Err(e) => self.notify(words::menus::SHARE_FAILED.with(e.message())),
        }
    }
}

/// Opens the window for sharing. It may send us messages, so the app must not be in use.
pub fn share(window: HWND) {
    let Some(ready) = with_app(|app| app.menus.sharing.take()).flatten() else {
        return;
    };
    let failed = match sharing::is_there() {
        true => match sharing::show(window, ready) {
            Ok(()) => return,
            Err(e) => words::menus::SHARE_FAILED.with(e.message()),
        },
        false => words::menus::SHARE_NOT.now().into(),
    };
    with_app(|app| app.notify(failed));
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
