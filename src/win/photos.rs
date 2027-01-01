//! New thumbnails of photos, several at a time. Windows makes them one after the other in a process of its own, however many ask.
//! This is a process of this program instead, in which the same reader of Windows works on several threads and puts what it
//! makes into the store of Windows, where everything else finds it. A damaged file can at worst end this process.
//!
//! It is only for pictures that Windows itself can read, and only while its own reader is the one that is set for them. Whatever
//! goes wrong here, Windows is asked in the usual way.
//!
//! Of large JPEGs a part of the file can be enough (`saved`). Such a thumbnail comes back as it is, because nobody but Windows can put one
//! into its store.

use std::collections::HashMap;
use std::io::BufReader;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
use windows::Win32::UI::Shell::SHCreateMemStream;

use super::helper::images;
use super::icons::Picture;
use super::preview::link::tie;
use super::shell::{self, Com};
use super::store;
use super::system::{self, attributes};
use super::thumbs::Source;
use file_explorer::listing::{self, Location};
use file_explorer::messages::{Message, PhotoAsk, PhotoTell, Pixels};
use file_explorer::saved::{self, Part};
use file_explorer::{picture, stages};

/// The first word on the command line of this process.
pub const HELPER: &str = "--photo-helper";

pub fn processors() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// So many at a time.
pub fn threads() -> usize {
    static THREADS: LazyLock<usize> = LazyLock::new(|| {
        // Tests try other numbers. None at all shows what is there until then.
        let asked = std::env::var("FILE_EXPLORER_TEST_MAKERS").unwrap_or_default();
        let asked = asked.split(' ').next().and_then(|n| n.parse().ok());
        asked.unwrap_or_else(|| stages::makers(processors()))
    });
    *THREADS
}
/// The most memory for each of them, on average. A photo that needs more is made by Windows in the usual way.
const MEMORY_EACH: usize = 64 << 20;

fn most_memory() -> usize {
    MEMORY_EACH * threads().max(4)
}
/// A photo that takes longer is left to Windows, and the process is ended.
const PATIENCE: Duration = Duration::from_secs(5);
/// It ends by itself when there was nothing to do for so long.
const REST: Duration = Duration::from_secs(20);
/// After so many bad ends within a minute, it is not started again.
const MOST_ENDS: usize = 3;

/// The reader of Windows for photos.
pub const READER: &str = "{C7657C4A-9F68-40FA-A4DF-96BC08EB3551}";
const TYPES: [&str; 10] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "gif", "tif", "tiff", "bmp", "dib",
];

/// Whether files with this folded extension are pictures that Windows itself can read.
pub fn is_photo(ext: &[u16]) -> bool {
    TYPES
        .iter()
        .any(|t| t.encode_utf16().eq(ext.iter().copied()))
}

// The side of the window -----------------------------------------------------

#[derive(PartialEq)]
enum Answer {
    Made(Option<Pixels>),
    Failed,
    /// The process went to rest in this very moment.
    Again,
}

struct Running {
    /// Tells this process from later ones.
    number: u64,
    child: Child,
    to: ChildStdin,
    /// Ends the process when this program ends, however that happens.
    _job: OwnedHandle,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    started: u64,
    asked: u64,
    waiting: HashMap<u64, Sender<Answer>>,
    ends: Vec<Instant>,
    off: bool,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

/// Has the thumbnail of a photo made and stored. Only workers may call this, since it takes as long as that takes.
pub fn make(path: &Path, size: u32) -> New {
    let here = Location::Folder(path.into()).drive();
    // A slow network would look like a file that never ends.
    if !here.is_some_and(shell::on_this_pc) {
        return New::None;
    }
    let answer = (0..2).find_map(|_| match ask(path, size) {
        Answer::Again => None,
        answer => Some(answer),
    });
    match answer {
        Some(Answer::Made(None)) => New::Stored,
        Some(Answer::Made(Some(p))) if p.width.max(p.height) <= size => New::Here(Picture {
            width: p.width,
            height: p.height,
            pixels: p.bytes,
        }),
        _ => New::None,
    }
}

/// What came of it.
pub enum New {
    /// The store of Windows has it now.
    Stored,
    /// It was made from a part of the photo, and Windows does not have it.
    Here(Picture),
    None,
}

fn ask(path: &Path, size: u32) -> Answer {
    let (sender, answer) = channel();
    let number = {
        let mut state = STATE.lock().unwrap();
        // For measuring what this process is good for.
        let unused = std::env::var_os("FILE_EXPLORER_TEST_NO_PHOTOS").is_some_and(|v| v == "1");
        if state.off || unused {
            return Answer::Failed;
        }
        if state.running.is_none() {
            state.running = start(state.started + 1);
            state.started += 1;
        }
        state.asked += 1;
        let ticket = state.asked;
        let ask = PhotoAsk {
            ticket,
            size,
            path: listing::wide(path.as_os_str()),
        };
        let Some(running) = &mut state.running else {
            state.off = true;
            return Answer::Failed;
        };
        let number = running.number;
        if ask.send(&mut running.to).is_err() {
            return Answer::Again;
        }
        state.waiting.insert(ticket, sender);
        number
    };
    match answer.recv_timeout(PATIENCE) {
        Ok(answer) => answer,
        Err(RecvTimeoutError::Disconnected) => Answer::Failed,
        Err(RecvTimeoutError::Timeout) => {
            let mut state = STATE.lock().unwrap();
            if state.running.as_ref().is_some_and(|r| r.number == number) {
                state.end();
                state.count_end();
            }
            Answer::Failed
        }
    }
}

impl State {
    /// Whoever waits hears that it did not work.
    fn end(&mut self) {
        if let Some(mut running) = self.running.take() {
            let _ = running.child.kill();
            // Only then are its files closed.
            let _ = running.child.wait();
        }
        self.waiting.clear();
    }

    fn count_end(&mut self) {
        self.ends.retain(|e| e.elapsed() < Duration::from_secs(60));
        self.ends.push(Instant::now());
        self.off |= self.ends.len() >= MOST_ENDS;
    }
}

/// Closes all files at once, because someone wants to take out their drive or change them.
pub fn let_go() {
    STATE.lock().unwrap().end();
}

/// What it costs that photos are made in a process of their own: each has to be read from the store of Windows afterwards.
static READ_AGAIN: Mutex<(u32, Duration)> = Mutex::new((0, Duration::ZERO));

pub fn read_again(took: Duration) {
    let mut all = READ_AGAIN.lock().unwrap();
    all.0 += 1;
    all.1 += took;
}

/// How many so far, and how long each took on average, in milliseconds.
pub fn cost() -> (u32, f64) {
    let (many, took) = *READ_AGAIN.lock().unwrap();
    (many, took.as_secs_f64() * 1000.0 / f64::from(many.max(1)))
}

/// What the process takes, in bytes.
pub fn memory() -> usize {
    let state = STATE.lock().unwrap();
    let process = state.running.as_ref();
    process.map_or(0, |r| system::memory_of(HANDLE(r.child.as_raw_handle())))
}

fn start(number: u64) -> Option<Running> {
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg(HELPER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Scrolling comes first.
        .creation_flags((CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS).0)
        .spawn()
        .ok()?;
    let to = child.stdin.take()?;
    let mut from = BufReader::new(child.stdout.take()?);
    // It may not start others either.
    let Some(job) = tie(&child, most_memory(), JOB_OBJECT_LIMIT_ACTIVE_PROCESS) else {
        let _ = child.kill();
        return None;
    };
    // Another thread may close this kind of handle too.
    let handle = unsafe { OwnedHandle::from_raw_handle(job.0) };
    std::mem::forget(job);
    std::thread::spawn(move || {
        while let Ok(tell) = PhotoTell::receive(&mut from) {
            if let Some(who) = STATE.lock().unwrap().waiting.remove(&tell.ticket) {
                let _ = who.send(match tell.made {
                    true => Answer::Made(tell.picture),
                    false => Answer::Failed,
                });
            }
        }
        let mut state = STATE.lock().unwrap();
        // If it was ended by the window, or another one runs already, all is done.
        let Some(mut gone) = state.running.take_if(|r| r.number == number) else {
            return;
        };
        // It has closed its line, so it ends in a moment, if it has not by now.
        let code = gone.child.wait().ok().and_then(|s| s.code());
        if code == Some(0) {
            for (_, who) in state.waiting.drain() {
                let _ = who.send(Answer::Again);
            }
        } else {
            state.waiting.clear();
            state.count_end();
            let text = format!("ended with code {:#010x}", code.unwrap_or(-1));
            store::note_crash("photo helper", "", &text);
        }
    });
    Some(Running {
        number,
        child,
        to,
        _job: handle,
    })
}

// The process ---------------------------------------------------------------

static BUSY: AtomicU32 = AtomicU32::new(0);

pub fn run() {
    // When a reader crashes, Windows must not show a message about it.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    let test = std::env::var("FILE_EXPLORER_TEST_CRASH").unwrap_or_default();
    let (sender, asks) = channel::<PhotoAsk>();
    let (tell, tells) = channel();
    let asks = std::sync::Arc::new(Mutex::new(asks));
    system::at_full_speed();
    for _ in 0..threads() {
        let (asks, tell) = (asks.clone(), tell.clone());
        std::thread::spawn(move || work(&asks, &tell));
    }
    std::thread::spawn(move || {
        let mut out = std::io::stdout();
        for tell in tells {
            if PhotoTell::send(&tell, &mut out).is_err() {
                std::process::exit(0);
            }
        }
    });
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let last = LAST.lock().unwrap();
            if BUSY.load(Ordering::SeqCst) == 0 && last.is_some_and(|l| l.elapsed() > REST) {
                std::process::exit(0);
            }
        }
    });
    let mut from = BufReader::new(std::io::stdin());
    while let Ok(ask) = PhotoAsk::receive(&mut from) {
        match test.as_str() {
            "photos" => std::process::exit(0xC0000005_u32 as i32),
            "photos-hang" => continue,
            // Takes more than it may.
            "photos-full" => drop(std::hint::black_box(vec![1u8; most_memory() + (1 << 20)])),
            _ => {}
        }
        BUSY.fetch_add(1, Ordering::SeqCst);
        *LAST.lock().unwrap() = Some(Instant::now());
        let _ = sender.send(ask);
    }
    // The window is gone. What is being made is for nobody.
    std::process::exit(0);
}

fn work(asks: &Mutex<Receiver<PhotoAsk>>, tell: &Sender<PhotoTell>) {
    let _com = Com::start();
    let mut source = Source::default();
    loop {
        let ask = asks.lock().unwrap().recv();
        let Ok(PhotoAsk { ticket, size, path }) = ask else {
            return;
        };
        let path = PathBuf::from(listing::os_string(&path));
        let picture = of_a_part(&path, size);
        let made = picture.is_some() || source.store(&path, size);
        let _ = tell.send(PhotoTell {
            ticket,
            made,
            picture,
        });
        BUSY.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The thumbnail of a large JPEG, if a small part of the file is enough for it.
fn of_a_part(path: &Path, size: u32) -> Option<Pixels> {
    // For measuring what this is good for.
    static UNUSED: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("FILE_EXPLORER_TEST_NO_PARTS").is_some_and(|v| v == "1"));
    let kind = path.extension()?.to_str()?.to_ascii_lowercase();
    if *UNUSED || !["jpg", "jpeg", "jpe", "jfif"].contains(&&*kind) {
        return None;
    }
    // Reading one that is only online would download it.
    if attributes(path).is_none_or(listing::only_online) {
        return None;
    }
    let mut file = BufReader::with_capacity(64 << 10, std::fs::File::open(path).ok()?);
    let found = saved::find(&mut file, size)?;
    drop(file);
    match found.part {
        Part::Saved(bytes) => {
            let stream = unsafe { SHCreateMemStream(Some(&bytes)) }?;
            images::small(&stream, size, found.orientation)
        }
        Part::Eighth(width, height, pixels) => {
            let new = picture::fit_box(width, height, (size, size));
            let small = picture::shrink(&pixels, (width, height), new);
            let (bytes, width, height) = picture::upright(small, new.0, new.1, found.orientation);
            Some(Pixels {
                width,
                height,
                bytes,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compares both ways for the photos in a folder, each in copies that Windows has never seen. `[look photos]` runs it.
    #[test]
    #[ignore = "needs photos, and only measures"]
    fn how_fast_parts_are() {
        let Some(folder) = std::env::var_os("FILE_EXPLORER_TEST_PARTS") else {
            return;
        };
        const COPIES: usize = 12;
        let files = std::fs::read_dir(&folder).unwrap();
        let mut files: Vec<_> = files.map(|f| f.unwrap().path()).collect();
        files.retain(|f| f.is_file());
        files.sort();
        for file in files {
            let name = file.file_stem().unwrap().to_string_lossy().into_owned();
            for (size, makers) in [(256, 1), (256, 4), (768, 4)] {
                let mut line = format!("{name}, {size}, {makers} at a time:");
                for turn in 0..2 {
                    for part in [false, true] {
                        let here =
                            file.with_file_name(format!("{name}-{size}-{makers}-{turn}-{part}"));
                        std::fs::create_dir(&here).unwrap();
                        let copies: Vec<_> =
                            (0..COPIES).map(|n| here.join(format!("{n}.jpg"))).collect();
                        let photo = std::fs::read(&file).unwrap();
                        // Never two that are the same.
                        copies.iter().enumerate().for_each(|(n, c)| {
                            std::fs::write(c, [&photo[..], &[n as u8]].concat()).unwrap();
                        });
                        let next = Mutex::new(copies.iter());
                        let made = AtomicU32::new(0);
                        let started = Instant::now();
                        std::thread::scope(|s| {
                            for _ in 0..makers {
                                s.spawn(|| {
                                    let _com = Com::start();
                                    let mut source = Source::default();
                                    loop {
                                        let Some(copy) = next.lock().unwrap().next() else {
                                            return;
                                        };
                                        let good = match part {
                                            true => of_a_part(copy, size).is_some(),
                                            false => source.store(copy, size),
                                        };
                                        made.fetch_add(good as u32, Ordering::SeqCst);
                                    }
                                });
                            }
                        });
                        let took = started.elapsed().as_secs_f64() * 1000.0 / COPIES as f64;
                        let who = if part { "a part" } else { "Windows" };
                        line += &format!(" {who} {took:.1} ms ({}),", made.into_inner());
                        std::fs::remove_dir_all(&here).unwrap();
                    }
                }
                println!("{line}");
            }
        }
    }
}
