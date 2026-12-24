//! One worker per open folder: it reads the folder, then reads it again when something changes.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

use super::search::{self, Disk};
use super::shell;
use super::{News, Post};
use file_explorer::listing::{self, Column, Listing, Location, Order};
use file_explorer::query::Query;
use file_explorer::walk::{self, Counts, End};

pub struct Loaded {
    pub generation: u64,
    /// The folder was already on screen and something in it changed.
    pub update: bool,
    pub order: Order,
    pub result: std::io::Result<Listing>,
    pub took: Duration,
}

/// What a search found since the last time.
pub struct Results {
    pub generation: u64,
    /// `None` when these are not in any order.
    pub order: Option<Order>,
    pub items: Listing,
    pub counts: Counts,
    pub end: Option<End>,
    pub query: Query,
    /// How long after the start of the search they were found and sorted.
    pub after: Duration,
    /// They were found before and kept since.
    pub kept: bool,
}

pub struct Request {
    pub generation: u64,
    pub location: Location,
    pub show_hidden: bool,
    pub order: Arc<Mutex<Order>>,
    /// Looks for this in the folder and everything below it, instead of showing the folder.
    pub query: Option<Query>,
}

/// More than one, because most of the time goes into waiting for the drive.
const SEARCHERS: usize = 4;

/// Changes closer together than this are shown together.
const SETTLE: Duration = Duration::from_millis(150);

/// An event another thread can wait for.
struct Event(HANDLE);

unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new(manual: bool) -> Result<Self> {
        unsafe { CreateEventW(None, manual, false, None) }.map(Event)
    }

    fn set(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    fn wait(&self, time: Duration) -> bool {
        unsafe { WaitForSingleObject(self.0, time.as_millis() as u32) == WAIT_OBJECT_0 }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Shared {
    /// Both say the same. Looking at the flag costs nothing, and the event can be waited for.
    stopped: AtomicBool,
    stop: Event,
    /// The folder as Windows knows it while it is being watched, or zero.
    handle: AtomicUsize,
}

/// Stops the work when dropped.
pub struct Folder {
    shared: Arc<Shared>,
    ended: Receiver<()>,
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
        self.shared.stop.set();
    }
}

impl Folder {
    pub fn open(post: Post, request: Request) -> Result<Folder> {
        let shared = Arc::new(Shared {
            stopped: AtomicBool::new(false),
            stop: Event::new(true)?,
            handle: AtomicUsize::new(0),
        });
        let (alive, ended) = channel();
        let theirs = shared.clone();
        std::thread::spawn(move || {
            work(&post, &request, &theirs);
            drop(alive);
        });
        Ok(Folder { shared, ended })
    }

    /// Whether this is the open folder Windows means.
    pub fn is(&self, handle: HANDLE) -> bool {
        self.shared.handle.load(Ordering::Relaxed) == handle.0 as usize
    }

    /// Stops, and says whether everything has really ended within this time.
    pub fn ends_within(self, time: Duration) -> bool {
        let ended = &self.ended;
        self.shared.stopped.store(true, Ordering::Relaxed);
        self.shared.stop.set();
        ended.recv_timeout(time) != Err(RecvTimeoutError::Timeout)
    }

    /// Lets go of the folder right now, because its drive is about to be taken out.
    pub fn let_go(self) {
        self.ends_within(Duration::from_millis(500));
    }
}

pub fn sort(list: &mut Listing, order: Order) {
    let _com = (order.by == Column::Type).then(shell::Com::start);
    list.sort(order, &mut shell::type_name_for_sorting());
}

fn work(post: &Post, request: &Request, shared: &Shared) {
    let stop = &shared.stop;
    let cancelled = || shared.stopped.load(Ordering::Relaxed);
    let Location::Folder(path) = &request.location else {
        post.send(News::Loaded(Loaded {
            generation: request.generation,
            update: false,
            order: Order::default(),
            result: Ok(shell::drive_items()),
            took: Duration::ZERO,
        }));
        return;
    };
    if let Some(query) = &request.query {
        let started = Instant::now();
        // Not to see changes, but to be told when someone wants to take out the drive.
        let root = Watch::open(path, post.window()).ok();
        if let Some(w) = &root {
            shared.handle.store(w.folder.0 as usize, Ordering::Relaxed);
        }
        let disk = Disk::new(path, request.show_hidden);
        walk::run(&disk, query, SEARCHERS, &cancelled, &mut |mut part| {
            let order = *request.order.lock().unwrap();
            if !part.items.is_empty() {
                sort(&mut part.items, order);
            }
            post.send(News::Results(Results {
                generation: request.generation,
                order: Some(order),
                items: part.items,
                counts: part.counts,
                end: part.end,
                query: query.clone(),
                after: started.elapsed(),
                kept: false,
            }));
        });
        unsafe { WaitForSingleObject(stop.0, INFINITE) };
        return;
    }
    // Listening starts before reading, so that no change falls in between.
    let mut watch = Watch::open(path, post.window()).ok();
    if let Some(w) = &watch {
        shared.handle.store(w.folder.0 as usize, Ordering::Relaxed);
    }
    let mut listening = watch.as_mut().is_some_and(|w| w.listen().is_ok());
    let mut update = false;
    loop {
        let started = Instant::now();
        let order = *request.order.lock().unwrap();
        let result = listing::read_folder(path, request.show_hidden, cancelled);
        let result = match result.transpose() {
            None => return,
            Some(r) => r.map(|mut list| {
                sort(&mut list, order);
                list
            }),
        };
        let took = started.elapsed();
        let failed = result.is_err();
        post.send(News::Loaded(Loaded {
            generation: request.generation,
            update,
            order,
            result,
            took,
        }));
        update = true;
        let Some(watch) = watch.as_mut().filter(|_| listening && !failed) else {
            return;
        };
        // A folder that takes long to read is read less often, so this stays light work.
        if !watch.changed(stop) || stop.wait(SETTLE.max(took * 5)) {
            return;
        }
        listening = watch.listen().is_ok();
    }
}

/// Tells when something in a folder changes. What changed is not looked at: reading the
/// folder again takes a moment and cannot get out of step.
struct Watch {
    folder: HANDLE,
    changed: Event,
    // Windows writes to these two while it listens, so they must not move.
    buffer: Box<[u32; 1024]>,
    state: Box<OVERLAPPED>,
    listening: bool,
    removal: Option<HDEVNOTIFY>,
}

impl Watch {
    fn open(path: &Path, window: HWND) -> Result<Self> {
        let mut path: Vec<u16> = path.as_os_str().encode_wide().collect();
        if path.len() >= search::LONG {
            path = search::without_limit(&path);
        }
        path.push(0);
        let changed = Event::new(false)?;
        unsafe {
            // Sharing everything means nobody is kept from changing or deleting the folder.
            let folder = CreateFileW(
                PCWSTR(path.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                None,
            )?;
            // An open folder would block "Safely remove"; this makes Windows warn us first.
            let filter = DEV_BROADCAST_HANDLE {
                dbch_size: size_of::<DEV_BROADCAST_HANDLE>() as u32,
                dbch_devicetype: DBT_DEVTYP_HANDLE.0,
                dbch_handle: folder,
                ..Default::default()
            };
            let removal = RegisterDeviceNotificationW(
                HANDLE(window.0),
                (&raw const filter).cast(),
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            Ok(Watch {
                folder,
                changed,
                buffer: Box::new([0; 1024]),
                state: Default::default(),
                listening: false,
                removal: removal.ok(),
            })
        }
    }

    fn listen(&mut self) -> Result<()> {
        *self.state = OVERLAPPED {
            hEvent: self.changed.0,
            ..Default::default()
        };
        unsafe {
            ReadDirectoryChangesW(
                self.folder,
                self.buffer.as_mut_ptr().cast(),
                size_of_val(&*self.buffer) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                None,
                Some(&mut *self.state),
                None,
            )?;
        }
        self.listening = true;
        Ok(())
    }

    /// Waits for a change. Returns false when told to stop.
    fn changed(&mut self, stop: &Event) -> bool {
        let events = [stop.0, self.changed.0];
        let which = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
        if which.0 != WAIT_OBJECT_0.0 + 1 {
            return false;
        }
        // Also when it failed, since that happens when the folder itself is deleted.
        self.listening = false;
        true
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            if self.listening {
                let _ = CancelIoEx(self.folder, Some(&*self.state));
                let mut n = 0;
                let _ = GetOverlappedResult(self.folder, &*self.state, &mut n, true);
            }
            if let Some(r) = self.removal {
                let _ = UnregisterDeviceNotification(r);
            }
            let _ = CloseHandle(self.folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::IO::DeviceIoControl;

    #[repr(C)]
    #[derive(Default, Debug)]
    struct Input(u16, u16, u32, u32);
    #[repr(C)]
    #[derive(Default, Debug)]
    struct Output(u16, u16, u32, u32, u32, u32, u16, u16);

    struct Lock {
        broken: Event,
        state: Box<OVERLAPPED>,
        out: Box<Output>,
    }

    /// `how` is 1 to ask for it and 2 to answer that it was broken.
    fn lock(folder: HANDLE, level: u32, how: u32) -> (Lock, String) {
        let broken = Event::new(true).unwrap();
        let mut lock = Lock {
            state: Box::new(OVERLAPPED {
                hEvent: broken.0,
                ..Default::default()
            }),
            broken,
            out: Box::default(),
        };
        let input = Input(1, 12, level, how);
        let said = unsafe {
            DeviceIoControl(
                folder,
                0x90240,
                Some((&raw const input).cast()),
                12,
                Some((&raw mut *lock.out).cast()),
                size_of::<Output>() as u32,
                None,
                Some(&mut *lock.state),
            )
        };
        (lock, format!("{said:?}"))
    }

    /// EXPERIMENT, not to be kept like this.
    #[test]
    fn who_blocks_whom() {
        let root =
            std::env::temp_dir().join(format!("file-explorer-test-{}-w", std::process::id()));
        for case in 0..6 {
            let base = root.join(format!("case {case}"));
            let photos = base.join("project").join("photos");
            std::fs::create_dir_all(&photos).unwrap();
            let mut watch = Watch::open(&photos, HWND::default()).unwrap();
            if case != 1 {
                watch.listen().unwrap();
            }
            let (mut held, said) = lock(watch.folder, 3, 1);
            println!("case {case}: asked: {said}");
            std::fs::read_dir(&photos).unwrap().count();
            println!(
                "case {case}: broken by reading: {}",
                held.broken.wait(Duration::from_millis(100))
            );
            if case >= 2 {
                let started = Instant::now();
                std::fs::write(photos.join("new.txt"), "x").unwrap();
                println!(
                    "case {case}: broken by a new file: {} {:?}, which took {:?}",
                    held.broken.wait(Duration::from_millis(300)),
                    held.out,
                    started.elapsed()
                );
            }
            if case == 3 || case == 5 {
                let (again, said) = lock(watch.folder, 0, 2);
                println!("case {case}: answered: {said}");
                std::mem::forget(std::mem::replace(&mut held, again));
            }
            if case >= 4 {
                let (again, said) = lock(watch.folder, 3, 1);
                println!("case {case}: asked again: {said}");
                std::mem::forget(std::mem::replace(&mut held, again));
            }
            let (from, to) = (base.join("project"), base.join("renamed"));
            let started = Instant::now();
            let renamer =
                std::thread::spawn(move || (std::fs::rename(from, to), started.elapsed()));
            let fresh = !(2..4).contains(&case);
            let told = fresh && held.broken.wait(Duration::from_millis(1500));
            println!(
                "case {case}: told {told} after {:?} {:?}",
                started.elapsed(),
                held.out
            );
            if !told {
                std::thread::sleep(Duration::from_secs(1));
                println!("case {case}: over by itself: {}", renamer.is_finished());
            }
            drop(watch);
            println!("case {case}: {:?}", renamer.join().unwrap());
            std::mem::forget(held);
        }
        let _ = std::fs::remove_dir_all(&root);
        panic!("only to see what was printed");
    }
}
