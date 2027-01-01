//! Tells how long many small files take, as until 0.8.18 and as now. Only when a commit message contains [look small], on GitHub's machines.
//! Windows alone and quick ways without its engine were measured with commit 0ceb36c.

use std::collections::BTreeMap;

use super::*;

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
            let current = NOW.lock().unwrap().clone();
            let Some((way, since)) = current else {
                continue;
            };
            if since.elapsed() < Duration::from_secs(120) {
                continue;
            }
            println!("== STUCK: {way}, parts so far {:?}", SPENT.lock().unwrap());
            let said = Command::new("pwsh")
                .args(["-NoProfile", "-File", "scripts/small.ps1", "-Stuck"])
                .arg(std::process::id().to_string())
                .output();
            for text in said.iter().flat_map(|s| [&s.stdout, &s.stderr]) {
                println!("{}", String::from_utf8_lossy(text));
            }
            let answered = "pressed Try Again";
            if said.is_ok_and(|s| String::from_utf8_lossy(&s.stdout).contains(answered)) {
                now(&format!("{way}, after trying again"));
                continue;
            }
            std::process::exit(3);
        }
    });
}

/// Every file and its target looked up by the whole path, as until 0.8.18.
static AS_BEFORE: AtomicBool = AtomicBool::new(false);

pub fn as_before() -> bool {
    AS_BEFORE.load(Ordering::Relaxed)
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
    fn new(count: usize) -> Small {
        Small {
            room: Room::new("small"),
            count,
            times: Times::new(),
            next: 0,
        }
    }

    fn tell(&self, rounds: usize) {
        let count = self.count;
        println!("== {count} files, the middle of {rounds} rounds (all), and for one file");
        for ((_, way), all) in &self.times {
            let mut all = all.clone();
            all.sort_by(f64::total_cmp);
            let middle = all[all.len() / 2];
            let each = middle / count as f64;
            println!("== {way:<44} {middle:>9.0} ms  {each:.3} ms  {all:.0?}");
        }
    }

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

    fn left(&self, folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }
}

fn items(folder: &Path) -> Vec<Item> {
    let all = fs::read_dir(folder).unwrap().map(|e| Item {
        path: e.unwrap().path(),
        folder: false,
    });
    let mut all: Vec<Item> = all.collect();
    all.sort_by(|a, b| a.path.cmp(&b.path));
    all
}

/// Everything there and back. `from` is as it was afterwards.
fn all_ways(s: &mut Small, from: &Path, how: &str) {
    let to = s.folder("copied");
    let done = s.ours(&format!("copy{how}"), Task::Copy(items(from), to.clone()));
    assert_eq!(s.left(&to), s.count);
    s.ours(
        &format!("undo of copy{how}"),
        Task::Back(done.undo.unwrap().0),
    );
    assert_eq!(s.left(&to), 0);
    moved_and_binned(s, from, how);
}

fn moved_and_binned(s: &mut Small, from: &Path, how: &str) {
    let to = s.folder("moved");
    let done = s.ours(&format!("move{how}"), Task::Move(items(from), to.clone()));
    assert_eq!((s.left(from), s.left(&to)), (0, s.count));
    s.ours(
        &format!("undo of move{how}"),
        Task::Back(done.undo.unwrap().0),
    );
    assert_eq!((s.left(from), s.left(&to)), (s.count, 0));
    let done = s.ours(&format!("bin{how}"), Task::Recycle(items(from)));
    assert_eq!(s.left(from), 0);
    s.ours(
        &format!("undo of bin{how}"),
        Task::Back(done.undo.unwrap().0),
    );
    assert_eq!(s.left(from), s.count);
}

#[test]
#[ignore = "takes minutes and leaves files in the Recycle Bin"]
fn small_files() {
    let wanted = std::env::var("FILE_EXPLORER_TEST_SMALL").is_ok_and(|v| v == "1");
    assert!(wanted, "only for the machines of GitHub");
    watch();
    for (count, rounds) in [(1000, 3), (5000, 1)] {
        let mut s = Small::new(count);
        for round in 0..rounds {
            println!("{count} files, round {}", round + 1);
            let from = s.files("small");
            // In turns, since whatever comes first finds the machine in another state.
            for before in [round % 2 == 0, round % 2 == 1] {
                AS_BEFORE.store(before, Ordering::Relaxed);
                all_ways(&mut s, &from, if before { ", before" } else { ", now" });
            }
        }
        AS_BEFORE.store(false, Ordering::Relaxed);
        s.tell(rounds);
    }
    *NOW.lock().unwrap() = None;
}

/// How many notes and how many files there are in the person's part of the bin of this drive.
fn in_the_bin(s: &Small) -> (usize, usize) {
    let part = bin_part(s);
    let names = fs::read_dir(part).into_iter().flatten().flatten();
    let names: Vec<String> = names
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let of = |with: &str| names.iter().filter(|n| n.starts_with(with)).count();
    (of("$I"), of("$R"))
}

fn bin_part(s: &Small) -> PathBuf {
    let file = s.room.write("in/where.txt", "x");
    let done = run(Task::Recycle(vec![file]), &quiet());
    in_bin(&done).1.parent().unwrap().to_path_buf()
}

/// "1 Interrupted Action", error 0x80070050, came now and then while deleting. Here Windows deletes without anything of ours.
#[test]
#[ignore = "takes minutes and leaves files in the Recycle Bin"]
fn question_while_deleting() {
    let wanted = std::env::var("FILE_EXPLORER_TEST_SMALL").is_ok_and(|v| v == "1");
    assert!(wanted, "only for the machines of GitHub");
    watch();
    let mut s = Small::new(5000);
    let from = s.files("small");
    for _ in 0..2 {
        println!("== notes and files in the bin: {:?}", in_the_bin(&s));
        moved_and_binned(&mut s, &from, "");
        println!("== after deleting and undoing: {:?}", in_the_bin(&s));
    }
    for again in 1..=16 {
        *NOW.lock().unwrap() = None;
        let gone = s.files("for Windows alone");
        let what = format!("bin: without ours, {again}");
        println!("== {what}, in the bin: {:?}", in_the_bin(&s));
        now(&what);
        let _com = Com::start();
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
            let flags = FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_NOCONFIRMATION;
            op.SetOperationFlags(flags).unwrap();
            for item in items(&gone) {
                op.DeleteItem(&bind(&item.path).unwrap(), None).unwrap();
            }
            let done = op.PerformOperations();
            println!("==   {done:?}, left {}", s.left(&gone));
        }
    }
    *NOW.lock().unwrap() = None;
}
