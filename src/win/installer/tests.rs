use super::*;
use file_explorer::in_place::{Switch, Switches, Value, apply};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// A registry that refuses everything after some changes.
#[derive(Clone, Default, PartialEq, Debug)]
struct Fake {
    keys: BTreeMap<String, BTreeMap<String, Value>>,
    left: Option<usize>,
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
}

impl Registry for Fake {
    fn value(&self, key: &str, name: &str) -> Option<Value> {
        self.keys.get(key)?.get(name).cloned()
    }

    fn set(&mut self, key: &str, name: &str, value: &Value) -> bool {
        let may = self.may();
        if may {
            let key = self.keys.entry(key.into()).or_default();
            key.insert(name.into(), value.clone());
        }
        may
    }

    fn remove(&mut self, key: &str, name: &str) -> bool {
        self.may()
            && self
                .keys
                .get_mut(key)
                .and_then(|k| k.remove(name))
                .is_some()
    }

    fn exists(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    fn remove_empty(&mut self, key: &str) -> bool {
        let empty = self.keys.get(key).is_some_and(BTreeMap::is_empty);
        empty && self.may() && self.keys.remove(key).is_some()
    }

    fn names(&self, key: &str) -> Vec<String> {
        let key = self.keys.get(key);
        key.map_or(vec![], |k| k.keys().cloned().collect())
    }

    fn is_gone(&self, path: &str) -> bool {
        in_place::gone(Path::new(path))
    }
}

/// A new folder that stands for the places of this person, with somebody else's things in it.
struct Room {
    root: PathBuf,
    places: Places,
    registry: Fake,
    _com: shell::Com,
}

impl Room {
    fn new() -> Room {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "comet-install-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Relaxed)
        );
        let root = std::env::temp_dir().join(name);
        let (local, menu) = (root.join("Local è"), root.join("Menu"));
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(local.join("Comet")).unwrap();
        fs::create_dir(&menu).unwrap();
        fs::write(local.join("other.txt"), "other").unwrap();
        fs::write(local.join("Comet/settings.txt"), "settings").unwrap();
        fs::write(menu.join("Other.lnk"), "other").unwrap();
        Room {
            places: Places::below(&local, &menu),
            root,
            registry: Fake::default(),
            _com: shell::Com::start(),
        }
    }

    fn put(&mut self, bytes: &str, version: &str) -> Outcome<()> {
        put(&self.places, &mut self.registry, bytes.as_bytes(), version)
    }

    fn take_away(&mut self, settings: bool) -> Outcome<()> {
        take_away(&self.places, &mut self.registry, settings)
    }

    /// Every file and folder with what is in it.
    fn all(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let real = there(&path) == Ok(There::Folder);
                let inside = if real {
                    vec![]
                } else {
                    fs::read(&path).unwrap_or_default()
                };
                if real {
                    folders.push(path.clone());
                }
                out.insert(path, inside);
            }
        }
        out
    }

    fn program(&self) -> String {
        fs::read_to_string(&self.places.program).unwrap_or_default()
    }

    fn version(&self) -> Option<String> {
        self.places.known(&self.registry).map(|i| i.version)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        assert!(self.root.starts_with(std::env::temp_dir()));
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn link(at: &Path, to: &Path) -> bool {
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(at)
        .arg(to)
        .output();
    made.is_ok_and(|m| m.status.success()) && there(at).is_err()
}

#[test]
fn everything_goes_as_it_came() {
    let mut room = Room::new();
    // It stays, since other programs use it too.
    fs::create_dir(&room.places.programs).unwrap();
    let before = room.all();
    room.put("one", "0.8.12").unwrap();
    put_in_menu(&room.places).unwrap();
    assert!(links_here(&room.places));
    assert_eq!(
        (room.program().as_str(), room.version().as_deref()),
        ("one", Some("0.8.12"))
    );
    let mut names: Vec<_> = fs::read_dir(&room.places.folder)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["comet.exe", "licences.txt"]);
    room.put("the newer one", "0.8.13").unwrap();
    put_in_menu(&room.places).unwrap();
    assert_eq!(
        (room.program().as_str(), room.version().as_deref()),
        ("the newer one", Some("0.8.13"))
    );
    assert!(!room.places.fresh.exists());
    room.take_away(false).unwrap();
    assert_eq!(room.all(), before);
    assert_eq!(room.registry, Fake::default());
    assert!(room.take_away(false).is_err(), "there is nothing to remove");
}

#[test]
fn settings_go_only_when_ticked_and_only_our_own() {
    for other in [false, true] {
        let mut room = Room::new();
        let kept = room.places.kept.clone();
        if other {
            fs::write(kept.join("note.txt"), "mine").unwrap();
            fs::create_dir_all(&room.places.folder).unwrap();
            fs::write(room.places.folder.join("note.txt"), "mine").unwrap();
        }
        room.put("one", "1").unwrap();
        room.take_away(true).unwrap();
        assert!(!kept.join("settings.txt").exists());
        assert_eq!(kept.exists(), other);
        assert_eq!(room.places.folder.exists(), other);
        if other {
            assert_eq!(fs::read_to_string(kept.join("note.txt")).unwrap(), "mine");
            assert_eq!(
                fs::read_to_string(room.places.folder.join("note.txt")).unwrap(),
                "mine"
            );
        }
    }
}

#[test]
fn a_failure_leaves_the_old_one_or_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    // Nothing is known, and the registry takes only some of it.
    for left in 0..9 {
        let mut room = Room::new();
        fs::create_dir(&room.places.programs).unwrap();
        let before = room.all();
        room.registry.left = Some(left);
        assert!(room.put("one", "1").is_err());
        assert_eq!(room.all(), before, "{left}");
    }
    let mut room = Room::new();
    room.put("one", "1").unwrap();
    let (before, registry) = (room.all(), room.registry.clone());
    // Another program holds it, as an antivirus may.
    let held = File::options()
        .read(true)
        .share_mode(1)
        .open(&room.places.program)
        .unwrap();
    assert!(room.put("two", "2").is_err());
    assert!(room.take_away(true).is_err());
    assert_eq!(room.registry, registry, "nothing is given back");
    drop(held);
    assert_eq!(room.all(), before);
    // Interrupted before: what is left over is ours.
    fs::write(&room.places.fresh, "half").unwrap();
    fs::remove_file(&room.places.program).unwrap();
    room.put("two", "2").unwrap();
    assert_eq!(room.program(), "two");
    assert!(!room.places.fresh.exists());
}

#[test]
fn what_somebody_else_put_there_stays() {
    for name in ["comet.exe", "comet-new.exe", "licences.txt"] {
        let mut room = Room::new();
        fs::create_dir_all(&room.places.folder).unwrap();
        fs::write(room.places.folder.join(name), "other").unwrap();
        let before = room.all();
        assert!(room.put("one", "1").is_err(), "{name}");
        assert!(room.take_away(true).is_err(), "{name}");
        assert_eq!(room.all(), before, "{name}");
        assert_eq!(room.registry, Fake::default());
    }
    let mut room = Room::new();
    fs::write(&room.places.shortcut, "of another program").unwrap();
    room.put("one", "1").unwrap();
    assert!(put_in_menu(&room.places).is_err());
    room.take_away(false).unwrap();
    assert_eq!(
        fs::read_to_string(&room.places.shortcut).unwrap(),
        "of another program"
    );
}

#[test]
fn a_shortcut_to_a_copy_of_ours_or_to_nothing_becomes_ours() {
    let mut room = Room::new();
    room.put("one", "1").unwrap();
    let old = room.root.join("an old copy");
    fs::create_dir(&old).unwrap();
    let target = old.join("comet.exe");
    let link_to = |target: &Path| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(target)).unwrap();
        let file: IPersistFile = link.cast().unwrap();
        file.Save(&HSTRING::from(room.places.shortcut.as_path()), true)
            .unwrap();
    };
    // Another program that is called the same.
    fs::write(&target, "a browser").unwrap();
    link_to(&target);
    let before = fs::read(&room.places.shortcut).unwrap();
    let why = put_in_menu(&room.places).unwrap_err();
    assert!(why.contains("an old copy"), "{why}");
    assert_eq!(fs::read(&room.places.shortcut).unwrap(), before);
    // A version of ours.
    fs::write(&target, format!("x{}\n", session::FIRST_LINE)).unwrap();
    put_in_menu(&room.places).unwrap();
    assert!(links_here(&room.places));
    link_to(&target);
    fs::remove_file(&target).unwrap();
    put_in_menu(&room.places).unwrap();
    assert!(links_here(&room.places));
}

/// The program that these tests build, copied, so that nothing else runs from there.
#[test]
fn processes_are_told_apart_and_only_a_yes_ends_a_menu() {
    use std::process::Stdio;
    if helper::function(w!("ntdll.dll"), s!("wine_get_version")).is_some() {
        println!("    Wine does not tell the command line of another process");
        return;
    }
    let room = Room::new();
    let program = room.root.join("comet.exe");
    let test = std::env::current_exe().unwrap();
    let mut above = test.ancestors().skip(1).map(|f| f.join("comet.exe"));
    let built = above.find(|p| p.exists()).expect("cargo test builds it");
    fs::copy(&built, &program).unwrap();
    let start = |word: &str| {
        let mut start = Command::new(&program);
        start.arg(word).stdin(Stdio::piped()).stdout(Stdio::piped());
        start.spawn().unwrap()
    };
    let mut menu = start(menu::maker::MAKER);
    let mut photos = start(photos::HELPER);
    let is = |all: &[(u32, Part)], id, part| all.contains(&(id, part));
    assert!(waits_for(|| running(&program).len() == 2));
    let all = running(&program);
    assert!(is(&all, menu.id(), Part::Menu), "{all:?}");
    assert!(is(&all, photos.id(), Part::Helper), "{all:?}");
    // It holds on for a minute as long as its window seems to be there.
    let begin = Instant::now();
    assert_eq!(close(&program, || false), Err(STILL_MENU.now().into()));
    assert!(begin.elapsed() >= PATIENCE);
    assert!(photos.try_wait().unwrap().is_some());
    assert!(menu.try_wait().unwrap().is_none(), "a no ends nothing");
    assert_eq!(close(&program, || true), Ok(()));
    assert!(menu.wait().is_ok() && running(&program).is_empty());
    assert_eq!(
        close(&program, || panic!("there is nothing to ask about")),
        Ok(())
    );
}

#[test]
fn links_are_never_followed() {
    let elsewhere = |room: &Room| {
        let folder = room.root.join("elsewhere");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("comet.exe"), "precious").unwrap();
        fs::write(folder.join("settings.txt"), "precious").unwrap();
        folder
    };
    let mut room = Room::new();
    let folder = elsewhere(&room);
    if !link(&room.places.programs, &folder) {
        println!("    links cannot be made here");
        return;
    }
    let before = room.all();
    assert!(room.put("one", "1").is_err());
    assert_eq!(room.all(), before);
    // Instead of the folder, of a file in it, and of the settings, after installing.
    for at in 0..3 {
        let mut room = Room::new();
        let folder = elsewhere(&room);
        room.put("one", "1").unwrap();
        let place = match at {
            0 => {
                fs::rename(&room.places.folder, room.root.join("away")).unwrap();
                room.places.folder.clone()
            }
            1 => {
                fs::remove_file(&room.places.licences).unwrap();
                room.places.licences.clone()
            }
            _ => {
                fs::rename(&room.places.kept, room.root.join("away")).unwrap();
                room.places.kept.clone()
            }
        };
        assert!(link(&place, &folder));
        let (before, registry) = (room.all(), room.registry.clone());
        assert!(room.take_away(true).is_err(), "{at}");
        assert_eq!(
            (room.all(), &room.registry),
            (before.clone(), &registry),
            "{at}"
        );
        if at < 2 {
            assert!(room.put("two", "2").is_err(), "{at}");
            assert_eq!((room.all(), &room.registry), (before, &registry), "{at}");
        }
        assert_eq!(
            fs::read_to_string(folder.join("comet.exe")).unwrap(),
            "precious"
        );
        assert_eq!(
            fs::read_to_string(folder.join("settings.txt")).unwrap(),
            "precious"
        );
        // Only the link itself, or cleaning up could go through it.
        fs::remove_dir(&place).unwrap();
    }
    fs::remove_dir(&room.places.programs).unwrap();
}

/// While the entries are given back, after all files were found to be free, another program opens one of them.
struct Taken<'a> {
    registry: &'a mut Fake,
    file: &'a Path,
    by: Option<File>,
}

impl Taken<'_> {
    fn take(&mut self) {
        let open = || File::options().read(true).share_mode(1).open(self.file);
        self.by.get_or_insert_with(|| open().unwrap());
    }
}

impl Registry for Taken<'_> {
    fn value(&self, key: &str, name: &str) -> Option<Value> {
        self.registry.value(key, name)
    }
    fn set(&mut self, key: &str, name: &str, value: &Value) -> bool {
        self.take();
        self.registry.set(key, name, value)
    }
    fn remove(&mut self, key: &str, name: &str) -> bool {
        self.take();
        self.registry.remove(key, name)
    }
    fn exists(&self, key: &str) -> bool {
        self.registry.exists(key)
    }
    fn remove_empty(&mut self, key: &str) -> bool {
        self.registry.remove_empty(key)
    }
    fn names(&self, key: &str) -> Vec<String> {
        self.registry.names(key)
    }
    fn is_gone(&self, path: &str) -> bool {
        self.registry.is_gone(path)
    }
}

/// Removes it while one of its files is taken in the middle of it.
fn take_away_while_taken(room: &mut Room, file: &Path) {
    let mut taken = Taken {
        registry: &mut room.registry,
        file,
        by: None,
    };
    assert!(take_away(&room.places, &mut taken, false).is_err());
    assert!(taken.by.is_some());
}

#[test]
fn what_is_left_without_the_program_is_repaired_by_installing() {
    let mut room = Room::new();
    let before = room.all();
    room.put("one", "1").unwrap();
    put_in_menu(&room.places).unwrap();
    let all = Switches::default().turn(Switch::Main, true);
    apply(&mut room.registry, &room.places.as_program(), all);
    let licences = room.places.licences.clone();
    take_away_while_taken(&mut room, &licences);
    assert!(!room.places.program.exists());
    assert!(!room.places.shortcut.exists(), "the rest goes all the same");
    assert_eq!(room.version().as_deref(), Some("1"), "it is still listed");
    room.put("two", "2").unwrap();
    room.take_away(false).unwrap();
    fs::remove_dir(&room.places.programs).unwrap();
    assert_eq!(room.all(), before);
    assert_eq!(room.registry, Fake::default());
}

#[test]
fn the_page_windows_is_put_back_first_or_the_program_stays() {
    let mut room = Room::new();
    room.put("one", "1").unwrap();
    let ours = room.places.as_program();
    let installed = room.registry.clone();
    let all = Switches::default().turn(Switch::Main, true);
    apply(&mut room.registry, &ours, all);
    put_in_menu(&room.places).unwrap();
    let (on, files) = (room.registry.clone(), room.all());
    // The program is taken by another one from the moment on when it is known to be free.
    let program = room.places.program.clone();
    take_away_while_taken(&mut room, &program);
    assert_eq!(room.registry, on, "what was switched on is on again");
    assert_eq!(room.all(), files, "settings and shortcut are there");
    // It cannot be deleted at all.
    let mut rights = fs::metadata(&room.places.program).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&room.places.program, rights.clone()).unwrap();
    assert!(room.take_away(true).is_err());
    assert_eq!(room.registry, on, "what was switched on is on again");
    assert_eq!(room.all(), files, "settings and shortcut are there");
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&room.places.program, rights).unwrap();
    room.registry.left = Some(2);
    assert!(room.take_away(true).is_err());
    assert_eq!(room.program(), "one");
    assert!(room.places.kept.join("settings.txt").exists());
    room.registry.left = None;
    apply(&mut room.registry, &ours, Switches::default());
    assert_eq!(room.registry, installed);
    apply(&mut room.registry, &ours, all);
    room.take_away(false).unwrap();
    assert_eq!(room.registry, Fake::default());
}
