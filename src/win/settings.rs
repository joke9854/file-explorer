//! The window for the settings. It is a window of Windows by itself that belongs to the main one: it stays in front of
//! that, and both go on working. Everything chosen in it is taken at once. `settings.rs` in the folder above has the places.

use std::mem::size_of;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, Result, w};

use super::recent::Kept;
use super::render::{Renderer, SettingsScene};
use super::{App, SETTINGS, emblem, held, look, point, title, with_app};
use file_explorer::choices::{
    ACCENTS, Accent, EVERYWHERE, Icons, LINES, Movement, SPACES, Speaks, TEXTS, Tempo, Theme, Wheel,
};
use file_explorer::folders::Looks;
use file_explorer::listing::{Column, Dirs};
use file_explorer::programs;
use file_explorer::rows::{self, Entry, Rows, Which};
use file_explorer::session;
use file_explorer::settings::{
    Ask, Control, Focus, Hit, Key, Page, Row, SIZE, Samples, What, Window as Places,
};
use file_explorer::theme;
use file_explorer::wheel::NOTCH;
use file_explorer::words::groups::{GROUP_BY, NONE, WHY};
use file_explorer::words::settings::*;
use file_explorer::words::{self, Language, Text, archives, columns, common, menus};

/// Moves the page while something is dragged near its end.
const TIMER_DRAG: usize = 1;
/// How far a click of the wheel moves a page here.
const WHEEL: f32 = 60.0;

pub struct Settings {
    pub hwnd: HWND,
    renderer: Renderer,
    places: Places,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    keys: bool,
    focused: bool,
    tracking: bool,
    /// The row whose slider is being pulled.
    sliding: Option<usize>,
}

/// Opens the window, or brings it to the front. Must not be called while the app is in use, since Windows sends
/// messages to both windows meanwhile.
pub fn open(main: HWND) {
    let Some(there) = with_app(|app| app.settings.as_ref().map(|s| s.hwnd)) else {
        return;
    };
    match there {
        Some(window) => {
            let _ = unsafe { SetForegroundWindow(window) };
        }
        None => {
            if let Ok(window) = create(main) {
                unsafe {
                    let _ = ShowWindow(window, SW_SHOW);
                }
            }
        }
    }
}

fn create(main: HWND) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(settings_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("FileExplorerSettings"),
            ..Default::default()
        };
        // It is known already the second time, which does no harm.
        RegisterClassW(&class);
        let dpi = GetDpiForWindow(main).max(96) as i32;
        let mut around = RECT::default();
        GetWindowRect(main, &mut around)?;
        let (w, h) = (SIZE.0 as i32 * dpi / 96, SIZE.1 as i32 * dpi / 96);
        // In the middle of the main window, but always on the screen.
        let place = title::on_screen(session::Window {
            x: (around.left + around.right - w) / 2,
            y: (around.top + around.bottom - h) / 2,
            w,
            h,
            dpi,
            maximized: false,
        });
        let hwnd = CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            &HSTRING::from(words::titled(common::SETTINGS.now())),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            place.x,
            place.y,
            place.w,
            place.h,
            Some(main),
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
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, how);
        let made = with_app(|app| app.settings_opened(hwnd));
        match made {
            Some(Ok(())) => Ok(hwnd),
            other => {
                let _ = DestroyWindow(hwnd);
                other.unwrap_or(Ok(())).and(Err(Error::empty()))
            }
        }
    }
}

extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // As in the other window: Alt alone has no menu to choose here.
            WM_SYSCOMMAND if wp.0 as u32 & 0xFFF0 == SC_KEYMENU && lp.0 == 0 => return LRESULT(0),
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETICON => return emblem::asked(hwnd, wp, lp),
            // All of it is ours, also where Windows would put a title.
            WM_NCCALCSIZE if wp.0 != 0 => return LRESULT(0),
            WM_NCHITTEST => {
                let mut p = point(lp);
                let _ = ScreenToClient(hwnd, &mut p);
                let hit = with_app(|app| app.settings_hit(p)).flatten();
                let title = hit == Some(Hit::Title);
                return LRESULT(if title { HTCAPTION } else { HTCLIENT } as isize);
            }
            WM_DESTROY => {
                with_app(|app| {
                    app.settings = None;
                    app.redraw();
                });
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let r = *(lp.0 as *const RECT);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let how = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, None, r.left, r.top, w, h, how);
                with_app(App::paint_settings);
                return LRESULT(0);
            }
            WM_PAINT => {
                with_app(App::paint_settings);
                let _ = ValidateRect(Some(hwnd), None);
                return LRESULT(0);
            }
            _ => {}
        }
        // What is asked for may change other windows, so it is done when the app is no longer in use.
        match with_app(|app| app.settings_message(msg, wp, lp)).flatten() {
            Some(true) => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            Some(false) => LRESULT(0),
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

impl App {
    /// The window for the settings is made when the app is no longer in use.
    /// The same with the page about programs in the right-click menu.
    pub fn open_programs(&mut self) {
        self.first_page = None;
        match &mut self.settings {
            Some(s) => {
                s.places.go(Page::Menu);
                s.places.list = PROGRAMS_LIST;
                s.redraw();
            }
            None => self.first_page = Some(Page::Menu),
        }
        self.open_settings();
    }

    pub fn open_settings(&mut self) {
        self.hide_tip();
        let _ = unsafe { PostMessageW(Some(self.hwnd), SETTINGS, WPARAM(0), LPARAM(0)) };
    }

    fn settings_opened(&mut self, hwnd: HWND) -> Result<()> {
        let theme = self.theme().plain();
        look::set_frame(hwnd, theme.light);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let Some(main) = &self.renderer else {
            return Err(Error::empty());
        };
        let renderer = main.beside(hwnd, size_of_client(hwnd), dpi, theme)?;
        let mut places = Places::default();
        places.go(self.first_page.take().unwrap_or_default());
        if places.page == Page::Menu {
            places.list = PROGRAMS_LIST;
        }
        self.settings = Some(Settings {
            hwnd,
            renderer,
            places,
            hover: None,
            pressed: None,
            keys: false,
            focused: true,
            tracking: false,
            sliding: None,
        });
        self.ask_recent_kept();
        self.ask_in_place();
        self.paint_settings();
        Ok(())
    }

    /// Call when something may be different that has a row there.
    pub fn settings_changed(&self) {
        if let Some(s) = &self.settings
            && s.places.rows != self.rows(s.places.page)
        {
            s.redraw();
        }
    }

    /// Call when the language changed.
    pub fn settings_words(&mut self) {
        if let Some(s) = &mut self.settings {
            s.renderer.new_text_size();
            let _ = unsafe {
                SetWindowTextW(
                    s.hwnd,
                    &HSTRING::from(words::titled(common::SETTINGS.now())),
                )
            };
            s.redraw();
        }
    }

    /// Call when colours or the size of text changed.
    pub fn settings_look(&mut self) {
        let theme = self.theme().plain();
        if let Some(s) = &mut self.settings {
            s.renderer.theme = theme;
            s.renderer.new_text_size();
            look::set_frame(s.hwnd, theme.light);
            s.redraw();
        }
    }

    fn arrange_settings(&mut self) {
        let Some((page, list)) = self
            .settings
            .as_ref()
            .map(|s| (s.places.page, s.places.list))
        else {
            return;
        };
        if page == Page::Menu && list == PROGRAMS_LIST {
            self.learn_programs();
        }
        let (rows, intro) = (self.rows(page), intro(page, list));
        let Some(s) = &mut self.settings else { return };
        let dpi = unsafe { GetDpiForWindow(s.hwnd) }.max(96) as f32;
        let (w, h) = size_of_client(s.hwnd);
        s.places.size = (w as f32 * 96.0 / dpi, h as f32 * 96.0 / dpi);
        let was = s.places.focused();
        s.places.take_rows(rows);
        s.places.intro = intro.into();
        s.renderer
            .arrange_settings(&mut s.places, &NAMES.map(Text::now));
        s.places.keep(was);
    }

    fn paint_settings(&mut self) {
        self.arrange_settings();
        let Some(s) = &mut self.settings else { return };
        let dpi = unsafe { GetDpiForWindow(s.hwnd) }.max(96) as f32;
        let scene = SettingsScene {
            title: common::SETTINGS.now(),
            pages: &NAMES.map(Text::now),
            window: &s.places,
            hover: s.hover,
            pressed: s.pressed.is_some() && s.pressed == s.hover,
            keys: s.keys,
            focused: s.focused,
        };
        let drawn = s.renderer.resize(size_of_client(s.hwnd), dpi);
        let drawn = drawn.and_then(|_| s.renderer.draw_settings(&scene));
        if drawn.and_then(|_| s.renderer.present()).is_err() {
            // The graphics card was changed or restarted. The main window finds out by itself.
            let _ = unsafe { PostMessageW(Some(s.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    fn settings_hit(&self, p: POINT) -> Option<Hit> {
        let s = self.settings.as_ref()?;
        let scale = 96.0 / unsafe { GetDpiForWindow(s.hwnd) }.max(96) as f32;
        s.places.hit(p.x as f32 * scale, p.y as f32 * scale)
    }

    /// Says whether the window shall close, and nothing if the message is not about anything here.
    fn settings_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<bool> {
        let hit = match msg {
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => self.settings_hit(point(lp)),
            _ => None,
        };
        let s = self.settings.as_mut()?;
        let scale = 96.0 / unsafe { GetDpiForWindow(s.hwnd) }.max(96) as f32;
        let (x, y) = (point(lp).x as f32 * scale, point(lp).y as f32 * scale);
        let ask = match msg {
            WM_ACTIVATE => {
                s.focused = wp.0 & 0xFFFF != 0;
                s.places.open = None;
                let ask = s.places.typing_ends();
                s.redraw();
                if s.focused {
                    // Maybe back from the settings of Windows.
                    self.ask_recent_kept();
                    self.ask_in_place();
                }
                if let Ask::Take(what, n) = ask {
                    self.take(what, n);
                }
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
                if let (Some(Hit::Entry(i)), Some(open)) = (hit, &mut s.places.open)
                    && open.chosen != i
                {
                    open.chosen = i;
                    s.redraw();
                }
                if s.hover != hit {
                    s.hover = hit;
                    s.redraw();
                }
                if s.places.drag_goes(y) {
                    unsafe { SetTimer(Some(s.hwnd), TIMER_DRAG, 20, None) };
                    s.redraw();
                }
                match s.sliding {
                    Some(row) => s.places.slide(row, x),
                    None => Ask::Nothing,
                }
            }
            WM_MOUSELEAVE => {
                (s.tracking, s.hover) = (false, None);
                s.redraw();
                Ask::Nothing
            }
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(s.hwnd) };
                (s.pressed, s.hover, s.keys) = (hit, hit, false);
                // A click elsewhere takes what was typed. One in the field itself goes on with it.
                let ask = s.places.typing_ends();
                if hit.is_none() {
                    s.places.click(None);
                }
                s.redraw();
                match hit {
                    Some(Hit::Row(row, 0)) if s.places.is_slider(row) => {
                        s.places.focus = Focus::Row(row);
                        s.sliding = Some(row);
                        s.places.slide(row, x)
                    }
                    Some(Hit::Grip(row)) => {
                        s.places.drag_starts(row, y);
                        ask
                    }
                    _ => ask,
                }
            }
            WM_TIMER if wp.0 == TIMER_DRAG => {
                if s.places.drag.is_none() {
                    let _ = unsafe { KillTimer(Some(s.hwnd), TIMER_DRAG) };
                } else if s.places.drag_scrolls() {
                    s.redraw();
                }
                Ask::Nothing
            }
            WM_LBUTTONUP if s.places.drag.is_some() => {
                let ask = s.places.drag_ends(true);
                let _ = unsafe { ReleaseCapture() };
                s.pressed = None;
                s.redraw();
                ask
            }
            WM_LBUTTONUP => {
                let _ = unsafe { ReleaseCapture() };
                s.sliding = None;
                let pressed = s.pressed.take();
                s.redraw();
                if pressed.is_some() && pressed == hit {
                    s.places.click(hit)
                } else {
                    Ask::Nothing
                }
            }
            WM_CAPTURECHANGED => {
                (s.pressed, s.sliding) = (None, None);
                s.places.drag_ends(false);
                s.redraw();
                Ask::Nothing
            }
            WM_MOUSEWHEEL => {
                let clicks = (wp.0 >> 16) as i16 as f32 / NOTCH as f32;
                s.places.scroll_by(-clicks * WHEEL);
                s.hover = None;
                s.redraw();
                Ask::Nothing
            }
            // As in the sidebar.
            WM_SYSKEYDOWN if held(VK_SHIFT) && s.places.can_move() => {
                let key = match VIRTUAL_KEY(wp.0 as u16) {
                    VK_UP => Key::Up,
                    VK_DOWN => Key::Down,
                    _ => return None,
                };
                s.keys = true;
                s.redraw();
                s.places.key(key)
            }
            WM_KEYDOWN if s.places.drag.is_some() => {
                if VIRTUAL_KEY(wp.0 as u16) == VK_ESCAPE {
                    s.places.drag_ends(false);
                    s.redraw();
                }
                Ask::Nothing
            }
            WM_KEYDOWN => {
                let again = lp.0 >> 30 & 1 != 0;
                let key = match VIRTUAL_KEY(wp.0 as u16) {
                    VK_UP => Key::Up,
                    VK_DOWN => Key::Down,
                    VK_LEFT => Key::Left,
                    VK_RIGHT => Key::Right,
                    VK_HOME => Key::First,
                    VK_END => Key::Last,
                    VK_TAB if held(VK_SHIFT) => Key::TabBack,
                    VK_TAB => Key::Tab,
                    VK_RETURN | VK_SPACE if !again => Key::Press,
                    VK_ESCAPE => Key::Escape,
                    VK_BACK => Key::Back,
                    VIRTUAL_KEY(digit @ (0x30..=0x39 | 0x60..=0x69)) if !held(VK_CONTROL) => {
                        Key::Digit(digit as u8 & 0x0F)
                    }
                    VK_W if held(VK_CONTROL) => return Some(true),
                    _ => return None,
                };
                s.keys = true;
                s.redraw();
                s.places.key(key)
            }
            _ => return None,
        };
        match ask {
            Ask::Nothing => {}
            Ask::Close => return Some(true),
            Ask::Take(what, n) => self.take(what, n),
            Ask::Move(what, to) => self.take_to(what, to),
        }
        Some(false)
    }

    /// The one of our menus whose rows are on the page.
    fn menu_on_page(&self) -> Option<Which> {
        let list = self.settings.as_ref()?.places.list;
        rows::ALL.get(list).copied()
    }

    /// Puts a row of a list in another place, and the keys stay with it.
    fn take_to(&mut self, what: What, to: usize) {
        let now = match what {
            What::MenuRow(i) => {
                let Some(which) = self.menu_on_page() else {
                    return;
                };
                self.choose(|c| c.menus.of_mut(which).take_to(i, to));
                What::MenuRow(to)
            }
            What::Program(i) if i.max(to) < self.choices.programs.len() => {
                self.choose(|c| {
                    c.programs_chosen = true;
                    let program = c.programs.remove(i);
                    c.programs.insert(to, program);
                });
                What::Program(to)
            }
            _ => return,
        };
        if let Some(s) = &mut self.settings {
            s.places.moved(what, now);
            s.redraw();
        }
    }

    /// The rows of a page, with what is chosen now.
    fn rows(&self, page: Page) -> Vec<Row> {
        let c = &self.choices;
        let all = |words: &[Text]| words.iter().map(|w| w.now().to_string()).collect();
        let parts = |words: &[Text], on: usize| Control::Parts {
            words: all(words),
            on,
            wide: false,
        };
        let wide = |words: &[Text], on: usize| Control::Parts {
            words: all(words),
            on,
            wide: true,
        };
        let picker = |words: &[Text], on: usize| Control::Picker {
            words: all(words),
            on,
        };
        let row = |what, title: Text, text: Option<Text>, control| Row {
            what,
            head: String::new(),
            title: title.now().into(),
            text: text.map_or(String::new(), |t| t.now().into()),
            control,
        };
        let size = |list, title, text| {
            let size = c.sizes.of(list);
            let control = Control::Size {
                list,
                size,
                typed: None,
            };
            row(What::Pictures(list), title, text, control)
        };
        match page {
            Page::Look => {
                let mut rows = vec![
                    row(
                        What::Theme,
                        THEME,
                        Some(THEME_WHY),
                        wide(&THEMES.map(|t| t.1), place(&THEMES.map(|t| t.0), c.theme)),
                    ),
                    row(
                        What::Accent,
                        ACCENT,
                        Some(ACCENT_WHY),
                        Control::Swatches {
                            colours: ACCENTS.map(|a| self.swatch(a)).to_vec(),
                            on: place(&ACCENTS, c.accent),
                        },
                    ),
                    row(
                        What::Folders,
                        FOLDER_LOOKS,
                        Some(FOLDER_LOOKS_WHY),
                        Control::Cards {
                            words: all(&FOLDERS.map(|f| f.1)),
                            on: place(&FOLDERS.map(|f| f.0), c.folders),
                            show: Samples::Folders,
                        },
                    ),
                    row(
                        What::Places,
                        PLACE_ICONS,
                        Some(PLACE_ICONS_WHY),
                        Control::Cards {
                            words: all(&PLACES.map(|p| p.1)),
                            on: place(&PLACES.map(|p| p.0), c.places),
                            show: Samples::Places,
                        },
                    ),
                    row(What::Text, TEXT, None, wide(&SIZES, c.text)),
                    row(
                        What::Movement,
                        MOVEMENT,
                        if self.controls.look.still {
                            Some(MOVEMENT_OFF)
                        } else {
                            Some(MOVEMENT_WHY)
                        },
                        parts(&MOVES.map(|m| m.1), place(&MOVES.map(|m| m.0), c.movement)),
                    ),
                    row(
                        What::Language,
                        LANGUAGE,
                        Some(LANGUAGE_WHY),
                        picker(
                            &LANGUAGES.map(|l| l.1),
                            place(&LANGUAGES.map(|l| l.0), c.speaks),
                        ),
                    ),
                ];
                if c.movement == Movement::Glint {
                    let at = rows.iter().position(|r| r.what == What::Movement);
                    let on = place(&TEMPOS.map(|t| t.0), c.tempo);
                    let tempo = wide(&TEMPOS.map(|t| t.1), on);
                    let tempo = row(What::Tempo, TEMPO, Some(TEMPO_WHY), tempo);
                    rows.insert(at.map_or(0, |i| i + 1), tempo);
                }
                rows
            }
            Page::Files => {
                vec![
                    row(
                        What::Lines,
                        LINES_OF_NAMES,
                        Some(LINES_WHY),
                        parts(&["2", "3", "5"].map(Text::same), place(&LINES, c.lines)),
                    ),
                    row(
                        What::Weigh,
                        words::sizes::SWITCH,
                        Some(words::sizes::WHY),
                        Control::Switch(c.weigh),
                    ),
                    row(
                        What::Hidden,
                        common::HIDDEN_FILES,
                        None,
                        Control::Switch(self.show_hidden),
                    ),
                    row(
                        What::HiddenLine,
                        words::sizes::HIDDEN_LINE,
                        Some(words::sizes::HIDDEN_LINE_WHY),
                        Control::Switch(c.hidden_line),
                    ),
                ]
            }
            Page::Order => {
                let own = match self.owns.len() {
                    0 => NO_OWN.now().into(),
                    1 => ONE_OWN.now().into(),
                    n => OWN.with(n),
                };
                let order = c.look.order;
                vec![
                    row(
                        What::List,
                        SHOW_AS,
                        None,
                        parts(&[common::GRID, common::LIST], c.look.list as usize),
                    ),
                    size(false, PICTURES, Some(PICTURES_WHY)),
                    size(true, PICTURES_LIST, None),
                    row(
                        What::Space,
                        SPACE,
                        None,
                        parts(
                            &[SPACE_WIDE, SPACE_NORMAL, SPACE_COMPACT],
                            place(&SPACES.map(|s| s.0), c.space),
                        ),
                    ),
                    row(
                        What::OrderBy,
                        ORDER_BY,
                        None,
                        picker(
                            &COLUMNS.map(|c| c.1),
                            place(&COLUMNS.map(|c| c.0), order.by),
                        ),
                    ),
                    row(
                        What::Direction,
                        DIRECTION,
                        Some(DIRECTION_WHY),
                        parts(&[UPWARDS, DOWNWARDS], order.descending as usize),
                    ),
                    row(
                        What::Dirs,
                        FOLDERS_AND_FILES,
                        None,
                        parts(&DIRS.map(|d| d.1), place(&DIRS.map(|d| d.0), order.dirs)),
                    ),
                    row(
                        What::Group,
                        GROUP_BY,
                        Some(WHY),
                        picker(
                            &COLUMN_GROUPS.map(group_text),
                            place(&COLUMN_GROUPS, order.group),
                        ),
                    ),
                    Row {
                        text: own,
                        ..row(
                            What::Reset,
                            RESET_WHAT,
                            None,
                            Control::Button {
                                word: RESET.now().into(),
                                usable: !self.owns.is_empty(),
                            },
                        )
                    },
                ]
            }
            Page::Start => vec![
                row(
                    What::Start,
                    AT_START,
                    None,
                    picker(&[OPEN_HOME, OPEN_TABS], self.restore as usize),
                ),
                row(
                    What::Recent,
                    RECENT,
                    match self.recent_kept {
                        Kept::Yes => Some(RECENT_WHY),
                        Kept::Off => Some(RECENT_OFF),
                        Kept::Forbidden => Some(RECENT_FORBIDDEN),
                    },
                    Control::Switch(c.recent),
                ),
            ],
            Page::Windows => self.in_place_rows(),
            Page::Menu => {
                let list = self.settings.as_ref().map_or(0, |s| s.places.list);
                let which = row(What::MenuOf, MENU_OF, None, wide(&MENU_LISTS, list));
                if let Some(&which_one) = rows::ALL.get(list) {
                    let mut out = vec![which];
                    out.extend(menu_rows(c.menus.of(which_one), which_one));
                    out.push(row(
                        What::MenuUsual,
                        MENU_USUAL,
                        Some(MENU_USUAL_WHY),
                        Control::Button {
                            word: MENU_USUAL_DO.now().into(),
                            usable: !c.menus.of(which_one).is_usual(),
                        },
                    ));
                    return out;
                }
                let direct = c.programs.iter().filter(|p| p.direct).count();
                let most = c.programs.len().min(MOST_DIRECT);
                let directly = Control::Parts {
                    words: (0..=most).map(|n| n.to_string()).collect(),
                    on: direct.min(most),
                    wide: false,
                };
                let directly = row(What::Directly, DIRECTLY, Some(DIRECTLY_WHY), directly);
                let mut rows = vec![which, directly];
                let last = c.programs.len().saturating_sub(1);
                rows.extend(c.programs.iter().enumerate().map(|(i, p)| Row {
                    what: What::Program(i),
                    head: String::new(),
                    title: p.title.clone(),
                    text: String::new(),
                    control: Control::Ordered {
                        on: Some(p.direct),
                        up: i > 0,
                        down: i < last,
                    },
                }));
                rows
            }
            Page::Mouse => vec![
                row(
                    What::Wheel,
                    WHEEL_CLICK,
                    Some(WHEEL_WHY),
                    picker(&WHEELS.map(|w| w.1), place(&WHEELS.map(|w| w.0), c.wheel)),
                ),
                row(
                    What::Ticks,
                    TICKS,
                    Some(TICKS_WHY),
                    Control::Switch(c.ticks),
                ),
                row(
                    What::Preview,
                    PREVIEW_BESIDE,
                    None,
                    Control::Switch(self.preview.open),
                ),
                row(
                    What::Bars,
                    words::sizes::BARS,
                    Some(words::sizes::BARS_WHY),
                    Control::Switch(c.bars),
                ),
            ],
        }
    }

    /// How an accent looks among the others.
    fn swatch(&self, accent: Accent) -> u32 {
        theme::own_accent(accent).unwrap_or_else(|| {
            theme::Theme::usual_accent(&self.controls.look.with(self.choices.theme, accent))
        })
    }

    /// Something was chosen in a row.
    fn take(&mut self, what: What, n: usize) {
        match what {
            What::Theme => self.choose(|c| c.theme = THEMES[n].0),
            What::Accent => self.choose(|c| c.accent = ACCENTS[n]),
            What::Text => self.choose(|c| c.text = n),
            What::Movement => self.choose(|c| c.movement = MOVES[n].0),
            What::Tempo => self.choose(|c| c.tempo = TEMPOS[n].0),
            What::Language => self.choose(|c| c.speaks = LANGUAGES[n].0),
            What::Lines => self.choose(|c| c.lines = LINES[n]),
            What::Pictures(list) => {
                self.resized();
                self.choose(|c| c.sizes = c.sizes.with(list, n as u32));
            }
            What::Space => self.choose(|c| c.space = SPACES[n].0),
            What::Folders => self.choose(|c| c.folders = FOLDERS[n].0),
            What::Places => self.choose(|c| c.places = PLACES[n].0),
            What::Hidden => self.switch_hidden(),
            What::Weigh => return self.switch_weigh(),
            What::HiddenLine => self.choose(|c| c.hidden_line = !c.hidden_line),
            What::Ticks => self.choose(|c| c.ticks = !c.ticks),
            What::Bars => self.choose(|c| c.bars = !c.bars),
            What::List => self.choose(|c| c.look.list = n == 1),
            What::OrderBy => self.choose(|c| c.look.order.by = COLUMNS[n].0),
            What::Direction => self.choose(|c| c.look.order.descending = n == 1),
            What::Group => self.choose(|c| c.look.order.group = COLUMN_GROUPS[n]),
            What::Dirs => self.choose(|c| c.look.order.dirs = DIRS[n].0),
            What::Reset => self.reset_owns(),
            What::Start => self.restore = n == 1,
            What::Recent => {
                self.choose(|c| c.recent = !c.recent);
                self.ask_recent();
            }
            What::Directly => self.choose(|c| {
                c.programs_chosen = true;
                programs::show_directly(&mut c.programs, n);
            }),
            What::Program(i) => {
                let to = match n {
                    0 => i.checked_sub(1),
                    1 => Some(i + 1).filter(|&to| to < self.choices.programs.len()),
                    _ => None,
                };
                self.choose(|c| c.programs_chosen = true);
                self.choose(|c| match (to, c.programs.get_mut(i)) {
                    (Some(to), _) => c.programs.swap(i, to),
                    (None, Some(p)) if n == 2 => p.direct = !p.direct,
                    _ => {}
                });
                // The keys stay with what they moved.
                if let (Some(to), Some(s)) = (to, &mut self.settings) {
                    s.places.moved(What::Program(i), What::Program(to));
                }
            }
            What::MenuOf => {
                if let Some(s) = &mut self.settings {
                    (s.places.list, s.places.scroll) = (n, 0.0);
                }
            }
            What::MenuRow(i) => match n {
                0 if i > 0 => return self.take_to(what, i - 1),
                1 => return self.take_to(what, i + 1),
                _ => {
                    if let Some(which) = self.menu_on_page() {
                        self.choose(|c| c.menus.of_mut(which).switch(i));
                    }
                }
            },
            What::MenuUsual => {
                if let Some(which) = self.menu_on_page() {
                    self.choose(|c| *c.menus.of_mut(which) = Rows::usual(which));
                }
            }
            What::InPlace(switch) => return self.switch_in_place(switch),
            What::ThisCopy => return self.use_this_copy(),
            What::Wheel => self.choose(|c| c.wheel = WHEELS[n].0),
            What::Preview => self.toggle_preview(),
        }
        self.save_soon();
        self.settings_changed();
    }
}

impl Settings {
    fn redraw(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }
}

pub fn size_of_client(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut r) };
    (r.right.max(0) as u32, r.bottom.max(0) as u32)
}

/// Which one of them it is.
fn place<T: PartialEq>(all: &[T], one: T) -> usize {
    all.iter().position(|a| *a == one).unwrap_or(0)
}

/// The list on the page about the right-click menu that is about programs. Those before it are `rows::ALL`.
const PROGRAMS_LIST: usize = rows::ALL.len();
const MENU_LISTS: [Text; PROGRAMS_LIST + 1] = [MENU_FILES, MENU_FOLDERS, MENU_PLACE, MENU_PROGRAMS];

/// The rows of one of our menus, as they are in the settings.
fn menu_rows(rows: &Rows, which: Which) -> impl Iterator<Item = Row> {
    let last = rows.all().len() - 1;
    rows.all().iter().enumerate().map(move |(i, &(entry, on))| {
        let (title, why) = entry_words(entry, which);
        Row {
            what: What::MenuRow(i),
            head: String::new(),
            title,
            text: why.map_or(String::new(), |t| t.now().into()),
            control: Control::Ordered {
                on: (entry != Entry::Whole).then_some(on),
                up: i > 0,
                down: i < last,
            },
        }
    })
}

/// What a row of a menu is called, and when it is there if that is not always.
fn entry_words(entry: Entry, which: Which) -> (String, Option<Text>) {
    let (title, why) = match entry {
        Entry::Archive if which == Which::Files => {
            let both = [archives::COMPRESS_TO, archives::EXTRACT].map(Text::now);
            return (both.join(" / "), None);
        }
        Entry::Archive => (archives::COMPRESS_TO, None),
        Entry::Open => (common::OPEN, None),
        Entry::OpenTab => (menus::OPEN_TAB, None),
        Entry::OpenOther => (menus::OPEN_OTHER, None),
        Entry::OpenWith => (menus::OPEN_WITH, None),
        Entry::Admin => (menus::ADMIN, Some(MENU_ONLY_PROGRAMS)),
        Entry::Eject => (menus::EJECT, Some(MENU_ONLY_DRIVES)),
        Entry::ShowIn => (menus::SHOW_IN, Some(MENU_ONLY_RESULTS)),
        Entry::Paste => (common::PASTE, None),
        Entry::CopyPath => (menus::COPY_PATH, None),
        Entry::Pin => (words::controls::PIN, None),
        Entry::Enclose => (menus::ENCLOSE, None),
        Entry::New => (words::controls::NEW, None),
        Entry::Undo => (common::UNDO, None),
        Entry::Sort => (menus::ORDER_BY, None),
        Entry::Group => (GROUP_BY, None),
        Entry::Grid => (common::GRID, None),
        Entry::List => (common::LIST, None),
        Entry::LikeAll => (words::controls::LIKE_ALL, None),
        Entry::SelectAll => (words::controls::SELECT_ALL, None),
        Entry::Refresh => (common::REFRESH, None),
        Entry::EmptyBin => (words::controls::EMPTY_BIN, Some(MENU_ONLY_BIN)),
        Entry::Programs => (menus::FROM_OTHERS, Some(MENU_WHICH_PROGRAMS)),
        Entry::Unblock => (menus::UNBLOCK, Some(MENU_ONLY_BLOCKED)),
        Entry::Hide => (menus::HIDE, None),
        Entry::ShowAgain => (menus::SHOW_AGAIN, Some(MENU_ONLY_HIDDEN)),
        Entry::WhoUses => (words::busy::WHO, None),
        Entry::Properties => (menus::PROPERTIES, None),
        Entry::Whole => (menus::WHOLE, Some(MENU_ALWAYS)),
    };
    (title.now().into(), why)
}

fn intro(page: Page, list: usize) -> &'static str {
    match page {
        Page::Order => ORDER_INTRO.now(),
        Page::Windows => WINDOWS_INTRO.now(),
        Page::Menu if list == PROGRAMS_LIST => MENU_INTRO.now(),
        Page::Menu => MENU_ROWS_INTRO.now(),
        _ => "",
    }
}

/// Of the pages, in their order.
const NAMES: [Text; 7] = [LOOK, FILES, ORDER, START, WINDOWS, MENU, MOUSE];
/// So many programs shown directly can be chosen as a number.
const MOST_DIRECT: usize = 6;
const LANGUAGES: [(Speaks, Text); 3] = [
    (Speaks::Windows, common::AS_WINDOWS),
    // Each in its own language, so that everyone finds their own.
    (Speaks::Only(Language::Italian), Text::same("Italiano")),
    (Speaks::Only(Language::English), Text::same("English")),
];
const THEMES: [(Theme, Text); 5] = [
    (Theme::Windows, common::AS_WINDOWS),
    (Theme::Dark, DARK),
    (Theme::Light, LIGHT),
    (Theme::FrostedLight, FROSTED_LIGHT),
    (Theme::FrostedDark, FROSTED_DARK),
];
pub const FOLDERS: [(Looks, Text); 4] = [
    (Looks::Top, LOOK_TOP),
    (Looks::Fan, LOOK_FAN),
    (Looks::Inside, LOOK_INSIDE),
    (Looks::Shut, LOOK_NONE),
];
const MOVES: [(Movement, Text); 3] = [
    (Movement::Off, MOVES_NOT),
    (Movement::Comet, AS_COMET),
    (Movement::Glint, AS_GLINT),
];
const TEMPOS: [(Tempo, Text); 4] = [
    (Tempo::Quick, QUICK),
    (Tempo::Usual, USUAL),
    (Tempo::Slow, SLOW),
    (Tempo::Springy, SPRINGY),
];
pub const PLACES: [(Icons, Text); 3] = [
    (Icons::One, ICONS_ONE),
    (Icons::Lines, ICONS_LINES),
    (Icons::Full, ICONS_FULL),
];
const SIZES: [Text; TEXTS.len()] = [SMALL, NORMAL, MEDIUM, LARGE, LARGER, VERY_LARGE, LARGEST];
fn group_text(by: Option<Column>) -> Text {
    let named = COLUMNS.iter().find(|c| Some(c.0) == by);
    named.map_or(NONE, |c| c.1)
}
/// Those that every file has something for.
const COLUMNS: [(Column, Text); EVERYWHERE] = [
    (Column::Name, common::NAME),
    (Column::Date, common::CHANGED),
    (Column::Type, common::TYPE),
    (Column::Size, common::SIZE),
    (Column::Created, columns::CREATED),
];
/// The first of `GROUPS`, which are the same ones, and none.
const COLUMN_GROUPS: [Option<Column>; EVERYWHERE + 1] = {
    let mut out = [None; EVERYWHERE + 1];
    let mut n = 1;
    while n <= EVERYWHERE {
        out[n] = Some(COLUMNS[n - 1].0);
        n += 1;
    }
    out
};
const DIRS: [(Dirs, Text); 3] = [
    (Dirs::First, common::FOLDERS_FIRST),
    (Dirs::Mixed, common::MIXED),
    (Dirs::Last, common::FILES_FIRST),
];
const WHEELS: [(Wheel, Text); 4] = [
    (Wheel::Short, SHORT),
    (Wheel::Normal, NORMAL),
    (Wheel::Long, LONG),
    (Wheel::Windows, common::AS_WINDOWS),
];
