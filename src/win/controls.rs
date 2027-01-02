//! Our own buttons and menus: what can be used now, what a click or a key on them does, and what is said about them.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::Instant;

use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::files::Task;
use super::measures::Which;
use super::moving::slowly;
use super::pane::{self, Pane};
use super::render::{self, Hit, InPreview, On, Seen, StatusScene, TabIcon, TipScene};
use super::{App, Tab, clipboard, held, look, system};
use file_explorer::art::Place;
use file_explorer::bar::{Act, Bar, Menu, Row, Sub, Tool, Words};
use file_explorer::choices::Tempo;
use file_explorer::details;
use file_explorer::favourites;
use file_explorer::format;
use file_explorer::glints;
use file_explorer::grid::{self, Rect};
use file_explorer::listing::{self, Column, Dirs, Kind, Location, Order};
use file_explorer::path;
use file_explorer::preview;
use file_explorer::sidebar::Spot;
use file_explorer::tabs::{Part, Strip};
use file_explorer::theme::Look;
use file_explorer::words::{self, Text};

/// A second look at the colours of Windows, which changes some of them a moment after it said so.
pub const TIMER_LOOK: usize = 20;
const LOOK_AGAIN: u32 = 300;
/// How long the mouse rests on a file before what is known about it is shown.
const CARD_AFTER: u32 = 1000;
/// Draws the steps in which menus and messages appear.
pub const TIMER_APPEAR: usize = 21;
const APPEARS_IN: f32 = 0.15;

#[derive(Default)]
pub struct Controls {
    pub look: Look,
    /// Where the buttons for files are, and the words that this was made for.
    pub bar: Bar,
    pub words: Option<(&'static str, String, Words, bool)>,
    pub menu: Option<Menu>,
    /// What the entries were for when it opened.
    menu_for: Option<About>,
    /// When entries came to lie somewhere else while it was open.
    pub menu_moved: Option<Instant>,
    /// Whether tests want to know what is in it, what they were told last, and where.
    pub menu_told: (bool, String, Option<windows::Win32::Foundation::HWND>),
    /// What the keys are at, when they are not in the files.
    pub focus: Option<Hit>,
    /// Whether an arrow key was used after the last click.
    pub keys: bool,
    /// There are files to paste.
    pub can_paste: bool,
    /// The size of the pictures is being dragged.
    pub sliding: Option<super::sizing::Pull>,
    pub tip: Option<Tip>,
    pub card: Option<Card>,
    /// When the menu, the message, the question and the card appeared, for as long as they do.
    appeared: [Option<Instant>; 4],
}

/// The place in the active pane, and what the entry about favourites is for.
#[derive(PartialEq)]
struct About {
    place: Location,
    results: bool,
    pinned: Option<(Vec<u16>, bool, bool)>,
}

/// What appears softly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fresh {
    Menu,
    Notice,
    Question,
    /// Only in Glint's way.
    Card,
}

pub struct Tip {
    pub text: Vec<u16>,
    pub key: &'static str,
    pub about: Rect,
}

/// What is known about the file below the mouse.
pub struct Card {
    name: Vec<u16>,
    facts: Vec<(&'static str, String)>,
    how: Option<(&'static str, &'static str)>,
    /// The folder whose size it tells.
    pub weighs: Option<PathBuf>,
    ring: bool,
    at: (f32, f32),
}

/// The parts of the window that Tab goes through.
#[derive(Clone, Copy, PartialEq)]
enum Group {
    Tabs,
    Path,
    Tools,
    Side,
    /// The line beside it.
    Edge,
    /// Those of groups of files.
    Headings,
    Files,
    Preview,
    Status,
}

impl Controls {
    pub fn new() -> Self {
        Controls {
            look: look::read(),
            can_paste: clipboard::is_something(),
            menu_told: (
                std::env::var_os("FILE_EXPLORER_TEST_MENU").is_some_and(|v| v == "1"),
                String::new(),
                None,
            ),
            ..Controls::default()
        }
    }

    /// How far each of them has appeared. A message rises to its place, and a menu comes down to it.
    pub fn appeared(&self, tempo: Option<Tempo>) -> [Seen; 4] {
        if let Some(tempo) = tempo {
            let slowly = tempo.times() * slowly();
            let lasts = [glints::BASE, glints::FAST, glints::SLOW, glints::FAST];
            let mut n = 0;
            return self.appeared.map(|since| {
                n += 1;
                let Some(since) = since else {
                    return Seen::ALL;
                };
                let passed = since.elapsed().as_secs_f64() + glints::HEAD_START;
                let part = passed / (lasts[n - 1] * slowly);
                if part >= 1.0 {
                    return Seen::ALL;
                }
                let (scale, solid, left) = glints::arrives(tempo, part);
                // The menu and the question grow, the other two rise a little.
                match n - 1 {
                    k if k == Fresh::Menu as usize || k == Fresh::Question as usize => Seen {
                        scale,
                        solid,
                        beside: 0.0,
                    },
                    _ => Seen {
                        scale: 1.0,
                        solid,
                        beside: glints::BELOW * left,
                    },
                }
            });
        }
        let mut from = [-4.0, 4.0, 0.0, 0.0].into_iter();
        self.appeared.map(|since| {
            let part = since.map_or(1.0, |t| t.elapsed().as_secs_f32() / APPEARS_IN);
            // Fast at first, then slower.
            let solid = 1.0 - (1.0 - part.min(1.0)).powi(2);
            Seen {
                scale: 1.0,
                solid,
                beside: from.next().unwrap_or_default() * (1.0 - solid),
            }
        })
    }

    pub fn tip_scene(&self) -> Option<TipScene<'_>> {
        self.tip.as_ref().map(|t| TipScene {
            text: &t.text,
            key: t.key,
            about: t.about,
        })
    }

    pub fn card_scene(&self) -> Option<render::CardScene<'_>> {
        self.card.as_ref().map(|c| render::CardScene {
            name: &c.name,
            facts: &c.facts,
            how: c.how,
            ring: c.ring,
            weighs: c.weighs.is_some(),
            at: c.at,
        })
    }
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// A place without size, for tips about what is below the mouse.
fn spot(x: f32, y: f32) -> Rect {
    Rect {
        x,
        y,
        w: 0.0,
        h: 0.0,
    }
}

impl App {
    // Looks -----------------------------------------------------------------

    /// Windows may have other colours now.
    pub fn look_again(&mut self, first: bool) {
        if first {
            unsafe { SetTimer(Some(self.hwnd), TIMER_LOOK, LOOK_AGAIN, None) };
        } else {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_LOOK) };
        }
        let now = look::read();
        if now != self.controls.look {
            self.controls.look = now;
            self.new_theme();
            // Also when our own colours stay as they are.
            self.dress_windows();
            self.redraw();
        }
    }

    pub fn paste_changed(&mut self) {
        self.controls.can_paste = clipboard::is_something();
        self.redraw();
    }

    // What there is ---------------------------------------------------------

    /// Finds the places of the buttons for the present size of the window.
    pub fn fit_tools(&mut self) {
        let sort = render::title(self.tabs.now.pane().order().by);
        let group = self.group_word();
        let bin = *self.tabs.now.pane().here() == Location::Bin;
        let Some(r) = &self.renderer else { return };
        let known = self.controls.words.as_ref();
        if known.is_none_or(|w| w.0 != sort || w.1 != group || w.3 != bin) {
            let words = r.words(sort, &group, bin);
            self.controls.words = Some((sort, group, words, bin));
        }
        if let Some((_, _, words, _)) = self.controls.words {
            self.controls.bar = Bar::new(&self.frame(), &words, bin);
        }
    }

    pub fn sort_word(&self) -> &'static str {
        self.controls.words.as_ref().map_or("", |w| w.0)
    }

    /// The buttons that do something now. The others stay where they are, but grey.
    pub fn usable(&self) -> Vec<Tool> {
        let pane = self.tabs.now.pane();
        let folder = matches!(pane.here(), Location::Folder(_));
        let bin = *pane.here() == Location::Bin;
        let own = folder && !pane.shows_results();
        let chosen = if (folder || bin) && pane.message.is_none() {
            pane.view.count_selected()
        } else {
            0
        };
        let mut out = vec![Tool::More, Tool::Dual];
        let mut add = |tool, can: bool| {
            if can {
                out.push(tool);
            }
        };
        add(Tool::New, own);
        add(Tool::Restore, bin && chosen > 0);
        add(Tool::Cut, chosen > 0);
        add(Tool::Copy, folder && chosen > 0);
        add(Tool::Paste, own && self.controls.can_paste);
        add(Tool::Rename, folder && chosen == 1);
        add(Tool::Delete, chosen > 0);
        add(Tool::Undo, self.works.can_undo());
        add(Tool::Sort, folder || bin);
        add(Tool::Group, folder || bin);
        add(Tool::Preview, self.can_preview());
        out
    }

    /// Home has no preview, and a narrow window no room for it.
    fn can_preview(&self) -> bool {
        self.frame().previews() && *self.tabs.now.pane().here() != Location::Home
    }

    pub fn tab_icon(&self, pane: &Pane) -> TabIcon {
        use super::icons::What;
        match pane.here() {
            _ if pane.shows_results() => TabIcon::Lens,
            Location::Home => TabIcon::Place(Place::Home),
            Location::Bin => TabIcon::Place(self.sidebar.bin_icon()),
            Location::Drives => TabIcon::Icon(What::Computer),
            Location::Folder(path) => {
                if let Some(place) = self.sidebar.usual(path) {
                    return TabIcon::Place(place);
                }
                let drive = self.sidebar.drive(&listing::wide(path.as_os_str()));
                TabIcon::Icon(drive.map_or(What::Folder, |d| What::Drive(d.kind)))
            }
        }
    }

    pub fn tab_scene(&self, tab: &Tab) -> (String, TabIcon) {
        (tab.label(), self.tab_icon(tab.pane()))
    }

    pub fn search_hint(&self) -> String {
        words::controls::SEARCH_HINT.with(path::label(self.tabs.now.pane().here()))
    }

    /// The line at the bottom of the window.
    pub fn status_scene(&self) -> StatusScene {
        let pane = self.tabs.now.pane();
        let home = *pane.here() == Location::Home;
        let mut out = StatusScene {
            views: (!home).then_some(pane.view.grid.list),
            ..StatusScene::default()
        };
        if pane.loading {
            out.text = matches!(pane.message, Some(pane::Message::Loading))
                .then(|| words::controls::READING.now().into());
            return out;
        }
        if home {
            return out;
        }
        let shown = pane.view.full().len();
        let all = pane.whole().len();
        let folders = pane.view.folders;
        // Drives are no folders.
        out.counts = (*pane.here() != Location::Drives).then_some((folders, shown - folders));
        let chosen = pane.view.total();
        if chosen.items > 0 {
            let number = match chosen.items {
                1 => words::controls::ONE_SELECTED.now().to_owned(),
                n => words::controls::SELECTED.with(format::grouped(n)),
            };
            let size = format::bytes(chosen.bytes);
            let rest = match chosen.folders {
                n if n == chosen.items => String::new(),
                _ if *pane.here() == Location::Bin => format!(", {size}"),
                0 => format!(", {size}"),
                _ => words::controls::SIZE_IN_FILES.with(size),
            };
            out.selected = Some((number, rest));
        } else if let Some(progress) = pane.progress() {
            out.text = Some(progress);
        } else if shown != all {
            let (shown, all) = (format::grouped(shown), format::grouped(all));
            out.text = Some(words::controls::SOME_ITEMS.fill(&[&shown, &all]));
        }
        out
    }

    // Places ----------------------------------------------------------------

    /// What of the bars is at a place, above the panes and below them.
    pub fn hit_bars(&self, x: f32, y: f32) -> Option<Hit> {
        let frame = self.frame();
        let status = frame.status();
        if status.contains(x, y) {
            if self.tabs.now.pane().here() != &Location::Home {
                if let Some(n) = (0..2).find(|&n| frame.views()[n].contains(x, y)) {
                    return Some(Hit::View(n == 1));
                }
                if frame.slider().is_some_and(|s| s.contains(x, y)) {
                    return Some(Hit::Slider);
                }
                if frame.size_box().is_some_and(|s| s.contains(x, y)) {
                    return Some(Hit::Size);
                }
            }
            return (x < 110.0).then_some(Hit::Counts);
        }
        if frame.tools().contains(x, y) {
            return self.controls.bar.hit(x, y).map(Hit::Tool);
        }
        let buttons = [Hit::Back, Hit::Forward, Hit::Up, Hit::Refresh];
        if let Some(n) = (0..4).find(|&n| frame.button(n).contains(x, y)) {
            return Some(buttons[n]);
        }
        let search = frame.search();
        if search.field.contains(x, y) {
            let typed = self.search_text();
            let cross = typed && !frame.search_is_button() && search.cross.contains(x, y);
            return Some(if cross { Hit::SearchCross } else { Hit::Search });
        }
        if self.edit.is_none()
            && let Some((i, _)) = self.part_places.iter().find(|p| p.1.contains(x, y))
        {
            return Some(Hit::Part(*i));
        }
        self.path_box.contains(x, y).then_some(Hit::Path)
    }

    /// What of the menu or the message in the corner is at a place. They lie above everything else.
    pub fn hit_above(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(hit) = (self.hit_question(x, y))
            .or_else(|| self.hit_form(x, y))
            .or_else(|| self.hit_busy(x, y))
        {
            return Some(hit);
        }
        if let Some(menu) = &self.controls.menu
            && let Some((depth, i)) = menu.find(x, y)
        {
            return Some(i.map_or(Hit::Menu, |i| Hit::Entry(depth, i)));
        }
        if let Some(hit) = self.hit_suggested(x, y) {
            return Some(hit);
        }
        let (all, button) = self.renderer.as_ref()?.notice_places?;
        self.notice()?;
        // The number is that of the message that was drawn, which is the one the person sees.
        if let Some((_, id)) = button.filter(|b| b.0.contains(x, y)) {
            return Some(Hit::NoticeButton(id));
        }
        all.contains(x, y).then_some(Hit::Notice)
    }

    /// Whether something is typed in the search of the active pane.
    pub fn search_text(&self) -> bool {
        let search = self.tabs.now.pane().search.as_ref();
        search.is_some_and(|s| !s.field.text().is_empty())
    }

    /// Where something is, for the line around it and for tips.
    pub fn place_of_hit(&self, hit: Hit) -> Option<Rect> {
        let frame = self.frame();
        let strip = self.strip();
        Some(match hit {
            Hit::Title(Part::Tab(i)) => strip.tab(i),
            Hit::Title(Part::Cross(i)) => Strip::cross(strip.tab(i)),
            Hit::Title(Part::New) => strip.plus(),
            Hit::Back => frame.button(0),
            Hit::Forward => frame.button(1),
            Hit::Up => frame.button(2),
            Hit::Refresh => frame.button(3),
            Hit::Path => self.path_box,
            Hit::Search => frame.search().field,
            Hit::SearchCross => frame.search().cross,
            Hit::Tool(tool) => self.controls.bar.place(tool)?,
            Hit::Entry(depth, i) => self.place_of_entry(depth, i)?,
            Hit::Side(spot) => {
                let side = frame.sidebar();
                let all = self.sidebar.spots(side.w);
                let mut r = all.into_iter().find(|s| s.0 == spot)?.1;
                r.y += side.y;
                r
            }
            Hit::SideTitle(section) => {
                let side = frame.sidebar();
                let all = self.sidebar.layout(side.w).titles;
                let mut r = all.into_iter().find(|s| s.0 == section)?.1;
                r.y += side.y;
                r
            }
            Hit::SideEdge => frame.side_edge()?,
            Hit::Preview(InPreview::More) => self.more_button()?,
            Hit::View(list) => frame.views()[list as usize],
            Hit::Slider => frame.slider()?,
            Hit::Size => frame.size_box()?,
            Hit::Pane(p, On::Close) => self.area(p).cross(),
            Hit::Pane(p, On::Heading(k)) => {
                let (view, area) = (&self.tabs.now.panes[p].view, self.area(p).items);
                let there = view
                    .grid
                    .parts
                    .as_ref()
                    .is_some_and(|all| k < all.all.len());
                let mut r = view.grid.head(k, view.scroll);
                if !there || r.y < 0.0 || r.y + r.h > area.h {
                    return None;
                }
                r.x += area.x;
                r.y += area.y;
                r
            }
            _ => return None,
        })
    }

    // Clicks ----------------------------------------------------------------

    /// What a click on something would be for, if it can change files or favourites. The mouse button goes down and up
    /// at two moments, and between them another folder, selection or operation may come.
    pub fn click_for(&self, hit: Hit) -> Option<u64> {
        let mut out = DefaultHasher::new();
        let place = |p: usize, out: &mut DefaultHasher| {
            let pane = &self.tabs.now.panes[p];
            (p, path::full(pane.here()), pane.shows_results()).hash(out);
        };
        match hit {
            Hit::Tool(Tool::Undo) => self.next_undo().id().hash(&mut out),
            Hit::Tool(Tool::Paste) => place(self.tabs.now.active, &mut out),
            Hit::Tool(Tool::Cut | Tool::Copy | Tool::Rename | Tool::Delete) => {
                place(self.tabs.now.active, &mut out);
                let view = &self.tabs.now.pane().view;
                for i in view.all_selected().iter() {
                    view.items.path(i).hash(&mut out);
                }
            }
            Hit::Pane(p, On::StateButton) => {
                place(p, &mut out);
                if let Some(render::State::Says { button, .. }) = self.tabs.now.panes[p].state() {
                    button.hash(&mut out);
                }
            }
            Hit::Pane(p, On::Star(i)) => {
                let item = self.tabs.now.panes[p].item(i);
                item.map(|i| i.1).hash(&mut out);
            }
            Hit::Suggested(Some(i)) => self.edit.as_ref()?.suggested.name(i).hash(&mut out),
            Hit::Entry(depth, i) => {
                let menu = self.controls.menu.as_ref()?.at_depth(depth)?;
                format!("{:?}", menu.rows.get(i)?.act()).hash(&mut out);
            }
            _ => return None,
        }
        Some(out.finish())
    }

    fn about(&self) -> About {
        let pane = self.tabs.now.pane();
        About {
            place: pane.here().clone(),
            results: pane.shows_results(),
            pinned: self.pinned(),
        }
    }

    /// What a click does, or Enter while the keys are there.
    pub fn click(&mut self, hit: Hit) {
        match hit {
            Hit::Back => self.back(),
            Hit::Forward => self.forward(),
            Hit::Up => self.up(),
            Hit::Refresh => self.refresh(),
            Hit::Path => self.edit_path(),
            Hit::Suggested(Some(i)) => self.go_to_suggested(i),
            Hit::Search => self.open_search(),
            Hit::SearchCross => self.close_search(self.tabs.now.active),
            Hit::Tool(tool) => self.use_tool(tool),
            Hit::Entry(depth, i) => {
                let menu = self.controls.menu.as_mut();
                if let Some(menu) = menu.and_then(|m| m.at_depth_mut(depth)) {
                    menu.chosen = Some(i);
                }
                self.use_entry(depth);
            }
            Hit::View(list) => {
                if self.tabs.now.pane().view.grid.list != list {
                    self.switch_view();
                } else {
                    self.view_again();
                }
            }
            Hit::Size => self.open_sizes(),
            Hit::Preview(on) => self.preview_click(on),
            Hit::Pane(p, On::Close) => {
                // The other one is the one that stays.
                self.activate(1 - p);
                self.switch_dual();
            }
            Hit::Pane(p, On::NoteButton) => self.search_button(p),
            Hit::Pane(p, On::Heading(k)) => self.fold_one(p, k),
            Hit::Pane(p, On::Folder(i)) => self.open_folder_of(p, i),
            Hit::Pane(p, On::Star(i)) => self.pin(p, i),
            Hit::Pane(p, On::Column(c)) => self.sort_by(p, c),
            Hit::Pane(p, On::StateButton) => self.state_button(p),
            Hit::Title(Part::New) => {
                self.tab_key(VK_T);
            }
            Hit::Title(Part::Tab(i)) => self.show_tab(i),
            Hit::Title(Part::Cross(i)) => self.close_tab(i),
            Hit::Answer(yes) => self.answer(yes),
            Hit::Form(part) => self.form_click(part),
            Hit::Busy(part) => self.busy_click(part),
            Hit::NoticeButton(id) => self.undo_only(id),
            Hit::Part(_) | Hit::Side(_) => self.go_to(self.place_of(hit)),
            _ => {}
        }
    }

    fn use_tool(&mut self, tool: Tool) {
        if !self.usable().contains(&tool) {
            return;
        }
        match tool {
            Tool::New | Tool::Sort | Tool::Group | Tool::More => self.open_menu(tool),
            Tool::Restore => self.restore_selected(),
            Tool::Cut => self.copy_selected(true),
            Tool::Copy => self.copy_selected(false),
            Tool::Paste => self.paste(),
            Tool::Rename => self.rename_selected(),
            Tool::Delete => self.delete_selected(false),
            Tool::Undo => self.undo(false),
            Tool::Dual => self.switch_dual(),
            Tool::Preview => self.toggle_preview(),
        }
    }

    fn state_button(&mut self, p: usize) {
        self.activate(p);
        let Some(render::State::Says {
            button: Some(button),
            ..
        }) = self.tabs.now.panes[p].state()
        else {
            return;
        };
        match button {
            words::common::NEW_FOLDER => self.new_folder(),
            words::pane::GO_UP => self.up(),
            words::pane::GO_HOME => self.go_to(Some(Location::Home)),
            words::pane::SEARCH_BELOW => {
                self.start_search(p);
            }
            _ => self.refresh(),
        }
    }

    // Menus -----------------------------------------------------------------

    fn open_menu(&mut self, tool: Tool) {
        self.hide_tip();
        let rows = match tool {
            Tool::New => self.new_rows(Act::NewFolder),
            Tool::Sort => self.sort_rows(),
            Tool::Group => self.group_rows(),
            _ => self.more_rows(),
        };
        let (Some(r), Some(button)) = (&self.renderer, self.controls.bar.place(tool)) else {
            return;
        };
        let words = r.menu_words(&rows);
        let frame = self.frame();
        let window = Rect {
            w: frame.width,
            h: frame.height,
            ..Rect::default()
        };
        self.controls.menu = Some(Menu::new(tool, rows, button, words, window));
        self.controls.menu_moved = None;
        self.remember_about();
        self.appears(Fresh::Menu);
        self.redraw();
    }

    /// Entries that are about the folder or the selection have to find the same when they are used.
    pub fn remember_about(&mut self) {
        self.controls.menu_for = Some(self.about());
    }

    /// Whether the open menu still is about the folder that is shown.
    pub fn menu_is_right(&self) -> bool {
        let was = self.controls.menu_for.as_ref();
        was.is_some_and(|was| was.place == *self.tabs.now.pane().here())
    }

    /// Lets something appear softly, unless animations are turned off in Windows.
    pub fn appears(&mut self, what: Fresh) {
        if self.glints().is_some() {
            // It is drawn as often as the screen shows something new.
            self.controls.appeared[what as usize] = Some(Instant::now());
            self.redraw();
        } else if !self.controls.look.still && what != Fresh::Card {
            self.controls.appeared[what as usize] = Some(Instant::now());
            unsafe { SetTimer(Some(self.hwnd), TIMER_APPEAR, 15, None) };
        }
    }

    pub fn appear_step(&mut self) {
        for since in &mut self.controls.appeared {
            *since = since.filter(|t| t.elapsed().as_secs_f32() < APPEARS_IN);
        }
        if self.controls.appeared == [None; 4] {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_APPEAR) };
        }
        self.redraw();
    }

    pub fn sort_rows(&self) -> Vec<Row> {
        let pane = self.tabs.now.pane();
        let order = pane.visible_order();
        let mut rows = Vec::new();
        let bin = *pane.here() == Location::Bin;
        let columns = [
            (Column::Name, "Alt+1"),
            (Column::Date, "Alt+2"),
            (Column::Type, "Alt+3"),
            (Column::Size, "Alt+4"),
            (Column::Created, ""),
        ];
        let in_bin = [
            (Column::Name, "Alt+1"),
            (Column::Deleted, "Alt+2"),
            (Column::Type, "Alt+3"),
            (Column::Size, "Alt+4"),
            (Column::Where, ""),
        ];
        let columns = if bin { in_bin } else { columns };
        let folder = pane.shows_results().then_some(Column::Folder);
        let more = folder.into_iter().chain(self.read_columns(pane.order().by));
        for (column, key) in columns.into_iter().chain(more.map(|c| (c, ""))) {
            let on = order.is_some_and(|o| o.by == column);
            rows.push(Row::new(Act::SortBy(column), render::title(column), key).checked(on));
        }
        rows.push(Row::Line);
        for (down, text) in [
            (false, words::controls::UPWARDS.now()),
            (true, words::controls::DOWNWARDS.now()),
        ] {
            let on = order.is_some_and(|o| o.descending == down);
            rows.push(Row::new(Act::Descending(down), text, "").checked(on));
        }
        rows.push(Row::Line);
        for (dirs, text) in DIRS {
            let on = pane.order().dirs == dirs;
            rows.push(Row::new(Act::Folders(dirs), text.now(), "").checked(on));
        }
        rows.push(Row::Line);
        rows.push(
            Row::new(Act::LikeAll, words::controls::LIKE_ALL.now(), "").only_if(self.has_own()),
        );
        rows
    }

    /// Those that some file here has something for, and the one that is in use anyway.
    pub fn read_columns(&self, used: Column) -> Vec<Column> {
        if *self.tabs.now.pane().here() == Location::Bin {
            return Vec::new();
        }
        let fitting = details::fitting(self.tabs.now.pane().whole());
        let all = Column::READ.into_iter();
        all.filter(|c| *c == used || fitting.contains(c)).collect()
    }

    fn more_rows(&self) -> Vec<Row> {
        let pane = self.tabs.now.pane();
        let text = match self.pinned() {
            Some((_, _, true)) => words::controls::UNPIN.now(),
            _ => words::controls::PIN.now(),
        };
        let list = !pane.view.items.is_empty();
        vec![
            Row::new(Act::Favourite, text, "Ctrl+D").only_if(self.pinned().is_some()),
            Row::new(Act::SelectAll, words::controls::SELECT_ALL.now(), "Ctrl+A").only_if(list),
            Row::new(Act::Refresh, words::common::REFRESH.now(), "F5"),
            Row::new(Act::Sub(Sub::Columns), words::columns::COLUMNS.now(), "")
                .only_if(!pane.columns().is_empty()),
            Row::Line,
            Row::new(Act::Hidden, words::common::HIDDEN_FILES.now(), "Ctrl+H")
                .checked(self.show_hidden),
            Row::new(Act::Weigh, words::sizes::SWITCH.now(), "").checked(self.choices.weigh),
            Row::new(Act::Dual, words::common::TWO_PANES.now(), "Ctrl+P")
                .checked(self.tabs.now.panes.len() > 1),
            Row::new(Act::Preview, words::common::PREVIEW.now(), "Alt+P")
                .checked(self.preview.open)
                .only_if(self.can_preview()),
            Row::Line,
            Row::new(Act::Settings, words::common::SETTINGS.now(), "Ctrl+,"),
        ]
    }

    /// What the entry about favourites is for: the selected item, or the folder itself when nothing is selected. With
    /// whether it is a folder, and whether it is a favourite already.
    fn pinned(&self) -> Option<(Vec<u16>, bool, bool)> {
        let pane = self.tabs.now.pane();
        if *pane.here() == Location::Bin {
            return None;
        }
        let (path, folder) = match pane.view.selected {
            Some(i) => {
                let (kind, path) = pane.item(i)?;
                if !pane::can_be_pinned(kind) {
                    return None;
                }
                (path, !kind.is_file())
            }
            None => match pane.here() {
                Location::Folder(path) if path.parent().is_some() => (path.clone(), true),
                _ => return None,
            },
        };
        let path = listing::wide(path.as_os_str());
        let on = favourites::contains(&self.sidebar.favourites, &path);
        Some((path, folder, on))
    }

    /// Adds something to the favourites, or takes it off.
    pub fn pin_chosen(&mut self) {
        if let Some((path, folder, _)) = self.pinned() {
            self.toggle_favourite(path, folder);
        }
    }

    /// The same for the item whose star was clicked.
    fn pin(&mut self, p: usize, i: usize) {
        if let Some((kind, path)) = self.tabs.now.panes[p].item(i) {
            self.toggle_favourite(listing::wide(path.as_os_str()), !kind.is_file());
        }
    }

    /// Whether what the mouse is on in this pane is a favourite, if it can be one.
    pub fn star_of(&self, p: usize) -> Option<bool> {
        let Some(Hit::Pane(q, on)) = self.hover else {
            return None;
        };
        let pane = &self.tabs.now.panes[p];
        let (kind, path) = pane
            .item(on.item().filter(|_| p == q)?)
            .filter(|_| *pane.here() != Location::Bin)?;
        let path = listing::wide(path.as_os_str());
        pane::can_be_pinned(kind).then(|| favourites::contains(&self.sidebar.favourites, &path))
    }

    pub fn toggle_favourite(&mut self, path: Vec<u16>, folder: bool) {
        favourites::toggle(&mut self.sidebar.favourites, path, folder);
        for p in 0..self.tabs.now.panes.len() {
            self.items_replaced(p);
            self.measure_selection(p);
        }
        self.sidebar_changed();
    }

    pub fn use_entry(&mut self, depth: usize) {
        let menu = self.controls.menu.as_ref();
        let menu = menu.and_then(|m| m.at_depth(depth));
        let Some(act) = menu.and_then(Menu::act) else {
            return;
        };
        if let (Act::Sub(_), Some(i)) = (act, menu.and_then(|m| m.chosen)) {
            return self.open_beside(depth, i, false);
        }
        let asked = self.menus.asked.take();
        let number = self.controls.menu.as_ref().and_then(|m| m.number.as_ref());
        let typed = number.and_then(|n| n.typed());
        self.close_menu();
        // That one is in both menus: in the right-click menu it is for the folder that it was opened on.
        if act.is_fixed() || (matches!(act, Act::NewFile(_)) && asked.is_some()) {
            if let Some(asked) = asked {
                self.use_fixed(act, asked);
            }
            return;
        }
        // The folder or the selection may have changed while the menu was open.
        let (was, now) = (self.controls.menu_for.take(), self.about());
        let same = match act {
            Act::SideMove(..) | Act::SideWidth | Act::SideOrder => Some(self.side_same()),
            Act::OpenBin | Act::EmptyBin | Act::Programs => Some(true),
            _ => was.map(|was| match act {
                Act::Favourite => was == now,
                Act::NewFolder
                | Act::NewFile(_)
                | Act::SelectAll
                | Act::LikeAll
                | Act::Size(_)
                | Act::Toggle(_)
                | Act::Fit(_)
                | Act::FitAll
                | Act::Everywhere => was.place == now.place && was.results == now.results,
                _ => true,
            }),
        };
        if same != Some(true) {
            return self.has_changed();
        }
        let p = self.tabs.now.active;
        let sort = |app: &mut App, change: &dyn Fn(Order) -> Order| {
            let pane = &mut app.tabs.now.panes[p];
            let order = change(pane.order());
            pane.sort_as(order, &app.post);
            app.keep_order(p);
            app.redraw();
        };
        match act {
            Act::NewFolder => self.new_folder(),
            Act::NewFile(number) => {
                if let Some(folder) = self.this_folder() {
                    self.new_file(folder, number);
                }
            }
            Act::SortBy(by) => sort(self, &|o| if o.by == by { o } else { o.click(by) }),
            Act::Descending(descending) => sort(self, &|o| Order { descending, ..o }),
            Act::Folders(dirs) => self.keep_dirs(p, dirs),
            Act::GroupBy(group) => self.group_by(p, group),
            Act::FoldAll(shut) => self.fold_all(p, shut),
            Act::LikeAll => self.follow_settings(),
            Act::Toggle(column) => self.toggle_column(p, column),
            Act::Fit(column) => self.fit_column(p, column),
            Act::FitAll => self.fit_columns(p),
            Act::Everywhere => self.columns_everywhere(p),
            Act::Favourite => self.pin_chosen(),
            Act::SelectAll => self.select_all(),
            Act::Refresh => self.refresh(),
            Act::Hidden => self.switch_hidden(),
            Act::Weigh => self.switch_weigh(),
            Act::Dual => self.switch_dual(),
            Act::Preview => self.toggle_preview(),
            Act::Settings => self.open_settings(),
            Act::Programs => self.open_programs(),
            Act::Size(what) => self.use_size(what, typed),
            Act::View(list) => {
                if self.tabs.now.pane().view.grid.list != list {
                    self.switch_view();
                }
            }
            Act::NewTab => {
                self.tab_key(VK_T);
            }
            Act::CloseTab(i) => self.close_tab(i),
            Act::CloseOthers(i) => {
                let others = (0..self.tabs.len()).rev().filter(|&n| n != i);
                others.for_each(|n| self.close_tab(n));
            }
            Act::SideMove(part, up) => self.side_shift(part, up),
            Act::SideWidth => self.side_usual(),
            Act::SideOrder => self.side_reset_order(),
            Act::OpenBin => self.open_bin_of_windows(),
            Act::EmptyBin => {
                self.works.pressed += 1;
                self.start(Task::EmptyBin);
            }
            // Those are done above.
            _ => {}
        }
    }

    // Keys ------------------------------------------------------------------

    fn group_of(hit: Option<Hit>) -> Group {
        match hit {
            Some(Hit::Title(_)) => Group::Tabs,
            Some(Hit::Back | Hit::Forward | Hit::Up | Hit::Refresh | Hit::Path | Hit::Search) => {
                Group::Path
            }
            Some(Hit::Tool(_)) => Group::Tools,
            Some(Hit::Side(_)) => Group::Side,
            Some(Hit::SideEdge) => Group::Edge,
            Some(Hit::Pane(_, On::Heading(_))) => Group::Headings,
            Some(Hit::Preview(_)) => Group::Preview,
            Some(Hit::View(_) | Hit::Slider | Hit::Size) => Group::Status,
            _ => Group::Files,
        }
    }

    /// What the keys can be at in a part of the window, from the left or the top.
    fn stops(&self, group: Group) -> Vec<Hit> {
        let pane = self.tabs.now.pane();
        match group {
            Group::Tabs => {
                let tabs = (0..self.tabs.len()).map(|i| Hit::Title(Part::Tab(i)));
                tabs.chain([Hit::Title(Part::New)]).collect()
            }
            Group::Path => {
                let mut out = Vec::new();
                let ways = [
                    (Hit::Back, pane.history.can_back()),
                    (Hit::Forward, pane.history.can_forward()),
                    (Hit::Up, pane.here().parent().is_some()),
                    (Hit::Refresh, true),
                ];
                out.extend(ways.iter().filter(|w| w.1).map(|w| w.0));
                out.extend([Hit::Path, Hit::Search]);
                out
            }
            Group::Tools => {
                let usable = self.usable();
                let mut all = self.controls.bar.buttons.clone();
                all.sort_by(|a, b| a.place.x.total_cmp(&b.place.x));
                let all = all.iter().filter(|b| usable.contains(&b.tool));
                all.map(|b| Hit::Tool(b.tool)).collect()
            }
            Group::Side => {
                let side = self.frame().sidebar();
                if side.w == 0.0 {
                    return Vec::new();
                }
                let all = self.sidebar.spots(side.w);
                all.into_iter().map(|s| Hit::Side(s.0)).collect()
            }
            Group::Edge => {
                let there = self.frame().side_edge().is_some();
                there.then_some(Hit::SideEdge).into_iter().collect()
            }
            Group::Headings => {
                let count = pane.view.grid.parts.as_ref().map_or(0, |p| p.all.len());
                let p = self.tabs.now.active;
                (0..count).map(|k| Hit::Pane(p, On::Heading(k))).collect()
            }
            Group::Files => Vec::new(),
            Group::Preview => {
                let more = self.more_button().map(|_| Hit::Preview(InPreview::More));
                more.into_iter().collect()
            }
            Group::Status if *pane.here() == Location::Home => Vec::new(),
            Group::Status => {
                let mut out = vec![Hit::View(false), Hit::View(true)];
                if self.frame().slider().is_some() {
                    out.extend([Hit::Slider, Hit::Size]);
                }
                out
            }
        }
    }

    /// Goes to the next part of the window, or the one before.
    fn next_group(&mut self, back: bool) {
        const ALL: [Group; 9] = [
            Group::Tabs,
            Group::Path,
            Group::Tools,
            Group::Side,
            Group::Edge,
            Group::Headings,
            Group::Files,
            Group::Preview,
            Group::Status,
        ];
        let now = Self::group_of(self.controls.focus);
        let mut n = ALL.iter().position(|&g| g == now).unwrap_or(0);
        loop {
            n = (n + if back { ALL.len() - 1 } else { 1 }) % ALL.len();
            if ALL[n] == Group::Files {
                self.controls.focus = None;
                self.controls.keys = true;
                break;
            }
            let stops = self.stops(ALL[n]);
            // The tab that is shown, and the place where we are.
            let here = match ALL[n] {
                Group::Tabs => Some(Hit::Title(Part::Tab(self.tabs.at()))),
                Group::Side => stops
                    .iter()
                    .copied()
                    .find(|&h| self.place_of(h).as_ref() == Some(self.tabs.now.pane().here())),
                // The first one that can be seen.
                Group::Headings => {
                    let view = &self.tabs.now.pane().view;
                    stops
                        .get(view.grid.heads_visible(view.scroll).start)
                        .copied()
                }
                _ => None,
            };
            if let Some(hit) = here.or(stops.first().copied()) {
                self.focus_on(hit);
                break;
            }
        }
        self.redraw();
    }

    pub fn focus_on(&mut self, hit: Hit) {
        self.controls.focus = Some(hit);
        if let Hit::Pane(p, On::Heading(k)) = hit {
            let view = &mut self.tabs.now.panes[p].view;
            let r = view.grid.head(k, view.scroll);
            let beyond = (r.y + r.h + 8.0 - view.grid.height).max(0.0);
            view.jump_by((beyond + (r.y - 8.0).min(0.0)) as f64);
        }
        if let Hit::Side(_) = hit
            && let Some(r) = self.place_of_hit(hit)
        {
            let side = self.frame().sidebar();
            let below = r.y + r.h - side.y - side.h;
            let above = side.y - r.y;
            if below > 0.0 {
                self.scroll_sidebar(below + 8.0);
            } else if above > 0.0 {
                self.scroll_sidebar(-above - 8.0);
            }
        }
        if let Hit::Preview(_) = hit {
            self.reveal_more();
        }
        if let Hit::Title(Part::Tab(i)) = hit {
            let mut strip = self.strip();
            strip.reveal(i);
            self.tabs_scroll = strip.scroll;
        }
    }

    pub fn step_focus(&mut self, back: bool) {
        let Some(now) = self.controls.focus else {
            return;
        };
        let stops = self.stops(Self::group_of(Some(now)));
        let at = stops.iter().position(|&h| h == now);
        let next = match at {
            Some(i) if back => i.checked_sub(1),
            Some(i) => Some(i + 1).filter(|&i| i < stops.len()),
            None => Some(0),
        };
        if let Some(&hit) = next.and_then(|i| stops.get(i)) {
            self.focus_on(hit);
        }
        self.redraw();
    }

    /// Puts the keys on the buttons for files.
    pub fn focus_tools(&mut self) {
        self.close_menu();
        self.stop_editing();
        self.leave_search();
        let first = self.stops(Group::Tools).first().copied();
        self.controls.focus = first;
        self.redraw();
    }

    /// Lets go of a button that the keys were at.
    pub fn leave_controls(&mut self) {
        if self.controls.focus.take().is_some() {
            self.redraw();
        }
    }

    /// A key while a menu is open or the keys are at a button. Returns false for those that have nothing to do with
    /// either.
    pub fn control_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.controls.menu.is_some() {
            if ctrl {
                self.close_menu();
                return false;
            }
            self.menu_keys(key);
            return true;
        }
        let two = self.tabs.now.panes.len() > 1;
        if key == VK_TAB && !ctrl && (self.controls.focus.is_some() || !two) {
            self.leave_search();
            self.next_group(held(VK_SHIFT));
            return true;
        }
        let Some(focus) = self.controls.focus else {
            return false;
        };
        // They are only the beginning of something, or open the menu of what the keys are at.
        if matches!(key, VK_SHIFT | VK_CONTROL | VK_MENU | VK_APPS) {
            return false;
        }
        if ctrl {
            self.leave_controls();
            return false;
        }
        match key {
            VK_LEFT | VK_RIGHT if focus == Hit::Slider => {
                self.step_size(if key == VK_LEFT { -1 } else { 1 });
            }
            VK_LEFT | VK_RIGHT if focus == Hit::SideEdge => self.side_step(key == VK_RIGHT),
            VK_HOME | VK_END if focus == Hit::SideEdge => self.side_end(key == VK_END),
            VK_UP | VK_DOWN if matches!(focus, Hit::Preview(_)) => {
                let far = 3.0 * grid::line_height() as f64;
                self.glide_preview(if key == VK_UP { -far } else { far });
            }
            VK_PRIOR | VK_NEXT if matches!(focus, Hit::Preview(_)) => {
                self.page_preview(key == VK_NEXT);
            }
            VK_LEFT | VK_UP => self.step_focus(true),
            VK_RIGHT | VK_DOWN => self.step_focus(false),
            VK_HOME | VK_END => {
                let stops = self.stops(Self::group_of(Some(focus)));
                let end = if key == VK_HOME {
                    stops.first()
                } else {
                    stops.last()
                };
                if let Some(&hit) = end {
                    self.focus_on(hit);
                }
                self.redraw();
            }
            // Held down, they count once: nothing may be deleted or pasted twice.
            VK_RETURN | VK_SPACE if self.repeated => {}
            VK_RETURN | VK_SPACE => {
                self.click(focus);
                match focus {
                    Hit::Tool(tool) if self.controls.menu.is_some() => {
                        self.controls.focus = Some(Hit::Tool(tool));
                        if let Some(menu) = &mut self.controls.menu {
                            menu.step(false);
                        }
                    }
                    Hit::Tool(Tool::Dual | Tool::Preview)
                    | Hit::View(_)
                    | Hit::Slider
                    | Hit::Size
                    | Hit::Preview(_)
                    | Hit::Pane(_, On::Heading(_)) => {}
                    _ => self.controls.focus = None,
                }
            }
            VK_ESCAPE => self.leave_controls(),
            // The files are not where the keys are.
            VK_DELETE => {}
            _ => {
                self.leave_controls();
                return false;
            }
        }
        true
    }

    // Tips ------------------------------------------------------------------

    /// How long the mouse has to rest before something is said about what is below it.
    pub fn tip_after(&self) -> u32 {
        match self.hover {
            Some(Hit::Pane(_, On::Item(_))) => CARD_AFTER,
            _ => super::tip_delay(),
        }
    }

    pub fn show_text(&mut self, text: &str, x: f32, y: f32) {
        self.controls.tip = Some(Tip {
            text: utf16(text),
            key: "",
            about: spot(x, y),
        });
        self.redraw();
    }

    /// Shows the words for a button, if there are any.
    pub fn tip_of(&mut self, hit: Hit) -> bool {
        let Some((text, key)) = self.button_tip(hit) else {
            return false;
        };
        let (x, y) = self.mouse;
        self.controls.tip = Some(Tip {
            text: utf16(&text),
            key,
            about: self.place_of_hit(hit).unwrap_or(spot(x, y)),
        });
        true
    }

    /// The mouse has rested for a moment.
    pub fn show_tip(&mut self) {
        let (x, y) = self.mouse;
        if self.tab_drag.is_some()
            || self.divider_drag.is_some()
            || self.side_dragging()
            || self.drag.is_some()
            || self.grab.is_some()
            || self.framing.is_some()
            || self.controls.sliding.is_some()
            || self.controls.menu.is_some() && !matches!(self.hover, Some(Hit::Entry(..)))
            || self.renaming.is_some()
            || self.preview.dragging()
        {
            return;
        }
        let Some(hit) = self.hover else { return };
        if let Hit::Pane(p, On::Item(i)) = hit {
            self.controls.card = self.card(p, i, (x, y));
            self.appears(Fresh::Card);
        } else if self.tip_of(hit) {
        } else if let Some(text) = self.tip_text(hit) {
            self.controls.tip = Some(Tip {
                text,
                key: "",
                about: spot(x, y),
            });
        }
        self.redraw();
    }

    /// What a button does, and its key.
    fn button_tip(&self, hit: Hit) -> Option<(String, &'static str)> {
        let (text, key) = match hit {
            Hit::Back => (words::controls::BACK.now(), words::keys::BACK.now()),
            Hit::Forward => (words::controls::FORWARD.now(), words::keys::FORWARD.now()),
            Hit::Up => (words::controls::UP.now(), words::keys::UP.now()),
            Hit::Refresh => (words::common::REFRESH.now(), "F5"),
            Hit::Search => (words::controls::SEARCH.now(), "Ctrl+F"),
            Hit::SearchCross => (words::controls::END_SEARCH.now(), "Esc"),
            Hit::Title(Part::New) => (words::controls::NEW_TAB.now(), "Ctrl+T"),
            Hit::Title(Part::Cross(_)) => (words::controls::CLOSE_TAB.now(), "Ctrl+W"),
            Hit::SideTitle(_) => (words::controls::DRAG_SECTION.now(), ""),
            Hit::Pane(p, On::Star(_)) => match self.star_of(p)? {
                true => (words::controls::UNPIN.now(), "Ctrl+D"),
                false => (words::controls::PIN.now(), "Ctrl+D"),
            },
            Hit::Pane(_, On::Close) => (words::controls::CLOSE_PANE.now(), "Ctrl+P"),
            Hit::View(false) => (words::common::GRID.now(), "Ctrl+G"),
            Hit::View(true) => (words::common::LIST.now(), "Ctrl+G"),
            Hit::Slider => (words::controls::PICTURES.now(), "Ctrl++"),
            Hit::Size => (words::controls::SIZE_MENU.now(), ""),
            Hit::Tool(tool) => match tool {
                Tool::New => (
                    words::common::NEW_FOLDER.now(),
                    words::keys::NEW_FOLDER.now(),
                ),
                Tool::Restore => (words::bin::RESTORE_TIP.now(), ""),
                Tool::Cut => (words::common::CUT.now(), "Ctrl+X"),
                Tool::Copy => (words::common::COPY.now(), "Ctrl+C"),
                Tool::Paste => (words::common::PASTE.now(), "Ctrl+V"),
                Tool::Rename => (words::common::RENAME.now(), "F2"),
                Tool::Delete if *self.tabs.now.pane().here() == Location::Bin => {
                    (words::files::DESTROY.now(), words::keys::DELETE.now())
                }
                Tool::Delete => (words::common::DELETE.now(), words::keys::DELETE.now()),
                Tool::Undo => (words::common::UNDO.now(), "Ctrl+Z"),
                Tool::More => (words::controls::MORE.now(), ""),
                Tool::Sort => (words::controls::SORT.now(), ""),
                Tool::Group => (words::groups::GROUP_BY.now(), ""),
                Tool::Dual => (words::common::TWO_PANES.now(), "Ctrl+P"),
                Tool::Preview => (words::common::PREVIEW.now(), "Alt+P"),
            },
            Hit::Entry(depth, i) => return self.picture_words(depth, i),
            Hit::Counts => {
                let (folders, files) = self.status_scene().counts?;
                let count = |n: usize, one: Text, more: Text| match n {
                    1 => one.now().to_owned(),
                    n => more.with(format::grouped(n)),
                };
                use words::controls::*;
                let folders = count(folders, FOLDER_ONE, FOLDERS);
                return Some((format!("{folders}, {}", count(files, FILE_ONE, FILES)), ""));
            }
            _ => return None,
        };
        Some((text.into(), key))
    }

    /// What is known about an item. Whatever takes longer to find out comes a moment later.
    fn card(&mut self, p: usize, i: usize, at: (f32, f32)) -> Option<Card> {
        let item = self.tabs.now.panes[p].item(i);
        let folder = item
            .clone()
            .filter(|(kind, _)| !kind.is_file() && *kind != Kind::Drive);
        let folder = folder.map(|(_, path)| path);
        let contains = folder.as_ref().and_then(|path| self.count(path));
        let weighs = folder.filter(|path| self.can_weigh(path));
        let weight = weighs.as_ref().and_then(|path| self.weight_of(path));
        let file = item.filter(|(kind, _)| kind.is_file());
        let measured = file.and_then(|(_, path)| {
            let facts = self.tabs.now.panes[p].view.items.facts(i);
            self.measured(Which {
                path,
                modified: facts.modified,
                size: facts.size,
            })
        });
        let pane = &self.tabs.now.panes[p];
        let view = &pane.view;
        let facts = view.items.facts(i);
        let name = render::title_of(&view.items, &self.sidebar, i).into_owned();
        let mut out = Vec::new();
        let mut wanted = None;
        match render::known_type(view, i) {
            Some(kind) if !kind.is_empty() => {
                out.push((words::common::TYPE.now(), String::from_utf16_lossy(&kind)));
            }
            Some(_) => {}
            // It is told a moment later, and then the card is filled again.
            None => wanted = Some(render::type_of(view, i)),
        }
        if let Some(m) = measured {
            if m.size.0 > 0 {
                out.push((
                    words::controls::DIMENSIONS.now(),
                    format!("{} × {}", m.size.0, m.size.1),
                ));
            }
            if m.seconds > 0.0 {
                out.push((words::controls::LENGTH.now(), preview::clock(m.seconds)));
            }
        }
        match facts.kind {
            Kind::File => out.push((words::common::SIZE.now(), format::bytes(facts.size))),
            Kind::Drive => {
                out.clear();
                let drive = self.sidebar.drive(view.items.name(i))?;
                if drive.space.is_some() {
                    out.push((words::controls::FREE.now(), drive.free_of()));
                }
            }
            _ if view.items.is_bin() => {
                out.push((words::common::SIZE.now(), format::bytes(facts.size)));
            }
            _ => {}
        }
        if let Some(contains) = contains {
            out.push((words::controls::CONTAINS.now(), contains));
        }
        let ring = weight.as_ref().is_some_and(|w| w.ring);
        let weighs = weighs.filter(|_| weight.is_some());
        if let Some(weight) = weight {
            out.push((words::common::SIZE.now(), weight.text));
        }
        if facts.modified != 0 {
            let what = match view.items.is_bin() {
                true => words::bin::DELETED_ON.now(),
                false => words::common::CHANGED.now(),
            };
            out.push((what, system::date(facts.modified)));
        }
        if view.items.is_bin() && !view.items.folder(i).is_empty() {
            let folder = String::from_utf16_lossy(view.items.folder(i));
            out.push((words::bin::WHERE.now(), folder));
        }
        if pane.shows_results() || facts.kind.pinned() {
            let (_, path) = pane.item(i)?;
            if let Some(folder) = path.parent() {
                let folder = path::full(&Location::Folder(folder.into()));
                out.push((
                    words::common::FOLDER.now(),
                    String::from_utf16_lossy(&folder),
                ));
            }
        }
        let how = (!facts.kind.is_file() && !view.items.is_bin())
            .then_some((words::controls::OPENS_TAB.now(), words::keys::MIDDLE.now()));
        if let (Some(ext), Some(r)) = (wanted, &mut self.renderer) {
            r.want(super::icons::Want::TypeName(ext));
        }
        Some(Card {
            name,
            facts: out,
            how,
            weighs,
            ring,
            at,
        })
    }

    /// The number of things in a folder is known now, which its card tells too.
    pub fn fill_card(&mut self) {
        let Some(at) = self.controls.card.as_ref().map(|c| c.at) else {
            return;
        };
        if let Some(Hit::Pane(p, On::Item(i))) = self.hover {
            self.controls.card = self.card(p, i, at);
        }
    }

    /// The line around what the keys are at.
    pub fn ring(&self) -> Option<Rect> {
        let mut r = self.place_of_hit(self.controls.focus?)?;
        if let Some(Hit::Side(Spot::Drives)) = self.controls.focus {
            r.y += 9.0;
            r.h = 26.0;
        }
        Some(r)
    }
}

const DIRS: [(Dirs, Text); 3] = [
    (Dirs::First, words::common::FOLDERS_FIRST),
    (Dirs::Mixed, words::common::MIXED),
    (Dirs::Last, words::common::FILES_FIRST),
];
