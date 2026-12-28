//! Compressing and extracting, on the side of the window: what the person asked for, how far it is, and handing over what is
//! finished to `files.rs`. The work is done by a process of its own (`archiver.rs`), one after the other.

use std::collections::VecDeque;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::BufReader;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::archiver::ARCHIVER;
use super::controls::Fresh;
use super::files::{Item, Placed, Task, Told};
use super::{App, News, Post, seven, store};
use file_explorer::archive::take::Count;
use file_explorer::archive::talk::{OUT, Order, Say, work_name};
use file_explorer::archive::{self, Fault, Kind, Level};
use file_explorer::format::{bytes, grouped};
use file_explorer::guard;
use file_explorer::history::Visit;
use file_explorer::listing::{Location, wide};
use file_explorer::words::{Text, archives as texts, common};

pub const TIMER_ARCHIVE: usize = 31;
/// What takes less is not worth a message about how far it is, in milliseconds.
const QUIET: u32 = 500;
/// Stands for cancelling in the button of the message. No operation has this number.
pub const CANCEL: u64 = u64::MAX - 1;

/// What the person asked for.
#[derive(Clone, Debug)]
pub enum Wish {
    Pack {
        items: Vec<Item>,
        /// The folder for the archive, and its name without the ending.
        to: PathBuf,
        title: String,
        kind: Kind,
        level: Level,
    },
    Unpack {
        archives: Vec<Item>,
        to: PathBuf,
        /// Each into a folder of its own.
        own: bool,
        /// Goes there when it is done.
        show: bool,
    },
}

impl Wish {
    fn to(&self) -> &Path {
        match self {
            Wish::Pack { to, .. } | Wish::Unpack { to, .. } => to,
        }
    }
}

struct Job {
    id: u64,
    wish: Wish,
    /// The pane it was asked for in, and how often the person had pressed something then.
    pane: u64,
    pressed: u64,
    /// The last operation before it, so that Ctrl+Z knows what came later.
    after: u64,
    work: PathBuf,
    began: Instant,
    link: Option<Link>,
    going: (u64, u64),
    bad: Vec<(u32, Fault)>,
    done: bool,
}

#[derive(Default)]
pub struct Archives {
    /// Whether 7-Zip is installed.
    pub seven: bool,
    /// The first one goes on, the others wait.
    jobs: VecDeque<Job>,
    /// Finished ones that `files.rs` moves to their place, by the number of that operation. Their process waits meanwhile.
    placing: Vec<(u64, Job)>,
    last: u64,
    /// How far it is, in words, when it takes long enough.
    text: Option<String>,
    /// Which of the two did the last one, how long it took, and how many bytes of how many were only stored, for the box with figures.
    pub used: Option<(&'static str, Duration, (u64, u64))>,
}

impl Archives {
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn is_idle(&self) -> bool {
        self.jobs.is_empty() && self.placing.is_empty()
    }
}

/// The process for one job. When this is dropped it removes everything that it has written, and ends.
struct Link {
    to: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    to: Option<ChildStdin>,
    ended: bool,
}

impl Drop for Link {
    fn drop(&mut self) {
        let mut state = self.to.lock().unwrap();
        state.ended = true;
        state.to = None;
    }
}

fn start(order: &Order) -> Option<(Child, ChildStdin)> {
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg(ARCHIVER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let mut to = child.stdin.take()?;
    order.send(&mut to).ok()?;
    Some((child, to))
}

/// Has a folder removed that a process of ours could not remove itself. Returns whether it is gone.
fn clean(work: &Path) -> bool {
    let gone =
        || matches!(work.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    if gone() {
        return true;
    }
    let order = Order::Clean {
        work: wide(work.as_os_str()),
    };
    // It ends by itself when it is done, and `to` stays open until then.
    if let Some((mut child, to)) = start(&order) {
        let _ = child.wait();
        drop(to);
    }
    gone()
}

/// What can wait until the window is there.
pub fn at_start(post: Post) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        post.send(News::Seven(seven::find().is_some()));
        tidy();
    });
}

/// Looks for what an earlier run has left, for example after a power cut. Only what is in our own notes is looked at.
fn tidy() {
    for (note, work) in store::noted_works() {
        // A drive that is not there now may come back.
        let reachable = work.parent().is_some_and(Path::exists);
        if reachable && clean(&work) {
            store::work_is_gone(&note);
        }
    }
}

/// Asks whether 7-Zip is there. It can come and go while this program runs.
pub fn ask_seven(post: Post) {
    std::thread::spawn(move || post.send(News::Seven(seven::find().is_some())));
}

impl Link {
    fn new(id: u64, order: Order, work: PathBuf, post: Post) -> Link {
        let state = Arc::new(Mutex::new(State::default()));
        let link = Link { to: state.clone() };
        std::thread::spawn(move || {
            let note = store::note_work(&work);
            let mut ended = false;
            if !state.lock().unwrap().ended
                && let Some((mut child, to)) = start(&order)
            {
                {
                    let mut state = state.lock().unwrap();
                    if !state.ended {
                        state.to = Some(to);
                    }
                }
                if let Some(from) = child.stdout.take() {
                    let mut from = BufReader::new(from);
                    while let Ok(say) = Say::receive(&mut from) {
                        if let Say::Crashed(place, message) = say {
                            store::note_crash("archiver", &place, &message);
                            break;
                        }
                        ended |= matches!(say, Say::Done { .. } | Say::Failed(_));
                        post.send(News::Archive(id, say));
                    }
                }
                let _ = child.wait();
            }
            if !ended {
                let why = Fault::Other(texts::ENDED.now().into());
                post.send(News::Archive(id, Say::Failed(why)));
            }
            // Usually it is gone already.
            if clean(&work)
                && let Some(note) = note
            {
                store::work_is_gone(&note);
            }
        });
        link
    }
}

fn chance() -> u128 {
    let one = || RandomState::new().build_hasher().finish() as u128;
    one() << 64 | one()
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// "“a.txt”" or "3 items".
pub fn label(items: &[Item]) -> String {
    match items {
        [one] => common::QUOTED.with(name_of(&one.path)),
        _ => common::ITEMS.with(grouped(items.len())),
    }
}

/// Whether all of them are archives, by their names.
pub fn are_archives(items: &[Item]) -> bool {
    let one = |i: &Item| !i.folder && archive::form(&name_of(&i.path)).is_some();
    !items.is_empty() && items.iter().all(one)
}

/// Why something did not work, in words. `name` is what it was about.
fn explained(fault: &Fault, name: &str) -> String {
    match fault {
        Fault::Damaged => texts::DAMAGED.with(name),
        Fault::Password => texts::PASSWORD.with(name),
        Fault::NoRoom => texts::NO_ROOM.now().into(),
        Fault::NeedsSeven => texts::NEEDS_SEVEN.with(name),
        Fault::Unknown => texts::UNKNOWN.with(name),
        Fault::Memory => texts::MEMORY.with(name),
        Fault::Unread(first, 0 | 1) => texts::UNREAD_ONE.with(first),
        Fault::Unread(first, all) => texts::UNREAD.fill(&[first, &grouped(*all as usize)]),
        Fault::Changed(name) => texts::CHANGED.with(name),
        Fault::Name(name) => texts::BAD_NAME.with(name),
        Fault::Twins(name) => texts::TWINS.with(name),
        Fault::Online(name) => texts::ONLINE.with(name),
        Fault::Denied => texts::DENIED.now().into(),
        Fault::Empty => texts::EMPTY.now().into(),
        Fault::Stopped => texts::CANCELLED.now().into(),
        Fault::Other(why) => why.clone(),
    }
}

/// What was left out or has another name.
fn remarks(count: &Count) -> Vec<String> {
    let say = |n: u64, one: Text, more: Text| match n {
        0 => None,
        1 => Some(one.now().to_owned()),
        n => Some(more.with(grouped(n as usize))),
    };
    let all = [
        say(count.links, texts::LINK_LEFT, texts::LINKS_LEFT),
        say(count.outside, texts::OUTSIDE_ONE, texts::OUTSIDE),
        say(count.renamed, texts::RENAMED_ONE, texts::RENAMED),
    ];
    all.into_iter().flatten().collect()
}

impl App {
    /// Compresses or extracts, after what is going on already.
    pub fn archive(&mut self, wish: Wish, pane: u64) {
        self.archives.last += 1;
        let work = wish.to().join(work_name(chance()));
        self.archives.jobs.push_back(Job {
            id: self.archives.last,
            wish,
            pane,
            pressed: self.works.pressed,
            after: self.works.last_id(),
            work,
            began: Instant::now(),
            link: None,
            going: (0, 0),
            bad: Vec::new(),
            done: false,
        });
        self.next_archive();
    }

    /// Extracts archives beside themselves, wherever each of them is.
    pub fn unpack_there(&mut self, archives: Vec<Item>, own: bool, show: bool, pane: u64) {
        let mut groups: Vec<(PathBuf, Vec<Item>)> = Vec::new();
        for item in archives {
            let Some(at) = item.path.parent().map(Path::to_path_buf) else {
                continue;
            };
            match groups.iter_mut().find(|g| g.0 == at) {
                Some(group) => group.1.push(item),
                None => groups.push((at, vec![item])),
            }
        }
        let show = show && groups.len() == 1;
        for (to, archives) in groups {
            let wish = Wish::Unpack {
                archives,
                to,
                own,
                show,
            };
            self.archive(wish, pane);
        }
    }

    fn next_archive(&mut self) {
        let post = self.post.clone();
        let Some(job) = self.archives.jobs.front_mut().filter(|j| j.link.is_none()) else {
            return;
        };
        let paths = |items: &[Item]| items.iter().map(|i| wide(i.path.as_os_str())).collect();
        let work = wide(job.work.as_os_str());
        let order = match &job.wish {
            Wish::Pack {
                items,
                title,
                kind,
                level,
                ..
            } => Order::Pack {
                work,
                items: paths(items),
                kind: *kind,
                level: *level,
                name: format!("{title}{}", kind.ending()),
                seven: true,
            },
            Wish::Unpack { archives, .. } => Order::Unpack {
                work,
                archives: paths(archives),
                seven: true,
            },
        };
        job.began = Instant::now();
        job.link = Some(Link::new(job.id, order, job.work.clone(), post));
        unsafe { SetTimer(Some(self.hwnd), TIMER_ARCHIVE, QUIET, None) };
    }

    /// It has gone on long enough to say so.
    pub fn archive_late(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_ARCHIVE) };
        self.tell_archive();
    }

    /// Puts into words how far it is.
    fn tell_archive(&mut self) {
        let late = |j: &&Job| j.began.elapsed() >= Duration::from_millis(QUIET as u64);
        let job = self.archives.jobs.front().filter(late);
        let text = job.map(|job| {
            let (done, all) = job.going;
            let percent = (all > 0).then(|| (done as f64 / all as f64 * 100.0).min(100.0) as u32);
            match (&job.wish, percent) {
                (Wish::Pack { title, kind, .. }, percent) => {
                    let name = format!("{title}{}", kind.ending());
                    match percent {
                        Some(n) => texts::PACKS_AT.fill(&[&name, &n]),
                        None => texts::PACKS.with(name),
                    }
                }
                (Wish::Unpack { archives, .. }, Some(n)) => {
                    texts::UNPACKS_AT.fill(&[&label(archives), &n])
                }
                (Wish::Unpack { archives, .. }, None) if done > 0 => {
                    texts::UNPACKS_SIZE.fill(&[&label(archives), &bytes(done)])
                }
                (Wish::Unpack { archives, .. }, None) => texts::UNPACKS.with(label(archives)),
            }
        });
        if text == self.archives.text {
            return;
        }
        if self.archives.text.is_none() && self.works.notice().is_none() {
            self.appears(Fresh::Notice);
        }
        self.archives.text = text;
        self.redraw();
    }

    /// Something from the process of this job.
    pub fn archive_says(&mut self, id: u64, say: Say) {
        let Some(job) = self.archives.jobs.front_mut().filter(|j| j.id == id) else {
            return;
        };
        match say {
            Say::Going(done, all) => {
                job.going = (done, all);
                self.tell_archive();
            }
            Say::Bad(which, fault) => job.bad.push((which, fault)),
            Say::Done {
                count,
                by_seven,
                stored,
            } => {
                job.done = true;
                self.archive_done(count, by_seven, stored);
            }
            Say::Failed(fault) => self.archive_failed(&fault),
            Say::Crashed(..) => {}
        }
    }

    /// Takes the first job off the list, and the message about it.
    fn archive_ends(&mut self) -> Option<Job> {
        let job = self.archives.jobs.pop_front();
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_ARCHIVE) };
        self.archives.text = None;
        self.next_archive();
        self.redraw();
        job
    }

    fn archive_failed(&mut self, fault: &Fault) {
        let Some(job) = self.archive_ends() else {
            return;
        };
        let name = match &job.wish {
            Wish::Pack { title, kind, .. } => format!("{title}{}", kind.ending()),
            Wish::Unpack { archives, .. } => {
                archives.first().map_or(String::new(), |a| name_of(&a.path))
            }
        };
        let why = explained(fault, &name);
        self.notify(format!("{why} {}", texts::NOTHING.now()));
        self.archives_idle();
    }

    fn archive_done(&mut self, count: Count, by_seven: bool, stored: (u64, u64)) {
        let Some(job) = self.archive_ends() else {
            return;
        };
        let way = if by_seven { "7-Zip" } else { "built in" };
        self.archives.used = Some((way, job.began.elapsed(), stored));
        let out = job.work.join(OUT);
        let mut more = remarks(&count);
        let (all, told) = match &job.wish {
            Wish::Pack {
                items, title, kind, ..
            } => {
                let name = format!("{title}{}", kind.ending());
                let item = Item {
                    path: out.join(&name),
                    folder: false,
                };
                let told = Told {
                    text: texts::PACKED,
                    what: label(items),
                    to: None,
                    more: more.join(" "),
                };
                (vec![Placed::Named(item, name)], told)
            }
            Wish::Unpack {
                archives, to, own, ..
            } => {
                let mut all = Vec::new();
                let mut good = Vec::new();
                for (i, archive) in archives.iter().enumerate() {
                    let name = name_of(&archive.path);
                    if let Some((_, fault)) = job.bad.iter().find(|b| b.0 as usize == i) {
                        let why = explained(fault, &name);
                        more.push(texts::NOT_THIS.fill(&[&name, &why]));
                        continue;
                    }
                    good.push(archive.clone());
                    let folder = out.join(i.to_string());
                    all.push(match own {
                        true => {
                            let name = archive::names::allowed(archive::base(&name)).0;
                            let item = Item {
                                path: folder,
                                folder: true,
                            };
                            Placed::Named(item, name)
                        }
                        false => Placed::Inside(folder),
                    });
                }
                if all.is_empty() {
                    more.push(texts::NOTHING.now().into());
                    self.notify(more.join(" "));
                    return self.archives_idle();
                }
                let told = Told {
                    text: texts::UNPACKED,
                    what: label(&good),
                    to: (!own || good.len() > 1).then(|| name_of(to)),
                    more: more.join(" "),
                };
                (all, told)
            }
        };
        let to = job.wish.to().to_path_buf();
        let id = self.start(Task::Place(all, to, told));
        self.works.asked_before(id, job.pane, job.pressed);
        self.archives.placing.push((id, job));
    }

    /// What was finished is in its place now, or could not get there. Its process removes what is left and ends.
    pub fn archive_placed(&mut self, id: u64, changes: &[(Option<PathBuf>, Option<PathBuf>)]) {
        let Some(at) = self.archives.placing.iter().position(|p| p.0 == id) else {
            return;
        };
        let (_, job) = self.archives.placing.remove(at);
        let Wish::Unpack {
            to,
            own,
            show: true,
            ..
        } = &job.wish
        else {
            return;
        };
        // Whoever has gone on to something else is not taken away from it.
        let some = changes
            .iter()
            .filter_map(|c| c.1.as_ref())
            .collect::<Vec<_>>();
        if some.is_empty() || job.pressed != self.works.pressed {
            return;
        }
        let place = match some[..] {
            [one] if *own => one.clone(),
            _ => to.clone(),
        };
        if *self.tabs.now.pane().here() != Location::Folder(place.clone()) {
            self.go(Visit::new(Location::Folder(place)));
        }
    }

    /// Whether Ctrl+Z is for a job, because nothing was done since it was asked for.
    pub fn archive_is_last(&self) -> bool {
        let last = self.archives.jobs.back();
        last.is_some_and(|j| self.next_undo().id().is_none_or(|id| id <= j.after))
    }

    /// Cancels the first job, or the one that was asked for last.
    pub fn cancel_archive(&mut self, latest: bool) {
        let jobs = &mut self.archives.jobs;
        if latest && jobs.len() > 1 {
            jobs.pop_back();
        } else if self.archive_ends().is_none() {
            return self.has_changed();
        }
        self.notify(texts::CANCELLED.now());
        self.archives_idle();
    }

    /// Esc, while the message says how far it is, or that the window waits for it. Returns whether that was so.
    pub fn archive_cancelled(&mut self) -> bool {
        let said = !self.archives.jobs.is_empty()
            && (self.works.closing
                || self.archives.text.is_some() && self.works.notice().is_none());
        if said {
            self.cancel_archive(false);
        }
        said
    }

    /// The window may have waited for this to close.
    fn archives_idle(&mut self) {
        self.close_if_wanted();
    }

    /// The name for a new archive, without its ending. If that is taken, it gets a number at the end.
    pub fn archive_title(items: &[Item]) -> String {
        let folder = items.first().and_then(|i| i.path.parent());
        let folder = folder.filter(|f| items.iter().all(|i| i.path.parent() == Some(f)));
        let all: Vec<(String, bool)> = items.iter().map(|i| (name_of(&i.path), i.folder)).collect();
        // A drive has no name that a file could have.
        let above = folder
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy());
        archive::title(&all, above.as_deref())
    }

    /// Compresses at once, in the quickest way.
    pub fn pack_there(&mut self, items: Vec<Item>, kind: Kind, pane: u64) {
        let Some(to) = items.first().and_then(|i| i.path.parent()) else {
            return self.notify(texts::NOT_ON_DRIVES.now());
        };
        let wish = Wish::Pack {
            to: to.to_path_buf(),
            title: App::archive_title(&items),
            items,
            kind,
            level: Level::default(),
        };
        self.archive(wish, pane);
    }

    /// 7-Zip is there or not. An open menu may offer more or less now.
    pub fn seven_is(&mut self, there: bool) {
        if self.archives.seven != there {
            self.archives.seven = there;
            self.renew_menu();
        }
    }
}

/// Whether a name can be that of a file, and why not.
pub fn problem(title: &[u16], kind: Kind) -> Option<&'static str> {
    if title.is_empty() || title.iter().all(|&c| c == b' ' as u16) {
        return guard::problem(title);
    }
    let end: Vec<u16> = kind.ending().encode_utf16().collect();
    guard::problem(&[title, &end].concat())
}
