//! The process that makes and shows the right-click menu. Entries of other programs run in it, so whatever they do
//! wrong does not touch the window. It has the rights of the person, since that is what the entries need.
//!
//! What Windows calls delete, rename, cut, copy, paste and new folder is never run here: the window hears of it and does
//! it itself. This process ends when it has not been needed for a while, but never while something still goes on in it.
//!
//! Adapted from Glint (`shell/context_menu.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
//! `licences/glint.txt`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{BufReader, Stdout};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IDataObject};
use windows::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODA_DRAWENTIRE, ODT_MENU};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{
    BOOL, HSTRING, IUnknown, Interface, PCSTR, PCWSTR, PSTR, PWSTR, Result, implement, s, w,
};

use super::super::dropping::{ids_of, ids_of_example, items_of};
use super::super::icons::Picture;
use super::super::system::terminated;
use super::super::{helper, icons, store};
use super::store_apps::{self, Added, Reading};
use file_explorer::in_place;
use file_explorer::listing::os_string;
use file_explorer::menu::Own;
use file_explorer::messages::{MenuAsk, MenuTell, Message, Pick, Pixels};
use file_explorer::programs::{self, Known, LARGEST, NEW, OPEN_WITH, Offer, plain};

/// The first word on the command line of this process.
pub const MAKER: &str = "--menu-helper";

/// The numbers that Windows may give its entries, and the first of those that are added.
const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;
const ADDED: u32 = LAST + 1;
/// Our own entry, which Windows leaves out of the menu for an empty place: there its window adds it.
const PASTE: u32 = 0xF000;
/// The numbers of its menus.
const MENUS: u32 = 0x2_0000;
/// No menu is that long.
const MOST: i32 = 200;

/// The window has asked for something.
const ASKED: u32 = WM_APP + 1;
/// It ends when it was not needed for so long.
const KEPT: Duration = Duration::from_secs(60);
/// An entry may still do something of which nothing is to be seen here.
const SETTLES: Duration = Duration::from_secs(10);
const LOOKS: u32 = 1000;
/// How often it is looked whether an app has answered that did not in time, and for how long.
const LATE: u32 = 60;
/// How long apps get once Windows has made its own menu, when somebody waits for it and when nobody does.
const PATIENCE: Duration = Duration::from_secs(1);
const LEARNS: Duration = Duration::from_secs(4);
const LATEST: Duration = Duration::from_secs(20);

static WAITING: Mutex<VecDeque<MenuAsk>> = Mutex::new(VecDeque::new());
/// The window of the explorer is gone, or wants no more.
static ALONE: AtomicBool = AtomicBool::new(false);
/// How many entries are running.
static BUSY: AtomicU32 = AtomicU32::new(0);
/// Counts the threads of Windows that must not be cut off. One is always there.
static THREADS: AtomicI32 = AtomicI32::new(0);

thread_local! {
    static UP: Cell<bool> = const { Cell::new(false) };
    /// Gets the messages for the menus of other programs while they are shown.
    static FILLER: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
    /// These are not from Windows, so it must not hear of them.
    static OTHERS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
struct Out(Arc<Mutex<Stdout>>);

impl Out {
    fn tell(&self, tell: MenuTell) {
        // If nobody listens, what goes on here still has to be finished.
        let _ = tell.send(&mut *self.0.lock().unwrap());
    }
}

struct Menu {
    ticket: u64,
    from: IContextMenu,
    popup: HMENU,
    added: Added,
    /// Apps that have not answered yet, and since when.
    late: Option<(Reading, Instant)>,
    /// It is about one folder.
    folder: bool,
    /// Where what an entry starts begins.
    place: Vec<u16>,
    /// How the shell calls the items.
    ids: Vec<Vec<u8>>,
    /// The extension of the only file, with its dot.
    end: Option<Vec<u16>>,
    size: u32,
    /// The menus in it that were told of. Their places here are part of their numbers.
    menus: Vec<HMENU>,
    /// Those that have been asked to fill themselves.
    filled: Vec<isize>,
    /// The one for new files.
    new: Option<HMENU>,
    /// The programs for the file.
    with: Vec<IAssocHandler>,
}

impl Drop for Menu {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.popup) };
    }
}

/// Tells a menu which window it is in. Without that, Microsoft Defender leaves its entry out.
#[implement(IOleWindow)]
struct Site(isize);

impl IOleWindow_Impl for Site_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(HWND(self.0 as *mut _))
    }

    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

pub fn run() {
    super::super::follow_scaling();
    let out = Out(Arc::new(Mutex::new(std::io::stdout())));
    note_crashes(&out);
    if std::env::var_os("FILE_EXPLORER_TEST_CRASH").is_some_and(|p| p == "menu") {
        std::process::exit(1);
    }
    unsafe {
        // What an entry starts must not keep the line to the window open.
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE] {
            if let Ok(handle) = GetStdHandle(which) {
                let _ = SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
        }
        follow_dark();
        let _ = OleInitialize(None);
        let mut threads: Option<IUnknown> = None;
        if SHCreateThreadRef(THREADS.as_ptr(), &mut threads).is_ok() {
            SHSetInstanceExplorer(threads.as_ref());
        }
        let Some(owner) = window() else { return };
        let to = owner.0 as usize;
        std::thread::spawn(move || {
            let wake = || PostMessageW(Some(HWND(to as *mut _)), ASKED, WPARAM(0), LPARAM(0));
            let mut from = BufReader::new(std::io::stdin());
            while let Ok(ask) = MenuAsk::receive(&mut from) {
                WAITING.lock().unwrap().push_back(ask);
                let _ = wake();
            }
            ALONE.store(true, Ordering::Relaxed);
            let _ = wake();
        });
        SetTimer(Some(owner), 1, LOOKS, None);
        let mut menu = None;
        let mut used = Instant::now();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            loop {
                let Some(ask) = WAITING.lock().unwrap().pop_front() else {
                    break;
                };
                answer(owner, ask, &mut menu, &out);
                used = Instant::now();
            }
            answer_late(owner, &mut menu, &out);
            if goes_on(owner) {
                used = Instant::now();
            }
            let wait = if ALONE.load(Ordering::Relaxed) {
                SETTLES
            } else {
                KEPT
            };
            if used.elapsed() > wait {
                break;
            }
        }
    }
    // Other programs' entries may have left something that would hang now.
    std::process::exit(0);
}

fn note_crashes(out: &Out) {
    let out = out.clone();
    std::panic::set_hook(Box::new(move |info| {
        let (place, message) = store::about(info);
        let units = |text: &str| text.encode_utf16().take(2000).collect();
        if let Ok(mut out) = out.0.try_lock() {
            let _ = MenuTell::Crashed(units(&place), units(&message)).send(&mut *out);
        }
    }));
}

/// Makes menus dark when Windows is, as File Explorer's are. There is no official way, so this asks for what it needs
/// by its number, and leaves the menus light if that is missing.
fn follow_dark() {
    const ALLOW: i32 = 1;
    unsafe {
        let library = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32);
        let Ok(library) = library else { return };
        let numbered = |n: usize| GetProcAddress(library, PCSTR(n as *const u8));
        if let (Some(prefer), Some(renew)) = (numbered(135), numbered(136)) {
            let prefer: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(prefer);
            let renew: unsafe extern "system" fn() = std::mem::transmute(renew);
            prefer(ALLOW);
            renew();
        }
    }
}

/// The window that menus belong to. It is never seen.
fn window() -> Option<HWND> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: w!("file-explorer-menu"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let (name, title) = (class.lpszClassName, w!(""));
        let instance = Some(module.into());
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name,
            title,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Something newer is wanted than the menu that is shown, or its window is gone.
        ASKED
            if UP.get()
                && (ALONE.load(Ordering::Relaxed) || !WAITING.lock().unwrap().is_empty()) =>
        {
            let _ = unsafe { EndMenu() };
        }
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            let of = match msg {
                WM_INITMENUPOPUP => wp.0 as isize,
                WM_MENUCHAR => lp.0,
                _ => 0,
            };
            let ours = OTHERS.with_borrow(|o| o.contains(&of));
            let filler = FILLER.with_borrow(|f| f.clone()).filter(|_| !ours);
            if let Some(filler) = filler {
                if let Ok(third) = filler.cast::<IContextMenu3>() {
                    let mut result = LRESULT(0);
                    if unsafe { third.HandleMenuMsg2(msg, wp, lp, Some(&mut result)) }.is_ok() {
                        return result;
                    }
                } else if let Ok(second) = filler.cast::<IContextMenu2>()
                    && unsafe { second.HandleMenuMsg(msg, wp, lp) }.is_ok()
                {
                    return LRESULT(0);
                }
            }
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wp, lp) }
}

/// Whether an entry is still at work, or a window of one is open.
fn goes_on(owner: HWND) -> bool {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        unsafe {
            let found = &mut *(found.0 as *mut (HWND, bool));
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId()
                && window != found.0
                && IsWindowVisible(window).as_bool()
            {
                found.1 = true;
            }
            (!found.1).into()
        }
    }
    if BUSY.load(Ordering::Relaxed) > 0 || THREADS.load(Ordering::Relaxed) > 1 {
        return true;
    }
    let mut found = (owner, false);
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    found.1
}

fn answer(owner: HWND, ask: MenuAsk, menu: &mut Option<Menu>, out: &Out) {
    match ask {
        MenuAsk::Learn => learn(owner, out),
        MenuAsk::Make {
            ticket,
            paths,
            inside,
            more,
            x,
            y,
        } => {
            *menu = None;
            let paths: Vec<PathBuf> = paths.iter().map(|p| os_string(p).into()).collect();
            let ids = ids_of(&paths).ok();
            *menu = ids.and_then(|ids| {
                make(
                    owner,
                    ticket,
                    paths,
                    ids,
                    inside,
                    more,
                    POINT { x, y },
                    PATIENCE,
                )
            });
            out.tell(match menu {
                Some(menu) => {
                    if inside {
                        menu.find_new(owner);
                    }
                    let (known, offers) = menu.list(menu.popup);
                    MenuTell::Made(ticket, known, offers)
                }
                None => MenuTell::Failed(ticket),
            });
        }
        MenuAsk::Inner { ticket, menu: of } => {
            let menu = menu.as_mut().filter(|m| m.ticket == ticket);
            let offers = menu.map(|m| m.inner(owner, of));
            out.tell(MenuTell::Inner(ticket, of, offers.unwrap_or_default()));
        }
        MenuAsk::Run {
            ticket,
            entry,
            x,
            y,
            shift,
            control,
        } => {
            let menu = menu.take_if(|m| m.ticket == ticket);
            let number = menu.as_ref().and_then(|menu| match entry {
                Pick::Number(number) => Some(number),
                Pick::Known(known) => menu.number_of(known),
            });
            let (Some(menu), Some(number)) = (menu, number) else {
                return out.tell(MenuTell::Failed(ticket));
            };
            let at = POINT { x, y };
            let _back = in_front(owner, at);
            run_entry(owner, &menu, number, at, (shift, control), out);
        }
        MenuAsk::Show { ticket, x, y } => {
            if let Some(menu) = menu.take_if(|m| m.ticket == ticket) {
                show(owner, menu, POINT { x, y }, out);
            } else {
                out.tell(MenuTell::Closed(ticket));
            }
        }
    }
}

/// Tells what programs have in the menus for usual things. Of the files only the names are needed, so they need not be there.
fn learn(owner: HWND, out: &Out) {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let drive = std::env::var_os("SystemDrive").map(|mut d| {
        d.push("\\");
        PathBuf::from(d)
    });
    let program = std::env::current_exe().ok();
    let Some(home) = home else {
        return out.tell(MenuTell::LearnedAll);
    };
    let example = |end: &str| (home.join(format!("example.{end}")), false);
    let mut all: Vec<(PathBuf, bool)> = ["txt", "jpg", "mp4", "mp3", "zip", "pdf", "docx"]
        .map(example)
        .into();
    all.extend(program.map(|p| (p, false)));
    all.extend([(home.clone(), false), (home.clone(), true)]);
    all.extend(drive.map(|d| (d, false)));
    for (path, inside) in all {
        if ALONE.load(Ordering::Relaxed) {
            return;
        }
        let ids = match path.exists() {
            true => ids_of(std::slice::from_ref(&path)).ok(),
            false => ids_of_example(&path).map(|ids| vec![ids]),
        };
        let Some(ids) = ids else { continue };
        let name = path.file_name().unwrap_or_default().encode_wide().collect();
        let at = POINT::default();
        let menu = make(owner, 0, vec![path], ids, inside, false, at, LEARNS);
        if let Some(mut menu) = menu {
            if inside {
                menu.find_new(owner);
            }
            let mut offers = menu.list(menu.popup).1;
            // Whether there is a picture tells something, but nobody will look at it.
            for picture in offers.iter_mut().filter_map(|o| o.picture.as_mut()) {
                (picture.width, picture.height, picture.bytes) = (1, 1, vec![0; 4]);
            }
            out.tell(MenuTell::Learned(name, offers));
        }
    }
    out.tell(MenuTell::LearnedAll);
}

/// Apps may take longer to start than anybody wants to wait. Their entries come into the menu when they are there.
fn answer_late(owner: HWND, menu: &mut Option<Menu>, out: &Out) {
    let Some(menu) = menu else { return };
    // The menu of Windows must not change while it is shown.
    let Some((mut reading, since)) = menu.late.take_if(|_| !UP.get()) else {
        return;
    };
    let before = menu.inner_menus();
    if reading.add_late(menu.popup, ADDED, &mut menu.added) {
        menu.not_of_windows(&before);
        let (known, offers) = menu.list(menu.popup);
        out.tell(MenuTell::Made(menu.ticket, known, offers));
    }
    if reading.is_over() || since.elapsed() > LATEST {
        let _ = unsafe { KillTimer(Some(owner), LATE as usize) };
    } else {
        menu.late = Some((reading, since));
    }
}

/// The dots per inch of the screen with this point. The owner cannot tell: it only gets there when the menu is shown.
fn scaling(at: POINT) -> u32 {
    type Ask = unsafe extern "system" fn(HMONITOR, i32, *mut u32, *mut u32) -> i32;
    let (mut x, mut y) = (96, 96);
    // Naming it the usual way would make the window load its library too.
    if let Some(ask) = helper::function(w!("shcore.dll"), s!("GetDpiForMonitor")) {
        unsafe {
            let ask: Ask = std::mem::transmute(ask);
            ask(
                MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST),
                0,
                &mut x,
                &mut y,
            );
        }
    }
    x.max(96)
}

/// Loads every program that has entries for these items and asks it for them, which can take a second.
#[allow(clippy::too_many_arguments)]
fn make(
    owner: HWND,
    ticket: u64,
    paths: Vec<PathBuf>,
    ids: Vec<Vec<u8>>,
    inside: bool,
    more: bool,
    at: POINT,
    patience: Duration,
) -> Option<Menu> {
    let first = paths.first()?;
    let folder = !inside && paths.len() == 1 && first.is_dir();
    let place = if inside {
        Some(&**first)
    } else {
        first.parent()
    };
    let place = terminated(place.unwrap_or(first).as_os_str());
    let end = first
        .extension()
        .filter(|_| !inside && !folder && paths.len() == 1);
    let end = end.map(|end| {
        let mut dot = std::ffi::OsString::from(".");
        dot.push(end);
        terminated(&dot)
    });
    unsafe {
        let size = 16 * scaling(at) / 96;
        // Both at once, since each waits for programs to start.
        let mut reading = store_apps::read(paths, ids.clone(), inside, size);
        let from: IContextMenu = if inside {
            let ids = ids.first()?.as_ptr().cast::<ITEMIDLIST>();
            let shell: IShellFolder =
                SHBindToObject(None::<&IShellFolder>, ids, None::<&IBindCtx>).ok()?;
            shell.CreateViewObject(owner).ok()?
        } else {
            let items = items_of(&ids).ok()?;
            items
                .BindToHandler(None::<&IBindCtx>, &BHID_SFUIObject)
                .ok()?
        };
        if let Ok(menu) = from.cast::<IObjectWithSite>() {
            let site: IOleWindow = Site(owner.0 as isize).into();
            let _ = menu.SetSite(&site);
        }
        let mut menu = Menu {
            ticket,
            from,
            popup: CreatePopupMenu().ok()?,
            added: Added::default(),
            late: None,
            folder,
            place,
            ids,
            end,
            size,
            menus: Vec::new(),
            filled: Vec::new(),
            new: None,
            with: Vec::new(),
        };
        let mut how = CMF_NORMAL | CMF_CANRENAME;
        if !inside {
            how |= CMF_ITEMMENU;
        }
        if more {
            how |= CMF_EXTENDEDVERBS;
        }
        let filled = menu.from.QueryContextMenu(menu.popup, 0, FIRST, LAST, how);
        filled.ok().ok()?;
        let before = menu.inner_menus();
        OTHERS.set(Vec::new());
        reading.add_to(menu.popup, ADDED, &mut menu.added, patience);
        if !reading.is_over() {
            menu.late = Some((reading, Instant::now()));
            SetTimer(Some(owner), LATE as usize, LATE, None);
        }
        if inside && !has_paste(&menu) {
            let files = IsClipboardFormatAvailable(CF_HDROP.0.into()).is_ok();
            let how = MF_BYPOSITION | if files { MF_STRING } else { MF_GRAYED };
            let _ = InsertMenuW(
                menu.popup,
                0,
                how,
                PASTE as usize,
                &HSTRING::from(file_explorer::words::common::PASTE.now()),
            );
            let _ = InsertMenuW(menu.popup, 1, MF_BYPOSITION | MF_SEPARATOR, 0, None);
        }
        menu.not_of_windows(&before);
        Some(menu)
    }
}

/// Windows of entries open near this window, which has the size of the screen it is on, and need it in front.
fn in_front(owner: HWND, at: POINT) -> Back {
    unsafe {
        let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(owner, Some(HWND_TOP), at.x, at.y, 0, 0, how);
        let before = GetForegroundWindow();
        let _ = SetForegroundWindow(owner);
        Back { owner, before }
    }
}

fn show(owner: HWND, menu: Menu, at: POINT, out: &Out) {
    let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) < 0 };
    // Otherwise the menu gets no keys, and a click elsewhere does not close it.
    let _back = in_front(owner, at);
    let chosen = unsafe {
        forget_released_keys();
        FILLER.set(Some(menu.from.clone()));
        UP.set(true);
        let how = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu.popup, how, at.x, at.y, None, owner, None).0 as u32;
        UP.set(false);
        FILLER.set(None);
        // Without this the next menu would close at once, as Microsoft says about `TrackPopupMenu`.
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        chosen
    };
    let keys = (held(VK_SHIFT), held(VK_CONTROL));
    run_entry(owner, &menu, chosen, at, keys, out);
}

/// Does what was chosen, in the menu of Windows or in ours, or tells the window that it has to.
fn run_entry(
    owner: HWND,
    menu: &Menu,
    chosen: u32,
    at: POINT,
    (shift, control): (bool, bool),
    out: &Out,
) {
    let ticket = menu.ticket;
    let done = out.clone();
    let done = move || {
        BUSY.fetch_sub(1, Ordering::Relaxed);
        done.tell(MenuTell::Closed(ticket));
    };
    if chosen == PASTE {
        out.tell(MenuTell::Own(ticket, Own::Paste, shift));
    } else if chosen > OPEN_WITH {
        BUSY.fetch_add(1, Ordering::Relaxed);
        out.tell(MenuTell::Runs(ticket));
        // Starts the program with the file, as a double click does with the usual one.
        if let Some(with) = menu.with.get((chosen - OPEN_WITH - 1) as usize)
            && let Ok(items) = items_of(&menu.ids)
        {
            let what = unsafe { items.BindToHandler(None::<&IBindCtx>, &BHID_DataObject) };
            if let Ok(what) = what {
                let what: IDataObject = what;
                let _ = unsafe { with.Invoke(&what) };
            }
        }
        done();
    } else if chosen >= ADDED {
        BUSY.fetch_add(1, Ordering::Relaxed);
        out.tell(MenuTell::Runs(ticket));
        let again = done.clone();
        if !menu.added.run((chosen - ADDED) as usize, done) {
            again();
        }
    } else if chosen >= FIRST {
        let offset = (chosen - FIRST) as usize;
        // This decides who does it, so it comes before anything is run.
        if let Some(own) = Own::of(&verb(&menu.from, offset), menu.folder) {
            return out.tell(MenuTell::Own(ticket, own, shift));
        }
        BUSY.fetch_add(1, Ordering::Relaxed);
        out.tell(MenuTell::Runs(ticket));
        let mut mask = SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE;
        if shift {
            mask |= CMIC_MASK_SHIFT_DOWN;
        }
        if control {
            mask |= CMIC_MASK_CONTROL_DOWN;
        }
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: mask,
            hwnd: owner,
            // A small number in the place of a name.
            lpVerb: PCSTR(offset as *const u8),
            lpVerbW: PCWSTR(offset as *const u16),
            lpDirectoryW: PCWSTR(menu.place.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: at,
            ..Default::default()
        };
        // The person chose this entry, and it is none of ours.
        unsafe {
            let _ = menu.from.InvokeCommand((&raw const info).cast());
        }
        done();
    } else {
        out.tell(MenuTell::Closed(ticket));
    }
}

/// What a menu says about one of its entries.
struct Line {
    number: u32,
    inner: Option<HMENU>,
    title: String,
    picture: Option<Pixels>,
    grey: bool,
    ticked: bool,
    /// Its picture is drawn by its program, which gets this for it.
    draws: Option<usize>,
}

fn line(menu: HMENU, i: i32) -> Option<Line> {
    let mut info = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_STATE | MIIM_BITMAP | MIIM_DATA,
        ..Default::default()
    };
    let mut text = [0u16; 512];
    let length = unsafe {
        GetMenuItemInfoW(menu, i as u32, true, &mut info).ok()?;
        GetMenuStringW(menu, i as u32, Some(&mut text), MF_BYPOSITION)
    };
    let is_line = info.fType.0 & MFT_SEPARATOR.0 != 0;
    let title = String::from_utf16_lossy(&text[..length.max(0) as usize]);
    let title = if is_line {
        String::new()
    } else {
        plain(&title)
    };
    // One that is drawn by its program has no title. It is still in the menu of Windows.
    if title.is_empty() && !is_line {
        return None;
    }
    // Small numbers stand for something else than a picture, as does -1.
    let picture = info.hbmpItem;
    let real = picture.0 as isize > 16;
    let found = real.then(|| icons::pixels(picture, LARGEST as i32).ok());
    Some(Line {
        number: info.wID,
        inner: (!info.hSubMenu.is_invalid()).then_some(info.hSubMenu),
        title,
        picture: found.flatten().map(|mut p| {
            // Old programs do not say how solid their points are, and then all would be invisible.
            if p.pixels.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
                p.pixels
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .for_each(|c| c[3] = 255);
            }
            Pixels {
                width: p.width,
                height: p.height,
                bytes: p.pixels,
            }
        }),
        grey: info.fState.0 & MFS_GRAYED.0 != 0,
        ticked: info.fState.0 & MFS_CHECKED.0 != 0,
        draws: (picture == HBMMENU_CALLBACK).then_some(info.dwItemData),
    })
}

fn lines(menu: HMENU) -> Vec<Line> {
    let count = unsafe { GetMenuItemCount(Some(menu)) };
    (0..count.min(MOST)).filter_map(|i| line(menu, i)).collect()
}

impl Menu {
    /// The menus that are in it.
    fn inner_menus(&self) -> Vec<isize> {
        let count = unsafe { GetMenuItemCount(Some(self.popup)) }.max(0);
        let all = (0..count).map(|i| unsafe { GetSubMenu(self.popup, i) }.0 as isize);
        all.filter(|m| *m != 0).collect()
    }

    /// Remembers those that have been added since.
    fn not_of_windows(&self, before: &[isize]) {
        let new = self.inner_menus().into_iter();
        let new = new.filter(|m| !before.contains(m));
        OTHERS.with_borrow_mut(|others| others.extend(new));
    }

    /// Some programs draw the picture of their entry themselves, each time the menu is drawn. They are asked to do it here.
    /// Where in the place they do so differs, so there is room beside it.
    fn drawn(&self, number: u32, data: usize) -> Option<Picture> {
        let third = self.from.cast::<IContextMenu3>().ok();
        let second = self.from.cast::<IContextMenu2>().ok();
        let ask = |msg: u32, lp: LPARAM| unsafe {
            let mut result = LRESULT(0);
            match (&third, &second) {
                (Some(m), _) => m.HandleMenuMsg2(msg, WPARAM(0), lp, Some(&mut result)),
                (_, Some(m)) => m.HandleMenuMsg(msg, WPARAM(0), lp),
                _ => Err(E_NOTIMPL.into()),
            }
        };
        let side = self.size as i32;
        let mut measure = MEASUREITEMSTRUCT {
            CtlType: ODT_MENU,
            itemID: number,
            itemWidth: self.size,
            itemHeight: self.size,
            itemData: data,
            ..Default::default()
        };
        ask(WM_MEASUREITEM, LPARAM(&raw mut measure as isize)).ok()?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 3 * side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let on = CreateCompatibleDC(None);
            let before = SelectObject(on, bitmap.into());
            let mut draw = DRAWITEMSTRUCT {
                CtlType: ODT_MENU,
                itemID: number,
                itemAction: ODA_DRAWENTIRE,
                hwndItem: HWND(self.popup.0),
                hDC: on,
                rcItem: RECT {
                    left: side,
                    top: 0,
                    right: 2 * side,
                    bottom: side,
                },
                itemData: data,
                ..Default::default()
            };
            let done = ask(WM_DRAWITEM, LPARAM(&raw mut draw as isize));
            SelectObject(on, before);
            let _ = DeleteDC(on);
            let found = icons::pixels(bitmap, 3 * side).ok();
            let _ = DeleteObject(bitmap.into());
            done.ok()?;
            let found = found?;
            let part = programs::drawn_part(&found.pixels, self.size as usize)?;
            Some(Picture {
                width: self.size,
                height: self.size,
                pixels: part,
            })
        }
    }

    fn verb(&self, number: u32) -> String {
        match number {
            FIRST..=LAST => verb(&self.from, (number - FIRST) as usize),
            _ => String::new(),
        }
    }

    /// Lets a menu in it fill itself, as when it is opened.
    fn fill(&mut self, owner: HWND, inner: HMENU) {
        let handle = inner.0 as isize;
        if self.filled.contains(&handle) || OTHERS.with_borrow(|o| o.contains(&handle)) {
            return;
        }
        self.filled.push(handle);
        FILLER.set(Some(self.from.clone()));
        let _ = unsafe {
            SendMessageW(
                owner,
                WM_INITMENUPOPUP,
                Some(WPARAM(handle as usize)),
                Some(LPARAM(0)),
            )
        };
        FILLER.set(None);
    }

    /// Finds the menu for new files. Only what is in it tells.
    fn find_new(&mut self, owner: HWND) {
        for inner in lines(self.popup).into_iter().filter_map(|l| l.inner) {
            if !self.first_verb(inner).is_empty() {
                continue;
            }
            self.fill(owner, inner);
            let is_new = |l: &Line| Own::of(&self.verb(l.number), false) == Some(Own::NewFolder);
            if lines(inner).iter().any(is_new) {
                self.new = Some(inner);
                return;
            }
        }
    }

    fn first_verb(&self, inner: HMENU) -> String {
        let all = lines(inner).into_iter();
        let mut verbs = all.map(|l| self.verb(l.number));
        verbs.find(|v| !v.is_empty()).unwrap_or_default()
    }

    /// What is in a menu, without what the window has itself, and which of the known entries were there.
    fn list(&mut self, of: HMENU) -> (Vec<Known>, Vec<Offer>) {
        let mut known = Vec::new();
        let mut offers = Vec::new();
        for line in lines(of) {
            if line.title.is_empty() {
                offers.push(Offer::default());
                continue;
            }
            let (number, verb) = match line.inner {
                Some(inner) if self.new == Some(inner) => {
                    continue;
                }
                Some(inner) => {
                    let at = self.menus.iter().position(|m| *m == inner);
                    let at = at.unwrap_or_else(|| {
                        self.menus.push(inner);
                        self.menus.len() - 1
                    });
                    (MENUS + at as u32, self.first_verb(inner))
                }
                None => (line.number, self.verb(line.number)),
            };
            if line.inner.is_none() {
                // "Open" is ours for files too: it is what Enter does.
                // Our own entry for Windows Explorer would only open another window.
                if Own::of(&verb, true).is_some()
                    || verb == in_place::VERB
                    || number == PASTE
                    || programs::copies_path(&verb)
                {
                    continue;
                }
                if let Some(one) = Known::of(&verb) {
                    if !line.grey {
                        known.push(one);
                    }
                    continue;
                }
            }
            let own = line.draws.and_then(|data| self.drawn(line.number, data));
            let own = own.map(|p| Pixels {
                width: p.width,
                height: p.height,
                bytes: p.pixels,
            });
            offers.push(Offer {
                number,
                title: line.title,
                verb,
                picture: line.picture.or(own),
                grey: line.grey,
                ticked: line.ticked,
                menu: line.inner.is_some(),
            });
        }
        (known, offers)
    }

    fn inner(&mut self, owner: HWND, of: u32) -> Vec<Offer> {
        let menu = match of {
            OPEN_WITH => return self.programs(),
            NEW => self.new,
            _ => {
                let at = of.checked_sub(MENUS);
                at.and_then(|at| self.menus.get(at as usize).copied())
            }
        };
        let Some(menu) = menu else {
            return Vec::new();
        };
        self.fill(owner, menu);
        self.list(menu).1
    }

    /// The programs that Windows has for this kind of file.
    fn programs(&mut self) -> Vec<Offer> {
        self.with.clear();
        let mut offers = Vec::new();
        let Some(end) = &self.end else {
            return offers;
        };
        let own = |t: Result<PWSTR>| unsafe {
            let t = t.ok().filter(|t| !t.is_null())?;
            let text = String::from_utf16_lossy(t.as_wide());
            CoTaskMemFree(Some(t.0 as *const _));
            Some(text)
        };
        unsafe {
            let end = PCWSTR(end.as_ptr());
            let Ok(all) = SHAssocEnumHandlers(end, ASSOC_FILTER_RECOMMENDED) else {
                return offers;
            };
            for _ in 0..MOST {
                let mut one = [None];
                let _ = all.Next(&mut one, None);
                let [Some(one)] = one else { break };
                let Some(title) = own(one.GetUIName()).filter(|t| !t.is_empty()) else {
                    continue;
                };
                let (mut place, mut index) = (PWSTR::null(), 0);
                let found = one.GetIconLocation(&mut place, &mut index);
                let place = found.is_ok().then(|| own(Ok(place))).flatten();
                let picture = place.and_then(|p| store_apps::picture_at(&p, index, self.size));
                self.with.push(one);
                offers.push(Offer {
                    number: OPEN_WITH + self.with.len() as u32,
                    title,
                    picture,
                    ..Offer::default()
                });
            }
        }
        offers
    }

    fn number_of(&self, known: Known) -> Option<u32> {
        let all = lines(self.popup).into_iter().filter(|l| l.inner.is_none());
        let mut numbers = all.map(|l| l.number);
        numbers.find(|n| Known::of(&self.verb(*n)) == Some(known))
    }
}

/// This process starts while the right button is down, and the window hears of its release, not we. Windows would
/// take it for down still, and a menu ignores all keys and the first click until the button is up.
fn forget_released_keys() {
    let mut keys = [0u8; 256];
    unsafe {
        if GetKeyboardState(&mut keys).is_err() {
            return;
        }
        for (key, state) in keys.iter_mut().enumerate() {
            if GetAsyncKeyState(key as i32) >= 0 {
                *state &= 0x7F;
            }
        }
        let _ = SetKeyboardState(&keys);
    }
}

/// Gives the keyboard back to the window that had it, unless something else has taken it.
struct Back {
    owner: HWND,
    before: HWND,
}

impl Drop for Back {
    fn drop(&mut self) {
        unsafe {
            if GetForegroundWindow() == self.owner {
                let _ = SetForegroundWindow(self.before);
            }
            let _ = ShowWindow(self.owner, SW_HIDE);
        }
    }
}

fn has_paste(menu: &Menu) -> bool {
    let count = unsafe { GetMenuItemCount(Some(menu.popup)) }.max(0);
    let ids = (0..count).map(|i| unsafe { GetMenuItemID(menu.popup, i) });
    let mut theirs = ids.filter(|id| (FIRST..=LAST).contains(id));
    theirs.any(|id| Own::of(&verb(&menu.from, (id - FIRST) as usize), false) == Some(Own::Paste))
}

/// The name of an entry that is the same in every language, or nothing.
fn verb(menu: &IContextMenu, offset: usize) -> String {
    unsafe {
        let mut wide = [0u16; 260];
        let start = PSTR(wide.as_mut_ptr().cast());
        let found = menu.GetCommandString(offset, GCS_VERBW, None, start, 259);
        let length = wide.iter().position(|&c| c == 0).unwrap_or(0);
        if found.is_ok() && length > 0 {
            return String::from_utf16_lossy(&wide[..length]);
        }
        // Some only know the older way.
        let mut narrow = [0u8; 260];
        let start = PSTR(narrow.as_mut_ptr());
        let found = menu.GetCommandString(offset, GCS_VERBA, None, start, 259);
        let length = narrow.iter().position(|&c| c == 0).unwrap_or(0);
        if found.is_err() {
            return String::new();
        }
        String::from_utf8_lossy(&narrow[..length]).into_owned()
    }
}
