//! The helper as the window sees it: a process that can be ended at any moment.

use std::io::BufReader;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::Owned;

use super::super::helper::HELPER;
use super::super::{News, Post};
use super::super::{store, system};
use file_explorer::messages::{Ask, Message, Tell};

/// The most memory the helper may take, whatever is in a file.
const MOST_MEMORY: usize = 1 << 30;

/// Ends the helper when dropped, whatever that is doing.
pub struct Link {
    pub id: u64,
    asks: Sender<Ask>,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    child: Option<Child>,
    ended: bool,
}

impl State {
    fn end(&mut self) {
        self.ended = true;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.state.lock().unwrap().end();
    }
}

impl Link {
    /// Starting a process takes some milliseconds, so the window does not wait for it.
    pub fn new(id: u64, post: Post) -> Link {
        let (asks, waiting) = channel();
        let state = Arc::new(Mutex::new(State::default()));
        let link = Link {
            id,
            asks,
            state: state.clone(),
        };
        std::thread::spawn(move || {
            if run(id, &post, &state, waiting).is_none() {
                state.lock().unwrap().end();
                post.send(News::HelperEnded(id));
            }
        });
        link
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.asks.send(ask);
    }

    /// What the helper takes, in bytes.
    pub fn memory(&self) -> usize {
        let state = self.state.lock().unwrap();
        let process = state.child.as_ref().map(|c| HANDLE(c.as_raw_handle()));
        process.map_or(0, system::memory_of)
    }
}

/// Starts the helper and passes on what is asked. `None` if it could not be started; when it ends
/// later, the other thread tells.
fn run(id: u64, post: &Post, state: &Arc<Mutex<State>>, asks: Receiver<Ask>) -> Option<()> {
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg(HELPER)
        // Only for whoever looks at the list of processes, tests included.
        .arg(match id >> 62 {
            0 => "for-preview",
            1 => "for-details",
            3 => "for-columns",
            _ => "for-wallpaper",
        })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let job = tie(&child, MOST_MEMORY, Default::default());
    let mut to = child.stdin.take()?;
    let from = child.stdout.take()?;
    {
        let mut state = state.lock().unwrap();
        state.child = Some(child);
        if state.ended {
            state.end();
            return Some(());
        }
    }
    let (news, theirs) = (post.clone(), state.clone());
    std::thread::spawn(move || {
        let mut from = BufReader::with_capacity(64 << 10, from);
        let mut noted = false;
        while let Ok(tell) = Tell::receive(&mut from) {
            if let Tell::Crashed(place, message) = tell {
                let text = |units: &[u16]| String::from_utf16_lossy(units);
                store::note_crash("preview helper", &text(&place), &text(&message));
                noted = true;
                continue;
            }
            news.send(News::Helper(id, tell));
        }
        if !noted && let Some(code) = crash_of(&theirs) {
            // It was a codec or another part of Windows, and this is all that is known from outside.
            store::note_crash(
                "preview helper",
                "",
                &format!("ended with code {code:#010x}"),
            );
        }
        news.send(News::HelperEnded(id));
    });
    while let Ok(ask) = asks.recv() {
        if ask.send(&mut to).is_err() {
            break;
        }
    }
    drop(job);
    Some(())
}

/// The code the helper ended with, if it was not ended by the window and not in peace.
fn crash_of(state: &Mutex<State>) -> Option<i32> {
    for _ in 0..20 {
        {
            let mut state = state.lock().unwrap();
            if state.ended {
                return None;
            }
            if let Some(ended) = state.child.as_mut()?.try_wait().ok()? {
                // 1 and -1 are what Task Manager and the like leave behind.
                return ended.code().filter(|c| !matches!(c, -1..=1));
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Sees to it that a helper never outlives this program, and never takes all of the memory. `more` are further limits:
/// with `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` it cannot start other processes.
pub fn tie(child: &Child, most_memory: usize, more: JOB_OBJECT_LIMIT) -> Option<Owned<HANDLE>> {
    unsafe {
        let job = Owned::new(CreateJobObjectW(None, None).ok()?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY | more;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = most_memory;
        SetInformationJobObject(
            *job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )
        .ok()?;
        AssignProcessToJobObject(*job, HANDLE(child.as_raw_handle())).ok()?;
        Some(job)
    }
}
