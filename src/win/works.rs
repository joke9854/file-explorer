//! What the window does around changing files: which items it is about, what is let go of before,
//! what to show afterwards, and undo. The changes themselves are made in `files.rs` only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

use super::archives::{Archives, CANCEL};
use super::controls::Fresh;
use super::files::{self, Deleted, Desk, Done, Hidden, Item, New, Step, Task};
use super::{App, News, Post, TIMER_NOTICE, busy, clipboard, progress, question, shell, weights};
use file_explorer::choices::Change;
use file_explorer::enclose;
use file_explorer::format::grouped;
use file_explorer::frame::Columns;
use file_explorer::grid::Sizes;
use file_explorer::guard::{self, Steps};
use file_explorer::history::Visit;
use file_explorer::listing::{self, Location, last_part, os_string, wide};
use file_explorer::marks::Marks;
use file_explorer::sidebar::Before;
use file_explorer::turns::{Next, Turns};
use file_explorer::words;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};

/// How long a message stays, in milliseconds.
const NOTICE: u32 = 8000;
/// How long the new items of an operation are looked for in their folder.
const EXPECTED: Duration = Duration::from_secs(4);
/// The size of a folder that is changed again within this is one step for Ctrl+Z.
const AT_ONCE: Duration = Duration::from_secs(1);
/// Other programs can have so many files selected at once.
const MOST_SHOWN: usize = 100;
/// Enter opens at most this many files at once.
const MOST_OPENED: usize = 15;

/// A step that cannot be undone must not keep the person from undoing older ones.
const MOST_TRIES: u32 = 3;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    New,
    Undo,
    Redo,
}

/// How to undo an operation or do it again.
struct Back {
    /// The number of that operation.
    of: u64,
    step: What,
    /// How often this has failed.
    failed: u32,
}

enum What {
    Files(Step),
    Look(Look),
}

/// A change of how things look, which has its place among the operations with files.
struct Look {
    kept: Kept,
    about: Option<About>,
    /// When it was last added to.
    at: Instant,
}

/// The size of pictures in one folder. Changing it again at once, or before all folders in it get it too, is one step.
#[derive(Clone, PartialEq)]
pub struct About {
    pub place: Location,
    pub list: bool,
}

/// What a change of how things look belongs to.
#[derive(Clone, PartialEq)]
pub enum Joins {
    Nothing,
    /// The last step, if that was about the same just now, or with the mouse still pressed.
    Pulled(About),
    /// The last step, if that was about this folder.
    Folder(About),
}

/// Something that has to be done before an operation, away from the window's thread.
type LetGo = Box<dyn FnOnce() + Send>;

/// What it takes to start an operation.
enum Start {
    /// A worker has noted what it is about and goes on when it is told. If never, it does nothing.
    Worker {
        go: Sender<Vec<LetGo>>,
        sources: Vec<Vec<u16>>,
    },
    /// Undoes the operation with this number, which may still be going on.
    Undo(u64),
}

/// An operation that goes on or waits.
struct Running {
    id: u64,
    way: Way,
    /// The number of the pane it was started in.
    pane: u64,
    /// The name of what is new shall be typed next.
    name_it: bool,
    /// How often the person had pressed something when it was asked for.
    pressed: u64,
    /// When undoing or doing again: `Back::of` and `Back::failed`.
    back: (u64, u32),
    /// Something new was done meanwhile, after which nothing can be done again.
    outdated: bool,
}

/// New items to select as soon as they are in the list.
struct Expected {
    pane: u64,
    names: Vec<Vec<u16>>,
    /// The name of what this operation made shall be typed next.
    name_it: Option<u64>,
    pressed: u64,
    until: Instant,
}

/// What can be brought back, besides files.
pub enum Kept {
    /// What folders had of their own, and the sizes for all others if those were changed too.
    Owns(Change, Option<Sizes>),
    /// The same with the columns for all others.
    Columns(Change, Columns),
    /// The order of the sidebar.
    Side(Before),
}

#[derive(Default)]
pub struct Works {
    /// Counts the keys and clicks of the person.
    pub pressed: u64,
    /// The latest is last.
    running: Vec<Running>,
    turns: Turns<Start>,
    last: u64,
    undo: Steps<Back>,
    redo: Steps<Back>,
    expected: Option<Expected>,
    /// What another program has shown last: the pane, how often the person had pressed something, and the files.
    shown: ((u64, u64), Vec<Vec<u16>>),
    /// The window closes as soon as nothing is running any more.
    pub closing: bool,
    notice: Option<String>,
    /// The number of the operation that the message is about, if it can be undone.
    about: Option<u64>,
    /// What could not be changed because another program has it in use, if the message is about that.
    busy: Vec<PathBuf>,
    /// Many items are being hidden or shown again.
    marking: Option<Marking>,
    /// The step that the mouse is making while it is pressed.
    pub pulled: u64,
}

/// The button that stops hiding many items, as the number of an operation.
const STOP: u64 = u64::MAX - 3;

/// How far hiding many items is.
pub struct Marking {
    pub id: u64,
    pub text: String,
    /// Tells the worker to stop.
    pub stop: Arc<AtomicBool>,
}

impl Back {
    fn look(of: u64, look: Look) -> Back {
        Back {
            of,
            step: What::Look(look),
            failed: 0,
        }
    }
}

impl Works {
    pub fn can_undo(&self) -> bool {
        self.undo.last().is_some()
    }

    /// What the person is told at the moment. That something waits stays there as long as it does.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref().or(match self.turns.waiting() {
            0 => None,
            1 => Some(words::works::WAITS_ONE.now()),
            _ => Some(words::works::WAITS_MANY.now()),
        })
    }

    /// Takes this step out, if it is about how things look.
    fn take_look(&mut self, id: u64) -> Option<Look> {
        let is = |b: &Back| b.of == id && matches!(b.step, What::Look(_));
        match self.undo.take(is)?.step {
            What::Look(look) => Some(look),
            What::Files(_) => None,
        }
    }

    /// The number of the latest operation.
    pub fn last_id(&self) -> u64 {
        self.last
    }

    /// This operation is the end of something that was asked for earlier, in this pane.
    pub fn asked_before(&mut self, id: u64, pane: u64, pressed: u64) {
        if let Some(r) = self.running.iter_mut().find(|r| r.id == id) {
            (r.pane, r.pressed) = (pane, pressed);
        }
    }

    /// Remembers which step an operation is about.
    fn goes_back(&mut self, id: u64, of: u64, failed: u32) {
        if let Some(r) = self.running.iter_mut().find(|r| r.id == id) {
            r.back = (of, failed);
        }
    }

    /// Something could not be undone or done again, or only `some` of it. The rest can be tried again,
    /// but not for ever. Saying no to it does not count. Returns what to tell the person about that.
    fn keep(
        &mut self,
        running: &Running,
        step: Step,
        some: bool,
        declined: bool,
    ) -> Option<&'static str> {
        let (of, before) = running.back;
        let failed = match (some, declined) {
            (true, _) => 0,
            (false, true) => before,
            (false, false) => before + 1,
        };
        let redo = running.way == Way::Redo;
        if redo && running.outdated {
            return None;
        }
        if failed >= MOST_TRIES {
            return Some(if redo {
                words::works::GIVEN_UP_REDO.now()
            } else {
                words::works::GIVEN_UP_UNDO.now()
            });
        }
        let steps = if redo { &mut self.redo } else { &mut self.undo };
        let items = step.len();
        // What was done meanwhile comes first.
        let later = |b: &Back| !redo && b.of > of;
        let step = What::Files(step);
        steps.put_back(Back { of, step, failed }, items, later);
        (!declined).then_some(if redo {
            words::works::AGAIN_REDO.now()
        } else {
            words::works::AGAIN_UNDO.now()
        })
    }

    /// The items of this task will not be selected when it is done.
    pub fn leave_selection(&mut self, id: u64) {
        let mut running = self.running.iter_mut();
        if let Some(r) = running.find(|r| r.id == id) {
            // No pane has this number.
            r.pane = 0;
        }
    }
}

/// For a worker: how it tells the window about hiding many items, and hears whether to go on. Nothing is said about what is over soon.
fn tells_how_far(id: u64, post: Post) -> Box<dyn Fn(bool, usize) -> bool> {
    let stop = Arc::new(AtomicBool::new(false));
    let next = Cell::new(None);
    Box::new(move |hidden, count| {
        let now = Instant::now();
        let due = next.get().unwrap_or(now + Duration::from_millis(500));
        next.set(Some(due));
        if now >= due {
            next.set(Some(now + Duration::from_millis(150)));
            let text = match hidden {
                true => words::files::HIDES,
                false => words::files::SHOWS,
            };
            post.send(News::Marking(Marking {
                id,
                text: text.with(grouped(count)),
                stop: stop.clone(),
            }));
        }
        !stop.load(Ordering::Relaxed)
    })
}

impl App {
    /// What `undo` would undo now.
    pub fn next_undo(&self) -> Next {
        let works = &self.works;
        Next {
            first: self.pasting_waits() || works.running.iter().any(|r| r.way != Way::New),
            going_on: works.running.last().map(|r| r.id),
            done: works.undo.last().map(|b| b.of),
        }
    }

    /// What the person is told at the moment, or how far hiding or an archive is, with the button in it.
    pub fn told<'a>(works: &'a Works, archives: &'a Archives) -> Option<&'a str> {
        let marking = works.marking.as_ref().map(|m| &m.text[..]);
        (works.notice().or(marking)).or(archives.text())
    }

    pub fn notice(&self) -> Option<&str> {
        App::told(&self.works, &self.archives)
    }

    /// The button in the message on screen, and the number of the operation it undoes. It is only there while undoing
    /// would be for that one and no other.
    pub fn notice_button(&self) -> Option<(&'static str, u64)> {
        if self.works.notice().is_none() && self.works.marking.is_some() {
            return Some((words::files::STOP.now(), STOP));
        }
        if self.works.notice().is_none() {
            return self
                .archives
                .text()
                .map(|_| (words::common::CANCEL.now(), CANCEL));
        }
        if self.works.notice.is_some() && !self.works.busy.is_empty() {
            return Some((words::busy::WHO.now(), busy::WHO));
        }
        let about = self.works.about.filter(|_| self.works.notice.is_some())?;
        // What is gone for good has no button that promises otherwise. The key still says why.
        if let Some(What::Files(Step::Never(_))) = self.works.undo.last().map(|b| &b.step) {
            return None;
        }
        self.next_undo()
            .is(about)
            .then_some((words::common::UNDO.now(), about))
    }

    /// A worker says how far it is with hiding.
    pub fn marks(&mut self, marking: Marking) {
        if self.works.running.iter().any(|r| r.id == marking.id) {
            if self.notice().is_none() {
                self.appears(Fresh::Notice);
            }
            self.works.marking = Some(marking);
            self.redraw();
        }
    }

    /// Stops hiding many items, if that is going on and said so. What is done already stays, and can be undone.
    pub fn marking_stops(&mut self) -> bool {
        let going_on = self.works.notice().is_none() && self.works.marking.is_some();
        if let Some(m) = self.works.marking.as_ref().filter(|_| going_on) {
            m.stop.store(true, Ordering::Relaxed);
        }
        going_on
    }

    /// Undoes this operation, or nothing.
    pub fn undo_only(&mut self, id: u64) {
        if self.notice_button().is_some_and(|b| b.1 == id) {
            if id == STOP {
                self.marking_stops();
                return;
            }
            if id == CANCEL {
                return self.cancel_archive(false);
            }
            if id == busy::WHO {
                let items = std::mem::take(&mut self.works.busy);
                return self.who_uses(items);
            }
            self.notice_ends();
            self.undo(false);
        } else {
            self.has_changed();
        }
    }

    /// A click was for something that is no longer what the person saw.
    pub fn has_changed(&mut self) {
        self.notify(words::works::CHANGED.now());
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        if self.works.notice().is_none() {
            self.appears(Fresh::Notice);
        }
        self.works.notice = Some(text.into());
        self.works.about = None;
        self.works.busy.clear();
        unsafe { SetTimer(Some(self.hwnd), TIMER_NOTICE, NOTICE, None) };
        self.redraw();
    }

    /// Tells what changed, with a button that brings back what was before.
    pub fn notify_kept(&mut self, text: &str, before: Kept, joins: Joins) {
        let id = self.remember(before, joins);
        self.notify(text);
        self.works.about = id;
    }

    /// Puts a change of how things look among the steps that can be undone. Returns the number of that step.
    pub fn remember(&mut self, mut kept: Kept, joins: Joins) -> Option<u64> {
        if matches!(&kept, Kept::Owns(change, None) if change.is_empty()) {
            return None;
        }
        let latest = self.next_undo().id();
        let sliding = self.controls.sliding.is_some();
        let works = &mut self.works;
        works.redo.clear();
        works.running.iter_mut().for_each(|r| r.outdated = true);
        let about = match &joins {
            Joins::Nothing => None,
            Joins::Pulled(about) | Joins::Folder(about) => Some(about.clone()),
        };
        let last = works.undo.last_mut().filter(|b| latest == Some(b.of));
        if let Some(Back { of, step, .. }) = last
            && let What::Look(last) = step
            && last.about == about
            && match joins {
                Joins::Nothing => false,
                Joins::Pulled(_) if sliding => works.pulled == *of,
                Joins::Pulled(_) => last.at.elapsed() < AT_ONCE,
                Joins::Folder(_) => true,
            }
            && let Kept::Owns(change, sizes) = &mut kept
            && let Kept::Owns(earlier, before) = &mut last.kept
        {
            change.join(std::mem::take(earlier));
            let sizes = before.or(*sizes);
            let of = *of;
            *last = Look {
                kept: Kept::Owns(std::mem::take(change), sizes),
                // All folders in it have the size now, so what comes next is something else.
                about: about.filter(|_| matches!(joins, Joins::Pulled(_))),
                at: Instant::now(),
            };
            works.pulled = of;
            return Some(of);
        }
        works.last += 1;
        let of = works.last;
        let look = Look {
            kept,
            about: about.filter(|_| matches!(joins, Joins::Pulled(_))),
            at: Instant::now(),
        };
        works.pulled = of;
        works.undo.push(Back::look(of, look), 1);
        Some(of)
    }

    /// Lets things look as they did. Returns what it takes to change that again.
    fn bring_back(&mut self, kept: Kept) -> Kept {
        match kept {
            Kept::Owns(change, sizes) => {
                let change = self.owns.put_back(change);
                let sizes = sizes.map(|s| std::mem::replace(&mut self.choices.sizes, s));
                self.settings_changed();
                self.follow_choices();
                Kept::Owns(change, sizes)
            }
            Kept::Columns(change, columns) => {
                let change = self.owns.put_back(change);
                let columns = std::mem::replace(&mut self.choices.columns, columns);
                self.settings_changed();
                self.follow_choices();
                Kept::Columns(change, columns)
            }
            Kept::Side(before) => {
                let now = self.sidebar.before();
                self.arrange_side(|side| side.put_back(before));
                Kept::Side(now)
            }
        }
    }

    pub fn notice_ends(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_NOTICE) };
        if self.works.notice.is_some() {
            self.goes(Fresh::Notice);
        }
        self.works.notice = None;
        self.works.about = None;
        self.works.busy.clear();
        self.redraw();
    }

    // Closing ---------------------------------------------------------------

    /// Whether the window may close. While files are being changed, it does so afterwards.
    pub fn may_close(&mut self) -> bool {
        if self.works.running.is_empty() && self.archives.is_idle() {
            return true;
        }
        self.works.closing = true;
        self.notify(words::works::CLOSES_LATER.now());
        false
    }

    /// Whether Windows may shut down now. It then shows the person what it is waiting for.
    pub fn may_shut_down(&self) -> bool {
        let idle = self.works.running.is_empty() && self.archives.is_idle();
        if !idle {
            let _ = unsafe {
                ShutdownBlockReasonCreate(self.hwnd, &HSTRING::from(words::works::SHUTDOWN.now()))
            };
        }
        idle
    }

    // Starting --------------------------------------------------------------

    /// The selected items of the active pane, as they are now.
    pub fn chosen(&self) -> Vec<Item> {
        let pane = self.tabs.now.pane();
        let marks = pane.view.all_selected();
        let items = marks.iter().filter_map(|i| pane.item(i));
        items
            .map(|(kind, path)| Item {
                path,
                folder: !kind.is_file(),
            })
            .collect()
    }

    /// What of the selection in a folder can be hidden, and what is hidden and can be shown again. What belongs to Windows stays as it is.
    pub fn chosen_by_mark(&self) -> (Vec<Item>, Vec<Item>) {
        let pane = self.tabs.now.pane();
        if !matches!(pane.here(), Location::Folder(_)) {
            return Default::default();
        }
        let marks = pane.view.all_selected();
        let items = marks.iter().filter_map(|i| {
            let facts = pane.view.items.facts(i);
            let (kind, path) = pane.item(i)?;
            let folder = !kind.is_file();
            (!facts.system).then_some((Item { path, folder }, facts.hidden))
        });
        let (hidden, others): (Vec<_>, Vec<_>) = items.partition(|i| i.1);
        let items = |all: Vec<(Item, bool)>| all.into_iter().map(|i| i.0).collect();
        (items(others), items(hidden))
    }

    /// What is selected in the Recycle Bin, if the active pane shows that.
    pub fn chosen_deleted(&self) -> Vec<Deleted> {
        let pane = self.tabs.now.pane();
        let items = &pane.view.items;
        if *pane.here() != Location::Bin || !items.is_bin() {
            return Vec::new();
        }
        let marks = pane.view.all_selected();
        let deleted = marks.iter().filter_map(|i| {
            let (kind, path) = pane.item(i)?;
            Some(Deleted {
                item: Item {
                    path,
                    folder: !kind.is_file(),
                },
                name: String::from_utf16_lossy(items.name(i)),
                size: items.facts(i).size,
            })
        });
        deleted.collect()
    }

    /// Puts what is selected in the Recycle Bin back to where it was.
    pub fn restore_selected(&mut self) {
        let deleted = self.chosen_deleted();
        if !deleted.is_empty() {
            self.start(Task::Restore(deleted, None));
        }
    }

    /// The folder that the active pane shows, or nothing and a message.
    pub fn this_folder(&mut self) -> Option<PathBuf> {
        let pane = self.tabs.now.pane();
        match pane.here() {
            Location::Bin => {
                self.notify(words::files::INTO_BIN.now());
                None
            }
            Location::Folder(folder) if !pane.shows_results() && !pane.loading => {
                Some(folder.clone())
            }
            _ => {
                self.notify(words::works::NOT_HERE.now());
                None
            }
        }
    }

    /// Whether the items of the active pane are really there, and not only shown there.
    pub fn can_change(&mut self) -> bool {
        let here = self.tabs.now.pane().here().clone();
        self.may_change(&here)
    }

    /// The same for something that was shown in this place.
    pub fn may_change(&mut self, here: &Location) -> bool {
        let why = match here {
            Location::Folder(_) => return true,
            Location::Home => words::works::HOME_ITEMS.now(),
            Location::Drives => words::works::DRIVE_ITEMS.now(),
            Location::Bin => words::bin::ITEMS.now(),
        };
        self.notify(why);
        false
    }

    pub fn delete_selected(&mut self, for_good: bool) {
        if *self.tabs.now.pane().here() == Location::Bin {
            let deleted = self.chosen_deleted();
            if !deleted.is_empty() {
                self.start(Task::Purge(deleted));
            }
            return;
        }
        if self.tabs.now.pane().view.selected.is_none() || !self.can_change() {
            return;
        }
        let items = self.chosen();
        if items.is_empty() {
            return;
        }
        self.start(if for_good {
            Task::Destroy(items)
        } else {
            Task::Recycle(items)
        });
    }

    pub fn new_folder(&mut self) {
        if let Some(folder) = self.this_folder() {
            self.start(Task::NewFolder(folder));
        }
    }

    /// Makes a file of one of the kinds in the menu.
    pub fn new_file(&mut self, folder: PathBuf, number: u16) {
        if let Some(kind) = self.kind(number) {
            self.start(Task::NewFile(folder, kind));
        }
    }

    pub fn enclose_selected(&mut self) {
        if self.this_folder().is_some() {
            self.enclose(self.chosen());
        }
    }

    /// Puts these, which are all in the same folder, in a new one beside them.
    pub fn enclose(&mut self, items: Vec<Item>) {
        if items.is_empty() {
            return;
        }
        let names: Vec<_> = items.iter().map(|i| wide(i.path.as_os_str())).collect();
        let names = names.iter().zip(&items);
        let name = enclose::name_for(names.map(|(n, i)| (last_part(n), i.folder)));
        let name = name.unwrap_or_else(|| words::common::NEW_FOLDER.now().into());
        self.start(Task::Enclose(items, name));
    }

    pub fn copy_selected(&mut self, cut: bool) {
        if cut && *self.tabs.now.pane().here() == Location::Bin {
            return self.cut_deleted(self.chosen_deleted());
        }
        if self.tabs.now.pane().view.selected.is_none() || (cut && !self.can_change()) {
            return;
        }
        let paths: Vec<PathBuf> = self.chosen().into_iter().map(|i| i.path).collect();
        if !paths.is_empty() {
            self.copy_files(paths, cut);
        }
    }

    /// Someone put something on the clipboard. What was cut here no longer waits.
    pub fn clipboard_changed(&mut self) {
        if self
            .cut
            .take_if(|c| c.number != clipboard::number())
            .is_some()
        {
            self.items_look_different();
        }
    }

    pub fn items_look_different(&mut self) {
        for p in 0..self.tabs.now.panes.len() {
            if let Some(r) = &mut self.renderer {
                r.forget_names(p);
            }
            self.measure_selection(p);
        }
        self.redraw();
    }

    pub fn paste(&mut self) {
        if let Some(folder) = self.this_folder() {
            self.paste_files(folder);
        }
    }

    pub fn undo(&mut self, again: bool) {
        let works = &mut self.works;
        if again {
            if !works.running.is_empty() {
                return self.notify(words::works::WAIT.now());
            }
            match works.redo.pop() {
                Some(back) => match back.step {
                    What::Files(step) => {
                        let id = self.start_as(Task::Back(step), Way::Redo);
                        self.works.goes_back(id, back.of, back.failed);
                    }
                    What::Look(look) => {
                        let kept = self.bring_back(look.kept);
                        self.works.last += 1;
                        let back = Back::look(self.works.last, Look { kept, ..look });
                        self.works.undo.push(back, 1);
                        self.notify(words::works::DONE_AGAIN.now());
                    }
                },
                None => self.notify(words::works::NOTHING_TO_REDO.now()),
            }
            return;
        }
        // Files that still wait to be pasted.
        if self.cancel_pasting() {
            return self.notify(words::works::CANCELLED.now());
        }
        // An archive that is not finished, if that was the last thing.
        if self.archive_is_last() {
            return self.cancel_archive(true);
        }
        let works = &mut self.works;
        // What comes after undoing something is not known before that is done.
        if works.running.iter().any(|r| r.way != Way::New) {
            return self.notify(words::works::WAIT.now());
        }
        let latest = works.running.last().map(|r| r.id);
        let Some(id) = self.next_undo().id() else {
            return self.notify(words::works::NOTHING_TO_UNDO.now());
        };
        let works = &mut self.works;
        if works.turns.waits(id) {
            // It has not begun yet, so this is all it takes.
            self.cancel_waiting();
        } else if latest == Some(id) && !works.turns.busy() {
            // A new name or folder, which takes only a moment.
            self.notify(words::works::WAIT.now());
        } else if let Some(look) = works.take_look(id) {
            let kept = self.bring_back(look.kept);
            // Another change is another step, however soon it comes.
            let look = Look {
                kept,
                about: None,
                ..look
            };
            self.works.redo.push(Back::look(id, look), 1);
            self.notify(words::works::UNDONE.now());
        } else {
            let own = self.enter(Way::Undo, false);
            self.add(own, true, Start::Undo(id));
        }
    }

    /// Takes back the last operation that has not begun yet. Returns whether there was one.
    pub fn cancel_waiting(&mut self) -> bool {
        if self.cancel_pasting() {
            self.notify(words::works::CANCELLED.now());
            return true;
        }
        // Its worker ends when it learns that nobody will tell it to go on.
        let Some((id, _)) = self.works.turns.cancel() else {
            return false;
        };
        self.works.running.retain(|r| r.id != id);
        self.notify(words::works::CANCELLED.now());
        true
    }

    /// Whether files are being changed.
    pub fn works_go_on(&self) -> bool {
        !self.works.running.is_empty()
    }

    /// Whether this operation has not ended yet.
    pub fn goes_on(&self, id: u64) -> bool {
        self.works.running.iter().any(|r| r.id == id)
    }

    pub fn start(&mut self, task: Task) -> u64 {
        self.start_as(task, Way::New)
    }

    fn start_as(&mut self, task: Task, way: Way) -> u64 {
        let in_turn = !matches!(
            task,
            Task::Rename(..)
                | Task::NewFolder(_)
                | Task::NewFile(..)
                | Task::Unblock(_)
                | Task::Hide(..)
        );
        let waits = in_turn && self.works.turns.busy();
        let name_it = way == Way::New
            && matches!(
                task,
                Task::NewFolder(_) | Task::NewFile(..) | Task::Enclose(..)
            );
        let id = self.enter(way, name_it);
        let start = self.worker(id, task, waits);
        self.add(id, in_turn, start);
        id
    }

    /// Gives a new operation its number.
    fn enter(&mut self, way: Way, name_it: bool) -> u64 {
        self.notice_ends();
        progress::let_questions_come(self.hwnd);
        let works = &mut self.works;
        works.last += 1;
        works.running.push(Running {
            id: works.last,
            way,
            pane: self.tabs.now.pane().generation,
            name_it,
            pressed: works.pressed,
            back: (0, 0),
            outdated: false,
        });
        works.last
    }

    fn add(&mut self, id: u64, in_turn: bool, start: Start) {
        if let Some(start) = self.works.turns.add(id, in_turn, start) {
            self.begin(id, start);
        }
    }

    /// Notes at once what a task is about, and does it when it is told to.
    fn worker(&self, id: u64, task: Task, waits: bool) -> Start {
        let sources = task.sources();
        let (post, window) = (self.post.clone(), self.hwnd.0 as usize);
        let (go, told) = channel::<Vec<LetGo>>();
        std::thread::spawn(move || {
            let ready = files::ready(task, waits);
            let Ok(let_go) = told.recv() else {
                return;
            };
            let_go.into_iter().for_each(|wait| wait());
            let (asker, chooser) = (post.clone(), post.clone());
            let desk = Desk {
                owner: HWND(window as *mut _),
                ask: Box::new(move |title, text| question::ask(&asker, title, text)),
                choose: Box::new(move |title, text, answers| {
                    question::choose(&chooser, title, text, answers)
                }),
                going: tells_how_far(id, post.clone()),
            };
            let about = ready.about();
            let mut done = ready.run(&desk);
            if let Some(message) = done.message.as_mut().filter(|_| !done.declined) {
                let left: Vec<_> = (about.into_iter())
                    .filter(|p| p.symlink_metadata().is_ok())
                    .collect();
                if let Some((program, path)) = busy::in_the_way(&left) {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let who = words::busy::IN_USE.fill(&[&program, &name]);
                    *message = format!("{message} {who}");
                    done.busy = left;
                }
            }
            post.send(News::Done(id, done));
        });
        Start::Worker { go, sources }
    }

    /// Whether files are being changed or packed at this moment.
    pub fn files_change(&self) -> bool {
        !self.works.running.is_empty() || !self.archives.is_idle()
    }

    /// The turn of an operation has come.
    fn begin(&mut self, id: u64, start: Start) {
        match start {
            Start::Worker { go, sources } => {
                let _ = go.send(self.let_go_of(&sources));
            }
            Start::Undo(of) => match self.works.undo.take(|b| b.of == of) {
                Some(back) => {
                    self.works.goes_back(id, of, back.failed);
                    let What::Files(step) = back.step else {
                        return;
                    };
                    let start = self.worker(id, Task::Back(step), false);
                    self.begin(id, start);
                }
                // It has changed nothing after all.
                None => self.done(id, Done::nothing(words::works::NOTHING_TO_UNDO.now())),
            },
        }
    }

    /// Whatever is open would keep Windows from renaming or deleting it.
    fn let_go_of(&mut self, sources: &[Vec<u16>]) -> Vec<LetGo> {
        let mut waits: Vec<LetGo> = Vec::new();
        self.counts.stop();
        waits.push(Box::new(self.weights.let_go(weights::LETS_GO)));
        self.ahead.stop();
        self.next_let_go();
        self.gather_let_go();
        let about = |path: &Path| {
            let path = wide(path.as_os_str());
            sources.iter().any(|s| guard::within(&path, s))
        };
        let preview = self.preview.subject.as_ref().map(|s| s.path.clone());
        if let Some(path) = preview.filter(|p| about(p)) {
            self.preview_let_go(listing::volume(&path));
        }
        for pane in &mut self.tabs.now.panes {
            if let Location::Folder(here) = pane.here()
                && about(here)
                && let Some(folder) = pane.folder.take()
            {
                waits.push(Box::new(|| folder.let_go()));
            }
        }
        if let Some(first) = sources.first()
            && let Some(loader) = &mut self.loader
        {
            let volume = listing::volume(Path::new(&os_string(first)));
            waits.push(Box::new(loader.pause(volume)));
        }
        waits
    }

    // Afterwards ------------------------------------------------------------

    pub fn done(&mut self, id: u64, done: Done) {
        let works = &mut self.works;
        let Some(at) = works.running.iter().position(|r| r.id == id) else {
            return;
        };
        let running = works.running.remove(at);
        works.marking.take_if(|m| m.id == id);
        let idle = works.running.is_empty();
        if running.way == Way::New && done.undo.is_some() {
            works.redo.clear();
            works.running.iter_mut().for_each(|r| r.outdated = true);
        }
        let some = done.undo.is_some() || !done.changes.is_empty();
        // Windows tells of changes in the Recycle Bin too, but not always at once.
        let binned = match &done.undo {
            Some((Step::Restore(_) | Step::Never(_) | Step::Recycle(_, New::Returned), _)) => true,
            _ => running.way != Way::New,
        };
        let mut told = None;
        if let Some((step, items)) = done.undo {
            told = match running.way {
                Way::New => step.tells(items),
                Way::Undo => Some(words::works::UNDONE.now().into()),
                Way::Redo => Some(words::works::DONE_AGAIN.now().into()),
            };
            let back = Back {
                of: id,
                step: What::Files(step),
                failed: 0,
            };
            // The first name of a folder that files were put in belongs to that, so that one Ctrl+Z undoes both.
            let first = self.renaming.as_ref().and_then(|r| r.first_name(id));
            let last = works.undo.last_mut().filter(|b| Some(b.of) == first);
            let joined = match (last, &back.step) {
                (Some(last), What::Files(name)) => match &mut last.step {
                    What::Files(step) => step.takes_name(name),
                    What::Look(_) => false,
                },
                _ => false,
            };
            match running.way {
                _ if joined => told = None,
                Way::Undo => works.redo.push(back, items),
                Way::New | Way::Redo => works.undo.push(back, items),
            }
        }
        let mut message = done.message.or(told);
        if let Some(step) = done.left {
            let hint = works.keep(&running, step, some, done.declined);
            if let Some(hint) = hint {
                message = Some(message.map_or(hint.into(), |m| format!("{m} {hint}")));
            }
        }
        if binned {
            self.ask_bin();
        }
        if let Some(loader) = &mut self.loader {
            loader.resume();
        }
        self.preview_resume();
        self.weights.resume();
        let worked = !done.changes.is_empty();
        let shown = self.renaming_ends(id, message.as_deref(), worked);
        if let Some(message) = message.filter(|_| !shown) {
            self.notify(message);
            self.works.about = (running.way == Way::New).then_some(id);
            self.works.busy = done.busy;
        }
        self.follow(&done.changes, done.hidden);
        self.archive_placed(id, &done.changes);
        let mut names = Vec::new();
        if let Some(pane) = self.asked_by(running.pane).map(|p| &self.tabs.now.panes[p])
            && let Location::Folder(here) = pane.here()
        {
            for to in done.changes.iter().filter_map(|c| c.1.as_ref()) {
                if to.parent() == Some(here) {
                    names.extend(to.file_name().map(wide));
                }
            }
        }
        self.works.expected = (!names.is_empty()).then(|| Expected {
            pane: running.pane,
            names,
            name_it: (running.name_it || done.name_it).then_some(id),
            pressed: running.pressed,
            until: Instant::now() + EXPECTED,
        });
        if !done.changes.is_empty() {
            self.counts.forget();
            self.weights.forget();
            self.refresh_where(super::pane::Pane::unwatched);
            self.drives_asked = None;
            self.ask_drives();
        }
        self.look_for_expected();
        if let Some((id, start)) = self.works.turns.end(id) {
            self.begin(id, start);
        }
        if idle {
            let _ = unsafe { ShutdownBlockReasonDestroy(self.hwnd) };
            self.close_if_wanted();
        }
        self.redraw();
    }

    /// The window was to close as soon as nothing goes on any more.
    pub fn close_if_wanted(&mut self) {
        if self.works.closing && self.works.running.is_empty() && self.archives.is_idle() {
            let nothing = Default::default();
            let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, nothing, Default::default()) };
        }
    }

    /// Another program shows this file in the folder that is open now, `alone` or with those before it. What has only just come or got its name
    /// may not be in the list yet, and is selected when it comes.
    pub fn expect_shown(&mut self, folder: &Path, name: Vec<u16>, alone: bool) {
        let pressed = self.works.pressed;
        let pane = self.tabs.now.pane();
        let of = (pane.generation, pressed);
        let here = matches!(pane.here(), Location::Folder(here) if here == folder);
        if !here || (!alone && self.works.shown.0 != of) {
            return;
        }
        if alone {
            self.works.shown = (of, Vec::new());
        }
        // The list has to be looked through for each of them.
        if self.works.shown.1.len() < MOST_SHOWN {
            self.works.shown.1.push(name);
        }
        self.works.expected = Some(Expected {
            pane: of.0,
            names: self.works.shown.1.clone(),
            name_it: None,
            pressed,
            until: Instant::now() + EXPECTED,
        });
        self.look_for_expected();
    }

    /// Selects the new items once they are in the list.
    pub fn look_for_expected(&mut self) {
        let Some(e) = &self.works.expected else {
            return;
        };
        // The person has gone on to something else. If the selection moved now, the next key, which
        // may be Del, would be for other items than those they chose.
        if e.pressed != self.works.pressed && e.name_it.is_none() {
            self.works.expected = None;
            return;
        }
        let late = Instant::now() > e.until;
        let Some(p) = self.asked_by(e.pane) else {
            self.works.expected = None;
            return;
        };
        if self.tabs.now.panes[p].loading {
            return;
        }
        // Those in a folded group would not be found, and nothing new shall be hidden.
        let names = e.names.clone();
        self.tabs.now.panes[p].open_groups_of(&names);
        let view = &self.tabs.now.panes[p].view;
        let Some(e) = &self.works.expected else {
            return;
        };
        let found: Marks = match e.names.as_slice() {
            [name] => view.items.find(name).into_iter().collect(),
            names => {
                let names: std::collections::HashSet<&[u16]> =
                    names.iter().map(Vec::as_slice).collect();
                let new = |i: &usize| names.contains(view.items.name(*i));
                (0..view.items.len()).filter(new).collect()
            }
        };
        if found.len() < e.names.len() && !late {
            return;
        }
        let name_it = e.name_it.filter(|_| found.len() == 1);
        self.works.expected = None;
        if found.is_empty() {
            return;
        }
        self.tabs.now.panes[p].view.select_these(found, 0);
        self.selection_changed(p, true);
        if name_it.is_some()
            && p == self.tabs.now.active
            && self.edit.is_none()
            && self.typing.is_none()
        {
            self.rename_selected();
            if let Some(r) = &mut self.renaming {
                r.of = name_it;
            }
        }
    }

    /// Lets everything that knows the old paths know the new ones.
    fn follow(&mut self, changes: &[(Option<PathBuf>, Option<PathBuf>)], hidden: Option<Hidden>) {
        let wide_path = |p: &PathBuf| wide(p.as_os_str());
        let known = changes.iter().filter_map(|(from, to)| {
            let from = wide_path(from.as_ref()?);
            Some((guard::folded(&from), (from, to.as_ref().map(wide_path))))
        });
        type Names = (Vec<u16>, Option<Vec<u16>>);
        let known: HashMap<Vec<u16>, Names> = known.collect();
        if known.is_empty() {
            return;
        }
        // What a path has become, by itself or because of a folder it is in.
        let new = |path: &[u16]| -> Option<Option<Vec<u16>>> {
            let folded = guard::folded(path);
            let ends = (0..folded.len()).filter(|&i| folded[i] == b'\\' as u16);
            let mut above = ends.chain([folded.len()]).map(|end| &folded[..end]);
            let (from, to) = above.find_map(|a| known.get(a))?;
            match to {
                None => Some(None),
                Some(to) => guard::moved(path, from, to).map(Some),
            }
        };
        let place = |l: &Location| match l {
            Location::Folder(p) => {
                let now = new(&wide(p.as_os_str()))??;
                Some(Location::Folder(os_string(&now).into()))
            }
            _ => None,
        };
        // What folders have of their own goes with them.
        self.owns.follow(|path| new(path)?);
        for f in &mut self.sidebar.favourites {
            // Those that were deleted stay, and say that they lead nowhere.
            if let Some(Some(path)) = new(&f.path) {
                f.path = path;
            }
        }
        let mut again = Vec::new();
        // Those that show a folder in which something changed itself, first the one that is used.
        let shows = |p: &usize| {
            let Location::Folder(here) = self.tabs.now.panes[*p].here() else {
                return false;
            };
            let here = guard::folded(&wide(here.join("x").as_os_str()));
            let start = &here[..here.len() - 1];
            let name = |k: &Vec<u16>| Some(k.strip_prefix(start)?.contains(&(b'\\' as u16)));
            known.keys().any(|k| name(k) == Some(false))
        };
        let active = self.tabs.now.active;
        let mut panes: Vec<usize> = (0..self.tabs.now.panes.len()).filter(shows).collect();
        panes.sort_by_key(|p| *p != active);
        let files = self.files_before(panes);
        for (p, pane) in self.tabs.now.panes.iter_mut().enumerate() {
            let here = pane.here().clone();
            pane.history.follow(place);
            if *pane.here() != here {
                again.push(p);
                continue;
            }
            let Location::Folder(here) = &here else {
                continue;
            };
            // Only names in this folder matter, unless these are results from many.
            let start = wide(here.join("x").as_os_str());
            let start = &start[..start.len() - 1];
            let folder = guard::folded(&wide(here.as_os_str()));
            let near = known.keys().any(|k| guard::within(k, &folder));
            if !near {
                continue;
            }
            if let Some(Hidden { hidden, inside }) = hidden {
                let itself = |path: &[u16]| known.contains_key(&guard::folded(path));
                let is = |path: &[u16]| {
                    let path = [start, path].concat();
                    itself(&path) || inside && new(&path).is_some()
                };
                pane.mark_hidden(hidden, is);
            }
            pane.remake(|path| {
                // Hidden means gone from the list, while such files are not shown.
                if hidden.is_some_and(|h| h.hidden) && !self.show_hidden {
                    return new(&[start, path].concat()).map(|_| None);
                }
                Some(match new(&[start, path].concat())? {
                    // Out of this folder means gone from the list.
                    Some(now) => now.strip_prefix(start).map(<[u16]>::to_vec),
                    None => None,
                })
            });
        }
        self.tabs.for_others(|tab| {
            tab.panes.iter_mut().for_each(|p| p.history.follow(place));
        });
        for p in 0..self.tabs.now.panes.len() {
            if again.contains(&p) {
                self.tabs.now.panes[p].remember();
                self.load(p);
            } else {
                self.items_replaced(p);
                self.measure_selection(p);
            }
        }
        self.files_settle(files);
        self.sidebar_changed();
    }

    // Opening ---------------------------------------------------------------

    /// Opens all selected files. Returns false if there are not several.
    pub fn open_several(&mut self) -> bool {
        let pane = self.tabs.now.pane();
        if pane.view.count_selected() < 2 {
            return false;
        }
        if *pane.here() == Location::Bin {
            self.can_change();
            return true;
        }
        let generation = pane.generation;
        let files: Vec<Item> = self.chosen();
        if files.len() > MOST_OPENED {
            self.notify(words::works::TOO_MANY.now());
            return true;
        }
        let (folders, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|i| i.folder);
        for file in files {
            shell::open(file.path, self.post.clone(), generation);
        }
        // Folders go to tabs beside this one.
        for folder in folders.into_iter().rev() {
            let at = self.tabs.at() + 1;
            self.new_tab(at, Visit::new(Location::Folder(folder.path)));
        }
        true
    }

    pub fn only_one_name(&mut self) {
        self.notify(words::works::ONE_NAME.now());
    }
}
