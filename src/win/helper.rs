//! The helper: another process of this program, without a window, that opens pictures, documents,
//! videos and sounds for the preview pane. Whatever a file does to it, the window goes on, and all
//! memory is given back when it ends. It only reads.

mod documents;
mod files;
pub mod images;
mod player;

use std::collections::VecDeque;
use std::io::{BufReader, Stdout};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{Owned, PCSTR, PCWSTR};

use super::store;
use super::system::terminated;
use documents::Document;
use file_explorer::listing;
use file_explorer::messages::{Ask, Message, Tell, Why};
use player::Input;

/// The first word on the command line of the helper.
pub const HELPER: &str = "--preview-helper";

/// So many files are read at once for the columns.
const READERS: usize = 3;

/// How many page sizes are told at once. A long document has thousands.
const SHAPES: u32 = 200;

/// Sends answers to the window.
#[derive(Clone)]
struct Out(Arc<Mutex<Stdout>>);

impl Out {
    fn tell(&self, tell: Tell) {
        let mut out = self.0.lock().unwrap();
        if tell.send(&mut *out).is_err() {
            // Nobody listens any more.
            std::process::exit(0);
        }
    }
}

/// What the worker has to do. Something newer takes the place of what is waiting.
#[derive(Default)]
struct Work {
    job: Option<Ask>,
    pages: VecDeque<u32>,
    width: u32,
}

struct Shared {
    work: Mutex<Work>,
    more: Condvar,
    /// The file that the window wants now. Whatever is made for another one stops.
    wanted: AtomicU64,
}

pub fn run() {
    // When a codec crashes, Windows must not show a message about it.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    let _ = give_up_rights();
    let out = Out(Arc::new(Mutex::new(std::io::stdout())));
    note_crashes(&out);
    out.tell(Tell::Ready);
    store::crash_for_a_test("helper");
    if std::env::var_os("FILE_EXPLORER_TEST_CRASH").is_some_and(|p| p == "codec") {
        std::process::exit(0xC0000005_u32 as i32);
    }
    let shared = Arc::new(Shared {
        work: Default::default(),
        more: Condvar::new(),
        wanted: AtomicU64::new(0),
    });
    let (worker, tells) = (shared.clone(), out.clone());
    std::thread::spawn(move || work(&worker, &tells));
    let mut player: Option<Sender<Input>> = None;
    let mut measurer: Option<Sender<Ask>> = None;
    let mut details: Option<Sender<Ask>> = None;
    let mut from = BufReader::new(std::io::stdin());
    while let Ok(ask) = Ask::receive(&mut from) {
        match &ask {
            Ask::Picture { ticket, .. }
            | Ask::Facts { ticket, .. }
            | Ask::Document { ticket, .. } => {
                shared.wanted.store(*ticket, Ordering::Relaxed);
                if let Some(player) = &player {
                    let _ = player.send(Input::Ask(Ask::Stop));
                }
                shared.give(ask);
            }
            Ask::Pages {
                ticket,
                width,
                pages,
            } => {
                if shared.wanted.load(Ordering::Relaxed) == *ticket {
                    let mut work = shared.work.lock().unwrap();
                    work.pages = pages.iter().copied().collect();
                    work.width = *width;
                    shared.more.notify_one();
                }
            }
            Ask::Detail { .. } => {
                let details = details.get_or_insert_with(|| {
                    let (sender, asks) = channel();
                    let asks = Arc::new(Mutex::new(asks));
                    for _ in 0..READERS {
                        let (asks, tells) = (asks.clone(), out.clone());
                        std::thread::spawn(move || read_details(&asks, &tells));
                    }
                    sender
                });
                let _ = details.send(ask);
            }
            Ask::Measure { .. } | Ask::Cover { .. } => {
                let measurer = measurer.get_or_insert_with(|| {
                    let (sender, asks) = channel();
                    let tells = out.clone();
                    std::thread::spawn(move || measure(asks, &tells));
                    sender
                });
                let _ = measurer.send(ask);
            }
            Ask::Stop => {
                shared.wanted.store(0, Ordering::Relaxed);
                if let Some(player) = &player {
                    let _ = player.send(Input::Ask(Ask::Stop));
                }
                shared.give(ask);
            }
            _ => {
                let player = player.get_or_insert_with(|| {
                    let (sender, asks) = channel();
                    let (back, tells) = (sender.clone(), out.clone());
                    std::thread::spawn(move || player::run(asks, back, &tells));
                    sender
                });
                let _ = player.send(Input::Ask(ask));
            }
        }
    }
    // The window is gone, or wants no more. Not even a codec that hangs may keep this alive.
    std::process::exit(0);
}

/// The helper may not write files, so it tells the window about a mistake that ends it.
fn note_crashes(out: &Out) {
    let out = out.clone();
    std::panic::set_hook(Box::new(move |info| {
        let (place, message) = store::about(info);
        let units = |text: &str| text.encode_utf16().take(2000).collect();
        // Not by `tell`, which could wait for the very thread that crashes.
        if let Ok(mut out) = out.0.try_lock() {
            let _ = Tell::Crashed(units(&place), units(&message)).send(&mut *out);
        }
    }));
}

/// From here on Windows refuses every change of the person's files, whatever a file makes a codec do.
fn give_up_rights() -> windows::core::Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        let how = TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
        OpenProcessToken(GetCurrentProcess(), how, &mut token)?;
        let token = Owned::new(token);
        AdjustTokenPrivileges(*token, true, None, 0, None, None)?;
        let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4];
        let mut size = size_of_val(&sid) as u32;
        let low = PSID(sid.as_mut_ptr().cast());
        CreateWellKnownSid(WinLowLabelSid, None, Some(low), &mut size)?;
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: low,
                Attributes: SE_GROUP_INTEGRITY as u32,
            },
        };
        let at = (&raw const label).cast();
        let size = size_of_val(&label) as u32 + size;
        SetTokenInformation(*token, TokenIntegrityLevel, at, size)
    }
}

impl Shared {
    fn give(&self, job: Ask) {
        let mut work = self.work.lock().unwrap();
        work.pages.clear();
        work.job = Some(job);
        self.more.notify_one();
    }

    fn wants(&self, ticket: u64) -> bool {
        self.wanted.load(Ordering::Relaxed) == ticket
    }
}

/// Looks at files that are not shown in the pane, one after the other.
fn measure(asks: Receiver<Ask>, out: &Out) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    for ask in asks {
        if let Ask::Cover { ticket, path, room } = &ask {
            out.tell(match documents::cover(&to_path(path), *room) {
                Ok(pixels) => Tell::Picture {
                    ticket: *ticket,
                    full: (pixels.width, pixels.height),
                    pixels,
                },
                Err(why) => Tell::Failed {
                    ticket: *ticket,
                    why,
                    code: 0,
                },
            });
        }
        if let Ask::Measure {
            ticket,
            picture,
            path,
        } = ask
        {
            let path = to_path(&path);
            let found = if picture {
                images::size(&path).map(|size| (size, 0.0))
            } else {
                player::facts(&path)
            };
            let (size, seconds) = found.unwrap_or_default();
            out.tell(Tell::Measured {
                ticket,
                size,
                seconds: if seconds.is_finite() { seconds } else { 0.0 },
            });
        }
    }
}

/// Reads what files say about themselves, together with others of its kind.
fn read_details(asks: &Mutex<Receiver<Ask>>, out: &Out) {
    static SLOW: Mutex<()> = Mutex::new(());
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    loop {
        let ask = asks.lock().unwrap().recv();
        let Ok(ask) = ask else { return };
        let Ask::Detail {
            ticket,
            picture,
            path,
        } = ask
        else {
            continue;
        };
        let path = to_path(&path);
        // In the network and on drives that can be taken out, several at once would only be in each other's way.
        let _one = (!is_fixed(&path)).then(|| SLOW.lock().unwrap());
        let said = match picture {
            true => images::detail(&path),
            false => player::detail(&path),
        };
        out.tell(Tell::Detail {
            ticket,
            said: said.unwrap_or_default(),
        });
    }
}

/// Whether a file is on a disk in this computer.
fn is_fixed(path: &std::path::Path) -> bool {
    const FIXED: u32 = 3;
    let place = listing::Location::Folder(path.to_owned());
    place.drive().is_some_and(|letter| {
        let root = terminated(format!("{letter}:\\").as_ref());
        unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == FIXED }
    })
}

enum Next {
    Job(Ask),
    Page(u32, u32),
    Shapes,
}

fn work(shared: &Shared, out: &Out) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // The open document, its ticket, and up to where the sizes of its pages were told.
    let mut open: Option<(Document, u64, u32)> = None;
    loop {
        let next = {
            let mut work = shared.work.lock().unwrap();
            loop {
                if let Some(job) = work.job.take() {
                    break Next::Job(job);
                }
                if let Some(page) = work.pages.pop_front() {
                    break Next::Page(page, work.width);
                }
                if open.as_ref().is_some_and(|(d, _, told)| *told < d.pages()) {
                    break Next::Shapes;
                }
                work = shared.more.wait(work).unwrap();
            }
        };
        match next {
            Next::Job(job) => {
                open = None;
                let Err((ticket, why)) = begin(job, shared, out, &mut open) else {
                    continue;
                };
                if shared.wants(ticket) {
                    out.tell(Tell::Failed {
                        ticket,
                        why,
                        code: 0,
                    });
                }
            }
            Next::Page(page, width) => {
                if let Some((document, ticket, _)) = &open
                    && let Ok(pixels) = document.page(page, width)
                    && shared.wants(*ticket)
                {
                    out.tell(Tell::Page {
                        ticket: *ticket,
                        page,
                        width,
                        pixels,
                    });
                }
            }
            Next::Shapes => {
                if let Some((document, ticket, told)) = &mut open {
                    let to = document.pages().min(*told + SHAPES);
                    let shapes = (*told..to).map(|n| document.shape(n)).collect();
                    out.tell(Tell::Shapes {
                        ticket: *ticket,
                        from: *told,
                        shapes,
                    });
                    *told = to;
                }
            }
        }
    }
}

fn begin(
    job: Ask,
    shared: &Shared,
    out: &Out,
    open: &mut Option<(Document, u64, u32)>,
) -> Result<(), (u64, Why)> {
    match job {
        Ask::Picture { ticket, path, room } => {
            out.tell(Tell::Began(ticket));
            let wanted = || shared.wants(ticket);
            let made = images::open(&to_path(&path), room, &wanted);
            if let Some((full, pixels)) = made.map_err(|why| (ticket, why))? {
                out.tell(Tell::Picture {
                    ticket,
                    full,
                    pixels,
                });
            }
        }
        Ask::Facts { ticket, path } => {
            out.tell(Tell::Began(ticket));
            let (size, seconds) = player::facts(&to_path(&path)).map_err(|why| (ticket, why))?;
            out.tell(Tell::Facts {
                ticket,
                size,
                seconds,
            });
        }
        Ask::Document { ticket, path } => {
            out.tell(Tell::Began(ticket));
            let document = Document::open(&to_path(&path)).map_err(|why| (ticket, why))?;
            let pages = document.pages();
            let first = if pages > 0 { document.shape(0) } else { 1.0 };
            *open = Some((document, ticket, 0));
            out.tell(Tell::Document {
                ticket,
                pages,
                first,
            });
        }
        _ => {}
    }
    Ok(())
}

fn to_path(units: &[u16]) -> PathBuf {
    PathBuf::from(listing::os_string(units))
}

/// A function of Windows that only a helper needs. Naming it the usual way would make the window
/// load its library too, every time the program starts.
pub fn function(library: PCWSTR, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe {
        let library = LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        GetProcAddress(library, name)
    }
}
