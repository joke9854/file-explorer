//! The entries that apps from the Store have for File Explorer's own menu, such as Notepad and Terminal. Windows
//! leaves them out of the menu that it makes for a program, so they are read here and added.
//!
//! Each of them lives in a process of its app, which may have to be started first. So each has a thread, which keeps
//! it as long as the menu is there. Whatever does not answer in time is added later.
//!
//! Adapted from Glint (`shellmenu/packaged.rs` and `shell/explorer_command.rs`), Copyright (c) 2025-2026 Shadi
//! Sadi, MIT licence: see `licences/glint.txt`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Packaging::Appx::GetPackagePathByFullName;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, w};

use super::super::dropping::items_of;
use super::super::system;
use file_explorer::menu::{self, About, same_title};
use file_explorer::messages::Pixels;

/// No menu in a menu has more, even if a list does not end.
const MOST: usize = 64;

/// What an entry looks like.
struct Look {
    title: String,
    picture: Option<isize>,
    grey: bool,
    ticked: bool,
}

/// An entry of an app that is there for these items.
struct There {
    look: Look,
    /// When it is a menu itself: its entries, and the lines between them.
    inner: Option<Vec<Option<Look>>>,
    run: Sender<Run>,
}

/// Which entry of its menu, or the entry itself, and what to do when it is done.
pub struct Run(Option<usize>, Box<dyn FnOnce() + Send>);

/// Entries that have been asked, with the name of their app if it has several.
type Asked = Vec<(Arc<str>, Receiver<There>)>;

/// Entries that are being read. First comes the list of them, then each says what it is.
pub struct Reading {
    list: Option<Receiver<Asked>>,
    asked: Asked,
    /// Menus that were made for an app with several.
    of_apps: Vec<(Arc<str>, HMENU)>,
}

/// Entries in a menu, by their numbers.
#[derive(Default)]
pub struct Added(Vec<(Sender<Run>, Option<usize>)>);

impl Added {
    /// Lets an entry do its work on its own thread. `done` is called afterwards, which can take long.
    pub fn run(&self, number: usize, done: impl FnOnce() + Send + 'static) -> bool {
        let Some((run, inner)) = self.0.get(number) else {
            return false;
        };
        run.send(Run(*inner, Box::new(done))).is_ok()
    }
}

/// Begins to read them, without waiting. `ids` is how the shell calls the items.
pub fn read(paths: Vec<PathBuf>, ids: Vec<Vec<u8>>, inside: bool, size: u32) -> Reading {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let about: Vec<About> = paths.iter().map(|p| what(p, inside)).collect();
        let blocked = blocked();
        let ids = Arc::new(ids);
        let mut asked = Vec::new();
        for package in names_in(HKEY_CLASSES_ROOT, w!("PackagedCom\\Package")) {
            for app in manifest(&package).iter().flat_map(|m| menu::apps(m)) {
                let mut entries = app.entries;
                entries.retain(|e| e.is_for(&about) && !blocked.contains(&e.class));
                // Only a menu for several tells whose they are.
                let title: Arc<str> = match entries.len() {
                    0 => continue,
                    1 => "".into(),
                    _ => name_of(&package, &app.name).into(),
                };
                for entry in entries {
                    let (answer, there) = channel();
                    let ids = ids.clone();
                    std::thread::spawn(move || {
                        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                        keep(&entry.class, &ids, size, &answer);
                    });
                    asked.push((title.clone(), there));
                }
            }
        }
        let _ = tell.send(asked);
    });
    Reading {
        list: Some(told),
        asked: Vec::new(),
        of_apps: Vec::new(),
    }
}

fn what(path: &std::path::Path, inside: bool) -> About {
    if inside {
        About::Inside
    } else if path.parent().is_none() {
        About::Drive
    } else if path.is_dir() {
        About::Folder
    } else {
        let end = path.extension().unwrap_or_default();
        About::File(end.to_string_lossy().to_lowercase())
    }
}

/// Asks an entry what it is for the items, and runs it if it is chosen.
fn keep(class: &str, ids: &[Vec<u8>], size: u32, answer: &Sender<There>) -> Option<()> {
    let class = GUID::try_from(class).ok()?;
    // For tests: as if the apps took their time to start.
    if let Some(wait) = std::env::var("FILE_EXPLORER_TEST_LATE")
        .ok()
        .and_then(|t| t.parse().ok())
    {
        std::thread::sleep(Duration::from_millis(wait));
    }
    // Only a process of the app itself is asked for, so none of its code comes into this one.
    let entry: IExplorerCommand =
        unsafe { CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER) }.ok()?;
    let items = items_of(ids).ok()?;
    let (look, menu) = look(&entry, &items, size)??;
    let mut inside = Vec::new();
    let mut looks = None;
    if menu {
        let list = unsafe { entry.EnumSubCommands() }.ok()?;
        let mut all = Vec::new();
        for _ in 0..MOST {
            let mut one = [None];
            let _ = unsafe { list.Next(&mut one, None) };
            let [Some(one)] = one else { break };
            if let Some(look) = self::look(&one, &items, size) {
                all.push(look.map(|l| l.0));
                inside.push(one);
            }
        }
        if all.iter().all(Option::is_none) {
            return None;
        }
        looks = Some(all);
    }
    let (run, chosen) = channel();
    let there = There {
        look,
        inner: looks,
        run,
    };
    answer.send(there).ok()?;
    // Ends when the menu is gone.
    let Run(which, done) = chosen.recv().ok()?;
    let entry = which.map_or(Some(&entry), |i| inside.get(i));
    if let Some(entry) = entry {
        unsafe {
            // What it opens may come to the front.
            let _ = CoAllowSetForegroundWindow(entry, None);
            let _ = entry.Invoke(&items, None::<&IBindCtx>);
        }
    }
    done();
    Some(())
}

/// What an entry looks like for these items and whether it is a menu. The inner `None` is a line between
/// others, the outer one an entry that is not there.
#[allow(clippy::option_option)]
fn look(
    entry: &IExplorerCommand,
    items: &IShellItemArray,
    size: u32,
) -> Option<Option<(Look, bool)>> {
    unsafe {
        let flags = entry.GetFlags().unwrap_or(0);
        if flags & ECF_ISSEPARATOR.0 as u32 != 0 {
            return Some(None);
        }
        let state = match entry.GetState(items, true) {
            Ok(state) => state,
            Err(e) if e.code() == E_NOTIMPL => 0,
            Err(_) => return None,
        };
        let is = |flag: _EXPCMDSTATE| state & flag.0 as u32 != 0;
        if is(ECS_HIDDEN) {
            return None;
        }
        let title = text(entry.GetTitle(items)).filter(|t| !t.is_empty())?;
        let picture = text(entry.GetIcon(items)).and_then(|place| picture(&place, size));
        let look = Look {
            title,
            picture,
            grey: is(ECS_DISABLED),
            ticked: is(ECS_CHECKED),
        };
        Some(Some((look, flags & ECF_HASSUBCOMMANDS.0 as u32 != 0)))
    }
}

/// A text that belongs to whoever asked for it.
fn text(given: windows::core::Result<PWSTR>) -> Option<String> {
    let given = given.ok().filter(|t| !t.is_null())?;
    unsafe {
        let text = String::from_utf16_lossy(given.as_wide());
        CoTaskMemFree(Some(given.0 as *const _));
        Some(text)
    }
}

/// An icon in a program or library, as its points.
pub fn picture_at(file: &str, index: i32, size: u32) -> Option<Pixels> {
    let bitmap = HBITMAP(picture(&format!("{file},{index}"), size)? as *mut _);
    let points = super::super::icons::pixels(bitmap, size as i32).ok();
    let _ = unsafe { DeleteObject(bitmap.into()) };
    points.map(|p| Pixels {
        width: p.width,
        height: p.height,
        bytes: p.pixels,
    })
}

/// An icon in a program or library, as a bitmap for a menu.
fn picture(place: &str, size: u32) -> Option<isize> {
    let (file, index) = match place.rsplit_once(',') {
        Some((file, index)) if index.trim().parse::<i32>().is_ok() => {
            (file, index.trim().parse().unwrap_or(0))
        }
        _ => (place, 0),
    };
    let file: Vec<u16> = file.trim_matches('"').encode_utf16().collect();
    let file = HSTRING::from_wide(&system::expand(&file));
    let side = size as i32;
    unsafe {
        let mut icon = HICON::default();
        let found = SHDefExtractIconW(&file, index, 0, Some(&mut icon), None, size);
        if found != S_OK || icon.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0);
        if let Ok(bitmap) = bitmap {
            let on = CreateCompatibleDC(None);
            let before = SelectObject(on, bitmap.into());
            let _ = DrawIconEx(on, 0, 0, icon, side, side, 0, None, DI_NORMAL);
            SelectObject(on, before);
            let _ = DeleteDC(on);
        }
        let _ = DestroyIcon(icon);
        bitmap.ok().map(|b| b.0 as isize)
    }
}

impl Reading {
    /// Puts those that have answered at the end of the first part of a menu, where programs have theirs. `first` is
    /// the number of the first one. Those that the menu has already are left out.
    pub fn add_to(&mut self, to: HMENU, first: u32, added: &mut Added, patience: Duration) {
        self.take(to, first, added, patience);
    }

    /// Adds those that have answered since. Returns whether there were any.
    pub fn add_late(&mut self, to: HMENU, first: u32, added: &mut Added) -> bool {
        self.take(to, first, added, Duration::ZERO)
    }

    /// Whether all have answered or given up.
    pub fn is_over(&self) -> bool {
        self.list.is_none() && self.asked.is_empty()
    }

    fn take(&mut self, to: HMENU, first: u32, added: &mut Added, patience: Duration) -> bool {
        let until = Instant::now() + patience;
        let left = || until.saturating_duration_since(Instant::now());
        if let Some(list) = &self.list {
            match list.recv_timeout(left()) {
                Ok(asked) => (self.asked, self.list) = (asked, None),
                Err(RecvTimeoutError::Disconnected) => self.list = None,
                Err(RecvTimeoutError::Timeout) => return false,
            }
        }
        let mut there = Vec::new();
        self.asked
            .retain(|(app, answer)| match answer.recv_timeout(left()) {
                Ok(one) => {
                    there.push((app.clone(), one));
                    false
                }
                Err(e) => e == RecvTimeoutError::Timeout,
            });
        there.retain(|(_, t)| !says(to, &t.look));
        if there.is_empty() {
            return false;
        }
        let mut at = end_of_first(to);
        let mut rest = there.into_iter().peekable();
        while let Some((app, one)) = rest.next() {
            let mut own = vec![one];
            while let Some((_, next)) = rest.next_if(|(of, _)| Arc::ptr_eq(of, &app)) {
                own.push(next);
            }
            // The others of the app were there before.
            if let Some((_, inner)) = self.of_apps.iter().find(|a| Arc::ptr_eq(&a.0, &app)) {
                for there in own {
                    let end = unsafe { GetMenuItemCount(Some(*inner)) }.max(0) as u32;
                    added.enter(*inner, end, first, there);
                }
                continue;
            }
            if own.len() == 1 {
                own.into_iter().for_each(|t| added.enter(to, at, first, t));
            } else if let Ok(inner) = unsafe { CreatePopupMenu() } {
                for (i, there) in own.into_iter().enumerate() {
                    added.enter(inner, i as u32, first, there);
                }
                let look = Look {
                    title: app.replace('&', "&&"),
                    picture: None,
                    grey: false,
                    ticked: false,
                };
                insert(to, at, &look, 0, Some(inner));
                self.of_apps.push((app, inner));
            }
            at += 1;
        }
        true
    }
}

impl Added {
    fn number(&mut self, run: &Sender<Run>, inner: Option<usize>) -> u32 {
        self.0.push((run.clone(), inner));
        self.0.len() as u32 - 1
    }

    fn enter(&mut self, to: HMENU, at: u32, first: u32, there: There) {
        let There { look, inner, run } = there;
        let Some(inner) = inner else {
            let number = first + self.number(&run, None);
            return insert(to, at, &look, number, None);
        };
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        for (i, one) in inner.iter().enumerate() {
            match one {
                Some(look) => {
                    let number = first + self.number(&run, Some(i));
                    insert(menu, i as u32, look, number, None);
                }
                None => {
                    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
                }
            }
        }
        insert(to, at, &look, 0, Some(menu));
    }
}

fn insert(to: HMENU, at: u32, look: &Look, number: u32, inner: Option<HMENU>) {
    let mut title: Vec<u16> = look.title.encode_utf16().chain([0]).collect();
    let mut info = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_STRING | MIIM_ID | MIIM_STATE,
        wID: number,
        dwTypeData: PWSTR(title.as_mut_ptr()),
        ..Default::default()
    };
    if look.grey {
        info.fState |= MFS_GRAYED;
    }
    if look.ticked {
        info.fState |= MFS_CHECKED;
    }
    if let Some(picture) = look.picture {
        info.fMask |= MIIM_BITMAP;
        info.hbmpItem = HBITMAP(picture as *mut _);
    }
    if let Some(inner) = inner {
        info.fMask |= MIIM_SUBMENU;
        info.hSubMenu = inner;
    }
    let _ = unsafe { InsertMenuItemW(to, at, true, &info) };
}

/// The place of the first line between entries.
fn end_of_first(menu: HMENU) -> u32 {
    let count = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
    let line = |i: &u32| {
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE,
            ..Default::default()
        };
        let found = unsafe { GetMenuItemInfoW(menu, *i, true, &mut info) };
        found.is_ok() && info.fType.0 & MFT_SEPARATOR.0 != 0
    };
    (0..count).find(line).unwrap_or(count)
}

/// Whether a menu has an entry with this text. If that has no picture, it gets the one of the app.
fn says(menu: HMENU, look: &Look) -> bool {
    let count = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
    (0..count).any(|i| {
        let mut text = [0u16; 260];
        let length = unsafe { GetMenuStringW(menu, i, Some(&mut text), MF_BYPOSITION) };
        let text = String::from_utf16_lossy(&text[..length.max(0) as usize]);
        // After the tab come the keys.
        let title = text.split('\t').next().unwrap_or_default();
        let same = length > 0 && same_title(title, &look.title);
        if let Some(picture) = look.picture.filter(|_| same) {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_BITMAP,
                ..Default::default()
            };
            let found = unsafe { GetMenuItemInfoW(menu, i, true, &mut info) };
            if found.is_ok() && info.hbmpItem.is_invalid() {
                info.hbmpItem = HBITMAP(picture as *mut _);
                let _ = unsafe { SetMenuItemInfoW(menu, i, true, &info) };
            }
        }
        same
    })
}

// What is installed ---------------------------------------------------------

/// The names of the keys in another one.
pub fn names_in(root: HKEY, place: PCWSTR) -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, place, None, KEY_READ, &mut key).is_err() {
            return names;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let start = Some(PWSTR(name.as_mut_ptr()));
            if RegEnumKeyExW(key, i, start, &mut length, None, None, None, None).is_err() {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        let _ = RegCloseKey(key);
    }
    names
}

/// Entries that the person or someone who looks after the PC does not want in File Explorer.
fn blocked() -> HashSet<String> {
    let place = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Shell Extensions\\Blocked");
    let mut all = HashSet::new();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(root, place, None, KEY_READ, &mut key).is_err() {
                continue;
            }
            for i in 0.. {
                let mut name = [0u16; 256];
                let mut length = name.len() as u32;
                let start = Some(PWSTR(name.as_mut_ptr()));
                if RegEnumValueW(key, i, start, &mut length, None, None, None, None).is_err() {
                    break;
                }
                let name = String::from_utf16_lossy(&name[..length as usize]);
                all.insert(name.trim_matches(['{', '}']).to_uppercase());
            }
            let _ = RegCloseKey(key);
        }
    }
    all
}

fn manifest(package: &str) -> Option<String> {
    let name = HSTRING::from(package);
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    let start = Some(PWSTR(path.as_mut_ptr()));
    unsafe { GetPackagePathByFullName(&name, &mut length, start) }
        .ok()
        .ok()?;
    let folder = String::from_utf16_lossy(&path[..(length as usize).saturating_sub(1)]);
    std::fs::read_to_string(PathBuf::from(folder).join("AppxManifest.xml")).ok()
}

/// What an app is called in the language of Windows.
fn name_of(package: &str, name: &str) -> String {
    let short = package.split('_').next().unwrap_or_default();
    let Some(resource) = name.strip_prefix("ms-resource:") else {
        return if name.is_empty() { short } else { name }.to_owned();
    };
    let resource = if resource.starts_with("//") {
        format!("ms-resource:{resource}")
    } else if let Some(path) = resource.strip_prefix('/') {
        format!("ms-resource://{short}/{path}")
    } else {
        format!("ms-resource://{short}/Resources/{resource}")
    };
    let source = HSTRING::from(format!("@{{{package}?{resource}}}"));
    let mut text = [0u16; 256];
    let found = unsafe { SHLoadIndirectString(&source, &mut text, None) };
    let text = system::text(&text);
    if found.is_err() || text.is_empty() {
        return short.to_owned();
    }
    text
}
