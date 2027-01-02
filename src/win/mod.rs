//! The window: input, loading folders, and deciding when to draw.

mod ahead;
mod archiver;
mod archives;
mod arriving;
mod asking;
mod autoscroll;
mod bin;
mod busy;
mod choose;
mod choosing;
mod clipboard;
mod controls;
mod copying;
mod counts;
mod dragging;
mod dropping;
mod emblem;
mod files;
mod filling;
mod first;
mod folder;
mod forms;
mod gathering;
mod grouping;
mod helper;
mod icons;
mod in_place;
mod insides;
mod installer;
mod keys;
mod look;
mod measures;
mod menu;
mod moving;
mod pane;
mod photos;
mod popup;
mod preview;
mod progress;
mod pulling;
mod question;
mod recent;
mod renaming;
mod render;
mod rolling;
mod search;
mod settings;
mod seven;
mod shell;
mod shown;
mod side;
mod sizing;
mod store;
mod suggesting;
mod system;
mod templates;
mod thumbs;
mod title;
mod unblock;
mod waiting;
mod wallpaper;
mod weights;
mod works;

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    HMONITOR, InvalidateRect, MONITOR_DEFAULTTONEAREST, MonitorFromWindow, ScreenToClient,
    ValidateRect,
};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, IMDT_TOUCH, IMDT_TOUCHPAD, INPUT_MESSAGE_SOURCE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use file_explorer::choices::{Choices, Owns};
use file_explorer::field::{Field, Go};
use file_explorer::frame::{self, Area, Frame, Shown};
use file_explorer::grid::Rect;
use file_explorer::guard;
use file_explorer::history::Visit;
use file_explorer::in_place::{
    FOR_BIN, FOR_FOLDER, FOR_WIN_E, State, Switches, TO_WAIT, folder_named, is_path,
};
use file_explorer::installing::REMOVE;
use file_explorer::listing::{self, Column, Listing, Location, Order};
use file_explorer::messages::{MenuTell, Tell};
use file_explorer::motion::{Clock, Pace};
use file_explorer::moves;
use file_explorer::path;
use file_explorer::session::{self, Session};
use file_explorer::sidebar::{Drive, InBin, Place, Sidebar, Spot};
use file_explorer::suggest::Suggestions;
use file_explorer::tabs::{Part, Strip, TITLE, Tabs};
use file_explorer::view::Move;
use file_explorer::walk::End;
use file_explorer::wheel;
use file_explorer::words;
use folder::{Loaded, Results};
use icons::{Icon, Loader, Origin, Picture, Want};
use pane::{Change, Pane};
use preview::Preview;
use render::{
    Hit, InPreview, On, PART_GAP, PART_LEFT, PART_PAD, PATH_BAR, PaneScene, PathBar, Renderer,
    SEARCH, Scene, SearchScene,
};
use store::Store;
use thumbs::{Stamp, Thumb};
use wallpaper::Wall;

const NEWS: u32 = WM_APP + 1;
/// Files are ready to be dragged.
const DRAG: u32 = WM_APP + 2;
/// The simple right-click menu has to be shown.
const BASIC_MENU: u32 = WM_APP + 3;
/// What is to be shared is ready.
const SHARE: u32 = WM_APP + 6;
/// Opens the window for the settings.
const SETTINGS: u32 = WM_APP + 5;
/// A question waits to be shown.
const QUESTION: u32 = WM_APP + 8;
/// Something changed in the Recycle Bin.
const BIN: u32 = WM_APP + 7;
/// Another window came to the front, perhaps one that cannot be seen.
const KEEP_KEYS: u32 = WM_APP + 4;
const TIMER_LOADING: usize = 1;
const TIMER_RETRY: usize = 2;
const TIMER_CARET: usize = 3;
const TIMER_TIP: usize = 4;
const TIMER_HOLD: usize = 5;
const TIMER_SAVE: usize = 6;
const TIMER_TIDY: usize = 7;
const TIMER_STILL: usize = 8;
const TIMER_SEARCH: usize = 9;
// 10 to 14 belong to the preview pane.
const TIMER_FRAME: usize = 15;
const TIMER_NOTICE: usize = 16;
const TIMER_CLIPBOARD: usize = 17;
const TIMER_HELD: usize = 18;
const TIMER_MENU: usize = 19;
// Others are in the files that they belong to.
const TIMER_OLD: usize = 25;
/// Asks again for what is in the folders on screen.
const TIMER_INSIDES: usize = 28;
/// How long the pictures of the open folder keep that waiting after the last one came. Some never come.
const PICTURES_FIRST: Duration = Duration::from_secs(1);
/// When it is tried again, in milliseconds.
const INSIDES_LATER: u32 = 200;
/// Subfolders are searched again when nothing has been typed for this long.
const SEARCH_AFTER: u32 = 200;
/// Leaving results that take more bytes than this is worth asking for the memory back.
const MANY_RESULTS: usize = 1 << 20;
/// Changes are written down this long after they were made, in case the app cannot end properly.
const SAVE_AFTER: u32 = 3000;
const TIDY_AFTER: u32 = 1000;
/// How often thumbnails of folders that were left are looked through for old ones.
const OLD_EVERY: u32 = 20_000;
/// The highlight under the mouse comes back this long after the last scrolling, in milliseconds.
const STILL_AFTER: u32 = 200;
/// In mouse messages: the Ctrl key is held.
const MK_CONTROL: usize = 0x8;
/// Folders that open faster than this never show "Loading", which would only flicker.
const LOADING_DELAY: u32 = 150;

/// After switching tabs the last picture stays this long at most, so that a folder that opens
/// fast appears at once instead of after an empty one.
const HOLD: u32 = 60;
/// At the top edge of the window, the mouse changes its size.
const EDGE: f32 = 5.0;

/// Drives are asked for their free space at most this often.
const DRIVES_AGAIN: Duration = Duration::from_secs(10);

/// What workers tell the window.
enum News {
    /// How many folders are inside another one, for the question that waits for this.
    Inside(asking::Ticket, Option<file_explorer::below::Inside>),
    Loaded(Loaded),
    /// The names of the folders in a folder, for the path that is being typed.
    Folders(PathBuf, Vec<Vec<u16>>),
    /// What can be made new.
    Kinds(Vec<file_explorer::templates::Kind>),
    /// Those files of a menu that carry the mark of the internet.
    Marked(u64, Vec<files::Item>),
    /// How far hiding many items is.
    Marking(works::Marking),
    /// Which programs have something in use.
    Users(u64, busy::Found),
    /// The items of a pane, sorted differently, with the version they were made from.
    Sorted {
        generation: u64,
        version: u64,
        order: Order,
        items: Listing,
    },
    /// What a search of the subfolders found since the last time.
    Results(Results),
    /// The items that match the search box of the pane that waits for this number.
    Filtered {
        ticket: u64,
        items: Listing,
        took: Duration,
    },
    Icon(Icon, Option<Picture>),
    /// Something about a type became known: its name, or whether it has thumbnails.
    TypeName,
    Thumb(Thumb, Stamp, Option<Picture>, Origin),
    /// It could not be made, and is tried again after a while.
    ThumbLate(Thumb, Stamp),
    Places(Vec<Place>),
    Drives(Vec<Drive>),
    Drive(Drive),
    /// A shortcut opened in the folder with this number leads to another folder.
    Shortcut(u64, PathBuf),
    /// Where a typed path leads.
    Found(u64, shell::Target),
    /// About the file in the preview pane.
    Looked(u64, preview::Look),
    /// How many things are in a folder, if that could be found out.
    Counted(PathBuf, Option<counts::Count>),
    Weighed(weights::Answer),
    /// The list of the folder that the mouse rests on.
    Ahead(Option<ahead::Read>),
    /// What looks out of a folder.
    /// What is in a folder, and whether more will come.
    Insides(insides::Inside, insides::Contents, bool),
    /// From the helper with this number.
    Helper(u64, Tell),
    HelperEnded(u64),
    /// The paths of files opened lately.
    Recent(Vec<Vec<u16>>),
    /// Whether Windows keeps a list of them.
    RecentKept(recent::Kept),
    /// How the program is used in place of Windows Explorer, and what was asked for if something was.
    InPlace(State, Option<Switches>),
    /// Another program wants this file to be seen in its folder, alone or together with others.
    Show(PathBuf, bool),
    /// Which wallpaper Windows shows.
    Wallpaper(wallpaper::Which),
    /// A task that changes files is finished.
    Done(u64, files::Done),
    /// From the process for this archive.
    Archive(u64, file_explorer::archive::talk::Say),
    /// Whether 7-Zip is installed.
    Seven(bool),
    /// Files are ready to be dragged, or this one was not found.
    Lifted(u64, std::result::Result<dropping::Load, PathBuf>),
    /// The subfolders of a folder over which files are held.
    Below(u64, Listing),
    /// From the process with this number that makes the right-click menu.
    Menu(u64, MenuTell),
    MenuEnded(u64),
    /// A worker needs an answer.
    Question(question::Question),
    /// What is in the Recycle Bin, and that Windows tells of changes from now on.
    Bin(InBin),
    BinWatched(bin::Watch),
    /// What is to be shared, or why that does not work.
    Share(menu::Shared),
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
    /// The folders that begin as what is typed, and the reading of more of them.
    suggested: Suggestions,
    reading: Option<suggesting::Reading>,
}

/// Keys go to the search box of the active pane.
struct Typing {
    caret: bool,
    selecting: bool,
}

/// A line between two column titles being dragged.
struct Drag {
    pane: usize,
    column: Column,
    /// From the mouse to the line.
    offset: f32,
    began: Vec<Shown>,
}

/// The panes shown together, one or two. Keys, path bar and sidebar are about the active one.
struct Tab {
    panes: Vec<Pane>,
    active: usize,
    /// The part of the room that the left one gets.
    split: f32,
    /// The second pane after it was closed, and which it was. It comes back as it was.
    spare: Option<(usize, Pane)>,
}

impl Tab {
    fn new(pane: Pane) -> Self {
        Tab {
            panes: vec![pane],
            active: 0,
            split: 0.5,
            spare: None,
        }
    }

    fn label(&self) -> String {
        let labels: Vec<String> = self.panes.iter().map(Pane::label).collect();
        labels.join("  |  ")
    }

    fn pane(&self) -> &Pane {
        &self.panes[self.active]
    }

    fn loading(&self) -> bool {
        self.panes.iter().any(|p| p.loading)
    }
}

/// The shown tab being dragged along the title bar.
struct TabDrag {
    /// From its left edge to the mouse.
    offset: f32,
    began: f32,
    /// Where its left edge is now; `None` until the mouse has really moved.
    left: Option<f32>,
}

struct App {
    hwnd: HWND,
    renderer: Option<Renderer>,
    tabs: Tabs<Tab>,
    /// How far each pane was scrolled when it was drawn last.
    scrolled: Vec<f64>,
    recent_kept: recent::Kept,
    tabs_scroll: f32,
    /// Whether the window has no room for the sidebar. Home then shows the way to This PC.
    narrow: bool,
    /// The page moves or did a moment ago, so no item under the mouse is highlighted.
    scrolling: bool,
    tab_drag: Option<TabDrag>,
    /// The line between two panes is being dragged; from its left edge to the mouse.
    divider_drag: Option<f32>,
    /// The picture of the last tab stays until the new one has its items.
    hold: bool,
    preview: Preview,
    /// Whether the next start brings back the tabs instead of the Home page.
    restore: bool,
    /// `None` while measuring.
    store: Option<Store>,
    /// A look at whether there is something to write is coming.
    save_soon: bool,
    /// What to write when the window is gone.
    last_words: Option<Session>,
    in_place: in_place::InPlace,
    /// The settings file, if it is not the usual one.
    other_settings: Option<PathBuf>,
    /// For other programs that show a file in its folder.
    shown: Option<shown::Shown>,
    bin_watch: Option<bin::Watch>,
    questions: question::Questions,
    focused: bool,
    show_hidden: bool,
    choices: Choices,
    /// The page that the window for the settings opens with.
    first_page: Option<file_explorer::settings::Page>,
    /// What folders have of their own instead.
    owns: Owns,
    asking: asking::Asking,
    archives: archives::Archives,
    form: Option<forms::Open>,
    /// The list of programs that have something in use.
    busy: busy::Busy,
    moving: moving::Moving,
    filling: filling::Filling,
    arriving: arriving::Arriving,
    wall: Wall,
    /// The window for them, while it is open.
    settings: Option<settings::Settings>,
    sidebar: Sidebar,
    side: side::Side,
    drives_asked: Option<Instant>,
    loader: Option<Loader>,

    parts: Vec<(String, Location)>,
    /// Empty until measured.
    part_widths: Vec<f32>,
    part_places: Vec<(usize, Rect)>,
    path_box: Rect,
    edit: Option<Edit>,
    typing: Option<Typing>,
    /// Where the mouse was when the last search of subfolders began.
    search_mouse: (f32, f32),
    tickets: u64,

    post: Post,
    receiver: Receiver<News>,

    hover: Option<Hit>,
    pressed: Option<Hit>,
    /// What that was for, from `click_for`.
    pressed_for: Option<u64>,
    /// Where the mouse button went down last, also when that has had its effect.
    last_down: Option<Hit>,
    pressed_middle: Option<Hit>,
    autoscroll: Option<file_explorer::autoscroll::Autoscroll>,
    /// A click has just ended it.
    autoscroll_ended: bool,
    /// The pane whose scrollbar is dragged, and the distance from the top of its handle to where
    /// it was grabbed.
    grab: Option<(usize, f32)>,
    drag: Option<Drag>,
    /// A frame being drawn around items.
    framing: Option<choose::Framing>,
    /// Files that are dragged out of the window or held over it.
    dragging: dragging::Dragging,
    menus: menu::Menus,
    kinds: templates::Kinds,
    /// Changes to files that are under way, and what can be undone.
    works: works::Works,
    renaming: Option<renaming::Renaming>,
    cut: Option<clipboard::Cut>,
    copying: copying::Copying,
    /// The key that is being handled was held down, and this is not the first time it says so.
    repeated: bool,
    /// The window lies behind another one and comes to the front when the button is let go: what is pressed may be
    /// dragged to the one in front.
    behind: bool,
    /// When the last picture of the open folder came, or it was opened.
    picture_came: Instant,
    controls: controls::Controls,
    counts: counts::Counts,
    weights: weights::Weights,
    ahead: ahead::Ahead,
    measures: measures::Measures,
    gatherer: gathering::Gatherer,
    mouse: (f32, f32),
    tracking: bool,
    /// The same for the title bar.
    tracking_title: bool,
    typed: Vec<u16>,
    /// The last step of the mouse wheel or touchpad.
    wheel_step: Option<wheel::Step>,
    /// For smooth scrolling: its clock, how evenly it was shown, and the screen it is on, with the
    /// time between two refreshes that Windows says it has.
    clock: Clock,
    pace: Pace,
    screen: HMONITOR,
    period: f64,
    typed_at: Instant,
    /// Small steps of a touchpad with Ctrl, until they make a whole one.
    zoom_rest: i32,
    /// When the size of pictures changed, until it rests.
    sized: Option<Instant>,

    stats: Stats,
    bench: Option<Bench>,
}

#[derive(Default)]
struct Stats {
    shown: bool,
    startup: Option<f64>,
    frame: f64,
    /// How long giving memory back took the last time.
    tidy: f64,
    /// How long picking the items took, for every text in the search box, while measuring.
    filters: Vec<f64>,
    /// When parts of the results were ready, and how many were in each, while measuring.
    parts: Vec<(f64, usize)>,
    /// The longest that the window was busy with what workers had to tell.
    news: f64,
}

/// `--bench <file>`: scrolls through the folder, writes what it measured, and closes.
struct Bench {
    output: PathBuf,
    frames: Vec<f64>,
    intervals: Vec<f64>,
    /// The slowest frame of the page, and how long its parts took.
    slowest: (f64, [f64; 3]),
    /// What was found out about the grid, while measuring the list.
    report: String,
    /// How long it took to show each of the other tabs, and when the last one was asked for.
    tabs: Vec<f64>,
    asked: Option<Instant>,
    /// Only for folders with thumbnails.
    photos: Option<Photos>,
    /// Only when searching is what is measured.
    find: Option<Find>,
    /// Only when the preview pane is what is measured.
    preview: Option<preview::bench::Bench>,
    /// How many clicks of a mouse wheel are still to come, and when the next one is.
    clicks: Option<(usize, Instant)>,
    /// Only when scrolling through new photos is what is measured.
    rolling: Option<rolling::Rolling>,
    /// Only when changing the size of pictures is what is measured.
    pulling: Option<pulling::Pulling>,
    /// Only when movement is what is measured.
    moves: Option<moving::bench::Bench>,
    /// Everything is selected before the first frame.
    selected: bool,
}

/// Measures thumbnails: how fast a new screen of them fills, whether slow scrolling is quick
/// enough for them, and what is left of them after leaving the folder.
#[derive(Default)]
struct Photos {
    /// Before the first picture, and the most at any time, in bytes.
    memory: (usize, usize),
    graphics: (u64, u64),
    /// The most of the process that makes new ones.
    helper: usize,
    since: Option<Instant>,
    /// How long each screen took, in milliseconds.
    screens: Vec<f64>,
    /// Frames of scrolling slowly, and how many of them lacked something on screen.
    slow: (usize, usize),
    /// How long drawing those took.
    frames: Vec<f64>,
    left: Option<Instant>,
    /// The memory while the thumbnails of the folder that was left are still there.
    kept: Option<usize>,
}

/// Measures searching: every letter typed in the box, all of them at once, the subfolders, how soon
/// a search stops, and the memory.
struct Find {
    words: Vec<u16>,
    step: FindStep,
    since: Instant,
    /// How long each letter took to have its effect on the screen, in milliseconds.
    letters: Vec<f64>,
    first: Option<f64>,
    most: usize,
    report: String,
}

#[derive(Clone, Copy, PartialEq)]
enum FindStep {
    Start,
    /// So many letters were typed, or taken away again after all of them were there.
    Letter(usize),
    AllAtOnce,
    Below,
    Stop,
    Left,
}

/// Who started this window.
#[derive(Clone, Copy, Default, PartialEq)]
enum Reason {
    #[default]
    Person,
    /// Windows, to open a folder.
    Folder,
    /// Windows, for the icon on the desktop.
    Bin,
    WinE,
}

/// What the command line asks for.
#[derive(Default)]
struct Options {
    bench: Option<PathBuf>,
    reason: Reason,
    /// Another file for the settings than the usual one.
    settings: Option<PathBuf>,
    list: bool,
    /// Only to measure what icons cost.
    no_icons: bool,
    /// Measure thumbnails as well.
    photos: bool,
    /// Measure smooth scrolling as well.
    glide: bool,
    scroll: bool,
    /// Measure with everything selected.
    selected: bool,
    /// Pull the slider for the size of pictures.
    sizes: bool,
    /// Only counts a folder and says how long it took.
    weigh: bool,
    /// Measure how tabs, folders and the preview move as well.
    moves: bool,
    /// Measure the preview pane, with the files in the folder.
    preview: bool,
    /// Measure searching for this instead of everything else.
    find: Option<String>,
}

const BENCH_FRAMES: usize = 240;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app, unless Windows called us back while it was already in use.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

const CLASS: windows::core::PCWSTR = w!("FileExplorerWindow");

/// Sizes and places are the real ones of each screen from here on, instead of Windows stretching what is drawn. Every
/// process with windows needs this before anything else that has to do with the screen.
fn follow_scaling() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn run() {
    // With the whole path that each argument would be, since those on the command line count from the folder that is left now.
    let args = std::env::args_os().skip(1);
    let args: Vec<(OsString, PathBuf)> = args
        .map(|a| {
            let whole = std::path::absolute(&a).unwrap_or_else(|_| PathBuf::from(&a));
            (a, whole)
        })
        .collect();
    system::leave_folder();
    let first = args.first().map(|a| a.0.clone()).unwrap_or_default();
    if first == helper::HELPER {
        return helper::run();
    }
    if first == menu::maker::MAKER {
        return menu::maker::run();
    }
    if first == photos::HELPER {
        return photos::run();
    }
    if first == archiver::ARCHIVER {
        return archiver::run();
    }
    // By its name, so nothing has to be typed or known.
    if installer::is_setup() {
        return installer::install();
    }
    if first == REMOVE {
        return installer::remove_it();
    }
    if first == installer::LAST_STEP {
        return installer::last_step();
    }
    if first == TO_WAIT {
        let named = args.get(1).is_some_and(|a| a.0 == "--settings");
        let settings = args.get(2).filter(|_| named);
        return waiting::run(settings.map(|a| a.1.clone()));
    }
    let mut start = None;
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some((a, whole)) = args.next() {
        if a == "--bench" {
            options.bench = args.next().map(|a| a.1);
        } else if a == "--settings" {
            options.settings = args.next().map(|a| a.1);
        } else if a == FOR_WIN_E {
            options.reason = Reason::WinE;
        } else if a == FOR_BIN {
            options.reason = Reason::Bin;
        } else if a == FOR_FOLDER {
            options.reason = Reason::Folder;
            let named = args.next().unwrap_or_default().0;
            let text = named.to_str().map(folder_named);
            if let Some(other) = text.as_ref().filter(|t| !is_path(t)) {
                return shell::leave_to_explorer(other);
            }
            start = Some(text.map_or(PathBuf::from(named), PathBuf::from));
        } else if a == "--list" {
            options.list = true;
        } else if a == "--no-icons" {
            options.no_icons = true;
        } else if a == "--photos" {
            options.photos = true;
        } else if a == "--find" {
            options.find = args.next().map(|a| a.0.to_string_lossy().into_owned());
        } else if a == "--preview" {
            options.preview = true;
        } else if a == "--glide" {
            options.glide = true;
        } else if a == "--scroll" {
            options.scroll = true;
        } else if a == "--selected" {
            options.selected = true;
        } else if a == "--sizes" {
            options.sizes = true;
        } else if a == "--weigh" {
            options.weigh = true;
        } else if a == "--moves" {
            options.moves = true;
        } else {
            start = Some(whole);
        }
    }
    if let (true, Some(report), Some(folder)) = (options.weigh, &options.bench, &start) {
        return weights::bench(report, folder);
    }
    let start = match options.reason {
        Reason::Bin => Some(Location::Bin),
        _ => start.map(Location::Folder),
    };
    if let Err(e) = start_window(start, options) {
        let text = HSTRING::from(words::pane::NO_WINDOW.with(e));
        unsafe { MessageBoxW(None, &text, &HSTRING::from(words::NAME), MB_ICONERROR) };
    }
}

fn start_window(start: Option<Location>, options: Options) -> Result<()> {
    // Measuring always starts the same way and leaves nothing behind.
    let measuring = options.bench.is_some();
    let other_settings = options.settings.clone().filter(|_| !measuring);
    let for_folder = match (&start, options.reason) {
        (Some(Location::Folder(folder)), Reason::Folder) => Some(folder.clone()),
        _ => None,
    };
    let (path, before) = match options.settings {
        Some(path) => (Some(path), None),
        None if measuring => (None, None),
        None => (store::usual_path(), store::path_before()),
    };
    if let Some(path) = path.as_ref().filter(|_| !measuring) {
        store::note_crashes(path);
    }
    store::crash_for_a_test("window");
    let (store, session) = path.map(|path| Store::open(path, before)).unzip();
    let mut session = session.unwrap_or_default();
    let mut store: Option<Store> = store;
    if for_folder.is_some() || options.reason == Reason::Bin {
        // Only this place: what is open elsewhere, or was, is not repeated for every double click.
        session.tabs.clear();
        if let Some(store) = &mut store {
            store.keep_tabs = true;
        }
    }
    unsafe {
        follow_scaling();
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let look = look::read().with(session.choices.theme, session.choices.accent);
        look::set_windows(look.for_windows());
        // On the right screen from the start, so that it has the scaling of that screen.
        let place = session.window.map(title::on_screen);
        let (x, y, w, h) = place.map_or(
            (CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT),
            |p| (p.x, p.y, p.w, p.h),
        );
        let hwnd = CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            &HSTRING::from(words::NAME),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance),
            None,
        )?;
        let dpi = GetDpiForWindow(hwnd) as i32;
        if let Some(p) = place.filter(|p| p.dpi != dpi && dpi > 0) {
            // Someone changed the scaling meanwhile: keep the size as it looks.
            let (w, h) = (p.w * dpi / p.dpi, p.h * dpi / p.dpi);
            let how = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(hwnd, None, 0, 0, w, h, how);
        }
        words::speak(look::language(session.choices.speaks));
        look::set_frame(hwnd, look.light);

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
            tabs: restore(&session, start),
            tabs_scroll: 0.0,
            scrolled: Vec::new(),
            recent_kept: recent::Kept::default(),
            narrow: false,
            scrolling: false,
            tab_drag: None,
            divider_drag: None,
            hold: false,
            preview: Preview::new(session.preview, session.preview_width),
            restore: session.restore,
            store: store.filter(|_| !measuring),
            save_soon: false,
            last_words: None,
            focused: true,
            show_hidden: session.show_hidden,
            choices: session.choices,
            first_page: None,
            owns: session.owns,
            asking: Default::default(),
            archives: Default::default(),
            form: None,
            busy: Default::default(),
            moving: Default::default(),
            filling: Default::default(),
            arriving: Default::default(),
            wall: Wall::new(session.wallpaper),
            settings: None,
            in_place: Default::default(),
            other_settings: other_settings.clone(),
            shown: None,
            bin_watch: None,
            questions: Default::default(),
            side: side::Side::new(session.side_width),
            sidebar: Sidebar {
                order: session.side_order.clone(),
                places: session.places,
                favourites: session.favourites,
                own: std::env::var_os("USERPROFILE").map(PathBuf::from),
                ..Sidebar::default()
            },
            drives_asked: None,
            loader: (!options.no_icons).then(|| Loader::new(post.clone())),
            parts: Vec::new(),
            part_widths: Vec::new(),
            part_places: Vec::new(),
            path_box: Rect::default(),
            edit: None,
            typing: None,
            search_mouse: (0.0, 0.0),
            tickets: 0,
            post,
            receiver,
            hover: None,
            pressed: None,
            pressed_for: None,
            last_down: None,
            pressed_middle: None,
            autoscroll: None,
            autoscroll_ended: false,
            grab: None,
            drag: None,
            framing: None,
            dragging: dragging::Dragging::default(),
            menus: menu::Menus::default(),
            kinds: templates::Kinds::default(),
            works: works::Works::default(),
            renaming: None,
            cut: None,
            copying: copying::Copying::default(),
            repeated: false,
            behind: false,
            picture_came: Instant::now(),
            controls: controls::Controls::new(),
            counts: Default::default(),
            weights: Default::default(),
            ahead: Default::default(),
            measures: Default::default(),
            gatherer: Default::default(),
            mouse: (-1.0, -1.0),
            tracking: false,
            tracking_title: false,
            typed: Vec::new(),
            wheel_step: None,
            clock: Clock::default(),
            pace: Pace::default(),
            screen: HMONITOR::default(),
            period: 1.0 / 60.0,
            typed_at: Instant::now(),
            zoom_rest: 0,
            sized: None,
            stats: Stats::default(),
            bench: options.bench.map(|output| Bench {
                output,
                // What is scrolled through below must be new until then.
                frames: vec![0.0; if options.scroll { BENCH_FRAMES } else { 0 }],
                intervals: vec![],
                slowest: Default::default(),
                report: String::new(),
                tabs: vec![],
                asked: None,
                photos: options.photos.then(Photos::default),
                find: options.find.map(|words| Find {
                    words: words.encode_utf16().collect(),
                    step: FindStep::Start,
                    since: Instant::now(),
                    letters: vec![],
                    first: None,
                    most: 0,
                    report: String::new(),
                }),
                preview: options.preview.then(preview::bench::Bench::new),
                moves: options.moves.then(Default::default),
                selected: options.selected,
                rolling: options.scroll.then(Default::default),
                pulling: options.sizes.then(Default::default),
                clicks: options.glide.then(|| (60, Instant::now())),
            }),
        };
        // Read the folder while the graphics start, so the first picture has content.
        if options.list {
            app.choices.look.list = true;
        }
        app.new_text_size();
        app.warm_up();
        for p in 0..app.tabs.now.panes.len() {
            app.load(p);
        }
        app.ask_drives();
        app.renderer = Some(Renderer::new(
            hwnd,
            app.client_size(),
            app.dpi(),
            app.theme(),
        )?);
        app.light_up();
        app.ask_wallpaper();
        app.fit();
        app.show_shown_tab();
        // The names of the drives, and maybe more, came while the graphics started.
        while let Ok(news) = app.receiver.try_recv() {
            app.news(news);
        }
        let limit = Instant::now() + Duration::from_millis(60);
        while app.tabs.now.loading() {
            let left = limit.saturating_duration_since(Instant::now());
            let Ok(news) = app.receiver.recv_timeout(left) else {
                break;
            };
            app.news(news);
        }
        app.paint();
        // Waking up the shell takes a while, and the first picture does not wait for it.
        shell::ask_places(app.post.clone(), !app.sidebar.places.is_empty());
        let _ = AddClipboardFormatListener(hwnd);
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = ShowWindow(
            hwnd,
            if place.is_some_and(|p| p.maximized) {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWDEFAULT
            },
        );

        // The window is there already and does not wait for this.
        dropping::register(hwnd);
        if !measuring {
            in_place::at_start(options.reason == Reason::WinE, other_settings);
            with_app(|app| {
                archives::at_start(app.post.clone());
                app.watch_bin(BIN);
            });
            if let Some(folder) = for_folder {
                with_app(|app| app.shown = shown::Shown::new(folder, app.post.clone()));
            }
        }

        let mut message = MSG::default();
        loop {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Ok(());
                }
                // While the page moves, the next step draws everything anyway. Drawing here as well
                // would show the same place for another refresh of the screen. Only this loop may
                // leave it out: Windows has others of its own, for menus and for moving windows.
                if message.message == WM_PAINT
                    && message.hwnd == hwnd
                    && with_app(|app| app.draws_steps()) == Some(true)
                {
                    // It may come again at once, so the step is done first.
                    let _ = ValidateRect(Some(hwnd), None);
                    break;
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
            // These two wait for other programs, so the app must not be in use.
            QUESTION => {
                question::open(hwnd);
                return LRESULT(0);
            }
            BIN => {
                bin::heard(wp, lp);
                with_app(|app| app.ask_bin());
                return LRESULT(0);
            }
            DRAG => {
                dropping::drag_out(hwnd);
                return LRESULT(0);
            }
            BASIC_MENU => {
                menu::basic(hwnd);
                return LRESULT(0);
            }
            SHARE => {
                menu::share(hwnd);
                return LRESULT(0);
            }
            SETTINGS => {
                settings::open(hwnd);
                return LRESULT(0);
            }
            KEEP_KEYS => {
                progress::keep_keys(hwnd);
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR => progress::key_pressed(),
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 => {
                let _ = PostMessageW(Some(hwnd), KEEP_KEYS, WPARAM(0), LPARAM(0));
            }
            WM_TIMER if wp.0 == TIMER_HELD => {
                dropping::timed();
                return LRESULT(0);
            }
            WM_DESTROY => {
                dropping::revoke(hwnd);
                // Let go of the graphics now: at process exit the drivers are already unloading.
                let app = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()));
                let mut app = app;
                let shown = app.as_mut().and_then(|a| a.shown.take());
                if let Some(mut app) = app
                    && let (Some(store), Some(session)) = (&mut app.store, &app.last_words)
                {
                    store.save_now(session);
                }
                PostQuitMessage(0);
                if let Some(shown) = shown {
                    shown.end();
                }
                return LRESULT(0);
            }
            // Alt or F10 alone would choose the menu of the window, which nobody sees, and it would take the next key. The same
            // happened when F10 of Shift+F10 was released. Alt with Space says so in `lp`.
            WM_SYSCOMMAND if wp.0 as u32 & 0xFFF0 == SC_KEYMENU && lp.0 == 0 => return LRESULT(0),
            _ if shown::is_new_explorer(msg) => {
                with_app(|app| app.shown.as_ref().inspect(|s| s.again()).is_some());
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETICON => return emblem::asked(hwnd, wp, lp),
            WM_NCCALCSIZE => return title::client_area(hwnd, wp, lp),
            WM_GETMINMAXINFO => {
                title::smallest(hwnd, lp);
                return LRESULT(0);
            }
            // The menu of the window. It waits for an answer, so the app must not be in use.
            WM_NCRBUTTONDOWN if wp.0 as u32 == HTCAPTION => return LRESULT(0),
            WM_NCRBUTTONUP if wp.0 as u32 == HTCAPTION => {
                title::menu(hwnd, point(lp));
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                // The edges at the left, right and bottom are Windows' business.
                let place = DefWindowProcW(hwnd, msg, wp, lp);
                if place.0 != HTCLIENT as isize {
                    return place;
                }
                return with_app(|app| app.title_hit(point(lp))).map_or(place, LRESULT);
            }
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
            WM_MOUSEACTIVATE
                if lp.0 as u32 == HTCLIENT | WM_LBUTTONDOWN << 16
                    && GetForegroundWindow() != hwnd =>
            {
                if with_app(App::stays_behind) == Some(true) {
                    return LRESULT(MA_NOACTIVATE as isize);
                }
            }
            // Before the click does anything. Coming to the front sends messages, so the app must not be in use.
            WM_LBUTTONUP => comes_forward(hwnd, |app| app.behind),
            _ => {}
        }
        let result = with_app(|app| app.handle(msg, wp, lp)).flatten();
        if msg == WM_LBUTTONDOWN {
            // A frame began instead, or nothing.
            comes_forward(hwnd, |app| app.behind && app.dragging.press.is_none());
        }
        match result {
            Some(result) => result,
            None => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Brings the window to the front if a press left it behind another one and it need not stay there.
fn comes_forward(window: HWND, when: impl FnOnce(&App) -> bool) {
    let comes = with_app(|app| {
        let comes = when(app);
        app.behind &= !comes;
        comes
    });
    if comes == Some(true) {
        let _ = unsafe { SetForegroundWindow(window) };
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
        let modifier = |k| matches!(VIRTUAL_KEY(k), VK_CONTROL | VK_SHIFT | VK_MENU);
        if matches!(msg, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK)
            || matches!(msg, WM_RBUTTONDOWN | WM_RBUTTONDBLCLK)
            || matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && !modifier(wp.0 as u16)
        {
            self.works.pressed += 1;
            self.moves_end();
            self.menu_dropped();
        }
        // Another tab or folder may come with a key, and the files that were pressed are not in it.
        if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && !modifier(wp.0 as u16) {
            self.press_ends(false);
        }
        // The page gives once while the wheel goes on turning.
        let still = msg == WM_MOUSEWHEEL && self.moving.moves.bumps() && held(VK_CONTROL);
        if matches!(msg, WM_MOUSEWHEEL | WM_XBUTTONUP | WM_SIZE) && !still {
            self.moves_end();
        }
        if matches!(msg, WM_KEYDOWN) {
            self.repeated = lp.0 & 1 << 30 != 0;
        }
        if let Some(done) = self.form_input(msg, wp) {
            return Some(done);
        }
        if let Some(done) = self.busy_input(msg, wp) {
            return Some(done);
        }
        if let Some(done) = self.question_input(msg, wp) {
            return Some(done);
        }
        if let Some(done) = self.autoscroll_input(msg, wp, lp) {
            return Some(done);
        }
        match msg {
            WM_PAINT => {
                if !self.hold {
                    self.paint();
                }
                let _ = unsafe { ValidateRect(Some(self.hwnd), None) };
            }
            WM_SIZE => {
                if wp.0 as u32 != SIZE_MINIMIZED {
                    self.paint();
                } else {
                    self.nobody_looks();
                }
            }
            NEWS => {
                let started = Instant::now();
                while let Ok(news) = self.receiver.try_recv() {
                    self.news(news);
                }
                let took = started.elapsed().as_secs_f64() * 1000.0;
                self.stats.news = self.stats.news.max(took);
            }
            WM_CLOSE => {
                if !self.may_close() {
                    return Some(LRESULT(0));
                }
                self.last_words = Some(self.session());
                return None;
            }
            WM_QUERYENDSESSION => return Some(LRESULT(self.may_shut_down() as isize)),
            WM_CLIPBOARDUPDATE => {
                self.clipboard_changed();
                self.paste_changed();
            }
            // Dark or light, another accent colour or a contrast theme.
            WM_SETTINGCHANGE
            | WM_SYSCOLORCHANGE
            | WM_THEMECHANGED
            | WM_DWMCOLORIZATIONCOLORCHANGED => {
                self.look_again(true);
                self.wallpaper_changes();
                return None;
            }
            WM_TIMER if wp.0 == measures::TIMER_MEASURE => self.measure_timer(),
            WM_TIMER if wp.0 == gathering::TIMER_GATHER => self.gather_timer(),
            WM_TIMER if wp.0 == gathering::TIMER_GATHERED => self.gather_drawn(),
            WM_TIMER if wp.0 == wallpaper::TIMER_WALLPAPER => self.wallpaper_timer(),
            WM_TIMER if wp.0 == controls::TIMER_LOOK => self.look_again(false),
            WM_ENDSESSION => {
                // Windows is shutting down and will not wait for the window to be destroyed.
                let session = self.session();
                if let Some(store) = self.store.as_mut().filter(|_| wp.0 != 0) {
                    store.save_now(&session);
                }
            }
            WM_EXITSIZEMOVE => {
                self.save_soon();
                return None;
            }
            WM_NCACTIVATE => {
                self.focused = wp.0 != 0;
                if self.focused {
                    self.ask_recent();
                } else {
                    self.close_menu();
                }
                self.redraw();
                return None;
            }
            WM_NCMOUSEMOVE => {
                self.track(true);
                self.set_hover(button(wp).map(Hit::Title));
                return None;
            }
            WM_NCMOUSELEAVE => {
                self.tracking_title = false;
                if matches!(self.hover, Some(Hit::Title(_))) && !self.tracking {
                    self.set_hover(None);
                }
                return None;
            }
            // Left to Windows, a press on these would draw buttons of twenty years ago.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                self.hide_tip();
                self.close_menu();
                self.pressed = Some(Hit::Title(button(wp)?));
            }
            WM_NCLBUTTONUP => {
                let part = button(wp)?;
                if self.pressed.take() == Some(Hit::Title(part)) {
                    self.title_button(part);
                }
            }
            WM_ACTIVATE => {
                if wp.0 & 0xFFFF != 0 {
                    self.ask_drives();
                    if self.bin_watch.is_none() {
                        self.ask_bin();
                    }
                    // Not every program that changes it tells the others.
                    self.ask_wallpaper();
                } else {
                    self.ahead.forget();
                    self.close_suggestions();
                }
                return None;
            }
            WM_DEVICECHANGE => return self.device_change(wp.0 as u32, lp),
            WM_SETCURSOR => {
                let shape = match self.hover {
                    _ if lp.0 as u32 & 0xFFFF != HTCLIENT => return None,
                    _ if self.drag.is_some() || self.divider_drag.is_some() => IDC_SIZEWE,
                    Some(
                        Hit::Pane(_, On::Line(_)) | Hit::Divider | Hit::PreviewEdge | Hit::SideEdge,
                    ) => IDC_SIZEWE,
                    _ if self.preview.dragging_edge() || self.side_dragging_edge() => IDC_SIZEWE,
                    Some(Hit::Preview(InPreview::Contents)) if self.preview.is_text() => IDC_IBEAM,
                    Some(Hit::Path) if self.edit.is_some() => IDC_IBEAM,
                    Some(Hit::Form(part)) if self.over_form_name(part) => IDC_IBEAM,
                    Some(Hit::Search) if !self.frame().search_is_button() => IDC_IBEAM,
                    _ if self.over_renaming(self.mouse.0, self.mouse.1) => IDC_IBEAM,
                    Some(Hit::Pane(_, On::Folder(_))) => IDC_HAND,
                    _ => return None,
                };
                unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
                return Some(LRESULT(1));
            }
            WM_TIMER if wp.0 == TIMER_CARET => {
                if let Some(open) = &mut self.form {
                    open.form.caret = !open.form.caret;
                    self.redraw();
                } else if let Some(e) = &mut self.edit {
                    e.caret = !e.caret;
                    self.redraw();
                } else if let Some(r) = &mut self.renaming {
                    r.caret = !r.caret;
                    self.redraw();
                } else if let Some(t) = &mut self.typing {
                    t.caret = !t.caret;
                    self.redraw();
                } else {
                    let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_CARET) };
                }
            }
            WM_TIMER if wp.0 == TIMER_TIP => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_TIP) };
                self.show_tip();
            }
            WM_TIMER if wp.0 == TIMER_SEARCH => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_SEARCH) };
                for p in 0..self.tabs.now.panes.len() {
                    if self.search_due(p) {
                        self.start_search(p);
                    }
                }
            }
            WM_TIMER if wp.0 == TIMER_SAVE => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_SAVE) };
                self.save_soon = false;
                let session = self.session();
                if let Some(store) = &mut self.store {
                    store.save(&session);
                }
            }
            WM_TIMER if wp.0 == TIMER_STILL => {
                if !self.gliding() {
                    let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_STILL) };
                    self.scrolling = false;
                    self.redraw();
                }
            }
            WM_TIMER if wp.0 == TIMER_TIDY => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_TIDY) };
                let started = Instant::now();
                if let Some(r) = &self.renderer {
                    r.give_back();
                }
                system::tidy_heap();
                self.stats.tidy = started.elapsed().as_secs_f64() * 1000.0;
                if self.stats.shown {
                    self.redraw();
                }
            }
            WM_TIMER if wp.0 == TIMER_OLD => {
                if let Some(r) = &mut self.renderer {
                    let forgotten = r.forget_old(false);
                    self.forgotten(forgotten);
                }
            }
            WM_TIMER if wp.0 == controls::TIMER_APPEAR => self.appear_step(),
            WM_TIMER if wp.0 == popup::TIMER_BESIDE => self.menu_rests(),
            WM_TIMER if wp.0 == ahead::TIMER_REST => self.rests(),
            WM_TIMER if wp.0 == TIMER_INSIDES => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_INSIDES) };
                self.redraw();
            }
            WM_TIMER if wp.0 == sizing::TIMER_SIZED => self.size_rests(),
            WM_TIMER if wp.0 == ahead::TIMER_OLD => self.ahead_is_old(),
            WM_TIMER if wp.0 == moving::TIMER_SEEN => self.moves_seen(),
            WM_TIMER if wp.0 == asking::TIMER_COUNT => self.count_late(),
            WM_TIMER if wp.0 == busy::TIMER_LOOK_AGAIN => self.look_who(),
            WM_TIMER if wp.0 == weights::TIMER_RING => self.ring_turns(),
            WM_TIMER if wp.0 == weights::TIMER_AGAIN => self.weigh_again(),
            WM_TIMER if wp.0 == TIMER_NOTICE => self.notice_ends(),
            WM_TIMER if wp.0 == archives::TIMER_ARCHIVE => self.archive_late(),
            WM_TIMER if wp.0 == TIMER_CLIPBOARD => self.use_clipboard(),
            WM_TIMER if wp.0 == TIMER_MENU => self.menu_late(),
            WM_TIMER if wp.0 == TIMER_FRAME => self.frame_timed(),
            WM_TIMER if preview::is_timer(wp.0) => self.preview_timed(wp.0),
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(self.hwnd), wp.0) };
                if wp.0 == TIMER_HOLD {
                    self.hold = false;
                }
                if wp.0 == TIMER_LOADING {
                    for pane in self.tabs.now.panes.iter_mut().filter(|p| p.loading) {
                        pane.message = Some(pane::Message::Loading);
                    }
                }
                self.redraw();
            }
            WM_MOUSEMOVE => self.mouse_move(point(lp)),
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.set_hover(None);
                // The button may be let go of outside, which nobody tells us. A later one must not count for this.
                if self.pressed.is_some_and(|h| self.click_for(h).is_some())
                    || matches!(
                        self.pressed,
                        Some(
                            Hit::Entry(..)
                                | Hit::NoticeButton(_)
                                | Hit::Answer(_)
                                | Hit::Form(_)
                                | Hit::Busy(_)
                        )
                    )
                {
                    self.pressed = None;
                }
            }
            WM_LBUTTONDOWN => self.mouse_down(point(lp)),
            WM_LBUTTONUP => self.mouse_up(point(lp)),
            WM_MBUTTONDOWN => {
                let (x, y) = self.to_view(point(lp));
                self.middle_down(x, y, wp);
            }
            WM_MBUTTONUP => self.middle_up(point(lp)),
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => self.right_down(point(lp)),
            WM_RBUTTONUP => self.right_up(point(lp)),
            // From the keyboard. With the mouse the button is enough.
            WM_CONTEXTMENU if lp.0 as i32 == -1 => self.menu_key(),
            WM_CONTEXTMENU => {}
            WM_LBUTTONDBLCLK => {
                let (x, y) = self.to_view(point(lp));
                // What was clicked first has gone away. The second click was not meant for what lies below it.
                let gone = matches!(
                    self.last_down,
                    Some(
                        Hit::Entry(..)
                            | Hit::Suggested(_)
                            | Hit::NoticeButton(_)
                            | Hit::Answer(_)
                            | Hit::Form(_)
                            | Hit::Busy(_)
                            | Hit::Pane(_, On::StateButton)
                    )
                ) && self.hit(x, y) != self.last_down;
                // Every click on the box of an item counts for itself, and never as the first half of opening.
                let ticked = matches!(self.last_down, Some(Hit::Pane(_, On::Tick(_))));
                match self.hit(x, y) {
                    _ if gone => self.pressed = None,
                    Some(Hit::Pane(_, On::Item(_))) if ticked => self.mouse_down(point(lp)),
                    // Twice on the name selects all of it. Elsewhere there, twice is no more than once.
                    Some(Hit::Form(part)) => {
                        if self.form_down(part, x)
                            && let Some(field) = self.form_field()
                        {
                            field.select_all();
                        }
                        self.pressed = None;
                        self.stop_selecting();
                    }
                    _ if self.over_renaming(x, y) => self.renaming_key(VK_A, true),
                    Some(Hit::Path) if self.edit.is_some() => self.edit_key(VK_A, true),
                    Some(Hit::Search) if self.typing.is_some() => {
                        self.search_key(VK_A, true);
                    }
                    // Twice in a row, a button for files counts once: nothing may be deleted or pasted twice.
                    Some(
                        Hit::Tool(_)
                        | Hit::Entry(..)
                        | Hit::Suggested(_)
                        | Hit::NoticeButton(_)
                        | Hit::Answer(_)
                        | Hit::Question
                        | Hit::Busy(_),
                    ) => self.pressed = None,
                    Some(Hit::Pane(
                        _,
                        On::Star(_) | On::Close | On::StateButton | On::NoteButton | On::Heading(_),
                    )) => {
                        self.pressed = None;
                    }
                    Some(Hit::Divider) => {
                        self.tabs.now.split = 0.5;
                        self.redraw();
                    }
                    Some(Hit::SideEdge) => self.side_usual(),
                    Some(Hit::PreviewEdge) => {
                        self.preview.width = None;
                        self.redraw();
                    }
                    Some(Hit::Pane(p, On::Line(column))) => self.fit_column(p, column),
                    Some(Hit::Pane(p, On::Item(i)))
                        if p == self.tabs.now.active
                            && !held(VK_CONTROL)
                            && !held(VK_SHIFT)
                            && self.tabs.now.pane().view.is_selected(i) =>
                    {
                        self.tabs.now.panes[p].view.select(Some(i));
                        self.selection_changed(p, false);
                        self.open_selected()
                    }
                    // The first click has marked it. With Ctrl a folder opens beside this one, as with the middle button.
                    Some(hit @ Hit::Pane(p, On::Item(_)))
                        if p == self.tabs.now.active
                            && held(VK_CONTROL)
                            && !held(VK_SHIFT)
                            && self.last_down == Some(hit)
                            && self.place_of(hit).is_some() =>
                    {
                        self.pressed = None;
                        if let Some(place) = self.place_of(hit) {
                            self.new_tab(self.tabs.at() + 1, Visit::new(place));
                        }
                    }
                    // A fast second click on a button is just another click.
                    _ => self.mouse_down(point(lp)),
                }
            }
            WM_CAPTURECHANGED => {
                self.behind = false;
                self.grab = None;
                self.drag = None;
                self.divider_drag = None;
                self.controls.sliding = None;
                self.side_lost();
                self.preview_drag_ends();
                self.press_ends(false);
                self.frame_ends();
                if self.tab_drag.take().is_some() {
                    self.redraw();
                }
                self.stop_selecting();
            }
            WM_XBUTTONUP => {
                let (x, y) = self.to_view(point(lp));
                self.close_menu();
                if let Some(Hit::Pane(p, _)) = self.hit(x, y) {
                    self.activate(p);
                }
                match (wp.0 >> 16) as u16 {
                    XBUTTON1 => self.back(),
                    XBUTTON2 => self.forward(),
                    _ => return None,
                }
                return Some(LRESULT(1));
            }
            // Pinching on a touchpad arrives as the wheel with Ctrl too.
            WM_MOUSEWHEEL if wp.0 & MK_CONTROL != 0 => {
                self.zoom_wheel((wp.0 >> 16) as i16, point(lp))
            }
            WM_MOUSEWHEEL => self.wheel((wp.0 >> 16) as i16, point(lp)),
            WM_KEYDOWN => {
                if !self.key(VIRTUAL_KEY(wp.0 as u16)) {
                    return None;
                }
                // Whatever is typed after a key that did something is a new name.
                self.typed.clear();
            }
            WM_SYSKEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_F10 if !held(VK_SHIFT) && !held(VK_MENU) => self.focus_tools(),
                VK_LEFT => self.back(),
                VK_RIGHT => self.forward(),
                VK_UP | VK_DOWN
                    if held(VK_SHIFT) && self.side_shift_focus(wp.0 as u16 == VK_UP.0) => {}
                VK_UP => self.up(),
                VK_HOME => self.go_to(Some(Location::Home)),
                VK_RETURN if lp.0 >> 30 & 1 == 0 => self.show_properties(),
                VK_RETURN => {}
                VK_D => self.edit_path(),
                VK_P => self.toggle_preview(),
                VK_PRIOR | VK_NEXT => {
                    if !self.page_preview(wp.0 as u16 == VK_NEXT.0) {
                        return None;
                    }
                }
                VK_1 => self.sort_by(self.tabs.now.active, Column::Name),
                VK_2 => {
                    let bin = *self.tabs.now.pane().here() == Location::Bin;
                    let by = if bin { Column::Deleted } else { Column::Date };
                    self.sort_by(self.tabs.now.active, by)
                }
                VK_3 => self.sort_by(self.tabs.now.active, Column::Type),
                VK_4 => self.sort_by(self.tabs.now.active, Column::Size),
                _ => return None,
            },
            // Windows would beep, since no menu has these letters.
            WM_SYSCHAR if matches!(wp.0 as u8, b'\r' | b'1'..=b'4' | b'd' | b'D' | b'p' | b'P') => {
            }
            WM_CHAR => self.type_char(wp.0 as u16),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    // Remembering -----------------------------------------------------------

    fn session(&self) -> Session {
        let tab = |t: &Tab| session::Tab {
            split: t.split,
            active: t.active,
            panes: t.panes.iter().map(Pane::saved).collect(),
        };
        Session {
            window: title::place(self.hwnd),
            show_hidden: self.show_hidden,
            restore: self.restore,
            preview: self.preview.open,
            preview_width: self.preview.width,
            places: self.sidebar.places.clone(),
            side_width: self.side.width,
            side_order: self.sidebar.order.clone(),
            choices: self.choices.clone(),
            owns: self.owns.clone(),
            wallpaper: self.wall.now.clone(),
            favourites: self.sidebar.favourites.clone(),
            shown: self.tabs.at(),
            tabs: self.tabs.iter().map(tab).collect(),
        }
    }

    /// Looks in a moment whether there is something new to write down.
    fn save_soon(&mut self) {
        if !self.save_soon && self.store.is_some() {
            self.save_soon = true;
            unsafe { SetTimer(Some(self.hwnd), TIMER_SAVE, SAVE_AFTER, None) };
        }
    }

    // Title bar -------------------------------------------------------------

    fn strip(&self) -> Strip {
        Strip {
            width: self.frame().width,
            count: self.tabs.len(),
            scroll: self.tabs_scroll,
        }
    }

    /// Tells Windows what is at a place of the screen. Knowing the button that maximises, it shows
    /// its menu of layouts there; and it moves the window by what is called the caption.
    fn title_hit(&self, screen: POINT) -> isize {
        let mut p = screen;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        // A tall menu may lie over the title, and its entries are clicked there too.
        let menu = self.controls.menu.as_ref();
        let place = if y >= TITLE || menu.is_some_and(|m| m.find(x, y).is_some()) {
            HTCLIENT
        } else if y < EDGE && !self.maximized() {
            HTTOP
        } else {
            match self.strip().hit(x, y) {
                None => HTCAPTION,
                Some(Part::Minimize) => HTMINBUTTON,
                Some(Part::Maximize) => HTMAXBUTTON,
                Some(Part::Close) => HTCLOSE,
                Some(_) => HTCLIENT,
            }
        };
        place as isize
    }

    fn maximized(&self) -> bool {
        unsafe { IsZoomed(self.hwnd) }.as_bool()
    }

    fn title_button(&self, part: Part) {
        let command = match part {
            Part::Minimize => SC_MINIMIZE,
            Part::Maximize if self.maximized() => SC_RESTORE,
            Part::Maximize => SC_MAXIMIZE,
            Part::Close => SC_CLOSE,
            _ => return,
        };
        // Sent later, because it calls back into the window.
        let command = WPARAM(command as usize);
        let _ = unsafe { PostMessageW(Some(self.hwnd), WM_SYSCOMMAND, command, LPARAM(0)) };
    }

    // Tabs ------------------------------------------------------------------

    /// Changes which tab is shown. The one that was keeps only its places.
    fn change_tab(&mut self, change: impl FnOnce(&mut Tabs<Tab>)) {
        self.tabs.now.panes.iter_mut().for_each(Pane::sleep);
        self.leave_search();
        self.controls.focus = None;
        self.close_menu();
        change(&mut self.tabs);
        self.grab = None;
        self.drag = None;
        self.divider_drag = None;
        for p in 0..self.tabs.now.panes.len() {
            self.items_replaced(p);
            self.load(p);
        }
        self.show_shown_tab();
        self.hold = self.tabs.now.loading();
        if self.hold {
            unsafe { SetTimer(Some(self.hwnd), TIMER_HOLD, HOLD, None) };
        }
    }

    fn show_tab(&mut self, i: usize) {
        if i != self.tabs.at() && i < self.tabs.len() {
            let before = self.tab_row();
            let shown = self.tab_leaves();
            self.change_tab(|tabs| {
                tabs.show(i);
            });
            match self.glints() {
                Some(_) => self.tab_comes(shown),
                None => self.tabs_moved(before, None),
            }
        }
    }

    /// Scrolls the row of tabs to the one that is shown.
    fn show_shown_tab(&mut self) {
        let mut strip = self.strip();
        strip.reveal(self.tabs.at());
        self.tabs_scroll = strip.scroll;
        self.redraw();
    }

    fn next_tab(&mut self, back: bool) {
        let (at, count) = (self.tabs.at(), self.tabs.len());
        self.show_tab(if back { at + count - 1 } else { at + 1 } % count);
    }

    /// A tab that looks like the active pane.
    fn new_tab(&mut self, i: usize, visit: Visit) {
        let pane = self.tabs.now.pane().like(visit);
        self.tabs.insert(i, Tab::new(pane));
        self.redraw();
    }

    /// Closing the last tab closes the window.
    fn close_tab(&mut self, i: usize) {
        self.hide_tip();
        if self.tabs.len() == 1 {
            return self.title_button(Part::Close);
        }
        let before = self.tab_row();
        let closed = self.tabs.get(i).map(|t| self.tab_scene(t));
        if i == self.tabs.at() {
            let shown = self.tab_leaves();
            self.change_tab(|tabs| {
                tabs.close(i);
            });
            if self.glints().is_some() {
                self.tab_comes(shown);
            }
        } else {
            self.tabs.close(i);
            self.show_shown_tab();
            self.rehover();
        }
        if self.glints().is_none() {
            self.tabs_moved(before, closed.map(|c| (i, c.0, c.1)));
        }
    }

    fn reopen_tab(&mut self) {
        if let Some(i) = self.tabs.reopen() {
            self.show_tab(i);
        }
    }

    fn tab_key(&mut self, key: VIRTUAL_KEY) -> bool {
        match key {
            VK_T if held(VK_SHIFT) => self.reopen_tab(),
            VK_T => {
                let last = self.tabs.len();
                self.new_tab(last, Visit::new(Location::Home));
                self.show_tab(last);
            }
            VK_W => self.close_tab(self.tabs.at()),
            VK_P => self.switch_dual(),
            VK_TAB => self.next_tab(held(VK_SHIFT)),
            VK_9 => self.show_tab(self.tabs.len() - 1),
            _ if (VK_1.0..VK_9.0).contains(&key.0) => self.show_tab((key.0 - VK_1.0) as usize),
            _ => return false,
        }
        true
    }

    // Panes -----------------------------------------------------------------

    /// Makes keys, path bar and sidebar be about this pane.
    fn activate(&mut self, p: usize) {
        if p != self.tabs.now.active && p < self.tabs.now.panes.len() {
            self.leave_search();
            self.tabs.now.active = p;
            self.active_changed();
            self.redraw();
        }
    }

    /// The active pane is another one, or somewhere else.
    fn active_changed(&mut self) {
        self.typed.clear();
        self.edit = None;
        if self.tabs.now.pane().search.is_none() {
            self.typing = None;
        }
        self.parts = path::parts(self.tabs.now.pane().here());
        self.part_widths.clear();
        let title = words::titled(&self.tabs.now.pane().label());
        let _ = unsafe { SetWindowTextW(self.hwnd, &HSTRING::from(title)) };
        if let Some(shown) = &mut self.shown {
            shown.now(match self.tabs.now.pane().here() {
                Location::Folder(folder) => Some(folder),
                _ => None,
            });
        }
    }

    /// Another program wants this file to be seen.
    fn show_file(&mut self, file: PathBuf, alone: bool) {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
            return;
        };
        // Of several, the first one shows where they are, and the others are selected with it.
        if alone {
            self.go(Visit {
                selected: Some(listing::wide(name)),
                ..Visit::new(Location::Folder(folder.into()))
            });
            let _ = unsafe { SetForegroundWindow(self.hwnd) };
        }
        self.expect_shown(folder, listing::wide(name), alone);
    }

    /// Shows a second pane, or only the active one. A new pane starts in the same folder.
    fn switch_dual(&mut self) {
        self.leave_search();
        let tab = &mut self.tabs.now;
        let view = &tab.pane().view;
        let visible = view.grid.visible(view.scroll);
        let seen = view.selected.is_some_and(|i| visible.contains(&i));
        let opened = if tab.panes.len() == 1 {
            let spare = tab.spare.take();
            let new = || (1, tab.pane().like(Visit::new(tab.pane().here().clone())));
            let (p, pane) = spare.unwrap_or_else(new);
            tab.panes.insert(p, pane);
            tab.active = p;
            Some(p)
        } else {
            let other = 1 - tab.active;
            let mut pane = tab.panes.remove(other);
            pane.sleep();
            tab.spare = Some((other, pane));
            tab.active = 0;
            None
        };
        self.grab = None;
        self.drag = None;
        self.divider_drag = None;
        self.hover = None;
        for p in 0..self.tabs.now.panes.len() {
            // What is prepared belongs to a place on screen, and these have changed places.
            self.items_replaced(p);
            self.measure_selection(p);
        }
        // With another width the selected item may have moved out of sight.
        self.fit();
        if seen {
            self.selection_changed(opened.map_or(0, |p| 1 - p), false);
        }
        self.active_changed();
        match opened {
            Some(p) => self.load(p),
            None => self.forget_icons(),
        }
        self.redraw();
    }

    /// The folder something on screen leads to.
    fn place_of(&self, hit: Hit) -> Option<Location> {
        match hit {
            Hit::Part(i) => self.parts.get(i).map(|p| p.1.clone()),
            Hit::Side(Spot::Home) => Some(Location::Home),
            Hit::Side(Spot::Drives) => Some(Location::Drives),
            Hit::Side(Spot::Bin) => Some(Location::Bin),
            Hit::Side(Spot::Place(i)) => {
                let place = self.sidebar.places.get(i)?;
                Some(Location::Folder(place.path.clone()))
            }
            Hit::Side(Spot::Favourite(i)) => {
                let path = &self.sidebar.favourites.get(i)?.path;
                Some(Location::Folder(PathBuf::from(listing::os_string(path))))
            }
            Hit::Side(Spot::Drive(i)) => {
                let drive = self.sidebar.drives.get(i)?;
                Some(Location::Folder(PathBuf::from(&drive.root)))
            }
            Hit::Pane(p, On::Item(i)) => {
                let (kind, path) = self.tabs.now.panes[p].item(i)?;
                // Folders in the Recycle Bin have to be restored first.
                let opens = !kind.is_file() && *self.tabs.now.panes[p].here() != Location::Bin;
                opens.then(|| pane::leads_to(kind, path))
            }
            _ => None,
        }
    }

    /// Whether a click with the middle button opens something where it went down.
    fn middle_opens(&self) -> bool {
        match self.pressed_middle {
            Some(Hit::Pane(p, On::Folder(i))) => self.tabs.now.panes[p].folder_of(i).is_some(),
            Some(hit) => self.place_of(hit).is_some(),
            None => false,
        }
    }

    fn middle_up(&mut self, p: POINT) {
        let (x, y) = self.to_view(p);
        let hit = self.hit(x, y);
        let Some(hit) = hit.filter(|_| self.pressed_middle.take() == hit) else {
            return;
        };
        if let Hit::Title(Part::Tab(i) | Part::Cross(i)) = hit {
            self.close_tab(i);
        } else if let Hit::Pane(p, On::Folder(i)) = hit {
            if let Some(visit) = self.tabs.now.panes[p].folder_of(i) {
                self.new_tab(self.tabs.at() + 1, visit);
            }
        } else if let Some(place) = self.place_of(hit) {
            // Beside this one, without leaving what is being looked at.
            self.new_tab(self.tabs.at() + 1, Visit::new(place));
        }
    }

    // Loading ---------------------------------------------------------------

    /// Starts reading the current folder of a pane. The window stays usable meanwhile.
    fn load(&mut self, p: usize) {
        self.hide_tip();
        self.end_autoscroll();
        if let Some(loader) = &mut self.loader {
            loader.resume();
        }
        self.preview_resume();
        self.hover = None;
        if p == self.tabs.now.active {
            self.active_changed();
        }
        self.look_of_next(p);
        self.moving.asked[p] = Some(Instant::now());
        let pane = &mut self.tabs.now.panes[p];
        if pane.view.grid.below && pane.whole().bytes() > MANY_RESULTS {
            unsafe { SetTimer(Some(self.hwnd), TIMER_TIDY, TIDY_AFTER, None) };
        }
        if *pane.here() == Location::Home {
            let loaded = pane.at_hand(self.sidebar.home(self.narrow), false);
            self.loaded(loaded);
            return self.ask_recent();
        }
        unsafe { SetTimer(Some(self.hwnd), TIMER_LOADING, LOADING_DELAY, None) };
        self.search_mouse = self.mouse;
        let pane = &self.tabs.now.panes[p];
        let known = match pane.here() {
            // Refreshing is for what is there now, so it does not count.
            here @ Location::Folder(path) if !pane.shows_results() && pane.shown.1 != *here => {
                self.ahead.take(path, self.show_hidden)
            }
            _ => None,
        };
        let pane = &mut self.tabs.now.panes[p];
        let kept = pane.load(&self.post, self.show_hidden, known.is_some());
        if let Some(results) = kept {
            return self.results(results);
        }
        if let Some(known) = known {
            // As if the worker had just read it.
            let loaded = Loaded {
                generation: pane.generation,
                update: false,
                order: known.order,
                result: Ok(known.items),
                took: known.took,
                above: None,
            };
            return self.loaded(loaded);
        }
        self.redraw();
    }

    /// The pane on screen that asked for something, unless it has gone elsewhere since.
    fn asked_by(&self, generation: u64) -> Option<usize> {
        let mut panes = self.tabs.now.panes.iter();
        panes.position(|p| p.generation == generation)
    }

    fn news(&mut self, news: News) {
        match news {
            News::Loaded(loaded) => self.loaded(loaded),
            News::Sorted {
                generation,
                version,
                order,
                items,
            } => {
                if let Some(p) = self.asked_by(generation) {
                    self.sorted(p, version, order, items);
                }
            }
            News::Results(results) => self.results(results),
            News::Filtered {
                ticket,
                items,
                took,
            } => {
                if self.bench.is_some() {
                    self.stats.filters.push(took.as_secs_f64() * 1000.0);
                }
                let mut panes = self.tabs.now.panes.iter();
                if let Some(p) = panes.position(|p| p.waits_for(ticket)) {
                    let change = self.tabs.now.panes[p].filtered(items);
                    self.changed(p, change);
                }
            }
            News::Icon(icon, picture) => {
                if let Some(r) = &mut self.renderer {
                    let _ = r.add_icon(icon, picture.as_ref());
                }
                self.redraw();
            }
            News::TypeName => {
                self.fill_card();
                self.redraw();
            }
            News::Thumb(thumb, stamp, picture, origin) => {
                self.thumb_comes(thumb, stamp, picture, origin)
            }
            News::ThumbLate(thumb, stamp) => {
                let fades = self.may_move();
                if let Some(r) = &mut self.renderer
                    && r.thumb_is_late(thumb, stamp, fades)
                {
                    self.picture_seen();
                }
            }
            News::Places(places) => {
                self.sidebar.places = places;
                self.sidebar_changed();
            }
            News::Drives(drives) => {
                self.sidebar.set_drives(drives);
                self.sidebar_changed();
                for p in 0..self.tabs.now.panes.len() {
                    self.leave_removed_drive(p);
                }
            }
            News::Drive(drive) => {
                if self.sidebar.learn(drive) {
                    self.sidebar_changed();
                }
            }
            News::Shortcut(generation, folder) => {
                if let Some(p) = self.asked_by(generation) {
                    self.go_in(p, Visit::new(Location::Folder(folder)));
                }
            }
            News::Found(ticket, target) => self.found(ticket, target),
            News::Folders(folder, names) => self.suggestions_came(&folder, names),
            News::Looked(ticket, look) => self.looked(ticket, look),
            News::Inside(of, inside) => self.inside_counted(of, inside),
            News::Counted(path, number) => {
                self.counts.counted(path, number);
                self.fill_card();
                self.redraw();
            }
            News::Weighed(answer) => self.weighed(answer),
            News::Insides(inside, found, more) => self.inside_is(inside, found, more),
            News::Ahead(read) => self.read_ahead(read),
            News::Recent(paths) => self.recent_are(paths),
            News::RecentKept(kept) => self.recent_kept(kept),
            News::InPlace(state, wanted) => self.in_place_is(state, wanted),
            News::Show(file, alone) => self.show_file(file, alone),
            News::Wallpaper(which) => self.wallpaper_is(which),
            News::Helper(id, tell) => {
                if !self.gather_told(id, &tell)
                    && !self.wallpaper_told(id, &tell)
                    && let Some(tell) = self.measure_told(id, tell)
                {
                    self.helper_told(id, tell);
                }
            }
            News::HelperEnded(id) => {
                if !self.gather_ended(id) && !self.wallpaper_ended(id) && !self.measure_ended(id) {
                    self.helper_ended(id);
                }
            }
            News::Question(question) => self.put_question(question),
            News::Bin(found) => self.bin_is(found),
            News::BinWatched(watch) => self.bin_watch = Some(watch),
            News::Done(id, done) => self.done(id, done),
            News::Archive(id, say) => self.archive_says(id, say),
            News::Seven(there) => self.seven_is(there),
            News::Lifted(ticket, load) => self.lifted(ticket, load),
            News::Below(ticket, names) => self.below(ticket, names),
            News::Menu(id, tell) => self.menu_tells(id, tell),
            News::MenuEnded(id) => self.menu_ended(id),
            News::Kinds(all) => self.kinds_came(all),
            News::Marked(ticket, all) => self.marks_came(ticket, all),
            News::Marking(marking) => self.marks(marking),
            News::Users(ticket, found) => self.users_came(ticket, found),
            News::Share(ready) => self.share_ready(ready),
        }
    }

    fn inside_is(&mut self, inside: insides::Inside, found: insides::Contents, more: bool) {
        let fades = self.may_move();
        if let Some(r) = &mut self.renderer
            && r.add_inside(inside, found, more, fades)
                .is_ok_and(|seen| seen)
        {
            self.picture_seen();
        }
    }

    fn thumb_is(&mut self, thumb: Thumb, stamp: Stamp, picture: Option<Picture>, origin: Origin) {
        if thumb.shown_as == thumbs::Use::Still && self.preview.subject.is_none() {
            return;
        }
        let fades = self.may_move();
        self.picture_came = Instant::now();
        if thumb.shown_as == thumbs::Use::Inside {
            if let Some(r) = &mut self.renderer
                && r.add_page(&thumb.path, picture.as_ref(), fades)
                    .is_ok_and(|seen| seen)
            {
                self.picture_seen();
            }
            return;
        }
        let counts =
            picture.is_some() && matches!(thumb.shown_as, thumbs::Use::Tile | thumbs::Use::Card);
        // The folder may have been left while this was made. Then it stays for a while like the others.
        if let Some(r) = &mut self.renderer
            && r.add_thumb(thumb, stamp, picture.as_ref(), fades)
                .is_ok_and(|seen| seen)
        {
            if counts {
                self.filling.came(origin);
            }
            self.picture_seen();
        }
    }

    fn loaded(&mut self, mut loaded: Loaded) {
        let Some(p) = self.asked_by(loaded.generation) else {
            return;
        };
        if loaded.result.is_err() && self.leave_removed_drive(p) {
            return;
        }
        if let Some((above, gone)) = loaded.above.take() {
            return self.leave_gone_folder(p, above, &gone);
        }
        let left = if loaded.update {
            None
        } else {
            self.folder_leaves(p)
        };
        if loaded.update
            && let Location::Folder(path) = self.tabs.now.panes[p].here()
        {
            self.weights.changed(path);
        }
        let pane = &self.tabs.now.panes[p];
        // After every operation the same folder is read again, which is no update.
        let again = loaded.update || pane.shows_here();
        let other = again && loaded.result.as_ref().is_ok_and(|i| i != pane.view.full());
        let files = self.files_before(other.then_some(p));
        let change = self.tabs.now.panes[p].loaded(loaded, &self.post, &self.sidebar);
        let opened = matches!(change, Change::Opened { .. });
        self.changed(p, change);
        self.files_settle(files);
        if let Some(left) = left.filter(|_| opened) {
            self.folder_comes(p, left);
        }
    }

    /// Follows up on what happened to the contents of a pane.
    fn changed(&mut self, p: usize, change: Change) {
        match change {
            Change::Nothing => return,
            Change::More => self.rehover(),
            Change::Updated => {
                self.items_replaced(p);
                self.measure_selection(p);
                self.rehover();
            }
            Change::Opened { reveal } => {
                self.picture_came = Instant::now();
                self.forget_icons();
                self.items_replaced(p);
                if reveal {
                    self.selection_changed(p, false);
                } else {
                    self.measure_selection(p);
                }
            }
        }
        self.look_for_expected();
        self.tabs.now.panes[p].sort_if_needed(&self.post, false);
        if !self.tabs.now.loading() {
            self.hold = false;
        }
        self.redraw();
    }

    /// Keeps only the icons of the folders on screen, and the thumbnails of others for a while.
    fn forget_icons(&mut self) {
        let shown: Vec<u64> = self.tabs.now.panes.iter().map(|p| p.shown.0).collect();
        if let Some(r) = &mut self.renderer {
            let forgotten = r.forget_icons(&shown);
            self.forgotten(forgotten);
        }
    }

    fn forgotten(&mut self, (dropped, waits): (bool, bool)) {
        if dropped {
            // A little later, so that the next folder does not have to wait for it.
            unsafe { SetTimer(Some(self.hwnd), TIMER_TIDY, TIDY_AFTER, None) };
        }
        unsafe {
            if waits {
                SetTimer(Some(self.hwnd), TIMER_OLD, OLD_EVERY, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_OLD);
            }
        }
    }

    fn items_replaced(&mut self, p: usize) {
        self.hide_tip();
        // Both are about places in the list, which now mean other items.
        self.framing.take_if(|f| f.pane == p);
        if let Some(press) = &mut self.dragging.press {
            press.after = dragging::After::Nothing;
        }
        self.renaming_follows();
        if let Some(r) = &mut self.renderer {
            r.forget_names(p);
        }
    }

    // Sorting ---------------------------------------------------------------

    fn sort_by(&mut self, p: usize, column: Column) {
        self.tabs.now.panes[p].sort_by(column, &self.post);
        self.keep_order(p);
        self.redraw();
    }

    fn sorted(&mut self, p: usize, version: u64, order: Order, items: Listing) {
        let pane = &mut self.tabs.now.panes[p];
        let change = pane.sorted(version, order, items, &self.post, &self.sidebar);
        self.changed(p, change);
        let pane = &mut self.tabs.now.panes[p];
        pane.sort_if_needed(&self.post, false);
        pane.sort_results(false, &self.post);
    }

    // Searching -------------------------------------------------------------

    /// Goes to the search, which is about the active pane.
    fn open_search(&mut self) {
        self.edit = None;
        self.controls.focus = None;
        let pane = &mut self.tabs.now.panes[self.tabs.now.active];
        pane.open_search();
        if let Some(s) = &mut pane.search {
            s.field.select_all();
        }
        self.type_search();
    }

    /// Lets keys go to the search box of the active pane.
    fn type_search(&mut self) {
        let selecting = self.typing.as_ref().is_some_and(|t| t.selecting);
        self.typing = Some(Typing {
            caret: true,
            selecting,
        });
        self.blink();
        self.redraw();
    }

    /// The keys go elsewhere. A search without anything typed is none.
    fn leave_search(&mut self) {
        if self.typing.take().is_none() {
            return;
        }
        let pane = self.tabs.now.pane();
        if pane.search.is_some() && !pane.shows_results() && !self.search_text() {
            self.close_search(self.tabs.now.active);
        }
        self.redraw();
    }

    /// Closes the search box, and shows the folder as it was before.
    fn close_search(&mut self, p: usize) {
        if p == self.tabs.now.active {
            self.typing = None;
        }
        let (change, load) = self.tabs.now.panes[p].close_search();
        if load {
            self.load(p);
        } else {
            self.changed(p, change);
        }
    }

    /// Looks in the subfolders too. Returns false if there is nothing to look for.
    fn start_search(&mut self, p: usize) -> bool {
        let start = self.tabs.now.panes[p].search_below();
        if start {
            self.load(p);
        }
        start
    }

    fn stop_search(&mut self, p: usize) {
        let change = self.tabs.now.panes[p].stop_search();
        self.changed(p, change);
        self.sort_results(p);
    }

    fn search_due(&self, p: usize) -> bool {
        let search = self.tabs.now.panes[p].search.as_ref();
        search.is_some_and(|s| s.due)
    }

    fn searching(&self, p: usize) -> bool {
        let search = self.tabs.now.panes[p].search.as_ref();
        search.is_some_and(|s| s.running())
    }

    /// The button beside the search box.
    fn search_button(&mut self, p: usize) {
        if self.searching(p) {
            self.stop_search(p);
        } else if self.tabs.now.panes[p].shows_results() {
            self.tabs.now.panes[p].only_here();
            self.load(p);
        } else {
            self.start_search(p);
        }
    }

    /// Something else is in the search box.
    fn search_typed(&mut self) {
        let p = self.tabs.now.active;
        let pane = &mut self.tabs.now.panes[p];
        let (change, again) = pane.typed(&self.post, &self.sidebar);
        self.changed(p, change);
        if again {
            unsafe { SetTimer(Some(self.hwnd), TIMER_SEARCH, SEARCH_AFTER, None) };
        }
    }

    fn results(&mut self, results: Results) {
        let Some(p) = self.asked_by(results.generation) else {
            return;
        };
        let lost = matches!(results.end, Some(End::Failed(_)))
            || results.end.is_some() && results.counts.unreadable > 0;
        if lost && !results.kept && self.leave_removed_drive(p) {
            return;
        }
        if self.bench.is_some() {
            let after = results.after.as_secs_f64() * 1000.0;
            self.stats.parts.push((after, results.items.len()));
        }
        let pane = &mut self.tabs.now.panes[p];
        let change = pane.results(results, &self.post, &self.sidebar);
        self.changed(p, change);
        self.sort_results(p);
    }

    /// Results that nobody has looked through yet may still change places.
    fn sort_results(&mut self, p: usize) {
        let still = self.mouse == self.search_mouse;
        let pane = &mut self.tabs.now.panes[p];
        let view = &pane.view;
        let untouched = still && view.selected.is_none() && view.scroll == 0.0 && !view.moving();
        pane.sort_results(untouched, &self.post);
    }

    /// Opens the folder that a result is in.
    fn open_folder_of(&mut self, p: usize, i: usize) {
        if let Some(visit) = self.tabs.now.panes[p].folder_of(i) {
            self.go_in(p, visit);
        }
    }

    /// From the search box to the items.
    fn enter_items(&mut self) {
        self.leave_search();
        self.controls.keys = true;
        let p = self.tabs.now.active;
        let pane = &mut self.tabs.now.panes[p];
        if pane.view.selected.is_none() && !pane.loading {
            pane.view.go(Move::First, false);
        }
        self.selection_changed(p, true);
    }

    fn place_caret(&mut self, p: usize, x: f32, select: bool) {
        let parts = self.frame().search();
        let search = self.tabs.now.panes[p].search.as_mut();
        if let (Some(s), Some(r)) = (search, &self.renderer) {
            let at = r.edit_hit(SEARCH, parts.text.x, &s.field, x);
            s.field.place(at, select);
        }
        self.type_search();
    }

    /// A key while the search box has them. Returns false for those it has no use for.
    fn search_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) -> bool {
        let p = self.tabs.now.active;
        match key {
            VK_ESCAPE => self.end_search(p),
            VK_RETURN if !ctrl => {
                let due = self.search_due(p) || !self.tabs.now.panes[p].shows_results();
                if !(due && self.start_search(p)) {
                    self.enter_items();
                }
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT => self.enter_items(),
            _ => {
                let Some(s) = &mut self.tabs.now.panes[p].search else {
                    return false;
                };
                let before = s.field.text().to_vec();
                if !field_key(&mut s.field, key, ctrl) {
                    return false;
                }
                let other = s.field.text() != before;
                self.type_search();
                if other {
                    self.search_typed();
                }
            }
        }
        true
    }

    /// Esc: first stops a search, and then closes it.
    fn end_search(&mut self, p: usize) {
        if self.searching(p) {
            self.stop_search(p);
        } else {
            self.close_search(p);
        }
    }

    // Drives ----------------------------------------------------------------

    /// Finds out which drives there are and how full, unless that was done just now.
    fn ask_drives(&mut self) {
        if self.drives_asked.is_none_or(|t| t.elapsed() > DRIVES_AGAIN) {
            self.drives_asked = Some(Instant::now());
            shell::ask_drives(self.post.clone());
        }
    }

    /// When the drive a pane is on is gone, shows the drives that are left.
    fn leave_removed_drive(&mut self, p: usize) -> bool {
        let pane = &mut self.tabs.now.panes[p];
        let gone = |place: &Location| place.drive().is_some_and(|d| !shell::drive_exists(d));
        if !gone(pane.here()) {
            return false;
        }
        pane.history.leave(Visit::new(Location::Drives), gone);
        pane.arrived();
        self.drives_asked = None;
        self.ask_drives();
        self.load(p);
        true
    }

    /// The folder of a pane was deleted or moved away: shows the nearest one above it.
    fn leave_gone_folder(&mut self, p: usize, above: PathBuf, gone: &Path) {
        let lost = listing::wide(gone.as_os_str());
        let went = |place: &Location| match place {
            Location::Folder(path) => guard::within(&listing::wide(path.as_os_str()), &lost),
            _ => false,
        };
        let pane = &mut self.tabs.now.panes[p];
        let name = path::label(pane.here());
        pane.history
            .leave(Visit::new(Location::Folder(above)), went);
        pane.arrived();
        self.load(p);
        self.notify(words::pane::FOLDER_GONE.with(name));
    }

    /// The Home page shows what the sidebar knows, and This PC the names of the drives.
    fn sidebar_changed(&mut self) {
        for p in 0..self.tabs.now.panes.len() {
            let pane = &mut self.tabs.now.panes[p];
            match pane.here() {
                Location::Folder(_) | Location::Bin => continue,
                Location::Home => {
                    let loaded = pane.at_hand(self.sidebar.home(self.narrow), true);
                    pane.loaded(loaded, &self.post, &self.sidebar);
                }
                // The names of the drives may have changed.
                Location::Drives if pane.search.is_some() => {
                    pane.typed(&self.post, &self.sidebar);
                }
                Location::Drives => {}
            }
            self.items_replaced(p);
            self.measure_selection(p);
            self.rehover();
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
                self.ahead.stop();
                self.weights.let_go(weights::LETS_GO_NOW)();
                // Someone wants to take out the drive we are showing: do not hold on to it.
                let handle = unsafe { (*(lp.0 as *const DEV_BROADCAST_HANDLE)).dbch_handle };
                for p in 0..self.tabs.now.panes.len() {
                    let pane = &mut self.tabs.now.panes[p];
                    if let Some(folder) = pane.folder.take_if(|f| f.is(handle)) {
                        folder.let_go();
                        let volume = match pane.here() {
                            Location::Folder(path) => Some(listing::volume(path)),
                            _ => None,
                        };
                        let change = pane.stop_search();
                        if let Some(volume) = volume {
                            self.preview_let_go(volume.clone());
                            if let Some(loader) = &mut self.loader {
                                loader.let_go(volume);
                            }
                        }
                        self.changed(p, change);
                    }
                }
            }
            DBT_DEVICEQUERYREMOVEFAILED if kind == DBT_DEVTYP_HANDLE => {
                self.preview_resume();
                self.weights.resume();
                self.refresh_where(Pane::unwatched);
            }
            DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE => {
                if let Some(loader) = &mut self.loader {
                    loader.resume();
                }
                self.preview_resume();
                self.weights.resume();
                self.drives_asked = None;
                self.ask_drives();
                self.refresh_where(|p| *p.here() == Location::Drives || p.unwatched());
            }
            _ => return None,
        }
        // TRUE: go ahead.
        Some(LRESULT(1))
    }

    fn go_in(&mut self, p: usize, visit: Visit) {
        let pane = &mut self.tabs.now.panes[p];
        pane.leaving();
        pane.history.go(visit);
        pane.arrived();
        self.load(p);
    }

    fn go(&mut self, visit: Visit) {
        self.go_in(self.tabs.now.active, visit);
    }

    fn back(&mut self) {
        let p = self.tabs.now.active;
        self.tabs.now.panes[p].remember();
        if self.tabs.now.panes[p].history.back() {
            self.tabs.now.panes[p].arrived();
            self.load(p);
        }
    }

    fn forward(&mut self) {
        let p = self.tabs.now.active;
        self.tabs.now.panes[p].remember();
        if self.tabs.now.panes[p].history.forward() {
            self.tabs.now.panes[p].arrived();
            self.load(p);
        }
    }

    fn up(&mut self) {
        let here = self.tabs.now.pane().here();
        if let Some(parent) = here.parent() {
            let selected = here.name();
            self.go(Visit {
                selected,
                ..Visit::new(parent)
            });
        }
    }

    fn refresh(&mut self) {
        self.counts.forget();
        self.weights.forget();
        self.drives_asked = None;
        self.ask_drives();
        let active = self.tabs.now.active;
        self.tabs.now.panes[active].remember();
        self.tabs.now.panes[active].forget_results();
        self.load(active);
    }

    fn refresh_where(&mut self, which: impl Fn(&Pane) -> bool) {
        // This can happen at any time, such as when a drive is put in, and must not throw away a path that is being typed.
        let edit = self.edit.take();
        for p in 0..self.tabs.now.panes.len() {
            if which(&self.tabs.now.panes[p]) {
                self.tabs.now.panes[p].remember();
                self.tabs.now.panes[p].forget_results();
                self.load(p);
            }
        }
        self.edit = edit;
    }

    fn open_selected(&mut self) {
        let pane = self.tabs.now.pane();
        if *pane.here() == Location::Bin {
            if pane.view.selected.is_some() {
                self.can_change();
            }
            return;
        }
        let Some((kind, path)) = pane.view.selected.and_then(|i| pane.item(i)) else {
            return;
        };
        let place = pane::leads_to(kind, path.clone());
        if kind.pinned()
            && let Some(letter) = place.drive().filter(|d| !shell::drive_exists(*d))
        {
            let text = words::controls::NOT_CONNECTED.with(letter);
            return self.show_near_selection(&text);
        }
        if kind.is_file() {
            shell::open(path, self.post.clone(), pane.generation);
        } else {
            self.go(Visit::new(place));
        }
    }

    /// Shows a text below the selected item until something else happens.
    fn show_near_selection(&mut self, text: &str) {
        let items = self.area(self.tabs.now.active).items;
        let view = &self.tabs.now.pane().view;
        let Some(i) = view.selected else { return };
        let r = view.grid.tile(i, view.scroll);
        self.show_text(text, items.x + r.x, items.y + r.y + r.h - 24.0);
    }

    // Input -----------------------------------------------------------------

    fn to_view(&self, p: POINT) -> (f32, f32) {
        let scale = 96.0 / self.dpi();
        (p.x as f32 * scale, p.y as f32 * scale)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(hit) = self.hit_above(x, y) {
            return Some(hit);
        }
        let frame = self.frame();
        if y < TITLE {
            return self.strip().hit(x, y).map(Hit::Title);
        }
        if y < frame::TOP || frame.status().contains(x, y) {
            return self.hit_bars(x, y);
        }
        if frame.side_edge().is_some_and(|e| e.contains(x, y)) {
            return Some(Hit::SideEdge);
        }
        let side = frame.sidebar();
        if side.contains(x, y) {
            let y = y - side.y;
            let title = || self.sidebar.title_at(x, y, side.w).map(Hit::SideTitle);
            let spot = self.sidebar.hit(x, y, side.w).map(Hit::Side);
            return spot.or_else(title);
        }
        if frame.divider().is_some_and(|d| d.contains(x, y)) {
            return Some(Hit::Divider);
        }
        if let Some(hit) = self.hit_preview(x, y) {
            return Some(hit);
        }
        let mut panes = self.tabs.now.panes.iter().enumerate();
        panes.find_map(|(p, pane)| {
            let area = self.area(p);
            let r = self.renderer.as_ref();
            let note = r.map_or(0.0, |r| r.note_button(pane.note().and_then(|n| n.1)));
            let state = r.and_then(|r| r.state_buttons[p]);
            let on = pane.hit(&area, x, y, note, state)?;
            let mut on = self.on_marked(p, x - area.items.x, y - area.items.y, on);
            if let On::Item(i) = on
                && let Some(r) = &self.renderer
            {
                let tile = pane.view.grid.tile(i, pane.view.scroll);
                let name = r.folder_place(p, i, &pane.view.grid, tile);
                if name.is_some_and(|n| n.contains(x - area.items.x, y - area.items.y)) {
                    on = On::Folder(i);
                }
            }
            Some(Hit::Pane(p, on))
        })
    }

    /// Finds out again what is under the mouse, after things moved below it.
    fn rehover(&mut self) {
        if self.tracking && !self.is_held() && self.autoscroll.is_none() {
            let mut p = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(self.hwnd, &mut p);
            }
            let (x, y) = self.to_view(p);
            let on_item = |hit: &Hit| {
                let Hit::Pane(_, on) = hit else { return false };
                on.item().is_some()
            };
            let hit = self.hit(x, y);
            let hit = hit.filter(|hit| !(self.scrolling && on_item(hit)));
            if self.hover != hit {
                self.hide_tip();
                self.hover = hit;
                self.hover_changed();
            }
        }
    }

    fn set_hover(&mut self, hit: Option<Hit>) {
        if self.hover != hit {
            self.hide_tip();
            self.hover = hit;
            self.menu_hovered();
            self.hover_changed();
            self.redraw();
        }
    }

    /// Asks Windows to tell when the mouse leaves the contents or the title bar.
    fn track(&mut self, title: bool) {
        let tracking = if title {
            &mut self.tracking_title
        } else {
            &mut self.tracking
        };
        if !*tracking {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: if title {
                    TME_LEAVE | TME_NONCLIENT
                } else {
                    TME_LEAVE
                },
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            *tracking = unsafe { TrackMouseEvent(&mut track) }.is_ok();
        }
    }

    fn mouse_move(&mut self, p: POINT) {
        self.track(false);
        let (x, y) = self.to_view(p);
        // Windows also sends this when the mouse did not move.
        let moved = self.mouse != (x, y);
        self.mouse = (x, y);
        if let Some(d) = &self.drag {
            let items = self.area(d.pane).items;
            let start = d
                .began
                .iter()
                .find(|c| c.0 == d.column)
                .map_or(0.0, |c| c.1);
            let wanted = x + d.offset - items.x - start;
            let pane = &mut self.tabs.now.panes[d.pane];
            pane.set_columns(pane.chosen.drag(&d.began, d.column, wanted, items.w));
            self.redraw();
            return;
        }
        if let Some(offset) = self.divider_drag {
            self.tabs.now.split = self.frame().split_at(x - offset);
            self.redraw();
            return;
        }
        if self.side_moved(x, y) || self.preview_moved(x, y) {
            return;
        }
        if self.framing.is_some() {
            return self.frame_moved(x, y);
        }
        if self.press_moved(x, y) {
            return;
        }
        if self.renaming_moved(x, y) {
            return;
        }
        if self.tab_drag.is_some() {
            return self.drag_tab(x);
        }
        if self.controls.sliding.is_some() {
            return self.slide(x);
        }
        if self.form.as_ref().is_some_and(|f| f.form.selecting) {
            return self.form_mouse(x, true);
        }
        if self.edit.as_ref().is_some_and(|e| e.selecting) {
            self.edit_mouse(x, true);
            return;
        }
        if self.typing.as_ref().is_some_and(|t| t.selecting) {
            self.place_caret(self.tabs.now.active, x, true);
            return;
        }
        if let Some((p, grab)) = self.grab {
            let area = self.area(p);
            let pane = &mut self.tabs.now.panes[p];
            if let Some(thumb) = pane.thumb(&area) {
                let travel = area.items.h - thumb.h;
                let part = ((y - area.items.y - grab) / travel.max(1.0)) as f64;
                pane.view.jump(part * pane.view.grid.max_scroll());
                self.scrolls();
                self.redraw();
            }
        } else {
            // Whoever moves the mouse wants to know what is below it.
            self.scrolling &= self.gliding();
            let hit = self.hit(x, y);
            self.set_hover(hit);
            if moved && self.controls.tip.is_none() && self.controls.card.is_none() {
                let time = self.tip_after();
                unsafe { SetTimer(Some(self.hwnd), TIMER_TIP, time, None) };
            }
        }
    }

    /// Another window is in front, and the left button goes down in ours. Over an item ours stays where it is, or it would
    /// cover the place where the item is to go.
    fn stays_behind(&mut self) -> bool {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        let item = matches!(
            self.hit(x, y),
            Some(Hit::Pane(_, On::Item(_) | On::Folder(_)))
        );
        self.behind = item && !touched();
        self.behind
    }

    fn mouse_down(&mut self, p: POINT) {
        let (x, y) = self.to_view(p);
        let hit = self.hit(x, y);
        self.last_down = hit;
        self.pressed_for = None;
        self.hide_tip();
        self.controls.keys = false;
        self.controls.focus = None;
        if let Some(Hit::Form(part)) = hit {
            self.pressed = hit;
            if self.form_down(part, x) {
                unsafe { SetCapture(self.hwnd) };
            }
            return self.redraw();
        }
        if matches!(
            hit,
            Some(
                Hit::Entry(..)
                    | Hit::Menu
                    | Hit::Suggested(_)
                    | Hit::Notice
                    | Hit::NoticeButton(_)
                    | Hit::Question
                    | Hit::Answer(_)
                    | Hit::Busy(_)
            )
        ) {
            self.pressed = hit.filter(|h| !matches!(h, Hit::Entry(..)) || self.entry_holds());
            self.pressed_for = hit.and_then(|h| self.click_for(h));
            self.redraw();
            return;
        }
        // As in Windows, a click beside a menu closes it and does nothing else.
        if self.close_menu() {
            self.pressed = None;
            return;
        }
        self.typed.clear();
        if self.renaming_down(x, y) {
            self.pressed = None;
            unsafe { SetCapture(self.hwnd) };
            return;
        }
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
        if !matches!(hit, Some(Hit::Preview(_) | Hit::PreviewEdge)) {
            self.unmark_preview();
        }
        match hit {
            Some(Hit::Search) => {
                let p = self.tabs.now.active;
                if self.typing.is_none() {
                    self.open_search();
                }
                if self.search_text() {
                    self.place_caret(p, x, held(VK_SHIFT));
                }
                if let Some(t) = &mut self.typing {
                    t.selecting = true;
                }
                unsafe { SetCapture(self.hwnd) };
                return;
            }
            Some(Hit::SearchCross) => {}
            _ => self.leave_search(),
        }
        self.pressed_for = hit.and_then(|h| self.click_for(h));
        self.redraw();
        match hit {
            Some(Hit::Pane(p, on)) => {
                self.activate(p);
                self.pane_down(p, on, x, y);
            }
            Some(Hit::Divider) => {
                self.divider_drag = self.frame().divider().map(|d| x - d.x);
                unsafe { SetCapture(self.hwnd) };
            }
            Some(hit @ (Hit::PreviewEdge | Hit::Preview(_))) => self.preview_down(hit, x, y),
            Some(hit @ (Hit::Side(_) | Hit::SideTitle(_) | Hit::SideEdge)) => {
                self.side_down(hit, x, y);
            }
            Some(Hit::Slider) => {
                self.slider_down(x);
                unsafe { SetCapture(self.hwnd) };
            }
            Some(Hit::Title(Part::Tab(i))) => self.tab_down(i, x),
            // A finger has no way to see first that it is on a cross.
            Some(Hit::Title(Part::Cross(i))) if i != self.tabs.at() && touched() => {
                self.pressed = None;
                self.tab_down(i, x);
            }
            _ => {}
        }
    }

    fn tab_down(&mut self, i: usize, x: f32) {
        self.show_tab(i);
        self.tab_drag = Some(TabDrag {
            offset: x - self.strip().tab(i).x,
            began: x,
            left: None,
        });
        unsafe { SetCapture(self.hwnd) };
    }

    fn drag_tab(&mut self, x: f32) {
        const STARTS_AFTER: f32 = 6.0;
        let strip = self.strip();
        let (at, room) = (self.tabs.at(), strip.room());
        let Some(drag) = &mut self.tab_drag else {
            return;
        };
        if drag.left.is_none() && (x - drag.began).abs() < STARTS_AFTER {
            return;
        }
        let last = strip.tab(strip.count - 1);
        let end = (last.x + last.w).min(room.x + room.w) - last.w;
        let left = (x - drag.offset).min(end).max(room.x);
        drag.left = Some(left);
        self.tabs.move_to(at, strip.place(left));
        self.redraw();
    }

    fn pane_down(&mut self, p: usize, on: On, x: f32, y: f32) {
        let area = self.area(p);
        let pane = &mut self.tabs.now.panes[p];
        match on {
            On::Scrollbar => {
                let Some(thumb) = pane.thumb(&area) else {
                    return;
                };
                if y >= thumb.y && y < thumb.y + thumb.h {
                    self.grab = Some((p, y - thumb.y));
                    unsafe { SetCapture(self.hwnd) };
                } else {
                    let page = area.items.h as f64 * 0.9;
                    let page = if y < thumb.y { -page } else { page };
                    self.glide(p, page);
                }
            }
            On::Line(column) => {
                let began = pane.columns();
                if let Some(c) = began.iter().find(|c| c.0 == column) {
                    self.drag = Some(Drag {
                        pane: p,
                        column,
                        offset: area.items.x + c.1 + c.2 - x,
                        began,
                    });
                    unsafe { SetCapture(self.hwnd) };
                }
            }
            On::Item(i) | On::Folder(i) => {
                self.press_item(p, i, x, y);
            }
            On::Tick(i) => self.press_tick(p, i),
            On::Empty if !pane.loading => {
                self.press_empty(p, x, y);
            }
            On::Empty | On::Star(_) | On::Column(_) | On::Title | On::Close | On::Heading(_) => {}
            On::Note | On::NoteButton | On::StateButton => {}
        }
    }

    fn mouse_up(&mut self, p: POINT) {
        if self.preview_up() || self.side_up() {
            self.pressed = None;
            return;
        }
        if self.framing.is_some() {
            let framed = self.frame_ends();
            let _ = unsafe { ReleaseCapture() };
            if framed {
                self.pressed = None;
                return;
            }
        }
        self.press_ends(true);
        let selecting = self.edit.as_ref().is_some_and(|e| e.selecting)
            || self.renaming.as_ref().is_some_and(|r| r.selecting)
            || self.typing.as_ref().is_some_and(|t| t.selecting)
            || self.form.as_ref().is_some_and(|f| f.form.selecting);
        let dragging = self.tab_drag.take().is_some()
            || self.divider_drag.take().is_some()
            || self.controls.sliding.take().is_some();
        let dragged = self.drag.take().map(|d| d.pane);
        if let Some(p) = dragged {
            self.keep_columns(p);
        }
        if self.grab.take().is_some() || dragged.is_some() || dragging || selecting {
            // Also ends selecting, in WM_CAPTURECHANGED or right here.
            let _ = unsafe { ReleaseCapture() };
            self.stop_selecting();
            self.pressed = None;
            self.redraw();
            return;
        }
        let (x, y) = self.to_view(p);
        let hit = self.hit(x, y);
        if self.pressed.take() == hit {
            match hit {
                // Shown already when it was pressed.
                Some(Hit::Title(Part::Tab(_))) | None => {}
                Some(hit) if self.click_for(hit) != self.pressed_for => self.has_changed(),
                Some(hit) => self.click(hit),
            }
        }
        self.redraw();
    }

    /// Goes somewhere, or reads it again when already there. Going up selects where we were.
    fn go_to(&mut self, place: Option<Location>) {
        let Some(place) = place else { return };
        let results = self.tabs.now.pane().shows_results();
        let here = self.tabs.now.pane().here();
        if *here == place && !results {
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
    fn fit_column(&mut self, p: usize, column: Column) {
        let Some(contents) = self.contents_width(p, column) else {
            return;
        };
        let pane = &mut self.tabs.now.panes[p];
        let (now, width) = (pane.columns(), pane.view.grid.width);
        pane.set_columns(pane.chosen.fit(&now, column, contents, width));
        self.keep_columns(p);
        self.redraw();
    }

    /// The same for all of them.
    fn fit_columns(&mut self, p: usize) {
        let now = self.tabs.now.panes[p].columns();
        let each = now.iter().map(|c| self.contents_width(p, c.0));
        let Some(contents) = each.collect::<Option<Vec<f32>>>() else {
            return;
        };
        let pane = &mut self.tabs.now.panes[p];
        let width = pane.view.grid.width;
        if !now.is_empty() {
            pane.set_columns(pane.chosen.fit_all(&now, &contents, width));
            self.keep_columns(p);
            self.redraw();
        }
    }

    fn contents_width(&mut self, p: usize, column: Column) -> Option<f32> {
        let pane = &self.tabs.now.panes[p];
        let known = gathering::now(&pane.details);
        let r = self.renderer.as_mut()?;
        r.contents_width(&pane.view, &self.sidebar, &known, column)
            .ok()
    }

    /// What there is to say about something that is not a button.
    fn tip_text(&self, hit: Hit) -> Option<Vec<u16>> {
        match hit {
            Hit::Pane(p, On::Folder(i)) => {
                let folder = self.tabs.now.panes[p].folder_of(i)?;
                Some(path::full(&folder.location))
            }
            // In a narrow pane there is little room for it.
            Hit::Pane(p, On::Note) => {
                let status = self.tabs.now.panes[p].status();
                (!status.is_empty()).then(|| status.encode_utf16().collect())
            }
            Hit::Pane(p, On::Title) => Some(path::full(self.tabs.now.panes[p].here())),
            Hit::Title(Part::Tab(i)) => {
                let panes = &self.tabs.get(i)?.panes;
                let paths: Vec<_> = panes.iter().map(|p| path::full(p.here())).collect();
                Some(paths.join(&(b'\n' as u16)))
            }
            _ => None,
        }
    }

    fn hide_tip(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_TIP) };
        if self.controls.card.is_some() {
            self.goes(controls::Fresh::Card);
        }
        let card = self.controls.card.take().is_some();
        if self.controls.tip.take().is_some() || card {
            self.redraw();
        }
    }

    fn switch_view(&mut self) {
        self.hide_tip();
        let p = self.tabs.now.active;
        let grid = &self.tabs.now.panes[p].view.grid;
        // Home has only one way to show things.
        if !grid.cards {
            let list = !grid.list;
            let before = self.view_leaves(p);
            self.keep(p, |own| own.list = Some(list));
            self.view_comes(p, before);
        }
    }

    /// Makes the pictures of a pane larger or smaller, keeping the item `at` in place.
    fn zoom(&mut self, p: usize, by: i32, at: Option<usize>) {
        self.hide_tip();
        let grid = &self.tabs.now.panes[p].view.grid;
        let size = file_explorer::grid::stop_after(grid.list, grid.size(), by);
        let ends = size == grid.size();
        if self.wheel_ends(by, ends) && ends {
            self.gives(p, by > 0);
        }
        self.size_folder(p, size, at);
    }

    fn zoom_wheel(&mut self, delta: i16, screen: POINT) {
        const NOTCH: i32 = WHEEL_DELTA as i32;
        let delta = delta as i32;
        if self.zoom_rest.signum() == -delta.signum() {
            self.zoom_rest = 0;
        }
        self.zoom_rest += delta;
        let steps = self.zoom_rest / NOTCH;
        self.zoom_rest %= NOTCH;
        let mut p = screen;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        if let Some(Hit::Pane(p, on)) = self.hit(x, y).filter(|_| steps != 0) {
            self.zoom(p, steps, on.item());
        }
    }

    fn scroll_sidebar(&mut self, by: f32) {
        self.sidebar.scroll_by(by, self.frame().sidebar().h);
    }

    // Typing a path ---------------------------------------------------------

    fn edit_path(&mut self) {
        self.leave_search();
        self.controls.focus = None;
        let text = match self.tabs.now.pane().here() {
            Location::Home | Location::Drives => Vec::new(),
            // It can be typed too.
            bin @ Location::Bin => path::label(bin).encode_utf16().collect(),
            Location::Folder(p) => listing::wide(p.as_os_str()),
        };
        self.edit = Some(Edit {
            suggested: Suggestions::new(&text),
            reading: None,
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
            self.blink();
            self.suggest(false);
        }
        self.redraw();
    }

    fn blink(&self) {
        // Windows gives INFINITE when blinking is turned off.
        let time = unsafe { GetCaretBlinkTime() };
        if time != 0 && time != u32::MAX {
            unsafe { SetTimer(Some(self.hwnd), TIMER_CARET, time, None) };
        }
    }

    /// The mouse no longer selects text.
    fn stop_selecting(&mut self) {
        if let Some(open) = &mut self.form {
            open.form.selecting = false;
        }
        if let Some(e) = &mut self.edit {
            e.selecting = false;
        }
        if let Some(t) = &mut self.typing {
            t.selecting = false;
        }
        if let Some(r) = &mut self.renaming {
            r.selecting = false;
        }
    }

    fn edit_mouse(&mut self, x: f32, select: bool) {
        if let (Some(e), Some(r)) = (&mut self.edit, &self.renderer) {
            let at = r.edit_hit(PATH_BAR, self.path_box.x + render::EDIT_PAD, &e.field, x);
            e.field.place(at, select);
        }
        self.edited();
    }

    fn edit_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) {
        if self.suggested_key(key) {
            return;
        }
        let Some(e) = &mut self.edit else { return };
        let before = e.field.text().to_vec();
        match key {
            VK_ESCAPE => return self.stop_editing(),
            VK_RETURN => {
                e.suggested.close();
                self.tickets += 1;
                e.ticket = self.tickets;
                let here = self.tabs.now.pane().here().clone();
                shell::find(before, here, self.post.clone(), e.ticket);
                return;
            }
            VK_L if ctrl => e.field.select_all(),
            _ if field_key(&mut e.field, key, ctrl) => {}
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
                e.suggested.close();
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
        let mut source = INPUT_MESSAGE_SOURCE::default();
        let time = unsafe {
            let _ = GetCurrentInputMessageSource(&mut source);
            GetMessageTime() as u32
        };
        let known_touchpad = source.deviceType == IMDT_TOUCHPAD;
        let step = wheel::step(self.wheel_step, delta as i32, time, known_touchpad);
        self.wheel_step = Some(step);
        let line = if step.touchpad {
            wheel::TOUCHPAD_LINE
        } else {
            wheel::LINE
        };
        // What is chosen here is about the mouse. A touchpad goes as far as Windows is set to.
        let chosen = self.choices.wheel.lines().filter(|_| !step.touchpad);
        let distance = step.distance(match chosen.unwrap_or(lines) {
            u32::MAX => self.area(0).items.h as f64 * 0.9,
            n => n as f64 * line,
        });
        let mut p = screen;
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.to_view(p);
        if self.menu_wheel(x, y, distance as f32) || self.suggested_wheel(x, y, distance) {
            return;
        }
        self.close_menu();
        if self.frame().sidebar().contains(x, y) {
            self.scroll_sidebar(distance as f32);
            self.hover = self.hit(x, y);
            self.redraw();
            return;
        }
        if y < TITLE {
            let mut strip = self.strip();
            strip.scroll_by(distance as f32);
            self.tabs_scroll = strip.scroll;
            self.rehover();
            self.redraw();
            return;
        }
        if self.over_preview(x, y) {
            if step.touchpad {
                self.preview.scroll.jump_by(distance);
                self.redraw();
            } else {
                self.glide_preview(distance);
            }
            return;
        }
        // The pane under the mouse, whichever is active.
        let p = match self.hit(x, y) {
            Some(Hit::Pane(p, _)) => p,
            _ => self.tabs.now.active,
        };
        if !step.touchpad {
            self.glide(p, distance);
        } else {
            // Touchpads send many small steps that are already smooth.
            self.tabs.now.panes[p].view.jump_by(distance);
            self.scrolls();
        }
        // What is under the mouse is found out whenever the window is drawn.
        self.track(false);
        self.redraw();
    }

    fn glide(&mut self, p: usize, distance: f64) {
        let before = self.gliding();
        self.tabs.now.panes[p].view.glide_by(distance);
        self.start_gliding(before);
    }

    /// Items passing below the mouse are not highlighted, until the page has stood still a moment.
    fn scrolls(&mut self) {
        self.scrolling = true;
        unsafe { SetTimer(Some(self.hwnd), TIMER_STILL, STILL_AFTER, None) };
    }

    fn gliding(&self) -> bool {
        let files = self.tabs.now.panes.iter().any(|p| p.view.moving());
        files || self.preview.scroll.moving() || self.autoscrolls()
    }

    /// Starts the clock of a movement, unless something was moving `before`.
    fn start_gliding(&mut self, before: bool) {
        if !self.gliding() {
            return;
        }
        self.scrolls();
        if before {
            return;
        }
        self.screen_period();
        self.pace
            .start(self.renderer.as_ref().map_or(0, |r| r.frames()));
        let (now, rate) = system::ticks();
        let period = self.pace.period(self.period);
        self.clock.start(now as f64 / rate, period);
    }

    /// How long the screen that the window is on shows a picture, as far as it says so.
    fn screen_period(&mut self) -> f64 {
        let screen = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        if self.screen != screen {
            self.screen = screen;
            self.period = system::refresh_period(screen);
            self.pace.forget_screen();
            self.moving.pace.forget_screen();
        }
        self.period
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        // AltGr counts as Ctrl and Alt together, but it is for typing.
        let ctrl = held(VK_CONTROL) && !held(VK_MENU);
        self.hide_tip();
        if key == VK_ESCAPE && self.side_cancel() {
            return true;
        }
        if ctrl && matches!(key, VK_C | VK_X | VK_V) && self.text_key(key) {
            return true;
        }
        if self.renaming.is_some() && !(ctrl && matches!(key, VK_W | VK_T | VK_TAB)) {
            self.renaming_key(key, ctrl);
            return true;
        }
        if ctrl && self.tab_key(key) {
            return true;
        }
        if self.edit.is_none() && self.control_key(key, ctrl) {
            return true;
        }
        if key == VK_F6 || (key == VK_TAB && self.edit.is_none()) {
            self.leave_search();
            self.activate(1 - self.tabs.now.active);
            return true;
        }
        let info = key == VK_F12 || (ctrl && key == VK_I);
        if self.edit.is_some() && !info && key != VK_F5 {
            self.edit_key(key, ctrl);
            return true;
        }
        if ctrl && key == VK_F {
            self.open_search();
            return true;
        }
        if self.typing.is_some() && self.search_key(key, ctrl) {
            return true;
        }
        if self.file_key(key, ctrl) {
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
                    VK_RETURN if ctrl => {
                        let p = self.tabs.now.active;
                        let pane = self.tabs.now.pane();
                        if let Some(i) = pane.view.selected.filter(|_| pane.view.grid.below) {
                            self.open_folder_of(p, i);
                        }
                    }
                    VK_RETURN if self.repeated || self.open_several() => {}
                    VK_RETURN => self.open_selected(),
                    VK_BACK => self.up(),
                    VK_F5 => self.refresh(),
                    VK_R if ctrl => self.refresh(),
                    VK_L if ctrl => self.edit_path(),
                    VK_A if ctrl && held(VK_SHIFT) => self.select_lost(),
                    VK_A if ctrl => self.select_all(),
                    VK_G if ctrl => self.switch_view(),
                    VK_OEM_PLUS | VK_ADD if ctrl => self.zoom(self.tabs.now.active, 1, None),
                    VK_OEM_COMMA if ctrl => self.open_settings(),
                    VK_OEM_MINUS | VK_SUBTRACT if ctrl => self.zoom(self.tabs.now.active, -1, None),
                    // Only for something selected: with the menu one sees what it is about.
                    VK_D if ctrl && self.tabs.now.pane().view.selected.is_some() => {
                        self.pin_chosen();
                    }
                    VK_H if ctrl => self.switch_hidden(),
                    _ if info => {
                        self.stats.shown = !self.stats.shown;
                        self.redraw();
                    }
                    VK_ESCAPE if self.cancel_waiting() => {}
                    VK_ESCAPE if self.marking_stops() => {}
                    VK_ESCAPE if self.archive_cancelled() => {}
                    VK_ESCAPE if self.tabs.now.pane().search.is_some() => {
                        self.end_search(self.tabs.now.active)
                    }
                    VK_ESCAPE => {
                        let p = self.tabs.now.active;
                        self.tabs.now.panes[p].view.select(None);
                        self.selection_changed(p, false);
                    }
                    _ => return false,
                }
                return true;
            }
        };
        let p = self.tabs.now.active;
        let pane = &mut self.tabs.now.panes[p];
        self.controls.keys = true;
        if !pane.loading {
            pane.view.go(step, held(VK_SHIFT));
            self.selection_changed(p, true);
            self.keys_moved();
        }
        true
    }

    fn switch_weigh(&mut self) {
        self.choose(|c| c.weigh = !c.weigh);
        self.fill_card();
        self.save_soon();
        self.settings_changed();
        self.redraw();
    }

    fn switch_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.counts.forget();
        self.refresh_where(|_| true);
    }

    /// Keys that change files or the clipboard. Held down, they count only once. While something is
    /// being typed they do nothing at all.
    fn file_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) -> bool {
        let shift = held(VK_SHIFT);
        let ours = match key {
            VK_DELETE | VK_F2 | VK_F7 => !ctrl,
            VK_N => ctrl && shift,
            VK_C | VK_X | VK_V | VK_Z | VK_Y => ctrl,
            VK_INSERT => ctrl != shift,
            _ => false,
        };
        // Alt makes them something else, and AltGr is for typing.
        if !ours || held(VK_MENU) {
            return false;
        }
        if self.typing.is_some() || self.repeated {
            return true;
        }
        match key {
            VK_DELETE => self.delete_selected(shift),
            VK_F2 => self.rename_selected(),
            VK_F7 => self.enclose_selected(),
            VK_N => self.new_folder(),
            VK_C if self.copy_preview() => {}
            VK_INSERT if ctrl => self.copy_selected(false),
            // Their names there are made up.
            VK_C if *self.tabs.now.pane().here() == Location::Bin => {
                self.can_change();
            }
            VK_C if shift && ctrl => {
                let paths = self.chosen().into_iter().map(|i| i.path);
                self.copy_paths(paths.collect());
            }
            VK_C => self.copy_selected(false),
            VK_X => self.copy_selected(true),
            VK_V | VK_INSERT => self.paste(),
            VK_Z => self.undo(shift),
            _ => self.undo(true),
        }
        true
    }

    fn select_all(&mut self) {
        let p = self.tabs.now.active;
        let pane = &mut self.tabs.now.panes[p];
        if !pane.loading {
            pane.view.select_all();
            // The page stays where it is.
            self.measure_selection(p);
            self.redraw();
        }
    }

    /// Several items were selected before a click, an arrow key or Esc let go of them.
    fn select_lost(&mut self) {
        let p = self.tabs.now.active;
        let pane = &mut self.tabs.now.panes[p];
        if !pane.loading && pane.view.select_lost() {
            self.measure_selection(p);
            self.redraw();
        }
    }

    fn type_char(&mut self, c: u16) {
        if self.renaming.is_some() {
            return self.renaming_char(c);
        }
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
        if self.typing.is_some() {
            let pane = &mut self.tabs.now.panes[self.tabs.now.active];
            if let Some(s) = pane.search.as_mut().filter(|_| c >= 0x20 && c != 0x7F) {
                s.field.insert(&[c]);
                self.type_search();
                self.search_typed();
            }
            return;
        }
        if self.controls.focus.is_some() || self.controls.menu.is_some() {
            return;
        }
        // A space can continue a name but not start one.
        if self.tabs.now.pane().loading || c < 0x20 || c == 0x7F || held(VK_CONTROL) {
            return;
        }
        if self.typed_at.elapsed() > Duration::from_millis(900) {
            self.typed.clear();
        }
        self.typed_at = Instant::now();
        if c == 0x20 && self.typed.is_empty() {
            self.play_or_pause();
            return;
        }
        self.typed.push(c);
        self.controls.keys = true;
        let p = self.tabs.now.active;
        // On the Home page the items are known by their titles.
        let mut titles = Vec::new();
        if *self.tabs.now.panes[p].here() == Location::Home {
            let view = &self.tabs.now.panes[p].view;
            let named = 0..view.items.len();
            titles.extend(named.map(|i| render::shown_name(view, &self.sidebar, i).0.into()));
        }
        if self.tabs.now.panes[p].view.type_ahead(&self.typed, &titles) {
            self.selection_changed(p, true);
            self.keys_moved();
        }
    }

    fn selection_changed(&mut self, p: usize, smooth: bool) {
        let overflow = self.measure_selection(p);
        let before = self.gliding();
        self.tabs.now.panes[p].view.reveal(overflow, smooth);
        self.start_gliding(before);
        self.redraw();
    }

    /// Makes room for the full name of the selected item.
    fn measure_selection(&mut self, p: usize) -> f32 {
        let pane = &mut self.tabs.now.panes[p];
        let overflow = match &mut self.renderer {
            Some(r) => r
                .select(p, &pane.view, &self.sidebar, &pane.chosen)
                .unwrap_or(0.0),
            None => 0.0,
        };
        pane.view.set_overflow(overflow);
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
            side: self.side.width,
            split: (self.tabs.now.panes.len() > 1).then_some(self.tabs.now.split),
            preview: (self.preview.open && *self.tabs.now.pane().here() != Location::Home)
                .then(|| self.preview.width.unwrap_or(frame::PREVIEW)),
            active: self.tabs.now.active,
            searching: self.typing.is_some() || self.search_text(),
        }
    }

    /// Where the parts of a pane are.
    fn area(&self, p: usize) -> Area {
        let area = self.frame().pane(p);
        let pane = &self.tabs.now.panes[p];
        let area = if pane.note().is_some() {
            area.with_note()
        } else {
            area
        };
        if pane.view.grid.rows_only() && pane.message.is_none() {
            area
        } else {
            area.without_header()
        }
    }

    /// Matches the contents to the window's current size.
    fn fit(&mut self) {
        self.scroll_sidebar(0.0);
        self.fit_tools();
        let mut strip = self.strip();
        strip.scroll_by(0.0);
        self.tabs_scroll = strip.scroll;
        // Rows must not get another height under the mouse while something is held or typed there.
        let busy = self.grab.is_some()
            || self.drag.is_some()
            || self.framing.is_some()
            || self.renaming.is_some()
            || self.dragging.press.is_some()
            || self.dragging.is_over()
            || self.controls.sliding.is_some()
            || self.scrolling;
        for p in 0..self.tabs.now.panes.len() {
            let items = self.area(p).items;
            if items.w == 0.0 && self.frame().one_hidden() {
                continue;
            }
            let pane = &mut self.tabs.now.panes[p];
            pane.view.resize(items.w, items.h);
            let end = frame::columns_end(&pane.columns());
            pane.view.grid.row_end = end;
            if let Some(r) = &mut self.renderer {
                (pane.view).fit_lines(busy || pane.view.moving(), |v| {
                    r.lines_needed(v, &self.sidebar)
                });
            }
            // Names in the list are cut elsewhere when the window gets wider.
            let mut r = self.renderer.as_mut();
            if let Some(r) = &mut r {
                r.set_query(p, pane.looked_for());
            }
            if r.is_some_and(|r| r.set_shape(p, &pane.view.grid, &pane.chosen)) {
                self.measure_selection(p);
            }
        }
    }

    /// Places the parts of the path that fit.
    fn fit_path(&mut self) {
        let frame = self.frame();
        let Some(r) = &self.renderer else { return };
        if self.part_widths.is_empty() {
            let width = |p: &(String, _)| (r.text_width(&p.0) + 2.0 * PART_PAD).ceil();
            self.part_widths = self.parts.iter().map(width).collect();
        }
        self.path_box = frame.path();
        self.part_places.clear();
        let bar = self.path_box;
        let with_gaps: Vec<f32> = self.part_widths.iter().map(|w| w + PART_GAP).collect();
        // The end stays free, to click for typing.
        let room = bar.w - 60.0;
        let last = with_gaps.len().max(1) - 1;
        let first = if frame.short_path() {
            last
        } else {
            path::first_part(&with_gaps, room)
        };
        let more = first > 0 && !frame.short_path();
        let mut x = bar.x + if more { 24.0 } else { PART_LEFT };
        for (i, w) in self.part_widths.iter().enumerate().skip(first) {
            let end = bar.x + bar.w - if frame.short_path() { 4.0 } else { 24.0 };
            let w = w.min((end - x).max(0.0));
            self.part_places.push((i, Rect { x, w, ..bar }));
            x += w + PART_GAP;
        }
    }

    fn redraw(&self) {
        self.moving.changed.set(true);
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    /// Draws one step of any movement. Returns whether there is more to come.
    fn animate(&mut self) -> bool {
        let find = self.bench.as_ref().is_some_and(|b| b.find.is_some());
        if self.bench.is_some() && (find || !self.tabs.now.loading()) {
            return self.bench_step();
        }
        self.glide_step()
    }

    /// Whether the main loop draws one step after the other now.
    fn draws_steps(&self) -> bool {
        let waiting = !self.arriving.is_empty();
        self.gliding() || self.moving() || self.fading() || waiting || self.bench_scrolls()
    }

    /// Whether a thumbnail is appearing.
    fn fading(&self) -> bool {
        self.renderer.as_ref().is_some_and(|r| r.fading()) && !self.hold
    }

    fn glide_step(&mut self) -> bool {
        self.take_over();
        let gliding = self.gliding();
        let moving = self.moving();
        let fading = self.fading();
        if !gliding && !moving && !fading {
            return false;
        }
        self.moves_step();
        let (now, rate) = system::ticks();
        if self.pictures_due(fading) {
            self.moving.changed.set(true);
        }
        if gliding {
            let period = self.pace.period(self.period);
            let passed = self.clock.next(now as f64 / rate, period);
            let panes = &mut self.tabs.now.panes;
            panes.iter_mut().for_each(|p| p.view.tick(passed));
            self.autoscroll_step(passed);
            self.preview.scroll.tick(passed);
            self.moving.changed.set(true);
        }
        if !self.paint() {
            // Nobody can see it, so there is no screen refresh to wait for.
            self.end_autoscroll();
            let panes = &mut self.tabs.now.panes;
            panes.iter_mut().for_each(|p| p.view.finish());
            self.preview.scroll.finish();
            self.moves_end();
            if let Some(r) = &mut self.renderer {
                r.fades_end();
            }
        } else {
            if let Some(r) = self.renderer.as_ref().filter(|_| gliding) {
                let now = system::ticks().0 as f64 / rate;
                self.pace.frame(now, r.shown(), rate, self.period);
            }
            if moving {
                self.moves_shown();
            }
        }
        self.gliding() || self.moving() || self.fading() || !self.arriving.is_empty()
    }

    /// Draws the window. Returns false if it could not be shown.
    fn paint(&mut self) -> bool {
        // Whatever is worth remembering also changes the picture.
        self.save_soon();
        self.settings_changed();
        let narrow = self.frame().sidebar().w == 0.0;
        if self.narrow != narrow {
            self.narrow = narrow;
            self.sidebar_changed();
        }
        self.fit();
        self.sync_preview();
        self.sync_weights();
        self.arrange_form();
        self.arrange_busy();
        // The page may have moved, or the items on it, while the mouse stayed.
        if self.grab.is_none()
            && self.drag.is_none()
            && self.tab_drag.is_none()
            && self.divider_drag.is_none()
            && self.controls.sliding.is_none()
            && self.framing.is_none()
            && !self.preview.dragging()
            && !self.side_dragging()
        {
            self.rehover();
        }
        let (size, dpi) = (self.client_size(), self.dpi());
        if self.renderer.is_none() {
            self.renderer = Renderer::new(self.hwnd, size, dpi, self.theme()).ok();
            self.light_up();
            self.preview_pictures_lost();
        }
        self.new_drawings();
        let result = self.draw_what(Some((size, dpi)), None);
        self.preview_drawn();
        self.tell_menu();
        if self.stats.startup.is_none() && !self.tabs.now.loading() {
            self.stats.startup = Some(system::since_launch());
        }
        result.unwrap_or_else(|_| {
            // The graphics driver restarted or changed: start over shortly.
            self.renderer = None;
            unsafe { SetTimer(Some(self.hwnd), TIMER_RETRY, 250, None) };
            false
        })
    }

    /// Draws the window when it has this size and scaling, or keeps a picture of a part of it.
    fn draw_what(
        &mut self,
        to: Option<((u32, u32), f32)>,
        take: Option<render::Taken>,
    ) -> Result<bool> {
        let started = Instant::now();
        self.follow_movement();
        self.fit_path();
        let side = self.side_moves();
        let mut counts: Vec<Vec<String>> = Vec::new();
        for p in 0..self.tabs.now.panes.len() {
            counts.push(self.home_counts(p));
        }
        let active = self.tabs.now.pane();
        let here = active.here();
        let bar = match &self.edit {
            None => PathBar::Parts {
                parts: &self.parts,
                places: &self.part_places,
            },
            Some(e) => PathBar::Edit {
                field: &e.field,
                caret: e.caret,
                problem: e.problem.as_deref(),
                suggested: self.suggestions().map(|list| (&e.suggested, list)),
            },
        };
        let graphics = self.renderer.as_ref().filter(|_| self.stats.shown);
        let graphics = graphics.map_or(Default::default(), |r| {
            let bytes = r.graphics_memory() + self.preview.graphics_memory();
            (bytes as f64 / 1_048_576.0, r.thumbs_kept())
        });
        let stats = self.stats.shown.then(|| {
            let scroll = match self.wheel_step {
                None => "none yet".into(),
                Some(s) => {
                    let device = if s.touchpad { "touchpad" } else { "mouse wheel" };
                    format!("{device}, step {}", s.delta)
                }
            };
            let glides = self.pace_text();
            format!(
                "Version {}\nStart to first picture: {:.0} ms\nReading this folder: {:.1} ms\nDrawing a frame: {:.2} ms\nMemory: {:.1} MB\nMemory of the helper for previews: {:.1} MB\nMemory for graphics: {:.1} MB\nThumbnails kept: {} ({:.1} MB)\n{}\n{}\n{}\nLast scroll: {scroll}\nScreen: {:.1} refreshes a second\n{glides}\n{}\n{}",
                env!("CARGO_PKG_VERSION"),
                self.stats.startup.unwrap_or(0.0),
                active.took,
                self.stats.frame,
                system::memory() as f64 / 1_048_576.0,
                (self.preview.memory() + self.gatherer.memory()) as f64 / 1_048_576.0,
                graphics.0,
                graphics.1.0,
                graphics.1.1 as f64 / 1_048_576.0,
                self.filling_text(),
                self.learned_text(),
                thumbs::failures(),
                1.0 / self.pace.period(self.period),
                self.moving_text(),
                self.gather_text(),
            )
        });
        let frame = self.frame();
        let (renaming, cut) = (self.renaming.as_ref(), self.cut.as_ref());
        let panes = self.tabs.now.panes.iter().enumerate();
        let going = &self.moving.moves;
        let new_places = |p| {
            let flies =
                going.flies().is_some() && going.files() == Some(moves::Files::Same { pane: p });
            going.previews().is_some() || going.folds() == Some(p) || flies
        };
        let places = &self.moving.places;
        let panes = panes.map(|(p, pane)| PaneScene {
            n: p,
            was: places.get(p).filter(|_| new_places(p)),
            title: pane.label(),
            icon: self.tab_icon(pane),
            active: p == self.tabs.now.active,
            area: self.area(p),
            view: &pane.view,
            shown: &pane.shown,
            order: pane.visible_order(),
            hover: match self.hover {
                Some(Hit::Pane(q, on)) if p == q => Some(on),
                _ => None,
            },
            state: pane.state(),
            keys: self.controls.keys && self.controls.focus.is_none(),
            note: pane.note(),
            thumb: pane.thumb(&self.area(p)),
            frame: self.frame_place(p),
            rename: renaming.and_then(|r| r.scene(pane)),
            cut,
            chosen: &pane.chosen,
            details: gathering::now(&pane.details),
            star: self.star_of(p),
            counts: std::mem::take(&mut counts[p]),
            dragged: self.drag.as_ref().filter(|d| d.pane == p).map(|d| d.column),
        });
        let scene = Scene {
            frame,
            strip: self.strip(),
            tabs: self.tabs.iter().map(|t| self.tab_scene(t)).collect(),
            tab: self.tabs.at(),
            tab_left: self.tab_drag.as_ref().and_then(|d| d.left),
            maximized: self.maximized(),
            focused: self.focused,
            panes: panes.collect(),
            preview: self.preview.scene(&frame, self.hover),
            preview_open: self.preview.open,
            here,
            sidebar: &self.sidebar,
            side,
            hover: self.hover,
            // While anything moves, light that comes and goes would make it miss refreshes.
            glows: self.may_move() && !self.scrolling && !self.gliding() && !self.moving(),
            pressed: self.pressed.is_some() && self.pressed == self.hover,
            ring: self.ring(),
            path: self.path_box,
            bar,
            search: SearchScene {
                field: active.search.as_ref().map(|s| &s.field),
                typing: self.typing.is_some(),
                caret: self.typing.as_ref().is_some_and(|t| t.caret),
                hint: self.search_hint(),
            },
            tools: &self.controls.bar,
            usable: self.usable(),
            sort_word: self.sort_word(),
            group_word: self.controls.words.as_ref().map_or("", |w| &w.1),
            menu: self.controls.menu.as_ref(),
            status: self.status_scene(),
            stats: stats.as_deref(),
            can_back: active.history.can_back(),
            can_forward: active.history.can_forward(),
            can_up: here.parent().is_some(),
            tip: self.controls.tip_scene(),
            card: self.controls.card_scene(),
            appeared: self.controls.appeared(self.moving.moves.tempo()),
            notice: App::told(&self.works, &self.archives).map(|n| (n, self.notice_button())),
            held: self.dragging.scene(),
            began: self.autoscroll.filter(|a| a.shows()).map(|a| a.from),
            question: self.asking.scene(),
            busy: self.busy.open.as_ref().map(|open| render::BusyScene {
                list: &open.list,
                icons: self.busy_icons(),
                keys: self.controls.keys,
            }),
            form: self.form.as_ref().map(|open| render::FormScene {
                form: &open.form,
                keys: self.controls.keys,
                pressed: self.pressed.is_some(),
            }),
            moves: &self.moving.moves,
            closed: self.moving.closed.as_ref(),
            measures: &self.measures,
        };
        let gliding = self.gliding() || self.bench_scrolls();
        let resizing = self.resizing();
        let Some(renderer) = &mut self.renderer else {
            return Ok(false);
        };
        let Some((size, dpi)) = to else {
            return match take {
                Some(what) => renderer.take(&scene, what).map(|_| true),
                None => Ok(false),
            };
        };
        renderer.resize(size, dpi)?;
        renderer.resizing = resizing;
        let changed = self.moving.changed.replace(false);
        if changed || !self.moving.moves.going() {
            self.moving.came.set(false);
            self.moving.steps.set(0);
        }
        if !renderer.draw(&scene, changed)? {
            // Only something moved, and what the files need is known from the time before.
            self.stats.frame = started.elapsed().as_secs_f64() * 1000.0;
            let shown = renderer.present();
            self.opened_shown();
            return shown;
        }
        // Also what the preview asked for while its lines were laid out, before the drawing began.
        let mut wants = std::mem::take(&mut renderer.wants);
        let unmeasured = std::mem::take(&mut renderer.unmeasured);
        let covers = std::mem::take(&mut renderer.covers);
        self.arriving.without_waiting(&mut wants);
        if let Some(loader) = &mut self.loader {
            let at: Vec<_> = self.tabs.now.panes.iter().map(|p| p.view.scroll).collect();
            // Opening a folder or going to its end is no movement.
            let moving = gliding || self.scrolling && at != self.scrolled;
            self.scrolled = at;
            // What is in the folders on screen comes after everything that is in the open one itself, and never while
            // something moves.
            let looks = std::mem::take(&mut renderer.art.looks);
            let first = renderer.missing.0 > 0 && self.picture_came.elapsed() < PICTURES_FIRST;
            if !looks.is_empty() && (moving || first) {
                unsafe { SetTimer(Some(self.hwnd), TIMER_INSIDES, INSIDES_LATER, None) };
            } else {
                wants.extend(looks.into_iter().map(Want::Inside));
            }
            loader.want(wants, renderer.near());
        }
        self.stats.frame = started.elapsed().as_secs_f64() * 1000.0;
        let shown = renderer.present();
        self.opened_shown();
        self.pictures_drawn();
        self.measure(unmeasured, covers);
        self.gather();
        shown
    }

    /// What the places on Home tell about themselves.
    fn home_counts(&mut self, p: usize) -> Vec<String> {
        let pane = &self.tabs.now.panes[p];
        if *pane.here() != Location::Home || pane.loading {
            return Vec::new();
        }
        let places = 0..pane.view.grid.groups[0].min(pane.view.items.len());
        let paths: Vec<_> = places.map(|i| pane.item(i).map(|item| item.1)).collect();
        let count = |path: Option<PathBuf>| path.and_then(|path| self.count(&path));
        paths
            .into_iter()
            .map(count)
            .map(Option::unwrap_or_default)
            .collect()
    }

    /// How evenly the page moved the last times, not counting the touchpad, whose own pauses
    /// cannot be told from missed refreshes.
    fn pace_text(&self) -> String {
        let s = self.pace.summary();
        if s.refreshes == 0 {
            return "Gliding: none yet".into();
        }
        format!(
            "Gliding: {} of {} missed, longest {:.0} ms{}",
            s.missed,
            s.refreshes,
            s.longest * 1000.0,
            if self.pace.real { "" } else { " (a guess)" }
        )
    }

    // Measuring -------------------------------------------------------------

    /// Returns whether there is more to do.
    fn bench_photos(&mut self) -> bool {
        const SCREENS: usize = 6;
        const SLOW: usize = 400;
        let Some(mut photos) = self.bench.as_mut().and_then(|b| b.photos.take()) else {
            return false;
        };
        let leaving = photos.left.is_some();
        if photos.memory.0 == 0 {
            photos.memory.0 = system::memory();
        }
        let filling = photos.screens.len() < SCREENS;
        if !leaving {
            let n = photos.screens.len();
            for pane in &mut self.tabs.now.panes {
                let view = &mut pane.view;
                if filling && photos.since.is_none() {
                    // Not where the earlier scrolling went.
                    view.jump(view.grid.max_scroll() * (n as f64 + 0.4) / SCREENS as f64);
                } else if !filling {
                    view.jump_by(6.0);
                }
            }
        }
        if filling && photos.since.is_none() {
            photos.since = Some(Instant::now());
        }
        self.paint();
        let missing = self.renderer.as_ref().map_or((0, 0), |r| r.missing);
        let graphics = self.renderer.as_ref().map_or(0, |r| r.graphics_memory());
        photos.memory.1 = photos.memory.1.max(system::memory());
        photos.graphics.1 = photos.graphics.1.max(graphics);
        photos.helper = photos.helper.max(photos::memory());
        if let Some(left) = photos.left {
            // Windows holds on to the memory for 3 to 4 seconds.
            if left.elapsed() < Duration::from_secs(6) {
                self.bench.as_mut().unwrap().photos = Some(photos);
                return true;
            }
            // First with the thumbnails that stay for a while, and then without them.
            if photos.kept.is_none() {
                photos.kept = Some(system::memory());
                if let Some(r) = &mut self.renderer {
                    let forgotten = r.forget_old(true);
                    self.forgotten(forgotten);
                }
                photos.left = Some(Instant::now());
                self.bench.as_mut().unwrap().photos = Some(photos);
                return true;
            }
            let before = photos.memory.0;
            photos.memory.0 = system::memory();
            photos.graphics.0 = graphics;
            let mb = |bytes: f64| bytes / 1_048_576.0;
            photos.screens.sort_by(f64::total_cmp);
            photos.frames.sort_by(f64::total_cmp);
            let report = format!(
                "photos: a new screen filled in {:.0} ms typical, {:.0} ms worst\n\
                 photos: scrolling slowly, {} of {} frames lacked a thumbnail on screen\n\
                 photos: drawing a frame then: {:.2} ms typical, {:.2} ms worst\n\
                 photos: {}\n\
                 photos: memory: {:.1} MB before, {:.1} MB at most, {:.1} MB after leaving\n\
                 photos: memory while they are kept after leaving: {:.1} MB\n\
                 photos: memory of the process that makes new ones: {:.1} MB at most\n\
                 photos: giving memory back took {:.1} ms\n\
                 photos: memory for graphics: {:.1} MB at most, {:.1} MB after leaving\n\
                 photos: old graphics objects: {}\nphotos: types: {}\n",
                photos.screens[SCREENS / 2],
                photos.screens[SCREENS - 1],
                photos.slow.1,
                photos.slow.0,
                photos.frames[SLOW / 2],
                photos.frames[SLOW - 1],
                self.arriving.text(),
                mb(before as f64),
                mb(photos.memory.1 as f64),
                mb(photos.memory.0 as f64),
                mb(photos.kept.unwrap_or(0) as f64),
                mb(photos.helper as f64),
                self.stats.tidy,
                mb(photos.graphics.1 as f64),
                mb(photos.graphics.0 as f64),
                system::graphics_objects(),
                thumbs::types_with_thumbnails(),
            );
            self.bench.as_mut().unwrap().report += &report;
            return false;
        }
        if let (true, Some(since)) = (filling, photos.since) {
            let waited = since.elapsed();
            // The first frame does not know yet which types have thumbnails.
            let known = photos.screens.len() > 1 || waited > Duration::from_millis(100);
            if (missing.0 == 0 && known) || waited > Duration::from_secs(20) {
                photos.screens.push(waited.as_secs_f64() * 1000.0);
                photos.since = None;
            }
        } else {
            photos.slow.0 += 1;
            photos.slow.1 += (missing.0 > 0) as usize;
            photos.frames.push(self.stats.frame);
            if photos.slow.0 == SLOW {
                photos.left = Some(Instant::now());
                for p in 0..self.tabs.now.panes.len() {
                    self.go_in(p, Visit::new(Location::Home));
                }
            }
        }
        self.bench.as_mut().unwrap().photos = Some(photos);
        true
    }

    /// Turns the mouse wheel, sometimes fast and sometimes slowly, and says how evenly it looked.
    fn bench_glides(&mut self) -> bool {
        let Some((left, next)) = self.bench.as_ref().and_then(|b| b.clicks) else {
            return false;
        };
        if left == 0 && !self.gliding() {
            let text = self.pace_text();
            let hertz = 1.0 / self.pace.period(self.period);
            let b = self.bench.as_mut().unwrap();
            b.report += &format!("glide: {hertz:.1} refreshes a second\nglide: {text}\n");
            b.clicks = None;
            return false;
        }
        if left > 0 && Instant::now() >= next {
            let down = left % 20 >= 5;
            self.glide(0, 3.0 * if down { wheel::LINE } else { -wheel::LINE });
            let pause = if left % 10 == 0 { 300 } else { 60 };
            let next = Instant::now() + Duration::from_millis(pause);
            self.bench.as_mut().unwrap().clicks = Some((left - 1, next));
            // As for a real click, so that the usual loop decides what is drawn next.
            self.redraw();
            return true;
        }
        if !self.glide_step() {
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }

    fn bench_find(&mut self, mut f: Find) -> bool {
        // Long enough for Windows to take back the memory of what was dropped.
        const AFTER: Duration = Duration::from_secs(6);
        let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;
        let pane = &self.tabs.now.panes[0];
        let done = !pane.loading && !pane.filtering();
        let letters = f.words.len();
        f.most = f.most.max(system::memory());
        match f.step {
            FindStep::Start if done => {
                self.paint();
                let report = format!(
                    "find: items: {}\nfind: memory before: {:.1} MB\n",
                    self.tabs.now.panes[0].view.items.len(),
                    mb(system::memory())
                );
                f.report += &report;
                self.stats.news = 0.0;
                self.open_search();
                (f.step, f.since) = (FindStep::Letter(1), Instant::now());
                self.type_char(f.words[0]);
            }
            FindStep::Letter(n) if done => {
                self.paint();
                f.letters.push(ms(f.since));
                f.since = Instant::now();
                f.step = FindStep::Letter(n + 1);
                if n < letters {
                    self.type_char(f.words[n]);
                } else if n < 2 * letters {
                    self.key(VK_BACK);
                } else {
                    f.step = FindStep::AllAtOnce;
                    for &c in &f.words {
                        self.type_char(c);
                    }
                }
            }
            FindStep::AllAtOnce if done => {
                self.paint();
                let all = ms(f.since);
                f.letters.sort_by(f64::total_cmp);
                let filters = std::mem::take(&mut self.stats.filters);
                f.report += &format!(
                    "find: picking the items on the worker: {:.1} ms at most\n",
                    filters.iter().fold(0.0, |a: f64, b| a.max(*b)),
                );
                f.report += &format!(
                    "find: a letter: {:.1} ms typical, {:.1} ms worst, until it is drawn\n\
                     find: {letters} letters at once: {all:.1} ms\n\
                     find: {} items match here\n",
                    f.letters[letters],
                    f.letters[2 * letters - 1],
                    self.tabs.now.panes[0].view.items.len(),
                );
                (f.step, f.since) = (FindStep::Below, Instant::now());
                f.most = 0;
                self.start_search(0);
            }
            FindStep::Below => {
                let any = done && !pane.view.items.is_empty();
                if any && f.first.is_none() {
                    self.paint();
                    f.first = Some(ms(f.since));
                } else if !self.searching(0) && done {
                    let pane = &self.tabs.now.panes[0];
                    f.report += &format!(
                        "find: subfolders: first results after {:.0} ms, all {} after {:.0} ms\n\
                         find: {}\n",
                        f.first.unwrap_or(0.0),
                        pane.view.items.len(),
                        ms(f.since),
                        pane.status(),
                    );
                    for (after, count) in std::mem::take(&mut self.stats.parts) {
                        f.report += &format!("find: {count} results ready after {after:.0} ms\n");
                    }
                    (f.step, f.since) = (FindStep::Stop, Instant::now());
                    self.start_search(0);
                } else {
                    self.redraw();
                }
            }
            FindStep::Stop if f.since.elapsed() > Duration::from_millis(30) => {
                let running = self.searching(0);
                let since = Instant::now();
                let folder = self.tabs.now.panes[0].folder.take();
                let ended = folder.is_some_and(|f| f.ends_within(Duration::from_secs(10)));
                f.report += &format!(
                    "find: stopping {}: {:.1} ms{}\n",
                    if running { "halfway" } else { "(it was done)" },
                    ms(since),
                    if ended { "" } else { ", and it did not end" },
                );
                self.stop_search(0);
                self.go_in(0, Visit::new(Location::Home));
                self.go_in(0, Visit::new(Location::Drives));
                (f.step, f.since) = (FindStep::Left, Instant::now());
            }
            FindStep::Left if f.since.elapsed() > AFTER => {
                f.report += &format!(
                    "find: memory: {:.1} MB at most, {:.1} MB after leaving\n\
                     find: the window was busy with results for {:.1} ms at most\n",
                    mb(f.most),
                    mb(system::memory()),
                    self.stats.news,
                );
                self.bench.as_mut().unwrap().report = f.report;
                return self.bench_end();
            }
            // Until something arrives. Just sleeping would take a whole refresh of the screen.
            _ => unsafe {
                MsgWaitForMultipleObjectsEx(None, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            },
        }
        self.bench.as_mut().unwrap().find = Some(f);
        true
    }

    /// While the measurement scrolls, it draws every step itself, as gliding does.
    fn bench_scrolls(&self) -> bool {
        let scrolls =
            |b: &Bench| b.frames.len() < BENCH_FRAMES && b.find.is_none() && b.preview.is_none();
        self.bench.as_ref().is_some_and(scrolls)
    }

    fn bench_step(&mut self) -> bool {
        if let Some(find) = self.bench.as_mut().and_then(|b| b.find.take()) {
            return self.bench_find(find);
        }
        if let Some(mut preview) = self.bench.as_mut().and_then(|b| b.preview.take()) {
            let more = self.bench_preview(&mut preview);
            if !more {
                self.bench.as_mut().unwrap().report = preview.report;
                return self.bench_end();
            }
            self.bench.as_mut().unwrap().preview = Some(preview);
            return true;
        }
        let started = Instant::now();
        if let Some(b) = &self.bench
            && b.frames.len() == BENCH_FRAMES
        {
            self.take_over();
            // All files are being read for the order.
            if self.tabs.now.pane().progress().is_some() {
                self.paint();
                std::thread::sleep(Duration::from_millis(1));
                return true;
            }
            if self.bench_rolls()
                || self.bench_pulls()
                || self.bench_photos()
                || self.bench_glides()
                || self.bench_moves()
            {
                return true;
            }
            return self.bench_end();
        }
        // First every tab once, until the first one is shown again.
        if self.tabs.len() > 1
            && let Some(mut b) = self.bench.take()
        {
            if let Some(asked) = b.asked.take() {
                self.paint();
                b.tabs.push(asked.elapsed().as_secs_f64() * 1000.0);
            }
            let more = b.tabs.len() < self.tabs.len();
            if more {
                b.asked = Some(Instant::now());
            }
            self.bench = Some(b);
            if more {
                self.next_tab(false);
                return true;
            }
        }
        let n = self.bench.as_ref().map_or(0, |b| b.frames.len());
        let selected = n == 0 && self.bench.as_ref().is_some_and(|b| b.selected);
        // Mostly steady scrolling, with a jump to somewhere new now and then.
        for pane in &mut self.tabs.now.panes {
            let view = &mut pane.view;
            if selected {
                view.select_all();
            }
            if n % 40 == 39 {
                view.jump(view.grid.max_scroll() * (n as f64 / BENCH_FRAMES as f64));
            } else {
                view.jump_by(view.grid.row_height() as f64 / 4.0);
            }
        }
        self.take_over();
        self.paint();
        let frame = self.stats.frame;
        let Some(b) = &mut self.bench else {
            return false;
        };
        if frame > b.slowest.0 {
            let took = self.renderer.as_ref().map_or([0.0; 3], |r| r.took);
            b.slowest = (frame, took);
        }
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
        let slowest = std::mem::take(&mut b.slowest).1;
        // Waiting for the screen earlier than usual is no harm, as long as no refresh is missed.
        let late = |v: &[f64]| v.iter().filter(|&x| *x > v[v.len() / 2] + 8.0).count();
        let late = (late(&b.frames), late(&b.intervals));
        // Home has only its cards, which are measured twice, so that it can be compared with older versions.
        let list = self.tabs.now.pane().view.grid.list || !b.report.is_empty();
        let view = if list { "list" } else { "grid" };
        let before = std::mem::take(&mut b.report);
        let before = if before.is_empty() {
            let panes = self.tabs.now.panes.iter();
            let items: Vec<_> = panes.map(|p| p.view.items.len().to_string()).collect();
            let mut out = format!(
                "items: {}\nstart to first picture: {:.0} ms\nreading the folder: {:.1} ms\n",
                items.join(" and "),
                self.stats.startup.unwrap_or(0.0),
                self.tabs.now.pane().took,
            );
            if let Some((n, t)) = self.renderer.as_ref().map(|r| r.art.work()) {
                out += &format!(
                    "own drawings: {n} in {:.2} ms, of these {:.2} ms for the first, and {:.2} ms to get ready\n",
                    t[2], t[1], t[0]
                );
            }
            if !b.tabs.is_empty() {
                let t = summary(&mut b.tabs);
                out += &format!(
                    "{} tabs: showing another one: {:.1} ms typical, {:.1} ms worst\n",
                    self.tabs.len(),
                    t.0,
                    t.2
                );
            }
            out
        } else {
            before
        };
        let report = format!(
            "{before}{view}: drawing a frame: {:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst\n\
             {view}: time between frames: {:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst\n\
             {view}: the slowest: {:.2} ms for the files, {:.2} ms for the bars, {:.2} ms to send\n\
             {view}: late: {} frames were slow to draw, {} refreshes were missed\n\
             {view}: memory: {:.1} MB\n",
            f.0,
            f.1,
            f.2,
            i.0,
            i.1,
            i.2,
            slowest[0],
            slowest[1],
            slowest[2],
            late.0,
            late.1,
            system::memory() as f64 / 1_048_576.0
        );
        if !list {
            // The same again in the list.
            b.report = report;
            b.frames.clear();
            b.intervals.clear();
            for p in 0..self.tabs.now.panes.len() {
                self.activate(p);
                self.switch_view();
            }
            return true;
        }
        b.report = report;
        if b.photos.is_some() || b.clicks.is_some() || b.moves.is_some() || b.pulling.is_some() {
            for p in 0..self.tabs.now.panes.len() {
                self.activate(p);
                self.switch_view();
            }
            return true;
        }
        self.bench_select();
        self.tabs.now.pane().progress().is_some() || self.bench_end()
    }

    /// Selecting all items, and what finding out their paths takes, as every command on them does.
    fn bench_select(&mut self) {
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        self.select_all();
        let selected = ms(started);
        self.paint();
        let drawn = ms(started);
        let started = Instant::now();
        let count = self.chosen().len();
        let text = format!(
            "all {count} items: selected in {selected:.2} ms, and drawn after {drawn:.2} ms\n\
             all {count} items: gathering their paths: {:.1} ms\n\
             all {count} items: memory: {:.1} MB\n",
            ms(started),
            system::memory() as f64 / 1_048_576.0
        );
        if let Some(b) = &mut self.bench {
            b.report += &text;
        }
    }

    fn bench_end(&mut self) -> bool {
        let read = self.gather_text();
        if let Some(mut b) = self.bench.take() {
            if !gathering::now(&self.tabs.now.pane().details).is_empty() {
                b.report += &format!("{read}\n");
            }
            store::report(&b.output, &b.report);
        }
        let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        false
    }
}

/// A key that moves in a text being edited or changes it. Those for the clipboard are in
/// `copying.rs`. Returns false for all others.
fn field_key(field: &mut Field, key: VIRTUAL_KEY, ctrl: bool) -> bool {
    let shift = held(VK_SHIFT);
    let (left, right) = if ctrl {
        (Go::WordLeft, Go::WordRight)
    } else {
        (Go::Left, Go::Right)
    };
    match key {
        VK_LEFT => field.go(left, shift),
        VK_RIGHT => field.go(right, shift),
        VK_HOME => field.go(Go::Start, shift),
        VK_END => field.go(Go::End, shift),
        VK_BACK => field.delete(left),
        VK_DELETE => field.delete(right),
        VK_A if ctrl => field.select_all(),
        _ => return false,
    }
    true
}

/// How many items are selected and how large the files among them are.
fn restore(session: &Session, asked: Option<Location>) -> Tabs<Tab> {
    let (tabs, shown) = session.first_tabs(asked);
    let mut tabs = tabs.iter().map(|t| Tab {
        panes: t.panes.iter().map(Pane::restore).collect(),
        active: t.active,
        split: t.split,
        spare: None,
    });
    let first = tabs.next().expect("there is always a first tab");
    let mut out = Tabs::new(first);
    for tab in tabs {
        out.insert(out.len(), tab);
    }
    out.show(shown);
    out
}

/// The button of the title bar that Windows says the mouse is on.
fn button(place: WPARAM) -> Option<Part> {
    match place.0 as u32 {
        HTMINBUTTON => Some(Part::Minimize),
        HTMAXBUTTON => Some(Part::Maximize),
        HTCLOSE => Some(Part::Close),
        _ => None,
    }
}

/// Whether the mouse message being handled was made from a touch.
fn touched() -> bool {
    let mut source = INPUT_MESSAGE_SOURCE::default();
    let known = unsafe { GetCurrentInputMessageSource(&mut source) }.is_ok();
    known && source.deviceType == IMDT_TOUCH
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
        std::io::ErrorKind::PermissionDenied => words::pane::TIP_DENIED.now().into(),
        std::io::ErrorKind::NotFound => words::pane::TIP_GONE.now().into(),
        _ if e.raw_os_error() == Some(NOT_READY) => words::pane::TIP_NOT_READY.now().into(),
        _ => words::pane::TIP_FAILED.with(e),
    }
}
