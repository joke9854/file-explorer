//! How large folders are, for the one below the mouse, the selected and the open one. One worker counts one folder at a time while
//! the disk has nothing better to do. What the preview was about is counted to its end, one after the other.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::render::Hit;
use super::search::Disk;
use super::{App, News, Post, store};
use file_explorer::choices::Movement;
use file_explorer::frame::PREVIEW;
use file_explorer::guard;
use file_explorer::listing::wide;
use file_explorer::sidebar::DriveKind;
use file_explorer::weigh::{self, Part, Queue, Step, Wanted, Weighing, Weight};
use file_explorer::{format, words};

pub const TIMER_RING: usize = 34;
pub const TIMER_AGAIN: usize = 35;
/// The ring turns this often while someone sees it, in milliseconds.
const RING: u32 = 33;
/// A folder that is counted sooner gets no ring.
const PATIENCE: Duration = Duration::from_millis(500);
/// How often it is told how far it is.
const TELLS: Duration = Duration::from_millis(200);
const MOST_KEPT: usize = 64;
/// How long the thread waits for more to do.
const IDLE: Duration = Duration::from_secs(5);
/// Nobody waits longer than this for the folder that is being read.
pub const LETS_GO: Duration = Duration::from_millis(500);
/// The same for the thread of the window.
pub const LETS_GO_NOW: Duration = Duration::from_millis(200);
/// A drive that someone wanted to take out and that is still there may be read again after this.
const HELD: Duration = Duration::from_secs(10);

/// What there is to say about the size of a folder.
#[derive(Clone, Default)]
pub struct Told {
    pub text: String,
    /// It is being counted, and that takes a while.
    pub ring: bool,
    pub weight: Option<Arc<Weight>>,
    /// Whether a bar compares the largest things in it.
    pub bars: bool,
    /// Whether what is hidden is named, and otherwise whether it is one line.
    pub named: bool,
    pub line: bool,
}

impl Told {
    /// What takes the most space in it. A single thing is no news.
    pub fn largest(&self) -> Vec<Part> {
        let together = self.line.then(|| words::common::HIDDEN_FILES.now());
        let weight = self.weight.as_ref();
        let parts = weight.map(|w| w.largest(self.named, together));
        parts.filter(|p| p.len() > 1).unwrap_or_default()
    }
}

struct Known {
    weight: Arc<Weight>,
    at: Instant,
    took: Duration,
    /// Something in it has changed since.
    changed: bool,
}

#[derive(Default)]
pub struct Weights {
    shared: Arc<Shared>,
    /// `None` for those that cannot be counted.
    known: HashMap<PathBuf, Option<Known>>,
    /// What someone looks at now. What matters most comes first.
    looks: Vec<(PathBuf, bool)>,
    asked: Queue,
    /// What the worker was told last.
    told: Vec<Wanted>,
    paused: bool,
    held: Option<Instant>,
    /// Folders in the last one, and how long it took, for the box with figures.
    pub last: Option<(usize, Duration)>,
}

/// An answer of the worker.
pub struct Answer {
    ticket: u64,
    /// `None` if the folder cannot be read.
    weight: Option<Weight>,
    folders: usize,
    took: Duration,
    done: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// There is something else to do.
    wake: Condvar,
    /// A folder was let go of.
    rest: Condvar,
    stop: AtomicBool,
}

#[derive(Default)]
struct State {
    wanted: Vec<Wanted>,
    paused: bool,
    /// A folder is being read at this moment.
    reading: bool,
    alive: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

struct Job {
    ticket: u64,
    disk: Disk,
    weighing: Weighing,
    took: Duration,
    told: Instant,
}

/// Counts until nobody has wanted anything for a while.
fn work(shared: &Shared, post: &Post) {
    let mut jobs: Vec<Job> = Vec::new();
    let mut idle = Instant::now();
    loop {
        let (ticket, path) = {
            let mut s = shared.lock();
            loop {
                let now = Instant::now();
                s.wanted.retain(|w| w.until.is_none_or(|until| until > now));
                jobs.retain(|j| s.wanted.iter().any(|w| w.ticket == j.ticket));
                let goes = |w: &&Wanted| w.until.is_none() && w.from <= now;
                let ready = s.wanted.iter().find(goes).cloned();
                if let Some(ready) = ready.filter(|_| !s.paused) {
                    shared.stop.store(false, Relaxed);
                    s.reading = true;
                    break (ready.ticket, ready.path);
                }
                if !s.wanted.is_empty() {
                    idle = now;
                }
                let times = s.wanted.iter().map(|w| w.until.unwrap_or(w.from));
                let next = times.filter(|&t| t > now).min();
                let until = next.unwrap_or(idle + IDLE);
                if until <= now && s.wanted.is_empty() {
                    s.alive = false;
                    return;
                }
                // While everything rests, whoever changes that says so.
                let wait = until.saturating_duration_since(now);
                s = shared.wake.wait_timeout(s, wait).unwrap().0;
            }
        };
        let at = jobs.iter().position(|j| j.ticket == ticket);
        let at = at.unwrap_or_else(|| {
            jobs.push(Job {
                ticket,
                disk: Disk::to_weigh(&path),
                weighing: Weighing::default(),
                took: Duration::ZERO,
                told: Instant::now(),
            });
            jobs.len() - 1
        });
        let job = &mut jobs[at];
        let began = Instant::now();
        let first = job.weighing.folders == 0;
        // Windows then lets everything else go first, on the disk too. Only while reading: nobody may have to wait for a lock
        // that is held by a thread whose turn never comes.
        let priority = |mode| unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), mode);
        };
        priority(THREAD_MODE_BACKGROUND_BEGIN);
        let step = match first && !job.disk.is_here() {
            true => Step::Failed,
            false => {
                let stopped = || shared.stop.load(Relaxed);
                job.weighing.step(&job.disk, &stopped)
            }
        };
        priority(THREAD_MODE_BACKGROUND_END);
        job.took += began.elapsed();
        // What may not be read is left out, but a drive that was taken out has no size.
        let gone = step == Step::Done && job.weighing.weight().least && !job.disk.is_here();
        let step = if gone { Step::Failed } else { step };
        let done = matches!(step, Step::Done | Step::Failed);
        {
            let mut s = shared.lock();
            s.reading = false;
            shared.rest.notify_all();
            if done {
                s.wanted.retain(|w| w.ticket != ticket);
            }
        }
        if done || step == Step::More && job.told.elapsed() > TELLS {
            job.told = Instant::now();
            post.send(News::Weighed(Answer {
                ticket,
                weight: (step != Step::Failed).then(|| job.weighing.weight()),
                folders: job.weighing.folders,
                took: job.took,
                done,
            }));
        }
    }
}

impl Weights {
    /// Says what someone looks at now, each with whether the preview is about it, and whether there is a preview. Returns when to ask again,
    /// because something is to be counted once more by then.
    fn look(
        &mut self,
        looks: Vec<(PathBuf, bool)>,
        preview: bool,
        pause: bool,
        post: &Post,
    ) -> Option<Duration> {
        let mut again: Option<Duration> = None;
        let now = Instant::now();
        self.asked.drop_old(now);
        for (path, _) in &looks {
            if self.asked.has(path) {
                continue;
            }
            let looked = self.looks.iter().any(|l| l.0 == *path);
            let ask = match self.known.get(path) {
                None => true,
                Some(None) => false,
                Some(Some(k)) if looked && k.changed => {
                    let rests = weigh::rests(k.took).checked_sub(k.at.elapsed());
                    let rests = rests.filter(|r| !r.is_zero());
                    if let Some(rests) = rests {
                        again = Some(again.map_or(rests, |a| a.min(rests)));
                    }
                    rests.is_none()
                }
                Some(Some(k)) => !looked && (k.changed || k.at.elapsed() > weigh::FRESH),
            };
            if ask {
                self.asked.ask(path.clone(), now);
            }
        }
        self.asked.sees(&looks, preview, now);
        let wanted = self.asked.wanted(&looks);
        self.looks = looks;
        self.tell(wanted, pause, post);
        again
    }

    /// Tells the worker what to do, unless it knows. It needs not be asked for every picture of the window.
    fn tell(&mut self, wanted: Vec<Wanted>, pause: bool, post: &Post) {
        if self.told == wanted && self.paused == pause {
            return;
        }
        let first = |all: &[Wanted]| all.iter().find(|w| w.until.is_none()).map(|w| w.ticket);
        let mut s = self.shared.lock();
        if pause || first(&s.wanted) != first(&wanted) {
            self.shared.stop.store(true, Relaxed);
        }
        (self.told, self.paused) = (wanted.clone(), pause);
        (s.wanted, s.paused) = (wanted, pause);
        if !s.alive && !s.wanted.is_empty() {
            s.alive = true;
            let (shared, post) = (self.shared.clone(), post.clone());
            std::thread::spawn(move || work(&shared, &post));
        }
        self.shared.wake.notify_all();
    }

    fn looked_at(&self, path: &Path) -> bool {
        self.looks.iter().any(|l| l.0 == path)
    }

    /// Returns whether it is about something that someone looks at.
    fn answer(&mut self, answer: Answer) -> bool {
        // Nobody wants to know any more, or it was before a change.
        let all = &mut self.asked.all;
        let Some(at) = all.iter().position(|a| a.ticket == answer.ticket) else {
            return false;
        };
        let weight = answer.weight.map(Arc::new);
        if !answer.done {
            all[at].so_far = weight;
            let path = &self.asked.all[at].path;
            return self.looked_at(path);
        }
        let asked = all.remove(at);
        let seen = self.looked_at(&asked.path);
        self.last = Some((answer.folders, answer.took));
        if self.known.len() >= MOST_KEPT {
            let looks = &self.looks;
            self.known.retain(|p, _| looks.iter().any(|l| l.0 == *p));
        }
        let known = weight.map(|weight| Known {
            weight,
            at: Instant::now(),
            took: answer.took,
            changed: asked.changed,
        });
        self.known.insert(asked.path, known);
        seen
    }

    fn told(&self, path: &Path) -> Option<Told> {
        let asked = self.asked.all.iter().find(|a| a.path == path);
        let ring = asked.is_some_and(|a| a.since.elapsed() > PATIENCE);
        let known = match self.known.get(path) {
            // It cannot be read.
            Some(None) => return None,
            Some(Some(k)) => Some(&k.weight),
            None => None,
        };
        let so_far = asked.and_then(|a| a.so_far.as_ref());
        let weight = known.or(so_far);
        let text = weight.map_or(String::new(), |w| {
            let bytes = format::bytes(w.bytes);
            match (known, w.least) {
                (None, _) => words::sizes::SO_FAR.with(bytes),
                (Some(_), true) => words::sizes::AT_LEAST.with(bytes),
                (Some(_), false) => bytes,
            }
        });
        Some(Told {
            text,
            ring,
            weight: weight.cloned(),
            bars: false,
            named: false,
            line: false,
        })
    }

    /// Everything is counted again when someone looks at it, because the person changed something.
    pub fn forget(&mut self) {
        self.known.clear();
        self.asked.all.clear();
        self.looks.clear();
        self.told.clear();
        self.shared.lock().wanted.clear();
        self.shared.stop.store(true, Relaxed);
    }

    /// Something in this folder has changed.
    pub fn changed(&mut self, folder: &Path) {
        for (path, known) in &mut self.known {
            if let Some(known) = known
                && folder.starts_with(path)
            {
                known.changed = true;
            }
        }
        for asked in &mut self.asked.all {
            asked.changed |= folder.starts_with(&asked.path);
        }
    }

    /// Reads nothing more for now. What it returns waits until the last folder is let go of, which a worker has to call.
    pub fn let_go(&mut self, most: Duration) -> impl FnOnce() + Send + use<> {
        self.held = Some(Instant::now());
        self.paused = true;
        self.shared.lock().paused = true;
        self.shared.stop.store(true, Relaxed);
        let shared = self.shared.clone();
        move || {
            let s = shared.lock();
            let _ = shared.rest.wait_timeout_while(s, most, |s| s.reading);
        }
    }

    /// The drive stays after all, or what was to be changed is.
    pub fn resume(&mut self) {
        self.held = None;
        // What could not be read may be there again.
        self.known.retain(|_, known| known.is_some());
    }
}

/// `--bench <file> --weigh <folder>`: how long a folder takes, first with the lowest priority, as in use, and then with the usual one.
/// Twice each, since Windows remembers what it has read. `FILE_EXPLORER_TEST_WEIGH` has another number of times, and then all are `low`
/// or `usual`.
pub fn bench(report: &Path, folder: &Path) {
    let mut out = String::new();
    let chosen = std::env::var("FILE_EXPLORER_TEST_WEIGH").unwrap_or_default();
    let chosen = chosen.split_once(' ');
    let times = chosen.and_then(|c| c.1.parse().ok()).unwrap_or(4);
    for turn in 0..times {
        let low = chosen.map_or(turn % 2 == 0, |c| c.0 == "low");
        let priority = |mode| unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), mode);
        };
        if low {
            priority(THREAD_MODE_BACKGROUND_BEGIN);
        }
        let (disk, mut weighing) = (Disk::to_weigh(folder), Weighing::default());
        let (began, mut longest) = (Instant::now(), Duration::ZERO);
        loop {
            let one = Instant::now();
            let step = weighing.step(&disk, &|| false);
            longest = longest.max(one.elapsed());
            if step != Step::More {
                break;
            }
        }
        if low {
            priority(THREAD_MODE_BACKGROUND_END);
        }
        let weight = weighing.weight();
        out += &format!(
            "folder sizes: {} folders with {} bytes in {:.2} s with {} priority, one folder at most {:.0} ms{}\n",
            weighing.folders,
            weight.bytes,
            began.elapsed().as_secs_f64(),
            if low { "low" } else { "usual" },
            longest.as_secs_f64() * 1000.0,
            if weight.least {
                ", some may not be read"
            } else {
                ""
            },
        );
        if turn == 0 {
            for (what, show_hidden) in [("not shown", false), ("shown", true)] {
                let part = |p: Part| format!("{} {}", String::from_utf16_lossy(&p.name), p.bytes);
                let parts = weight.largest(show_hidden, Some(words::common::HIDDEN_FILES.now()));
                let parts: Vec<_> = parts.into_iter().map(part).collect();
                out += &format!("the most, hidden files {what}: {}\n", parts.join(", "));
            }
        }
    }
    store::report(report, &out);
}

impl Drop for Weights {
    fn drop(&mut self) {
        self.forget();
        self.shared.wake.notify_all();
    }
}

impl App {
    /// Whether the size of this folder can be found out: not that of a whole drive, and only on this PC.
    pub fn can_weigh(&self, path: &Path) -> bool {
        self.choices.weigh
            // What Windows has noted about those is enough.
            && !guard::in_bin(&wide(path.as_os_str()))
            && path.parent().is_some()
            && self
                .sidebar
                .drive_of(path)
                .is_some_and(|d| matches!(d.kind, DriveKind::Fixed | DriveKind::Removable))
    }

    pub fn weight_of(&self, path: &Path) -> Option<Told> {
        self.can_weigh(path)
            .then(|| self.weights.told(path))
            .flatten()
            .map(|told| Told {
                bars: self.choices.bars,
                named: self.show_hidden,
                line: self.choices.hidden_line,
                ..told
            })
    }

    /// Counts what is on screen and nothing else. Called for every picture of the window.
    pub fn sync_weights(&mut self) {
        if !self.choices.weigh && !self.weights.asked.all.is_empty() {
            self.weights.forget();
        }
        let mut looks: Vec<(PathBuf, bool)> = Vec::new();
        let card = self.controls.card.as_ref().and_then(|c| c.weighs.clone());
        let beside = self.frame().preview().and(self.preview.subject.as_ref());
        let beside = beside
            .filter(|s| s.is_folder())
            .map(|s| (s.path.clone(), true));
        for (path, preview) in card.map(|p| (p, false)).into_iter().chain(beside) {
            if let Some(look) = looks.iter_mut().find(|l| l.0 == path) {
                look.1 |= preview;
            } else if self.can_weigh(&path) {
                looks.push((path, preview));
            }
        }
        if matches!(self.controls.focus, Some(Hit::Preview(_))) && self.more_button().is_none() {
            self.controls.focus = None;
        }
        let calm = self.choices.movement == Movement::Off || self.controls.look.still;
        if let Some(r) = &mut self.renderer {
            r.calm = calm;
        }
        self.weights.held.take_if(|h| h.elapsed() > HELD);
        let pause = self.weights.held.is_some() || self.files_change();
        // Home has no preview, and counting goes on all the same. A minimised window has no room for one, and then it rests.
        let mut frame = self.frame();
        frame.preview = (self.preview.open).then(|| self.preview.width.unwrap_or(PREVIEW));
        let preview = frame.preview().is_some();
        let again = self.weights.look(looks, preview, pause, &self.post);
        if let Some(again) = again {
            let after = again.as_millis() as u32 + 50;
            unsafe { SetTimer(Some(self.hwnd), TIMER_AGAIN, after, None) };
        }
        let weights = &self.weights;
        let asked = weights.asked.all.iter();
        let seen = asked.filter(|a| weights.looked_at(&a.path));
        let since = seen.map(|a| a.since.elapsed()).max();
        if let Some(since) = since.filter(|_| !pause) {
            // Most folders are counted before there is a ring at all.
            let first = PATIENCE.saturating_sub(since);
            let after = RING.max(first.as_millis() as u32 + 1);
            unsafe { SetTimer(Some(self.hwnd), TIMER_RING, after, None) };
        }
    }

    /// Draws the ring a little further, as long as there is something to count.
    pub fn ring_turns(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_RING) };
        self.fill_card();
        self.redraw();
    }

    /// Something that changed all the time has rested for long enough.
    pub fn weigh_again(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_AGAIN) };
        self.redraw();
    }

    /// The window cannot be seen any more.
    pub fn nobody_looks(&mut self) {
        // Everything goes on from where it is when the window is seen again.
        let wanted = self.weights.told.clone();
        self.weights.tell(wanted, true, &self.post);
    }

    pub fn weighed(&mut self, answer: Answer) {
        if self.weights.answer(answer) {
            self.fill_card();
            self.redraw();
        }
    }
}
