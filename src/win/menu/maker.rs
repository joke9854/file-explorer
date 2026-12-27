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
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{
    BOOL, HSTRING, IUnknown, Interface, PCSTR, PCWSTR, PSTR, Result, implement, s, w,
};

use super::super::dropping::{ids_of, items_of};
use super::super::system::terminated;
use super::super::{helper, store};
use super::store_apps::{self, Added};
use file_explorer::listing::os_string;
use file_explorer::menu::Own;
use file_explorer::messages::{MenuAsk, MenuTell, Message};

/// The first word on the command line of this process.
pub const MAKER: &str = "--menu-helper";

/// The numbers that Windows may give its entries, and the first of those that are added.
const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;
const ADDED: u32 = LAST + 1;
/// Our own entry, which Windows leaves out of the menu for an empty place: there its window adds it.
const PASTE: u32 = 0xF000;

/// The window has asked for something.
const ASKED: u32 = WM_APP + 1;
/// It ends when it was not needed for so long.
const KEPT: Duration = Duration::from_secs(60);
/// An entry may still do something of which nothing is to be seen here.
const SETTLES: Duration = Duration::from_secs(10);
const LOOKS: u32 = 1000;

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
    /// It is about one folder.
    folder: bool,
    /// Where what an entry starts begins.
    place: Vec<u16>,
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
        MenuAsk::Make {
            ticket,
            paths,
            inside,
            more,
            x,
            y,
        } => {
            *menu = None;
            let paths = paths.iter().map(|p| os_string(p).into()).collect();
            *menu = make(owner, ticket, paths, inside, more, POINT { x, y });
            out.tell(match menu {
                Some(_) => MenuTell::Made(ticket),
                None => MenuTell::Failed(ticket),
            });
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
fn make(
    owner: HWND,
    ticket: u64,
    paths: Vec<PathBuf>,
    inside: bool,
    more: bool,
    at: POINT,
) -> Option<Menu> {
    let first = paths.first()?;
    let folder = !inside && paths.len() == 1 && first.is_dir();
    let place = if inside {
        Some(&**first)
    } else {
        first.parent()
    };
    let place = terminated(place.unwrap_or(first).as_os_str());
    let ids = ids_of(&paths).ok()?;
    unsafe {
        let size = 16 * scaling(at) / 96;
        // Both at once, since each waits for programs to start.
        let reading = store_apps::read(paths, ids.clone(), inside, size);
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
            folder,
            place,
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
        let inner = || {
            let count = GetMenuItemCount(Some(menu.popup)).max(0);
            let all = (0..count).map(|i| GetSubMenu(menu.popup, i).0 as isize);
            all.filter(|m| *m != 0).collect::<Vec<_>>()
        };
        let before = inner();
        let added = reading.add_to(menu.popup, ADDED);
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
        let mut others = inner();
        others.retain(|m| !before.contains(m));
        OTHERS.set(others);
        menu.added = added;
        Some(menu)
    }
}

fn show(owner: HWND, menu: Menu, at: POINT, out: &Out) {
    let ticket = menu.ticket;
    let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) < 0 };
    unsafe {
        // Windows of entries open near it, and it has the size of this screen.
        let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(owner, Some(HWND_TOP), at.x, at.y, 0, 0, how);
        // Otherwise the menu gets no keys, and a click elsewhere does not close it.
        let before = GetForegroundWindow();
        let _ = SetForegroundWindow(owner);
        forget_released_keys();
        FILLER.set(Some(menu.from.clone()));
        UP.set(true);
        let how = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu.popup, how, at.x, at.y, None, owner, None).0 as u32;
        UP.set(false);
        FILLER.set(None);
        // Without this the next menu would close at once, as Microsoft says about `TrackPopupMenu`.
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _back = Back { owner, before };
        let (shift, control) = (held(VK_SHIFT), held(VK_CONTROL));
        let done = out.clone();
        let done = move || {
            BUSY.fetch_sub(1, Ordering::Relaxed);
            done.tell(MenuTell::Closed(ticket));
        };
        if chosen == PASTE {
            out.tell(MenuTell::Own(ticket, Own::Paste, shift));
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
            let _ = menu.from.InvokeCommand((&raw const info).cast());
            done();
        } else {
            out.tell(MenuTell::Closed(ticket));
        }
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
