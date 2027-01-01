//! Tells how long many small files take: with Windows alone, with us around it, and in a quick way without Windows' engine.
//! Only when a commit message contains [look small], on GitHub's machines: what Windows alone deletes here stays in the Recycle Bin.
//! The quick ways are only tried here, and the one for the Recycle Bin writes into a usual folder.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicUsize;

use windows::Win32::Security::{DACL_SECURITY_INFORMATION, GetFileSecurityW, PSECURITY_DESCRIPTOR};

use super::*;
use crate::win::dropping;

/// What part of an operation the time went to.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// Telling Windows what to do.
    Telling,
    /// Waiting until Windows has done it, with what we note meanwhile.
    Windows,
}

static SPENT: Mutex<[Duration; 2]> = Mutex::new([Duration::ZERO; 2]);

pub fn spent(part: Part, time: Duration) {
    SPENT.lock().unwrap_or_else(PoisonError::into_inner)[part as usize] += time;
}

/// What is being done, and since when. Empty when nothing is.
static NOW: Mutex<Option<(String, Instant)>> = Mutex::new(None);

fn now(way: &str) {
    *NOW.lock().unwrap() = Some((way.to_owned(), Instant::now()));
}

/// Nothing here takes minutes. If something does, this tells what, shows the screen and ends everything.
fn watch() {
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let now = NOW.lock().unwrap().clone();
            let Some((way, since)) = now else { continue };
            if since.elapsed() < Duration::from_secs(240) {
                continue;
            }
            println!("== STUCK: {way}, parts so far {:?}", SPENT.lock().unwrap());
            let _ = Command::new("pwsh")
                .args(["-NoProfile", "-File", "scripts/small.ps1", "-Stuck"])
                .arg(std::process::id().to_string())
                .status();
            std::process::exit(3);
        }
    });
}

type Times = BTreeMap<(usize, String), Vec<f64>>;

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

struct Small {
    room: Room,
    count: usize,
    times: Times,
    /// The next free number for a folder.
    next: usize,
}

impl Small {
    fn note(&mut self, way: &str, time: Duration) {
        println!("    {way}: {time:?}");
        let row = self.times.len();
        let known = self.times.keys().find(|k| k.1 == way).map(|k| k.0);
        let key = (known.unwrap_or(row), way.to_owned());
        self.times.entry(key).or_default().push(ms(time));
    }

    fn folder(&mut self, what: &str) -> PathBuf {
        self.next += 1;
        let path = self.room.path(&format!("{what} {}", self.next));
        fs::create_dir(&path).unwrap();
        path
    }

    /// Files of 1 to 32 KB, 8.5 on average.
    fn files(&mut self, what: &str) -> PathBuf {
        let folder = self.folder(what);
        for i in 0..self.count {
            let length = [1, 2, 4, 4, 6, 8, 11, 32][i % 8] * 1024;
            let text = format!("{i} ").repeat(length / 2);
            fs::write(folder.join(format!("file {i:05}.txt")), &text[..length]).unwrap();
        }
        folder
    }

    /// A task of ours, and how long the parts of it took.
    fn ours(&mut self, way: &str, task: Task) -> Done {
        now(way);
        *SPENT.lock().unwrap() = Default::default();
        let start = Instant::now();
        let task = ready(task, false);
        let before = start.elapsed();
        let done = task.run(&quiet());
        let all = start.elapsed();
        assert_eq!(done.message, None, "{way}");
        let [telling, windows] = *SPENT.lock().unwrap();
        self.note(&format!("{way}: Comet"), all);
        self.note(&format!("{way}: - telling Windows"), telling);
        self.note(&format!("{way}: - until Windows is done"), windows);
        let rest = all - telling - windows;
        self.note(&format!("{way}: - our checks and undo"), rest);
        println!("      of these {before:?} to get ready");
        done
    }

    /// The engine of Windows without anything of ours.
    fn windows(
        &mut self,
        way: &str,
        flags: FILEOPERATION_FLAGS,
        items: &[PathBuf],
        each: impl Fn(&IFileOperation, &IShellItem) -> Result<()>,
    ) {
        now(&format!("{way}: Windows alone"));
        let start = Instant::now();
        let _com = Com::start();
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
            op.SetOperationFlags(flags).unwrap();
            for path in items {
                each(&op, &shell::item(path).unwrap()).unwrap();
            }
            op.PerformOperations().unwrap();
            assert!(!op.GetAnyOperationsAborted().unwrap().as_bool());
        }
        self.note(&format!("{way}: Windows alone"), start.elapsed());
    }

    /// As we do it, but Windows gets all files in one list instead of one by one.
    fn at_once(
        &mut self,
        way: &str,
        flags: FILEOPERATION_FLAGS,
        paths: &[PathBuf],
        all: impl Fn(&IFileOperation, &IShellItemArray) -> Result<()>,
    ) {
        now(&format!("{way}: all at once"));
        *SPENT.lock().unwrap() = Default::default();
        let start = Instant::now();
        let _com = Com::start();
        let given: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        let report = perform(&quiet(), flags, &given, |op| {
            let ids = dropping::ids_of(paths).unwrap();
            all(op, &dropping::items_of(&ids).unwrap()).map_err(said)
        });
        let time = start.elapsed();
        let report = report.unwrap();
        // Undoing needs to know of each where it went.
        let told = report.done().iter().filter(|d| d.1.is_some()).count();
        println!("      Windows told of {told}, stopped {}", report.stopped);
        let [telling, windows] = *SPENT.lock().unwrap();
        self.note(&format!("{way}: all at once"), time);
        self.note(&format!("{way}: all at once - telling Windows"), telling);
        self.note(
            &format!("{way}: all at once - until Windows is done"),
            windows,
        );
    }

    /// Something for each file, by so many threads.
    fn quick(
        &mut self,
        way: &str,
        threads: usize,
        items: &[PathBuf],
        each: impl Fn(usize, &Path) + Sync,
    ) {
        now(&format!("{way}: quick"));
        let start = Instant::now();
        let next = AtomicUsize::new(0);
        let work = || {
            while let Some((i, path)) = {
                let i = next.fetch_add(1, Ordering::Relaxed);
                items.get(i).map(|p| (i, p))
            } {
                each(i, path);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..threads {
                scope.spawn(work);
            }
            work();
        });
        let s = if threads == 1 { "" } else { "s" };
        self.note(
            &format!("{way}: quick, {threads} thread{s}"),
            start.elapsed(),
        );
    }

    fn left(&self, folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }
}

fn listed(folder: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(folder).unwrap();
    let mut all: Vec<_> = all.map(|e| e.unwrap().path()).collect();
    all.sort();
    all
}

fn items(paths: &[PathBuf]) -> Vec<Item> {
    let item = |path: &PathBuf| Item {
        path: path.clone(),
        folder: false,
    };
    paths.iter().map(item).collect()
}

/// What a quick way has to look at for each file: what it is, whether the name is free, and who may do what with it.
fn looked_at(from: &Path, to: &Path) {
    assert!(from.symlink_metadata().unwrap().is_file());
    assert!(!exists(to));
    let (mut rights, mut length) = ([0u64; 128], 0);
    let to = PSECURITY_DESCRIPTOR(rights.as_mut_ptr().cast());
    let name = HSTRING::from(from);
    let asked = DACL_SECURITY_INFORMATION.0;
    let good = unsafe { GetFileSecurityW(&name, asked, Some(to), 1024, &mut length) };
    assert!(good.as_bool());
}

fn copy_new(from: &Path, to: &Path) {
    looked_at(from, to);
    unsafe { CopyFileW(&HSTRING::from(from), &HSTRING::from(to), true) }.unwrap();
}

fn rename_new(from: &Path, to: &Path) {
    looked_at(from, to);
    let flags = MOVE_FILE_FLAGS::default();
    unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(to), flags) }.unwrap();
}

fn name(path: &Path) -> &std::ffi::OsStr {
    path.file_name().unwrap()
}

const BIN: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(
    FOFX_RECYCLEONDELETE.0 | FOFX_ADDUNDORECORD.0 | FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0,
);

fn copying(s: &mut Small, from: &Path) {
    let all = listed(from);
    let to = s.folder("copied");
    s.windows("copy", FOF_NOCONFIRMMKDIR, &all, |op, item| unsafe {
        op.CopyItem(item, &shell::item(&to)?, None, None)
    });
    assert_eq!(s.left(&to), s.count);
    let to = s.folder("copied");
    s.windows("copy, no window", FOF_NO_UI, &all, |op, item| unsafe {
        op.CopyItem(item, &shell::item(&to)?, None, None)
    });
    let to = s.folder("copied");
    s.at_once("copy", FOF_NOCONFIRMMKDIR, &all, |op, items| unsafe {
        op.CopyItems(items, &shell::item(&to)?)
    });
    assert_eq!(s.left(&to), s.count);
    for threads in [1, 2, 4, 8] {
        let to = s.folder("copied");
        s.quick("copy", threads, &all, |_, path| {
            copy_new(path, &to.join(name(path)));
        });
        assert_eq!(s.left(&to), s.count);
    }
    let to = s.folder("copied");
    let done = s.ours("copy", Task::Copy(items(&all), to.clone()));
    assert_eq!(s.left(&to), s.count);
    s.ours("undo of copy", Task::Back(done.undo.unwrap().0));
    assert_eq!(s.left(&to), 0);
}

fn copying_a_folder(s: &mut Small, from: &Path) {
    let one = [from.to_path_buf()];
    let to = s.folder("copied");
    s.windows(
        "copy of a folder",
        FOF_NOCONFIRMMKDIR,
        &one,
        |op, item| unsafe { op.CopyItem(item, &shell::item(&to)?, None, None) },
    );
    let to = s.folder("copied");
    let all = listed(from);
    s.quick("copy of a folder", 4, &all, |_, path| {
        copy_new(path, &to.join(name(path)));
    });
    let to = s.folder("copied");
    let item = Item {
        path: from.to_path_buf(),
        folder: true,
    };
    let done = s.ours("copy of a folder", Task::Copy(vec![item], to.clone()));
    assert_eq!(s.left(&to.join(name(from))), s.count);
    s.ours("undo of copy of a folder", Task::Back(done.undo.unwrap().0));
}

fn moving(s: &mut Small, from: &Path) {
    let to = s.folder("moved");
    s.windows(
        "move",
        FOF_NOCONFIRMMKDIR,
        &listed(from),
        |op, item| unsafe { op.MoveItem(item, &shell::item(&to)?, None, None) },
    );
    assert_eq!((s.left(from), s.left(&to)), (0, s.count));
    s.quick("move", 1, &listed(&to), |_, path| {
        rename_new(path, &from.join(name(path)));
    });
    s.quick("move", 4, &listed(from), |_, path| {
        rename_new(path, &to.join(name(path)));
    });
    let done = s.ours("move", Task::Move(items(&listed(&to)), from.to_path_buf()));
    assert_eq!((s.left(from), s.left(&to)), (s.count, 0));
    let done = s.ours("undo of move", Task::Back(done.undo.unwrap().0));
    assert_eq!((s.left(from), s.left(&to)), (0, s.count));
    // All back to where they were.
    s.ours("move again", Task::Back(done.undo.unwrap().0));
    assert_eq!(s.left(from), s.count);
    for (from, to) in [(from, to.as_path()), (to.as_path(), from)] {
        s.at_once(
            "move",
            FOF_NOCONFIRMMKDIR,
            &listed(from),
            |op, items| unsafe { op.MoveItems(items, &shell::item(to)?) },
        );
        assert_eq!((s.left(from), s.left(to)), (0, s.count));
    }
}

fn deleting(s: &mut Small, from: &Path) {
    let done = s.ours("bin", Task::Recycle(items(&listed(from))));
    assert_eq!(s.left(from), 0);
    s.ours("undo of bin", Task::Back(done.undo.unwrap().0));
    assert_eq!(s.left(from), s.count);
    let like_a_bin = s.folder("like a bin");
    let note = [7u8; 200];
    s.quick("bin", 1, &listed(from), |i, path| {
        fs::write(like_a_bin.join(format!("$I{i:06}.txt")), note).unwrap();
        rename_new(path, &like_a_bin.join(format!("$R{i:06}.txt")));
    });
    assert_eq!((s.left(from), s.left(&like_a_bin)), (0, 2 * s.count));
    let gone = s.files("for Windows alone");
    s.windows("bin", BIN, &listed(&gone), |op, item| unsafe {
        op.DeleteItem(item, None)
    });
    assert_eq!(s.left(&gone), 0);
    let gone = s.files("for Windows at once");
    s.at_once("bin", BIN, &listed(&gone), |op, items| unsafe {
        op.DeleteItems(items)
    });
    assert_eq!(s.left(&gone), 0);
}

#[test]
#[ignore = "takes minutes and leaves files in the Recycle Bin"]
fn small_files() {
    let wanted = std::env::var("FILE_EXPLORER_TEST_SMALL").is_ok_and(|v| v == "1");
    assert!(wanted, "only for the machines of GitHub");
    let threads = std::thread::available_parallelism();
    println!("processors: {threads:?}");
    watch();
    for (count, rounds) in [(1000, 3), (5000, 2)] {
        let mut s = Small {
            room: Room::new("small"),
            count,
            times: Times::new(),
            next: 0,
        };
        for round in 0..rounds {
            println!("{count} files, round {}", round + 1);
            let from = s.files("small");
            copying(&mut s, &from);
            copying_a_folder(&mut s, &from);
            moving(&mut s, &from);
            deleting(&mut s, &from);
            *NOW.lock().unwrap() = None;
        }
        println!("== {count} files, the middle of {rounds} rounds (all), and for one file");
        for ((_, way), all) in &s.times {
            let mut all = all.clone();
            all.sort_by(f64::total_cmp);
            let middle = all[all.len() / 2];
            let each = middle / count as f64;
            println!("== {way:<44} {middle:>9.0} ms  {each:.3} ms  {all:.0?}");
        }
    }
}
