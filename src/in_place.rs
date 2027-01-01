//! Being used in place of Windows Explorer: which entries in the registry that takes, how the switches for it belong
//! together, and how everything is put back afterwards. `win/in_place.rs` does it to the real registry.
//!
//! Before a value is changed, what was there is written down, and which keys had to be made. Switching off puts it
//! back, but only where our own value still is: what another program or the person has set since then stays.
//! What was there and names a program that is gone by now is not put back, or neither would open.

/// Where we write down what was there before. It is gone when everything is switched off.
pub const NOTES: &str = r"Software\Comet";
const BEFORE: &str = r"Software\Comet\Before";
const OURS: &str = r"Software\Comet\Ours";
const MADE: &str = r"Software\Comet\Made";
/// Whether the program waits beside the clock.
const KEEP: &str = "Keep";
/// Whether it catches Win+E while it waits.
const CATCH: &str = "Catch";
/// The version of Windows in which Win+E was seen to start this program.
const SEEN: &str = "WinE";

/// What Windows calls our entry for folders.
pub const VERB: &str = "comet";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_NAME: &str = "Comet";
const WIN_E: &str =
    r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";
const DELEGATE: &str = "DelegateExecute";
/// Where Windows keeps that keys with the Windows key are off: all of them, or those with the letters of a text.
const NO_KEYS: (&str, &str) = (
    r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer",
    "NoWinKeys",
);
const NOT_THESE: (&str, &str) = (
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
    "DisabledHotkeys",
);
const KINDS: [&str; 2] = [r"Software\Classes\Directory", r"Software\Classes\Drive"];
/// What other programs ask for by name to have a folder shown, which the usual entry does not change.
const ASKED_FOR: [&str; 2] = ["open", "explore"];
/// Keeps an entry out of the menu. Windows does so with its own "explore".
const HIDDEN: &str = "ProgrammaticAccessOnly";
/// The icon of the Recycle Bin on the desktop. "Open" of Windows stays beside our entry and leads to its own window.
const THE_BIN: &str = r"Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}";

/// How the program is told why it was started.
pub const FOR_FOLDER: &str = "--folder";
pub const FOR_BIN: &str = "--bin";
pub const FOR_WIN_E: &str = "--win-e";
pub const TO_WAIT: &str = "--wait";

const TEXT: u32 = 1;
/// Text with names such as `%SystemRoot%` in it.
const TEXT_TO_EXPAND: u32 = 2;
const BINARY: u32 = 3;
const NUMBER: u32 = 4;

/// A value as the registry has it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Value {
    pub kind: u32,
    pub data: Vec<u8>,
}

impl Value {
    pub fn text(text: &str) -> Value {
        let units = text.encode_utf16().chain([0]);
        Value {
            kind: TEXT,
            data: units.flat_map(u16::to_le_bytes).collect(),
        }
    }

    pub fn number(n: u32) -> Value {
        Value {
            kind: NUMBER,
            data: n.to_le_bytes().to_vec(),
        }
    }

    pub fn as_text(&self) -> Option<String> {
        let (units, _) = self.data.as_chunks::<2>();
        let units = units.iter().map(|c| u16::from_le_bytes(*c));
        let units: Vec<u16> = units.take_while(|&c| c != 0).collect();
        (self.kind == TEXT).then(|| String::from_utf16_lossy(&units))
    }

    fn as_number(&self) -> Option<u32> {
        let four = self.data.as_slice().try_into().ok()?;
        (self.kind == NUMBER).then(|| u32::from_le_bytes(four))
    }

    /// To write down a value, or that there was none.
    fn noted(value: Option<&Value>) -> Value {
        let data = value.map_or(vec![], |v| {
            [v.kind.to_le_bytes().as_slice(), &v.data].concat()
        });
        Value { kind: BINARY, data }
    }

    fn unpacked(&self) -> Option<Value> {
        let (kind, data) = self.data.split_first_chunk::<4>()?;
        Some(Value {
            kind: u32::from_le_bytes(*kind),
            data: data.to_vec(),
        })
    }
}

/// The part of the registry that belongs to this person. Whatever changes something says whether that worked.
pub trait Registry {
    fn value(&self, key: &str, name: &str) -> Option<Value>;
    /// Makes the key as well.
    fn set(&mut self, key: &str, name: &str, value: &Value) -> bool;
    fn remove(&mut self, key: &str, name: &str) -> bool;
    fn exists(&self, key: &str) -> bool;
    /// Removes a key with no values and no keys in it, and no other.
    fn remove_empty(&mut self, key: &str) -> bool;
    fn names(&self, key: &str) -> Vec<String>;
    /// Whether nothing is at this path any more. When that is not certain, it is not gone.
    fn is_gone(&self, path: &str) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// All others at once.
    Main,
    Menu,
    Folders,
    /// Folders that other programs ask for with "open" or "explore". Not turned on by `Main`.
    Programs,
    /// The icon of the Recycle Bin on the desktop.
    Bin,
    WinE,
    /// Win+E is caught, for versions of Windows that do not follow the entry.
    Catch,
    Keep,
    Start,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub menu: bool,
    pub folders: bool,
    pub programs: bool,
    pub bin: bool,
    pub win_e: bool,
    pub catch: bool,
    pub keep: bool,
    pub start: bool,
}

impl Switches {
    pub fn is_on(self, switch: Switch) -> bool {
        match switch {
            // Without `catch`, which only somebody needs whose Windows does not follow the entry, and `programs`, which
            // also changes what "Open" does in Windows Explorer.
            Switch::Main => self.bin && self.all_but_bin(),
            Switch::Menu => self.menu,
            Switch::Folders => self.folders,
            Switch::Programs => self.programs,
            Switch::Bin => self.bin,
            Switch::WinE => self.win_e,
            Switch::Catch => self.catch,
            Switch::Keep => self.keep,
            Switch::Start => self.start,
        }
    }

    /// Only the one for the Recycle Bin is missing, as for everybody who had all of them on before there was one.
    pub fn lacks_bin(self) -> bool {
        !self.bin && self.all_but_bin()
    }

    fn all_but_bin(self) -> bool {
        self.menu && self.folders && self.win_e && self.keep && self.start
    }

    /// Turns one on or off, and whatever needs it or is needed by it.
    pub fn turn(mut self, switch: Switch, on: bool) -> Switches {
        match switch {
            Switch::Main => {
                return Switches {
                    menu: on,
                    folders: on,
                    programs: self.programs && on,
                    bin: on,
                    win_e: on,
                    catch: self.catch && on,
                    keep: on,
                    start: on,
                };
            }
            Switch::Menu => {
                self.menu = on;
                self.folders &= on;
                self.programs &= on;
                self.win_e &= on;
            }
            Switch::Folders => {
                self.folders = on;
                self.menu |= on;
                self.programs &= on;
            }
            Switch::Programs => {
                self.programs = on;
                self.folders |= on;
                self.menu |= on;
            }
            Switch::Bin => self.bin = on,
            Switch::WinE => {
                self.win_e = on;
                self.menu |= on;
            }
            Switch::Keep => {
                self.keep = on;
                self.start &= on;
            }
            Switch::Start => {
                self.start = on;
                self.keep |= on;
            }
            // It turns nothing else on by itself: the settings say what is missing.
            Switch::Catch => self.catch = on,
        }
        self.catch &= self.can_catch();
        self
    }

    /// Only the program that waits can catch Win+E.
    pub fn can_catch(self) -> bool {
        self.win_e && self.keep
    }

    /// The first one that is not as it was wanted.
    pub fn differs(self, wanted: Switches) -> Option<Switch> {
        let mut all = [
            Switch::Menu,
            Switch::Folders,
            Switch::Programs,
            Switch::Bin,
            Switch::WinE,
            Switch::Catch,
            Switch::Keep,
            Switch::Start,
        ]
        .into_iter();
        all.find(|&s| self.is_on(s) != wanted.is_on(s))
    }

    /// Whether Windows then has to know where the program is.
    pub fn names_program(self) -> bool {
        self.menu || self.folders || self.bin || self.win_e || self.start
    }
}

/// What the entries say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// The whole path of this program.
    pub path: String,
    /// What the entry in the right-click menu is called.
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub on: Switches,
    /// Windows was told not to start it, although our entry is there.
    pub start_refused: bool,
    /// The program that the entries name.
    pub path: Option<String>,
    /// The version of Windows in which Win+E was seen to work.
    pub seen: Option<u32>,
    /// Windows was told not to answer to Win+E at all.
    pub keys_off: bool,
    /// Win+E shall be caught, but Windows does not allow it, or no longer. Only the program that waits knows that.
    pub catch_fails: bool,
}

struct Entry {
    key: String,
    name: &'static str,
    value: Value,
}

/// In the order in which they are set: nothing is named before it is there.
fn entries(program: &Program, on: Switches) -> Vec<Entry> {
    let path = &program.path;
    let mut out = Vec::new();
    let mut add = |key: String, name, text: &str| {
        let value = Value::text(text);
        out.push(Entry { key, name, value });
    };
    if on.menu {
        for kind in KINDS {
            let entry = format!(r"{kind}\shell\{VERB}");
            let command = format!("\"{path}\" {FOR_FOLDER} \"%1\"");
            add(format!(r"{entry}\command"), "", &command);
            add(entry.clone(), "", &program.title);
            add(entry, "Icon", &format!("\"{path}\",0"));
        }
    }
    if on.folders {
        for kind in KINDS {
            add(format!(r"{kind}\shell"), "", VERB);
        }
    }
    if on.programs {
        for kind in KINDS {
            for verb in ASKED_FOR {
                let entry = format!(r"{kind}\shell\{verb}");
                let command = format!("\"{path}\" {FOR_FOLDER} \"%1\"");
                add(format!(r"{entry}\command"), "", &command);
                add(format!(r"{entry}\command"), DELEGATE, "");
                if verb == "explore" {
                    add(entry, HIDDEN, "");
                }
            }
        }
    }
    if on.bin {
        let entry = format!(r"{THE_BIN}\shell\{VERB}");
        let command = format!("\"{path}\" {FOR_BIN}");
        add(format!(r"{entry}\command"), "", &command);
        add(entry.clone(), "", &program.title);
        add(entry, "Icon", &format!("\"{path}\",0"));
        add(format!(r"{THE_BIN}\shell"), "", VERB);
    }
    if on.win_e {
        add(WIN_E.into(), "", &format!("\"{path}\" {FOR_WIN_E}"));
        add(WIN_E.into(), DELEGATE, "");
    }
    if on.start {
        add(RUN.into(), RUN_NAME, &format!("\"{path}\" {TO_WAIT}"));
    }
    out
}

/// The program that a command of ours starts.
fn started(command: &str, why: &str) -> Option<String> {
    let (path, rest) = command.strip_prefix('"')?.split_once('"')?;
    let first = rest.split_whitespace().next();
    (first == Some(why) && !path.is_empty()).then(|| path.into())
}

/// How things are now, whoever made them so.
pub fn state(registry: &dyn Registry) -> State {
    let text = |key: &str, name: &str| registry.value(key, name)?.as_text();
    let command = |key: &str, name: &str, why| started(&text(key, name)?, why);
    let menus = KINDS.map(|k| command(&format!(r"{k}\shell\{VERB}\command"), "", FOR_FOLDER));
    let menu = menus.iter().all(Option::is_some);
    let win_e = command(WIN_E, "", FOR_WIN_E)
        .filter(|_| text(WIN_E, DELEGATE).is_some_and(|t| t.is_empty()));
    let start = command(RUN, RUN_NAME, TO_WAIT);
    // Windows notes there with an odd number what was switched off.
    let approved = registry.value(APPROVED, RUN_NAME);
    let refused = approved.is_some_and(|v| v.data.first().is_some_and(|b| b & 1 == 1));
    let folders = menu
        && KINDS
            .iter()
            .all(|k| text(&format!(r"{k}\shell"), "").as_deref() == Some(VERB));
    let asked_for = |kind: &&str| {
        ASKED_FOR.iter().all(|verb| {
            let key = format!(r"{kind}\shell\{verb}\command");
            command(&key, "", FOR_FOLDER).is_some()
                && text(&key, DELEGATE).is_some_and(|t| t.is_empty())
        })
    };
    let programs = folders && KINDS.iter().all(asked_for);
    let bin = command(&format!(r"{THE_BIN}\shell\{VERB}\command"), "", FOR_BIN)
        .filter(|_| text(&format!(r"{THE_BIN}\shell"), "").as_deref() == Some(VERB));
    let number = |name| registry.value(NOTES, name)?.as_number();
    let [first, _] = menus;
    State {
        on: Switches {
            menu,
            folders,
            programs,
            bin: bin.is_some(),
            win_e: win_e.is_some(),
            catch: number(CATCH) == Some(1) && win_e.is_some() && number(KEEP) == Some(1),
            keep: number(KEEP) == Some(1),
            start: start.is_some() && !refused,
        },
        start_refused: start.is_some() && refused,
        path: first.or(bin).or(win_e).or(start),
        seen: number(SEEN),
        keys_off: win_e_is_off(registry),
        catch_fails: false,
    }
}

/// Whether a setting of Windows for this person switches Win+E off. This is only read.
fn win_e_is_off(registry: &dyn Registry) -> bool {
    let all = registry.value(NO_KEYS.0, NO_KEYS.1);
    let some = registry.value(NOT_THESE.0, NOT_THESE.1);
    all.and_then(|v| v.as_number()).is_some_and(|n| n != 0)
        || some
            .and_then(|v| v.as_text())
            .is_some_and(|t| t.contains(['e', 'E']))
}

/// The program that a command starts, if it names one by its whole path on a drive.
fn named(command: &str) -> Option<&str> {
    let path = match command.trim_start().strip_prefix('"') {
        Some(rest) => rest.split_once('"')?.0,
        None => {
            // Without quotation marks a space may be part of the path.
            let end = command.to_ascii_lowercase().find(".exe")? + 4;
            command.get(..end)?.trim_start()
        }
    };
    (is_path(path) && !path.starts_with('\\') && !path.contains('%')).then_some(path)
}

/// Whether a value that was there before leads to a program that is gone.
fn leads_nowhere(registry: &dyn Registry, key: &str, name: &str, value: &Value) -> bool {
    let text = |v: &Value| match v.kind {
        TEXT_TO_EXPAND => Value {
            kind: TEXT,
            ..v.clone()
        }
        .as_text(),
        _ => v.as_text(),
    };
    let is_gone = |v: &Value| {
        let command = text(v);
        let path = command.as_deref().and_then(named);
        path.is_some_and(|p| registry.is_gone(p))
    };
    if name == DELEGATE {
        // Empty, it only makes Windows follow the command beside it. Left alone it would keep Win+E from doing anything.
        let before = registry.value(BEFORE, &note_of(key, ""));
        let command = match before {
            Some(noted) => noted.unpacked(),
            None => registry.value(key, ""),
        };
        let empty = text(value).is_some_and(|t| t.is_empty());
        return empty && command.is_none_or(|c| is_gone(&c));
    }
    if key.ends_with(r"\shell") {
        // It says which entry is the usual one.
        let entry = text(value).map(|entry| format!(r"{key}\{entry}\command"));
        let command = entry.and_then(|key| registry.value(&key, ""));
        return command.is_some_and(|c| is_gone(&c));
    }
    is_gone(value)
}

fn note_of(key: &str, name: &str) -> String {
    format!("{key}|{name}")
}

/// The keys above a key that we may have to make, and itself, from the outside inwards.
fn keys_to(key: &str) -> impl Iterator<Item = &str> {
    let ends = key.match_indices('\\').map(|(i, _)| i);
    ends.chain([key.len()]).map(|end| &key[..end])
}

/// Empty values that are the same for everybody belong to whom the command of the entry belongs, which is here.
fn command_of(key: &str, name: &str) -> Option<String> {
    match name {
        DELEGATE => Some(key.into()),
        HIDDEN => Some(format!(r"{key}\command")),
        _ => None,
    }
}

fn put(registry: &mut dyn Registry, entry: &Entry) -> bool {
    let (key, name, value) = (&entry.key, entry.name, &entry.value);
    let note = note_of(key, name);
    let now = registry.value(key, name);
    let ours = registry.value(OURS, &note).and_then(|n| n.unpacked());
    let is_ours = now.is_some() && now == ours;
    if is_ours && ours.as_ref() == Some(value) {
        return true;
    }
    if !is_ours {
        // The same as we want can only be left over from us.
        // Only an empty DelegateExecute and the like are the same for everybody.
        let of_another = command_of(key, name).is_some_and(|command| {
            let before = registry.value(BEFORE, &note_of(&command, ""));
            before.is_some_and(|b| b.unpacked().is_some())
        });
        let before = now.as_ref().filter(|v| of_another || *v != value);
        if !registry.set(BEFORE, &note, &Value::noted(before)) {
            return false;
        }
        let new: Vec<String> = keys_to(key)
            .filter(|k| !registry.exists(k))
            .map(str::to_owned)
            .collect();
        let none = Value::noted(None);
        if !new.iter().all(|k| registry.set(MADE, k, &none)) {
            return false;
        }
    }
    registry.set(OURS, &note, &Value::noted(Some(value))) && registry.set(key, name, value)
}

fn put_back(registry: &mut dyn Registry, note: &str) -> bool {
    let Some((key, name)) = note.rsplit_once('|') else {
        return true;
    };
    let ours = registry.value(OURS, note).and_then(|n| n.unpacked());
    let now = registry.value(key, name);
    // An empty DelegateExecute is the same for everybody. If another program has put its command beside it, it needs it.
    // Our own command is given back after it, so it is still there now.
    let of_another = command_of(key, name).is_some_and(|command| {
        let beside = registry.value(&command, "");
        let ours = registry.value(OURS, &note_of(&command, ""));
        beside.is_some() && beside != ours.and_then(|c| c.unpacked())
    });
    if now.is_some() && now == ours && !of_another {
        let before = registry.value(BEFORE, note).and_then(|b| b.unpacked());
        let before = before.filter(|b| !leads_nowhere(registry, key, name, b));
        // Without a note about it, nothing was there.
        let done = match before {
            Some(before) => registry.set(key, name, &before),
            None => registry.remove(key, name),
        };
        if !done {
            return false;
        }
    }
    registry.remove(OURS, note);
    registry.remove(BEFORE, note);
    true
}

/// Makes everything as wanted. Stops at the first thing that does not work, in an order in which folders open
/// at any moment. Afterwards `state` says how it is.
pub fn apply(registry: &mut dyn Registry, program: &Program, on: Switches) -> bool {
    let done = change(registry, program, on);
    tidy(registry);
    done
}

fn change(registry: &mut dyn Registry, program: &Program, on: Switches) -> bool {
    let wanted = entries(program, on);
    let notes: Vec<String> = wanted.iter().map(|e| note_of(&e.key, e.name)).collect();
    // The other way round than they were set, so that nothing names what is gone already.
    let all = Switches::default().turn(Switch::Main, true);
    let all = entries(program, all.turn(Switch::Programs, true));
    let known = all.iter().rev().map(|e| note_of(&e.key, e.name));
    let there = registry.names(OURS);
    for note in known.filter(|n| there.contains(n) && !notes.contains(n)) {
        if !put_back(registry, &note) {
            return false;
        }
    }
    for entry in &wanted {
        if !put(registry, entry) {
            return false;
        }
    }
    for (name, on) in [(KEEP, on.keep), (CATCH, on.catch)] {
        if on {
            if !registry.set(NOTES, name, &Value::number(1)) {
                return false;
            }
        } else if registry.value(NOTES, name).is_some() {
            registry.remove(NOTES, name);
        }
    }
    if !on.win_e && registry.value(NOTES, SEEN).is_some() {
        registry.remove(NOTES, SEEN);
    }
    true
}

/// Removes the keys that we made, as far as they are empty.
fn tidy(registry: &mut dyn Registry) {
    let mut made = registry.names(MADE);
    made.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let nothing_left = registry.names(OURS).is_empty();
    if nothing_left {
        // Left over from something that was interrupted.
        for note in registry.names(BEFORE) {
            registry.remove(BEFORE, &note);
        }
    }
    for key in made {
        if registry.exists(&key) {
            registry.remove_empty(&key);
        }
        // Someone else may use it by now.
        if nothing_left || !registry.exists(&key) {
            registry.remove(MADE, &key);
        }
    }
    for key in [BEFORE, OURS, MADE, NOTES] {
        if registry.exists(key) {
            registry.remove_empty(key);
        }
    }
}

/// What the entry for Win+E leads to, in few words and without any path, for a note about something that failed.
pub fn win_e_leads_to(registry: &dyn Registry, program: &str) -> &'static str {
    let command = registry.value(WIN_E, "").and_then(|v| v.as_text());
    let Some(command) = command else {
        return match registry.value(WIN_E, DELEGATE) {
            Some(_) => "nothing, but says who does it",
            None if registry.exists(WIN_E) => "nothing, its key is empty",
            None => "nothing of this person",
        };
    };
    match named(&command) {
        None => "something else",
        Some(path) if registry.is_gone(path) => "a program that is gone",
        Some(path) if same(path, program) => "the installed one",
        Some(_) if started(&command, FOR_WIN_E).is_some() => "another copy",
        Some(_) => "another program",
    }
}

/// Call at each start. Writes the entries again if they name a program that is gone, or in another language.
/// Another copy of the program that is still there keeps them.
pub fn correct(
    registry: &mut dyn Registry,
    program: &Program,
    is_there: &dyn Fn(&str) -> bool,
) -> bool {
    if registry.names(OURS).is_empty() {
        return true;
    }
    let mut now = state(registry);
    let Some(path) = &now.path else { return true };
    if !same(path, &program.path) && is_there(path) {
        return true;
    }
    // What the person switched off in Windows is not taken out.
    now.on.start |= now.start_refused;
    apply(registry, program, now.on)
}

/// Whether two paths name the same program.
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Win+E started this program, so this version of Windows follows the entry.
pub fn win_e_seen(registry: &mut dyn Registry, windows: u32) {
    let now = state(registry);
    if now.on.win_e && now.seen != Some(windows) {
        registry.set(NOTES, SEEN, &Value::number(windows));
    }
}

/// The folder that Windows names. It puts it between quotation marks, and a drive ends with a backslash, which
/// makes the last of them part of the name.
pub fn folder_named(argument: &str) -> String {
    match argument.strip_suffix('"') {
        Some(start) => format!("{start}\\"),
        None => argument.into(),
    }
}

/// Whether this is a path of a folder, and not a name that only Windows Explorer understands.
pub fn is_path(name: &str) -> bool {
    let b = name.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\";
    drive || (name.starts_with(r"\\") && !name.starts_with(r"\\::"))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// A registry in memory. After so many changes, it refuses all others.
    #[derive(Clone, Default, Debug, PartialEq)]
    pub struct Fake {
        keys: BTreeSet<String>,
        values: BTreeMap<(String, String), Value>,
        pub left: Option<usize>,
        pub gone: Vec<String>,
    }

    impl Fake {
        fn may(&mut self) -> bool {
            match &mut self.left {
                Some(0) => false,
                Some(n) => {
                    *n -= 1;
                    true
                }
                None => true,
            }
        }

        fn new() -> Fake {
            Fake {
                keys: ["Software".into()].into(),
                ..Default::default()
            }
        }

        /// Like a Windows on which someone has worked already.
        pub fn used() -> Fake {
            let mut r = Fake::new();
            let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
            r.set(run, "Other", &Value::text("other.exe"));
            r.set(
                r"Software\Classes\Directory\shell\other\command",
                "",
                &Value::text("other"),
            );
            r.set(
                r"Software\Classes\Directory\shell",
                "",
                &Value::text("other"),
            );
            r
        }

        fn text(&self, key: &str) -> Option<String> {
            self.value(key, "")?.as_text()
        }
    }

    impl Registry for Fake {
        fn value(&self, key: &str, name: &str) -> Option<Value> {
            self.values.get(&(key.into(), name.into())).cloned()
        }
        fn set(&mut self, key: &str, name: &str, value: &Value) -> bool {
            if !self.may() {
                return false;
            }
            self.keys.extend(keys_to(key).map(str::to_owned));
            self.values.insert((key.into(), name.into()), value.clone());
            true
        }
        fn remove(&mut self, key: &str, name: &str) -> bool {
            self.may() && self.values.remove(&(key.into(), name.into())).is_some()
        }
        fn exists(&self, key: &str) -> bool {
            self.keys.contains(key)
        }
        fn remove_empty(&mut self, key: &str) -> bool {
            let below = format!("{key}\\");
            let used = self.values.keys().any(|(k, _)| k == key)
                || self.keys.iter().any(|k| k.starts_with(&below));
            !used && self.may() && self.keys.remove(key)
        }
        fn names(&self, key: &str) -> Vec<String> {
            let here = self.values.keys().filter(|(k, _)| k == key);
            here.map(|(_, n)| n.clone()).collect()
        }
        fn is_gone(&self, path: &str) -> bool {
            self.gone.iter().any(|g| same(g, path))
        }
    }

    fn program(path: &str) -> Program {
        Program {
            path: path.into(),
            title: "Open".into(),
        }
    }

    const SHELL: &str = r"Software\Classes\Directory\shell";
    const HERE: &str = r"C:\Comet\comet.exe";

    fn all() -> Switches {
        Switches::default().turn(Switch::Main, true)
    }

    #[test]
    fn switches_bring_what_they_need_and_take_what_needs_them() {
        let none = Switches::default();
        for (one, other) in [
            (Switch::Folders, Switch::Menu),
            (Switch::WinE, Switch::Menu),
            (Switch::Start, Switch::Keep),
        ] {
            let on = none.turn(one, true);
            assert!(on.is_on(one) && on.is_on(other));
            assert_eq!(on.turn(other, false), none);
            assert!(on.turn(one, false).is_on(other));
        }
        assert!(all().is_on(Switch::Main));
        assert!(!all().turn(Switch::Start, false).is_on(Switch::Main));
        assert_eq!(all().turn(Switch::Main, false), none);
        assert!(!none.turn(Switch::Keep, true).names_program());
        let less = all().turn(Switch::Folders, false);
        assert_eq!(all().differs(less), Some(Switch::Folders));
        assert_eq!(all().differs(all()), None);
    }

    #[test]
    fn catching_needs_two_others_and_is_never_switched_on_with_them() {
        assert!(!all().is_on(Switch::Catch));
        assert!(all().is_on(Switch::Main));
        for on in [
            Switches::default(),
            all().turn(Switch::Keep, false),
            all().turn(Switch::WinE, false),
        ] {
            assert_eq!(on.turn(Switch::Catch, true), on);
        }
        let catches = all().turn(Switch::Catch, true);
        assert!(catches.is_on(Switch::Catch) && catches.is_on(Switch::Main));
        assert_eq!(catches.turn(Switch::Main, true), catches);
        for one in [Switch::Main, Switch::Menu, Switch::WinE, Switch::Keep] {
            assert!(!catches.turn(one, false).catch, "{one:?}");
        }
        let start = Fake::used();
        let mut r = start.clone();
        assert!(apply(&mut r, &program(HERE), catches));
        assert_eq!(state(&r).on, catches);
        assert_eq!(all().differs(catches), Some(Switch::Catch));
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r, start);
    }

    #[test]
    fn everything_is_put_back() {
        for start in [Fake::new(), Fake::used()] {
            for one in [
                Switch::Main,
                Switch::Menu,
                Switch::Folders,
                Switch::Programs,
                Switch::Bin,
                Switch::WinE,
                Switch::Keep,
                Switch::Start,
            ] {
                let mut r = start.clone();
                let on = Switches::default().turn(one, true);
                assert!(apply(&mut r, &program(HERE), on));
                assert_eq!(state(&r).on, on);
                // Twice changes nothing more.
                let once = r.clone();
                assert!(apply(&mut r, &program(HERE), on));
                assert_eq!(r, once);
                assert!(apply(&mut r, &program(HERE), Switches::default()));
                assert_eq!(r, start, "{one:?}");
            }
        }
    }

    #[test]
    fn one_after_the_other_is_put_back_as_well() {
        let start = Fake::used();
        let mut r = start.clone();
        let mut on = Switches::default();
        for (one, how) in [
            (Switch::Folders, true),
            (Switch::Start, true),
            (Switch::Bin, true),
            (Switch::WinE, true),
            (Switch::Folders, false),
            (Switch::Folders, true),
            (Switch::Keep, false),
            (Switch::Menu, false),
            (Switch::Bin, false),
        ] {
            on = on.turn(one, how);
            assert!(apply(&mut r, &program(HERE), on));
            assert_eq!(state(&r).on, on);
        }
        assert_eq!(r, start);
    }

    #[test]
    fn folders_that_programs_ask_for_are_a_choice_of_their_own() {
        let none = Switches::default();
        assert!(!all().programs && !none.turn(Switch::Folders, true).programs);
        let on = none.turn(Switch::Programs, true);
        assert!(on.menu && on.folders && !on.bin);
        for one in [Switch::Folders, Switch::Menu, Switch::Main] {
            assert!(!on.turn(one, false).programs, "{one:?}");
        }
        // The main one leaves it as it is, and counts as on without it.
        assert!(on.turn(Switch::Main, true).programs);
        assert!(all().is_on(Switch::Main));
        assert_eq!(
            all().differs(on.turn(Switch::Main, true)),
            Some(Switch::Programs)
        );
        let start = Fake::used();
        let mut r = start.clone();
        for on in [all(), on, all().turn(Switch::Programs, true), all()] {
            assert!(apply(&mut r, &program(HERE), on));
            assert_eq!(state(&r).on, on);
            for verb in ASKED_FOR {
                let key = format!(r"{SHELL}\{verb}\command");
                assert_eq!(r.exists(&key), on.programs);
            }
            let explore = format!(r"{SHELL}\explore");
            assert_eq!(r.value(&explore, HIDDEN).is_some(), on.programs);
        }
        assert!(apply(&mut r, &program(HERE), none));
        assert_eq!(r, start);
    }

    #[test]
    fn who_was_asked_for_folders_before_is_again() {
        let mut start = Fake::used();
        let other = r"C:\Other\other.exe";
        for verb in ASKED_FOR {
            let entry = format!(r"{SHELL}\{verb}");
            start.set(&format!(r"{entry}\command"), "", &Value::text(other));
            start.set(&format!(r"{entry}\command"), DELEGATE, &Value::text(""));
            start.set(&entry, HIDDEN, &Value::text(""));
        }
        let on = all().turn(Switch::Programs, true);
        let mut full = start.clone();
        assert!(apply(&mut full, &program(HERE), on));
        assert_eq!(state(&full).on, on);
        for (from, to) in [(&start, on), (&full, Switches::default())] {
            for left in 0..250 {
                let mut r = from.clone();
                r.left = Some(left);
                apply(&mut r, &program(HERE), to);
                // Whoever it is, somebody answers.
                for verb in ASKED_FOR {
                    let key = format!(r"{SHELL}\{verb}\command");
                    assert!(r.text(&key).is_some(), "{verb} after {left}");
                }
                r.left = None;
                assert!(apply(&mut r, &program(HERE), Switches::default()));
                assert_eq!(r, start, "after {left} changes");
            }
        }
        // One who came after us keeps all of it.
        let key = format!(r"{SHELL}\explore\command");
        full.set(&key, "", &Value::text("third"));
        assert!(!state(&full).on.programs);
        assert!(apply(&mut full, &program(HERE), Switches::default()));
        assert_eq!(full.text(&key).as_deref(), Some("third"));
        assert!(full.value(&key, DELEGATE).is_some());
        assert!(full.value(&format!(r"{SHELL}\explore"), HIDDEN).is_some());
    }

    #[test]
    fn the_bin_is_new_for_whom_had_everything_before() {
        let before = all().turn(Switch::Bin, false);
        assert!(before.lacks_bin() && !before.is_on(Switch::Main));
        assert!(!all().lacks_bin() && !Switches::default().lacks_bin());
        assert_eq!(before.turn(Switch::Main, true), all());
        // Written by a version that did not know it, and then added.
        let start = Fake::used();
        let mut r = start.clone();
        assert!(apply(&mut r, &program(HERE), before));
        assert!(!r.exists(THE_BIN));
        assert!(correct(&mut r, &program(HERE), &|_| true));
        assert!(!r.exists(THE_BIN));
        assert!(apply(&mut r, &program(HERE), all()));
        assert_eq!(state(&r).on, all());
        let shell = format!(r"{THE_BIN}\shell");
        assert_eq!(r.text(&shell).as_deref(), Some(VERB));
        // "Open" of Windows is not touched, and so still leads to its own window.
        assert!(!r.exists(&format!(r"{shell}\open")));
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r, start);
    }

    #[test]
    fn the_bin_is_given_back_to_whom_had_it() {
        let shell = format!(r"{THE_BIN}\shell");
        let gone = r"C:\Other\other.exe";
        let mut start = Fake::new();
        start.set(&shell, "", &Value::text("other"));
        start.set(&format!(r"{shell}\other\command"), "", &Value::text(gone));
        let mut on = start.clone();
        let only = Switches::default().turn(Switch::Bin, true);
        assert!(apply(&mut on, &program(HERE), only));
        assert_eq!(state(&on).on, only);
        assert_eq!(state(&on).path.as_deref(), Some(HERE));
        for left in 0..60 {
            let mut r = on.clone();
            r.left = Some(left);
            apply(&mut r, &program(HERE), Switches::default());
            // At any moment the usual entry is one that is there.
            let usual = r.text(&shell).expect("there is a usual entry");
            assert!(r.text(&format!(r"{shell}\{usual}\command")).is_some());
            r.left = None;
            assert!(apply(&mut r, &program(HERE), Switches::default()));
            assert_eq!(r, start, "after {left} changes");
        }
        // With the other program gone, Windows opens its own window.
        on.gone = vec![gone.into()];
        assert!(apply(&mut on, &program(HERE), Switches::default()));
        assert_eq!(on.text(&shell), None);
    }

    #[test]
    fn what_others_set_since_then_stays() {
        let mut r = Fake::used();
        assert!(apply(&mut r, &program(HERE), all()));
        r.set(SHELL, "", &Value::text("third"));
        r.set(
            r"Software\Classes\Drive\shell\third",
            "",
            &Value::text("Third"),
        );
        assert!(!state(&r).on.folders);
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r.text(SHELL).as_deref(), Some("third"));
        assert!(r.exists(r"Software\Classes\Drive\shell\third"));
        assert!(!r.exists(r"Software\Classes\Drive\shell\comet"));
        assert!(!r.exists(NOTES));
        // Switched on again, that is what comes back.
        assert!(apply(&mut r, &program(HERE), all()));
        assert!(state(&r).on.folders);
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r.text(SHELL).as_deref(), Some("third"));
    }

    #[test]
    fn commands_name_a_program_only_without_doubt() {
        for (command, path) in [
            (r#""C:\A b\x.exe" --win-e"#, Some(r"C:\A b\x.exe")),
            (r"C:\A b\x.EXE %1", Some(r"C:\A b\x.EXE")),
            (r"C:\x.exe", Some(r"C:\x.exe")),
            (r"%SystemRoot%\explorer.exe", None),
            (r"C:\%X%\explorer.exe", None),
            ("explorer.exe /e", None),
            (r"\\server\x.exe", None),
            (r#""C:\x.exe"#, None),
            ("è", None),
            ("", None),
        ] {
            assert_eq!(named(command), path, "{command}");
        }
    }

    #[test]
    fn a_program_that_is_gone_is_not_put_back() {
        // Another program stood in for Explorer before, everywhere that we do.
        let gone = r"C:\Other\other.exe";
        let entry = |key: &str| format!(r"{key}\shell\other\command");
        let mut start = Fake::new();
        start.set(WIN_E, "", &Value::text(&format!("\"{gone}\"")));
        start.set(WIN_E, DELEGATE, &Value::text(""));
        for kind in KINDS {
            let mut command = Value::text(&format!("{gone} %1"));
            command.kind = TEXT_TO_EXPAND;
            start.set(&entry(kind), "", &command);
            start.set(&format!(r"{kind}\shell"), "", &Value::text("other"));
        }
        start.set(RUN, RUN_NAME, &Value::text(gone));
        let mut r = start.clone();
        assert!(apply(&mut r, &program(HERE), all()));
        let on = r.clone();
        // Still there, it comes back.
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r, start);
        // Gone, nothing of it does that would keep Windows' own from opening, also when it stops anywhere.
        for left in 0..200 {
            let mut r = on.clone();
            r.gone = vec![gone.to_uppercase()];
            r.left = Some(left);
            let whole = apply(&mut r, &program(HERE), Switches::default());
            r.left = None;
            assert!(apply(&mut r, &program(HERE), Switches::default()));
            assert!(whole || left < 199);
            for (key, name) in [(WIN_E, ""), (WIN_E, DELEGATE), (RUN, RUN_NAME)] {
                assert_eq!(r.value(key, name), None, "{key} {name} after {left}");
            }
            for kind in KINDS {
                assert_eq!(r.value(&format!(r"{kind}\shell"), ""), None);
                // What was never ours stays.
                assert!(r.value(&entry(kind), "").is_some());
            }
            assert!(!r.exists(NOTES));
        }
        // An empty DelegateExecute with no command beside it helps nobody.
        let mut r = Fake::new();
        r.set(WIN_E, DELEGATE, &Value::text(""));
        assert!(apply(&mut r, &program(HERE), all()));
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r.value(WIN_E, DELEGATE), None);
        // One that names something is not ours to judge.
        let delegate = Value::text("{11dbb47c-a525-400b-9e80-a54615a090c0}");
        r.set(WIN_E, DELEGATE, &delegate);
        assert!(apply(&mut r, &program(HERE), all()));
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r.value(WIN_E, DELEGATE), Some(delegate));
    }

    #[test]
    fn another_program_that_took_win_e_keeps_all_of_its_entry() {
        for on in [all(), all().turn(Switch::Catch, true)] {
            let mut r = Fake::new();
            assert!(apply(&mut r, &program(HERE), on));
            let other = Value::text(r#""D:\other.exe" -e"#);
            r.set(WIN_E, "", &other);
            r.set(WIN_E, DELEGATE, &Value::text(""));
            let same = |r: &Fake| {
                assert_eq!(r.value(WIN_E, ""), Some(other.clone()));
                assert_eq!(r.value(WIN_E, DELEGATE), Some(Value::text("")));
            };
            assert!(correct(&mut r, &program(HERE), &|_| true));
            same(&r);
            assert!(!state(&r).on.win_e && !state(&r).on.catch);
            assert_eq!(r.value(NOTES, CATCH), None);
            assert!(apply(&mut r, &program(HERE), Switches::default()));
            same(&r);
            assert!(!r.exists(NOTES));
        }
    }

    #[test]
    fn a_note_says_what_win_e_leads_to() {
        let mut r = Fake::new();
        let is = |r: &Fake, what| assert_eq!(win_e_leads_to(r, HERE), what);
        is(&r, "nothing of this person");
        r.set(WIN_E, DELEGATE, &Value::text(""));
        is(&r, "nothing, but says who does it");
        r.remove(WIN_E, DELEGATE);
        is(&r, "nothing, its key is empty");
        for (command, what) in [
            (format!("\"{HERE}\" --win-e"), "the installed one"),
            (r#""D:\comet.exe" --win-e"#.into(), "another copy"),
            (r#""D:\other.exe" -e"#.into(), "another program"),
            ("other.exe".into(), "something else"),
        ] {
            r.set(WIN_E, "", &Value::text(&command));
            is(&r, what);
        }
        r.set(WIN_E, "", &Value::text(HERE));
        r.gone = vec![HERE.into()];
        is(&r, "a program that is gone");
    }

    #[test]
    fn folders_open_whenever_it_stops() {
        let start = Fake::used();
        let mut on = start.clone();
        assert!(apply(&mut on, &program(HERE), all()));
        let opens = |r: &Fake| match r.text(SHELL).as_deref() {
            Some(VERB) => r
                .text(r"Software\Classes\Directory\shell\comet\command")
                .is_some(),
            other => other == Some("other"),
        };
        for (from, to) in [(&start, all()), (&on, Switches::default())] {
            for left in 0..200 {
                let mut r = from.clone();
                r.left = Some(left);
                let whole = apply(&mut r, &program(HERE), to);
                assert!(opens(&r), "after {left} changes");
                // And from there everything can still be put back.
                r.left = None;
                assert!(apply(&mut r, &program(HERE), Switches::default()));
                assert_eq!(r, start, "after {left} changes, {whole}");
            }
        }
    }

    #[test]
    fn a_moved_program_is_found_again() {
        let start = Fake::used();
        let mut r = start.clone();
        assert!(correct(&mut r, &program(HERE), &|_| false));
        assert_eq!(r, start);
        assert!(apply(&mut r, &program(HERE), all()));
        let before = r.clone();
        let there = r"D:\New\comet.exe";
        // Another copy that is still there keeps the entries.
        assert!(correct(&mut r, &program(there), &|_| true));
        assert_eq!(r, before);
        assert!(correct(&mut r, &program(there), &|_| false));
        assert_eq!(state(&r).path.as_deref(), Some(there));
        assert_eq!(state(&r).on, all());
        assert!(apply(&mut r, &program(there), Switches::default()));
        assert_eq!(r, start);
    }

    #[test]
    fn what_windows_was_told_not_to_start_is_not_on() {
        let mut r = Fake::new();
        assert!(apply(&mut r, &program(HERE), all()));
        let off = Value {
            kind: BINARY,
            data: vec![3, 0, 0, 0],
        };
        r.set(APPROVED, RUN_NAME, &off);
        let now = state(&r);
        assert!(!now.on.start && now.start_refused);
        // Moving the program does not take the entry out.
        assert!(correct(&mut r, &program(r"D:\comet.exe"), &|_| false));
        assert!(state(&r).start_refused);
    }

    #[test]
    fn win_e_is_known_to_work_once_it_was_seen() {
        let mut r = Fake::new();
        win_e_seen(&mut r, 26100);
        assert_eq!(r, Fake::new());
        assert!(apply(&mut r, &program(HERE), all()));
        assert_eq!(state(&r).seen, None);
        win_e_seen(&mut r, 26100);
        assert_eq!(state(&r).seen, Some(26100));
        assert!(apply(&mut r, &program(HERE), Switches::default()));
        assert_eq!(r, Fake::new());
    }

    #[test]
    fn it_is_known_when_windows_has_the_key_off() {
        let mut r = Fake::new();
        assert!(!state(&r).keys_off);
        for (at, off, on) in [
            (NO_KEYS, Value::number(1), Value::number(0)),
            (NOT_THESE, Value::text("RE"), Value::text("RX")),
        ] {
            r.set(at.0, at.1, &on);
            assert!(!state(&r).keys_off);
            r.set(at.0, at.1, &off);
            assert!(state(&r).keys_off);
            r.remove(at.0, at.1);
        }
    }

    #[test]
    fn names_from_windows_are_understood() {
        assert_eq!(folder_named("C:\""), r"C:\");
        assert_eq!(folder_named(r"C:\A b"), r"C:\A b");
        for path in [r"C:\", r"d:\x", r"\\server\share"] {
            assert!(is_path(path));
        }
        for other in ["::{26EE0668}", "shell:Downloads", "C:", "", "x"] {
            assert!(!is_path(other));
        }
    }
}
