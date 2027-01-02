//! Questions that only a clear yes answers, such as whether something shall be deleted for good. Each is a small window in the
//! look of the program that belongs to the main one, which waits meanwhile. Enter and Esc mean no to begin with.

use std::collections::VecDeque;
use std::mem::size_of;
use std::sync::mpsc::{Sender, TryRecvError, channel};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, Result, w};

use super::render::{AskScene, Renderer};
use super::settings::size_of_client;
use super::{App, News, Post, QUESTION, emblem, held, look, point, title, with_app};
use file_explorer::grid::Rect;
use file_explorer::in_place::Switches;
use file_explorer::session;
use file_explorer::words::common;

/// How often a worker looks whether there is an answer, in milliseconds.
const LOOKS: u32 = 50;

/// Who waits for the answer.
pub enum For {
    /// A worker, which goes on with it. If the window goes, that means no.
    Worker(Sender<usize>),
    /// The page about Windows, whose switches change something outside of the program.
    InPlace(Switches),
}

pub struct Question {
    pub title: String,
    pub text: String,
    /// What can be answered besides "Cancel", which comes last.
    pub answers: Vec<&'static str>,
    /// The number of the one that Enter is for to begin with.
    pub usual: usize,
    pub of: For,
}

impl Question {
    /// One that only a clear yes answers.
    pub fn sure(title: &str, text: &str, of: For) -> Question {
        Question {
            title: title.into(),
            text: text.into(),
            answers: vec![common::OK.now()],
            usual: 1,
            of,
        }
    }

    /// All buttons from the left.
    pub fn buttons(&self) -> Vec<&'static str> {
        let all = self.answers.iter().copied();
        all.chain([common::CANCEL.now()]).collect()
    }

    /// The number of "Cancel".
    fn no(&self) -> usize {
        self.answers.len()
    }
}

/// What is under the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Title,
    Close,
    Answer(usize),
}

/// Where everything is, which depends on how long the text is.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub size: (f32, f32),
    pub title: Rect,
    pub close: Rect,
    pub buttons: Vec<Rect>,
}

impl Places {
    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let buttons = self.buttons.iter().enumerate();
        let all = [(&self.close, Hit::Close), (&self.title, Hit::Title)].into_iter();
        let mut all = all.chain(buttons.map(|(i, r)| (r, Hit::Answer(i))));
        all.find(|p| p.0.contains(x, y)).map(|p| p.1)
    }
}

/// The one that is on screen.
struct Shown {
    hwnd: HWND,
    question: Question,
    renderer: Renderer,
    places: Places,
    /// Which button Enter is for.
    chosen: usize,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    focused: bool,
    tracking: bool,
}

#[derive(Default)]
pub struct Questions {
    waiting: VecDeque<Question>,
    shown: Option<Shown>,
    /// One is being made or put away, and the next has to wait.
    busy: bool,
}

impl Questions {
    pub fn is_open(&self) -> bool {
        self.shown.is_some() || self.busy || !self.waiting.is_empty()
    }
}

/// Asks from a worker, and waits as long as it takes.
pub fn ask(post: &Post, title: &str, text: &str) -> bool {
    answer(post, |tell| Question::sure(title, text, For::Worker(tell))) == Some(0)
}

/// The same with two answers, of which the first is the usual one. Nothing means "Cancel". The other answer is `true`.
pub fn choose(post: &Post, title: &str, text: &str, answers: [&'static str; 2]) -> Option<bool> {
    let given = answer(post, |tell| Question {
        answers: answers.to_vec(),
        usual: 0,
        ..Question::sure(title, text, For::Worker(tell))
    });
    given.filter(|n| *n < 2).map(|n| n == 1)
}

fn answer(post: &Post, question: impl FnOnce(Sender<usize>) -> Question) -> Option<usize> {
    let (tell, told) = channel();
    post.send(News::Question(question(tell)));
    loop {
        match told.try_recv() {
            Ok(answer) => return Some(answer),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) => {}
        }
        // The shell has hidden windows on this thread, and whoever sends them something must not wait for the person.
        let mut message = MSG::default();
        unsafe {
            MsgWaitForMultipleObjectsEx(None, LOOKS, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// Shows the next question. Must not be called while the app is in use, since Windows sends messages meanwhile.
pub fn open(main: HWND) {
    let next = with_app(|app| {
        let all = &mut app.questions;
        if all.busy || all.shown.is_some() {
            return None;
        }
        let next = all.waiting.pop_front()?;
        all.busy = true;
        Some((next, app.settings.as_ref().map(|s| s.hwnd)))
    });
    let Some((question, settings)) = next.flatten() else {
        return;
    };
    // That page is in the other window.
    let owner = match &question.of {
        For::InPlace(_) => settings.unwrap_or(main),
        For::Worker(_) => main,
    };
    let warns = question.usual == question.no();
    let made = create(owner, question);
    with_app(|app| app.questions.busy = false);
    match made {
        Ok(window) => unsafe {
            for other in [Some(main), settings].into_iter().flatten() {
                let _ = EnableWindow(other, false);
            }
            if warns {
                let _ = MessageBeep(MB_ICONWARNING);
            }
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        },
        // Whoever waits for it is told no, because the question is gone.
        Err(_) => again(main),
    }
}

/// There may be another one.
fn again(main: HWND) {
    let _ = unsafe { PostMessageW(Some(main), QUESTION, WPARAM(0), LPARAM(0)) };
}

/// The person has answered, or closed it, which means "Cancel".
fn close(answer: Option<usize>) {
    let taken = with_app(|app| {
        let shown = app.questions.shown.take()?;
        app.questions.busy = true;
        Some((shown, app.hwnd, app.settings.as_ref().map(|s| s.hwnd)))
    });
    let Some((shown, main, settings)) = taken.flatten() else {
        return;
    };
    let Shown {
        hwnd,
        question,
        renderer,
        ..
    } = shown;
    drop(renderer);
    unsafe {
        // Otherwise Windows looks for another window that can have the keys, perhaps of another program.
        for other in [Some(main), settings].into_iter().flatten() {
            let _ = EnableWindow(other, true);
        }
        let _ = DestroyWindow(hwnd);
    }
    with_app(|app| {
        app.questions.busy = false;
        match question.of {
            For::Worker(tell) => {
                // Without an answer it hears that the question is gone.
                let _ = answer.map(|n| tell.send(n));
            }
            For::InPlace(on) if answer == Some(0) => app.set_in_place(on),
            For::InPlace(_) => {}
        }
        app.redraw();
    });
    again(main);
}

fn create(owner: HWND, question: Question) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(question_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("FileExplorerQuestion"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // Its title is drawn by us, so the name that Windows knows can hold all of it, for programs that read it aloud.
        let name = format!("{}: {}", question.title, question.text.replace('\n', " "));
        let hwnd = CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            &HSTRING::from(name),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            0,
            0,
            1,
            1,
            Some(owner),
            None,
            Some(instance),
            None,
        )?;
        look::round_corners(hwnd);
        // This is what gives a window without a frame of Windows its shadow.
        let margins = MARGINS {
            cyBottomHeight: 1,
            ..Default::default()
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let dpi = GetDpiForWindow(owner).max(96);
        let made = with_app(|app| app.question_opened(hwnd, question, dpi as f32));
        let size = match made {
            Some(Ok(size)) => size,
            other => {
                let _ = DestroyWindow(hwnd);
                return Err(other.and_then(|o| o.err()).unwrap_or(Error::empty()));
            }
        };
        let mut around = RECT::default();
        GetWindowRect(owner, &mut around)?;
        let pixels = |n: f32| (n * dpi as f32 / 96.0).ceil() as i32;
        let (w, h) = (pixels(size.0), pixels(size.1));
        // In the middle of its owner, but always on the screen.
        let place = title::on_screen(session::Window {
            x: (around.left + around.right - w) / 2,
            y: (around.top + around.bottom - h) / 2,
            w,
            h,
            dpi: dpi as i32,
            maximized: false,
        });
        let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(hwnd, None, place.x, place.y, place.w, place.h, how);
        Ok(hwnd)
    }
}

extern "system" fn question_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // As in the other windows: Alt alone has no menu to choose here.
            WM_SYSCOMMAND if wp.0 as u32 & 0xFFF0 == SC_KEYMENU && lp.0 == 0 => return LRESULT(0),
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETICON => return emblem::asked(hwnd, wp, lp),
            WM_NCCALCSIZE if wp.0 != 0 => return LRESULT(0),
            WM_NCHITTEST => {
                let mut p = point(lp);
                let _ = ScreenToClient(hwnd, &mut p);
                let title = with_app(|app| app.question_hit(p)).flatten() == Some(Hit::Title);
                return LRESULT(if title { HTCAPTION } else { HTCLIENT } as isize);
            }
            WM_CLOSE => {
                close(None);
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let r = *(lp.0 as *const RECT);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let how = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, None, r.left, r.top, w, h, how);
                with_app(App::paint_question);
                return LRESULT(0);
            }
            WM_PAINT => {
                with_app(App::paint_question);
                let _ = ValidateRect(Some(hwnd), None);
                return LRESULT(0);
            }
            _ => {}
        }
        match with_app(|app| app.question_message(msg, wp, lp)).flatten() {
            Some(Some(answer)) => {
                close(Some(answer));
                LRESULT(0)
            }
            Some(None) => LRESULT(0),
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

impl App {
    /// Puts a question on screen as soon as the app is not in use, after those that came before it.
    pub fn put_question(&mut self, question: Question) {
        self.hide_tip();
        self.questions.waiting.push_back(question);
        again(self.hwnd);
    }

    /// Returns how large the window has to be.
    fn question_opened(&mut self, hwnd: HWND, question: Question, dpi: f32) -> Result<(f32, f32)> {
        let theme = self.theme().plain();
        look::set_frame(hwnd, theme.light);
        let Some(main) = &self.renderer else {
            return Err(Error::empty());
        };
        let mut renderer = main.beside(hwnd, (1, 1), dpi, theme)?;
        let places = renderer.arrange_question(&question)?;
        let size = places.size;
        self.questions.shown = Some(Shown {
            hwnd,
            chosen: question.usual,
            question,
            renderer,
            places,
            hover: None,
            pressed: None,
            focused: true,
            tracking: false,
        });
        Ok(size)
    }

    fn paint_question(&mut self) {
        let Some(s) = &mut self.questions.shown else {
            return;
        };
        let dpi = unsafe { GetDpiForWindow(s.hwnd) }.max(96) as f32;
        let drawn = s.renderer.resize(size_of_client(s.hwnd), dpi);
        let drawn = drawn.and_then(|_| {
            s.places = s.renderer.arrange_question(&s.question)?;
            s.renderer.draw_question(&AskScene {
                question: &s.question,
                places: &s.places,
                chosen: s.chosen,
                hover: s.hover.filter(|&h| s.pressed.is_none_or(|p| p == h)),
                focused: s.focused,
            })
        });
        if drawn.and_then(|_| s.renderer.present()).is_err() {
            // The graphics card was changed or restarted. What was not seen is not agreed to.
            let _ = unsafe { PostMessageW(Some(s.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    fn question_hit(&self, p: POINT) -> Option<Hit> {
        let s = self.questions.shown.as_ref()?;
        let scale = 96.0 / unsafe { GetDpiForWindow(s.hwnd) }.max(96) as f32;
        s.places.hit(p.x as f32 * scale, p.y as f32 * scale)
    }

    /// Gives the answer if there is one, and nothing if the message is not about anything here.
    fn question_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<Option<usize>> {
        let hit = match msg {
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => self.question_hit(point(lp)),
            _ => None,
        };
        let s = self.questions.shown.as_mut()?;
        let answer = match msg {
            WM_ACTIVATE => {
                s.focused = wp.0 & 0xFFFF != 0;
                redraw(s.hwnd);
                return None;
            }
            WM_MOUSEMOVE => {
                if !s.tracking {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: s.hwnd,
                        dwHoverTime: 0,
                    };
                    s.tracking = unsafe { TrackMouseEvent(&mut track) }.is_ok();
                }
                if s.hover == hit {
                    return Some(None);
                }
                s.hover = hit;
                None
            }
            WM_MOUSELEAVE => {
                (s.tracking, s.hover) = (false, None);
                None
            }
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(s.hwnd) };
                (s.pressed, s.hover) = (hit, hit);
                None
            }
            WM_LBUTTONUP => {
                let _ = unsafe { ReleaseCapture() };
                match (s.pressed.take(), hit) {
                    (Some(Hit::Answer(a)), Some(Hit::Answer(b))) if a == b => Some(a),
                    (Some(Hit::Close), Some(Hit::Close)) => Some(s.question.no()),
                    _ => None,
                }
            }
            WM_CAPTURECHANGED => {
                s.pressed = None;
                None
            }
            WM_KEYDOWN => {
                let again = lp.0 >> 30 & 1 != 0;
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE => Some(s.question.no()),
                    VK_RETURN | VK_SPACE if !again => Some(s.chosen),
                    VK_TAB => {
                        let all = s.question.no() + 1;
                        let by = if held(VK_SHIFT) { all - 1 } else { 1 };
                        s.chosen = (s.chosen + by) % all;
                        None
                    }
                    VK_LEFT | VK_UP => {
                        s.chosen = s.chosen.saturating_sub(1);
                        None
                    }
                    VK_RIGHT | VK_DOWN => {
                        s.chosen = (s.chosen + 1).min(s.question.no());
                        None
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        redraw(s.hwnd);
        Some(answer)
    }

    /// Call when colours or the size of text changed.
    pub fn question_look(&mut self) {
        let theme = self.theme().plain();
        if let Some(s) = &mut self.questions.shown {
            s.renderer.theme = theme;
            look::set_frame(s.hwnd, theme.light);
            redraw(s.hwnd);
        }
    }
}

fn redraw(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}
