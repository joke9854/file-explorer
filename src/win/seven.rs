//! 7-Zip, if it is installed: finding it and running it. Only its own process ever does so (`archiver.rs`), and what it is
//! told and answers is in `archive/seven.rs`.
//!
//! It is only looked for where an administrator's rights are needed to put something. Whatever else is called 7z.exe, beside
//! our program, in the folder of now or in PATH, is never started.

use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread::JoinHandle;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::TerminateJobObject;
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, KF_FLAG_DONT_VERIFY,
};
use windows::core::{Owned, PCWSTR, w};

use super::archiver::stopped;
use super::preview::link::tie;
use super::shell::known_folder;
use file_explorer::archive::seven::{self, List};
use file_explorer::archive::take::{Entry, MOST};
use file_explorer::archive::{Fault, Result};
use file_explorer::guard;
use file_explorer::listing::{os_string, wide};

/// The most memory it may take. Whoever made an archive decides how much reading it needs, and that can be more than there is.
const MOST_MEMORY: usize = 2 << 30;
/// So much of what it complains about is kept.
const COMPLAINT: u64 = 64 << 10;

pub struct Seven {
    program: PathBuf,
}

/// Where the registry says that it is.
fn registered(name: PCWSTR) -> Option<PathBuf> {
    let mut path = [0u16; 512];
    let mut size = size_of_val(&path) as u32;
    let how = REG_ROUTINE_FLAGS(RRF_RT_REG_SZ.0 | RRF_SUBKEY_WOW6464KEY.0);
    let asked = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\7-Zip"),
            name,
            how,
            None,
            Some(path.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    asked.is_ok().then_some(())?;
    let len = path.iter().position(|&c| c == 0)?;
    (len > 0).then(|| os_string(&path[..len]).into())
}

/// Asks the registry and the drive, so not on the thread of the window.
pub fn find() -> Option<Seven> {
    if std::env::var("FILE_EXPLORER_TEST_NO_7ZIP").is_ok_and(|v| v == "1") {
        return None;
    }
    let known = |id| known_folder(id, KF_FLAG_DONT_VERIFY);
    let homes: Vec<PathBuf> = [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86]
        .into_iter()
        .filter_map(known)
        .filter_map(|home| home.canonicalize().ok())
        .collect();
    let registered = [w!("Path64"), w!("Path")]
        .into_iter()
        .filter_map(registered);
    let usual = homes.iter().map(|home| home.join("7-Zip"));
    let mut all = registered.chain(usual).filter_map(|folder| {
        // Where it really is, whatever links or dots are on the way.
        let program = folder.join("7z.exe").canonicalize().ok()?;
        let path = wide(program.as_os_str());
        let home = |h: &PathBuf| guard::within(&path, &wide(h.as_os_str()));
        let there = homes.iter().any(home) && program.is_file();
        there.then_some(program)
    });
    all.next().map(|program| Seven { program })
}

/// What Windows ends together.
struct Job(Owned<HANDLE>);

// A handle is a number for the whole process.
unsafe impl Send for Job {}

/// What is running now, so that another thread can end it.
static RUNNING: Mutex<Option<Job>> = Mutex::new(None);

/// Ends what is running.
pub fn stop() {
    if let Some(job) = &*RUNNING.lock().unwrap() {
        let _ = unsafe { TerminateJobObject(*job.0, 1) };
    }
}

/// One run of it.
struct Run {
    child: Child,
    complaint: Option<JoinHandle<String>>,
}

impl Run {
    /// Reads all that it still has to say, or it would wait for ever, and returns its code and what it complained about.
    fn end(mut self) -> Result<(i32, String)> {
        if let Some(mut out) = self.child.stdout.take() {
            let _ = std::io::copy(&mut out, &mut std::io::sink());
        }
        let ended = self.child.wait();
        let complaint = self.complaint.take().and_then(|c| c.join().ok());
        *RUNNING.lock().unwrap() = None;
        stopped()?;
        let code = ended.ok().and_then(|e| e.code()).unwrap_or(-1);
        Ok((code, complaint.unwrap_or_default()))
    }

    /// Only the code for success is one.
    fn finish(self) -> Result<()> {
        match self.end()? {
            (0, _) => Ok(()),
            (code, complaint) => Err(fault(code, &complaint)),
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if self.complaint.is_some() {
            let _ = self.child.kill();
            let _ = self.child.wait();
            *RUNNING.lock().unwrap() = None;
        }
    }
}

fn fault(code: i32, complaint: &str) -> Fault {
    if code == seven::NO_MEMORY || complaint.contains("Can't allocate") {
        Fault::Memory
    } else if seven::wants_password(complaint) {
        Fault::Password
    } else if complaint.contains("Unsupported Method") {
        Fault::Unknown
    } else {
        Fault::Damaged
    }
}

/// Paths of usual length as they are, since it knows those best.
fn written(path: &Path) -> PathBuf {
    let path = wide(path.as_os_str());
    let short = super::search::with_limit(&path);
    if short.len() < super::search::LONG {
        os_string(&short).into()
    } else {
        os_string(&super::search::without_limit(&path)).into()
    }
}

impl Seven {
    #[cfg(test)]
    pub fn program(&self) -> &Path {
        &self.program
    }

    fn run<S: AsRef<std::ffi::OsStr>>(
        &self,
        said: &[S],
        archive: &Path,
        folder: &Path,
    ) -> Result<Run> {
        let failed = |e: std::io::Error| Fault::Other(e.to_string());
        let mut child = Command::new(&self.program)
            .args(said)
            .arg(written(archive))
            .current_dir(written(folder))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0)
            .spawn()
            .map_err(failed)?;
        super::system::full_speed(HANDLE(child.as_raw_handle()));
        // It ends with us, whatever happens.
        *RUNNING.lock().unwrap() = tie(&child, MOST_MEMORY, Default::default()).map(Job);
        let complaints = child.stderr.take();
        let complaint = std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut from) = complaints {
                let _ = (&mut from).take(COMPLAINT).read_to_end(&mut text);
                let _ = std::io::copy(&mut from, &mut std::io::sink());
            }
            String::from_utf8_lossy(&text).into_owned()
        });
        let run = Run {
            child,
            complaint: Some(complaint),
        };
        // It may have been told to stop right before.
        stopped()?;
        Ok(run)
    }

    fn list_as(&self, archive: &Path, utf8: bool) -> Result<Vec<Entry>> {
        let mut run = self.run(&seven::list(utf8), archive, self.home())?;
        let mut list = List::default();
        if let Some(out) = run.child.stdout.take() {
            let mut out = BufReader::with_capacity(64 << 10, out);
            let mut line = Vec::new();
            loop {
                line.clear();
                let read = (&mut out).take(1 << 20).read_until(b'\n', &mut line);
                if !read.is_ok_and(|n| n > 0) {
                    break;
                }
                let text = String::from_utf8_lossy(&line);
                list.line(text.trim_end_matches(['\r', '\n']));
                if list.len() > MOST {
                    return Err(Fault::Memory);
                }
            }
        }
        run.finish()?;
        Ok(list.finish())
    }

    /// A folder that is always there, to start it in.
    fn home(&self) -> &Path {
        self.program.parent().unwrap_or(Path::new(r"C:\"))
    }

    /// What is in an archive, in the order of its contents.
    pub fn list(&self, archive: &Path) -> Result<Vec<Entry>> {
        let mut start = [0; 2];
        let read = std::fs::File::open(archive).and_then(|mut f| f.read_exact(&mut start));
        // Those from a Mac have names in UTF-8 and do not say so. Old ones from Windows have the letters of the PC.
        if read.is_ok() && start == *b"PK" {
            let all = self.list_as(archive, true)?;
            if !seven::garbled(&all) {
                return Ok(all);
            }
        }
        self.list_as(archive, false)
    }

    /// Gives the contents of all files, one after the other. What `with` finds out only counts if all went well here too.
    pub fn contents<R>(
        &self,
        archive: &Path,
        with: impl FnOnce(&mut dyn Read) -> Result<R>,
    ) -> Result<R> {
        let mut run = self.run(&seven::contents(), archive, self.home())?;
        let Some(mut out) = run.child.stdout.take() else {
            return Err(Fault::Damaged);
        };
        match with(&mut out) {
            Ok(result) => {
                // What is left after the end, such as the empty blocks of a TAR.
                let _ = std::io::copy(&mut out, &mut std::io::sink());
                run.finish().map(|()| result)
            }
            Err(Fault::Damaged) => {
                drop(out);
                stopped()?;
                // It may know better why there was not enough.
                match run.end()? {
                    (code, complaint) if code != 0 => Err(fault(code, &complaint)),
                    _ => Err(Fault::Damaged),
                }
            }
            Err(other) => Err(other),
        }
    }

    /// Makes an archive or adds to it. `told` hears how many percent are done. Returns its code and its complaint.
    pub fn pack(
        &self,
        said: &[String],
        archive: &Path,
        folder: &Path,
        told: &mut dyn FnMut(u8) -> Result<()>,
    ) -> Result<(i32, String)> {
        let mut run = self.run(said, archive, folder)?;
        if let Some(mut out) = run.child.stdout.take() {
            let mut buffer = [0; 4096];
            while let Ok(n @ 1..) = out.read(&mut buffer) {
                if let Some(percent) = seven::percent(&buffer[..n]) {
                    told(percent)?;
                }
            }
        }
        run.end()
    }
}
