//! Our own menus in use: opening them, those beside others, the mouse and the keys in them, and the right-click menus. What
//! is in a menu and where is in `popup.rs` in the folder above. The entries of other programs come from `menu.rs`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, KillTimer, SetTimer, SetWindowTextW, WINDOW_STYLE, WS_EX_TOOLWINDOW,
};
use windows::core::{HSTRING, w};

use super::controls::Fresh;
use super::files::Item;
use super::files::Task;
use super::menu::Asked;
use super::render::{Hit, On};
use super::{App, archives, shell};
use file_explorer::archive::{self, KINDS, Kind};
use file_explorer::favourites;
use file_explorer::format;
use file_explorer::grid::Rect;
use file_explorer::history::Visit;
use file_explorer::listing::{Location, last_part, wide};
use file_explorer::menu::Own;
use file_explorer::popup::{Act, Archive, Menu, Row, Sub};
use file_explorer::programs::{self, Known, OPEN_WITH, Offer};
use file_explorer::rows::{Entry, Which};
use file_explorer::words::{
    self, archives as texts, bin, busy, common, controls, files, groups, keys, menus,
};

/// Opens and closes menus beside others when the mouse has rested for a moment, so that it can also go there slantwise.
pub const TIMER_BESIDE: usize = 30;
const BESIDE_AFTER: u32 = 200;
/// Entries that have just moved below the mouse are not clicked by mistake.
const MOVED: Duration = Duration::from_millis(350);
/// Windows has "Run as administrator" for these.
const PROGRAMS: [&str; 5] = ["exe", "bat", "cmd", "msc", "cpl"];

impl App {
    pub fn whole_window(&self) -> Rect {
        let frame = self.frame();
        Rect {
            w: frame.width,
            h: frame.height,
            ..Rect::default()
        }
    }

    /// Opens a menu at a place in the window.
    pub fn open_menu_at(&mut self, x: f32, y: f32, rows: Vec<Row>, by_key: bool) {
        self.hide_tip();
        let Some(r) = &self.renderer else { return };
        let words = r.menu_words(&rows);
        let mut menu = Menu::at(x, y, rows, words, self.whole_window());
        if by_key {
            menu.step(false);
        }
        self.controls.menu = Some(menu);
        self.controls.menu_moved = None;
        self.remember_about();
        self.appears(Fresh::Menu);
        self.picture_tip();
        self.redraw();
    }

    pub fn close_menu(&mut self) -> bool {
        if self.controls.menu.is_some() {
            self.goes(Fresh::Menu);
        }
        let open = self.controls.menu.take().is_some();
        if open {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_BESIDE) };
            self.controls.tip = None;
            self.menu_not_used();
            if let Some(r) = &mut self.renderer {
                r.menu_pictures.clear();
            }
            self.redraw();
        }
        open
    }

    /// Tells the tests on Windows what is in the open menus and where on the screen, as the title of a window that is never
    /// seen. Only when they ask for it.
    pub fn tell_menu(&mut self) {
        if !self.controls.menu_told.0 {
            return;
        }
        let (scale, mut corner) = (self.dpi() / 96.0, POINT::default());
        let _ = unsafe { ClientToScreen(self.hwnd, &mut corner) };
        let at = |v: f32, from: i32| from + (v * scale).round() as i32;
        let mut text = String::new();
        let mut next = self.controls.menu.as_ref();
        while let Some(menu) = next {
            let p = menu.place;
            let (x, y) = (at(p.x, corner.x), at(p.y, corner.y));
            let (w, h) = (at(p.w, 0), at(p.h, 0));
            text += &format!("menu\t{x}\t{y}\t{w}\t{h}\n");
            let shown = menu.shown();
            for (row, r) in menu.rows.iter().zip(menu.rows_at()) {
                let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                if let (Row::Number(_), Some(n)) = (row, &menu.number) {
                    let (x, y) = (at(x, corner.x), at(y, corner.y));
                    text += &format!("number\t{x}\t{y}\t{}\n", n.text());
                }
                if let Row::Entry { text: name, .. } = row
                    && shown.contains(x, y)
                {
                    let can = if row.act().is_some() { "can" } else { "off" };
                    let (x, y) = (at(x, corner.x), at(y, corner.y));
                    text += &format!("{can}\t{x}\t{y}\t{name}\n");
                }
            }
            next = menu.inner.as_ref().map(|i| &*i.1);
        }
        if self.controls.menu_told.1 == text {
            return;
        }
        let title = HSTRING::from(&text);
        self.controls.menu_told.1 = text;
        unsafe {
            if self.controls.menu_told.2.is_none() {
                let style = WINDOW_STYLE::default();
                let made = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    w!("STATIC"),
                    &title,
                    style,
                    0,
                    0,
                    0,
                    0,
                    Some(self.hwnd),
                    None,
                    None,
                    None,
                );
                self.controls.menu_told.2 = made.ok();
            }
            if let Some(window) = self.controls.menu_told.2 {
                let _ = SetWindowTextW(window, &title);
            }
        }
    }

    // Those beside others ---------------------------------------------------

    /// Opens the one of an entry, unless it is open.
    pub fn open_beside(&mut self, depth: usize, i: usize, by_key: bool) {
        let window = self.whole_window();
        let Some(menu) = self.menu_at(depth) else {
            return;
        };
        let Some(sub) = menu.rows.get(i).and_then(Row::sub) else {
            return;
        };
        if menu.inner.as_ref().is_none_or(|m| m.0 != sub) {
            let rows = self.rows_of(sub);
            let Some(r) = &self.renderer else { return };
            let words = r.menu_words(&rows);
            if let Some(menu) = self.menu_at_mut(depth) {
                menu.open(i, rows, words, window);
            }
        }
        if let Some(menu) = self.menu_at_mut(depth) {
            menu.chosen = Some(i);
            if by_key && let Some((_, inner)) = &mut menu.inner {
                inner.chosen = None;
                inner.step(false);
            }
        }
        self.hide_tip();
        self.redraw();
    }

    fn menu_at(&self, depth: usize) -> Option<&Menu> {
        self.controls.menu.as_ref()?.at_depth(depth)
    }

    fn menu_at_mut(&mut self, depth: usize) -> Option<&mut Menu> {
        self.controls.menu.as_mut()?.at_depth_mut(depth)
    }

    /// The mouse is on something else.
    pub fn menu_hovered(&mut self) {
        if self.controls.menu.is_none() {
            return;
        }
        if let Some(Hit::Entry(depth, i)) = self.hover {
            if let Some(menu) = self.menu_at_mut(depth) {
                menu.chosen = Some(i);
            }
            // Nothing is chosen any more in those further in, where the mouse was before.
            if let Some(inner) = self.menu_at_mut(depth + 1) {
                inner.chosen = None;
            }
            unsafe { SetTimer(Some(self.hwnd), TIMER_BESIDE, BESIDE_AFTER, None) };
        } else if let Some(menu) = &mut self.controls.menu {
            let deepest = menu.depth();
            if let Some(menu) = menu.at_depth_mut(deepest) {
                menu.chosen = None;
            }
        }
    }

    /// It has rested there for a moment.
    pub fn menu_rests(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_BESIDE) };
        let Some(Hit::Entry(depth, i)) = self.hover else {
            return;
        };
        let Some(menu) = self.menu_at_mut(depth) else {
            return;
        };
        match menu.rows.get(i).and_then(Row::sub) {
            Some(_) => self.open_beside(depth, i, false),
            None => {
                if menu.inner.take().is_some() {
                    self.redraw();
                }
            }
        }
    }

    /// The wheel turned over a menu, which is higher than the window. Returns whether it was over one.
    pub fn menu_wheel(&mut self, x: f32, y: f32, distance: f32) -> bool {
        let Some(menu) = &mut self.controls.menu else {
            return false;
        };
        let Some((depth, _)) = menu.find(x, y) else {
            return false;
        };
        if let Some(menu) = menu.at_depth_mut(depth) {
            menu.inner = None;
            menu.scroll_by(distance);
        }
        self.hover = self.hit(x, y);
        self.menu_hovered();
        self.redraw();
        true
    }

    /// Whether a click on an entry counts. It does not when the entries have moved in this moment.
    pub fn entry_holds(&self) -> bool {
        let moved = self.controls.menu_moved;
        moved.is_none_or(|since| since.elapsed() > MOVED)
    }

    /// The words of an entry of which only the picture is shown.
    pub fn picture_words(&self, depth: usize, i: usize) -> Option<(String, &'static str)> {
        match self.menu_at(depth)?.rows.get(i)? {
            Row::Entry {
                small: true,
                text,
                key,
                ..
            } => Some((text.clone(), key)),
            _ => None,
        }
    }

    pub fn place_of_entry(&self, depth: usize, i: usize) -> Option<Rect> {
        let menu = self.menu_at(depth)?;
        (i < menu.rows.len()).then(|| menu.row(i))
    }

    /// With the keys, the words of a picture are shown at once.
    fn picture_tip(&mut self) {
        let chosen = self.controls.menu.as_ref().filter(|m| m.inner.is_none());
        let hit = chosen.and_then(|m| m.chosen).map(|i| Hit::Entry(0, i));
        self.controls.tip = None;
        if let Some(hit) = hit {
            self.tip_of(hit);
        }
    }

    // Keys ------------------------------------------------------------------

    pub fn menu_keys(&mut self, key: VIRTUAL_KEY) {
        if self.number_key(key) {
            return;
        }
        let Some(top) = &mut self.controls.menu else {
            return;
        };
        let (of, depth) = (top.of, top.depth());
        let Some(menu) = top.at_depth_mut(depth) else {
            return;
        };
        match key {
            VK_UP => menu.step(true),
            VK_DOWN | VK_TAB => menu.step(false),
            VK_HOME | VK_END => {
                menu.chosen = None;
                menu.step(key == VK_END);
            }
            VK_RETURN | VK_SPACE if self.repeated => return,
            VK_RETURN | VK_SPACE => {
                if let Some(i) = menu.chosen.filter(|&i| menu.rows[i].sub().is_some()) {
                    return self.open_beside(depth, i, true);
                }
                // The menu of the sidebar is about what the keys are at.
                if of.is_some() {
                    self.controls.focus = None;
                }
                return self.use_entry(depth);
            }
            VK_LEFT | VK_RIGHT if menu.step_beside(key == VK_LEFT) => {}
            VK_RIGHT if menu.chosen.is_some_and(|i| menu.rows[i].sub().is_some()) => {
                let i = menu.chosen.unwrap_or_default();
                return self.open_beside(depth, i, true);
            }
            VK_LEFT | VK_ESCAPE if depth > 0 => {
                if let Some(outer) = top.at_depth_mut(depth - 1) {
                    outer.inner = None;
                }
            }
            VK_LEFT | VK_RIGHT => {
                if let Some(of) = of {
                    self.close_menu();
                    self.controls.focus = Some(Hit::Tool(of));
                    self.step_focus(key == VK_LEFT);
                }
            }
            VK_ESCAPE => {
                self.close_menu();
            }
            VIRTUAL_KEY(letter @ (0x30..=0x39 | 0x41..=0x5A)) => {
                menu.step_to(letter as u8 as char);
            }
            _ => return,
        }
        self.picture_tip();
        self.redraw();
    }

    // What is in the right-click menus --------------------------------------

    /// Opens ours for what was asked, at a place on the screen. `None` is for an empty place that no program knows.
    pub fn open_right_click(&mut self, at: POINT, by_key: bool) {
        let mut p = at;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        // Someone may have installed it just now.
        archives::ask_seven(self.post.clone());
        let rows = match &self.menus.asked {
            Some(asked) if asked.inside.is_none() => self.item_rows(asked),
            _ => self.place_rows(),
        };
        self.open_menu_at(x, y, rows, by_key);
    }

    fn item_rows(&self, asked: &Asked) -> Vec<Row> {
        if !asked.deleted.is_empty() {
            let own = |own, text: &'static str, key| Row::new(Act::Own(own), text, key);
            return vec![
                own(Own::Restore, bin::RESTORE.now(), ""),
                Row::Line,
                own(Own::Cut, common::CUT.now(), "Ctrl+X"),
                own(Own::Delete, files::DESTROY.now(), keys::DELETE.now()),
            ];
        }
        let items = &asked.items;
        let one = items.len() == 1;
        let folder = one && items[0].folder;
        let file = one && !items[0].folder;
        let in_folder = matches!(asked.here, Location::Folder(_));
        let below = asked.below || !in_folder;
        let files = items.iter().all(|i| !i.folder);
        let own = |own, text: &'static str, key| Row::new(Act::Own(own), text, key);
        let share = Row::new(Act::Known(Known::Share), menus::SHARE.now(), "");
        let mut rows = vec![
            own(Own::Cut, common::CUT.now(), "Ctrl+X").only_if(in_folder),
            own(Own::Copy, common::COPY.now(), "Ctrl+C"),
            own(Own::Rename, common::RENAME.now(), "F2").only_if(in_folder && one),
            share.only_if(files),
            own(Own::Delete, common::DELETE.now(), keys::DELETE.now()).only_if(in_folder),
        ];
        rows = rows.into_iter().map(Row::as_picture).collect();
        rows.push(Row::Line);
        let end = items[0].path.extension().unwrap_or_default();
        let end = end.to_string_lossy().to_lowercase();
        let admin =
            asked.known.contains(&Known::Admin) || !asked.made && PROGRAMS.contains(&end.as_str());
        // Drives have no folder that they are in.
        let on_drive = items.iter().all(|i| i.path.parent().is_some());
        let sub = |sub, text: words::Text| Row::new(Act::Sub(sub), text.now(), "");
        let plain = |act, text: words::Text| Row::new(act, text.now(), "");
        let which = match items.iter().all(|i| i.folder) {
            true => Which::Folders,
            false => Which::Files,
        };
        rows.extend(self.arranged(which, |entry| {
            let row = match entry {
                Entry::Open => own(Own::Open, common::OPEN.now(), keys::ENTER.now()),
                Entry::OpenTab if folder => plain(Act::OpenTab, menus::OPEN_TAB),
                Entry::OpenOther if folder => plain(Act::OpenOther, menus::OPEN_OTHER),
                Entry::OpenWith if file => sub(Sub::OpenWith, menus::OPEN_WITH),
                Entry::Admin if file && admin => plain(Act::Known(Known::Admin), menus::ADMIN),
                Entry::Eject if asked.known.contains(&Known::Eject) => {
                    plain(Act::Known(Known::Eject), menus::EJECT)
                }
                Entry::ShowIn if one && below && on_drive => plain(Act::ShowIn, menus::SHOW_IN),
                Entry::Paste if folder => {
                    own(Own::Paste, common::PASTE.now(), "").only_if(self.controls.can_paste)
                }
                Entry::CopyPath => {
                    let text = menus::COPY_PATH.now();
                    Row::new(Act::CopyPath, text, keys::COPY_PATH.now())
                }
                Entry::Pin if one => {
                    let path = wide(items[0].path.as_os_str());
                    let text = match favourites::contains(&self.sidebar.favourites, &path) {
                        true => controls::UNPIN,
                        false => controls::PIN,
                    };
                    Row::new(Act::Pin, text.now(), "Ctrl+D")
                }
                Entry::Enclose if in_folder && on_drive && !asked.below => {
                    Row::new(Act::Enclose, menus::ENCLOSE.now(), "F7")
                }
                Entry::Archive if in_folder && on_drive => match archives::are_archives(items) {
                    true => sub(Sub::Unpack, texts::EXTRACT),
                    false => sub(Sub::Pack, texts::COMPRESS_TO),
                },
                _ => return self.last_rows(asked, entry),
            };
            vec![row]
        }));
        rows
    }

    /// Puts the rows in the order that the person has chosen, with lines between the groups. `rows` gives those of an entry, or
    /// none when it is not for this.
    fn arranged(&self, which: Which, rows: impl Fn(Entry) -> Vec<Row>) -> Vec<Row> {
        let (mut out, mut last) = (Vec::new(), None);
        for (entry, group) in self.choices.menus.of(which).grouped() {
            let some = rows(entry);
            if some.is_empty() {
                continue;
            }
            if last.is_some_and(|l| l != group) {
                out.push(Row::Line);
            }
            last = Some(group);
            out.extend(some);
        }
        out
    }

    /// Ways to compress, or where to extract to.
    fn archive_rows(&self, sub: Sub) -> Vec<Row> {
        let row = |what, text: &str| Row::new(Act::Archive(what), text, "");
        let mut rows = Vec::new();
        let more = if sub == Sub::Pack {
            for kind in KINDS {
                let text = match kind {
                    Kind::Zip => texts::ZIP,
                    Kind::SevenZip if !self.archives.seven => continue,
                    Kind::SevenZip => texts::SEVEN,
                    Kind::Tar => texts::TAR,
                };
                rows.push(row(Archive::Pack(kind), text.now()));
            }
            Archive::PackMore
        } else {
            let items = self.menus.asked.as_ref().map_or(&[][..], |a| &a.items);
            let own = match items {
                [one] => {
                    let name = one.path.file_name().unwrap_or_default().to_string_lossy();
                    texts::OWN.with(short(archive::base(&name)))
                }
                _ => texts::EACH.now().into(),
            };
            rows.push(row(Archive::Here, texts::HERE.now()));
            rows.push(row(Archive::Own, &own));
            Archive::UnpackMore
        };
        rows.push(Row::Line);
        rows.push(row(more, texts::MORE.now()));
        rows
    }

    /// Of what is in the menus for files and for the empty place: what other programs have, and what is at the end.
    fn last_rows(&self, asked: &Asked, entry: Entry) -> Vec<Row> {
        let all = asked.items.len();
        let hides = |some: &[Item], hide, [alone, one, more]: [words::Text; 3]| {
            let text = match some.len() {
                0 => return Vec::new(),
                n if n == all => alone.now().into(),
                1 => one.now().into(),
                n => more.with(format::grouped(n)),
            };
            vec![Row::new(Act::Hide(hide), text, "")]
        };
        match entry {
            Entry::Programs => {
                let programs = &self.choices.programs;
                let (direct, _) = programs::sorted(programs, &asked.offers, &asked.file());
                let mut rows = Vec::new();
                if !direct.is_empty() {
                    rows.push(Row::Title(menus::FROM_OTHERS.now().into()));
                    rows.extend(direct.iter().map(|&i| offer_row(&asked.offers[i])));
                }
                let more = Act::Sub(Sub::Programs);
                rows.push(Row::new(more, menus::MORE_PROGRAMS.now(), ""));
                rows
            }
            Entry::Unblock if !asked.marked.is_empty() => {
                let text = match (all, asked.marked.len()) {
                    (1, _) => menus::UNBLOCK.now().into(),
                    (_, 1) => menus::UNBLOCK_ONE.now().into(),
                    (_, n) => menus::UNBLOCK_MORE.with(format::grouped(n)),
                };
                vec![Row::new(Act::Unblock, text, "")]
            }
            Entry::Hide => {
                let texts = [menus::HIDE, menus::HIDE_ONE, menus::HIDE_MORE];
                hides(&asked.can_hide, true, texts)
            }
            Entry::ShowAgain => {
                let texts = [menus::SHOW_AGAIN, menus::SHOW_ONE, menus::SHOW_MORE];
                hides(&asked.can_show, false, texts)
            }
            // Drives have no folder that they are in.
            Entry::WhoUses if all > 0 && asked.items.iter().all(|i| i.path.parent().is_some()) => {
                let who = if all == 1 { busy::WHO } else { busy::WHO_MANY };
                vec![Row::new(Act::WhoUses, who.now(), "")]
            }
            Entry::Properties => {
                let can = !asked.made || asked.known.contains(&Known::Properties);
                let (act, key) = (Act::Known(Known::Properties), keys::PROPERTIES.now());
                vec![Row::new(act, menus::PROPERTIES.now(), key).only_if(can)]
            }
            Entry::Whole => vec![Row::new(Act::Whole, menus::WHOLE.now(), "")],
            _ => Vec::new(),
        }
    }

    /// For the empty place in a folder, and in results.
    fn place_rows(&self) -> Vec<Row> {
        let pane = self.tabs.now.pane();
        let list = pane.view.grid.list;
        let some = !pane.view.items.is_empty();
        let asked = self.menus.asked.as_ref();
        let plain = |act, text: words::Text| Row::new(act, text.now(), "");
        self.arranged(Which::Place, |entry| {
            let row = match entry {
                Entry::New if asked.is_some() => plain(Act::Sub(Sub::New), controls::NEW),
                Entry::Paste if asked.is_some() => {
                    let paste = Row::new(Act::Own(Own::Paste), common::PASTE.now(), "Ctrl+V");
                    paste.only_if(self.controls.can_paste)
                }
                Entry::Undo if asked.is_some() => {
                    let undo = Row::new(Act::Own(Own::Undo), common::UNDO.now(), "Ctrl+Z");
                    undo.only_if(self.works.can_undo())
                }
                Entry::Sort => plain(Act::Sub(Sub::Sort), menus::ORDER_BY),
                Entry::Group => plain(Act::Sub(Sub::Group), groups::GROUP_BY),
                Entry::Grid => plain(Act::View(false), common::GRID).checked(!list),
                Entry::List => plain(Act::View(true), common::LIST).checked(list),
                Entry::LikeAll => plain(Act::LikeAll, controls::LIKE_ALL).only_if(self.has_own()),
                Entry::SelectAll => {
                    Row::new(Act::SelectAll, controls::SELECT_ALL.now(), "Ctrl+A").only_if(some)
                }
                Entry::Refresh => Row::new(Act::Refresh, common::REFRESH.now(), "F5"),
                Entry::EmptyBin if *pane.here() == Location::Bin => {
                    let some = self.sidebar.bin.is_none_or(|b| b.items > 0);
                    plain(Act::EmptyBin, controls::EMPTY_BIN).only_if(some)
                }
                _ => return asked.map_or(Vec::new(), |a| self.last_rows(a, entry)),
            };
            vec![row]
        })
    }

    fn rows_of(&mut self, sub: Sub) -> Vec<Row> {
        match sub {
            Sub::Sort => return self.sort_rows(),
            Sub::Group => return self.group_rows(),
            Sub::Columns => return self.column_rows(None),
            Sub::Pack | Sub::Unpack => return self.archive_rows(sub),
            Sub::New => return self.new_rows(Act::Own(Own::NewFolder)),
            Sub::OpenWith | Sub::Programs | Sub::Theirs(_) => {}
        }
        let number = match sub {
            Sub::OpenWith => Some(OPEN_WITH),
            Sub::Theirs(number) => Some(number),
            _ => None,
        };
        // It is asked for when it is opened, since some take their time.
        if let Some(number) = number {
            self.menu_asks(number);
        }
        let mut rows = Vec::new();
        let Some(asked) = &self.menus.asked else {
            return rows;
        };
        let list = match number {
            Some(number) => asked.inner.iter().find(|i| i.0 == number).map(|i| &i.1),
            None => asked.made.then_some(&asked.offers),
        };
        let say = |text: &'static str| Row::new(Act::Whole, text, "").only_if(false);
        let theirs = match list {
            None => vec![say(menus::ASKING.now())],
            Some(list) => {
                let shown = match sub {
                    Sub::Programs => {
                        programs::sorted(&self.choices.programs, list, &asked.file()).1
                    }
                    // Lines at the ends are left out here too.
                    _ => programs::sorted(&[], list, "").1,
                };
                shown.into_iter().map(|i| offer_row(&list[i])).collect()
            }
        };
        if !rows.is_empty() && !theirs.is_empty() {
            rows.push(Row::Line);
        }
        let none = theirs.is_empty() && rows.is_empty();
        rows.extend(theirs);
        match sub {
            Sub::OpenWith => {
                if !none {
                    rows.push(Row::Line);
                }
                let other = menus::OTHER_PROGRAM.now();
                rows.push(Row::new(Act::Known(Known::OpenWith), other, ""));
            }
            Sub::Programs => {
                if none {
                    rows.push(say(menus::NONE.now()));
                }
                rows.push(Row::Line);
                rows.push(Row::new(Act::Programs, menus::CHOOSE.now(), ""));
            }
            _ if none => rows.push(say(menus::NONE.now())),
            _ => {}
        }
        rows
    }

    /// Something has come for the open menu.
    pub fn renew_menu(&mut self) {
        // The menus of buttons, and the one for the size, wait for nothing. Nor do those of the sidebar, a tab or the path, which have no
        // number: they would become a menu for files.
        let waits = |a: &super::menu::Asked| !a.shown && a.ticket != 0;
        if !self.menus.asked.as_ref().is_some_and(waits) {
            return;
        }
        let window = self.whole_window();
        // The keys may have chosen something since the mouse moved. Then a mouse that rests must not choose.
        let by_mouse = match self.hover {
            Some(Hit::Entry(depth, i)) => self.menu_at(depth).is_some_and(|m| m.chosen == Some(i)),
            _ => false,
        };
        let mut changed = false;
        for depth in 0.. {
            let Some(menu) = self.menu_at(depth) else {
                break;
            };
            let sub = match depth {
                0 => None,
                _ => self
                    .menu_at(depth - 1)
                    .and_then(|m| Some(m.inner.as_ref()?.0)),
            };
            let (before, was) = (menu.rows.clone(), menu.rows_at());
            let rows = match (sub, &self.menus.asked) {
                (Some(sub), _) => self.rows_of(sub),
                (None, Some(asked)) if asked.inside.is_none() => self.item_rows(asked),
                (None, _) => self.place_rows(),
            };
            if rows == before {
                continue;
            }
            let Some(r) = &self.renderer else { return };
            let words = r.menu_words(&rows);
            let Some(menu) = self.menu_at_mut(depth) else {
                return;
            };
            menu.renew(rows, words, window);
            changed = true;
            // Only what lies somewhere else now can be taken for something else.
            let now = menu.rows_at();
            let stays = |i: usize| now.get(i) == was.get(i) && menu.rows.get(i) == before.get(i);
            if !(0..before.len()).all(stays) {
                self.controls.menu_moved = Some(Instant::now());
            }
        }
        if !changed {
            // A picture may have come.
            return self.redraw();
        }
        let (x, y) = self.mouse;
        if matches!(self.hover, Some(Hit::Entry(..) | Hit::Menu)) {
            self.hover = self.hit(x, y);
            if by_mouse {
                self.menu_hovered();
            }
        }
        self.redraw();
    }

    // Doing it --------------------------------------------------------------

    /// What a right-click menu was asked for. It is about that and nothing else, whatever is selected by now.
    pub fn use_fixed(&mut self, act: Act, asked: Asked) {
        let shift = super::held(VK_SHIFT);
        let ticket = asked.ticket;
        match act {
            Act::Own(own) => {
                self.menus.asked = Some(asked);
                self.menu_does(ticket, own, shift);
            }
            Act::NewFile(number) => {
                self.works.pressed += 1;
                if let Some(folder) = asked.inside {
                    self.new_file(folder, number);
                }
            }
            Act::OpenPlace => self.go_to(asked.place()),
            Act::OpenTab => {
                if let Some(place) = asked.place() {
                    self.new_tab(self.tabs.at() + 1, Visit::new(place));
                }
            }
            Act::OpenOther => {
                if let Some(place) = asked.place() {
                    self.open_other(Visit::new(place));
                }
            }
            Act::ShowIn => {
                let path = asked.items.first().map(|i| &i.path);
                if let Some((path, folder)) = path.and_then(|p| Some((p, p.parent()?))) {
                    let name = wide(path.as_os_str());
                    self.go(Visit {
                        selected: Some(last_part(&name).to_vec()),
                        ..Visit::new(Location::Folder(folder.to_path_buf()))
                    });
                }
            }
            Act::Archive(what) => {
                self.works.pressed += 1;
                let (items, pane) = (asked.items, asked.pane);
                match what {
                    Archive::Pack(kind) => self.pack_there(items, kind, pane),
                    Archive::Here => self.unpack_there(items, false, false, pane),
                    Archive::Own => self.unpack_there(items, true, false, pane),
                    Archive::PackMore => self.pack_form(items, pane),
                    Archive::UnpackMore => self.unpack_form(items, pane),
                }
            }
            Act::CopyPath => self.copy_paths(asked.paths()),
            Act::Enclose => {
                self.works.pressed += 1;
                self.enclose(asked.items);
            }
            Act::Unblock => {
                self.start(Task::Unblock(asked.marked));
            }
            Act::Hide(hide) => {
                let items = if hide { asked.can_hide } else { asked.can_show };
                self.start(Task::Hide(items, hide));
            }
            Act::WhoUses => self.who_uses(super::busy::paths(&asked.items)),
            Act::Pin => {
                if let Some(item) = asked.items.first() {
                    self.toggle_favourite(wide(item.path.as_os_str()), item.folder);
                }
            }
            Act::Known(Known::Share) => self.share(asked),
            Act::Theirs(_) | Act::Known(_) | Act::Whole => self.menu_runs(act, asked, shift),
            _ => {}
        }
    }

    /// Shows a place in the other pane, and makes one if there is none. The keys stay where they are.
    fn open_other(&mut self, visit: Visit) {
        let from = self.tabs.now.active;
        let other = if self.tabs.now.panes.len() == 1 {
            self.switch_dual();
            self.tabs.now.active
        } else {
            1 - from
        };
        self.go_in(other, visit);
        self.activate(1 - other);
    }

    /// Each on a line of its own, and in quotation marks as Windows does it, so that spaces do no harm.
    pub fn copy_paths(&mut self, paths: Vec<PathBuf>) {
        let mut text = Vec::new();
        for path in &paths {
            if !text.is_empty() {
                text.extend("\r\n".encode_utf16());
            }
            text.push(b'"' as u16);
            text.extend(wide(path.as_os_str()));
            text.push(b'"' as u16);
        }
        if !text.is_empty() {
            self.copy_text(&text);
        }
    }

    /// The same as Enter, for the items that the menu was opened on.
    pub fn open_items(&mut self, items: Vec<Item>, still_here: bool, pane: u64) {
        match items.as_slice() {
            [one] if one.folder => {
                if still_here {
                    self.go(Visit::new(Location::Folder(one.path.clone())));
                }
            }
            [one] => shell::open(one.path.clone(), self.post.clone(), pane),
            _ if still_here && self.chosen() == items => {
                self.open_several();
            }
            _ => self.has_changed(),
        }
    }

    // Tabs and the path -----------------------------------------------------

    /// The right button went up on something above the files. Returns whether there is a menu for it.
    pub fn bar_menu(&mut self, hit: Hit, x: f32, y: f32) -> bool {
        use file_explorer::tabs::Part;
        let rows = match hit {
            Hit::Title(Part::Tab(i) | Part::Cross(i)) => {
                let more = self.tabs.len() > 1;
                vec![
                    Row::new(Act::NewTab, controls::NEW_TAB.now(), "Ctrl+T"),
                    Row::Line,
                    Row::new(Act::CloseTab(i), controls::CLOSE_TAB.now(), "Ctrl+W"),
                    Row::new(Act::CloseOthers(i), menus::CLOSE_OTHERS.now(), "").only_if(more),
                ]
            }
            Hit::Part(_) | Hit::Path => {
                let here = || Some(self.tabs.now.pane().here().clone());
                let place = self.place_of(hit).or_else(here);
                let rows = self.place_only(place, None);
                match hit {
                    Hit::Path => rows.into_iter().filter(|r| *r != open_place()).collect(),
                    _ => rows,
                }
            }
            Hit::Pane(p, On::Column(column) | On::Line(column)) => {
                self.activate(p);
                self.column_rows(Some(column))
            }
            _ => return false,
        };
        self.open_menu_at(x, y, rows, false);
        true
    }

    /// Makes the menu be about a place that is not among the files, and returns the rows for it.
    pub fn place_only(&mut self, place: Option<Location>, item: Option<Item>) -> Vec<Row> {
        let mut rows = Vec::new();
        if place.is_some() {
            rows.extend([
                open_place(),
                Row::new(Act::OpenTab, menus::OPEN_TAB.now(), ""),
                Row::new(Act::OpenOther, menus::OPEN_OTHER.now(), ""),
            ]);
        }
        if item.is_some() || matches!(place, Some(Location::Folder(_))) {
            rows.push(Row::new(Act::CopyPath, menus::COPY_PATH.now(), ""));
        }
        self.menus.asked = Some(Asked::about(place, item));
        rows
    }
}

/// A name that does not make the menu wider than the others do.
fn short(name: &str) -> String {
    const MOST: usize = 28;
    match name.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", name[..at].trim_end()),
        None => name.into(),
    }
}

fn open_place() -> Row {
    Row::new(Act::OpenPlace, common::OPEN.now(), "")
}

fn offer_row(offer: &Offer) -> Row {
    if offer.is_line() {
        return Row::Line;
    }
    let act = match offer.menu {
        true => Act::Sub(Sub::Theirs(offer.number)),
        false => Act::Theirs(offer.number),
    };
    let row = Row::new(act, offer.title.clone(), "").only_if(!offer.grey);
    if offer.ticked { row.checked(true) } else { row }
}
