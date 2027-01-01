//! Finds out which kinds of new files the programs on this PC have registered, for the menu "New". It only reads, and only when
//! that menu is opened.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_FRIENDLYDOCNAME, AssocQueryStringW, FOLDERID_CommonTemplates,
    FOLDERID_Templates, KF_FLAG_DEFAULT, SHLoadIndirectString,
};
use windows::core::{GUID, HSTRING, PWSTR};

use super::menu::store_apps::names_in;
use super::shell::Com;
use super::{App, News};
use file_explorer::bar::Tool;
use file_explorer::listing::os_string;
use file_explorer::popup::{Act, Row};
use file_explorer::templates::{self, Entry, Kind};
use file_explorer::words::{common, keys};

/// The list is read again when the menu is opened later than this.
const FRESH: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Kinds {
    /// Empty until they were read.
    all: Vec<Kind>,
    asks: bool,
    at: Option<Instant>,
}

impl App {
    /// The rows of the menu "New", and asks for more of them if that is long ago.
    pub fn new_rows(&mut self, folder: Act) -> Vec<Row> {
        let old = self.kinds.at.is_none_or(|at| at.elapsed() > FRESH);
        if old && !self.kinds.asks {
            self.kinds.asks = true;
            let post = self.post.clone();
            std::thread::spawn(move || post.send(News::Kinds(templates::shown(read()))));
        }
        if self.kinds.all.is_empty() {
            self.kinds.all.push(templates::text());
        }
        let first = Row::new(folder, common::NEW_FOLDER.now(), keys::NEW_FOLDER.now());
        let others = self.kinds.all.iter().enumerate();
        let others = others.map(|(i, k)| Row::new(Act::NewFile(i as u16), k.title.clone(), ""));
        let mut rows = vec![first, Row::Line];
        rows.extend(others);
        rows
    }

    pub fn kinds_came(&mut self, all: Vec<Kind>) {
        (self.kinds.asks, self.kinds.at) = (false, Some(Instant::now()));
        if self.kinds.all == all {
            return;
        }
        // The rows of an open menu count from the beginning of this list, so they change at the same moment.
        self.kinds.all = all;
        self.renew_menu();
        self.renew_new();
    }

    /// The same for the menu of the button, which `renew_menu` leaves alone.
    fn renew_new(&mut self) {
        if (self.controls.menu.as_ref()).is_none_or(|m| m.of != Some(Tool::New)) {
            return;
        }
        let rows = self.new_rows(Act::NewFolder);
        let window = self.whole_window();
        let Some(r) = &self.renderer else { return };
        let words = r.menu_words(&rows);
        if let Some(menu) = &mut self.controls.menu {
            menu.renew(rows, words, window);
            self.controls.menu_moved = Some(Instant::now());
        }
        self.redraw();
    }

    pub fn kind(&self, number: u16) -> Option<Kind> {
        self.kinds.all.get(usize::from(number)).cloned()
    }
}

/// A value below `HKEY_CLASSES_ROOT`, with its type.
fn value(key: &str, name: &str) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let flags = RRF_RT_ANY | RRF_NOEXPAND;
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0;
    unsafe {
        let root = HKEY_CLASSES_ROOT;
        let asked = RegGetValueW(
            root,
            &key,
            &name,
            flags,
            Some(&mut kind),
            None,
            Some(&mut size),
        );
        asked.ok().ok()?;
        let mut bytes = vec![0u8; size as usize];
        let to = Some(bytes.as_mut_ptr().cast());
        RegGetValueW(
            root,
            &key,
            &name,
            flags,
            Some(&mut kind),
            to,
            Some(&mut size),
        )
        .ok()
        .ok()?;
        bytes.truncate(size as usize);
        Some((kind, bytes))
    }
}

fn units(bytes: &[u8]) -> Vec<u16> {
    let all = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b));
    all.take_while(|&c| c != 0).collect()
}

/// A text, with the variables in it replaced if it has any.
fn string(key: &str, name: &str) -> Option<Vec<u16>> {
    let (kind, bytes) = value(key, name)?;
    let text = units(&bytes);
    let text = match kind {
        REG_EXPAND_SZ => {
            let from = HSTRING::from_wide(&text);
            let long = unsafe { ExpandEnvironmentStringsW(&from, None) } as usize;
            let mut to = vec![0; long];
            unsafe { ExpandEnvironmentStringsW(&from, Some(&mut to)) };
            to.truncate(to.iter().position(|&c| c == 0).unwrap_or(to.len()));
            to
        }
        REG_SZ => text,
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// Words for the person. Some only say in which file of Windows they are, such as "@shell32.dll,-30397".
fn words(key: &str, name: &str) -> Option<String> {
    let text = string(key, name)?;
    if text[0] != b'@' as u16 {
        return Some(String::from_utf16_lossy(&text));
    }
    let mut to = [0u16; 260];
    unsafe { SHLoadIndirectString(&HSTRING::from_wide(&text), &mut to, None) }.ok()?;
    let end = to.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&to[..end]))
}

/// What Windows calls files of this kind.
fn type_of(end: &str) -> Option<String> {
    let mut to = [0u16; 260];
    let mut size = to.len() as u32;
    let (flags, what, start) = (
        ASSOCF_NONE,
        ASSOCSTR_FRIENDLYDOCNAME,
        PWSTR(to.as_mut_ptr()),
    );
    let asked = unsafe {
        AssocQueryStringW(
            flags,
            what,
            &HSTRING::from(end),
            None,
            Some(start),
            &mut size,
        )
    };
    asked.ok().ok()?;
    let end = to.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&to[..end]))
}

fn known(folder: &GUID) -> Option<PathBuf> {
    super::shell::known_folder(folder, KF_FLAG_DEFAULT)
}

/// Where a template is: this person's, those of everybody, or those of Windows.
fn template(name: &[u16]) -> Option<PathBuf> {
    let name = PathBuf::from(os_string(name));
    if name.is_absolute() {
        return name.is_file().then_some(name);
    }
    let windows = std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("ShellNew"));
    let all = [
        known(&FOLDERID_Templates),
        known(&FOLDERID_CommonTemplates),
        windows,
    ];
    let mut all = all.into_iter().flatten().map(|folder| folder.join(&name));
    all.find(|p| p.is_file())
}

fn entry(end: &str) -> Option<Entry> {
    let class = string(end, "").map(|c| String::from_utf16_lossy(&c));
    let class = class.filter(|c| !c.contains('\\'));
    let keys = class.map(|c| format!("{end}\\{c}\\ShellNew"));
    let mut keys = keys.into_iter().chain([format!("{end}\\ShellNew")]);
    let key = keys.find(|k| is_there(k))?;
    let has = |name: &str| value(&key, name).is_some();
    let named = string(&key, "FileName");
    let bytes = value(&key, "Data").map(|(kind, bytes)| match kind {
        REG_SZ | REG_EXPAND_SZ => String::from_utf16_lossy(&units(&bytes)).into_bytes(),
        _ => bytes,
    });
    Some(Entry {
        end: end.into(),
        runs: has("Command") || has("Handler"),
        kind: type_of(end),
        title: words(&key, "MenuText"),
        name: words(&key, "ItemName"),
        empty: has("NullFile"),
        bytes,
        like: named.as_ref().and_then(|n| template(n)),
        names_one: named.is_some(),
    })
}

fn is_there(key: &str) -> bool {
    let mut open = HKEY::default();
    unsafe {
        let key = HSTRING::from(key);
        let found = RegOpenKeyExW(HKEY_CLASSES_ROOT, &key, None, KEY_READ, &mut open).is_ok();
        if found {
            let _ = RegCloseKey(open);
        }
        found
    }
}

/// All of them. Takes some hundredths of a second, so never on the thread of the window.
fn read() -> Vec<Entry> {
    let _com = Com::start();
    let all = names_in(HKEY_CLASSES_ROOT, windows::core::w!(""));
    let ends = all.iter().filter(|n| n.starts_with('.'));
    ends.filter_map(|end| entry(end)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is registered on this PC, for looking at it.
    #[test]
    #[ignore = "only shows something"]
    fn what_there_is() {
        let start = Instant::now();
        let all = read();
        println!("read {} in {:?}", all.len(), start.elapsed());
        for e in &all {
            println!("{e:?}");
        }
        for k in templates::shown(all) {
            println!("shown: {} | {} | {}", k.title, k.name, k.end);
        }
    }
}
