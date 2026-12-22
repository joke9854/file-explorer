//! The window: input, loading folders, and deciding when to draw.

mod folder;
mod icons;
mod render;
mod shell;
mod system;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use file_explorer::field::{Field, Go};
use file_explorer::format;
use file_explorer::frame::{self, Frame, Shown, Widths};
use file_explorer::grid::Rect;
use file_explorer::history::{History, Visit};
use file_explorer::listing::{self, Column, Kind, Listing, Location, Order};
use file_explorer::path;
use file_explorer::sidebar::{Drive, Place, Sidebar, Spot};
use file_explorer::view::{Move, View};
use file_explorer::wheel;
use folder::{Folder, Loaded};
use icons::{Icon, Loader, Picture};
use render::{Bar, Hit, LINE_BEFORE, PART_GAP, PART_PAD, Renderer, Scene};

const NEWS: u32 = WM_APP + 1;
const TIMER_LOADING: usize = 1;
const TIMER_RETRY: usize = 2;
const TIMER_CARET: usize = 3;
const TIMER_TIP: usize = 4;
/// Folders that open faster than this never show "Loading", which would only flicker.
const LOADING_DELAY: u32 = 150;

/// Drives are asked for their free space at most this often.
const DRIVES_AGAIN: Duration = Duration::from_secs(10);

/// What workers tell the window.
enum News {
    Loaded(Loaded),
    /// The items, sorted differently, with the version they were made from.
    Sorted(u64, Order, Listing),
    Icon(Icon, Option<Picture>),
    TypeName,
    Places(Vec<Place>),
    Drives(Vec<Drive>),
    Drive(Drive),
    /// A shortcut opened in the folder with this number leads to another folder.
    Shortcut(u64, PathBuf),
    /// Where a typed path leads.
    Found(u64, shell::Target),
}

/// Lets a worker send news and wake up the window.
#[derive(Clone)]
struct Post {
    sender: Sender<News>,
    window: usize,
}

impl Post {
    fn send(&self, news: News) {
        let _ = self.sender.send(news);
        let _ = unsafe { PostMessageW(Some(self.window()), NEWS, WPARAM(0), LPARAM(0)) };
    }

    fn window(&self) -> HWND {
        HWND(self.window as *mut _)
    }
}

/// The path being typed.
struct Edit {
    field: Field,
    problem: Option<String>,
    /// Number of the answer it waits for.
    ticket: u64,
    caret: bool,
    selecting: bool,
}

/// A line between two column titles being dragged.
struct Drag {
    column: Column,
    /// From the mouse to the line.
    offset: f32,
    began: Vec<Shown>,
}

struct App {
    hwnd: HWND,
    renderer: Option<Renderer>,
    view: View,
    history: History,
    show_hidden: bool,
    order: Arc<Mutex<Order>>,
    /// The order of the items on screen, until they are sorted anew.
    shown_order: Order,
    /// Counts replacements of the items.
    version: u64,
    /// The folder the items came from, and its number. While loading that is still the last one.
    shown: (u64, Location),
    sorting: bool,
    sidebar: Sidebar,
    drives_asked: Option<Instant>,
    loader: Option<Loader>,

    parts: Vec<(String, Location)>,
    /// Empty until measured.
    part_widths: Vec<f32>,
    part_places: Vec<(usize, Rect)>,
    path_box: Rect,
    edit: Option<Edit>,
    tickets: u64,

    /// Counts requests; results of older ones are ignored and their work stops.
    generation: Arc<AtomicU64>,
    folder: Option<Folder>,
    post: Post,
    receiver: Receiver<News>,
    loading: bool,
    message: Option<String>,

    hover: Option<Hit>,
    pressed: Option<Hit>,
    /// Distance from the top of the scrollbar's handle to where it was grabbed.
    grab: Option<f32>,
    widths: Widths,
    drag: Option<Drag>,
    /// The item whose full name is shown, and where the mouse was.
    tip: Option<(usize, f32, f32)>,
    mouse: (f32, f32),
    tracking: bool,
    typed: Vec<u16>,
    /// The last step of the mouse wheel or touchpad.
    wheel_step: Option<wheel::Step>,
    typed_at: Instant,

    last_tick: Instant,
    stats: Stats,
    bench: Option<Bench>,
}

#[derive(Default)]
struct Stats {
    shown: bool,
    startup: Option<f64>,
    listing: f64,
    frame: f64,
}

/// `--bench <file>`: scrolls through the folder, writes what it measured, and closes.
struct Bench {
    output: PathBuf,
    frames: Vec<f64>,
    intervals: Vec<f64>,
    /// What was found out about the grid, while measuring the list.
    report: String,
}

/// What the command line asks for.
#[derive(Default)]
struct Options {
    bench: Option<PathBuf>,
    list: bool,
    /// Only to measure what icons cost.
    no_icons: bool,
}

const BENCH_FRAMES: usize = 240;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app, unless Windows called us back while it was already in use.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run() {
    let mut start = None;
    let mut options = Options::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--bench" {
            options.bench = args.next().map(PathBuf::from);
        } else if a == "--list" {
            options.list = true;
        } else if a == "--no-icons" {
            options.no_icons = true;
        } else {
            start = Some(PathBuf::from(a));
        }
    }
    let start = start
        .and_then(|p| std::path::absolute(p).ok())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .map_or(Location::Drives, Location::Folder);
    if let Err(e) = start_window(start, options) {
        let text = HSTRING::from(format!("The window could not be opened.\n\n{e}"));
        unsafe { MessageBoxW(None, &text, w!("File explorer"), MB_ICONERROR) };
    }
}

fn start_window(start: Location, options: Options) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("FileExplorerWindow"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            w!("File explorer"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance),
            None,
        )?;
        let dark = 1u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            4,
        );

        // Without this, a card reader without a card would bring up a dialog.
        SetErrorMode(SEM_FAILCRITICALERRORS);
        let (sender, receiver) = channel();
        let post = Post {
            sender,
            window: hwnd.0 as usize,
        };
        let mut app = App {
            hwnd,
            renderer: None,
            view: View::default(),
            history: History::new(Visit::new(start)),
            show_hidden: false,
            order: Default::default(),
            shown_order: Order::default(),
            version: 0,
            shown: (0, Location::Drives),
            sorting: false,
            sidebar: Sidebar::default(),
            drives_asked: None,
            loader: (!options.no_icons).then(|| Loader::new(post.clone())),
            parts: Vec::new(),
            part_widths: Vec::new(),
            part_places: Vec::new(),
            path_box: Rect::default(),
            edit: None,
            tickets: 0,
            generation: Default::default(),
            folder: None,
            post,
            receiver,
            loading: false,
            message: None,
            hover: None,
            pressed: None,
            grab: None,
            widths: Widths::default(),
            drag: None,
            tip: None,
            mouse: (-1.0, -1.0),
            tracking: false,
            typed: Vec::new(),
            wheel_step: None,
            typed_at: Instant::now(),
            last_tick: Instant::now(),
            stats: Stats::default(),
            bench: options.bench.map(|output| Bench {
                output,
                frames: vec![],
                intervals: vec![],
                report: String::new(),
            }),
        };
        // Read the folder while the graphics start, so the first picture has content.
        app.view.set_list(options.list);
        app.load();
        app.ask_drives();
        app.renderer = Some(Renderer::new(hwnd, app.client_size(), app.dpi())?);
        app.fit();
        let limit = Instant::now() + Duration::from_millis(60);
        while app.loading {
            let left = limit.saturating_duration_since(Instant::now());
            let Ok(news) = app.receiver.recv_timeout(left) else {
                break;
            };
            app.news(news);
        }
        app.paint();
        // Waking up the shell takes a while, and the first picture does not wait for it.
        shell::ask_places(app.post.clone());
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = ShowWindow(hwnd, SW_SHOWDEFAULT);

        let mut message = MSG::default();
        loop {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if with_app(App::animate) != Some(true) {
                let _ = WaitMessage();
            }
        }
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_DESTROY => {
                // Let go of the graphics now: at process exit the drivers are already unloading.
                let app = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()));
                drop(app);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DPICHANGED => {
                // Windows suggests a size that looks the same on the new screen.
                let r = *(lp.0 as *const RECT);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                with_app(App::paint);
                return LRESULT(0);
            }
            _ => {}
        }
        match with_app(|app| app.handle(msg, wp, lp)).flatten() {
            Some(result) => result,
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn point(lp: LPARAM) -> POINT {
    POINT {
        x: lp.0 as i16 as i32,
        y: (lp.0 >> 16) as i16 as i32,
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

impl App {
    fn handle(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_PAINT => {
                self.paint();
                let _ = unsafe { ValidateRect(Some(self.hwnd), None) };
            }
            WM_SIZE => {
                if wp.0 as u32 != SIZE_MINIMIZED {
                    self.paint();
                }
            }
            NEWS => {
                while let Ok(news) = self.receiver.try_recv() {
                    self.news(news);
                }
            }
            WM_ACTIVATE => {
                if wp.0 & 0xFFFF != 0 {
                    self.ask_drives();
                }
                return None;
            }
            WM_DEVICECHANGE => return self.device_change(wp.0 as u32, lp),
            WM_SETCURSOR => {
                let shape = match self.hover {
                    _ if lp.0 as u32 & 0xFFFF != HTCLIENT => return None,
                    _ if self.drag.is_some() => IDC_SIZEWE,
                    Some(Hit::Line(_)) => IDC_SIZEWE,
                    Some(Hit::Path) if self.edit.is_some() => IDC_IBEAM,
                    _ => return None,
                };
                unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
                return Some(LRESULT(1));
            }
            WM_TIMER if wp.0 == TIMER_CARET => {
                if let Some(e) = &mut self.edit {
                    e.caret = !e.caret;
                    self.redraw();
                } else {
                    let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_CARET) };
                }
            }
            WM_TIMER if wp.0 == TIMER_TIP => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_TIP) };
                self.show_tip();
            }
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(self.hwnd), wp.0) };
                if wp.0 == TIMER_LOADING && self.loading {
                    self.message = Some("Loading…".into());
                }
                self.redraw();
            }
            WM_MOUSEMOVE => self.mouse_move(point(lp)),
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.set_hover(None);
            }
            WM_LBUTTONDOWN => self.mouse_down(point(lp)),
            WM_LBUTTONUP => self.mouse_up(point(lp)),
            WM_LBUTTONDBLCLK => {
                let (x, y) = self.to_view(point(lp));
                match self.hit(x, y) {
                    Some(Hit::Path) if self.edit.is_some() => self.edit_key(VK_A, true),
                    Some(Hit::Line(column)) => self.fit_column(column),
                    Some(Hit::Item(i)) if self.view.selected == Some(i) => self.open_selected(),
                    // A fast second click on a button is just another click.
                    _ => self.mouse_down(point(lp)),
                }
            }
            WM_CAPTURECHANGED => {
                self.grab = None;
                self.drag = None;
                if let Some(e) = &mut self.edit {
                    e.selecting = false;
                }
            }
            WM_XBUTTONUP => {
                match (wp.0 >> 16) as u16 {
                    XBUTTON1 => self.back(),
                    XBUTTON2 => self.forward(),
                    _ => return None,
                }
                return Some(LRESULT(1));
            }
            WM_MOUSEWHEEL => self.wheel((wp.0 >> 16) as i16, point(lp)),
            WM_KEYDOWN => return self.key(VIRTUAL_KEY(wp.0 as u16)).then_some(LRESULT(0)),
            WM_SYSKEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_LEFT => self.back(),
                VK_RIGHT => self.forward(),
                VK_UP => self.up(),
                VK_D => self.edit_path(),
                VK_1 => self.sort_by(Column::Name),
                VK_2 => self.sort_by(Column::Date),
                VK_3 => self.sort_by(Column::Type),
                VK_4 => self.sort_by(Column::Size),
                _ => return None,
            },
            // Windows would beep, since no menu has these letters.
            WM_SYSCHAR if matches!(wp.0 as u8, b'1'..=b'4' | b'd' | b'D') => {}
            WM_CHAR => self.type_char(wp.0 as u16),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    // Loading ---------------------------------------------------------------

    /// Starts reading the current folder. The window stays usable meanwhile.
    fn load(&mut self) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.loading = true;
        self.hide_tip();
        self.hover = None;
        self.typed.clear();
        self.edit = None;
        self.parts = path::parts(&self.history.current().location);
        self.part_widths.clear();
        unsafe { SetTimer(Some(self.hwnd), TIMER_LOADING, LOADING_DELAY, None) };
        self.update_title();
        let request = folder::Request {
            generation,
            location: self.history.current().location.clone(),
            show_hidden: self.show_hidden,
            order: self.order.clone(),
        };
        // Replacing the old one stops it.
        self.folder = Folder::open(self.post.clone(), self.generation.clone(), request).ok();
        self.redraw();
    }

    fn news(&mut self, news: News) {
        match news {
            News::Loaded(loaded) => self.loaded(loaded),
            News::Sorted(version, order, items) => self.sorted(version, order, items),
            News::Icon(icon, picture) => {
                if let Some(r) = &mut self.renderer {
                    let _ = r.add_icon(icon, picture.as_ref());
                }
                self.redraw();
            }
            News::TypeName => self.redraw(),
            News::Places(places) => {
                self.sidebar.places = places;
                self.redraw();
            }
            News::Drives(drives) => {
                self.sidebar.set_drives(drives);
                self.drives_changed();
                self.leave_removed_drive();
            }
            News::Drive(drive) => {
                if self.sidebar.learn(drive) {
                    self.drives_changed();
                }
            }
            News::Shortcut(generation, folder) => {
                if generation == self.generation.load(Ordering::Relaxed) {
                    self.go(Visit::new(Location::Folder(folder)));
                }
            }
            News::Found(ticket, target) => self.found(ticket, target),
        }
    }

    fn loaded(&mut self, loaded: Loaded) {
        if loaded.generation != self.generation.load(Ordering::Relaxed) {
            return;
        }
        if loaded.result.is_err() && self.leave_removed_drive() {
            return;
        }
        self.stats.listing = loaded.took.as_secs_f64() * 1000.0;
        let (items, message) = match loaded.result {
            Ok(items) if items.is_empty() => (items, Some("This folder is empty.".into())),
            Ok(items) => (items, None),
            Err(e) => (Listing::default(), Some(explain(&e))),
        };
        if loaded.update && items == self.view.items && message == self.message {
            return;
        }
        self.loading = false;
        self.message = message;
        self.shown_order = loaded.order;
        self.version += 1;
        if loaded.update {
            self.view.update(items);
            self.items_replaced();
            self.measure_selection();
            self.rehover();
        } else {
            let visit = self.history.current();
            self.shown = (loaded.generation, visit.location.clone());
            if let Some(r) = &mut self.renderer {
                r.forget_icons(loaded.generation);
            }
            self.view
                .show(items, visit.scroll, visit.selected.as_deref());
            self.items_replaced();
            self.selection_changed(false);
        }
        self.sort_if_needed();
        self.redraw();
    }

    fn items_replaced(&mut self) {
        self.hide_tip();
        if let Some(r) = &mut self.renderer {
            r.forget_names();
        }
    }

    // Sorting ---------------------------------------------------------------

    fn sort_by(&mut self, column: Column) {
        {
            let mut order = self.order.lock().unwrap();
            *order = order.click(column);
        }
        self.sort_if_needed();
        self.redraw();
    }

    /// Sorts in the background if the items are not in the order that was asked for.
    fn sort_if_needed(&mut self) {
        let order = *self.order.lock().unwrap();
        let drives = self.history.current().location == Location::Drives;
        if self.loading || self.sorting || drives || order == self.shown_order {
            return;
        }
        self.sorting = true;
        let (mut items, version, post) = (self.view.items.clone(), self.version, self.post.clone());
        std::thread::spawn(move || {
            folder::sort(&mut items, order);
            post.send(News::Sorted(version, order, items));
        });
    }

    fn sorted(&mut self, version: u64, order: Order, items: Listing) {
        self.sorting = false;
        // If the items changed meanwhile, this is about the past: sort again.
        if version == self.version && !self.loading {
            self.version += 1;
            self.shown_order = order;
            let selected = self.view.selected.map(|i| self.view.items.name(i).to_vec());
            self.view.show(items, 0.0, selected.as_deref());
            self.items_replaced();
            self.selection_changed(false);
            self.rehover();
        }
        self.sort_if_needed();
    }

    // Drives ----------------------------------------------------------------

    /// Finds out which drives there are and how full, unless that was done just now.
    fn ask_drives(&mut self) {
        if self.drives_asked.is_none_or(|t| t.elapsed() > DRIVES_AGAIN) {
            self.drives_asked = Some(Instant::now());
            shell::ask_drives(self.post.clone());
        }
    }

    /// When the drive we are on is gone, shows the drives that are left. A folder that was
    /// deleted from a drive that is still there says so instead.
    fn leave_removed_drive(&mut self) -> bool {
        let here = &self.history.current().location;
        let gone = |place: &Location| place.drive().is_some_and(|d| !shell::drive_exists(d));
        if !gone(here) {
            return false;
        }
        self.history.leave(Visit::new(Location::Drives), gone);
        self.drives_asked = None;
        self.ask_drives();
        self.load();
        true
    }

    fn drives_changed(&mut self) {
        let here = &self.history.current().location;
        if *here == Location::Drives {
            // Drives are shown with their names.
            self.items_replaced();
            self.measure_selection();
        }
        self.scroll_sidebar(0.0);
        self.redraw();
    }

    fn device_change(&mut self, event: u32, lp: LPARAM) -> Option<LRESULT> {
        if lp.0 == 0 {
            return None;
        }
        let kind = unsafe { (*(lp.0 as *const DEV_BROADCAST_HDR)).dbch_devicetype };
        match event {
            DBT_DEVICEQUERYREMOVE if kind == DBT_DEVTYP_HANDLE => {
                // Someone wants to take out the drive we are showing: do not hold on to it.
                if let Some(folder) = self.folder.take() {
                    folder.let_go();
                }
            }
            DBT_DEVICEQUERYREMOVEFAILED if kind == DBT_DEVTYP_HANDLE => self.refresh(),
            DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE => {
                self.drives_asked = None;
                self.ask_drives();
                let here = &self.history.current().location;
                if *here == Location::Drives || self.folder.is_none() {
                    self.refresh();
                }
            }
            _ => return None,
        }
        // TRUE: go ahead.
        Some(LRESULT(1))
    }

    fn remember(&mut self) {
        // While loading, the view still shows the previous folder.
        if self.loading {
            return;
        }
        let selected = self.view.selected.map(|i| self.view.items.name(i).to_vec());
        let scroll = self.view.scroll;
        let visit = self.history.current_mut();
        (visit.scroll, visit.selected) = (scroll, selected);
    }

    fn go(&mut self, visit: Visit) {
        self.remember();
        self.history.go(visit);
        self.load();
    }

    fn back(&mut self) {
        self.remember();
        if self.history.back() {
            self.load();
        }
    }

    fn forward(&mut self) {
        self.remember();
        if self.history.forward() {
            self.load();
        }
    }

    fn up(&mut self) {
        let here = &self.history.current().location;
        if let Some(parent) = here.parent() {
            let selected = here.name();
            self.go(Visit {
                selected,
                ..Visit::new(parent)
            });
        }
    }

    fn refresh(&mut self) {
        self.drives_asked = None;
        self.ask_drives();
        self.remember();
        self.load();
    }

    fn open_selected(&mut self) {
        let Some(i) = self.view.selected.filter(|_| !self.loading) else {
            return;
        };
        let name = PathBuf::from(listing::os_string(self.view.items.name(i)));
        let path = match &self.history.current().location {
            Location::Drives => name,
            Location::Folder(p) => p.join(name),
        };
        match self.view.items.kind(i) {
            Kind::File => {
                let generation = self.generation.load(Ordering::Relaxed);
                shell::open(path, self.post.clone(), generation);
            }
            _ => self.go(Visit::new(Location::Folder(path))),
        }
    }

    fn update_title(&self) {
        let title = match &self.history.current().location {
            Location::Drives => path::DRIVES.into(),
            Location::Folder(p) => p.file_name().unwrap_or(p.as_os_str()).to_string_lossy(),
        };
        let _ = unsafe { SetWindowTextW(self.hwnd, &HSTRING::from(&*title)) };
    }

    // Input -----------------------------------------------------------------

    fn to_view(&self, p: POINT) -> (f32, f32) {
        let scale = 96.0 / self.dpi();
        (p.x as f32 * scale, p.y as f32 * scale)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let frame = self.frame();
        if y < frame::TOOLBAR {
            let buttons = [Hit::Back, Hit::Forward, Hit::Up];
            if let Some(n) = (0..3).find(|&n| frame.button(n).contains(x, y)) {
                return Some(buttons[n]);
            }
            if frame.switch().contains(x, y) {
                return Some(Hit::Switch);
            }
            if self.edit.is_none()
                && let Some((i, _)) = self.part_places.iter().find(|p| p.1.contains(x, y))
            {
                return Some(Hit::Part(*i));
            }
            return self.path_box.contains(x, y).then_some(Hit::Path);
        }
        let side = frame.sidebar();
        if side.contains(x, y) {
            return self.sidebar.hit(x, y - side.y, side.w).map(Hit::Side);
        }
        let header = frame.header();
        if header.contains(x, y) {
            let x = x - header.x;
            let list = self.view.grid.list;
            let columns = frame::columns(list, self.view.grid.width, &self.widths);
            let near = |c: &&Shown| (x - (c.1 + c.2 - LINE_BEFORE)).abs() <= 5.0;
            if list && let Some(line) = columns.iter().find(near) {
                return Some(Hit::Line(line.0));
            }
            return columns
                .into_iter()
                .find(|c| x >= c.1 && x < c.1 + c.2)
                .map(|c| Hit::Column(c.0));
        }
        let items = frame.items();
        if x >= items.x + items.w {
            return Some(Hit::Scrollbar);
        }
        if self.loading {
            return None;
        }
        self.view
            .grid
            .hit(x - items.x, y - items.y, self.view.scroll)
            .map(Hit::Item)
    }

    /// Finds out again what is under the mouse, after things moved below it.
    fn rehover(&mut self) {
        if self.tracking {
            let mut p = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(self.hwnd, &mut p);
            }
            let (x, y) = self.to_view(p);
            self.hover = self.hit(x, y);
        }
    }

    fn set_hover(&mut self, hit: Option<Hit>) {
        if self.hover != hit {
            self.hide_tip();
            self.hover = hit;
            self.redraw();
        }
    }

    fn mouse_move(&mut self, p: POINT) {
        if !self.tracking {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            self.tracking = unsafe { TrackMouseEvent(&mut track) }.is_ok();
        }
        let (x, y) = self.to_view(p);
        // Windows also sends this when the mouse did not move.
        if self.mouse != (x, y) {
            self.mouse = (x, y);
            if self.tip.is_none() && self.view.grid.list {
                let time = tip_delay();
                unsafe { SetTimer(Some(self.hwnd), TIMER_TIP, time, None) };
            }
        }
        if let Some(d) = &self.drag {
            let items = self.frame().items();
            let start = d
                .began
                .iter()
                .find(|c| c.0 == d.column)
                .map_or(0.0, |c| c.1);
            let wanted = x + d.offset - items.x - start;
            self.widths = self.widths.drag(&d.began, d.column, wanted, items.w);
            self.redraw();
            return;
        }
        if self.edit.as_ref().is_some_and(|e| e.selecting) {
            self.edit_mouse(x, true);
            return;
        }
        if let (Some(grab), Some(thumb)) = (self.grab, self.thumb()) {
            let travel = self.view.grid.height - thumb.h;
            let part = ((y - self.frame().items().y - grab) / travel.max(1.0)) as f64;
            self.view.jump(part * self.view.grid.max_scroll());
            self.redraw();
        } else {
            let hit = self.hit(x, y);
            self.set_hover(hit);
        }
    }

    fn mouse_down(&mut self, p: POINT) {
        let (x, y) = self.to_view(p);
        let hit = self.hit(x, y);
        self.hide_tip();
        self.pressed = hit;
        if self.edit.is_some() {
            if hit == Some(Hit::Path) {
                self.edit_mouse(x, held(VK_SHIFT));
                if let Some(e) = &mut self.edit {
                    e.selecting = true;
                }
                unsafe { SetCapture(self.hwnd) };
                return;
            }
            self.stop_editing();
        }
        match hit {
            Some(Hit::Scrollbar) => {
                let Some(thumb) = self.thumb() else { return };
                if y >= thumb.y && y < thumb.y + thumb.h {
                    self.grab = Some(y - thumb.y);
                    unsafe { SetCapture(self.hwnd) };
                } else {
                    let page = self.view.grid.height as f64 * 0.9;
                    self.view.glide_by(if y < thumb.y { -page } else { page });
                    self.start_moving();
                }
            }
            Some(Hit::Line(column)) => {
                let items = self.frame().items();
                let began = frame::columns(true, items.w, &self.widths);
                if let Some(c) = began.iter().find(|c| c.0 == column) {
                    self.drag = Some(Drag {
                        column,
                        offset: items.x + c.1 + c.2 - x,
                        began,
                    });
                    unsafe { SetCapture(self.hwnd) };
                }
            }
            Some(Hit::Item(i)) => {
                self.view.selected = Some(i);
                self.selection_changed(true);
            }
            None if !self.loading && self.frame().items().contains(x, y) => {
                self.view.selected = None;
                self.selection_changed(true);
            }
            _ => {}
        }
    }

    fn mouse_up(&mut self, p: POINT) {
        let selecting = self.edit.as_ref().is_some_and(|e| e.selecting);
        if self.grab.take().is_some() || self.drag.take().is_some() || selecting {
            // Also ends selecting, in WM_CAPTURECHANGED or right here.
            let _ = unsafe { ReleaseCapture() };
            if let Some(e) = &mut self.edit {
                e.selecting = false;
            }
            self.pressed = None;
            return;
        }
        let (x, y) = self.to_view(p);
        let hit = self.hit(x, y);
        if self.pressed.take() == hit {
            match hit {
                Some(Hit::Back) => self.back(),
                Some(Hit::Forward) => self.forward(),
                Some(Hit::Up) => self.up(),
                Some(Hit::Switch) => self.switch_view(),
                Some(Hit::Path) => self.edit_path(),
                Some(Hit::Column(c)) => self.sort_by(c),
                Some(Hit::Part(i)) => {
                    let place = self.parts.get(i).map(|p| p.1.clone());
                    self.go_to(place);
                }
                Some(Hit::Side(spot)) => {
                    let place = match spot {
                        Spot::Drives => Some(Location::Drives),
                        Spot::Place(i) => {
                            let place = self.sidebar.places.get(i);
                            place.map(|p| Location::Folder(p.path.clone()))
                        }
                        Spot::Drive(i) => {
                            let drive = self.sidebar.drives.get(i);
                            drive.map(|d| Location::Folder(PathBuf::from(&d.root)))
                        }
                    };
                    self.go_to(place);
                }
                _ => {}
            }
        }
    }

    /// Goes somewhere, or reads it again when already there. Going up selects where we were.
    fn go_to(&mut self, place: Option<Location>) {
        let Some(place) = place else { return };
        let here = &self.history.current().location;
        if *here == place {
            return self.refresh();
        }
        let mut below = here.clone();
        while let Some(up) = below.parent() {
            if up == place {
                break;
            }
            below = up;
        }
        let selected = below.parent().and_then(|_| below.name());
        self.go(Visit {
            selected,
            ..Visit::new(place)
        });
    }

    /// Makes a column as wide as its contents.
    fn fit_column(&mut self, column: Column) {
        let width = self.view.grid.width;
        let Some(r) = &mut self.renderer else { return };
        if let Ok(contents) = r.contents_width(&self.view, &self.sidebar, column) {
            let now = frame::columns(true, width, &self.widths);
            self.widths = self.widths.fit(&now, column, contents, width);
            self.redraw();
        }
    }

    /// The mouse has rested for a moment: shows the full name if it had to be cut.
    fn show_tip(&mut self) {
        let Some(Hit::Item(i)) = self.hover.filter(|_| self.view.grid.list) else {
            return;
        };
        let items = self.frame().items();
        let columns = frame::columns(true, items.w, &self.widths);
        let (x, y) = self.mouse;
        let on_name = x < items.x + columns[0].1 + columns[0].2;
        if on_name && self.renderer.as_ref().is_some_and(|r| r.is_cut(i)) {
            self.tip = Some((i, x, y));
            self.redraw();
        }
    }

    fn hide_tip(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_TIP) };
        if self.tip.take().is_some() {
            self.redraw();
        }
    }

    fn switch_view(&mut self) {
        self.hide_tip();
        let list = !self.view.grid.list;
        self.view.set_list(list);
        self.selection_changed(false);
        self.rehover();
    }

    fn scroll_sidebar(&mut self, by: f32) {
        self.sidebar.scroll_by(by, self.frame().sidebar().h);
    }

    // Typing a path ---------------------------------------------------------

    fn edit_path(&mut self) {
        let text = match &self.history.current().location {
            Location::Drives => Vec::new(),
            Location::Folder(p) => listing::wide(p.as_os_str()),
        };
        self.edit = Some(Edit {
            field: Field::new(text),
            problem: None,
            ticket: 0,
            caret: true,
            selecting: false,
        });
        self.edited();
    }

    fn stop_editing(&mut self) {
        self.edit = None;
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_CARET) };
        self.redraw();
    }

    /// The caret stays visible while it is being used.
    fn edited(&mut self) {
        if let Some(e) = &mut self.edit {
            e.caret = true;
            // Windows gives INFINITE when blinking is turned off.
            let time = unsafe { GetCaretBlinkTime() };
            if time != 0 && time != u32::MAX {
                unsafe { SetTimer(Some(self.hwnd), TIMER_CARET, time, None) };
            }
        }
        self.redraw();
    }

    fn edit_mouse(&mut self, x: f32, select: bool) {
        if let (Some(e), Some(r)) = (&mut self.edit, &self.renderer) {
            let at = r.edit_hit(self.path_box, &e.field, x);
            e.field.place(at, select);
        }
        self.edited();
    }

    fn edit_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) {
        let shift = held(VK_SHIFT);
        let hwnd = self.hwnd;
        let Some(e) = &mut self.edit else { return };
        let (left, right) = if ctrl {
            (Go::WordLeft, Go::WordRight)
        } else {
            (Go::Left, Go::Right)
        };
        let before = e.field.text().to_vec();
        match key {
            VK_ESCAPE => return self.stop_editing(),
            VK_RETURN => {
                self.tickets += 1;
                e.ticket = self.tickets;
                let here = self.history.current().location.clone();
                shell::find(before, here, self.post.clone(), e.ticket);
                return;
            }
            VK_LEFT => e.field.go(left, shift),
            VK_RIGHT => e.field.go(right, shift),
            VK_HOME => e.field.go(Go::Start, shift),
            VK_END => e.field.go(Go::End, shift),
            VK_BACK => e.field.delete(left),
            VK_DELETE => e.field.delete(right),
            VK_A | VK_L if ctrl => e.field.select_all(),
            VK_C | VK_X if ctrl => {
                if !e.field.selected().is_empty() {
                    system::copy(hwnd, e.field.selected());
                    if key == VK_X {
                        e.field.insert(&[]);
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(text) = system::paste(hwnd) {
                    e.field.insert(&text);
                }
            }
            _ => return,
        }
        if e.field.text() != before {
            e.problem = None;
            e.ticket = 0;
        }
        self.edited();
    }

    fn found(&mut self, ticket: u64, target: shell::Target) {
        let Some(e) = self.edit.as_mut().filter(|e| e.ticket == ticket) else {
            return;
        };
        match target {
            Ok((place, None)) => {
                self.stop_editing();
                self.go_to(Some(place));
            }
            Ok((place, selected)) => {
                self.stop_editing();
                self.go(Visit {
                    selected,
                    ..Visit::new(place)
                });
            }
            Err(problem) => {
                e.problem = Some(problem);
                self.edited();
            }
        }
    }

    fn wheel(&mut self, delta: i16, screen: POINT) {
        self.hide_tip();
        let mut lines = 3u32;
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                Some((&raw mut lines).cast()),
                Default::default(),
            );
        }
        let notch = match lines {
            u32::MAX => self.view.grid.height as f64 * 0.9,
            n => n as f64 * 36.0,
        };
        let mut source = INPUT_MESSAGE_SOURCE::default();
        let time = unsafe {
            let _ = GetCurrentInputMessageSource(&mut source);
            GetMessageTime() as u32
        };
        let known_touchpad = source.deviceType == IMDT_TOUCHPAD;
        let step = wheel::step(self.wheel_step, delta as i32, time, known_touchpad);
        self.wheel_step = Some(step);
        let distance = step.distance(notch);
        let mut p = screen;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        if self.frame().sidebar().contains(x, y) {
            self.scroll_sidebar(distance as f32);
            self.hover = self.hit(x, y);
            self.redraw();
            return;
        }
        if !step.touchpad {
            self.view.glide_by(distance);
            self.start_moving();
        } else {
            // Touchpads send many small steps that are already smooth.
            self.view.jump_by(distance);
        }
        self.hover = self.hit(x, y);
        self.redraw();
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        let ctrl = held(VK_CONTROL);
        self.hide_tip();
        let info = key == VK_F12 || (ctrl && key == VK_I);
        if self.edit.is_some() && !info && key != VK_F5 {
            self.edit_key(key, ctrl);
            return true;
        }
        let step = match key {
            VK_LEFT => Move::Left,
            VK_RIGHT => Move::Right,
            VK_UP => Move::Up,
            VK_DOWN => Move::Down,
            VK_PRIOR => Move::PageUp,
            VK_NEXT => Move::PageDown,
            VK_HOME => Move::First,
            VK_END => Move::Last,
            _ => {
                match key {
                    VK_RETURN => self.open_selected(),
                    VK_BACK => self.up(),
                    VK_F5 => self.refresh(),
                    VK_R if ctrl => self.refresh(),
                    VK_L if ctrl => self.edit_path(),
                    VK_G if ctrl => self.switch_view(),
                    VK_H if ctrl => {
                        self.show_hidden = !self.show_hidden;
                        self.refresh();
                    }
                    _ if info => {
                        self.stats.shown = !self.stats.shown;
                        self.redraw();
                    }
                    VK_ESCAPE => {
                        self.view.selected = None;
                        self.selection_changed(false);
                    }
                    _ => return false,
                }
                return true;
            }
        };
        if !self.loading {
            self.view.step(step);
            self.selection_changed(true);
        }
        true
    }

    fn type_char(&mut self, c: u16) {
        if let Some(e) = &mut self.edit {
            // Control characters are dropped by the field itself.
            if c >= 0x20 && c != 0x7F {
                e.field.insert(&[c]);
                e.problem = None;
                e.ticket = 0;
                self.edited();
            }
            return;
        }
        // A space can continue a search but not start one.
        if self.loading || c < 0x20 || c == 0x7F || held(VK_CONTROL) {
            return;
        }
        if self.typed_at.elapsed() > Duration::from_millis(900) {
            self.typed.clear();
        }
        self.typed_at = Instant::now();
        if c == 0x20 && self.typed.is_empty() {
            return;
        }
        self.typed.push(c);
        if self.view.type_ahead(&self.typed) {
            self.selection_changed(true);
        }
    }

    fn selection_changed(&mut self, smooth: bool) {
        let overflow = self.measure_selection();
        self.view.reveal(overflow, smooth);
        self.start_moving();
        self.redraw();
    }

    /// Makes room for the full name of the selected item.
    fn measure_selection(&mut self) -> f32 {
        let overflow = match &mut self.renderer {
            Some(r) => r
                .select(&self.view, &self.sidebar, &self.widths)
                .unwrap_or(0.0),
            None => 0.0,
        };
        self.view.set_overflow(overflow);
        overflow
    }

    // Drawing ---------------------------------------------------------------

    fn dpi(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32
    }

    fn client_size(&self) -> (u32, u32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right.max(0) as u32, r.bottom.max(0) as u32)
    }

    fn frame(&self) -> Frame {
        let (w, h) = self.client_size();
        let scale = 96.0 / self.dpi();
        Frame {
            width: w as f32 * scale,
            height: h as f32 * scale,
        }
    }

    /// Matches the contents to the window's current size.
    fn fit(&mut self) {
        let items = self.frame().items();
        self.view.resize(items.w, items.h);
        self.scroll_sidebar(0.0);
        // Names in the list wrap differently when the window gets wider.
        if self
            .renderer
            .as_mut()
            .is_some_and(|r| r.set_shape(&self.view.grid, &self.widths))
        {
            self.measure_selection();
        }
    }

    /// Places the parts of the path that fit.
    fn fit_path(&mut self, count: &str) {
        let frame = self.frame();
        let Some(r) = &self.renderer else { return };
        if self.part_widths.is_empty() {
            let width = |p: &(String, _)| (r.text_width(&p.0) + 2.0 * PART_PAD).ceil();
            self.part_widths = self.parts.iter().map(width).collect();
        }
        self.path_box = frame.path(r.text_width(count).ceil());
        self.part_places.clear();
        let bar = self.path_box;
        let with_gaps: Vec<f32> = self.part_widths.iter().map(|w| w + PART_GAP).collect();
        // The end stays free, to click for typing.
        let room = bar.w - 60.0;
        let first = path::first_part(&with_gaps, room);
        let mut x = bar.x + if first > 0 { 22.0 } else { 4.0 };
        for (i, w) in self.part_widths.iter().enumerate().skip(first) {
            let w = w.min((bar.x + bar.w - 24.0 - x).max(0.0));
            self.part_places.push((i, Rect { x, w, ..bar }));
            x += w + PART_GAP;
        }
    }

    fn redraw(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    fn start_moving(&mut self) {
        self.last_tick = Instant::now();
    }

    fn thumb(&self) -> Option<Rect> {
        let g = &self.view.grid;
        let max = g.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let h = (g.height as f64 * g.height as f64 / (g.height as f64 + max)).max(32.0) as f32;
        let h = h.min(g.height);
        let items = self.frame().items();
        let y = items.y + ((g.height - h) as f64 * self.view.scroll / max) as f32;
        Some(Rect {
            x: items.x + items.w + 3.0,
            y,
            w: 8.0,
            h,
        })
    }

    /// Draws one step of any movement. Returns whether there is more to come.
    fn animate(&mut self) -> bool {
        if self.bench.is_some() && !self.loading {
            return self.bench_step();
        }
        if !self.view.moving() {
            return false;
        }
        let now = Instant::now();
        self.view.tick((now - self.last_tick).as_secs_f64());
        self.last_tick = now;
        if !self.paint() {
            // Nobody can see it, so there is no screen refresh to wait for.
            self.view.finish();
        }
        self.view.moving()
    }

    /// Draws the window. Returns false if it could not be shown.
    fn paint(&mut self) -> bool {
        self.fit();
        let (size, dpi) = (self.client_size(), self.dpi());
        if self.renderer.is_none() {
            self.renderer = Renderer::new(self.hwnd, size, dpi).ok();
        }
        let result = self.draw(size, dpi);
        if self.stats.startup.is_none() && !self.loading {
            self.stats.startup = Some(system::since_launch());
        }
        result.unwrap_or_else(|_| {
            // The graphics driver restarted or changed: start over shortly.
            self.renderer = None;
            unsafe { SetTimer(Some(self.hwnd), TIMER_RETRY, 250, None) };
            false
        })
    }

    fn draw(&mut self, size: (u32, u32), dpi: f32) -> Result<bool> {
        let started = Instant::now();
        let count = match self.view.items.len() {
            _ if self.loading => String::new(),
            0 => String::new(),
            1 => "1 item".into(),
            n => format!("{} items", format::grouped(n)),
        };
        self.fit_path(&count);
        let here = &self.history.current().location;
        let bar = match &self.edit {
            None => Bar::Parts {
                parts: &self.parts,
                places: &self.part_places,
            },
            Some(e) => Bar::Edit {
                field: &e.field,
                caret: e.caret,
                problem: e.problem.as_deref(),
            },
        };
        let stats = self.stats.shown.then(|| {
            let scroll = match self.wheel_step {
                None => "none yet".into(),
                Some(s) => {
                    let device = if s.touchpad { "touchpad" } else { "mouse wheel" };
                    format!("{device}, step {}", s.delta)
                }
            };
            format!(
                "Version {}\nStart to first picture: {:.0} ms\nReading this folder: {:.1} ms\nDrawing a frame: {:.2} ms\nMemory: {:.1} MB\nLast scroll: {scroll}",
                env!("CARGO_PKG_VERSION"),
                self.stats.startup.unwrap_or(0.0),
                self.stats.listing,
                self.stats.frame,
                system::memory() as f64 / 1_048_576.0
            )
        });
        let scene = Scene {
            frame: self.frame(),
            view: &self.view,
            here,
            shown: &self.shown,
            order: *self.order.lock().unwrap(),
            sidebar: &self.sidebar,
            hover: self.hover,
            path: self.path_box,
            bar,
            count: &count,
            message: self.message.as_deref(),
            stats: stats.as_deref(),
            can_back: self.history.can_back(),
            can_forward: self.history.can_forward(),
            can_up: here.parent().is_some(),
            thumb: self.thumb(),
            widths: &self.widths,
            dragged: self.drag.as_ref().map(|d| d.column),
            tip: self.tip,
        };
        let Some(renderer) = &mut self.renderer else {
            return Ok(false);
        };
        renderer.resize(size, dpi)?;
        renderer.draw(&scene)?;
        if let Some(loader) = &mut self.loader {
            loader.want(std::mem::take(&mut renderer.wants));
        }
        self.stats.frame = started.elapsed().as_secs_f64() * 1000.0;
        renderer.present()
    }

    // Measuring -------------------------------------------------------------

    fn bench_step(&mut self) -> bool {
        let started = Instant::now();
        let n = self.bench.as_ref().map_or(0, |b| b.frames.len());
        // Mostly steady scrolling, with a jump to somewhere new now and then.
        if n % 40 == 39 {
            self.view
                .jump(self.view.grid.max_scroll() * (n as f64 / BENCH_FRAMES as f64));
        } else {
            self.view.jump_by(self.view.grid.row_height() as f64 / 4.0);
        }
        self.paint();
        let frame = self.stats.frame;
        let Some(b) = &mut self.bench else {
            return false;
        };
        b.frames.push(frame);
        b.intervals.push(started.elapsed().as_secs_f64() * 1000.0);
        if b.frames.len() < BENCH_FRAMES {
            return true;
        }
        let summary = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            (v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1])
        };
        let (f, i) = (summary(&mut b.frames), summary(&mut b.intervals));
        let view = if self.view.grid.list { "list" } else { "grid" };
        let before = std::mem::take(&mut b.report);
        let before = if before.is_empty() {
            format!(
                "items: {}\nstart to first picture: {:.0} ms\nreading the folder: {:.1} ms\n",
                self.view.items.len(),
                self.stats.startup.unwrap_or(0.0),
                self.stats.listing,
            )
        } else {
            before
        };
        let report = format!(
            "{before}{view}: drawing a frame: {:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst\n\
             {view}: time between frames: {:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst\n\
             {view}: memory: {:.1} MB\n",
            f.0,
            f.1,
            f.2,
            i.0,
            i.1,
            i.2,
            system::memory() as f64 / 1_048_576.0
        );
        if !self.view.grid.list {
            // The same again in the list.
            b.report = report;
            b.frames.clear();
            b.intervals.clear();
            self.switch_view();
            return true;
        }
        let _ = std::fs::write(&b.output, report);
        self.bench = None;
        let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        false
    }
}

/// How long the mouse has to rest, as set in Windows.
fn tip_delay() -> u32 {
    let mut time = 400u32;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETMOUSEHOVERTIME,
            0,
            Some((&raw mut time).cast()),
            Default::default(),
        );
    }
    time.clamp(100, 2000)
}

fn explain(e: &std::io::Error) -> String {
    const NOT_READY: i32 = 21;
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            "You don't have permission to open this folder.".into()
        }
        std::io::ErrorKind::NotFound => "This folder doesn't exist.".into(),
        _ if e.raw_os_error() == Some(NOT_READY) => "This drive is empty or not ready.".into(),
        _ => format!("This folder can't be opened: {e}"),
    }
}
