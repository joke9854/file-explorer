//! "More options" for compressing and extracting, over the rest of the window. While one is there, keys and clicks are only
//! for it.

use std::path::PathBuf;

use windows::Win32::Foundation::{LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::archives::{Wish, label, problem};
use super::controls::Fresh;
use super::files::Item;
use super::render::Hit;
use super::{App, field_key, held};
use file_explorer::archive::{KINDS, Kind, LEVELS, Level};
use file_explorer::field::Field;
use file_explorer::form::{Ask, Form, Key, Line, Part, What};
use file_explorer::settings::Control;
use file_explorer::words::{Text, archives as texts, common};

/// A form that is on screen, and what it is about.
pub struct Open {
    pub form: Form,
    items: Vec<Item>,
    /// The pane it was asked for in.
    pane: u64,
    about: About,
}

enum About {
    /// The kinds that can be chosen.
    Pack(Vec<Kind>),
    /// The folders that can be chosen, after the one that the archive is in.
    Unpack(Vec<PathBuf>),
}

fn picker(words: Vec<String>) -> Control {
    Control::Picker { words, on: 0 }
}

fn said(kind: Kind) -> (Text, Text) {
    match kind {
        Kind::Zip => (texts::ZIP, texts::ZIP_ABOUT),
        Kind::SevenZip => (texts::SEVEN, texts::SEVEN_ABOUT),
        Kind::Tar => (texts::TAR, texts::TAR_ABOUT),
    }
}

impl Open {
    fn kind(&self) -> Kind {
        match &self.about {
            About::Pack(kinds) => kinds[self.form.chosen(What::Format)],
            About::Unpack(_) => Kind::Zip,
        }
    }

    fn level(&self) -> Level {
        LEVELS[self.form.chosen(What::Strength)]
    }

    /// Puts what depends on the choices in order.
    fn follow(&mut self) {
        let kind = self.kind();
        if let About::Unpack(_) = self.about {
            return;
        }
        if let Some(line) = self.form.line(What::Format) {
            line.note = said(kind).1.now().into();
        }
        let level = self.level();
        if let Some(line) = self.form.line(What::Strength) {
            line.usable = kind != Kind::Tar;
            line.note = match line.usable && level != Level::Fastest {
                true => texts::LONGER.now().into(),
                false => String::new(),
            };
        }
        let title = self.title();
        self.form.problem = problem(&title, kind);
        if let Some((_, end)) = &mut self.form.field {
            *end = kind.ending().into();
        }
    }

    /// The name without its ending, which may have been typed as well.
    fn title(&self) -> Vec<u16> {
        let Some((field, _)) = &self.form.field else {
            return Vec::new();
        };
        let text = String::from_utf16_lossy(field.text());
        let end = self.kind().ending();
        let at = text.len().saturating_sub(end.len());
        match text.get(at..) {
            Some(last) if at > 0 && last.eq_ignore_ascii_case(end) => {
                text[..at].encode_utf16().collect()
            }
            _ => field.text().to_vec(),
        }
    }
}

impl App {
    pub fn pack_form(&mut self, items: Vec<Item>, pane: u64) {
        if !items.first().is_some_and(|i| i.path.parent().is_some()) {
            return self.notify(texts::NOT_ON_DRIVES.now());
        }
        let seven = self.archives.seven;
        let kinds: Vec<Kind> = KINDS
            .into_iter()
            .filter(|&k| seven || k != Kind::SevenZip)
            .collect();
        let formats = kinds.iter().map(|&k| said(k).0.now().into()).collect();
        let levels = [texts::FASTEST, texts::NORMAL, texts::SMALLEST];
        let levels = levels.map(|l| l.now().into()).to_vec();
        let typed = Control::Button {
            word: String::new(),
            usable: true,
        };
        let lines = vec![
            Line::new(What::Name, common::NAME.now(), typed),
            Line::new(What::Format, texts::FORMAT.now(), picker(formats)),
            Line::new(What::Strength, texts::STRENGTH.now(), picker(levels)),
        ];
        let title = texts::COMPRESS_WHAT.with(label(&items));
        let buttons = [texts::COMPRESS.now(), common::CANCEL.now()];
        let mut form = Form::new(title, lines, buttons);
        let name = App::archive_title(&items);
        let mut field = Field::new(name.encode_utf16().collect());
        field.select_all();
        form.field = Some((field, String::new()));
        self.open_form(Open {
            form,
            items,
            pane,
            about: About::Pack(kinds),
        });
    }

    pub fn unpack_form(&mut self, items: Vec<Item>, pane: u64) {
        let (mut names, mut folders) = (vec![texts::THIS_FOLDER.now().to_owned()], Vec::new());
        for place in &self.sidebar.places {
            if self.sidebar.own.as_ref() != Some(&place.path) {
                names.push(place.name.clone());
                folders.push(place.path.clone());
            }
        }
        let lines = vec![
            Line::new(What::To, texts::EXTRACT_TO.now(), picker(names)),
            Line::new(What::Own, texts::IN_FOLDER.now(), Control::Switch(true)),
            Line::new(What::Show, texts::AFTERWARDS.now(), Control::Switch(true)),
        ];
        let title = texts::EXTRACT_WHAT.with(label(&items));
        let buttons = [texts::EXTRACT.now(), common::CANCEL.now()];
        self.open_form(Open {
            form: Form::new(title, lines, buttons),
            items,
            pane,
            about: About::Unpack(folders),
        });
    }

    fn open_form(&mut self, mut open: Open) {
        self.hide_tip();
        self.close_menu();
        self.stop_asking();
        self.notice_ends();
        open.follow();
        self.form = Some(open);
        self.set_hover(None);
        self.appears(Fresh::Question);
        self.form_used();
    }

    /// The caret stays visible while it is being used.
    fn form_used(&mut self) {
        if let Some(open) = &mut self.form {
            open.form.caret = true;
            self.blink();
        }
        self.redraw();
    }

    /// The name was changed.
    pub fn form_typed(&mut self) {
        if let Some(open) = &mut self.form {
            open.follow();
        }
        self.form_used();
    }

    /// The name, while the keys are for it.
    pub fn form_field(&mut self) -> Option<&mut Field> {
        let form = &mut self.form.as_mut()?.form;
        let typing = form.typing();
        form.field.as_mut().filter(|_| typing).map(|f| &mut f.0)
    }

    fn form_asks(&mut self, ask: Ask) {
        match ask {
            Ask::Nothing => {}
            Ask::Changed(_) => {
                if let Some(open) = &mut self.form {
                    open.follow();
                }
            }
            Ask::Over(yes) => {
                self.goes(Fresh::Question);
                if let Some(open) = self.form.take().filter(|_| yes) {
                    self.form_done(open);
                }
            }
        }
        self.form_used();
    }

    fn form_done(&mut self, open: Open) {
        let (pane, kind, level) = (open.pane, open.kind(), open.level());
        match &open.about {
            About::Pack(_) => {
                let title = String::from_utf16_lossy(&open.title());
                let Some(to) = open.items.first().and_then(|i| i.path.parent()) else {
                    return;
                };
                let wish = Wish::Pack {
                    to: to.to_path_buf(),
                    items: open.items,
                    title,
                    kind,
                    level,
                };
                self.archive(wish, pane);
            }
            About::Unpack(folders) => {
                let on = |what| open.form.chosen(what) > 0;
                let (own, show) = (on(What::Own), on(What::Show));
                let to = open.form.chosen(What::To).checked_sub(1);
                match to.and_then(|n| folders.get(n)) {
                    None => self.unpack_there(open.items, own, show, pane),
                    Some(to) => {
                        let wish = Wish::Unpack {
                            to: to.clone(),
                            archives: open.items,
                            own,
                            show,
                        };
                        self.archive(wish, pane);
                    }
                }
            }
        }
    }

    /// Takes what is typed and pressed while there is a form. `None` leaves it to the rest of the window.
    pub fn form_input(&mut self, msg: u32, wp: WPARAM) -> Option<LRESULT> {
        self.form.as_ref()?;
        let key = VIRTUAL_KEY(wp.0 as u16);
        match msg {
            WM_KEYDOWN => self.form_key(key),
            WM_SYSKEYDOWN if matches!(key, VK_UP | VK_DOWN) => self.form_pressed(Key::Open),
            // Closing the window and its menu are for Windows.
            WM_SYSKEYDOWN if matches!(key, VK_F4 | VK_SPACE | VK_MENU) => return None,
            WM_CHAR => {
                let c = wp.0 as u16;
                if c >= 0x20
                    && c != 0x7F
                    && let Some(field) = self.form_field()
                {
                    field.insert(&[c]);
                    self.form_typed();
                }
            }
            WM_SYSKEYDOWN | WM_CONTEXTMENU | WM_MOUSEWHEEL => {}
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP
            | WM_XBUTTONDOWN | WM_XBUTTONUP => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn form_key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = held(VK_CONTROL);
        if ctrl && matches!(key, VK_C | VK_X | VK_V) && self.form_field().is_some() {
            self.text_key(key);
            return;
        }
        let key = match key {
            VK_ESCAPE => Key::Escape,
            VK_RETURN if self.repeated => return,
            VK_RETURN => Key::Enter,
            VK_TAB if held(VK_SHIFT) => Key::TabBack,
            VK_TAB => Key::Tab,
            VK_F4 => Key::Open,
            _ => {
                if let Some(field) = self.form_field() {
                    let before = field.text().to_vec();
                    if field_key(field, key, ctrl) {
                        match field.text() == before {
                            true => self.form_used(),
                            false => self.form_typed(),
                        }
                    }
                    return;
                }
                match key {
                    VK_SPACE if self.repeated => return,
                    VK_SPACE => Key::Space,
                    VK_UP | VK_LEFT => Key::Up,
                    VK_DOWN | VK_RIGHT => Key::Down,
                    _ => return,
                }
            }
        };
        self.form_pressed(key);
    }

    fn form_pressed(&mut self, key: Key) {
        let Some(open) = &mut self.form else { return };
        let was = open.form.focus;
        let ask = open.form.key(key);
        if open.form.focus != was
            && open.form.typing()
            && let Some((field, _)) = &mut open.form.field
        {
            field.select_all();
        }
        self.controls.keys = true;
        self.form_asks(ask);
    }

    /// What of the form is at a place. Everything beside it does nothing.
    pub fn hit_form(&self, x: f32, y: f32) -> Option<Hit> {
        self.form.as_ref().map(|f| Hit::Form(f.form.hit(x, y)))
    }

    /// The mouse went down in it. Returns whether that was in the name, which follows the mouse then.
    pub fn form_down(&mut self, part: Part, x: f32) -> bool {
        let Some(open) = &mut self.form else {
            return false;
        };
        if !open.form.is_name(part) {
            return false;
        }
        open.form.press(part);
        open.form.selecting = true;
        self.form_mouse(x, held(VK_SHIFT));
        true
    }

    pub fn over_form_name(&self, part: Part) -> bool {
        self.form.as_ref().is_some_and(|f| f.form.is_name(part))
    }

    /// Puts the caret to where the mouse is.
    pub fn form_mouse(&mut self, x: f32, select: bool) {
        if let (Some(open), Some(r)) = (&mut self.form, &self.renderer)
            && let Some((field, _)) = &mut open.form.field
        {
            let at = r.form_field_hit(open.form.placed[0].control, field, x);
            field.place(at, select);
        }
        self.form_used();
    }

    pub fn form_click(&mut self, part: Part) {
        if let Some(open) = &mut self.form {
            let ask = open.form.press(part);
            self.form_asks(ask);
        }
    }

    /// Finds the places of everything in the form, before it is drawn.
    pub fn arrange_form(&mut self) {
        let size = self.frame();
        if let (Some(open), Some(r)) = (&mut self.form, &self.renderer) {
            r.arrange_form(&mut open.form, (size.width, size.height));
        }
    }
}
