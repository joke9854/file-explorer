//! The window: input, loading folders, and deciding when to draw.

mod render;
mod system;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use file_explorer::grid::{Rect, TILE_HEIGHT};
use file_explorer::history::{History, Visit};
use file_explorer::listing::{self, Kind, Listing, Location};
use file_explorer::view::{Move, View};
use render::{Hit, Renderer, SCROLLBAR, Scene, TOOLBAR};

const LOADED: u32 = WM_APP + 1;
const TIMER_LOADING: usize = 1;
const TIMER_RETRY: usize = 2;
/// Folders that open faster than this never show "Loading", which would only flicker.
const LOADING_DELAY: u32 = 150;

struct Loaded {
    generation: u64,
    result: std::io::Result<Listing>,
    took: Duration,
}

struct App {
    hwnd: HWND,
    renderer: Option<Renderer>,
    view: View,
    history: History,
    show_hidden: bool,

    /// Counts requests; results of older ones are ignored and their work stops.
    generation: Arc<AtomicU64>,
    sender: Sender<Loaded>,
    receiver: Receiver<Loaded>,
    loading: bool,
    message: Option<String>,

    hover: Option<Hit>,
    pressed: Option<Hit>,
    /// Distance from the top of the scrollbar's handle to where it was grabbed.
    grab: Option<f32>,
    tracking: bool,
    typed: Vec<u16>,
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
    let mut bench = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--bench" {
            bench = args.next().map(PathBuf::from);
        } else {
            start = Some(PathBuf::from(a));
        }
    }
    let start = start
        .and_then(|p| std::path::absolute(p).ok())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .map_or(Location::Drives, Location::Folder);
    if let Err(e) = start_window(start, bench) {
        let text = HSTRING::from(format!("The window could not be opened.\n\n{e}"));
        unsafe { MessageBoxW(None, &text, w!("File explorer"), MB_ICONERROR) };
    }
}

fn start_window(start: Location, bench: Option<PathBuf>) -> Result<()> {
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

        let (sender, receiver) = channel();
        let mut app = App {
            hwnd,
            renderer: None,
            view: View::default(),
            history: History::new(Visit::new(start)),
            show_hidden: false,
            generation: Default::default(),
            sender,
            receiver,
            loading: false,
            message: None,
            hover: None,
            pressed: None,
            grab: None,
            tracking: false,
            typed: Vec::new(),
            typed_at: Instant::now(),
            last_tick: Instant::now(),
            stats: Stats::default(),
            bench: bench.map(|output| Bench {
                output,
                frames: vec![],
                intervals: vec![],
            }),
        };
        // Read the folder while the graphics start, so the first picture has content.
        app.load();
        app.renderer = Some(Renderer::new(hwnd, app.client_size(), app.dpi())?);
        app.fit();
        if let Ok(loaded) = app.receiver.recv_timeout(Duration::from_millis(60)) {
            app.loaded(loaded);
        }
        app.paint();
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
            LOADED => {
                while let Ok(loaded) = self.receiver.try_recv() {
                    self.loaded(loaded);
                }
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
                    Some(Hit::Item(i)) if self.view.selected == Some(i) => self.open_selected(),
                    // A fast second click on a button is just another click.
                    _ => self.mouse_down(point(lp)),
                }
            }
            WM_CAPTURECHANGED => self.grab = None,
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
                _ => return None,
            },
            WM_CHAR => self.type_char(wp.0 as u16),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    // Loading ---------------------------------------------------------------

    /// Starts reading the current folder. The window stays usable meanwhile.
    fn load(&mut self) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let latest = self.generation.clone();
        let sender = self.sender.clone();
        let location = self.history.current().location.clone();
        let show_hidden = self.show_hidden;
        let window = self.hwnd.0 as usize;
        self.loading = true;
        self.hover = None;
        self.typed.clear();
        unsafe { SetTimer(Some(self.hwnd), TIMER_LOADING, LOADING_DELAY, None) };
        self.update_title();
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = match location {
                Location::Drives => Ok(Some(system::drives())),
                Location::Folder(p) => listing::read_folder(&p, show_hidden, || {
                    latest.load(Ordering::Relaxed) != generation
                }),
            };
            let Some(result) = result.transpose() else {
                return;
            };
            let _ = sender.send(Loaded {
                generation,
                result,
                took: started.elapsed(),
            });
            let hwnd = HWND(window as *mut _);
            let _ = unsafe { PostMessageW(Some(hwnd), LOADED, WPARAM(0), LPARAM(0)) };
        });
        self.redraw();
    }

    fn loaded(&mut self, loaded: Loaded) {
        if loaded.generation != self.generation.load(Ordering::Relaxed) {
            return;
        }
        self.loading = false;
        self.stats.listing = loaded.took.as_secs_f64() * 1000.0;
        let (items, message) = match loaded.result {
            Ok(items) if items.is_empty() => (items, Some("This folder is empty.".into())),
            Ok(items) => (items, None),
            Err(e) => (Listing::default(), Some(explain(&e))),
        };
        self.message = message;
        let visit = self.history.current();
        self.view
            .show(items, visit.scroll, visit.selected.as_deref());
        if let Some(r) = &mut self.renderer {
            r.forget_names();
        }
        self.selection_changed(false);
        self.redraw();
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
            Kind::File => system::open(path),
            _ => self.go(Visit::new(Location::Folder(path))),
        }
    }

    fn update_title(&self) {
        let title = match &self.history.current().location {
            Location::Drives => "This PC".into(),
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
        if y < TOOLBAR {
            return [Hit::Back, Hit::Forward, Hit::Up]
                .into_iter()
                .find(|&h| render::button(h).contains(x, y));
        }
        if x >= self.view.grid.width {
            return Some(Hit::Scrollbar);
        }
        if self.loading {
            return None;
        }
        self.view
            .grid
            .hit(x, y - TOOLBAR, self.view.scroll)
            .map(Hit::Item)
    }

    fn set_hover(&mut self, hit: Option<Hit>) {
        if self.hover != hit {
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
        if let (Some(grab), Some(thumb)) = (self.grab, self.thumb()) {
            let travel = self.view.grid.height - thumb.h;
            let part = ((y - TOOLBAR - grab) / travel.max(1.0)) as f64;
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
        self.pressed = hit;
        match hit {
            Some(Hit::Back | Hit::Forward | Hit::Up) => {}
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
            _ if y >= TOOLBAR && !self.loading => {
                self.view.selected = match hit {
                    Some(Hit::Item(i)) => Some(i),
                    _ => None,
                };
                self.selection_changed(true);
            }
            _ => {}
        }
    }

    fn mouse_up(&mut self, p: POINT) {
        if self.grab.take().is_some() {
            let _ = unsafe { ReleaseCapture() };
        }
        let (x, y) = self.to_view(p);
        let hit = self.hit(x, y);
        if self.pressed.take() == hit {
            match hit {
                Some(Hit::Back) => self.back(),
                Some(Hit::Forward) => self.forward(),
                Some(Hit::Up) => self.up(),
                _ => {}
            }
        }
    }

    fn wheel(&mut self, delta: i16, screen: POINT) {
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
        let distance = -(delta as f64) / WHEEL_DELTA as f64 * notch;
        if delta as i32 % WHEEL_DELTA as i32 == 0 {
            self.view.glide_by(distance);
            self.start_moving();
        } else {
            // Touchpads send many small steps that are already smooth.
            self.view.jump_by(distance);
        }
        let mut p = screen;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        self.hover = self.hit(x, y);
        self.redraw();
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        let ctrl = held(VK_CONTROL);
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
                    VK_H if ctrl => {
                        self.show_hidden = !self.show_hidden;
                        self.refresh();
                    }
                    VK_F12 => {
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
        let overflow = match &mut self.renderer {
            Some(r) => r
                .select(&self.view.items, self.view.selected)
                .unwrap_or(0.0),
            None => 0.0,
        };
        self.view.set_overflow(overflow);
        self.view.reveal(overflow, smooth);
        self.start_moving();
        self.redraw();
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

    /// Matches the grid to the window's current size.
    fn fit(&mut self) {
        let (w, h) = self.client_size();
        let scale = 96.0 / self.dpi();
        self.view.resize(
            (w as f32 * scale - SCROLLBAR).max(0.0),
            (h as f32 * scale - TOOLBAR).max(0.0),
        );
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
        let y = TOOLBAR + ((g.height - h) as f64 * self.view.scroll / max) as f32;
        Some(Rect {
            x: g.width + 3.0,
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
        let here = &self.history.current().location;
        let path = match here {
            Location::Drives => "This PC".into(),
            Location::Folder(p) => p.to_string_lossy(),
        };
        let count = match self.view.items.len() {
            _ if self.loading => String::new(),
            0 => String::new(),
            1 => "1 item".into(),
            n => format!("{} items", grouped(n)),
        };
        let stats = self.stats.shown.then(|| {
            format!(
                "Start to first picture: {:.0} ms\nReading this folder: {:.1} ms\nDrawing a frame: {:.2} ms\nMemory: {:.1} MB",
                self.stats.startup.unwrap_or(0.0),
                self.stats.listing,
                self.stats.frame,
                system::memory() as f64 / 1_048_576.0
            )
        });
        let scene = Scene {
            view: &self.view,
            hover: self.hover,
            path: &path,
            count: &count,
            message: self.message.as_deref(),
            stats: stats.as_deref(),
            can_back: self.history.can_back(),
            can_forward: self.history.can_forward(),
            can_up: here.parent().is_some(),
            thumb: self.thumb(),
        };
        let Some(renderer) = &mut self.renderer else {
            return Ok(false);
        };
        renderer.resize(size, dpi)?;
        renderer.draw(&scene)?;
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
            self.view.jump_by(TILE_HEIGHT as f64 / 4.0);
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
        let report = format!(
            "items: {}\nstart to first picture: {:.0} ms\nreading the folder: {:.1} ms\n\
             drawing a frame: {:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst\n\
             time between frames: {:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst\nmemory: {:.1} MB\n",
            self.view.items.len(),
            self.stats.startup.unwrap_or(0.0),
            self.stats.listing,
            f.0,
            f.1,
            f.2,
            i.0,
            i.1,
            i.2,
            system::memory() as f64 / 1_048_576.0
        );
        let _ = std::fs::write(&b.output, report);
        self.bench = None;
        let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        false
    }
}

fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    out
}

fn explain(e: &std::io::Error) -> String {
    const NOT_READY: i32 = 21;
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            "You don't have permission to open this folder.".into()
        }
        std::io::ErrorKind::NotFound => "This folder doesn't exist any more.".into(),
        _ if e.raw_os_error() == Some(NOT_READY) => "This drive is empty or not ready.".into(),
        _ => format!("This folder can't be opened: {e}"),
    }
}
