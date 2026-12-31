//! Questions in the window. So far there is one: whether all folders inside this one shall show as it does. While a
//! question is on screen, keys and clicks are only for it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Foundation::{LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::controls::Fresh;
use super::render::{Hit, QuestionScene};
use super::works::{self, Joins, Kept};
use super::{App, News, search};
use file_explorer::below::{self, Inside};
use file_explorer::choices;
use file_explorer::format::grouped;
use file_explorer::listing::{Location, wide};
use file_explorer::path;
use file_explorer::words::{self, Text};

pub const TIMER_COUNT: usize = 24;
/// After so many milliseconds the question does not wait for the number any longer.
const COUNT_FOR: u32 = 300;

const AS: [Text; 2] = [words::view::AS_GRID, words::view::AS_LIST];

/// The title of the question; what it says about one folder, many and all of them, what is said when there is nothing to do,
/// and when it is done for one, many and all; and how the thing is called.
fn said(what: choices::Inside) -> (Text, [Text; 7], String) {
    use words::view::*;
    match what {
        choices::Inside::List(list) => (
            TITLE,
            [
                ONE, MANY, ALL_INSIDE, ALREADY, DONE_ONE, DONE_MANY, DONE_ALL,
            ],
            AS[list as usize].now().into(),
        ),
        choices::Inside::Size(_, size) => (
            SIZE_TITLE,
            [
                SIZE_ONE,
                SIZE_MANY,
                SIZE_ALL_INSIDE,
                SIZE_ALREADY,
                SIZE_DONE_ONE,
                SIZE_DONE_MANY,
                SIZE_DONE_ALL,
            ],
            size.to_string(),
        ),
    }
}

/// Which counting something belongs to. Its worker stops when this becomes true.
pub type Ticket = Arc<AtomicBool>;

/// What the question is about.
struct About {
    place: Location,
    what: choices::Inside,
    /// How often the person had pressed something when it was asked for.
    pressed: u64,
}

#[derive(Default)]
pub struct Asking {
    /// They are being counted.
    counts: Option<(About, Ticket)>,
    question: Option<Question>,
}

struct Question {
    about: About,
    /// `None` when there are too many to count them in a moment.
    number: Option<usize>,
    title: String,
    text: String,
    /// Which button Enter is for.
    yes: bool,
}

impl Asking {
    pub fn is_open(&self) -> bool {
        self.question.is_some()
    }

    pub fn scene(&self) -> Option<QuestionScene<'_>> {
        self.question.as_ref().map(|q| QuestionScene {
            title: &q.title,
            text: &q.text,
            buttons: [words::view::NO.now(), words::view::YES.now()],
            chosen: q.yes,
        })
    }
}

impl App {
    /// The view that is on already was chosen: offers it to all folders inside as well.
    pub fn view_again(&mut self) {
        let pane = self.tabs.now.pane();
        let place = pane.here().clone();
        let alone = matches!(place, Location::Home | Location::Bin);
        if pane.shows_results() || pane.loading || alone {
            return;
        }
        self.ask_inside(choices::Inside::List(pane.view.grid.list));
    }

    /// Asks whether all folders inside this one shall have this too.
    pub fn ask_inside(&mut self, what: choices::Inside) {
        let place = self.tabs.now.pane().here().clone();
        self.stop_asking();
        let about = About {
            place: place.clone(),
            what,
            pressed: self.works.pressed,
        };
        // Everything on this PC is too much to count.
        let Location::Folder(folder) = place else {
            return self.ask_about(about, None);
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.asking.counts = Some((about, stop.clone()));
        unsafe { SetTimer(Some(self.hwnd), TIMER_COUNT, COUNT_FOR, None) };
        let (views, settings) = (self.owns.views(), self.choices.clone());
        let (post, hidden) = (self.post.clone(), self.show_hidden);
        std::thread::spawn(move || {
            let disk = search::Disk::new(&folder, hidden);
            let mut root = wide(folder.as_os_str());
            while root.last() == Some(&(b'\\' as u16)) {
                root.pop();
            }
            let mut other = |path: &[u16]| {
                let path = [&root[..], path].join(&(b'\\' as u16));
                match what {
                    choices::Inside::List(list) => views.list(&path, settings.look.list) != list,
                    choices::Inside::Size(list, size) => {
                        views.size(&path, list, settings.sizes.of(list)) != size
                    }
                }
            };
            let inside = below::count(&disk, &|| stop.load(Relaxed), &mut other);
            post.send(News::Inside(stop, inside));
        });
    }

    /// The folders are counted, or cannot be.
    pub fn inside_counted(&mut self, of: Ticket, inside: Option<Inside>) {
        let now = self.asking.counts.as_ref();
        if now.is_some_and(|(_, stop)| Arc::ptr_eq(stop, &of)) {
            self.count_ends(inside);
        }
    }

    /// It takes too long.
    pub fn count_late(&mut self) {
        self.count_ends(None);
    }

    fn count_ends(&mut self, inside: Option<Inside>) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_COUNT) };
        let Some((about, stop)) = self.asking.counts.take() else {
            return;
        };
        stop.store(true, Relaxed);
        // Whoever went on meanwhile is not held up by a question.
        let pane = self.tabs.now.pane();
        if about.pressed != self.works.pressed
            || *pane.here() != about.place
            || pane.shows_results()
        {
            return;
        }
        let name = path::label(&about.place);
        match inside {
            Some(Inside { folders: 0, .. }) => self.notify(words::view::NONE.with(name)),
            Some(Inside { concerned: 0, .. }) => {
                let (_, texts, how) = said(about.what);
                self.notify(texts[3].fill(&[&name, &how]));
            }
            inside => self.ask_about(about, inside.map(|i| i.concerned)),
        }
    }

    fn ask_about(&mut self, about: About, number: Option<usize>) {
        let name = path::label(&about.place);
        let (title, texts, how) = said(about.what);
        let text = match number {
            Some(1) => texts[0].fill(&[&1, &name]),
            Some(n) => texts[1].fill(&[&grouped(n), &name]),
            None => texts[2].with(name),
        };
        self.hide_tip();
        self.close_menu();
        self.notice_ends();
        self.asking.question = Some(Question {
            title: title.with(how),
            text,
            about,
            number,
            yes: true,
        });
        self.set_hover(None);
        self.appears(Fresh::Question);
        self.redraw();
    }

    pub fn stop_asking(&mut self) {
        if let Some((_, stop)) = self.asking.counts.take() {
            stop.store(true, Relaxed);
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_COUNT) };
        }
        if self.asking.question.is_some() {
            self.goes(Fresh::Question);
            self.asking.question = None;
            self.redraw();
        }
    }

    pub fn answer(&mut self, yes: bool) {
        if self.asking.question.is_some() {
            self.goes(Fresh::Question);
        }
        let Some(Question { about, number, .. }) = self.asking.question.take() else {
            return;
        };
        self.redraw();
        if !yes {
            return;
        }
        let before = self.owns.clone();
        if choices::key(&about.place).is_none() {
            return;
        }
        self.owns.keep_below(&about.place, about.what);
        self.follow_choices();
        let (_, texts, how) = said(about.what);
        let text = match number {
            Some(1) => texts[4].fill(&[&1, &how]),
            Some(n) => texts[5].fill(&[&grouped(n), &how]),
            None => texts[6].with(how),
        };
        // The size of this folder was changed for all in it, so both go back together.
        let joins = match about.what {
            choices::Inside::Size(list, _) => Joins::Folder(works::About {
                place: about.place,
                list,
            }),
            choices::Inside::List(_) => Joins::Nothing,
        };
        self.notify_kept(&text, Kept::Owns(self.owns.since(&before), None), joins);
    }

    /// Takes what is typed and pressed while there is a question. `None` leaves it to the rest of the window.
    pub fn question_input(&mut self, msg: u32, wp: WPARAM) -> Option<LRESULT> {
        self.asking.question.as_ref()?;
        match msg {
            WM_KEYDOWN => self.question_key(VIRTUAL_KEY(wp.0 as u16)),
            // Closing the window and its menu are for Windows.
            WM_SYSKEYDOWN if matches!(VIRTUAL_KEY(wp.0 as u16), VK_F4 | VK_SPACE | VK_MENU) => {
                return None;
            }
            WM_SYSKEYDOWN | WM_CHAR | WM_CONTEXTMENU | WM_MOUSEWHEEL => {}
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP
            | WM_XBUTTONDOWN | WM_XBUTTONUP => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn question_key(&mut self, key: VIRTUAL_KEY) {
        let Some(question) = &mut self.asking.question else {
            return;
        };
        match key {
            VK_ESCAPE => self.answer(false),
            VK_RETURN | VK_SPACE if !self.repeated => {
                let yes = question.yes;
                self.answer(yes);
            }
            VK_TAB => question.yes = !question.yes,
            VK_LEFT | VK_UP => question.yes = true,
            VK_RIGHT | VK_DOWN => question.yes = false,
            _ => return,
        }
        self.redraw();
    }

    /// What of the question is at a place. Everything beside its buttons does nothing.
    pub fn hit_question(&self, x: f32, y: f32) -> Option<Hit> {
        self.asking.question.as_ref()?;
        let places = self.renderer.as_ref().and_then(|r| r.answers);
        let on = places.and_then(|p| p.iter().position(|r| r.contains(x, y)));
        Some(on.map_or(Hit::Question, |n| Hit::Answer(n == 1)))
    }
}
