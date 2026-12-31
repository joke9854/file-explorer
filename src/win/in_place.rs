//! Being used in place of Windows Explorer: the registry of this person, and the page about it in the settings.
//! What is written there and how it is put back is decided in `in_place.rs` in the folder above. Nothing else in the
//! program may write to the registry (`tests/safety.rs`).

use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
    SHChangeNotify,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::{App, News, waiting, with_app};
use file_explorer::in_place::{
    Program, Registry, State, Switch, Switches, Value, apply, correct, same, state, win_e_seen,
};
use file_explorer::settings::{Control, Row, What};
use file_explorer::words::settings::*;
use file_explorer::words::{self, Text};

/// Asks the window for the settings to put the question.
pub const ASK: u32 = WM_APP + 1;

/// Tests name a key below which everything is done, instead of the real places.
const INSTEAD: &str = "FILE_EXPLORER_TEST_REGISTRY";

#[derive(Default)]
pub struct InPlace {
    state: State,
    /// A worker is changing something.
    busy: bool,
    /// What Windows did not take the last time.
    refused: Option<Switch>,
    /// What waits for the answer to the question.
    wanted: Option<Switches>,
}

/// The part of the registry that belongs to this person.
struct Real {
    instead: Option<String>,
}

impl Real {
    fn new() -> Real {
        let instead = std::env::var(INSTEAD).ok().filter(|k| !k.is_empty());
        Real { instead }
    }

    fn at(&self, key: &str) -> HSTRING {
        match (&self.instead, key.strip_prefix("Software")) {
            (Some(instead), Some(rest)) => HSTRING::from(format!("{instead}{rest}")),
            _ => HSTRING::from(key),
        }
    }

    /// Does something with a key that is there.
    fn with<T>(
        &self,
        key: &str,
        rights: REG_SAM_FLAGS,
        what: impl FnOnce(HKEY) -> Option<T>,
    ) -> Option<T> {
        let mut open = HKEY::default();
        unsafe {
            let key = self.at(key);
            RegOpenKeyExW(HKEY_CURRENT_USER, &key, None, rights, &mut open)
                .ok()
                .ok()?;
            let out = what(open);
            let _ = RegCloseKey(open);
            out
        }
    }
}

impl Registry for Real {
    fn value(&self, key: &str, name: &str) -> Option<Value> {
        let name = HSTRING::from(name);
        self.with(key, KEY_QUERY_VALUE, |key| unsafe {
            let (mut kind, mut size) = (REG_VALUE_TYPE::default(), 0);
            RegQueryValueExW(key, &name, None, Some(&mut kind), None, Some(&mut size))
                .ok()
                .ok()?;
            let mut data = vec![0u8; size as usize];
            RegQueryValueExW(
                key,
                &name,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
            data.truncate(size as usize);
            Some(Value { kind: kind.0, data })
        })
    }

    fn set(&mut self, key: &str, name: &str, value: &Value) -> bool {
        let mut open = HKEY::default();
        unsafe {
            let made = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &self.at(key),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut open,
                None,
            );
            if made != ERROR_SUCCESS {
                return false;
            }
            let kind = REG_VALUE_TYPE(value.kind);
            // Windows refuses the address of a list with nothing in it.
            let data = Some(value.data.as_slice()).filter(|d| !d.is_empty());
            let set = RegSetValueExW(open, &HSTRING::from(name), None, kind, data);
            let _ = RegCloseKey(open);
            set == ERROR_SUCCESS
        }
    }

    fn remove(&mut self, key: &str, name: &str) -> bool {
        let name = HSTRING::from(name);
        self.with(key, KEY_SET_VALUE, |key| unsafe {
            RegDeleteValueW(key, &name).ok().ok()
        })
        .is_some()
    }

    fn exists(&self, key: &str) -> bool {
        self.with(key, KEY_QUERY_VALUE, |_| Some(())).is_some()
    }

    fn remove_empty(&mut self, key: &str) -> bool {
        let empty = self.with(key, KEY_QUERY_VALUE, |key| unsafe {
            let (mut keys, mut values) = (0, 0);
            RegQueryInfoKeyW(
                key,
                None,
                None,
                None,
                Some(&mut keys),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            )
            .ok()
            .ok()?;
            (keys == 0 && values == 0).then_some(())
        });
        // Windows refuses this for a key with others in it.
        empty.is_some()
            && unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &self.at(key)) } == ERROR_SUCCESS
    }

    fn names(&self, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.with(key, KEY_QUERY_VALUE, |key| unsafe {
            for i in 0.. {
                let mut name = [0u16; 1024];
                let mut len = name.len() as u32;
                let to = PWSTR(name.as_mut_ptr());
                let next = RegEnumValueW(key, i, Some(to), &mut len, None, None, None, None);
                if next != ERROR_SUCCESS {
                    break;
                }
                out.push(String::from_utf16_lossy(&name[..len as usize]));
            }
            Some(())
        });
        out
    }

    fn is_gone(&self, path: &str) -> bool {
        gone(Path::new(path))
    }
}

/// Whether nothing is there any more. A drive that is not connected says nothing about it.
pub fn gone(path: &Path) -> bool {
    let drive = path.ancestors().last();
    matches!(path.try_exists(), Ok(false)) && drive.is_some_and(|d| d.exists())
}

/// For installing and removing.
pub fn registry() -> impl Registry {
    Real::new()
}

/// What the entries say about a program in this place.
pub fn program_at(path: &Path) -> Program {
    Program {
        path: path.to_string_lossy().into(),
        title: ENTRY_TITLE.now().into(),
    }
}

fn this_program() -> Option<Program> {
    let path = std::env::current_exe().ok()?;
    path.to_str().map(|p| program_at(Path::new(p)))
}

/// Windows Explorer reads the entries again.
pub fn tell_windows() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Which program Windows itself says opens folders and drives.
fn opens(kind: PCWSTR) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let to = Some(PWSTR(path.as_mut_ptr()));
    let asked = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            kind,
            PCWSTR::null(),
            to,
            &mut len,
        )
    };
    let end = path.iter().position(|&c| c == 0)?;
    (asked.is_ok()).then(|| String::from_utf16_lossy(&path[..end]))
}

/// How things are. What only we say, but Windows does not follow, is not on.
fn now(registry: &Real) -> State {
    let mut now = state(registry);
    if now.on.folders && registry.instead.is_none() {
        let ours = |kind| {
            let opens = opens(kind);
            now.path
                .as_ref()
                .zip(opens)
                .is_some_and(|(a, b)| same(a, &b))
        };
        now.on.folders = ours(w!("Directory")) && ours(w!("Drive"));
    }
    // Always asked, because it also stops then if another program has got Win+E in the meantime.
    let catches = waiting::catches();
    now.catch_fails = now.on.catch && catches == Some(false);
    now
}

/// Whether the program that waits shall catch Win+E.
pub fn shall_catch() -> bool {
    state(&Real::new()).on.catch
}

/// For the version of Windows that Win+E was seen with.
fn windows() -> u32 {
    super::look::windows_build()
}

/// At each start, after the window can be seen: sets the entries right if the program was moved, and brings the
/// icon beside the clock back.
pub fn at_start(by_win_e: bool, settings: Option<std::path::PathBuf>) {
    std::thread::spawn(move || {
        let mut registry = Real::new();
        if let Some(program) = this_program() {
            correct(&mut registry, &program, &|path| Path::new(path).exists());
        }
        if by_win_e {
            win_e_seen(&mut registry, windows());
        }
        if state(&registry).on.keep {
            waiting::start(settings.as_deref());
            // Another program may have got Win+E since. Then it is not caught any more either.
            waiting::follow();
        }
    });
}

impl App {
    /// Finds out how the switches are, for the settings.
    pub fn ask_in_place(&self) {
        let post = self.post.clone();
        std::thread::spawn(move || {
            post.send(News::InPlace(now(&Real::new()), None));
        });
    }

    /// A worker asked Windows, and maybe changed something before, which was `wanted`.
    pub fn in_place_is(&mut self, state: State, wanted: Option<Switches>) {
        self.in_place.state = state;
        if let Some(wanted) = wanted {
            self.in_place.busy = false;
            let state = &self.in_place.state;
            let mut now = state.on;
            now.start |= state.start_refused;
            // Said at the switch that it is about.
            self.in_place.refused = now.differs(wanted);
        }
        self.settings_changed();
    }

    pub fn in_place_rows(&self) -> Vec<Row> {
        let (state, refused) = (&self.in_place.state, self.in_place.refused);
        let row = |switch, title: Text, text: Option<Text>| Row {
            what: What::InPlace(switch),
            head: String::new(),
            title: title.now().into(),
            text: if refused == Some(switch) {
                NOT_TAKEN.now().into()
            } else {
                text.map_or(String::new(), |t| t.now().into())
            },
            control: Control::Switch(state.on.is_on(switch)),
        };
        let headed = |head: Text, row: Row| Row {
            head: head.now().into(),
            ..row
        };
        let mut main = row(Switch::Main, MAIN, Some(MAIN_WHY));
        let mut rows = Vec::new();
        if let Some(path) = &state.path {
            if self.is_this_program(path) {
                if refused != Some(Switch::Main) {
                    main.text += " ";
                    main.text += &STARTED_FROM.with(folder_of(path));
                }
            } else {
                rows.push(Row {
                    what: What::ThisCopy,
                    head: String::new(),
                    title: OTHER_COPY.now().into(),
                    text: path.clone(),
                    control: Control::Button {
                        word: USE_THIS.now().into(),
                        usable: true,
                    },
                });
            }
        }
        rows.insert(0, main);
        let seen = state.seen == Some(windows());
        rows.extend([
            headed(OPENING, row(Switch::Menu, ENTRY, Some(ENTRY_WHY))),
            row(Switch::Folders, FOLDERS_HERE, Some(FOLDERS_HERE_WHY)),
            row(
                Switch::WinE,
                WIN_E,
                Some(match (state.on.win_e, state.keys_off) {
                    (true, true) => WIN_E_OFF,
                    // If it is caught, nobody asks Windows any more.
                    (true, false) if !seen && !state.on.catch => WIN_E_TRY,
                    _ => WIN_E_WHY,
                }),
            ),
            Row {
                control: match state.on.can_catch() {
                    true => Control::Switch(state.on.catch),
                    false => Control::NoSwitch,
                },
                ..row(
                    Switch::Catch,
                    CATCH,
                    Some(match (state.on.can_catch(), state.catch_fails) {
                        (false, _) => CATCH_NEEDS,
                        (_, true) => CATCH_FAILS,
                        _ => CATCH_WHY,
                    }),
                )
            },
            headed(BACKGROUND, row(Switch::Keep, KEEP, Some(KEEP_WHY))),
            row(
                Switch::Start,
                AT_LOGIN,
                state.start_refused.then_some(AT_LOGIN_OFF),
            ),
        ]);
        rows
    }

    fn is_this_program(&self, path: &str) -> bool {
        this_program().is_some_and(|p| same(&p.path, path))
    }

    /// The switch was used. Before Windows is told where the program is, the person is asked.
    pub fn switch_in_place(&mut self, switch: Switch) {
        if self.in_place.busy {
            return;
        }
        let state = &self.in_place.state;
        let mut before = state.on;
        // The entry is there, and only Windows can be told to follow it again.
        before.start |= state.start_refused;
        let wanted = before.turn(switch, !state.on.is_on(switch));
        self.in_place.refused = None;
        let first = state.path.is_none() && wanted.names_program();
        if first && let Some(settings) = &self.settings {
            self.in_place.wanted = Some(wanted);
            let _ = unsafe { PostMessageW(Some(settings.hwnd), ASK, WPARAM(0), LPARAM(0)) };
        } else {
            self.set_in_place(wanted);
        }
    }

    /// The entries shall name this copy of the program.
    pub fn use_this_copy(&mut self) {
        let state = &self.in_place.state;
        let mut on = state.on;
        on.start |= state.start_refused;
        if !self.in_place.busy {
            self.set_in_place(on);
        }
    }

    fn set_in_place(&mut self, on: Switches) {
        let Some(program) = this_program() else {
            self.in_place.refused = Some(Switch::Main);
            return self.settings_changed();
        };
        self.in_place.busy = true;
        let post = self.post.clone();
        let settings = self.other_settings.clone();
        std::thread::spawn(move || {
            let mut registry = Real::new();
            apply(&mut registry, &program, on);
            tell_windows();
            let mut now = now(&registry);
            if on.folders && !now.on.folders && state(&registry).on.folders {
                // It is written there, but Windows opens folders with something else. Then it is not left there.
                apply(&mut registry, &program, on.turn(Switch::Folders, false));
                now = self::now(&registry);
            }
            if now.on.keep {
                waiting::start(settings.as_deref());
                waiting::follow();
                now = self::now(&registry);
            } else {
                waiting::stop();
            }
            post.send(News::InPlace(now, Some(on)));
        });
    }
}

fn folder_of(path: &str) -> String {
    let folder = Path::new(path).parent();
    folder.map_or(String::new(), |f| f.display().to_string())
}

/// Puts the question and does what was wanted after a clear yes. The app must not be in use, since the box
/// lets messages through while it is open.
pub fn answer(settings: HWND) {
    let wanted = with_app(|app| app.in_place.wanted.take()).flatten();
    let (Some(on), Some(program)) = (wanted, this_program()) else {
        return;
    };
    let text = HSTRING::from(MAY_NAME.with(folder_of(&program.path)));
    let title = HSTRING::from(words::NAME);
    let yes = unsafe {
        MessageBoxW(Some(settings), &text, &title, MB_OKCANCEL | MB_ICONQUESTION) == IDOK
    };
    if yes {
        with_app(|app| app.set_in_place(on));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything below one key, as text that can be compared.
    fn all(key: &str) -> Vec<String> {
        let output = std::process::Command::new("reg")
            .args(["query", &format!(r"HKCU\{key}"), "/s"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn the_registry_is_put_back_exactly() {
        let base = format!("Software\\CometTest-{}", std::process::id());
        let mut r = Real {
            instead: Some(base.clone()),
        };
        // What another program has there, in kinds of values that we do not use ourselves.
        let shell = r"Software\Classes\Directory\shell";
        let strange = Value {
            kind: REG_EXPAND_SZ.0,
            data: "%x%\0".encode_utf16().flat_map(u16::to_le_bytes).collect(),
        };
        assert!(r.set(shell, "", &strange));
        assert!(r.set(
            &format!(r"{shell}\other\command"),
            "",
            &Value::text("other")
        ));
        let odd = Value {
            kind: REG_BINARY.0,
            data: vec![],
        };
        assert!(r.set(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Other",
            &odd
        ));
        let before = all(&base);
        assert!(before.len() > 5, "{before:?}");
        let program = Program {
            path: r"C:\A folder è\comet.exe".into(),
            title: "Open".into(),
        };
        for switch in [
            Switch::Main,
            Switch::Menu,
            Switch::Folders,
            Switch::WinE,
            Switch::Keep,
            Switch::Start,
        ] {
            let on = Switches::default().turn(switch, true);
            assert!(apply(&mut r, &program, on));
            assert_eq!(state(&r).on, on);
            assert_ne!(all(&base), before);
            assert!(apply(&mut r, &program, Switches::default()));
            assert_eq!(all(&base), before, "{switch:?}");
        }
        let mut open = HKEY::default();
        unsafe {
            // Only the key made for this test.
            assert!(base.starts_with("Software\\CometTest-"));
            assert_eq!(
                RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&base)),
                ERROR_SUCCESS
            );
            let gone = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(&base),
                None,
                KEY_READ,
                &mut open,
            );
            assert_ne!(gone, ERROR_SUCCESS);
        }
    }
}
