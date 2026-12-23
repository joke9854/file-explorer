//! Files as Windows' decoders want them, in a way that nobody notices: others may rename, replace or
//! delete the file meanwhile, and when it is not being read it is closed after a moment, so that not
//! even its folder or its drive is held on to.

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, S_FALSE, S_OK};
use windows::Win32::System::Com::*;
use windows::core::{HRESULT, Ref, Result, implement};

use file_explorer::listing;
use file_explorer::messages::Why;

/// A file that is not read for this long is closed.
const REST: Duration = Duration::from_millis(800);

struct Shared {
    path: PathBuf,
    size: u64,
    modified: u64,
    file: Mutex<(Option<File>, Instant)>,
}

impl Shared {
    fn read(self: &Arc<Self>, at: u64, to: &mut [u8]) -> Option<usize> {
        let mut file = self.file.lock().unwrap();
        file.1 = Instant::now();
        if file.0.is_none() {
            let again = File::open(&self.path).ok()?;
            let about = again.metadata().ok()?;
            // Another file by now: its parts would not fit those read before.
            if (about.file_size(), about.last_write_time()) != (self.size, self.modified) {
                return None;
            }
            file.0 = Some(again);
            close_later(self);
        }
        file.0.as_ref()?.seek_read(to, at).ok()
    }
}

/// The open files, and whether a thread looks after them.
static OPEN: Mutex<(Vec<Weak<Shared>>, bool)> = Mutex::new((Vec::new(), false));

fn close_later(shared: &Arc<Shared>) {
    let mut open = OPEN.lock().unwrap();
    open.0.push(Arc::downgrade(shared));
    if !std::mem::replace(&mut open.1, true) {
        std::thread::spawn(close_resting);
    }
}

fn close_resting() {
    loop {
        std::thread::sleep(REST / 2);
        let files = std::mem::take(&mut OPEN.lock().unwrap().0);
        let still_open = |weak: &Weak<Shared>| {
            let Some(shared) = weak.upgrade() else {
                return false;
            };
            let mut file = shared.file.lock().unwrap();
            if file.1.elapsed() > REST {
                file.0 = None;
            }
            file.0.is_some()
        };
        let rest: Vec<_> = files.into_iter().filter(still_open).collect();
        let mut open = OPEN.lock().unwrap();
        open.0.extend(rest);
        if open.0.is_empty() {
            open.1 = false;
            return;
        }
    }
}

/// Opens a file for reading, unless that would download it.
pub fn open(path: &Path) -> std::result::Result<IStream, Why> {
    let about = std::fs::metadata(path).map_err(|_| Why::Unreadable)?;
    if listing::only_online(about.file_attributes()) {
        return Err(Why::Online);
    }
    let file = File::open(path).map_err(|_| Why::Unreadable)?;
    let about = file.metadata().map_err(|_| Why::Unreadable)?;
    let shared = Arc::new(Shared {
        path: path.to_path_buf(),
        size: about.file_size(),
        modified: about.last_write_time(),
        file: Mutex::new((Some(file), Instant::now())),
    });
    close_later(&shared);
    Ok(Stream {
        shared,
        at: Mutex::new(0),
    }
    .into())
}

#[implement(IStream)]
struct Stream {
    shared: Arc<Shared>,
    at: Mutex<u64>,
}

impl ISequentialStream_Impl for Stream_Impl {
    fn Read(&self, pv: *mut c_void, cb: u32, pcbread: *mut u32) -> HRESULT {
        if pv.is_null() {
            return E_INVALIDARG;
        }
        let mut at = self.at.lock().unwrap();
        // Safe: whoever asks gives room for so many bytes.
        let to = unsafe {
            std::ptr::write_bytes(pv.cast::<u8>(), 0, cb as usize);
            std::slice::from_raw_parts_mut(pv.cast::<u8>(), cb as usize)
        };
        let mut done = 0;
        while done < to.len() {
            match self.shared.read(*at, &mut to[done..]) {
                Some(0) => break,
                Some(n) => {
                    *at += n as u64;
                    done += n;
                }
                None => return E_FAIL,
            }
        }
        if !pcbread.is_null() {
            unsafe { *pcbread = done as u32 };
        }
        if done == to.len() { S_OK } else { S_FALSE }
    }

    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        E_NOTIMPL
    }
}

impl IStream_Impl for Stream_Impl {
    fn Seek(&self, by: i64, from: STREAM_SEEK, new: *mut u64) -> Result<()> {
        let mut at = self.at.lock().unwrap();
        let start = match from {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => *at,
            STREAM_SEEK_END => self.shared.size,
            _ => return Err(E_INVALIDARG.into()),
        };
        *at = start.checked_add_signed(by).ok_or(E_INVALIDARG)?;
        if !new.is_null() {
            unsafe { *new = *at };
        }
        Ok(())
    }

    fn SetSize(&self, _: u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }

    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Stat(&self, out: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if out.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // Without a name, which is allowed.
        let about = STATSTG {
            r#type: STGTY_STREAM.0 as u32,
            cbSize: self.shared.size,
            ..Default::default()
        };
        unsafe { out.write(about) };
        Ok(())
    }

    fn Clone(&self) -> Result<IStream> {
        Ok(Stream {
            shared: self.shared.clone(),
            at: Mutex::new(*self.at.lock().unwrap()),
        }
        .into())
    }
}
