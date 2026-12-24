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

/// Far more than hundreds of tabs need; anything larger is not ours.
const LARGEST: u64 = 4 << 20;

pub struct Store {
    path: Arc<PathBuf>,
    /// What was written last or is being written.
    text: String,
    count: u64,
    written: Arc<Mutex<Written>>,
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
    Some(PathBuf::from(base).join(r"file-explorer\settings.txt"))
}

impl Store {
    /// Reads the file, which happens before there is a window that could be held up.
    pub fn open(path: PathBuf) -> (Store, Session) {
        let text = read(&path);
        let session = text.as_deref().map(Session::read).unwrap_or_default();
        let written = Written {
            count: 0,
            favourites: session.favourites.clone(),
        };
        let store = Store {
            path: Arc::new(path),
            text: text.unwrap_or_default(),
            count: 0,
            written: Arc::new(Mutex::new(written)),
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
        move || {
            let mut written = written.lock().unwrap();
            if count <= written.count {
                return;
            }
            written.count = count;
            // Another window may have changed the favourites, and those are more than habits.
            let before = std::mem::replace(&mut written.favourites, session.favourites.clone());
            let there = read(&path).as_deref().and_then(Session::understand);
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

fn read(path: &Path) -> Option<String> {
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
