//! One worker per open folder: it reads the folder, then reads it again when something changes.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Ioctl::FSCTL_REQUEST_OPLOCK;
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

use super::bin;
use super::gathering::{self, Store};
use super::grouping;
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
    /// When the folder is gone: the nearest one above it that is there, and what is gone below that.
    pub above: Option<(PathBuf, PathBuf)>,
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
    /// What is known about its files.
    pub details: Store,
    /// Its list was read a moment ago and is on screen. It is only read to see what has changed since.
    pub known: bool,
    /// Looks for this in the folder and everything below it, instead of showing the folder.
    pub query: Option<Query>,
    /// What is known of the Recycle Bin already, so that not every note in it has to be read again.
    pub before: Listing,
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
    /// Something in the Recycle Bin has changed, which only the window hears of.
    again: Event,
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
            again: Event::new(false)?,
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

    /// Reads the Recycle Bin again.
    pub fn look_again(&self) {
        self.shared.again.set();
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

/// Returns the order that they are in now. That is another one until all files were read for what they are ordered by.
pub fn sort(list: &mut Listing, order: Order, details: &Store) -> Order {
    let types = order.by == Column::Type || order.group == Some(Column::Type);
    let _com = types.then(shell::Com::start);
    let known = gathering::now(details);
    let columns = order.read_columns();
    let order = match columns.is_empty() || known.is_settled(&columns) {
        true => order,
        false => order.unread(),
    };
    list.sort(
        order,
        &mut shell::type_name_for_sorting(),
        &grouping::days,
        &known,
    );
    order
}

fn work(post: &Post, request: &Request, shared: &Shared) {
    let stop = &shared.stop;
    let cancelled = || shared.stopped.load(Ordering::Relaxed);
    if request.location == Location::Bin {
        return read_bin(post, request, shared);
    }
    let Location::Folder(path) = &request.location else {
        post.send(News::Loaded(Loaded {
            generation: request.generation,
            update: false,
            order: Order::default(),
            result: Ok(shell::drive_items()),
            took: Duration::ZERO,
            above: None,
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
            let mut order = *request.order.lock().unwrap();
            if !part.items.is_empty() {
                order = sort(&mut part.items, order, &request.details);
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
        // Once nobody has to be told about the drive any more, there is nothing left to do.
        if let Some(mut root) = root {
            while root.wait(stop) == Woken::Changed {}
        }
        return;
    }
    // Listening starts before reading, so that no change falls in between.
    let mut watch = Watch::open(path, post.window()).ok();
    if let Some(w) = &watch {
        shared.handle.store(w.folder.0 as usize, Ordering::Relaxed);
    }
    let mut listening = watch.as_mut().is_some_and(|w| w.listen().is_ok());
    let mut update = request.known;
    loop {
        let started = Instant::now();
        let mut order = *request.order.lock().unwrap();
        let result = listing::read_folder(path, request.show_hidden, cancelled);
        let result = match result.transpose() {
            None => return,
            Some(r) => r.map(|mut list| {
                order = sort(&mut list, order, &request.details);
                list
            }),
        };
        let took = started.elapsed();
        let failed = result.is_err();
        let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        let above = match &result {
            Err(e) if gone(e) => file_explorer::path::nearest(path, Path::is_dir),
            _ => None,
        };
        post.send(News::Loaded(Loaded {
            generation: request.generation,
            update,
            order,
            result,
            took,
            above,
        }));
        update = true;
        let Some(open) = watch.as_mut().filter(|_| listening && !failed) else {
            return;
        };
        let mut woken = open.wait(stop);
        if woken == Woken::Changed {
            // A folder that takes long to read is read less often, so this stays light work.
            woken = open.settle(stop, SETTLE.max(took * 5));
        }
        if woken == Woken::Stopped {
            return;
        }
        if woken == Woken::Wanted {
            watch = None;
            if stop.wait(SETTLE) {
                return;
            }
            // Whoever wanted it may still have it for a moment. If it is gone, reading it says so.
            for _ in 0..10 {
                watch = Watch::open(path, post.window()).ok();
                if watch.is_some() || stop.wait(SETTLE) {
                    break;
                }
            }
            if let Some(w) = &watch {
                shared.handle.store(w.folder.0 as usize, Ordering::Relaxed);
            }
        }
        listening = watch.as_mut().is_some_and(|w| w.listen().is_ok());
    }
}

/// Shows what was deleted, and again whenever the window hears that something there has changed.
fn read_bin(post: &Post, request: &Request, shared: &Shared) {
    let cancelled = || shared.stopped.load(Ordering::Relaxed);
    let mut before = request.before.clone();
    let mut update = request.known;
    loop {
        let started = Instant::now();
        let order = *request.order.lock().unwrap();
        let Some(mut list) = bin::read(&before, &cancelled) else {
            return;
        };
        let order = sort(&mut list, order, &request.details);
        before = list.clone();
        let took = started.elapsed();
        post.send(News::Loaded(Loaded {
            generation: request.generation,
            update,
            order,
            result: Ok(list),
            took,
            above: None,
        }));
        update = true;
        let events = [shared.stop.0, shared.again.0];
        let woken = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
        // Changes come in rows here too.
        if woken.0 != WAIT_OBJECT_0.0 + 1 || shared.stop.wait(SETTLE.max(took * 5)) {
            return;
        }
    }
}

/// Why waiting ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Woken {
    Stopped,
    Changed,
    /// Someone wants to rename, move or delete this folder or one above it, and waits for the
    /// `Watch` to be dropped.
    Wanted,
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
            // Sharing everything means nobody is kept from changing or deleting the folder. But Windows
            // refuses to rename or move the folders above an open one: see `Promise`.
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

    /// Waits for something to happen. Only meanwhile Windows is promised that the folder is given up
    /// when someone wants it, since they have to wait for that.
    fn wait(&mut self, stop: &Event) -> Woken {
        loop {
            // Not every drive offers this. Then the folders above stay as they are, as with other programs.
            let promise = Promise::new(self.folder);
            let mut events = vec![stop.0, self.changed.0];
            events.extend(promise.as_ref().map(|p| p.wanted.0));
            let which = unsafe { WaitForMultipleObjects(&events, false, INFINITE) }.0;
            let wanted = promise.is_some_and(Promise::end);
            if which == WAIT_OBJECT_0.0 + 1 {
                // Also when it failed, since that happens when the folder itself is deleted.
                self.listening = false;
            }
            return match which.wrapping_sub(WAIT_OBJECT_0.0) {
                1 | 2 if wanted => Woken::Wanted,
                1 => Woken::Changed,
                // Something changed, which `changed` will tell if it matters.
                2 => continue,
                _ => Woken::Stopped,
            };
        }
    }
}

impl Watch {
    /// Lets time pass after a change, since more may follow. Programs often rename a folder right
    /// after writing into it, so the promise holds meanwhile. Returns `Changed` at the end.
    fn settle(&mut self, stop: &Event, time: Duration) -> Woken {
        let end = Instant::now() + time;
        // Every new file ends the promise. While thousands are written, asking again is not worth it.
        for asked in 0..=20 {
            let promise = (asked < 20).then(|| Promise::new(self.folder)).flatten();
            let mut events = vec![stop.0];
            events.extend(promise.as_ref().map(|p| p.wanted.0));
            let rest = end.saturating_duration_since(Instant::now());
            // Rounded up, so that it does not end too early.
            let rest = rest.as_millis() as u32 + 1;
            let which = unsafe { WaitForMultipleObjects(&events, false, rest) }.0;
            let wanted = promise.is_some_and(Promise::end);
            match which.wrapping_sub(WAIT_OBJECT_0.0) {
                0 => return Woken::Stopped,
                _ if wanted => return Woken::Wanted,
                1 => {}
                _ => break,
            }
        }
        Woken::Changed
    }
}

/// REQUEST_OPLOCK_INPUT_BUFFER.
#[repr(C)]
struct OplockInput {
    version: u16,
    size: u16,
    level: u32,
    flags: u32,
}

/// REQUEST_OPLOCK_OUTPUT_BUFFER.
#[repr(C)]
#[derive(Default)]
struct OplockOutput {
    version: u16,
    size: u16,
    before: u32,
    now: u32,
    flags: u32,
    access: u32,
    share: u16,
}

/// An "opportunistic lock". Windows tells its holder when someone needs the folder closed, for example
/// to rename a folder above it, and makes them wait for the answer.
struct Promise {
    folder: HANDLE,
    wanted: Event,
    // Windows writes to these two, so they must not move.
    said: Box<OplockOutput>,
    state: Box<OVERLAPPED>,
}

impl Promise {
    const READ: u32 = 1;
    const HANDLE: u32 = 2;
    const REQUEST: u32 = 1;
    const ANSWER: u32 = 2;
    /// In what Windows says: it waits for the answer.
    const WAITS: u32 = 1;

    fn new(folder: HANDLE) -> Option<Promise> {
        Self::ask(folder, Self::READ | Self::HANDLE, Self::REQUEST)
    }

    /// `None` if it is over already.
    fn ask(folder: HANDLE, level: u32, flags: u32) -> Option<Promise> {
        let mut promise = Promise {
            folder,
            wanted: Event::new(true).ok()?,
            said: Box::default(),
            state: Box::default(),
        };
        promise.state.hEvent = promise.wanted.0;
        let input = OplockInput {
            version: 1,
            size: size_of::<OplockInput>() as u16,
            level,
            flags,
        };
        let asked = unsafe {
            DeviceIoControl(
                folder,
                FSCTL_REQUEST_OPLOCK,
                Some((&raw const input).cast()),
                size_of::<OplockInput>() as u32,
                Some((&raw mut *promise.said).cast()),
                size_of::<OplockOutput>() as u32,
                None,
                Some(&mut *promise.state),
            )
        };
        let waits = asked.is_err_and(|e| e.code() == ERROR_IO_PENDING.to_hresult());
        waits.then_some(promise)
    }

    /// From now on nobody has to wait, unless this returns that someone wants the folder closed.
    fn end(self) -> bool {
        let answered = self.stop();
        if !answered || self.said.flags & Self::WAITS == 0 {
            return false;
        }
        if self.said.now & Self::HANDLE == 0 && self.said.now & Self::READ != 0 {
            return true;
        }
        // Only something in it changed.
        if let Some(again) = Self::ask(self.folder, 0, Self::ANSWER) {
            again.stop();
        }
        false
    }

    /// Whether Windows had said something before it was stopped.
    fn stop(&self) -> bool {
        let mut n = 0;
        unsafe {
            let _ = CancelIoEx(self.folder, Some(&*self.state));
            GetOverlappedResult(self.folder, &*self.state, &mut n, true).is_ok()
        }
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
    use std::path::PathBuf;

    fn room(name: &str) -> PathBuf {
        let name = format!("file-explorer-test-{}-{name}", std::process::id());
        let photos = std::env::temp_dir().join(name).join("project/photos");
        std::fs::create_dir_all(&photos).unwrap();
        photos
    }

    /// Renames the folder above from another thread, as another program would.
    fn rename(photos: &Path) -> std::thread::JoinHandle<(bool, Duration)> {
        let from = photos.parent().unwrap().to_owned();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let started = Instant::now();
            let worked = std::fs::rename(&from, from.with_file_name("renamed")).is_ok();
            (worked, started.elapsed())
        })
    }

    #[test]
    fn the_folder_above_can_be_renamed() {
        let photos = room("above");
        let stop = Event::new(true).unwrap();
        let mut watch = Watch::open(&photos, HWND::default()).unwrap();
        watch.listen().unwrap();
        // New files are still noticed, also again and again.
        for name in ["one", "two"] {
            let there = photos.join(name);
            let writer = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                let started = Instant::now();
                std::fs::write(there, name).unwrap();
                started.elapsed()
            });
            assert_eq!(watch.wait(&stop), Woken::Changed);
            assert!(writer.join().unwrap() < Duration::from_millis(500));
            // A new file and what is in it can be two changes.
            let pause = Duration::from_millis(100);
            assert_eq!(watch.settle(&stop, pause), Woken::Changed);
            watch.listen().unwrap();
            while watch.changed.wait(pause) {
                watch.listen().unwrap();
            }
        }
        let renamer = rename(&photos);
        assert_eq!(watch.wait(&stop), Woken::Wanted);
        drop(watch);
        assert!(renamer.join().unwrap().0);
        assert!(Watch::open(&photos, HWND::default()).is_err());
        std::fs::remove_dir_all(photos.ancestors().nth(2).unwrap()).unwrap();
    }

    /// As installers do: they fill a folder and rename it at once.
    #[test]
    fn it_can_be_renamed_right_after_a_change() {
        let photos = room("after");
        let stop = Event::new(true).unwrap();
        let mut watch = Watch::open(&photos, HWND::default()).unwrap();
        for i in 0..5 {
            std::fs::write(photos.join(format!("{i}")), "x").unwrap();
        }
        let renamer = rename(&photos);
        let started = Instant::now();
        assert_eq!(watch.settle(&stop, Duration::from_secs(5)), Woken::Wanted);
        assert!(started.elapsed() < Duration::from_secs(2));
        drop(watch);
        assert!(renamer.join().unwrap().0);
        std::fs::remove_dir_all(photos.ancestors().nth(2).unwrap()).unwrap();
    }

    /// While the thread has something else to do, nobody may have to wait for it.
    #[test]
    fn nobody_waits_for_a_busy_thread() {
        let photos = room("busy");
        let stop = Event::new(true).unwrap();
        stop.set();
        let mut watch = Watch::open(&photos, HWND::default()).unwrap();
        watch.listen().unwrap();
        assert_eq!(watch.wait(&stop), Woken::Stopped);
        let (_, took) = rename(&photos).join().unwrap();
        assert!(took < Duration::from_millis(500), "{took:?}");
        drop(watch);
        std::fs::remove_dir_all(photos.ancestors().nth(2).unwrap()).unwrap();
    }
}
