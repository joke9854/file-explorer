//! The settings file and, beside it, notes about crashes: the only things the app writes. They lie in
//! the user's local application data.

use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use file_explorer::crash;
use file_explorer::favourites::{self, Favourite};
use file_explorer::session::Session;
use file_explorer::words;

/// Far more than hundreds of tabs need; anything larger is not ours.
const LARGEST: u64 = 4 << 20;

pub struct Store {
    path: Arc<PathBuf>,
    /// What was written last or is being written.
    text: String,
    count: u64,
    written: Arc<Mutex<Written>>,
    /// The tabs in the file stay: this window was opened for one folder, and its tabs are not those of the next start.
    pub keep_tabs: bool,
}

/// About what went to disk last.
struct Written {
    /// Its number, so that an older text never replaces it.
    count: u64,
    /// The favourites this window had then.
    favourites: Vec<Favourite>,
}

pub fn usual_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty())?;
    Some(PathBuf::from(base).join(words::NAME).join("settings.txt"))
}

/// Where versions before 0.8.5 kept them, when the program had no name of its own. This is only read.
pub fn path_before() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty())?;
    Some(PathBuf::from(base).join(r"file-explorer\settings.txt"))
}

impl Store {
    /// Reads the file, which happens before there is a window that could be held up. Without one, that of an older version counts,
    /// and stays as it is.
    pub fn open(path: PathBuf, before: Option<PathBuf>) -> (Store, Session) {
        let text = read(&path);
        // Only if there is none at all: one that cannot be read now has something newer in it.
        let none = matches!(path.try_exists(), Ok(false));
        let older = before.filter(|_| none).and_then(|b| read(&b));
        let known = text.as_deref().or(older.as_deref());
        let session = known.map(Session::read).unwrap_or_default();
        let written = Written {
            count: 0,
            favourites: session.favourites.clone(),
        };
        let store = Store {
            path: Arc::new(path),
            text: text.unwrap_or_default(),
            count: 0,
            written: Arc::new(Mutex::new(written)),
            keep_tabs: false,
        };
        (store, session)
    }

    /// Writes in the background, if there is anything new.
    pub fn save(&mut self, session: &Session) {
        let text = session.write();
        if text == self.text {
            return;
        }
        let job = self.job(session.clone(), text);
        std::thread::spawn(job);
    }

    /// Writes before returning, at the very end.
    pub fn save_now(&mut self, session: &Session) {
        self.job(session.clone(), session.write())();
    }

    fn job(&mut self, mut session: Session, text: String) -> impl FnOnce() + use<> {
        self.count += 1;
        self.text = text;
        let (path, count, written) = (self.path.clone(), self.count, self.written.clone());
        let keep_tabs = self.keep_tabs;
        move || {
            let mut written = written.lock().unwrap();
            if count <= written.count {
                return;
            }
            written.count = count;
            // Another window may have changed the favourites, and those are more than habits.
            let before = std::mem::replace(&mut written.favourites, session.favourites.clone());
            let there = read(&path).as_deref().and_then(Session::understand);
            if keep_tabs {
                let tabs = there.as_ref().map(|t| (t.tabs.clone(), t.shown));
                (session.tabs, session.shown) = tabs.unwrap_or_default();
            }
            if let Some(there) = there {
                let now = &session.favourites;
                session.favourites = favourites::merge(&before, now, &there.favourites);
            }
            // Without a place to write, everything still works; it is just not remembered.
            let _ = replace(&path, &session.write());
        }
    }
}

/// Where to write down crashes. Without it they are not.
static CRASHES: OnceLock<PathBuf> = OnceLock::new();

/// From now on, a crash of this program leaves a note beside the settings. It is sent nowhere.
pub fn note_crashes(settings: &Path) {
    let _ = CRASHES.set(settings.with_file_name("crashes.txt"));
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let (place, message) = about(info);
        note_crash(thread.name().unwrap_or("worker"), &place, &message);
    }));
}

/// The place in the code and the message.
pub fn about(info: &PanicHookInfo) -> (String, String) {
    let said = info.payload();
    let said = said
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| said.downcast_ref::<String>().map(String::as_str));
    let place = info.location().map(|l| l.to_string());
    (place.unwrap_or_default(), said.unwrap_or_default().into())
}

/// Adds a note about a crash of this program or its helper.
pub fn note_crash(thread: &str, place: &str, message: &str) {
    static ALONE: Mutex<()> = Mutex::new(());
    // The program is about to end, so it must not wait for anything.
    let (Some(path), Ok(_alone)) = (CRASHES.get(), ALONE.try_lock()) else {
        return;
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let note = crash::note(
        env!("CARGO_PKG_VERSION"),
        now.map_or(0, |t| t.as_secs()),
        thread,
        place,
        message,
    );
    let _ = replace(path, &crash::add(&read(path).unwrap_or_default(), &note));
}

/// Crashes on purpose when a test wants it here.
pub fn crash_for_a_test(place: &str) {
    if std::env::var("FILE_EXPLORER_TEST_CRASH").is_ok_and(|p| p == place) {
        panic!("made for a test with {}", r"C:\Users\someone\secret.txt");
    }
}

/// What `--bench` measured, in the file that was named for it.
pub fn report(path: &Path, text: &str) {
    let _ = std::fs::write(path, text);
}

// Unfinished archives -------------------------------------------------------

/// Notes the working folder of an archive that is being made or extracted, until it is gone again. So after a power cut it is
/// known at the next start. Without a settings file nothing is noted.
pub fn note_work(work: &Path) -> Option<PathBuf> {
    let name = work.file_name()?.to_str()?.trim_start_matches('.');
    let note = CRASHES.get()?.with_file_name(format!("{NOTE}{name}.txt"));
    replace(&note, work.to_str()?).ok()?;
    Some(note)
}

const NOTE: &str = "unfinished-";

/// The working folder is gone.
pub fn work_is_gone(note: &Path) {
    let _ = std::fs::remove_file(note);
}

/// The notes that are there, with the folders that they are about.
pub fn noted_works() -> Vec<(PathBuf, PathBuf)> {
    let folder = CRASHES.get().and_then(|p| p.parent());
    let entries = folder.and_then(|f| std::fs::read_dir(f).ok());
    let notes = entries.into_iter().flatten().flatten().map(|e| e.path());
    let ours = |p: &PathBuf| {
        let name = p.file_name().and_then(|n| n.to_str());
        name.is_some_and(|n| n.starts_with(NOTE) && n.ends_with(".txt"))
    };
    let both = |note: PathBuf| Some((note.clone(), read(&note)?.into()));
    notes.filter(ours).filter_map(both).collect()
}

pub fn read(path: &Path) -> Option<String> {
    let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
    small.then(|| std::fs::read_to_string(path).ok()).flatten()
}

/// The new text is complete on disk before it takes the place of the old one in a single step.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension(format!("{}.new", std::process::id()));
    let result = (|| {
        let mut file = std::fs::File::create(&new)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&new, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}

/// TEMPORARY, only to find out what browsers ask for. Whoever listens hears it; nothing is written.
pub fn trace(line: std::fmt::Arguments) {
    let line = windows::core::HSTRING::from(format!("comet {line}"));
    unsafe { windows::Win32::System::Diagnostics::Debug::OutputDebugStringW(&line) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str =
        "file-explorer settings 1\nhidden yes\nstart tabs\nfavourite folder C:\\kept\n";

    /// Two places in a new folder, and what the older one has in it.
    fn places(name: &str, old: Option<&[u8]>) -> (PathBuf, PathBuf) {
        let folder = format!("comet-test-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let (new, before) = (
            folder.join("Comet/settings.txt"),
            folder.join("old/settings.txt"),
        );
        std::fs::create_dir_all(before.parent().unwrap()).unwrap();
        if let Some(old) = old {
            std::fs::write(&before, old).unwrap();
        }
        (new, before)
    }

    #[test]
    fn what_an_older_version_kept_is_taken_over_once() {
        let (new, before) = places("taken", Some(OLD.as_bytes()));
        let (mut store, mut session) = Store::open(new.clone(), Some(before.clone()));
        assert!(session.show_hidden && session.restore && session.favourites.len() == 1);
        assert!(!new.exists(), "nothing is written by reading");
        store.save_now(&session);
        let first = std::fs::read_to_string(&new).unwrap();
        assert!(first.contains(r"C:\kept"));
        // From now on only the new one counts.
        session.show_hidden = false;
        store.save_now(&session);
        std::fs::write(&before, OLD.replace("kept", "other")).unwrap();
        let (_, again) = Store::open(new, Some(before.clone()));
        assert!(!again.show_hidden && again.favourites == session.favourites);
        let old = std::fs::read_to_string(&before).unwrap();
        assert_eq!(old, OLD.replace("kept", "other"));
    }

    #[test]
    fn damaged_or_missing_ones_mean_a_usual_start() {
        let usual = Session::default().write();
        for (name, old) in [("none", None), ("damaged", Some(&[0xFF, 0, 7, 200][..]))] {
            let (new, before) = places(name, old);
            let (mut store, session) = Store::open(new.clone(), Some(before.clone()));
            assert_eq!(session.write(), usual);
            store.save_now(&session);
            assert!(new.exists());
            assert_eq!(std::fs::read(&before).ok().as_deref(), old);
        }
        // One of ours that is damaged is not replaced by older things.
        let (new, before) = places("ours", Some(OLD.as_bytes()));
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, "nonsense").unwrap();
        assert_eq!(Store::open(new, Some(before)).1.write(), usual);
    }
}
