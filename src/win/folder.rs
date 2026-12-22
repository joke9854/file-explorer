//! One worker per open folder: it reads the folder, then reads it again when something changes.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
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

use super::shell;
use super::{News, Post};
use file_explorer::listing::{self, Column, Listing, Location, Order};

pub struct Loaded {
    pub generation: u64,
    /// The folder was already on screen and something in it changed.
    pub update: bool,
    pub order: Order,
    pub result: std::io::Result<Listing>,
    pub took: Duration,
}

pub struct Request {
    pub generation: u64,
    pub location: Location,
    pub show_hidden: bool,
    pub order: Arc<Mutex<Order>>,
}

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

/// Stops the work when dropped.
pub struct Folder {
    stop: Arc<Event>,
    ended: Receiver<()>,
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.stop.set();
    }
}

impl Folder {
    pub fn open(post: Post, latest: Arc<AtomicU64>, request: Request) -> Result<Folder> {
        let stop = Arc::new(Event::new(true)?);
        let (alive, ended) = channel();
        let stopped = stop.clone();
        std::thread::spawn(move || {
            work(&post, &latest, &request, &stopped);
            drop(alive);
        });
        Ok(Folder { stop, ended })
    }

    /// Lets go of the folder right now, because its drive is about to be taken out.
    pub fn let_go(self) {
        self.stop.set();
        let _ = self.ended.recv_timeout(Duration::from_millis(500));
    }
}

pub fn sort(list: &mut Listing, order: Order) {
    let _com = (order.by == Column::Type).then(shell::Com::start);
    list.sort(order, &mut shell::type_name_for_sorting());
}

fn work(post: &Post, latest: &AtomicU64, request: &Request, stop: &Event) {
    let cancelled = || latest.load(Ordering::Relaxed) != request.generation;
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
    // Listening starts before reading, so that no change falls in between.
    let mut watch = Watch::open(path, post.window()).ok();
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
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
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
