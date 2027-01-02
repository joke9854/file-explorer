//! These change real files, but only in a new folder of their own below the folder for temporary
//! files. Each one looks at everything around it before and after. What they put in the Recycle Bin
//! is recognised by its place there, and nothing else in it is looked at or touched.

use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

use super::*;
use file_explorer::words;

pub mod speed;

/// Windows' questions are answered from outside, which only works for one test at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A folder to play in, with other files around it that must stay as they are.
struct Room {
    root: PathBuf,
    around: Vec<String>,
    _alone: MutexGuard<'static, ()>,
}

fn temporary() -> PathBuf {
    fs::canonicalize(std::env::temp_dir()).unwrap()
}

/// Without `\\?\`, as the app has them.
fn short(path: &Path) -> PathBuf {
    let path = path.to_str().unwrap();
    path.strip_prefix(r"\\?\").unwrap_or(path).into()
}

impl Room {
    fn new(name: &str) -> Room {
        Room::at(&short(&temporary()), name)
    }

    fn at(base: &Path, name: &str) -> Room {
        let alone = ONE_AT_A_TIME.lock();
        let alone = alone.unwrap_or_else(PoisonError::into_inner);
        let root = base.join(format!("file-explorer-test-{}-{name}", std::process::id()));
        fs::create_dir(&root).expect("a new folder");
        let real = fs::canonicalize(&root).unwrap();
        assert!(
            real.starts_with(fs::canonicalize(base).unwrap())
                && real.ends_with(root.file_name().unwrap())
        );
        fs::create_dir_all(root.join("around/deeper")).unwrap();
        for i in 0..5 {
            fs::write(
                root.join(format!("around/keep {i}.txt")),
                format!("keep {i}"),
            )
            .unwrap();
            fs::write(root.join(format!("around/deeper/keep {i}.txt")), "deeper").unwrap();
        }
        fs::create_dir(root.join("in")).unwrap();
        fs::create_dir(root.join("out")).unwrap();
        let mut room = Room {
            root,
            around: Vec::new(),
            _alone: alone,
        };
        room.around = room.all("around");
        room
    }

    fn path(&self, path: &str) -> PathBuf {
        let path = self.root.join(path.replace('/', "\\"));
        assert!(path.starts_with(&self.root) && !path.to_str().unwrap().contains(".."));
        path
    }

    fn write(&self, path: &str, text: &str) -> Item {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        Item {
            path,
            folder: false,
        }
    }

    fn item(&self, path: &str) -> Item {
        let path = self.path(path);
        let folder = is_folder(&path.symlink_metadata().unwrap());
        Item { path, folder }
    }

    fn junction(&self, at: &str, to: &str) {
        let mut make = Command::new("cmd");
        make.args(["/c", "mklink", "/J"])
            .arg(self.path(at))
            .arg(self.path(to));
        let made = make.output().unwrap();
        assert!(made.status.success());
    }

    /// Everything in a folder with sizes and contents, not following links.
    fn all(&self, path: &str) -> Vec<String> {
        fn look(path: &Path, name: &str, out: &mut Vec<String>) {
            let m = path.symlink_metadata().unwrap();
            if m.file_type().is_symlink() {
                out.push(format!("{name} -> link"));
            } else if m.is_dir() {
                out.push(format!("{name}\\"));
                for e in fs::read_dir(path).unwrap() {
                    let e = e.unwrap();
                    let below = format!("{name}\\{}", e.file_name().to_string_lossy());
                    look(&e.path(), &below, out);
                }
            } else {
                let mut hash = DefaultHasher::new();
                fs::read(path).unwrap_or_default().hash(&mut hash);
                out.push(format!("{name} {} {:x}", m.len(), hash.finish()));
            }
        }
        let mut out = Vec::new();
        look(&self.path(path), "", &mut out);
        out.sort();
        out
    }

    fn names(&self, path: &str) -> Vec<String> {
        let all = fs::read_dir(self.path(path)).unwrap();
        let name = |e: std::io::Result<fs::DirEntry>| e.unwrap().file_name().into_string().unwrap();
        let mut names: Vec<_> = all.map(name).collect();
        names.sort();
        names
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert_eq!(
                self.around,
                self.all("around"),
                "something else was changed"
            );
        }
        // Does not follow links.
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Never asked anything, or the test fails.
fn quiet() -> Desk {
    Desk {
        owner: HWND::default(),
        ask: Box::new(|_, q| panic!("asked: {q}")),
        choose: Box::new(|_, q, _| panic!("asked: {q}")),
        going: Box::new(|_, _| true),
    }
}

fn answering(yes: bool, asked: &Arc<Mutex<Vec<String>>>) -> Desk {
    let asked = asked.clone();
    Desk {
        owner: HWND::default(),
        ask: Box::new(move |_, q| {
            asked.lock().unwrap().push(q.into());
            yes
        }),
        ..quiet()
    }
}

/// Closes every window that Windows opens for this program, as if someone pressed Esc, and tells
/// which there were.
struct Closer {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Vec<String>>>,
}

impl Closer {
    /// `after` is how long a window may stay.
    fn start(after: Duration) -> Closer {
        let stop = Arc::new(AtomicBool::new(false));
        let theirs = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut seen: Vec<String> = Vec::new();
            let mut since: HashMap<isize, Instant> = HashMap::new();
            while !theirs.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                for (window, what) in windows() {
                    let first = *since.entry(window).or_insert_with(Instant::now);
                    if !seen.contains(&what) {
                        seen.push(what);
                    }
                    if first.elapsed() >= after {
                        let window = HWND(window as *mut _);
                        let _ =
                            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                    }
                }
            }
            seen
        });
        Closer {
            stop,
            thread: Some(thread),
        }
    }

    fn seen(mut self) -> Vec<String> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap()
    }
}

impl Drop for Closer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The visible windows of this program.
fn windows() -> Vec<(isize, String)> {
    unsafe extern "system" fn each(window: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let to = &mut *(to.0 as *mut Vec<(isize, String)>);
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == std::process::id() && IsWindowVisible(window).as_bool() {
                let (mut class, mut title) = ([0u16; 100], [0u16; 200]);
                let c = GetClassNameW(window, &mut class) as usize;
                let t = GetWindowTextW(window, &mut title) as usize;
                let name = |u: &[u16]| String::from_utf16_lossy(u);
                to.push((
                    window.0 as isize,
                    format!("{}: {}", name(&class[..c]), name(&title[..t])),
                ));
            }
        }
        true.into()
    }
    let mut all: Vec<(isize, String)> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all
}

/// Runs a task while every window of Windows is closed at once.
fn run_closing(task: Task, desk: &Desk) -> (Done, Vec<String>) {
    let closer = Closer::start(Duration::from_millis(300));
    let done = run(task, desk);
    let seen = closer.seen();
    println!("    windows: {seen:?}\n    {done:?}");
    (done, seen)
}

fn undo(done: Done) -> Done {
    let (step, _) = done.undo.expect("a way to undo it");
    let done = run(Task::Back(step), &quiet());
    println!("    back: {done:?}");
    done
}

fn good(done: &Done) {
    assert_eq!(done.message, None);
}

/// The place in the Recycle Bin, and that of the file beside it that says where it came from.
fn in_bin(done: &Done) -> (PathBuf, PathBuf) {
    let Some((Step::Restore(all), _)) = &done.undo else {
        panic!("not in the Recycle Bin: {done:?}");
    };
    let bin = all[0].bin.clone();
    let name = name_of(&bin);
    assert!(name.starts_with("$R"), "{name}");
    let about = bin.with_file_name(name.replacen("$R", "$I", 1));
    (bin, about)
}

/// Which of these files the Recycle Bin lists.
fn listed_in_bin(wanted: &HashSet<Vec<u16>>) -> Result<HashMap<Vec<u16>, IShellItem>> {
    let mut found = HashMap::new();
    unsafe {
        let bin: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems)?;
        while found.len() < wanted.len() {
            let (mut next, mut count) = ([None], 0);
            all.Next(&mut next, Some(&mut count))?;
            let [Some(item)] = next else { break };
            let path = shell_path(&item).map(|p| folded(&p));
            if let Some(path) = path.filter(|p| wanted.contains(p)) {
                found.insert(path, item);
            }
        }
    }
    Ok(found)
}

#[test]
fn to_the_bin_and_back() {
    let room = Room::new("bin");
    room.write("in/a.txt", "one");
    room.write("in/folder/x/y.txt", "two");
    room.write("in/stay.txt", "three");
    room.junction("in/folder/link", "around");
    let before = room.all("in");
    let items = vec![room.item("in/a.txt"), room.item("in/folder")];
    let done = run(Task::Recycle(items), &quiet());
    good(&done);
    assert_eq!(room.names("in"), ["stay.txt"]);
    assert_eq!(done.changes.len(), 2);
    let (bin, about) = in_bin(&done);
    assert!(bin.exists() && about.exists());
    {
        let _com = Com::start();
        let listed = listed_in_bin(&HashSet::from([folded(&bin)])).unwrap();
        assert_eq!(listed.len(), 1, "it is in the Recycle Bin");
    }
    let done = undo(done);
    good(&done);
    assert_eq!(room.all("in"), before);
    assert!(!bin.exists());
    // Windows leaves its small note about where it was, but no longer shows the item in the bin.
    println!("    note left in the Recycle Bin: {}", about.exists());
    {
        let _com = Com::start();
        let listed = listed_in_bin(&HashSet::from([folded(&bin)])).unwrap();
        assert!(listed.is_empty(), "it is still listed in the Recycle Bin");
    }
    // Again, and back once more.
    let done = undo(done);
    good(&done);
    assert_eq!(room.names("in"), ["stay.txt"]);
    let done = undo(done);
    good(&done);
    assert_eq!(room.all("in"), before);
}

/// What the page of the Recycle Bin knows about files that were just deleted.
fn deleted(done: &Done) -> Vec<Deleted> {
    let Some((Step::Restore(all), _)) = &done.undo else {
        panic!("not in the Recycle Bin: {done:?}");
    };
    let one = |b: &Binned| Deleted {
        item: Item {
            path: b.bin.clone(),
            folder: b.bin.is_dir(),
        },
        name: name_of(&b.was),
        size: bin::note_of(&b.bin).expect("a note").size,
    };
    all.iter().map(one).collect()
}

#[test]
fn restored_from_the_page_of_the_bin() {
    let room = Room::new("restored");
    room.write("in/sub/a.txt", "one");
    room.write("in/sub/deep/b.txt", "twelve bytes");
    let before = room.all("in");
    let gone = run(Task::Recycle(vec![room.item("in/sub/a.txt")]), &quiet());
    let mut all = deleted(&gone);
    let note = bin::note_of(&all[0].item.path).unwrap();
    assert_eq!(os_string(&note.was), room.path("in/sub/a.txt").as_os_str());
    assert_eq!((note.size, all[0].name.as_str()), (3, "a.txt"));
    println!("    in the bin with one more: {:?}", bin::look());
    let gone = run(Task::Recycle(vec![room.item("in/sub")]), &quiet());
    all.extend(deleted(&gone));
    assert_eq!(all[1].size, 12);
    assert!(room.names("in").is_empty());
    // The folder comes first, although the file in it was deleted before.
    let done = run(Task::Restore(all.clone(), None), &quiet());
    good(&done);
    println!("    after restoring: {:?}", bin::look());
    assert_eq!(room.all("in"), before);
    assert!(all.iter().all(|d| !d.item.path.exists()));
    assert_eq!(
        done.undo.as_ref().unwrap().0.tells(2).unwrap(),
        "2 items restored."
    );
    // Back into the bin, and out of it once more.
    let done = undo(done);
    good(&done);
    let done = undo(done);
    good(&done);
    assert_eq!(room.all("in"), before);
    // Without the folder, that is made again. Nothing else is in it then.
    let gone = run(
        Task::Recycle(vec![room.item("in/sub/deep/b.txt")]),
        &quiet(),
    );
    fs::remove_file(room.path("in/sub/a.txt")).unwrap();
    fs::remove_dir(room.path("in/sub/deep")).unwrap();
    fs::remove_dir(room.path("in/sub")).unwrap();
    good(&run(Task::Restore(deleted(&gone), None), &quiet()));
    assert_eq!(room.names("in/sub"), ["deep"]);
    assert_eq!(room.names("in/sub/deep"), ["b.txt"]);
    // To another folder, as after cutting or dragging.
    let gone = run(
        Task::Recycle(vec![room.item("in/sub/deep/b.txt")]),
        &quiet(),
    );
    let to = Some(room.path("out"));
    good(&run(Task::Restore(deleted(&gone), to), &quiet()));
    assert_eq!(room.names("out"), ["b.txt"]);
    assert!(room.names("in/sub/deep").is_empty());
}

#[test]
fn restoring_replaces_nothing() {
    let room = Room::new("taken");
    room.write("in/a.txt", "old");
    let first = deleted(&run(Task::Recycle(vec![room.item("in/a.txt")]), &quiet()));
    room.write("in/a.txt", "now");
    let before = room.all("in");
    let asked = Arc::default();
    let done = run(
        Task::Restore(first.clone(), None),
        &answering(false, &asked),
    );
    assert!(done.declined && done.changes.is_empty() && done.undo.is_none());
    assert!(asked.lock().unwrap()[0].contains("another “a.txt”"));
    assert_eq!(room.all("in"), before);
    assert!(first[0].item.path.exists());
    // With a yes it comes beside the other one, and undoing takes only this one away.
    let yes = answering(true, &asked);
    let (done, seen) = run_closing(Task::Restore(first, None), &yes);
    good(&done);
    assert!(seen.is_empty());
    assert_eq!(room.names("in"), ["a (2).txt", "a.txt"]);
    assert_eq!(fs::read_to_string(room.path("in/a.txt")).unwrap(), "now");
    let back = undo(done);
    good(&back);
    assert_eq!(room.all("in"), before);
    good(&undo(back));
    fs::remove_file(room.path("in/a.txt")).unwrap();
    fs::rename(room.path("in/a (2).txt"), room.path("in/a.txt")).unwrap();
    let first = deleted(&run(Task::Recycle(vec![room.item("in/a.txt")]), &quiet()));
    room.write("in/a.txt", "now");
    // Two that had the same name: the one deleted last gets it.
    std::thread::sleep(Duration::from_millis(50));
    let second = deleted(&run(Task::Recycle(vec![room.item("in/a.txt")]), &quiet()));
    let both = [first, second].concat();
    good(&run(Task::Restore(both, None), &quiet()));
    assert_eq!(room.names("in").len(), 2);
    assert_eq!(fs::read_to_string(room.path("in/a.txt")).unwrap(), "now");
}

#[test]
fn deleting_for_good_out_of_the_bin_asks() {
    let room = Room::new("purge");
    room.write("in/a.txt", "one");
    room.write("in/b.txt", "three");
    let gone = |names: &[&str]| {
        let items = names
            .iter()
            .map(|n| room.item(&format!("in/{n}")))
            .collect();
        deleted(&run(Task::Recycle(items), &quiet()))
    };
    let all = gone(&["a.txt", "b.txt"]);
    let there = |n| all.iter().filter(|d| d.item.path.exists()).count() == n;
    let asked = Arc::default();
    let done = run(Task::Purge(all.clone()), &answering(false, &asked));
    assert!(done.declined && done.changes.is_empty() && there(2));
    assert!(
        asked.lock().unwrap()[0].contains("these 2 items")
            && asked.lock().unwrap()[0].contains("8 B")
    );
    // Something else is at one of these places when the person says yes.
    let other = all[1].item.path.clone();
    let aside = room.path("out/aside.txt");
    let (from, to) = (other.clone(), aside.clone());
    let sly = Desk {
        owner: HWND::default(),
        ask: Box::new(move |_, _| {
            fs::rename(&from, &to).unwrap();
            fs::write(&from, "new").unwrap();
            true
        }),
        ..quiet()
    };
    let done = run(Task::Purge(all.clone()), &sly);
    assert!(done.message.unwrap().contains("changed") && there(2));
    fs::remove_file(&other).unwrap();
    fs::rename(&aside, &other).unwrap();
    let (done, seen) = run_closing(Task::Purge(all.clone()), &answering(true, &asked));
    good(&done);
    assert!(seen.is_empty() && there(0));
    assert!(matches!(done.undo, Some((Step::Never(_), _))));
}

/// What lies in the Recycle Bin is only read, except by restoring and deleting for good.
#[test]
fn everything_else_leaves_the_bin_alone() {
    let room = Room::new("bin-alone");
    room.write("in/a.txt", "one");
    room.write("in/folder/b.txt", "two");
    let own = room.write("in/own.txt", "own");
    let items = vec![room.item("in/a.txt"), room.item("in/folder")];
    let all = deleted(&run(Task::Recycle(items), &quiet()));
    let inside = Item {
        path: all[1].item.path.join("b.txt"),
        folder: false,
    };
    let part = all[0].item.path.parent().unwrap().to_path_buf();
    let count = || fs::read_dir(&part).unwrap().count();
    let (before, was) = (room.all("in"), count());
    let new = || "new.txt".encode_utf16().collect::<Vec<u16>>();
    for item in [&all[0].item, &all[1].item, &inside] {
        for task in [
            Task::Recycle(vec![item.clone()]),
            Task::Discard(vec![item.path.clone()]),
            Task::Destroy(vec![item.clone()]),
            Task::Destroy(vec![own.clone(), item.clone()]),
            Task::Copy(vec![item.clone()], room.path("out")),
            Task::Move(vec![item.clone()], room.path("out")),
            Task::Given(vec![item.path.clone()], room.path("out"), true),
            Task::Rename(item.clone(), new()),
            Task::Unblock(vec![item.clone()]),
        ] {
            let done = run(task, &quiet());
            assert!(done.message.is_some() && done.changes.is_empty() && done.undo.is_none());
        }
    }
    for to in [&part, &all[1].item.path] {
        for task in [
            Task::Copy(vec![own.clone()], to.clone()),
            Task::Move(vec![own.clone()], to.clone()),
            Task::NewFolder(to.clone()),
            Task::Restore(vec![all[0].clone()], Some(to.clone())),
        ] {
            let done = run(task, &quiet());
            assert!(done.message.is_some() && done.changes.is_empty() && done.undo.is_none());
        }
    }
    // Only a deleted file itself, never something in a deleted folder, or somewhere else.
    for item in [inside, own.clone()] {
        let not = Deleted {
            item,
            name: "x".into(),
            size: 1,
        };
        for task in [
            Task::Restore(vec![not.clone()], None),
            Task::Purge(vec![not]),
        ] {
            let done = run(task, &quiet());
            assert!(done.message.is_some() && done.changes.is_empty());
        }
    }
    assert_eq!((room.all("in"), count()), (before, was));
    assert!(room.names("out").is_empty() && all.iter().all(|d| d.item.path.exists()));
    // Without its note nobody knows where it was. It can still be deleted.
    fs::remove_file(bin::note_beside(&all[0].item.path).unwrap()).unwrap();
    let done = run(Task::Restore(all.clone(), None), &quiet());
    assert!(done.message.unwrap().contains("where") && done.changes.is_empty());
    good(&run(Task::Restore(vec![all[1].clone()], None), &quiet()));
    let asked = Arc::default();
    good(&run(
        Task::Purge(vec![all[0].clone()]),
        &answering(true, &asked),
    ));
    assert!(!all[0].item.path.exists());
}

/// As when search results from many folders are selected.
#[test]
fn a_folder_and_what_is_in_it() {
    let room = Room::new("nested");
    room.write("in/folder/x/a.txt", "one");
    room.write("in/b.txt", "two");
    let before = room.all("in");
    let items = || {
        let paths = ["in/folder/x/a.txt", "in/folder", "in/folder/x", "in/b.txt"];
        paths.map(|p| room.item(p)).to_vec()
    };
    for task in [
        Task::Recycle(items()),
        Task::Move(items(), room.path("out")),
    ] {
        let done = run(task, &quiet());
        good(&done);
        assert!(room.names("in").is_empty() && done.changes.len() == 2);
        good(&undo(done));
        assert_eq!(room.all("in"), before);
    }
}

/// Files that were dragged here from another program.
#[test]
fn what_others_hand_over() {
    let room = Room::new("given");
    room.write("in/folder/a.txt", "one");
    room.write("in/b.txt", "two");
    let before = room.all("in");
    let given = |moves| {
        let paths = vec![room.path("in/folder"), room.path("in/b.txt")];
        Task::Given(paths, room.path("out"), moves)
    };
    let done = run(given(false), &quiet());
    good(&done);
    assert!(room.all("in") == before && room.all("out") == before);
    good(&undo(done));
    let done = run(given(true), &quiet());
    good(&done);
    assert!(room.names("in").is_empty() && room.all("out") == before);
    good(&undo(done));
    assert!(room.all("in") == before && room.names("out").is_empty());
    // One of these is not there, one is only a part of a path, and one goes round about.
    let round = format!("{}\\folder\\..\\b.txt", room.path("in").display());
    for bad in [room.path("in/none.txt"), "b.txt".into(), round.into()] {
        let paths = vec![room.path("in/folder"), bad];
        let done = run(Task::Given(paths, room.path("out"), true), &quiet());
        assert!(
            done.message.is_some() && done.changes.is_empty(),
            "{done:?}"
        );
        assert!(room.all("in") == before && room.names("out").is_empty());
    }
}

#[test]
fn coming_back_replaces_nothing() {
    let room = Room::new("back");
    let item = room.write("in/a.txt", "one");
    let done = run(Task::Recycle(vec![item]), &quiet());
    room.write("in/a.txt", "newer");
    let (bin, _) = in_bin(&done);
    let step = done.undo.unwrap().0;
    let done = run(Task::Back(step.clone()), &quiet());
    assert!(done.message.unwrap().contains("a.txt") && done.changes.is_empty());
    assert_eq!(fs::read_to_string(room.path("in/a.txt")).unwrap(), "newer");
    assert_eq!(fs::read_to_string(&bin).unwrap(), "one");
    // Once the place is free, it works.
    fs::remove_file(room.path("in/a.txt")).unwrap();
    good(&run(Task::Back(step), &quiet()));
    assert_eq!(fs::read_to_string(room.path("in/a.txt")).unwrap(), "one");
}

#[test]
fn deleting_for_good_asks_and_leaves_what_links_lead_to() {
    let room = Room::new("destroy");
    room.write("in/folder/x/y.txt", "two");
    room.junction("in/folder/link", "around");
    room.junction("in/top link", "around/deeper");
    let linked =
        std::os::windows::fs::symlink_dir(room.path("around"), room.path("in/folder/x/symbolic"));
    println!("    symbolic link: {linked:?}");
    let read_only = room.write("in/read only.txt", "x");
    let mut rights = fs::metadata(&read_only.path).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&read_only.path, rights).unwrap();
    let before = room.all("in");
    let items = || {
        vec![
            room.item("in/folder"),
            room.item("in/top link"),
            read_only.clone(),
        ]
    };
    let asked = Arc::default();
    let done = run(Task::Destroy(items()), &answering(false, &asked));
    assert!(done.changes.is_empty() && done.undo.is_none());
    assert_eq!(room.all("in"), before);
    let (done, seen) = run_closing(Task::Destroy(items()), &answering(true, &asked));
    good(&done);
    assert!(seen.is_empty());
    assert_eq!(room.names("in"), [""; 0]);
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert!(
        run(Task::Back(done.undo.unwrap().0), &quiet())
            .message
            .is_some()
    );
}

#[test]
fn a_file_in_use_stays() {
    let room = Room::new("locked");
    let locked = room.write("in/locked.txt", "mine");
    room.write("in/folder/locked too.txt", "mine");
    let alone = |path| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap()
    };
    let held = [
        alone(&locked.path),
        alone(&room.path("in/folder/locked too.txt")),
    ];
    for (i, task) in [
        Task::Recycle(vec![locked.clone()]),
        Task::Recycle(vec![room.item("in/folder")]),
        Task::Destroy(vec![locked.clone()]),
        Task::Destroy(vec![room.item("in/folder")]),
        Task::Move(vec![locked.clone()], room.path("out")),
        Task::Rename(locked.clone(), "other.txt".encode_utf16().collect()),
        Task::Copy(vec![locked.clone()], room.path("out")),
    ]
    .into_iter()
    .enumerate()
    {
        let (done, _) = run_closing(task, &answering(true, &Arc::default()));
        assert!(
            done.changes.is_empty() && done.message.is_some(),
            "{i}: {done:?}"
        );
        assert!(locked.path.exists() && room.path("in/folder/locked too.txt").exists());
        assert!(room.names("out").is_empty(), "{i}");
    }
    drop(held);
    assert_eq!(fs::read_to_string(&locked.path).unwrap(), "mine");
}

#[test]
fn nothing_is_replaced_without_an_answer() {
    let room = Room::new("conflict");
    room.write("in/a.txt", "new");
    room.write("in/A folder/b.txt", "new");
    room.write("out/A.TXT", "old");
    room.write("out/a FOLDER/b.txt", "old");
    room.write("out/a FOLDER/c.txt", "old");
    let (before, after) = (room.all("in"), room.all("out"));
    for name in ["in/a.txt", "in/A folder"] {
        for moving in [false, true] {
            let (items, to) = (vec![room.item(name)], room.path("out"));
            let task = if moving {
                Task::Move(items, to)
            } else {
                Task::Copy(items, to)
            };
            let (done, seen) = run_closing(task, &quiet());
            assert!(!seen.is_empty(), "Windows did not ask");
            assert_eq!(
                (room.all("in"), room.all("out")),
                (before.clone(), after.clone())
            );
            assert!(done.message.is_some());
            assert!(!matches!(
                done.undo,
                Some((Step::Recycle(..) | Step::Move(_), _))
            ));
        }
    }
    let item = room.item("in/a.txt");
    room.write("in/b.txt", "other");
    let done = run(
        Task::Rename(item, "B.txt".encode_utf16().collect()),
        &quiet(),
    );
    assert_eq!(done.message.as_deref(), Some(words::names::TAKEN.now()));
    assert_eq!(fs::read_to_string(room.path("in/b.txt")).unwrap(), "other");
}

#[test]
fn copies() {
    let room = Room::new("copy");
    let a = room.write("in/a.tar.gz", "one");
    room.write("in/folder/x/y.txt", "two");
    let items = || vec![a.clone(), room.item("in/folder")];
    let done = run(Task::Copy(items(), room.path("out")), &quiet());
    good(&done);
    assert_eq!(room.all("in"), room.all("out"));
    let step = done.undo.clone().unwrap().0;
    // A copy that someone has worked on stays.
    room.write("out/folder/x/more.txt", "work");
    let refused = run(Task::Back(step.clone()), &quiet());
    assert!(refused.message.unwrap().contains("folder") && refused.changes.is_empty());
    assert_eq!(room.names("out"), ["a.tar.gz", "folder"]);
    fs::remove_file(room.path("out/folder/x/more.txt")).unwrap();
    let done = run(Task::Back(step), &quiet());
    good(&done);
    assert!(room.names("out").is_empty());
    in_bin(&done);
    good(&undo(done));
    assert_eq!(room.all("in"), room.all("out"));
    // Beside itself it gets another name.
    let done = run(Task::Copy(items(), room.path("in")), &quiet());
    good(&done);
    println!("    names of copies: {:?}", room.names("in"));
    assert_eq!(room.names("in").len(), 4);
    good(&undo(done));
    assert_eq!(room.names("in"), ["a.tar.gz", "folder"]);
}

#[test]
fn moves() {
    let room = Room::new("move");
    room.write("in/a.txt", "one");
    room.write("in/folder/x/y.txt", "two");
    room.junction("in/link", "around");
    let before = room.all("in");
    let items = vec![
        room.item("in/a.txt"),
        room.item("in/folder"),
        room.item("in/link"),
    ];
    let done = run(Task::Move(items, room.path("out")), &quiet());
    good(&done);
    assert!(room.names("in").is_empty());
    assert_eq!(room.all("out"), before);
    let step = done.undo.unwrap().0;
    room.write("in/folder", "in the way");
    let refused = run(Task::Back(step.clone()), &quiet());
    assert!(refused.message.is_some() && room.names("out").len() == 3);
    fs::remove_file(room.path("in/folder")).unwrap();
    let done = run(Task::Back(step), &quiet());
    good(&done);
    assert_eq!(room.all("in"), before);
    good(&undo(done));
    assert_eq!(room.all("out"), before);
    let here = run(
        Task::Move(vec![room.item("out/a.txt")], room.path("out")),
        &quiet(),
    );
    assert!(here.message.is_some() && here.undo.is_none());
}

#[test]
fn names() {
    let room = Room::new("names");
    let item = room.write("in/a.txt", "one");
    let to = |name: &str| name.encode_utf16().collect::<Vec<u16>>();
    let done = run(Task::Rename(item, to("Città è.md")), &quiet());
    good(&done);
    assert_eq!(room.names("in"), ["Città è.md"]);
    let done = undo(done);
    assert_eq!(room.names("in"), ["a.txt"]);
    undo(done);
    let done = run(
        Task::Rename(room.item("in/Città è.md"), to("CITTÀ È.MD")),
        &quiet(),
    );
    good(&done);
    assert_eq!(room.names("in"), ["CITTÀ È.MD"]);
    good(&undo(done));
    assert_eq!(room.names("in"), ["Città è.md"]);
    for bad in ["", "a?", "nul", "x.", "a\\b", "..", "C:x"] {
        let done = run(Task::Rename(room.item("in/Città è.md"), to(bad)), &quiet());
        assert!(done.message.is_some() && done.changes.is_empty(), "{bad}");
    }
    assert_eq!(room.names("in"), ["Città è.md"]);

    let first = run(Task::NewFolder(room.path("in")), &quiet());
    let second = run(Task::NewFolder(room.path("in")), &quiet());
    good(&second);
    assert_eq!(
        room.names("in"),
        ["Città è.md", "New folder", "New folder (2)"]
    );
    // Something was put in the first one, so only the second goes.
    room.write("in/New folder/x.txt", "x");
    assert!(
        run(Task::Back(first.undo.unwrap().0), &quiet())
            .message
            .is_some()
    );
    good(&undo(second));
    assert_eq!(room.names("in"), ["Città è.md", "New folder"]);
}

#[test]
fn a_folder_never_goes_into_itself() {
    let room = Room::new("itself");
    room.write("in/folder/deep/x.txt", "x");
    room.junction("in/way in", "in/folder/deep");
    let before = room.all("in");
    let item = || vec![room.item("in/folder")];
    for to in ["in/folder", "in/folder/deep", "in/FOLDER/deep", "in/way in"] {
        for task in [
            Task::Copy(item(), room.path(to)),
            Task::Move(item(), room.path(to)),
        ] {
            let done = run(task, &quiet());
            assert!(done.message.unwrap().contains("itself"), "{to}");
            assert_eq!(room.all("in"), before);
        }
    }
    // Copying a link would copy what it leads to.
    let done = run(
        Task::Copy(vec![room.item("in/way in")], room.path("out")),
        &quiet(),
    );
    assert!(done.message.is_some() && room.names("out").is_empty());
}

#[test]
fn what_is_not_as_expected_stays() {
    let room = Room::new("strange");
    let a = room.write("in/a.txt", "one");
    let gone = Item {
        path: room.path("in/gone.txt"),
        folder: false,
    };
    let wrong = Item {
        path: a.path.clone(),
        folder: true,
    };
    // Only the long form of a path makes such a name. Without it, Windows means "a.txt".
    let dotted = format!(r"\\?\{}.", a.path.display());
    fs::write(&dotted, "two").unwrap();
    let dotted = Item {
        path: format!("{}.", a.path.display()).into(),
        folder: false,
    };
    let before = room.all("in");
    for bad in [gone, wrong, dotted.clone()] {
        // Another name is the one thing that such a file can get; see below.
        let tasks = if bad == dotted { 4 } else { 5 };
        for (i, task) in [
            Task::Recycle(vec![a.clone(), bad.clone()]),
            Task::Destroy(vec![a.clone(), bad.clone()]),
            Task::Move(vec![a.clone(), bad.clone()], room.path("out")),
            Task::Copy(vec![a.clone(), bad.clone()], room.path("out")),
            Task::Rename(bad.clone(), "new".encode_utf16().collect()),
        ]
        .into_iter()
        .take(tasks)
        .enumerate()
        {
            let done = run(task, &quiet());
            assert!(
                done.message.is_some() && done.changes.is_empty(),
                "{i} {bad:?}"
            );
            assert_eq!(room.all("in").len(), before.len());
            assert!(room.names("out").is_empty());
        }
    }
    let read = |path: &str| fs::read_to_string(path).unwrap();
    let whole = format!(r"\\?\{}.", a.path.display());
    let taken = Task::Rename(dotted.clone(), "a.txt".encode_utf16().collect());
    assert!(run(taken, &quiet()).message.is_some());
    let named = run(
        Task::Rename(dotted, "new".encode_utf16().collect()),
        &quiet(),
    );
    good(&named);
    assert_eq!(room.names("in"), ["a.txt", "new"]);
    assert_eq!(read(room.path("in/new").to_str().unwrap()), "two");
    assert_eq!(read(a.path.to_str().unwrap()), "one");
    good(&undo(named));
    assert_eq!((room.all("in"), read(&whole)), (before, "two".into()));
    fs::remove_file(&whole).unwrap();
    let nowhere = run(Task::Copy(vec![a], room.path("nowhere")), &quiet());
    assert!(nowhere.message.is_some() && !room.path("nowhere").exists());
}

#[test]
fn places_of_windows_are_protected() {
    // Only asks; nothing is done to them.
    let check = |path: &Path| {
        let item = Item {
            path: path.into(),
            folder: true,
        };
        check_protected(&[item]).is_err()
    };
    let known = |id| shell::known_folder(id, KF_FLAG_DONT_VERIFY).unwrap();
    let windows = known(&FOLDERID_Windows);
    for path in [
        windows.clone(),
        windows.join("System32"),
        known(&FOLDERID_Profile),
        known(&FOLDERID_Desktop),
        known(&FOLDERID_ProgramFiles),
        known(&FOLDERID_ProgramFilesX86),
        windows.parent().unwrap().into(),
        windows.parent().unwrap().join("Users"),
    ] {
        assert!(check(&path), "{path:?}");
    }
    let room = Room::new("protected");
    assert!(!check(&room.path("in")));
    // Another way to the same place.
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(room.path("in/w"))
        .arg(&windows)
        .output();
    assert!(made.unwrap().status.success());
    assert!(check(&room.path("in/w/System32")));
    assert!(!check(&room.path("in/w")), "the link itself is not Windows");
    // And one to the drive, where the way there ends with a backslash.
    let drive = windows.parent().unwrap();
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(room.path("in/c"))
        .arg(drive)
        .output();
    assert!(made.unwrap().status.success());
    assert!(check(&room.path("in/c/Users")));
    assert!(check(&room.path("in/c/Windows")));
    assert!(check(&room.path("in/c/Program Files")));
    assert!(!check(&drive.join("comet-0.8.10")));
    // In the short form of old times, where Windows still makes such names.
    let short = drive.join("PROGRA~1");
    assert!(!short.exists() || check(&short));
    // The message names the folder that it is about.
    let says = |path: PathBuf| {
        let folder = true;
        check_protected(&[Item { path, folder }]).unwrap_err()
    };
    let named = |path: &Path| path.display().to_string();
    assert!(says(windows.join("System32")).contains(&named(&windows)));
    let holds = known(&FOLDERID_Profile).join("AppData");
    assert!(says(holds.clone()).contains(&named(&holds)));
    assert!(!says(windows.clone()).contains(&named(&windows)));
}

#[test]
fn very_long_paths() {
    let room = Room::new("long");
    let mut deep = room.path("in");
    for i in 0..6 {
        deep.push(format!(
            "a folder with a rather long name, number {i} of six"
        ));
    }
    fs::create_dir_all(&deep).unwrap();
    let file = deep.join("a file at the end of a long path.txt");
    fs::write(&file, "deep").unwrap();
    println!("    length {}", file.as_os_str().len());
    let item = Item {
        path: file.clone(),
        folder: false,
    };
    let before = room.all("in");
    // Whether it works is up to Windows. Nothing may get lost, and whatever worked can be undone.
    let (done, _) = run_closing(Task::Copy(vec![item.clone()], room.path("out")), &quiet());
    println!("    copy: {:?}", room.names("out"));
    assert_eq!(room.all("in"), before);
    if !done.changes.is_empty() {
        undo(done);
    }
    for task in [
        Task::Rename(item.clone(), "other.txt".encode_utf16().collect()),
        Task::Move(vec![item.clone()], room.path("out")),
        Task::Recycle(vec![item.clone()]),
        Task::NewFolder(deep.clone()),
    ] {
        let (done, _) = run_closing(task, &answering(false, &Arc::default()));
        println!("    worked: {}", !done.changes.is_empty());
        if done.changes.is_empty() {
            assert!(done.message.is_some());
        } else {
            good(&undo(done));
        }
        assert_eq!(room.all("in"), before);
    }
}

#[test]
fn stopped_halfway() {
    let room = Room::new("stopped");
    for i in 0..6000 {
        let folder = format!("in/many/{}", i / 500);
        if i % 500 == 0 {
            fs::create_dir_all(room.path(&folder)).unwrap();
        }
        fs::write(
            room.path(&format!("{folder}/{i}.txt")),
            format!("{i}").repeat(2000),
        )
        .unwrap();
    }
    let before = room.all("in");
    let files: HashSet<&String> = before.iter().collect();
    // Windows counts first, for longer at some times than at others. Stopped while it does, it has
    // copied nothing, and then it is tried again and stopped later.
    for wait in [100, 300, 600, 1000, 1500] {
        let started = Instant::now();
        let items = vec![room.item("in/many")];
        let closer = Closer::start(Duration::from_millis(wait));
        let done = run(Task::Copy(items, room.path("out")), &quiet());
        println!("    {:?}, {:?}, {done:?}", started.elapsed(), closer.seen());
        assert_eq!(room.all("in"), before);
        let copied = room.all("out");
        println!("    {} of {} were copied", copied.len(), before.len());
        // Every file that is there is a whole one.
        assert!(copied.iter().all(|c| files.contains(c)));
        if copied.len() == before.len() {
            return;
        }
        assert!(done.message.is_some());
        if room.names("out").is_empty() {
            assert!(done.undo.is_none() && done.changes.is_empty());
            continue;
        }
        // The part that is there can go away again.
        good(&undo(done));
        assert!(room.names("out").is_empty());
        return;
    }
    panic!("it was always stopped before anything was copied");
}

/// A server has no Recycle Bin. This one is the same machine.
#[test]
fn where_there_is_no_bin() {
    let room = Room::new("server");
    for i in 0..3 {
        room.write(&format!("in/{i}.txt"), "one");
    }
    let root = room.root.to_str().unwrap();
    let root = PathBuf::from(format!(r"\\localhost\{}${}", &root[..1], &root[2..]));
    if !root.join("in").is_dir() {
        println!("    this machine does not offer its drives to itself");
        return;
    }
    let items = || {
        (0..3)
            .map(|i| Item {
                path: root.join(format!("in\\{i}.txt")),
                folder: false,
            })
            .collect()
    };
    let asked = Arc::default();
    let (done, _) = run_closing(Task::Recycle(items()), &answering(false, &asked));
    assert_eq!(room.names("in").len(), 3);
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert!(done.changes.is_empty() && done.undo.is_none());
    let (done, _) = run_closing(Task::Recycle(items()), &answering(true, &asked));
    assert!(room.names("in").is_empty());
    assert!(matches!(done.undo, Some((Step::Never(_), _))));
}

/// The same folder as a server shows it, if this machine does that.
fn as_server(room: &Room) -> Option<PathBuf> {
    let root = room.root.to_str().unwrap();
    let server = PathBuf::from(format!(r"\\localhost\{}${}", &root[..1], &root[2..]));
    if server.join("in").is_dir() {
        return Some(server);
    }
    println!("    this machine does not offer its drives to itself");
    None
}

/// Undoing a copy where there is no Recycle Bin asks first, and only a yes deletes, and only what was made here.
#[test]
fn undoing_a_copy_without_a_bin_asks() {
    let room = Room::new("undo server");
    let Some(server) = as_server(&room) else {
        return;
    };
    room.write("in/a.txt", "one");
    room.write("in/folder/deep/b.txt", "two");
    room.write("out/other.txt", "not ours");
    let before = room.all("in");
    let copy = || {
        let items = vec![room.item("in/a.txt"), room.item("in/folder")];
        let done = run(Task::Copy(items, server.join("out")), &quiet());
        good(&done);
        done.undo.unwrap().0
    };
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let questions = || asked.lock().unwrap().len();

    // No, and once more no.
    let mut step = copy();
    let copied = room.all("out");
    for time in 1..=2 {
        let (done, seen) = run_closing(Task::Back(step), &answering(false, &asked));
        assert!(done.changes.is_empty() && done.undo.is_none() && done.message.is_none());
        assert!(done.declined && questions() == time && seen.is_empty());
        assert_eq!(room.all("out"), copied);
        step = done.left.expect("it can be asked again");
        assert_eq!(step.len(), 2);
    }
    // Yes takes away the copies and nothing else.
    let (done, seen) = run_closing(Task::Back(step), &answering(true, &asked));
    good(&done);
    assert!(questions() == 3 && seen.is_empty(), "only we ask: {seen:?}");
    assert!(asked.lock().unwrap()[2].contains("2 copies"));
    assert!(done.changes.len() == 2 && done.left.is_none() && done.undo.is_none());
    assert_eq!(room.names("out"), ["other.txt"]);
    assert_eq!(room.all("in"), before);

    // One that was changed before is not even asked about, and neither are the others.
    let step = copy();
    room.write("out/folder/deep/b.txt", "worked on");
    let copied = room.all("out");
    let done = run(Task::Back(step), &quiet());
    assert!(done.message.unwrap().contains("folder") && done.left.is_none());
    assert_eq!(room.all("out"), copied);
    fs::remove_dir_all(room.path("out/folder")).unwrap();
    fs::remove_file(room.path("out/a.txt")).unwrap();

    // Changed, added to, or replaced by another file while the question is there.
    for way in 0..3 {
        let step = copy();
        let (file, inside) = (room.path("out/a.txt"), room.path("out/folder/deep/new.txt"));
        let aside = room.path("out/aside.txt");
        let desk = Desk {
            owner: HWND::default(),
            ask: Box::new(move |_, _| {
                match way {
                    0 => fs::write(&file, "worked on").unwrap(),
                    1 => fs::write(&inside, "new").unwrap(),
                    _ => {
                        fs::rename(&file, &aside).unwrap();
                        fs::write(&file, "one").unwrap();
                    }
                }
                true
            }),
            ..quiet()
        };
        let (done, _) = run_closing(Task::Back(step), &desk);
        assert!(done.message.is_some() && done.changes.is_empty() && done.left.is_none());
        assert!(room.path("out/a.txt").exists() && room.path("out/folder/deep/b.txt").exists());
        assert_eq!(room.path("out/folder/deep/new.txt").exists(), way == 1);
        assert_eq!(room.path("out/aside.txt").exists(), way == 2);
        assert_eq!(room.all("in"), before);
        fs::remove_dir_all(room.path("out/folder")).unwrap();
        for name in ["out/a.txt", "out/aside.txt"] {
            let _ = fs::remove_file(room.path(name));
        }
    }
    assert_eq!(room.names("out"), ["other.txt"]);
}

#[test]
fn undoing_a_new_folder_without_a_bin_asks() {
    let room = Room::new("folder server");
    let Some(server) = as_server(&room) else {
        return;
    };
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let new = || {
        run(Task::NewFolder(server.join("in")), &quiet())
            .undo
            .unwrap()
            .0
    };
    let (done, _) = run_closing(Task::Back(new()), &answering(false, &asked));
    assert!(done.declined && room.names("in") == [words::common::NEW_FOLDER.now()]);
    let (done, seen) = run_closing(Task::Back(done.left.unwrap()), &answering(true, &asked));
    good(&done);
    assert!(room.names("in").is_empty() && seen.is_empty());
    let asked = asked.lock().unwrap();
    assert!(asked.len() == 2 && asked[0].contains("new folder “New folder”"));
    // Something is in it now.
    let step = new();
    room.write("in/New folder/x.txt", "x");
    let done = run(Task::Back(step), &quiet());
    assert!(done.message.is_some() && room.path("in/New folder/x.txt").exists());
}

/// Some copies have a Recycle Bin and others have none. What came back from there may be an original and is never
/// deleted for good.
#[test]
fn undoing_with_and_without_a_bin() {
    let room = Room::new("undo mixed");
    let Some(server) = as_server(&room) else {
        return;
    };
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    for yes in [false, true] {
        for name in ["a", "b", "c"] {
            room.write(&format!("out/{name}.txt"), name);
        }
        let on_server = [server.join("out\\b.txt"), server.join("out\\c.txt")];
        let here = room.path("out/a.txt");
        let paths = || {
            [&here, &on_server[0], &on_server[1]]
                .into_iter()
                .map(|p| p.as_path())
        };
        let (done, _) = run_closing(
            Task::Back(made(paths(), New::Copies)),
            &answering(yes, &asked),
        );
        assert!(!here.exists(), "it is in the Recycle Bin");
        assert!(asked.lock().unwrap().last().unwrap().contains("2 copies"));
        in_bin(&done);
        if yes {
            good(&done);
            assert!(room.names("out").is_empty() && done.left.is_none());
        } else {
            assert_eq!(room.names("out"), ["b.txt", "c.txt"]);
            assert!(done.message.is_some() && done.left.as_ref().unwrap().len() == 2);
        }
        good(&undo(done));
        assert_eq!(fs::read_to_string(&here).unwrap(), "a");
    }
    // Deleting again what was brought back.
    room.write("out/b.txt", "b");
    let step = made(
        [server.join("out\\b.txt").as_path()].into_iter(),
        New::Returned,
    );
    let (done, _) = run_closing(Task::Back(step), &quiet());
    assert!(done.message.is_some() && done.changes.is_empty() && done.left.is_none());
    assert_eq!(room.names("out"), ["a.txt", "b.txt"]);
}

/// Some items go to the Recycle Bin and others cannot. Whatever happens while the question about the
/// others is there, the first ones can be brought back, and nothing else is deleted.
#[test]
fn what_went_to_the_bin_is_not_forgotten() {
    let room = Room::new("mixed");
    let root = room.root.to_str().unwrap();
    let server = PathBuf::from(format!(r"\\localhost\{}${}", &root[..1], &root[2..]));
    if !server.join("in").is_dir() {
        println!("    this machine does not offer its drives to itself");
        return;
    }
    for gone in [false, true] {
        let first = room.write("in/a.txt", "one");
        room.write("in/b.txt", "two");
        room.write("in/c.txt", "three");
        let on_server = |name: &str| Item {
            path: server.join("in").join(name),
            folder: false,
        };
        let items = vec![first, on_server("b.txt"), on_server("c.txt")];
        let (b, aside) = (room.path("in/b.txt"), room.path("out/aside.txt"));
        let desk = Desk {
            owner: HWND::default(),
            ask: Box::new(move |_, _| {
                fs::rename(&b, &aside).unwrap();
                if !gone {
                    fs::write(&b, "another one").unwrap();
                }
                true
            }),
            ..quiet()
        };
        let (done, _) = run_closing(Task::Recycle(items), &desk);
        assert!(!room.path("in/a.txt").exists() && room.path("in/c.txt").exists());
        assert!(done.message.is_some(), "it says that not all was deleted");
        in_bin(&done);
        if gone {
            // It is no longer there, but not because of us.
            assert!(!room.path("in/b.txt").exists());
        } else {
            let text = fs::read_to_string(room.path("in/b.txt")).unwrap();
            assert_eq!(text, "another one");
        }
        assert_eq!(
            fs::read_to_string(room.path("out/aside.txt")).unwrap(),
            "two"
        );
        good(&undo(done));
        assert_eq!(fs::read_to_string(room.path("in/a.txt")).unwrap(), "one");
        for name in ["in/a.txt", "in/c.txt", "out/aside.txt"] {
            fs::remove_file(room.path(name)).unwrap();
        }
        let _ = fs::remove_file(room.path("in/b.txt"));
    }
}

/// An operation that had to wait does nothing when an item or the folder is another one by then.
#[test]
fn what_waits_is_looked_at_again() {
    let room = Room::new("waiting");
    room.write("in/a.txt", "one");
    room.write("in/b.txt", "two");
    let items = || vec![room.item("in/a.txt"), room.item("in/b.txt")];
    let tasks = || {
        [
            Task::Recycle(items()),
            Task::Destroy(items()),
            Task::Copy(items(), room.path("out")),
            Task::Move(items(), room.path("out")),
        ]
    };
    for task in tasks() {
        println!("    {task:?}");
        let waiting = ready(task, true);
        // The same name and size, but another file.
        fs::rename(room.path("in/b.txt"), room.path("in/old.txt")).unwrap();
        room.write("in/b.txt", "TWO");
        let before = room.all("in");
        let done = waiting.run(&quiet());
        assert!(done.message.unwrap().contains("changed"));
        assert!(done.changes.is_empty() && done.undo.is_none());
        assert_eq!(room.all("in"), before);
        assert!(room.names("out").is_empty());
        fs::remove_file(room.path("in/b.txt")).unwrap();
        fs::rename(room.path("in/old.txt"), room.path("in/b.txt")).unwrap();
    }
    for moving in [false, true] {
        let task = match moving {
            true => Task::Move(items(), room.path("out")),
            false => Task::Copy(items(), room.path("out")),
        };
        let waiting = ready(task, true);
        fs::rename(room.path("out"), room.path("old")).unwrap();
        fs::create_dir(room.path("out")).unwrap();
        let done = waiting.run(&quiet());
        assert!(done.message.is_some() && done.changes.is_empty());
        assert!(room.names("out").is_empty() && room.names("in").len() == 2);
        fs::remove_dir(room.path("old")).unwrap();
    }
    // When nothing has changed, all is done as usual.
    let waiting = ready(Task::Copy(items(), room.path("out")), true);
    let done = waiting.run(&quiet());
    good(&done);
    assert_eq!(room.names("out").len(), 2);
}

/// Undoes a step while Windows' questions are answered with Esc.
fn try_back(step: Step) -> Done {
    run_closing(Task::Back(step), &quiet()).0
}

fn alone(path: &Path) -> fs::File {
    let mut how = fs::OpenOptions::new();
    how.read(true).share_mode(0).open(path).unwrap()
}

#[test]
fn undoing_that_fails_can_be_tried_again() {
    let room = Room::new("again");
    room.write("in/a.txt", "one");
    room.write("in/b.txt", "two");
    let before = room.all("in");
    let items = || vec![room.item("in/a.txt"), room.item("in/b.txt")];

    // Moved back, but one of them is in use.
    let done = run(Task::Move(items(), room.path("out")), &quiet());
    good(&done);
    let held = alone(&room.path("out/b.txt"));
    let part = try_back(done.undo.unwrap().0);
    assert!(part.message.is_some());
    assert!(room.path("out/b.txt").exists());
    // What is back is known, and the rest is still to do.
    let moved = part.undo.as_ref().map_or(0, |u| u.1);
    assert_eq!(moved, room.names("in").len());
    let left = part.left.expect("the rest can be tried again");
    assert_eq!(left.len(), 2 - moved);
    drop(held);
    let done = try_back(left);
    good(&done);
    assert!(done.left.is_none());
    assert_eq!(room.all("in"), before);
    assert!(room.names("out").is_empty());

    // The place it was in is taken. Nothing is replaced, and later it works.
    let done = run(Task::Move(items(), room.path("out")), &quiet());
    room.write("in/a.txt", "other");
    let (out, around) = (room.all("out"), room.all("in"));
    let refused = run(Task::Back(done.undo.unwrap().0), &quiet());
    assert!(refused.message.is_some() && refused.changes.is_empty());
    assert_eq!((room.all("out"), room.all("in")), (out, around));
    fs::remove_file(room.path("in/a.txt")).unwrap();
    let done = run(Task::Back(refused.left.unwrap()), &quiet());
    good(&done);
    assert_eq!(room.all("in"), before);

    // What has changed is given up.
    let done = run(Task::Move(items(), room.path("out")), &quiet());
    fs::remove_file(room.path("out/a.txt")).unwrap();
    room.write("out/a.txt", "another one");
    let refused = run(Task::Back(done.undo.unwrap().0), &quiet());
    assert!(refused.message.is_some() && refused.left.is_none());
    assert_eq!(
        fs::read_to_string(room.path("out/a.txt")).unwrap(),
        "another one"
    );
}

#[test]
fn undoing_a_copy_and_a_deletion_can_be_tried_again() {
    let room = Room::new("again bin");
    room.write("in/a.txt", "one");
    room.write("in/b.txt", "two");
    let before = room.all("in");
    let items = || vec![room.item("in/a.txt"), room.item("in/b.txt")];
    let done = run(Task::Copy(items(), room.path("out")), &quiet());
    let held = alone(&room.path("out/a.txt"));
    let part = try_back(done.undo.unwrap().0);
    assert!(room.path("out/a.txt").exists() && part.message.is_some());
    let left = part.left.expect("the rest can be tried again");
    assert_eq!(left.len(), room.names("out").len());
    drop(held);
    good(&try_back(left));
    assert!(room.names("out").is_empty());
    assert_eq!(room.all("in"), before);

    // Out of the Recycle Bin, where one of them is in use.
    let done = run(Task::Recycle(items()), &quiet());
    let (bin, _) = in_bin(&done);
    let held = alone(&bin);
    let part = try_back(done.undo.unwrap().0);
    let left = part.left.expect("the rest can be tried again");
    assert!(bin.exists() && left.len() == 2 - room.names("in").len());
    drop(held);
    good(&try_back(left));
    assert_eq!(room.all("in"), before);
}

/// Only where `scripts/files.ps1` runs, and only with a folder that is made here.
#[test]
fn inside_the_folder_of_programs_nothing_happens_without_a_yes() {
    if std::env::var_os("FILE_EXPLORER_TEST_DRIVE").is_none() {
        println!("    not here");
        return;
    }
    let known = |id| shell::known_folder(id, KF_FLAG_DONT_VERIFY).unwrap();
    for programs in [
        known(&FOLDERID_ProgramFiles),
        known(&FOLDERID_ProgramFilesX86),
    ] {
        let room = Room::at(&programs, "programs");
        let temporary = short(&temporary());
        let named =
            |what| temporary.join(format!("file-explorer-test-{}-{what}", std::process::id()));
        let (away, way) = (named("away"), named("way"));
        fs::create_dir(&away).unwrap();
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&way, &room.root])
            .output();
        assert!(made.unwrap().status.success());
        let folder = room.path("in/old program");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "one").unwrap();
        let single = room.write("in/b.txt", "two");
        let old = Item {
            path: folder.clone(),
            folder: true,
        };
        let through = Item {
            path: way.join("in").join("b.txt"),
            folder: false,
        };
        let before = room.all("in");
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let questions = || std::mem::take(&mut *asked.lock().unwrap());
        let new_name = || "new".encode_utf16().collect::<Vec<u16>>();
        for item in [&old, &single, &through] {
            for task in [
                Task::Recycle(vec![item.clone()]),
                Task::Destroy(vec![item.clone()]),
                Task::Move(vec![item.clone()], away.clone()),
                Task::Rename(item.clone(), new_name()),
            ] {
                let told = format!("{task:?}");
                let done = run(task, &answering(false, &asked));
                assert!(done.changes.is_empty() && done.undo.is_none(), "{told}");
                assert_eq!(done.message, None, "{told}");
                let questions = questions();
                assert_eq!(questions.len(), 1, "{told}");
                let programs = programs.display().to_string();
                assert!(questions[0].contains(&programs), "{questions:?}");
                assert!(questions[0].contains(&name_of(&item.path)));
                assert_eq!(room.all("in"), before, "{told}");
            }
        }
        // What always stays is refused as before, also beside something that would only be asked about.
        for never in [
            programs.clone(),
            known(&FOLDERID_Windows).join("System32"),
            known(&FOLDERID_Desktop),
        ] {
            let never = Item {
                path: never,
                folder: true,
            };
            for task in [
                Task::Recycle(vec![old.clone(), never.clone()]),
                Task::Destroy(vec![old.clone(), never.clone()]),
                Task::Move(vec![old.clone(), never.clone()], away.clone()),
            ] {
                let done = run(task, &quiet());
                assert!(done.message.is_some() && done.changes.is_empty());
                assert_eq!(room.all("in"), before);
            }
        }
        // With a yes it works, and undoing asks as well.
        let done = run(
            Task::Rename(old.clone(), new_name()),
            &answering(true, &asked),
        );
        good(&done);
        assert_eq!((questions().len(), room.path("in/new").exists()), (1, true));
        let no = run(Task::Back(done.undo.unwrap().0), &answering(false, &asked));
        assert!(no.declined && no.changes.is_empty() && room.path("in/new").exists());
        assert_eq!(questions().len(), 1);
        good(&run(Task::Back(no.left.unwrap()), &answering(true, &asked)));
        assert_eq!((questions().len(), room.all("in")), (1, before.clone()));
        let done = run(
            Task::Move(vec![old.clone()], away.clone()),
            &answering(true, &asked),
        );
        good(&done);
        assert!(!folder.exists() && away.join("old program/a.txt").exists());
        assert_eq!(questions().len(), 1);
        // Coming back takes nothing away there.
        good(&undo(done));
        assert_eq!(room.all("in"), before);
        let done = run(Task::Recycle(vec![old.clone()]), &answering(true, &asked));
        good(&done);
        assert_eq!((questions().len(), folder.exists()), (1, false));
        let back = undo(done);
        good(&back);
        assert_eq!(room.all("in"), before);
        // Deleting it once more, with Ctrl+Y.
        let no = run(Task::Back(back.undo.unwrap().0), &answering(false, &asked));
        assert!(no.declined && no.left.is_some() && folder.exists());
        assert_eq!(questions().len(), 1);
        good(&run(Task::Destroy(vec![old]), &answering(true, &asked)));
        assert_eq!((questions().len(), folder.exists()), (1, false));
        // Only the link itself.
        fs::remove_dir(&way).unwrap();
        fs::remove_dir(&away).unwrap();
    }
}

/// Folders right in the root of a drive are deleted, renamed and moved like others. Only where `scripts/files.ps1` runs, and only
/// with a folder that is made here.
#[test]
fn a_folder_in_the_root_of_a_drive() {
    let Some(small) = std::env::var_os("FILE_EXPLORER_TEST_DRIVE").map(PathBuf::from) else {
        println!("    there is no small drive");
        return;
    };
    let windows = shell::known_folder(&FOLDERID_Windows, KF_FLAG_DONT_VERIFY).unwrap();
    for drive in [windows.parent().unwrap(), &small] {
        let room = Room::at(drive, "root");
        let named =
            |what: &str| drive.join(format!("file-explorer-test-{}-{what}", std::process::id()));
        let folder = |path: PathBuf| Item { path, folder: true };
        let (one, two) = (named("one"), named("two"));
        fs::create_dir(&one).unwrap();
        fs::write(one.join("a.txt"), "inside").unwrap();
        let done = run(Task::Recycle(vec![folder(one.clone())]), &quiet());
        good(&done);
        assert!(!one.exists(), "{one:?}");
        good(&undo(done));
        assert!(one.join("a.txt").exists());
        let name = wide(two.file_name().unwrap());
        good(&run(Task::Rename(folder(one.clone()), name), &quiet()));
        assert!(!one.exists() && two.join("a.txt").exists());
        good(&run(
            Task::Move(vec![folder(two.clone())], room.path("in")),
            &quiet(),
        ));
        assert!(!two.exists());
        let inside = room.path("in").join(two.file_name().unwrap());
        assert_eq!(fs::read_to_string(inside.join("a.txt")).unwrap(), "inside");
    }
}

/// A small extra drive, which `scripts/files.ps1` makes.
#[test]
fn a_small_drive() {
    let Some(drive) = std::env::var_os("FILE_EXPLORER_TEST_DRIVE").map(PathBuf::from) else {
        println!("    there is no small drive");
        return;
    };
    let room = Room::at(&drive, "small");
    let other =
        short(&temporary()).join(format!("file-explorer-test-{}-other", std::process::id()));
    fs::create_dir(&other).unwrap();
    let large = Item {
        path: other.join("large.bin"),
        folder: false,
    };
    fs::write(&large.path, vec![7; 200 << 20]).unwrap();
    // More than there is room for.
    for moving in [false, true] {
        let items = vec![large.clone()];
        let task = match moving {
            true => Task::Move(items, room.path("out")),
            false => Task::Copy(items, room.path("out")),
        };
        let (done, seen) = run_closing(task, &quiet());
        assert!(done.changes.is_empty() && !seen.is_empty());
        assert_eq!(fs::metadata(&large.path).unwrap().len(), 200 << 20);
        assert!(room.names("out").is_empty());
    }
    // Moving to another drive is copying and deleting. What links lead to must survive that.
    room.write("in/folder/a.txt", "one");
    room.junction("in/folder/link", "around");
    let before = room.all("in");
    let done = run(
        Task::Move(vec![room.item("in/folder")], other.clone()),
        &quiet(),
    );
    assert!(done.message.unwrap().contains("link") && done.changes.is_empty());
    assert_eq!(room.all("in"), before);
    fs::remove_dir(room.path("in/folder/link")).unwrap();
    let before = room.all("in");
    let (done, _) = run_closing(
        Task::Move(vec![room.item("in/folder")], other.clone()),
        &quiet(),
    );
    assert_eq!(done.changes.len(), 1, "moved to another drive");
    assert!(room.names("in").is_empty() && other.join("folder/a.txt").exists());
    let (back, _) = run_closing(Task::Back(done.undo.unwrap().0), &quiet());
    good(&back);
    assert_eq!(room.all("in"), before);
    assert!(back.undo.is_some());
    // Too large for the Recycle Bin of so small a drive.
    fs::write(room.path("in/big.bin"), vec![7; 40 << 20]).unwrap();
    let asked = Arc::default();
    let (done, seen) = run_closing(
        Task::Recycle(vec![room.item("in/big.bin")]),
        &answering(false, &asked),
    );
    println!("    too large: {:?}, asked {asked:?}, {seen:?}", done.undo);
    let kept = room.path("in/big.bin").exists();
    assert!(kept || matches!(done.undo, Some((Step::Restore(_), _))));
    assert!(!kept || !asked.lock().unwrap().is_empty() || !seen.is_empty());
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn many_items() {
    let room = Room::new("many");
    let items: Vec<Item> = (0..1000)
        .map(|i| room.write(&format!("in/{i}.txt"), "x"))
        .collect();
    let closer = Closer::start(Duration::from_secs(1000));
    let mut took = Vec::new();
    let mut time = |task| {
        let started = Instant::now();
        let done = run(task, &quiet());
        took.push(started.elapsed().as_millis());
        good(&done);
        done
    };
    let done = time(Task::Recycle(items.clone()));
    assert!(room.names("in").is_empty());
    let done = time(Task::Back(done.undo.unwrap().0));
    assert_eq!(room.names("in").len(), 1000);
    drop(done);
    time(Task::Copy(items.clone(), room.path("out")));
    fs::create_dir(room.path("moved")).unwrap();
    let done = time(Task::Move(items.clone(), room.path("moved")));
    assert_eq!(
        (room.names("in").len(), room.names("moved").len()),
        (0, 1000)
    );
    let done = time(Task::Back(done.undo.unwrap().0));
    assert_eq!(
        (room.names("in").len(), room.names("moved").len()),
        (1000, 0)
    );
    drop(done);
    println!(
        "::notice title=1000 small files, in ms::Recycle Bin, back, copy, move, back: {took:?}"
    );
    println!("    {:?}", closer.seen());
}

#[test]
fn names_that_end_with_a_dot_or_a_space_can_be_changed() {
    let room = Room::new("dots");
    // Beside each is the one that Windows would take for it.
    room.write("in/report", "another");
    fs::create_dir(room.path("in/folder")).unwrap();
    let odd = |name: &str| in_full(&room.path("in").join(name));
    fs::write(odd("report."), "mine").unwrap();
    fs::write(odd("song "), "mine").unwrap();
    fs::create_dir(odd("folder. ")).unwrap();
    let item = |name: &str, folder| Item {
        path: room.path("in").join(name),
        folder,
    };
    let text = |name: &str| name.encode_utf16().collect::<Vec<u16>>();
    // Everything else is refused, and says what helps.
    let now = || {
        let all = fs::read_dir(in_full(&room.path("in"))).unwrap();
        let all = all.map(|e| e.unwrap().path());
        let mut all: Vec<_> = all.map(|p| (name_of(&p), fs::read(&p).ok())).collect();
        all.sort();
        all
    };
    let all = now();
    for task in [
        Task::Recycle(vec![item("report.", false)]),
        Task::Destroy(vec![item("report.", false)]),
        Task::Copy(vec![item("song ", false)], room.path("out")),
        Task::Move(vec![item("folder. ", true)], room.path("out")),
    ] {
        let done = run(task, &quiet());
        assert!(done.message.unwrap().contains("F2") && done.changes.is_empty());
    }
    // A name that is taken stays with whom it belongs to.
    for taken in ["report", "REPORT"] {
        let done = run(Task::Rename(item("report.", false), text(taken)), &quiet());
        assert_eq!(done.message.as_deref(), Some(words::names::TAKEN.now()));
    }
    // What is not there any more, or is something else by now.
    for (name, folder) in [("gone.", false), ("report.", true)] {
        let done = run(Task::Rename(item(name, folder), text("x")), &quiet());
        assert!(done.message.is_some() && done.changes.is_empty());
    }
    assert_eq!(now(), all);
    for (name, folder, new) in [
        ("report.", false, "new.txt"),
        ("song ", false, "song"),
        ("folder. ", true, "other"),
    ] {
        let done = run(Task::Rename(item(name, folder), text(new)), &quiet());
        good(&done);
        let to = Some(room.path("in").join(new));
        assert_eq!(done.changes, [(Some(item(name, folder).path), to)]);
        assert!(!odd(name).exists() && room.path("in").join(new).exists());
        let back = undo(done);
        assert!(odd(name).exists() && !odd(new).exists());
        assert_eq!(now(), all);
        // Once more, and then something else has the old name.
        let again = undo(back);
        assert!(!odd(name).exists() && odd(new).exists());
        fs::write(odd(name), "third").unwrap();
        let (step, _) = again.undo.unwrap();
        let refused = run(Task::Back(step), &quiet());
        assert!(refused.message.is_some() && refused.left.is_some());
        assert_eq!(fs::read_to_string(odd(name)).unwrap(), "third");
        fs::remove_file(odd(name)).unwrap();
        good(&run(Task::Back(refused.left.unwrap()), &quiet()));
        assert_eq!(now(), all);
    }
    assert_eq!(
        fs::read_to_string(room.path("in/report")).unwrap(),
        "another"
    );
}

#[test]
fn new_files_replace_nothing_and_can_be_undone() {
    let room = Room::new("fresh");
    room.write("like.docx", "a template");
    let kind = |end: &str, fill| Kind {
        end: end.into(),
        title: String::new(),
        name: "New one".into(),
        fill,
    };
    let text = || Task::NewFile(room.path("in"), kind(".txt", Fill::Nothing));
    room.write("in/New one.txt", "mine");
    let first = run(text(), &quiet());
    let second = run(text(), &quiet());
    good(&first);
    good(&second);
    let read = |name: &str| fs::read_to_string(room.path(&format!("in/{name}"))).unwrap();
    let names = ["New one (2).txt", "New one (3).txt", "New one.txt"];
    assert_eq!(room.names("in"), names);
    assert_eq!(
        first.changes,
        [(None, Some(room.path("in/New one (2).txt")))]
    );
    assert_eq!(
        (read(names[0]), read(names[2])),
        (String::new(), "mine".into())
    );
    // With something in it.
    for (fill, inside) in [
        (Fill::Bytes(b"{\\rtf1}".to_vec()), "{\\rtf1}"),
        (Fill::Like(room.path("like.docx")), "a template"),
    ] {
        let done = run(Task::NewFile(room.path("out"), kind(".x", fill)), &quiet());
        good(&done);
        assert_eq!(
            fs::read_to_string(room.path("out/New one.x")).unwrap(),
            inside
        );
        fs::remove_file(room.path("out/New one.x")).unwrap();
    }
    // What cannot be finished leaves nothing behind.
    let gone = Fill::Like(room.path("not there"));
    let done = run(Task::NewFile(room.path("out"), kind(".x", gone)), &quiet());
    assert!(done.message.is_some() && done.undo.is_none() && done.changes.is_empty());
    assert!(room.names("out").is_empty());
    // One that was changed since stays.
    fs::write(room.path("in/New one (3).txt"), "written").unwrap();
    assert!(undo(second).message.is_some());
    assert_eq!(read(names[1]), "written");
}

/// Needs the Recycle Bin.
#[test]
fn undoing_a_new_file_takes_it_away() {
    let room = Room::new("fresh-undo");
    let done = run(
        Task::NewFile(room.path("in"), file_explorer::templates::text()),
        &quiet(),
    );
    good(&done);
    let back = undo(done);
    good(&back);
    assert!(room.names("in").is_empty());
    good(&undo(back));
    assert_eq!(room.names("in"), ["New text document.txt"]);
}

/// Puts things in a new folder, as F7 does.
#[test]
fn a_new_folder_around_files_is_undone_in_one_step() {
    let room = Room::new("enclose");
    room.write("in/trip 1.txt", "one");
    room.write("in/trip 2.txt", "two");
    room.write("in/trip/old.txt", "old");
    room.write("in/other.txt", "other");
    let before = room.all("in");
    let items = vec![room.item("in/trip 1.txt"), room.item("in/trip 2.txt")];
    let mut done = run(Task::Enclose(items, "trip".into()), &quiet());
    good(&done);
    // There is one of that name already.
    assert_eq!(room.names("in"), ["other.txt", "trip", "trip (2)"]);
    assert_eq!(room.names("in/trip (2)"), ["trip 1.txt", "trip 2.txt"]);
    assert!(
        done.changes
            .contains(&(None, Some(room.path("in/trip (2)"))))
    );
    // Its first name belongs to it.
    let item = Item {
        path: room.path("in/trip (2)"),
        folder: true,
    };
    let name = wide("June".as_ref());
    let named = run(Task::Rename(item, name), &quiet());
    good(&named);
    let step = named.undo.unwrap().0;
    assert!(done.undo.as_mut().unwrap().0.takes_name(&step));
    let back = undo(done);
    good(&back);
    assert_eq!(room.all("in"), before);
    // And again, with that name.
    let again = undo(back);
    good(&again);
    assert_eq!(room.names("in/June"), ["trip 1.txt", "trip 2.txt"]);
    // Something else is in the folder by now, so it stays with that.
    room.write("in/June/mine.txt", "mine");
    good(&undo(again));
    assert_eq!(room.names("in/June"), ["mine.txt"]);
    assert_eq!(
        room.names("in"),
        ["June", "other.txt", "trip", "trip 1.txt", "trip 2.txt"]
    );
}

#[test]
fn a_new_folder_around_what_has_to_stay_is_not_made() {
    let room = Room::new("enclose-not");
    room.write("in/a.txt", "a");
    room.write("out/b.txt", "b");
    let before = (room.all("in"), room.all("out"));
    let gone = Item {
        path: room.path("in/gone.txt"),
        folder: false,
    };
    for items in [
        vec![room.item("in/a.txt"), gone],
        vec![room.item("in/a.txt"), room.item("out/b.txt")],
        vec![Item {
            path: std::env::var("SystemRoot").unwrap().into(),
            folder: true,
        }],
    ] {
        let done = run(Task::Enclose(items, "x".into()), &quiet());
        assert!(done.message.is_some() && done.undo.is_none() && done.changes.is_empty());
    }
    assert_eq!((room.all("in"), room.all("out")), before);
}

/// Below this folder nothing has a number, as on some servers and drives.
static NO_NUMBERS: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn without_numbers(path: &Path) -> bool {
    let folder = NO_NUMBERS.lock().unwrap_or_else(PoisonError::into_inner);
    folder.as_ref().is_some_and(|f| path.starts_with(f))
}

#[test]
fn a_new_folder_where_nothing_has_a_number() {
    let room = Room::new("enclose-numbers");
    room.write("in/a 1.txt", "one");
    room.write("in/a 2.txt", "two");
    let items = vec![room.item("in/a 1.txt"), room.item("in/a 2.txt")];
    *NO_NUMBERS.lock().unwrap() = Some(room.path("in"));
    let done = run(Task::Enclose(items, "a".into()), &quiet());
    *NO_NUMBERS.lock().unwrap() = None;
    good(&done);
    assert_eq!(room.names("in"), ["a"]);
    assert_eq!(room.names("in/a"), ["a 1.txt", "a 2.txt"]);
    assert!(done.changes.contains(&(None, Some(room.path("in/a")))));
    // Without numbers nobody can tell later whether these are still the same.
    assert!(matches!(done.undo, Some((Step::Never(_), _))));
}

/// Something that happens in a folder after Windows was told what to do and before it begins.
type Meanwhile = (PathBuf, Box<dyn FnOnce() + Send>);
static MEANWHILE: Mutex<Option<Meanwhile>> = Mutex::new(None);

pub fn meanwhile(given: &[&Path]) {
    let mut waits = MEANWHILE.lock().unwrap_or_else(PoisonError::into_inner);
    // Other tests go on at the same time.
    let Some((_, happens)) = waits.take_if(|w| given.iter().any(|g| g.starts_with(&w.0))) else {
        return;
    };
    drop(waits);
    happens();
}

#[test]
fn looked_up_within_its_folder_it_is_the_same() {
    let _com = Com::start();
    let room = Room::new("finder");
    let deep = (0..7).fold(room.path("in"), |p, i| {
        p.join(format!("{i}{}", "x".repeat(40)))
    });
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("deep.txt"), "x").unwrap();
    for name in [
        "a.txt",
        "~$b.docx",
        ".c",
        "d e.tar.gz",
        "è 😀.txt",
        "progra~1",
        "100%.txt",
        "{x}.lnk",
    ] {
        room.write(&format!("in/{name}"), name);
        room.write(&format!("beyond/{name}"), name);
    }
    room.junction("in/link", "beyond");
    fs::create_dir(room.path("in/folder.{645FF040-5081-101B-9F08-00AA002F954E}")).unwrap();
    let mut all: Vec<PathBuf> = fs::read_dir(room.path("in"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    all.extend(
        fs::read_dir(room.path("in/link"))
            .unwrap()
            .map(|e| e.unwrap().path()),
    );
    all.push(deep.join("deep.txt"));
    // Folders that the shell knows under a second name. They are only looked at.
    for id in [
        &FOLDERID_Desktop,
        &FOLDERID_PublicDesktop,
        &FOLDERID_Documents,
        &FOLDERID_Profile,
    ] {
        let folder = shell::known_folder(id, KF_FLAG_DEFAULT);
        let inside = folder
            .and_then(|f| fs::read_dir(f).ok())
            .into_iter()
            .flatten();
        all.extend(inside.flatten().take(5).map(|e| e.path()));
    }
    let mut finder = Finder::default();
    for path in &all {
        let (one, other) = (bind(path), finder.item(path));
        let near = finder.near.as_ref().unwrap();
        println!("    {} usual {}", path.display(), near.is_usual());
        let (one, other) = match (one, other) {
            (Ok(one), Ok(other)) => (one, other),
            (one, other) => {
                assert_eq!(one.err(), other.err());
                continue;
            }
        };
        let same = unsafe { one.Compare(&other, SICHINT_CANONICAL.0 as u32) };
        assert_eq!(same.unwrap(), 0, "{path:?}");
        assert_eq!(path_of(&one), path_of(&other));
        for what in [
            SFGAO_FOLDER,
            SFGAO_LINK,
            SFGAO_CANDELETE,
            SFGAO_CANMOVE,
            SFGAO_STREAM,
        ] {
            let has = |i: &IShellItem| unsafe { i.GetAttributes(what) }.unwrap_or_default();
            assert_eq!(has(&one), has(&other), "{path:?} {what:?}");
        }
    }
    // The short way is really taken where files usually are.
    let near = shell::Near::of(&mut finder.near, &room.path("in/a.txt")).unwrap();
    assert!(near.is_usual() && near.item(&room.path("in/a.txt")).is_some());
    let gone = room.path("in/gone.txt");
    assert!(finder.item(&gone).is_err());
}

/// Of two with the same name in one task Windows asks about the second. Nothing of either may be lost.
#[test]
fn the_same_name_from_two_folders() {
    for moving in [false, true] {
        let room = Room::new(if moving {
            "twice-moved"
        } else {
            "twice-copied"
        });
        for name in ["one/a", "two/x", "one/x", "two/b"] {
            room.write(&format!("in/{name}.txt"), name);
        }
        let before = room.all("in");
        let items = ["one/a", "two/x", "one/x", "two/b"];
        let items = items.map(|n| room.item(&format!("in/{n}.txt"))).to_vec();
        let to = room.path("out");
        let task = match moving {
            true => Task::Move(items, to),
            false => Task::Copy(items, to),
        };
        let (done, seen) = run_closing(task, &quiet());
        assert!(!seen.is_empty(), "Windows did not ask");
        assert!(done.message.is_some());
        let mut paths = vec!["in/one/a", "in/one/x", "in/two/b", "in/two/x"];
        if moving {
            paths.extend(["out/a", "out/b", "out/x"]);
        }
        let read = |p: &&str| fs::read_to_string(room.path(&format!("{p}.txt"))).ok();
        let mut everything: Vec<String> = paths.iter().filter_map(read).collect();
        println!("    {everything:?}, out {:?}", room.names("out"));
        let x = fs::read_to_string(room.path("out/x.txt")).unwrap();
        assert_eq!(x, "two/x", "the second took its place");
        everything.sort();
        assert_eq!(everything, ["one/a", "one/x", "two/b", "two/x"]);
        good(&undo(done));
        assert!(room.names("out").is_empty());
        assert_eq!(room.all("in"), before);
        assert_eq!(
            fs::read_to_string(room.path("in/one/x.txt")).unwrap(),
            "one/x"
        );
        assert_eq!(
            fs::read_to_string(room.path("in/two/x.txt")).unwrap(),
            "two/x"
        );
    }
}

/// One file goes and one becomes another while Windows already knows what to do.
#[test]
fn what_changes_between_looking_and_doing() {
    for (which, way) in ["copied", "moved", "binned"].into_iter().enumerate() {
        let room = Room::new(&format!("meanwhile-{way}"));
        let names = ["a", "b", "c", "d", "e"];
        let items = names
            .map(|n| room.write(&format!("in/{n}.txt"), n))
            .to_vec();
        let (gone, other) = (room.path("in/b.txt"), room.path("in/c.txt"));
        let happens = move || {
            fs::remove_file(gone).unwrap();
            fs::remove_file(&other).unwrap();
            fs::write(other, "another").unwrap();
        };
        *MEANWHILE.lock().unwrap() = Some((room.path("in"), Box::new(happens)));
        let task = match which {
            0 => Task::Copy(items, room.path("out")),
            1 => Task::Move(items, room.path("out")),
            _ => Task::Recycle(items),
        };
        let (done, _) = run_closing(task, &quiet());
        assert!(MEANWHILE.lock().unwrap().is_none());
        assert!(done.message.is_some(), "{way}: nothing was said");
        println!(
            "    {way}: in {:?}, out {:?}",
            room.names("in"),
            room.names("out")
        );
        // Whatever could be done goes back, and nothing else is touched.
        if let Some((step, _)) = done.undo {
            let back = run(Task::Back(step), &quiet());
            println!("    back: {back:?}");
            good(&back);
        }
        assert!(room.names("out").is_empty());
        assert_eq!(room.names("in"), ["a.txt", "c.txt", "d.txt", "e.txt"]);
        for (name, text) in [("a", "a"), ("c", "another"), ("d", "d"), ("e", "e")] {
            let is = fs::read_to_string(room.path(&format!("in/{name}.txt"))).unwrap();
            assert_eq!(is, text, "{way}");
        }
    }
}

/// Several went in one task, from two folders. Each is known by its number when they go back.
#[test]
fn undo_knows_each_of_several() {
    let room = Room::new("each");
    let names = ["one/a", "two/b", "one/c", "two/d", "one/e"];
    let items = names
        .map(|n| room.write(&format!("in/{n}.txt"), n))
        .to_vec();
    let before = room.all("in");
    let done = run(Task::Move(items, room.path("out")), &quiet());
    good(&done);
    let step = done.undo.unwrap().0;
    let (d, aside) = (room.path("out/d.txt"), room.path("aside.txt"));
    fs::rename(&d, &aside).unwrap();
    fs::write(&d, "another").unwrap();
    let refused = run(Task::Back(step.clone()), &quiet());
    assert!(refused.message.unwrap().contains("d.txt") && refused.changes.is_empty());
    assert_eq!(room.names("out").len(), 5);
    fs::remove_file(&d).unwrap();
    fs::rename(&aside, &d).unwrap();
    good(&run(Task::Back(step), &quiet()));
    assert_eq!(room.all("in"), before);
    for name in names {
        let is = fs::read_to_string(room.path(&format!("in/{name}.txt"))).unwrap();
        assert_eq!(is, name);
    }
}

const MARK: &str = "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/a.zip\r\n";

/// In Wine, other parts of a file are files of their own, with which none of this can be tried.
fn gets_mark(item: &Item, text: &str) -> bool {
    fs::write(part(&item.path), text).unwrap();
    let same = id_of(&part(&item.path)) == id_of(&item.path);
    assert!(same || std::env::var_os("GITHUB_ACTIONS").is_none());
    same
}

#[test]
fn the_mark_of_the_internet_goes_and_comes_back() {
    let room = Room::new("unblock");
    let items: Vec<Item> = ["a.txt", "b with 漢字.txt", "plain.txt", "other.txt"]
        .map(|n| room.write(&format!("in/{n}"), "what is in it"))
        .into();
    let mark = |i: usize| fs::read_to_string(part(&items[i].path)).ok();
    for (i, text) in [(0, MARK), (1, MARK), (3, "[ZoneTransfer]\r\nZoneId=1\r\n")] {
        if !gets_mark(&items[i], text) {
            return;
        }
    }
    let other = format!("{}:mine", items[0].path.display());
    fs::write(&other, "another part").unwrap();
    // An old date, to see that it stays.
    let old = std::time::SystemTime::now() - Duration::from_secs(86_400);
    for item in &items {
        let file = File::options().write(true).open(&item.path).unwrap();
        file.set_modified(old).unwrap();
    }
    let dates = || {
        let date = |i: &Item| i.path.metadata().unwrap().modified().unwrap();
        items.iter().map(date).collect::<Vec<_>>()
    };
    let (before, dated) = (room.all("in"), dates());
    let taken = run(Task::Unblock(items.clone()), &quiet());
    good(&taken);
    assert_eq!([0, 1, 2].map(mark), [None, None, None]);
    // That one is of the local network, with which Windows is not careful.
    assert!(mark(3).is_some());
    assert_eq!(fs::read_to_string(&other).unwrap(), "another part");
    assert_eq!((room.all("in"), dates()), (before.clone(), dated.clone()));
    let back = undo(taken);
    good(&back);
    assert_eq!([0, 1].map(mark), [Some(MARK.into()), Some(MARK.into())]);
    assert_eq!(mark(2), None);
    assert_eq!((room.all("in"), dates()), (before.clone(), dated.clone()));
    let again = undo(back);
    good(&again);
    assert_eq!([0, 1].map(mark), [None, None]);
    // One that is another file by now is not marked, and none is made where there is none.
    fs::remove_file(&items[0].path).unwrap();
    let back = undo(again);
    assert!(back.message.is_some() && back.left.is_none());
    assert_eq!(mark(1), Some(MARK.into()));
    assert!(!items[0].path.exists());
    let taken = run(Task::Unblock(vec![items[1].clone()]), &quiet());
    good(&taken);
    fs::remove_file(&items[1].path).unwrap();
    fs::write(&items[1].path, "new").unwrap();
    let back = undo(taken);
    assert!(back.message.is_some() && back.left.is_none());
    assert_eq!(mark(1), None);
}

#[test]
fn a_file_that_may_not_be_changed_keeps_its_mark() {
    let room = Room::new("unblock-not");
    let items = vec![room.write("in/a.txt", "a"), room.write("in/b.txt", "b")];
    for item in &items {
        if !gets_mark(item, MARK) {
            return;
        }
    }
    let lock = |on: bool| {
        let mut rights = items[0].path.metadata().unwrap().permissions();
        rights.set_readonly(on);
        fs::set_permissions(&items[0].path, rights).unwrap();
    };
    lock(true);
    let done = run(Task::Unblock(items.clone()), &quiet());
    lock(false);
    let read = |i: usize| fs::read_to_string(part(&items[i].path)).ok();
    assert!(done.message.as_ref().unwrap().contains("a.txt"));
    assert_eq!((read(0), read(1)), (Some(MARK.into()), None));
    good(&undo(Done {
        message: None,
        ..done
    }));
    assert_eq!(read(1), Some(MARK.into()));
    // Nothing is left to do.
    let none = vec![room.write("in/c.txt", "c")];
    let done = run(Task::Unblock(none), &quiet());
    assert!(done.message.is_some() && done.undo.is_none());
}

fn marks_of(item: &Item) -> u32 {
    item.path.symlink_metadata().unwrap().file_attributes()
}

fn set_marks(item: &Item, marks: FILE_FLAGS_AND_ATTRIBUTES) {
    unsafe { SetFileAttributesW(&HSTRING::from(item.path.as_os_str()), marks) }.unwrap();
}

#[test]
fn hiding_changes_one_mark_and_goes_back() {
    let room = Room::new("hide");
    let inside = room.write("in/folder/inside.txt", "inside");
    let items = vec![
        room.write("in/a.txt", "a"),
        room.write("in/plain.txt", "no marks at all"),
        room.write("in/locked.txt", "read-only"),
        room.item("in/folder"),
    ];
    set_marks(&items[1], FILE_ATTRIBUTE_NORMAL);
    set_marks(&items[2], FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_ARCHIVE);
    let old = std::time::SystemTime::now() - Duration::from_secs(86_400);
    let file = File::options().write(true).open(&items[0].path).unwrap();
    file.set_modified(old).unwrap();
    drop(file);
    let look = || {
        let all = items.iter().chain([&inside]);
        let one = |i: &Item| {
            let m = i.path.symlink_metadata().unwrap();
            (
                m.file_attributes(),
                m.modified().unwrap(),
                m.created().unwrap(),
            )
        };
        all.map(one).collect::<Vec<_>>()
    };
    let (before, files) = (look(), room.all("in"));
    let hidden = |of: &[(u32, std::time::SystemTime, std::time::SystemTime)]| {
        let mut all = of.to_vec();
        for one in &mut all[..4] {
            one.0 = (one.0 & !FILE_ATTRIBUTE_NORMAL.0) | FILE_ATTRIBUTE_HIDDEN.0;
        }
        all
    };
    let done = run(Task::Hide(items.clone(), true), &choosing(Some(false)).0);
    good(&done);
    assert_eq!(done.undo.as_ref().unwrap().1, 4);
    assert!(
        done.undo
            .as_ref()
            .unwrap()
            .0
            .tells(4)
            .unwrap()
            .contains("hidden")
    );
    assert_eq!((look(), room.all("in")), (hidden(&before), files.clone()));
    let back = undo(done);
    good(&back);
    assert_eq!((look(), room.all("in")), (before.clone(), files.clone()));
    let again = undo(back);
    good(&again);
    assert_eq!(look(), hidden(&before));
    // What was so already is not part of it, so undoing leaves it hidden.
    let nothing = run(Task::Hide(items.clone(), true), &choosing(Some(false)).0);
    assert!(nothing.undo.is_none() && nothing.message.is_none());
    good(&run(Task::Hide(items.clone(), false), &quiet()));
    assert_eq!(look(), before);
    set_marks(&items[2], FILE_ATTRIBUTE_NORMAL);
}

#[test]
fn undoing_hides_no_other_file_of_that_name() {
    let room = Room::new("hide-other");
    let items = vec![room.write("in/a.txt", "a"), room.write("in/b.txt", "b")];
    let done = run(Task::Hide(items.clone(), true), &quiet());
    good(&done);
    fs::rename(&items[0].path, room.path("in/else.txt")).unwrap();
    room.write("in/a.txt", "another one");
    set_marks(&items[0], FILE_ATTRIBUTE_HIDDEN);
    let back = undo(done);
    assert!(back.message.as_ref().unwrap().contains("a.txt"));
    // Trying again could not help.
    assert!(back.left.is_none());
    assert_ne!(marks_of(&items[0]) & FILE_ATTRIBUTE_HIDDEN.0, 0);
    assert_eq!(marks_of(&items[1]) & FILE_ATTRIBUTE_HIDDEN.0, 0);
}

#[test]
fn what_belongs_to_windows_is_not_hidden() {
    let room = Room::new("hide-not");
    let items = vec![room.write("in/a.txt", "a"), room.write("in/b.txt", "b")];
    set_marks(&items[1], FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_HIDDEN);
    for hide in [true, false] {
        let done = run(Task::Hide(items.clone(), hide), &quiet());
        assert!(done.message.unwrap().contains("b.txt") && done.undo.is_none());
    }
    assert_eq!(marks_of(&items[0]) & FILE_ATTRIBUTE_HIDDEN.0, 0);
    let known = |id| shell::known_folder(id, KF_FLAG_DONT_VERIFY);
    let windows = known(&FOLDERID_Windows).unwrap();
    let all = [
        Some(windows.join("System32")),
        Some(windows),
        Some(r"C:\".into()),
        known(&FOLDERID_Documents),
        known(&FOLDERID_Profile),
        known(&FOLDERID_ProgramFiles),
        known(&FOLDERID_ProgramFiles).map(|p| p.join("Common Files")),
    ];
    for path in all.into_iter().flatten().filter(|p| p.is_dir()) {
        let item = Item { path, folder: true };
        let before = marks_of(&item);
        // Also as a part of a selection.
        let both = vec![items[0].clone(), item.clone()];
        let done = run(Task::Hide(both, true), &quiet());
        assert!(done.message.is_some() && done.undo.is_none(), "{item:?}");
        assert_eq!(marks_of(&item), before);
        assert_eq!(marks_of(&items[0]) & FILE_ATTRIBUTE_HIDDEN.0, 0);
    }
}

/// Gives this answer about what is inside of folders, and tells how often it was asked.
fn choosing(answer: Option<bool>) -> (Desk, Arc<Mutex<usize>>) {
    let asked = Arc::new(Mutex::new(0));
    let count = asked.clone();
    let choose = Box::new(move |_: &str, _: &str, _: [&'static str; 2]| {
        *count.lock().unwrap() += 1;
        answer
    });
    let desk = Desk { choose, ..quiet() };
    (desk, asked)
}

/// A folder with some that are hidden already, one of Windows, a link that leads out of it, and a name that only works in full.
fn with_contents(room: &Room) -> (Item, impl Fn() -> Vec<(String, u32)>) {
    for n in ["a.txt", "hidden.txt", "windows.ini", r"deep\down.txt"] {
        room.write(&format!(r"in\folder\{n}"), "x");
    }
    room.write(r"out\other.txt", "x");
    let odd = PathBuf::from(format!(r"\\?\{}.", room.path(r"in\folder\a.txt").display()));
    fs::write(odd, "another one").unwrap();
    set_marks(&room.item(r"in\folder\hidden.txt"), FILE_ATTRIBUTE_HIDDEN);
    let system = FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_ARCHIVE;
    set_marks(&room.item(r"in\folder\windows.ini"), system);
    room.junction(r"in\folder\link", r"out");
    let root = PathBuf::from(format!(r"\\?\{}", room.path("").display()));
    let look = move || {
        let (mut all, mut waiting) = (Vec::new(), vec![root.join("in"), root.join("out")]);
        while let Some(at) = waiting.pop() {
            for entry in fs::read_dir(at).unwrap() {
                let entry = entry.unwrap();
                let marks = entry.metadata().unwrap();
                if entry.file_type().unwrap().is_dir() {
                    waiting.push(entry.path());
                }
                let path = entry.path().strip_prefix(&root).unwrap().to_path_buf();
                let marks = marks.file_attributes() & !FILE_ATTRIBUTE_NORMAL.0;
                all.push((path.display().to_string(), marks));
            }
        }
        all.sort();
        all
    };
    (room.item(r"in\folder"), look)
}

#[test]
fn everything_inside_is_hidden_too_if_the_person_says_so() {
    let room = Room::new("hide-inside");
    let (folder, look) = with_contents(&room);
    let before = look();
    println!("{before:?}");
    let hide = |hide, answer| {
        let (desk, asked) = choosing(answer);
        let done = run(Task::Hide(vec![folder.clone()], hide), &desk);
        (done, *asked.lock().unwrap())
    };
    let hidden = |path: &str| {
        let all = look();
        let found = all.iter().find(|a| a.0 == path).unwrap();
        found.1 & FILE_ATTRIBUTE_HIDDEN.0 != 0
    };
    let (done, asked) = hide(true, None);
    assert!(done.message.is_none() && done.undo.is_none() && asked == 1 && look() == before);
    // Only the folder.
    let (done, asked) = hide(true, Some(false));
    good(&done);
    assert!(hidden(r"in\folder") && !hidden(r"in\folder\a.txt") && asked == 1);
    assert_eq!(done.undo.as_ref().unwrap().1, 1);
    good(&undo(done));
    assert_eq!(look(), before);
    // Everything that is not of Windows, and the link but nothing behind it.
    let (done, _) = hide(true, Some(true));
    good(&done);
    assert!(done.changes.len() == 1 && done.hidden.unwrap().inside);
    let after = look();
    for ((path, was), (_, is)) in before.iter().zip(&after) {
        let stays = path.ends_with(".ini") || path.starts_with("out") || path == "in";
        let mark = if stays { 0 } else { FILE_ATTRIBUTE_HIDDEN.0 };
        assert_eq!(*is, was | mark, "{path}");
    }
    let back = undo(done);
    good(&back);
    assert!(back.changes.len() == 1 && back.hidden.unwrap().inside);
    assert_eq!(look(), before, "what was hidden before stays hidden");
    let again = undo(back);
    good(&again);
    assert_eq!(look(), after);
    // Showing again asks, because something inside is hidden.
    let (done, asked) = hide(false, Some(false));
    good(&done);
    assert!(asked == 1 && !hidden(r"in\folder") && hidden(r"in\folder\a.txt"));
    good(&undo(done));
    let (done, _) = hide(false, Some(true));
    good(&done);
    let none = look().iter().all(|a| a.1 & FILE_ATTRIBUTE_HIDDEN.0 == 0);
    assert!(none, "{:?}", look());
    // Nothing inside is hidden any more.
    good(&hide(true, Some(false)).0);
    assert_eq!(hide(false, Some(true)).1, 0);
    // An empty folder is no question, and neither is a link to a full one.
    fs::create_dir(room.path("in/empty")).unwrap();
    for path in [r"in\empty", r"in\folder\link"] {
        // Wine makes no links.
        if std::env::var_os("GITHUB_ACTIONS").is_none() && !room.path(path).exists() {
            continue;
        }
        let item = room.item(path);
        let item = Item {
            folder: true,
            ..item
        };
        good(&run(Task::Hide(vec![item], true), &quiet()));
        assert!(hidden(path));
    }
}

#[test]
fn hiding_can_be_stopped_halfway_and_goes_back() {
    let room = Room::new("hide-stop");
    let (folder, look) = with_contents(&room);
    let before = look();
    let stopping = |most: usize| {
        let (desk, _) = choosing(Some(true));
        let going = Box::new(move |_, count| count < most);
        Desk { going, ..desk }
    };
    let done = run(Task::Hide(vec![folder.clone()], true), &stopping(3));
    assert!(done.message.as_ref().unwrap().contains("Stopped") && done.left.is_none());
    assert_eq!(done.undo.as_ref().unwrap().1, 3);
    assert_ne!(look(), before);
    let part = undo(done);
    good(&part);
    assert_eq!(look(), before);
    // Undoing can be stopped as well, and the rest is still to be done.
    let all = run(Task::Hide(vec![folder], true), &choosing(Some(true)).0);
    good(&all);
    let (step, count) = all.undo.unwrap();
    let back = run(Task::Back(step), &stopping(2));
    let left = back.left.unwrap();
    assert_eq!((back.undo.unwrap().1, left.len()), (2, count - 2));
    good(&run(Task::Back(left), &quiet()));
    assert_eq!(look(), before);
}
