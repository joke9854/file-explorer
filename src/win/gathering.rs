//! What files say about themselves, for the columns, the order and the groups that need it. A helper with few rights reads it,
//! several files at a time, first those in sight. All files of a folder are only read when it is put in order by such a thing.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::App;
use super::preview::Link;
use file_explorer::details::{Details, Round};
use file_explorer::listing::{Column, Facts, Location, wide};
use file_explorer::messages::{Ask, Detail, Tell};
use file_explorer::preview::{self, Kind};

/// Other helpers have smaller numbers.
pub const FIRST_LINK: u64 = 3 << 62;
pub const TIMER_GATHER: usize = 36;
pub const TIMER_GATHERED: usize = 37;
/// When no answer comes for so long, one of the files hangs.
const PATIENCE: u32 = 5000;
/// So long after the last file, the helper ends.
const REST: u32 = 15_000;
/// So many are asked for at once, so that the helper never waits for the window.
const AT_ONCE: usize = 16;
/// New values are shown together.
const TOGETHER: u32 = 100;

/// What is known about the files of a folder. Whoever sorts them on a worker takes it as it is at that moment.
pub type Store = Arc<Mutex<Arc<Details>>>;

pub fn now(store: &Store) -> Arc<Details> {
    store.lock().unwrap().clone()
}

/// A file that is being read.
struct Job {
    ticket: u64,
    store: Store,
    /// By which it is known in its folder.
    name: Vec<u16>,
    path: Vec<u16>,
    /// As it is in the list.
    stamp: (u64, u64),
}

impl Job {
    fn is(&self, store: &Store, name: &[u16]) -> bool {
        Arc::ptr_eq(&self.store, store) && self.name == name
    }

    fn done(self, said: &Detail) {
        let mut store = self.store.lock().unwrap();
        Arc::make_mut(&mut store).put(&self.name, self.stamp, said);
    }
}

#[derive(Default)]
pub struct Gatherer {
    link: Option<Link>,
    links: u64,
    ticket: u64,
    asked: Vec<Job>,
    /// The helper ended or hung while it had these, so each of them is tried by itself. One that ends it again is given up.
    alone: VecDeque<Job>,
    answered: Option<Instant>,
    /// When the last way through all files began, and how long it took.
    all: (Option<Instant>, Duration),
    /// Files are being changed, or a drive is about to be taken out, so nothing is opened.
    held: bool,
    drawing: bool,
}

impl Gatherer {
    fn has(&self, store: &Store, name: &[u16]) -> bool {
        let mut all = self.asked.iter().chain(&self.alone);
        all.any(|job| job.is(store, name))
    }

    fn any_of(&self, store: &Store) -> bool {
        let mut all = self.asked.iter().chain(&self.alone);
        all.any(|job| Arc::ptr_eq(&job.store, store))
    }

    pub fn memory(&self) -> usize {
        self.link.as_ref().map_or(0, Link::memory)
    }
}

impl App {
    /// Asks for what is missing, as far as the helper has nothing to do.
    pub fn gather(&mut self) {
        if self.gatherer.held || self.works_go_on() {
            return;
        }
        // Whoever left a folder waits no longer for what is left of it.
        let panes = &self.tabs.now.panes;
        let wanted = |job: &Job| panes.iter().any(|p| Arc::ptr_eq(&p.details, &job.store));
        self.gatherer.alone.retain(wanted);
        if let Some(job) = self.gatherer.alone.pop_front() {
            if self.gatherer.asked.is_empty() {
                self.gather_one(job);
            } else {
                self.gatherer.alone.push_front(job);
            }
            return;
        }
        let active = self.tabs.now.active;
        for p in [active, 1 - active] {
            if p < self.tabs.now.panes.len() && !self.tabs.now.panes[p].loading {
                self.gather_sight(p);
                self.gather_all(p);
            }
        }
    }

    /// The rows on screen, for their columns.
    fn gather_sight(&mut self, p: usize) {
        let pane = &self.tabs.now.panes[p];
        let shown = pane.columns().into_iter().map(|c| c.0);
        let columns: Vec<Column> = shown.filter(|c| c.is_read()).collect();
        if columns.is_empty() {
            return;
        }
        let (store, known) = (pane.details.clone(), now(&pane.details));
        let (items, rows) = (&pane.view.items, pane.view.grid.visible(pane.view.scroll));
        let mut fits = file_explorer::details::Fits::new(columns);
        let mut missing = Vec::new();
        for i in rows.filter(|&i| i < items.len()) {
            let name = items.path(i);
            let facts = items.facts(i);
            if facts.kind == file_explorer::listing::Kind::File
                && fits.file(items.name(i))
                && !known.knows(&name, &facts)
                && !self.gatherer.has(&store, &name)
            {
                missing.push((name.into_owned(), facts));
            }
        }
        let room = AT_ONCE.saturating_sub(self.gatherer.asked.len());
        for (name, facts) in missing.into_iter().take(room) {
            self.gather_file(p, &store, name, facts);
        }
    }

    /// Every file, for the order. When all are read, the files are put in it.
    fn gather_all(&mut self, p: usize) {
        let pane = &mut self.tabs.now.panes[p];
        let columns = match pane.is_complete() {
            true => pane.order().read_columns(),
            false => Vec::new(),
        };
        if columns.is_empty() {
            pane.round = None;
            return;
        }
        let mut round = pane.round.take();
        let pane = &self.tabs.now.panes[p];
        let (items, version) = (pane.whole(), pane.version());
        round.take_if(|r| r.0 != version || r.1.columns() != columns);
        if round.is_none() {
            self.gatherer.all.0 = Some(Instant::now());
        }
        let (_, mut round) = round.unwrap_or_else(|| (version, Round::new(items, columns)));
        let store = pane.details.clone();
        let mut missing = Vec::new();
        if !round.ends(items) {
            let (known, asked) = (now(&store), self.gatherer.asked.len());
            while asked + missing.len() < AT_ONCE
                && let Some(i) = round.next(items, &known, |name| self.gatherer.has(&store, name))
            {
                missing.push((items.path(i).into_owned(), items.facts(i)));
            }
        }
        let ends = round.ends(items);
        for (name, facts) in missing {
            self.gather_file(p, &store, name, facts);
        }
        let over = ends && !self.gatherer.any_of(&store);
        let new = over && std::mem::take(&mut round.read);
        if new && let Some(began) = self.gatherer.all.0.take() {
            self.gatherer.all.1 = began.elapsed();
        }
        if over && !now(&store).is_settled(round.columns()) {
            Arc::make_mut(&mut store.lock().unwrap()).settle(round.columns());
        }
        let pane = &mut self.tabs.now.panes[p];
        pane.round = Some((version, round));
        if over && pane.sort_read(new, &self.post) {
            self.redraw();
        }
    }

    fn gather_file(&mut self, p: usize, store: &Store, name: Vec<u16>, facts: Facts) {
        let Location::Folder(here) = self.tabs.now.panes[p].here() else {
            return;
        };
        let path = here.join(file_explorer::listing::os_string(&name));
        self.gather_one(Job {
            ticket: 0,
            store: store.clone(),
            name,
            path: wide(path.as_os_str()),
            stamp: (facts.modified, facts.size),
        });
    }

    fn gather_one(&mut self, mut job: Job) {
        let g = &mut self.gatherer;
        g.ticket += 1;
        job.ticket = g.ticket;
        let link = g.link.get_or_insert_with(|| {
            g.links += 1;
            Link::new(FIRST_LINK + g.links, self.post.clone())
        });
        link.ask(Ask::Detail {
            ticket: job.ticket,
            picture: preview::kind(&job.path) == Kind::Picture,
            path: job.path.clone(),
        });
        if g.asked.is_empty() {
            g.answered = Some(Instant::now());
            unsafe { SetTimer(Some(self.hwnd), TIMER_GATHER, PATIENCE, None) };
        }
        g.asked.push(job);
    }

    /// Returns whether it was about this.
    pub fn gather_told(&mut self, id: u64, tell: &Tell) -> bool {
        if id < FIRST_LINK {
            return false;
        }
        let g = &mut self.gatherer;
        if let Tell::Detail { ticket, said } = tell
            && g.link.as_ref().is_some_and(|l| l.id == id)
            && let Some(at) = g.asked.iter().position(|j| j.ticket == *ticket)
        {
            let job = g.asked.swap_remove(at);
            g.answered = Some(Instant::now());
            for pane in &mut self.tabs.now.panes {
                if Arc::ptr_eq(&pane.details, &job.store)
                    && let Some((_, round)) = &mut pane.round
                {
                    round.told();
                }
            }
            job.done(said);
            if self.gatherer.asked.is_empty() {
                unsafe { SetTimer(Some(self.hwnd), TIMER_GATHER, REST, None) };
            }
            self.gather();
            self.gather_shows();
        }
        true
    }

    /// Shows what has come a little later, together with what comes until then.
    fn gather_shows(&mut self) {
        if !std::mem::replace(&mut self.gatherer.drawing, true) {
            unsafe { SetTimer(Some(self.hwnd), TIMER_GATHERED, TOGETHER, None) };
        }
    }

    pub fn gather_drawn(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_GATHERED) };
        self.gatherer.drawing = false;
        self.redraw();
    }

    pub fn gather_ended(&mut self, id: u64) -> bool {
        if self.gatherer.link.as_ref().is_some_and(|l| l.id == id) {
            self.gather_failed();
        }
        id >= FIRST_LINK
    }

    /// The helper has hung for a while, or had nothing to do.
    pub fn gather_timer(&mut self) {
        let g = &mut self.gatherer;
        let patience = Duration::from_millis(PATIENCE.into());
        let waited = g.answered.map_or(patience, |since| since.elapsed());
        if !g.asked.is_empty() && waited < patience {
            let rest = (patience - waited).as_millis() as u32 + 1;
            unsafe { SetTimer(Some(self.hwnd), TIMER_GATHER, rest, None) };
            return;
        }
        self.gather_failed();
    }

    fn gather_failed(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_GATHER) };
        let g = &mut self.gatherer;
        g.link = None;
        let mut asked = std::mem::take(&mut g.asked);
        match asked.len() {
            0 => return,
            // Whatever is in this file, it is not tried again.
            1 => asked.remove(0).done(&Detail::default()),
            _ => g.alone.extend(asked),
        }
        self.gather();
        self.gather_shows();
    }

    /// For the box with figures and for measuring.
    pub fn gather_text(&self) -> String {
        let known = now(&self.tabs.now.pane().details);
        format!(
            "Read for columns: {} files, {:.2} MB, all in {:.0} ms",
            known.len(),
            known.bytes() as f64 / 1_048_576.0,
            self.gatherer.all.1.as_secs_f64() * 1000.0
        )
    }

    /// Closes all files at once. Those that are still missing are read when `gather_resume` was called.
    pub fn gather_let_go(&mut self) {
        let g = &mut self.gatherer;
        g.held = true;
        g.link = None;
        g.asked.clear();
        // The ways through all files have passed those already.
        for pane in &mut self.tabs.now.panes {
            pane.round = None;
        }
    }

    pub fn gather_resume(&mut self) {
        self.gatherer.held = false;
    }
}
