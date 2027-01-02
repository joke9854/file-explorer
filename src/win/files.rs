//! The only place in the program that changes files of the person. It never copies, moves or deletes
//! anything itself: Windows does all of it (`IFileOperation`), asks its own questions and shows its
//! own progress. Only two things are written here: a new file, by `write_new`, which never touches one that is there, and the mark of the
//! internet, which `take_mark` takes off a file and `put_mark` gives back. And `mark_hidden` changes whether something is hidden. This module decides what Windows is asked to do, checks what really happened, and
//! keeps what is needed to undo it.
//!
//! The rules it follows:
//! - What to act on is fixed before it starts, as whole paths, and looked at again right before.
//! - If anything about it is not as expected, nothing is done and the person is told why.
//! - Nothing is deleted for good without a question, and nothing is replaced without one of Windows.
//! - Undoing never replaces anything. It deletes for good only after a question, and only copies and folders that were
//!   made here and are still as they were made.

use std::collections::{HashMap, HashSet};
use std::fs::{File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, E_ABORT, ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, FILETIME, HANDLE, HWND,
};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::*;
use windows::core::{Error, HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

use super::bin;
use super::clipboard;
use super::progress::Progress;
use super::search;
use super::shell::{self, Com};
use file_explorer::archive::{names, talk};
use file_explorer::bin::Note;
use file_explorer::format;
use file_explorer::guard::{self, Kept, Protected};
use file_explorer::listing::{last_part, os_string, wide};
use file_explorer::mark;
use file_explorer::outcome::{Tally, Verb};
use file_explorer::templates::{Fill, Kind};
use file_explorer::words::{self, Text};

/// Something to act on, and what it was when the person saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    pub folder: bool,
}

#[derive(Debug)]
pub enum Task {
    /// To the Recycle Bin.
    Recycle(Vec<Item>),
    /// The same with files that another program handed over.
    Discard(Vec<PathBuf>),
    /// Everything in the Recycle Bin, for good. Always asks first.
    EmptyBin,
    /// For good. Always asks first.
    Destroy(Vec<Item>),
    Copy(Vec<Item>, PathBuf),
    Move(Vec<Item>, PathBuf),
    /// Copies files that another program handed over, or moves them if this is true.
    Given(Vec<PathBuf>, PathBuf, bool),
    /// Copies or moves what is on the clipboard, whichever it says.
    /// With what was on the clipboard when the person asked for it.
    Paste(PathBuf, clipboard::Seen),
    Rename(Item, Vec<u16>),
    NewFolder(PathBuf),
    /// A file of this kind in this folder.
    NewFile(PathBuf, Kind),
    /// Moves these, which are in the same folder, into a new one beside them that is called like this.
    Enclose(Vec<Item>, String),
    /// Takes the mark of the internet off these files, and nothing else.
    Unblock(Vec<Item>),
    /// Gives these the Hidden mark, or takes it off them. Nothing else about them changes, and nothing in a folder.
    Hide(Vec<Item>, bool),
    /// Moves what came out of an archive, or a new archive, from our own working folder to its place.
    Place(Vec<Placed>, PathBuf, Told),
    /// Takes files out of the Recycle Bin, to where they were or to this folder.
    Restore(Vec<Deleted>, Option<PathBuf>),
    /// Deletes files in the Recycle Bin for good. Always asks first.
    Purge(Vec<Deleted>),
    /// Undoes something, or does it again.
    Back(Step),
}

/// Something in the Recycle Bin, as the person saw it there.
#[derive(Clone, Debug, PartialEq)]
pub struct Deleted {
    /// Its place in the bin, with a made-up name.
    pub item: Item,
    /// The name that it had, which is what the person knows.
    pub name: String,
    pub size: u64,
}

/// Something finished in the working folder of `archiver.rs`.
#[derive(Clone, Debug)]
pub enum Placed {
    /// This gets this name, or the next one that is free.
    Named(Item, String),
    /// Everything in this folder.
    Inside(PathBuf),
}

/// What to tell the person when that has worked.
#[derive(Clone, Debug)]
pub struct Told {
    /// With what it was about and where it went.
    pub text: Text,
    pub what: String,
    /// Where it went. Without it, that is the name that the first item got.
    pub to: Option<String>,
    /// What else there is to say.
    pub more: String,
}

impl Task {
    /// The paths of what is to be moved, renamed or deleted, as far as that is known yet.
    pub fn sources(&self) -> Vec<Vec<u16>> {
        let of = |items: &[Item]| items.iter().map(|i| wide(i.path.as_os_str())).collect();
        let one = |path: &PathBuf| wide(path.as_os_str());
        match self {
            Task::Recycle(items)
            | Task::Destroy(items)
            | Task::Move(items, _)
            | Task::Enclose(items, _) => of(items),
            Task::Given(paths, _, true) | Task::Discard(paths) => paths.iter().map(one).collect(),
            Task::Rename(item, _) => of(std::slice::from_ref(item)),
            Task::Restore(all, _) | Task::Purge(all) => {
                all.iter().map(|d| one(&d.item.path)).collect()
            }
            Task::Back(Step::Name(one)) => vec![wide(one.now.as_os_str())],
            Task::Back(Step::Move(all)) => all.iter().map(|m| one(&m.now)).collect(),
            Task::Back(Step::Enclose(e)) => vec![one(&e.folder)],
            Task::Back(Step::Gather(all, _)) => all.iter().map(|i| one(&i.0.path)).collect(),
            Task::Back(Step::Recycle(all, _)) => all.iter().map(|m| one(&m.path)).collect(),
            _ => Vec::new(),
        }
    }
}

/// How to undo something.
#[derive(Clone, Debug)]
pub enum Step {
    Move(Vec<Moved>),
    /// A name that Windows only takes written out in full, either the old one or the new one.
    Name(Moved),
    /// Copies and new folders go to the Recycle Bin.
    Recycle(Vec<Made>, New),
    Restore(Vec<Binned>),
    /// Out of a new folder again, which then goes too if nothing else is in it.
    Enclose(Enclosed),
    /// The same done again, with the name that the folder had.
    Gather(Vec<(Item, Id)>, String),
    /// The mark of the internet on files that had it.
    Mark(Vec<Marked>),
    /// Off again.
    Unmark(Vec<(PathBuf, Id)>),
    /// The Hidden mark of these, as it is to be.
    Hide(Vec<(PathBuf, Id)>, bool),
    /// It cannot be undone, for this reason.
    Never(&'static str),
}

/// A file without its mark, and that mark as it was.
#[derive(Clone, Debug)]
pub struct Marked {
    path: PathBuf,
    id: Id,
    mark: Vec<u8>,
}

/// What was put in a new folder.
#[derive(Clone, Debug)]
pub struct Enclosed {
    moves: Vec<Moved>,
    folder: PathBuf,
    id: Id,
}

impl Step {
    /// Whether this was about a folder that got its first name by the other step, which is undone together with it from now on.
    pub fn takes_name(&mut self, name: &Step) -> bool {
        let (Step::Enclose(e), Step::Move(all)) = (self, name) else {
            return false;
        };
        let [one] = &all[..] else { return false };
        if one.id != e.id || one.was != e.folder {
            return false;
        }
        for m in &mut e.moves {
            if let Ok(rest) = m.now.strip_prefix(&e.folder) {
                m.now = one.now.join(rest);
            }
        }
        e.folder = one.now.clone();
        true
    }

    /// What the operation did that this undoes, for the person. A new folder is seen anyway.
    pub fn tells(&self, items: usize) -> Option<String> {
        let count = |one: Text, more: Text| match items {
            1 => one.now().to_owned(),
            n => more.with(file_explorer::format::grouped(n)),
        };
        match self {
            Step::Name(one) => Some(words::files::RENAMED.with(name_of(&one.now))),
            Step::Move(all) => match &all[..] {
                [one] if one.now.parent() == one.was.parent() => {
                    Some(words::files::RENAMED.with(name_of(&one.now)))
                }
                _ => Some(count(words::files::MOVED_ONE, words::files::MOVED)),
            },
            Step::Recycle(_, New::Copies) => {
                Some(count(words::files::COPIED_ONE, words::files::COPIED))
            }
            Step::Enclose(_) => Some(count(words::files::ENCLOSED_ONE, words::files::ENCLOSED)),
            Step::Restore(_) => Some(count(words::files::BINNED_ONE, words::files::BINNED)),
            Step::Recycle(_, New::Returned) => {
                Some(count(words::files::RESTORED_ONE, words::files::RESTORED))
            }
            Step::Mark(_) => Some(count(words::files::UNBLOCKED_ONE, words::files::UNBLOCKED)),
            // This is how it was before.
            Step::Hide(_, false) => Some(count(words::files::HIDDEN_ONE, words::files::HIDDEN)),
            Step::Hide(_, true) => Some(count(words::files::SHOWN_ONE, words::files::SHOWN)),
            Step::Recycle(..) | Step::Gather(..) | Step::Unmark(_) | Step::Never(_) => None,
        }
    }
}

/// Where the items of `Step::Recycle` came from, which decides whether they may ever be deleted for good.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum New {
    Copies,
    Folder,
    File,
    /// Brought back from the Recycle Bin, so they may be all there is of something.
    Returned,
}

#[derive(Clone, Debug)]
pub struct Moved {
    now: PathBuf,
    was: PathBuf,
    id: Id,
}

#[derive(Clone, Debug)]
pub struct Made {
    path: PathBuf,
    id: Id,
    /// Tells whether anything in it has changed since.
    print: u64,
}

#[derive(Clone, Debug)]
pub struct Binned {
    was: PathBuf,
    /// The file in the Recycle Bin, which has a made-up name there.
    bin: PathBuf,
    id: Id,
}

impl Step {
    pub fn len(&self) -> usize {
        match self {
            Step::Move(all) => all.len(),
            Step::Recycle(all, _) => all.len(),
            Step::Restore(all) => all.len(),
            Step::Enclose(e) => e.moves.len(),
            Step::Gather(all, _) => all.len(),
            Step::Mark(all) => all.len(),
            Step::Unmark(all) => all.len(),
            Step::Hide(all, _) => all.len(),
            Step::Never(_) | Step::Name(_) => 1,
        }
    }
}

/// What came of a task.
#[derive(Debug, Default)]
pub struct Done {
    /// Where things were and where they are now. Nothing on the left means it is new, and nothing on
    /// the right that it is gone.
    pub changes: Vec<(Option<PathBuf>, Option<PathBuf>)>,
    /// What to tell the person, if not all went as they asked.
    pub message: Option<String>,
    /// How to undo it, and about how many items that is.
    pub undo: Option<(Step, usize)>,
    /// What is left of a step that was to be undone, when trying again may work.
    pub left: Option<Step>,
    /// The person answered no to what it takes, so this did not fail.
    pub declined: bool,
    /// It made one new file, whose name shall be typed next.
    pub name_it: bool,
    /// Items that are as they were because another program has something of them in use.
    pub busy: Vec<PathBuf>,
    /// What it changed is hidden now, or no longer. Their paths are the same as before.
    pub hidden: Option<Hidden>,
}

/// What became of whether things are hidden.
#[derive(Clone, Copy, Debug)]
pub struct Hidden {
    pub hidden: bool,
    /// Also of what is in those folders.
    pub inside: bool,
}

impl Done {
    pub fn nothing(message: impl Into<String>) -> Done {
        Done {
            message: Some(message.into()),
            ..Done::default()
        }
    }

    /// The person said no before anything was done. A step that was to be undone stays for later.
    fn declined(left: Option<Step>) -> Done {
        Done {
            left,
            declined: true,
            ..Done::default()
        }
    }

    /// Nothing was undone, but that may work later.
    fn kept(why: String, step: Step) -> Done {
        Done {
            left: Some(step),
            ..Done::nothing(why)
        }
    }

    fn undo_by(&mut self, step: Step) {
        let len = step.len();
        self.undo = (len > 0).then_some((step, len));
    }
}

/// What the work needs from the window.
pub struct Desk {
    /// Questions of Windows appear in front of it.
    pub owner: HWND,
    /// Asks the person something that only counts when they say yes.
    /// First the title, then the question.
    pub ask: Box<Asks>,
    /// The same with two answers, of which the first is the usual one. Returns whether it was the other one, or nothing for "Cancel".
    pub choose: Box<Chooses>,
    /// Hears how many items are hidden already, or shown again, and says whether to go on.
    pub going: Box<Going>,
}

type Asks = dyn Fn(&str, &str) -> bool;
type Chooses = dyn Fn(&str, &str, [&'static str; 2]) -> Option<bool>;
type Going = dyn Fn(bool, usize) -> bool;

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn about(text: Text, path: &Path) -> String {
    text.with(name_of(path))
}

/// A task with everything that it is about, as it was when the person asked for it.
pub struct Ready {
    task: Task,
    /// What was on the clipboard, if that is what it is about.
    pasted: Pasted,
    /// A text or a picture, if there were no files on it.
    thing: Option<Kind>,
    /// The number of each item, for deleting and for what has to wait.
    ids: Vec<Option<Id>>,
    /// The number of the folder that things go to, for what has to wait.
    to: Option<Id>,
    waits: bool,
}

/// Notes what a task is about. This and doing it may take long, so only a worker may ask for them.
/// `waits` tells that other things may happen before it is done.
pub fn ready(task: Task, waits: bool) -> Ready {
    let _com = Com::start();
    let task = match task {
        Task::Given(paths, to, false) => Task::Copy(as_they_are(paths), to),
        Task::Given(paths, to, true) => Task::Move(as_they_are(paths), to),
        Task::Discard(paths) => Task::Recycle(as_they_are(paths)),
        task => task,
    };
    let pasted = match &task {
        Task::Paste(_, seen) => on_clipboard(seen),
        _ => Err(words::files::NO_FILES.now()),
    };
    let thing = match &task {
        Task::Paste(_, seen)
            if pasted
                .as_ref()
                .is_err_and(|why| *why == words::files::NO_FILES.now()) =>
        {
            clipboard::thing(seen).ok().flatten().map(as_file)
        }
        _ => None,
    };
    let (items, to) = match &task {
        Task::Recycle(items) | Task::Destroy(items) | Task::Enclose(items, _) => (&items[..], None),
        Task::Copy(items, to) | Task::Move(items, to) if waits => (&items[..], Some(to)),
        Task::Paste(to, _) if waits => (pasted.as_ref().map_or(&[][..], |p| &p.0), Some(to)),
        Task::Place(_, to, _) | Task::Restore(_, Some(to)) if waits => (&[][..], Some(to)),
        _ => (&[][..], None),
    };
    let ids = match &task {
        Task::Restore(all, _) | Task::Purge(all) => {
            all.iter().map(|d| id_of(&d.item.path)).collect()
        }
        _ => items.iter().map(|i| id_of(&i.path)).collect(),
    };
    let to = to.and_then(|to| id_of(to));
    Ready {
        task,
        pasted,
        thing,
        ids,
        to,
        waits,
    }
}

impl Ready {
    /// The paths of everything that is to be changed or read.
    pub fn about(&self) -> Vec<PathBuf> {
        let of = |items: &[Item]| items.iter().map(|i| i.path.clone()).collect();
        match &self.task {
            Task::Copy(items, _) => of(items),
            Task::Paste(..) => self.pasted.as_ref().map_or(Vec::new(), |p| of(&p.0)),
            task => {
                let paths = task.sources().into_iter();
                paths.map(|p| os_string(&p).into()).collect()
            }
        }
    }

    pub fn run(self, desk: &Desk) -> Done {
        let _com = Com::start();
        let checked = if self.waits {
            self.check_again()
        } else {
            Ok(())
        };
        let checked = checked.and_then(|()| self.leaves_bin_alone());
        let result = checked.and_then(|()| match self.task {
            Task::Recycle(items) => recycle(&items, &self.ids, desk),
            Task::Destroy(items) => destroy(&items, &self.ids, desk),
            Task::Copy(items, to) => transfer(&items, &to, false, desk),
            Task::Move(items, to) => transfer(&items, &to, true, desk),
            Task::Paste(to, _) => match self.thing {
                Some(kind) => new_file(&to, &kind).map(|done| Done {
                    name_it: true,
                    ..done
                }),
                None => paste(self.pasted, &to, desk),
            },
            // `ready` has made one of the others of it.
            Task::Given(..) | Task::Discard(_) => Err(words::files::NOT_DONE.now().into()),
            Task::EmptyBin => empty_bin(desk),
            Task::Restore(all, to) => restore(&all, &self.ids, to.as_deref(), desk),
            Task::Purge(all) => purge(&all, &self.ids, desk),
            Task::Rename(item, name) => rename(&item, &name, desk),
            Task::NewFolder(at) => new_folder(&at, desk),
            Task::NewFile(at, kind) => new_file(&at, &kind),
            Task::Enclose(items, name) => enclose(&items, &name, desk),
            Task::Unblock(items) => unblock(&items),
            Task::Hide(items, hidden) => hide(&items, hidden, desk),
            Task::Place(all, to, told) => place(&all, &to, &told, desk),
            // Every step knows the numbers of its items and compares them itself.
            Task::Back(step) => back(step, desk),
        });
        result.unwrap_or_else(Done::nothing)
    }

    /// What lies in a Recycle Bin is only ever restored or deleted for good, and nothing else is put there. Whatever else is asked for
    /// about a path in one is refused here, in one place for all.
    fn leaves_bin_alone(&self) -> std::result::Result<(), String> {
        // Those that were cut in the Recycle Bin are restored.
        let others = self.pasted.as_ref().ok().filter(|p| !p.1.deleted);
        let pasted = || others.map_or(&[][..], |p| &p.0[..]);
        let (items, to) = match &self.task {
            Task::Recycle(items) | Task::Destroy(items) | Task::Enclose(items, _) => {
                (&items[..], None)
            }
            Task::Copy(items, to) | Task::Move(items, to) => (&items[..], Some(to)),
            Task::Unblock(items) | Task::Hide(items, _) => (&items[..], None),
            Task::Paste(to, _) => (pasted(), Some(to)),
            Task::Rename(item, _) => (std::slice::from_ref(item), None),
            Task::NewFolder(to) | Task::NewFile(to, _) | Task::Place(_, to, _) => {
                (&[][..], Some(to))
            }
            Task::Restore(_, to) => (&[][..], to.as_ref()),
            // Undoing knows its files by their numbers, and some of them are in the bin.
            Task::Purge(_) | Task::EmptyBin | Task::Back(_) => return Ok(()),
            // `ready` has made one of the others of it.
            Task::Given(..) | Task::Discard(_) => return Ok(()),
        };
        let named = |path: &Path| guard::in_bin(&wide(path.as_os_str()));
        let really = |path: &Path| guard::in_bin(&real(path.parent().unwrap_or(path)));
        let mut folders = HashSet::new();
        // Most are in the same folder, and looking where that really is takes a while.
        let mut new = |path: &Path| folders.insert(path.parent().map(Path::to_path_buf));
        if let Some(item) = items
            .iter()
            .find(|i| named(&i.path) || new(&i.path) && really(&i.path))
        {
            return Err(about(words::files::IN_BIN, &item.path));
        }
        match to {
            Some(to) if named(to) || really(&to.join("x")) => {
                Err(words::files::INTO_BIN.now().into())
            }
            _ => Ok(()),
        }
    }

    /// Whether everything is still the same after waiting.
    fn check_again(&self) -> std::result::Result<(), String> {
        let (items, to) = match &self.task {
            Task::Recycle(items) | Task::Destroy(items) | Task::Enclose(items, _) => {
                (&items[..], None)
            }
            Task::Copy(items, to) | Task::Move(items, to) => (&items[..], Some(to)),
            Task::Paste(to, _) => (self.pasted.as_ref().map_or(&[][..], |p| &p.0), Some(to)),
            Task::Place(_, to, _) | Task::Restore(_, Some(to)) => (&[][..], Some(to)),
            _ => return Ok(()),
        };
        // Those in the Recycle Bin are compared by what restores and deletes them.
        if !matches!(self.task, Task::Restore(..)) {
            check_same(items, &self.ids)?;
        }
        match to {
            Some(to) if id_of(to) != self.to => Err(words::files::NO_FOLDER.now().into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
fn run(task: Task, desk: &Desk) -> Done {
    ready(task, false).run(desk)
}

/// The error is what to tell the person.
type Outcome = std::result::Result<Done, String>;

// Looking before acting -----------------------------------------------------

/// A file whatever its name is. The number stays the same when it is renamed or moved on a drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id {
    volume: u64,
    file: u128,
}

/// Paths of any length, as the functions that are not of the shell want them.
fn plain(path: &Path) -> Vec<u16> {
    let mut path = wide(path.as_os_str());
    if path.len() >= search::LONG {
        path = search::without_limit(&path);
    }
    path.push(0);
    path
}

/// Asks for the number without opening the contents, and without following links.
fn id_of(path: &Path) -> Option<Id> {
    #[cfg(test)]
    if tests::without_numbers(path) {
        return None;
    }
    let name = plain(path);
    unsafe {
        let file = CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
        .ok()?;
        let id = id_of_open(file);
        let _ = CloseHandle(file);
        id
    }
}

/// The same for a file that is open, also for one of its other parts.
fn id_of_open(file: HANDLE) -> Option<Id> {
    unsafe {
        let mut info = FILE_ID_INFO::default();
        let size = size_of_val(&info) as u32;
        let known =
            GetFileInformationByHandleEx(file, FileIdInfo, (&raw mut info).cast(), size).is_ok();
        let id = if known {
            Some(Id {
                volume: info.VolumeSerialNumber,
                file: u128::from_le_bytes(info.FileId.Identifier),
            })
        } else {
            let mut old = BY_HANDLE_FILE_INFORMATION::default();
            GetFileInformationByHandle(file, &mut old).ok().map(|_| Id {
                volume: old.dwVolumeSerialNumber as u64,
                file: (old.nFileIndexHigh as u128) << 32 | old.nFileIndexLow as u128,
            })
        };
        // Some servers answer with zeros, which would make all files look the same.
        id.filter(|id| id.file != 0)
    }
}

/// The same as text, to write down.
pub fn number_of(path: &Path) -> Option<String> {
    id_of(path).map(|id| format!("{:016x}-{:032x}", id.volume, id.file))
}

fn is_folder(m: &Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0
}

fn exists(path: &Path) -> bool {
    match path.symlink_metadata() {
        Ok(_) => true,
        // Whatever cannot be looked at may be there.
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Where a folder really is, whatever links and extra letters of drives lead to it.
fn real(path: &Path) -> Vec<u16> {
    let real = std::fs::canonicalize(path);
    wide(real.as_deref().unwrap_or(path).as_os_str())
}

/// Makes sure that an item is still what the person saw. The error says why nothing may be done.
fn look(item: &Item) -> std::result::Result<Metadata, String> {
    let named = item.path.is_absolute() && item.path.file_name().is_some();
    if !named || !guard::exact(&wide(item.path.as_os_str())) {
        return Err(about(not_exact(&item.path), &item.path));
    }
    match item.path.symlink_metadata() {
        Ok(m) if is_folder(&m) == item.folder => Ok(m),
        Ok(_) => Err(about(words::files::CHANGED, &item.path)),
        Err(_) => Err(about(words::files::GONE, &item.path)),
    }
}

/// What to say about a name that is refused. Renaming helps when it only ends with a dot or a space.
fn not_exact(path: &Path) -> Text {
    match guard::ends_inexactly(&wide(path.as_os_str())) {
        true => words::files::ENDS_INEXACTLY,
        false => words::files::NOT_EXACT,
    }
}

/// Without those that are in another one of them or there twice.
fn outermost(items: &[Item]) -> Vec<Item> {
    let paths: Vec<_> = items.iter().map(|i| wide(i.path.as_os_str())).collect();
    let alone = guard::outermost(&paths).into_iter();
    alone.map(|i| items[i].clone()).collect()
}

fn look_at_all(items: &[Item]) -> std::result::Result<(), String> {
    items.iter().try_for_each(|i| look(i).map(|_| ()))
}

/// Makes sure that items are still the very same ones, and not others with their names.
fn check_same(items: &[Item], ids: &[Option<Id>]) -> std::result::Result<(), String> {
    look_at_all(items)?;
    let mut all = items.iter().zip(ids);
    match all.find(|(i, id)| id_of(&i.path) != **id) {
        Some((i, _)) => Err(about(words::files::CHANGED, &i.path)),
        None => Ok(()),
    }
}

/// Folders that nobody wants to lose by accident, and those on the way to them.
fn protected() -> Protected {
    let known = |id| {
        let path = shell::known_folder(id, KF_FLAG_DONT_VERIFY)?;
        Some(wide(path.as_os_str()))
    };
    let whole = [&FOLDERID_Windows];
    let programs = [
        &FOLDERID_ProgramFiles,
        &FOLDERID_ProgramFilesX86,
        &FOLDERID_ProgramFilesX64,
    ];
    let only = [
        &FOLDERID_ProgramData,
        &FOLDERID_UserProfiles,
        &FOLDERID_Public,
        &FOLDERID_Profile,
        &FOLDERID_Desktop,
        &FOLDERID_Documents,
        &FOLDERID_Downloads,
        &FOLDERID_Pictures,
        &FOLDERID_Music,
        &FOLDERID_Videos,
        &FOLDERID_LocalAppData,
        &FOLDERID_RoamingAppData,
    ];
    Protected {
        whole: whole.into_iter().filter_map(known).collect(),
        only: only.into_iter().filter_map(known).collect(),
        programs: programs.into_iter().filter_map(known).collect(),
    }
}

/// Folders with what is slow to find out about them: where they really are, and their number. Most
/// items of a task are in the same few.
#[derive(Default)]
struct Folders(HashMap<PathBuf, (Vec<u16>, Option<Id>)>);

impl Folders {
    fn above(&mut self, path: &Path) -> &(Vec<u16>, Option<Id>) {
        let parent = path.parent().unwrap_or(path);
        if !self.0.contains_key(parent) {
            let real = real(parent);
            let id = id_of(Path::new(&os_string(&real)));
            self.0.insert(parent.into(), (real, id));
        }
        &self.0[parent]
    }
}

/// Why an item stays as it is, for the person.
fn stays(path: &Path, kept: Kept) -> String {
    let (text, folder) = match kept {
        Kept::Drive => return about(words::files::DRIVE_STAYS, path),
        Kept::Itself => return about(words::files::PROTECTED, path),
        Kept::In(folder) => (words::files::LIES_IN, folder),
        Kept::Holds(folder) => (words::files::HOLDS, folder),
    };
    text.fill(&[&name_of(path), &String::from_utf16_lossy(folder)])
}

/// Items in a folder of programs, by name, and one such folder. Nothing may be done to them without a yes.
#[derive(Debug, Default)]
struct InPrograms(Vec<(String, String)>);

impl InPrograms {
    /// What to ask about them.
    fn text(&self, then: &str) -> Option<String> {
        let (name, folder) = self.0.first()?;
        let text = match self.0.len() {
            1 => words::files::IN_PROGRAMS_ONE,
            _ => words::files::IN_PROGRAMS_MANY,
        };
        Some(format!("{}\n\n{then}", text.fill(&[name, folder])))
    }

    /// Whether the person says yes, or nothing has to be asked. The error says that something is no longer the same.
    fn agreed(&self, then: Text, items: &[Item], desk: &Desk) -> std::result::Result<bool, String> {
        let Some(text) = self.text(then.now()) else {
            return Ok(true);
        };
        let ids: Vec<_> = items.iter().map(|i| id_of(&i.path)).collect();
        if !(desk.ask)(words::NAME, &text) {
            return Ok(false);
        }
        // The question may have been there for an hour.
        check_same(items, &ids).map(|()| true)
    }
}

/// The error says why one of them must stay as it is. Otherwise this tells what has to be asked about.
fn check_protected(items: &[Item]) -> std::result::Result<InPrograms, String> {
    look_for_protected(items, true)
}

fn look_for_protected(items: &[Item], refuses: bool) -> std::result::Result<InPrograms, String> {
    let protected = protected();
    let mut folders = Folders::default();
    let mut programs = InPrograms::default();
    for item in items {
        // Also when the way there is a link or an extra letter of a drive, or a name is in the short form of old times.
        let mut real = folders.above(&item.path).0.clone();
        // That of a drive itself ends with one already.
        if real.last() != Some(&(b'\\' as u16)) {
            real.push(b'\\' as u16);
        }
        let long = long_names(&item.path);
        let path = long.as_ref().unwrap_or(&item.path);
        real.extend(path.file_name().map(wide).unwrap_or_default());
        let named = wide(item.path.as_os_str());
        let kept = protected.why(&named).or_else(|| protected.why(&real));
        if let Some(kept) = kept.filter(|_| refuses) {
            return Err(stays(&item.path, kept));
        }
        if let Some(folder) = protected.asks(&named).or_else(|| protected.asks(&real)) {
            let folder = String::from_utf16_lossy(folder);
            programs.0.push((name_of(&item.path), folder));
        }
    }
    Ok(programs)
}

/// The path of something in the shell, if it is a file or folder. In very long ones, the shell
/// writes names in the short form of old times (`AFOLDE~1`).
fn shell_path(item: &IShellItem) -> Option<PathBuf> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = os_string(&search::with_limit(name.as_wide())).into();
        CoTaskMemFree(Some(name.0.cast()));
        Some(path)
    }
}

/// The path of something in the shell with its real names.
fn path_of(item: &IShellItem) -> Option<PathBuf> {
    shell_path(item).map(|path| long_names(&path).unwrap_or(path))
}

fn long_names(path: &Path) -> Option<PathBuf> {
    let path = wide(path.as_os_str());
    if !path.contains(&(b'~' as u16)) {
        return None;
    }
    let mut from = search::without_limit(&path);
    from.push(0);
    let mut long = vec![0; 32768];
    let len = unsafe { GetLongPathNameW(PCWSTR(from.as_ptr()), Some(&mut long)) } as usize;
    let long = long.get(..len).filter(|l| !l.is_empty())?;
    Some(os_string(search::with_limit(long).as_ref()).into())
}

fn folded(path: &Path) -> Vec<u16> {
    guard::folded(&wide(path.as_os_str()))
}

/// Whether the shell means this path by it.
fn is_it(item: &IShellItem, path: &Path) -> bool {
    path_of(item).is_some_and(|p| folded(&p) == folded(path))
}

/// What the shell calls this path. The error says that it means something else by it.
fn bind(path: &Path) -> std::result::Result<IShellItem, String> {
    let right = |item: &IShellItem| is_it(item, path);
    let found = shell::item(path).ok().filter(right);
    let found = found.or_else(|| {
        // Very long paths only work step by step.
        let folder = bind(path.parent()?).ok()?;
        let name = HSTRING::from(path.file_name()?);
        let item = unsafe { SHCreateItemFromRelativeName(&folder, &name, None) };
        item.ok().filter(right)
    });
    found.ok_or_else(|| about(words::files::NOT_FOUND, path))
}

/// Looks up what one operation is about. Only for as long as Windows is told of it.
#[derive(Default)]
struct Finder {
    near: Option<shell::Near>,
    /// Folders into which something goes.
    goals: HashMap<PathBuf, IShellItem>,
}

impl Finder {
    /// The same as `bind`, but within the folder it is in, which is much faster when many are in one folder.
    fn item(&mut self, path: &Path) -> std::result::Result<IShellItem, String> {
        #[cfg(test)]
        if tests::speed::as_before() {
            return bind(path);
        }
        let near = shell::Near::of(&mut self.near, path).filter(|n| n.is_usual());
        let quick = near.and_then(|n| n.item(path));
        quick
            .filter(|i| is_it(i, path))
            .map_or_else(|| bind(path), Ok)
    }

    fn goal(&mut self, folder: &Path) -> std::result::Result<IShellItem, String> {
        #[cfg(test)]
        if tests::speed::as_before() {
            return bind(folder);
        }
        if let Some(known) = self.goals.get(folder) {
            return Ok(known.clone());
        }
        let found = bind(folder)?;
        self.goals.insert(folder.to_path_buf(), found.clone());
        Ok(found)
    }
}

// Letting Windows act -------------------------------------------------------

/// What Windows said about one of the items it was given.
#[derive(Clone, Debug)]
struct Event {
    from: Option<PathBuf>,
    /// Where it is now, or its place in the Recycle Bin.
    to: Option<PathBuf>,
    result: HRESULT,
}

/// Whether Windows did what it was told to do with a file, and it was not left out. `None` for a
/// folder that Windows takes apart into what is in it.
fn done(result: HRESULT) -> Option<bool> {
    (result != COPYENGINE_S_NOT_HANDLED).then(|| result.is_ok() && !left_out(result))
}

#[derive(Debug, Default)]
struct Notes {
    /// The items that were given, to tell them from what is in them.
    given: HashSet<Vec<u16>>,
    /// Those of them that the shell calls something else, by that.
    other: HashMap<Vec<u16>, PathBuf>,
    events: Vec<Event>,
    /// This would have been deleted for good instead of going to the Recycle Bin.
    refused: Option<PathBuf>,
    files: Files,
}

/// What came of the files in the folders among the items.
#[derive(Clone, Copy, Debug, Default)]
struct Files {
    done: usize,
    skipped: usize,
    cancelled: bool,
    /// The first real failure.
    failure: Option<HRESULT>,
}

/// Told by Windows about every single file, before and after.
#[implement(IFileOperationProgressSink)]
struct Sink {
    notes: Arc<Mutex<Notes>>,
    /// Whether deleting only means the Recycle Bin.
    only_bin: bool,
}

impl Sink {
    fn note(&self, from: Option<PathBuf>, to: Ref<IShellItem>, result: HRESULT) {
        let mut notes = self.notes.lock().unwrap();
        let from = from.map(|f| notes.other.get(&folded(&f)).cloned().unwrap_or(f));
        if from
            .as_ref()
            .is_none_or(|f| notes.given.contains(&folded(f)))
        {
            let to = to.as_ref().and_then(path_of);
            notes.events.push(Event { from, to, result });
        } else if let Some(good) = done(result) {
            let files = &mut notes.files;
            files.done += usize::from(good);
            files.skipped += usize::from(left_out(result));
            if result.is_err() {
                match CANCELLED.contains(&result) {
                    true => files.cancelled = true,
                    false => files.failure = files.failure.or(Some(result)),
                }
            }
        }
    }
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }

    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }

    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn PostRenameItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        new: Ref<IShellItem>,
    ) -> Result<()> {
        self.note(item.as_ref().and_then(shell_path), new, result);
        Ok(())
    }

    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        new: Ref<IShellItem>,
    ) -> Result<()> {
        self.note(item.as_ref().and_then(shell_path), new, result);
        Ok(())
    }

    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        new: Ref<IShellItem>,
    ) -> Result<()> {
        self.note(item.as_ref().and_then(shell_path), new, result);
        Ok(())
    }

    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
        if self.only_bin && flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            let mut notes = self.notes.lock().unwrap();
            notes.refused = item.as_ref().and_then(shell_path);
            // Windows then leaves out everything that was to come after it, too.
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        result: HRESULT,
        new: Ref<IShellItem>,
    ) -> Result<()> {
        self.note(item.as_ref().and_then(shell_path), new, result);
        Ok(())
    }

    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        result: HRESULT,
        new: Ref<IShellItem>,
    ) -> Result<()> {
        self.note(None, new, result);
        Ok(())
    }

    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }

    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }

    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }

    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// What an operation did.
struct Report {
    events: Vec<Event>,
    refused: Option<PathBuf>,
    /// Someone pressed Cancel, or it could not go on.
    stopped: bool,
    files: Files,
    error: Option<Error>,
}

impl Report {
    /// What really happened, by the source of each.
    fn done(&self) -> Vec<(PathBuf, Option<PathBuf>)> {
        let good = |e: &&Event| done(e.result) == Some(true);
        let both = |e: &Event| Some((e.from.clone()?, e.to.clone()));
        self.events.iter().filter(good).filter_map(both).collect()
    }

    /// What came of so many items, for the message about it.
    fn tally(&self, done: usize, wanted: usize) -> Tally {
        let results = || self.events.iter().map(|e| e.result);
        let error = self.error.as_ref().map(|e| e.code());
        let mut bad = results().filter(|r| r.is_err()).chain(error);
        let cancelled = self.files.cancelled || bad.clone().any(|r| CANCELLED.contains(&r));
        let why = bad.find(|r| !CANCELLED.contains(r)).or(self.files.failure);
        let skipped = results().filter(|r| left_out(*r)).count();
        // Windows only says that something was aborted. That may be what was skipped, or more.
        let unexplained = self.stopped && !cancelled && done + skipped < wanted
            || self.stopped && !cancelled && skipped == 0;
        let unsure = unexplained && self.files.skipped > 0;
        Tally {
            wanted,
            done,
            skipped,
            files_done: self.files.done,
            files_skipped: self.files.skipped,
            stopped: cancelled || unexplained && !unsure,
            unsure,
            why: why.map(reason),
        }
    }

    /// What to tell the person when only some of it was done.
    fn message(&self, verb: Verb, done: usize, wanted: usize) -> Option<String> {
        self.tally(done, wanted).message(verb)
    }
}

/// What Windows says after Cancel or Esc.
const CANCELLED: [HRESULT; 4] = [
    COPYENGINE_E_USER_CANCELLED,
    COPYENGINE_E_CANCELLED,
    E_ABORT,
    // ERROR_CANCELLED as an HRESULT.
    HRESULT(0x800704C7_u32 as i32),
];

fn reason(why: HRESULT) -> String {
    let text = why.message();
    match text.trim() {
        "" => format!("{:#010x}", why.0),
        text => text.to_owned(),
    }
}

/// Whether the person chose to leave a file out.
fn left_out(result: HRESULT) -> bool {
    [COPYENGINE_S_USER_IGNORED, COPYENGINE_S_USER_RETRY].contains(&result)
}

/// Lets Windows do what `fill` tells it. `given` are the items it is about.
fn perform(
    desk: &Desk,
    flags: FILEOPERATION_FLAGS,
    given: &[&Path],
    fill: impl FnOnce(&IFileOperation) -> std::result::Result<(), String>,
) -> std::result::Result<Report, String> {
    let failed = |e: Error| words::files::FAILED.with(e.message());
    let mut other = HashMap::new();
    for path in given.iter().filter(|p| p.as_os_str().len() >= search::LONG) {
        if let Some(name) = shell_path(&bind(path)?).filter(|n| n != path) {
            other.insert(folded(&name), path.to_path_buf());
        }
    }
    let notes = Arc::new(Mutex::new(Notes {
        given: given.iter().map(|p| folded(p)).collect(),
        other,
        ..Notes::default()
    }));
    let sink: IFileOperationProgressSink = Sink {
        notes: notes.clone(),
        only_bin: flags.contains(FOFX_RECYCLEONDELETE),
    }
    .into();
    // After `op` is let go of, which happens at the end of the block below, its window is hidden.
    let progress = Progress::start();
    let (error, stopped) = unsafe {
        let op: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(failed)?;
        op.SetOperationFlags(flags).map_err(failed)?;
        if !desk.owner.is_invalid() {
            op.SetOwnerWindow(desk.owner).map_err(failed)?;
        }
        let cookie = op.Advise(&sink).map_err(failed)?;
        #[cfg(test)]
        let begun = std::time::Instant::now();
        fill(&op)?;
        #[cfg(test)]
        tests::meanwhile(given);
        #[cfg(test)]
        let ready = std::time::Instant::now();
        let error = op.PerformOperations().err();
        #[cfg(test)]
        {
            use tests::speed::{Part, spent};
            spent(Part::Telling, ready - begun);
            spent(Part::Windows, ready.elapsed());
            println!(
                "    - Windows took {:?} for {}",
                ready.elapsed(),
                given.len()
            );
        }
        // It says that all went well after Cancel too, so this has to be asked.
        let stopped = op.GetAnyOperationsAborted().map_or(true, |a| a.as_bool());
        let _ = op.Unadvise(cookie);
        (error, stopped)
    };
    drop(progress);
    let mut notes = notes.lock().unwrap();
    #[cfg(test)]
    println!(
        "    - {:?} files {:?} refused {:?} stopped {stopped} {error:?}",
        notes
            .events
            .iter()
            .take(3)
            .map(|e| (&e.from, &e.to, e.result))
            .collect::<Vec<_>>(),
        notes.files,
        notes.refused
    );
    Ok(Report {
        events: std::mem::take(&mut notes.events),
        refused: notes.refused.take(),
        files: notes.files,
        stopped,
        error,
    })
}

fn said(e: Error) -> String {
    words::files::FAILED.with(e.message())
}

// Deleting ------------------------------------------------------------------

fn question(one: Text, many: Text, items: &[&Item]) -> String {
    match items {
        [item] => about(one, &item.path),
        _ => many.with(items.len()),
    }
}

fn delete_op(
    items: &[&Item],
    flags: FILEOPERATION_FLAGS,
    desk: &Desk,
) -> std::result::Result<Report, String> {
    let paths: Vec<&Path> = items.iter().map(|i| i.path.as_path()).collect();
    perform(desk, flags, &paths, |op| {
        let mut finder = Finder::default();
        for path in &paths {
            unsafe { op.DeleteItem(&finder.item(path)?, None) }.map_err(said)?;
        }
        Ok(())
    })
}

/// Deletes for good. The question must have been asked.
fn delete_now(items: &[&Item], desk: &Desk) -> std::result::Result<Report, String> {
    delete_op(items, FOF_NOCONFIRMATION, desk)
}

fn destroy(asked: &[Item], ids: &[Option<Id>], desk: &Desk) -> Outcome {
    look_at_all(asked)?;
    let items = &outermost(asked)[..];
    let programs = check_protected(items)?;
    let all: Vec<&Item> = items.iter().collect();
    let text = question(words::files::DESTROY_ONE, words::files::DESTROY_MANY, &all);
    // One question for both.
    let text = programs.text(&text).unwrap_or(text);
    if !(desk.ask)(words::files::DESTROY.now(), &text) {
        return Ok(Done::default());
    }
    // The question may have been there for an hour.
    check_same(asked, ids)?;
    let report = delete_now(&all, desk)?;
    let gone: Vec<_> = items.iter().filter(|i| !exists(&i.path)).collect();
    let mut done = Done {
        message: report.message(Verb::Deleted, gone.len(), items.len()),
        ..Done::default()
    };
    done.changes = gone.iter().map(|i| (Some(i.path.clone()), None)).collect();
    if !gone.is_empty() {
        done.undo_by(Step::Never(words::files::NEVER_DESTROYED.now()));
    }
    Ok(done)
}

/// What is needed to find deleted items in the Recycle Bin again.
#[derive(Default)]
struct Bin {
    binned: Vec<Binned>,
    /// Gone without being there.
    lost: usize,
}

impl Bin {
    fn learn(&mut self, items: &[&Item], report: &Report) {
        let done = report.done().into_iter();
        let mut to: HashMap<_, _> = done.map(|(from, to)| (folded(&from), to)).collect();
        for item in items.iter().filter(|i| !exists(&i.path)) {
            let bin = to.remove(&folded(&item.path)).flatten();
            let found = bin.and_then(|bin| Some((id_of(&bin)?, bin)));
            match found {
                Some((id, bin)) => self.binned.push(Binned {
                    was: item.path.clone(),
                    bin,
                    id,
                }),
                None => self.lost += 1,
            }
        }
    }
}

/// Whether the person chose in Windows to be asked before anything goes to the Recycle Bin.
fn asks_before_bin() -> bool {
    let mut state = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut state), SSF_NOCONFIRMRECYCLE, false) };
    // The third bit of the first number is `fNoConfirmRecycle`.
    state._bitfield1 & 4 == 0
}

/// What came of moving items to the Recycle Bin.
struct Binning<'a> {
    /// Those that cannot go there, untouched.
    cannot: Vec<&'a Item>,
    report: Report,
    /// Why it ended early, after others were moved already.
    trouble: Option<String>,
}

/// Moves items to the Recycle Bin. After an error, nothing has been moved.
fn to_bin<'a>(
    items: &[&'a Item],
    desk: &Desk,
    bin: &mut Bin,
) -> std::result::Result<Binning<'a>, String> {
    // The warning is for whatever Windows would still delete for good.
    let mut flags = FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_WANTNUKEWARNING;
    if !asks_before_bin() {
        // Where there is no Recycle Bin, Windows would ask too, and then the person twice.
        flags |= FOF_NOCONFIRMATION;
    }
    let mut report = delete_op(items, flags, desk)?;
    bin.learn(items, &report);
    let mut cannot = Vec::new();
    let mut trouble = None;
    if report.refused.is_some() {
        // One that has no way into it stopped all that came later. Now one by one.
        for item in items.iter().filter(|i| exists(&i.path)) {
            let one = match delete_op(&[item], flags, desk) {
                Ok(one) => one,
                Err(why) => {
                    trouble = Some(why);
                    break;
                }
            };
            bin.learn(&[item], &one);
            if one.refused.is_some() {
                cannot.push(*item);
            } else if one.stopped || one.error.is_some() {
                report = one;
                break;
            }
            report = one;
        }
    }
    Ok(Binning {
        cannot,
        report,
        trouble,
    })
}

/// Something went wrong when some items may already be in the Recycle Bin.
fn stopped_by(why: String, gone: usize, wanted: usize) -> String {
    match gone {
        0 => why,
        _ => words::files::REST_STAYED.fill(&[&gone, &wanted]),
    }
}

fn recycle(asked: &[Item], ids: &[Option<Id>], desk: &Desk) -> Outcome {
    look_at_all(asked)?;
    let items = &outermost(asked)[..];
    // Windows would delete it for good.
    let there = |i: &&Item| guard::in_bin(&wide(i.path.as_os_str()));
    if let Some(item) = items.iter().find(there) {
        return Err(about(words::files::IN_BIN, &item.path));
    }
    let programs = check_protected(items)?;
    if !programs.agreed(words::files::PROGRAMS_DELETE, items, desk)? {
        return Ok(Done::declined(None));
    }
    let all: Vec<&Item> = items.iter().collect();
    let mut bin = Bin::default();
    // From here on some may be in the Recycle Bin, and whatever fails, that must not be forgotten.
    let Binning {
        cannot,
        mut report,
        mut trouble,
    } = to_bin(&all, desk, &mut bin)?;
    let asks = trouble.is_none() && !cannot.is_empty();
    let agreed = asks
        && (desk.ask)(
            words::files::DESTROY.now(),
            &question(words::files::NO_BIN_ONE, words::files::NO_BIN_MANY, &cannot),
        );
    if agreed {
        // As in `destroy`, the question may have been there for an hour.
        let known: HashMap<&Path, Option<Id>> = asked
            .iter()
            .map(|i| &*i.path)
            .zip(ids.iter().copied())
            .collect();
        let same: Vec<Item> = cannot.iter().map(|i| (*i).clone()).collect();
        let ids: Vec<_> = same.iter().map(|i| known[&*i.path]).collect();
        match check_same(&same, &ids).and_then(|()| delete_now(&cannot, desk)) {
            Ok(last) => {
                bin.learn(&cannot, &last);
                report = last;
            }
            Err(why) => trouble = Some(why),
        }
    }
    let gone = items.iter().filter(|i| !exists(&i.path));
    let changes: Vec<_> = gone.map(|i| (Some(i.path.clone()), None)).collect();
    let mut done = Done::default();
    let declined = asks && !agreed;
    done.message = if declined && changes.is_empty() {
        None
    } else if declined && changes.len() + cannot.len() >= items.len() {
        // Saying no to deleting them permanently is a choice too.
        let tally = Tally {
            wanted: items.len(),
            done: changes.len(),
            skipped: cannot.len(),
            ..Tally::default()
        };
        tally.message(Verb::Deleted)
    } else {
        report.message(Verb::Deleted, changes.len(), items.len())
    };
    if bin.lost > 0 && !bin.binned.is_empty() && done.message.is_none() {
        done.message = Some(words::files::FOR_GOOD.fill(&[&bin.lost, &items.len()]));
    }
    if let Some(why) = trouble {
        done.message = Some(stopped_by(why, changes.len(), items.len()));
    }
    done.changes = changes;
    match bin.binned {
        binned if !binned.is_empty() => done.undo_by(Step::Restore(binned)),
        _ if bin.lost > 0 => done.undo_by(Step::Never(words::files::NEVER_DESTROYED.now())),
        _ => {}
    }
    Ok(done)
}

/// Asks with the number and size of what goes, and does nothing if that is no longer the same after the answer.
fn empty_bin(desk: &Desk) -> Outcome {
    let unknown = || words::files::EMPTY_UNKNOWN.now().to_owned();
    let before = bin::look().ok_or_else(unknown)?;
    if before.items == 0 {
        return Err(words::files::EMPTY_ALREADY.now().into());
    }
    let size = format::bytes(before.bytes);
    let text = match before.items {
        1 => words::files::EMPTY_ONE.with(size),
        n => words::files::EMPTY_MANY.fill(&[&format::grouped(n as usize), &size]),
    };
    if !(desk.ask)(words::files::EMPTY.now(), &text) {
        return Ok(Done::declined(None));
    }
    if bin::look() != Some(before) {
        return Err(words::files::EMPTY_CHANGED.now().into());
    }
    let progress = Progress::start();
    let owner = (!desk.owner.is_invalid()).then_some(desk.owner);
    let quietly = SHERB_NOCONFIRMATION | SHERB_NOSOUND;
    let result = bin::on_drive(|root| unsafe { SHEmptyRecycleBinW(owner, root, quietly) });
    drop(progress);
    // Whatever it says, what counts is what is left.
    let left = bin::look().map_or(before.items, |b| b.items);
    let mut done = Done::nothing(match (left, result) {
        (0, _) => words::files::EMPTIED.now().to_owned(),
        (left, Err(e)) if left >= before.items && !CANCELLED.contains(&e.code()) => {
            words::files::FAILED.with(reason(e.code()))
        }
        (left, _) => words::files::EMPTIED_SOME.fill(&[&left, &before.items]),
    });
    if left < before.items {
        done.undo_by(Step::Never(words::files::NEVER_DESTROYED.now()));
    }
    Ok(done)
}

// Out of the Recycle Bin ----------------------------------------------------

/// Makes sure that these are still the very same files in the person's own Recycle Bin, and says what Windows noted about them.
fn look_in_bin(
    all: &[Deleted],
    ids: &[Option<Id>],
) -> std::result::Result<Vec<Option<Note>>, String> {
    let mut notes = Vec::with_capacity(all.len());
    for (d, id) in all.iter().zip(ids) {
        let path = &d.item.path;
        if !file_explorer::bin::is_deleted(&wide(path.as_os_str())) {
            return Err(words::files::NOT_IN_BIN.with(&d.name));
        }
        if !exists(path) {
            return Err(words::files::GONE.with(&d.name));
        }
        if look(&d.item).is_err() || id.is_none() || id_of(path) != *id {
            return Err(words::files::CHANGED.with(&d.name));
        }
        notes.push(bin::note_of(path));
    }
    Ok(notes)
}

/// Makes a folder that is gone, and those above it.
fn make_again(folder: &Path, desk: &Desk) -> std::result::Result<(), String> {
    let failed = || words::files::NO_WAY_BACK.with(folder.display());
    let missing: Vec<&Path> = folder.ancestors().take_while(|f| !exists(f)).collect();
    for new in missing.into_iter().rev() {
        let (at, name) = new.parent().zip(new.file_name()).ok_or_else(failed)?;
        if !at.is_dir() {
            return Err(failed());
        }
        perform(desk, FOF_NOCONFIRMMKDIR, &[], |op| {
            let (at, name) = (bind(at)?, HSTRING::from(name));
            unsafe { op.NewItem(&at, FILE_ATTRIBUTE_DIRECTORY.0, &name, None, None) }.map_err(said)
        })?;
    }
    match folder.is_dir() {
        true => Ok(()),
        false => Err(failed()),
    }
}

/// Moves deleted files to where they were, or to a folder that the person chose, under the names they had. Nothing is ever replaced: when a name
/// is taken, it asks whether the file may come back beside the other one, with a number. Windows would ask as well, but with the made-up name.
fn restore(all: &[Deleted], ids: &[Option<Id>], to: Option<&Path>, desk: &Desk) -> Outcome {
    let notes = look_in_bin(all, ids)?;
    // The last one deleted gets the name, if several had the same. The others get a number.
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(notes[i].as_ref().map(|n| n.deleted)));
    let mut names = HashSet::new();
    let mut drives: HashMap<PathBuf, Option<u64>> = HashMap::new();
    let (mut pairs, mut there_already) = (Vec::new(), Vec::new());
    for i in order {
        let Some(note) = &notes[i] else {
            return Err(words::files::NO_NOTE.with(&all[i].name));
        };
        let was = PathBuf::from(os_string(&note.was));
        let goal = match (to, was.file_name()) {
            (Some(to), Some(name)) => to.join(name),
            _ => was,
        };
        if guard::in_bin(&wide(goal.as_os_str())) || !guard::exact(&wide(goal.as_os_str())) {
            return Err(words::files::NO_NOTE.with(&all[i].name));
        }
        // Windows would put an empty folder in the place of a link on the way to another drive.
        let there = goal.ancestors().skip(1).find(|f| exists(f));
        let there = there.unwrap_or(&goal).to_path_buf();
        let drive = drives
            .entry(there)
            .or_insert_with_key(|f| id_of(f).map(|i| i.volume));
        if *drive != ids[i].map(|i| i.volume)
            && (look(&all[i].item)?.is_symlink()
                || all[i].item.folder && has_link(&all[i].item.path))
        {
            return Err(words::files::LINK_INSIDE.with(&all[i].name));
        }
        if exists(&goal) {
            there_already.push(name_of(&goal));
        }
        let taken = |n: &str| {
            let goal = goal.with_file_name(n);
            exists(&goal) || names.contains(&folded(&goal))
        };
        // Names that no text can have stay as they are. Windows gives them a number if it has to.
        let goal = match goal.file_name().and_then(|n| n.to_str()) {
            Some(name) => goal.with_file_name(names::free(name, all[i].item.folder, taken)),
            None => goal,
        };
        names.insert(folded(&goal));
        pairs.push((all[i].item.path.clone(), goal));
    }
    if let Some(to) = to.filter(|to| !to.is_dir()) {
        return Err(words::files::NO_WAY_BACK.with(to.display()));
    }
    if !there_already.is_empty() {
        let text = match &there_already[..] {
            [one] => words::files::TAKEN_ONE.with(one),
            _ => words::files::TAKEN_MANY.with(format::grouped(there_already.len())),
        };
        if !(desk.ask)(words::bin::RESTORE.now(), &text) {
            return Ok(Done::declined(None));
        }
        // The question may have been there for an hour.
        look_in_bin(all, ids)?;
    }
    // A folder comes before what was deleted out of it earlier.
    let mut groups: Vec<Vec<(PathBuf, PathBuf)>> = Vec::new();
    for pair in pairs {
        let above = pair.1.ancestors().skip(1);
        let level = above.filter(|f| names.contains(&folded(f))).count();
        groups.resize_with(groups.len().max(level + 1), Vec::new);
        groups[level].push(pair);
    }
    let (mut results, mut last) = (Vec::new(), None);
    let mut trouble = None;
    for group in groups {
        if group.is_empty() || last.as_ref().is_some_and(|r: &Report| r.stopped) {
            continue;
        }
        let (mut folders, mut taken) = (HashSet::new(), HashSet::new());
        let mut made_all = Ok(());
        for (_, goal) in &group {
            let folder = goal.parent().unwrap_or(goal);
            if made_all.is_ok() && folders.insert(folded(folder)) && !folder.is_dir() {
                made_all = make_again(folder, desk);
            }
            // In this very moment, or by what came back with its folder. Whatever had the name before is not ours to undo.
            if exists(goal) {
                taken.insert(folded(goal));
            }
        }
        // So that Windows never replaces anything nor asks.
        let flags = FOF_RENAMEONCOLLISION | FOFX_PRESERVEFILEEXTENSIONS | FOF_NOCONFIRMMKDIR;
        let given: Vec<&Path> = group.iter().map(|p| p.0.as_path()).collect();
        let performed = made_all.and_then(|()| {
            perform(desk, flags, &given, |op| {
                let mut finder = Finder::default();
                for (from, goal) in &group {
                    let folder = goal.parent().unwrap_or(goal);
                    let (item, folder) = (finder.item(from)?, finder.goal(folder)?);
                    let name = HSTRING::from(goal.file_name().unwrap_or_default());
                    let added = unsafe { op.MoveItem(&item, &folder, &name, None) };
                    added.map_err(said)?;
                }
                Ok(())
            })
        });
        let report = match performed {
            Ok(report) => report,
            Err(why) if results.is_empty() => return Err(why),
            Err(why) => {
                trouble = Some(why);
                break;
            }
        };
        let mut told: Vec<_> = report
            .done()
            .into_iter()
            .filter_map(|(from, to)| Some((from, to?)))
            .collect();
        // Between drives Windows does not always say it, so what counts is what is where.
        let known: HashSet<_> = told.iter().map(|t| folded(&t.0)).collect();
        let silent = group.into_iter().filter(|(from, goal)| {
            !known.contains(&folded(from)) && !taken.contains(&folded(goal))
        });
        told.extend(silent);
        results.extend(
            told.into_iter()
                .filter(|(from, to)| exists(to) && !exists(from)),
        );
        last = Some(report);
    }
    let mut tally = last.map(|r| r.tally(results.len(), all.len()));
    if let (Some(tally), Some(why)) = (&mut tally, trouble) {
        let prefix = words::files::FAILED.now().trim_end_matches("{}");
        tally.why = Some(why.strip_prefix(prefix).unwrap_or(&why).to_owned());
    }
    let mut done = Done {
        message: tally.and_then(|t| t.message(Verb::Moved)),
        ..Done::default()
    };
    // With a folder goes what is in it.
    let paths: Vec<_> = results.iter().map(|r| wide(r.1.as_os_str())).collect();
    let alone = guard::outermost(&paths);
    if !results.is_empty() {
        let back = alone.iter().map(|&i| results[i].1.as_path());
        done.undo_by(made(back, New::Returned));
    }
    done.changes = results
        .into_iter()
        .map(|(from, to)| (Some(from), Some(to)))
        .collect();
    Ok(done)
}

/// Deletes files in the Recycle Bin for good, after asking with their number and size.
fn purge(all: &[Deleted], ids: &[Option<Id>], desk: &Desk) -> Outcome {
    look_in_bin(all, ids)?;
    let size = format::bytes(all.iter().map(|d| d.size).sum());
    let text = match all {
        [one] => words::files::PURGE_ONE.fill(&[&one.name, &size]),
        _ => words::files::PURGE_MANY.fill(&[&format::grouped(all.len()), &size]),
    };
    if !(desk.ask)(words::files::DESTROY.now(), &text) {
        return Ok(Done::declined(None));
    }
    // The question may have been there for an hour.
    look_in_bin(all, ids)?;
    let items: Vec<&Item> = all.iter().map(|d| &d.item).collect();
    let report = delete_now(&items, desk)?;
    let gone: Vec<_> = items.iter().filter(|i| !exists(&i.path)).collect();
    let mut done = Done {
        message: report.message(Verb::Deleted, gone.len(), items.len()),
        ..Done::default()
    };
    done.changes = gone.iter().map(|i| (Some(i.path.clone()), None)).collect();
    if !gone.is_empty() {
        done.undo_by(Step::Never(words::files::NEVER_DESTROYED.now()));
    }
    Ok(done)
}

// Copying and moving --------------------------------------------------------

fn transfer(items: &[Item], to: &Path, moving: bool, desk: &Desk) -> Outcome {
    look_at_all(items)?;
    let alone = outermost(items);
    let items = if moving { &alone[..] } else { items };
    if !to.is_dir() || !guard::exact(&wide(to.as_os_str())) {
        return Err(words::files::NO_FOLDER.now().into());
    }
    if moving {
        let programs = check_protected(items)?;
        // Moving something to where it is changes nothing, so nothing is asked either.
        let there = real(to);
        let mut folders = Folders::default();
        if items
            .iter()
            .all(|i| guard::same(&folders.above(&i.path).0, &there))
        {
            return Err(words::files::ALREADY_HERE.now().into());
        }
        if !programs.agreed(words::files::PROGRAMS_MOVE, items, desk)? {
            return Ok(Done::declined(None));
        }
    }
    let real_to = real(to);
    let to_id = id_of(Path::new(&os_string(&real_to)));
    let (mut twins, mut others) = (Vec::new(), Vec::new());
    // Whatever had one of these names before is not ours to undo.
    let mut taken = HashSet::new();
    let mut folders = Folders::default();
    for item in items {
        let m = look(item)?;
        let name = item.path.file_name().unwrap_or_default();
        let link = m.file_type().is_symlink();
        if item.folder && !link && guard::within(&real_to, &real(&item.path)) {
            return Err(about(words::files::INTO_ITSELF, &item.path));
        }
        let (parent, parent_id) = folders.above(&item.path).clone();
        let here = guard::same(&parent, &real_to) || (to_id.is_some() && parent_id == to_id);
        let elsewhere = to_id.map(|i| i.volume) != parent_id.map(|i| i.volume);
        // Copying a link to a folder would copy all that is in the other folder.
        if item.folder && link && (!moving || elsewhere) {
            return Err(about(words::files::LINK, &item.path));
        }
        // Windows would put an empty folder or a copy in the place of the link.
        if moving && elsewhere && (link || item.folder && has_link(&item.path)) {
            return Err(about(words::files::LINK_INSIDE, &item.path));
        }
        if exists(&to.join(name)) {
            taken.insert(folded(&to.join(name)));
        }
        if here {
            twins.push(item);
        } else {
            others.push(item);
        }
    }
    if moving {
        // Moving something to where it is changes nothing.
        if others.is_empty() {
            return Err(words::files::ALREADY_HERE.now().into());
        }
        twins.clear();
    }
    let wanted = twins.len() + others.len();
    let mut results = Vec::new();
    let mut last = None;
    let mut failed = None;
    let beside = FOF_RENAMEONCOLLISION | FOFX_PRESERVEFILEEXTENSIONS;
    for (group, flags) in [(others, Default::default()), (twins, beside)] {
        if group.is_empty() || last.as_ref().is_some_and(|r: &Report| r.stopped) {
            continue;
        }
        let given: Vec<&Path> = group.iter().map(|i| i.path.as_path()).collect();
        let performed = perform(desk, FOF_NOCONFIRMMKDIR | flags, &given, |op| {
            let (folder, mut finder) = (bind(to)?, Finder::default());
            for path in &given {
                let item = finder.item(path)?;
                let added = unsafe {
                    if moving {
                        op.MoveItem(&item, &folder, None, None)
                    } else {
                        op.CopyItem(&item, &folder, None, None)
                    }
                };
                added.map_err(said)?;
            }
            Ok(())
        });
        let report = match performed {
            Ok(report) => report,
            Err(why) if results.is_empty() => return Err(why),
            // The first group is there already and can be undone.
            Err(why) => {
                failed = Some(why);
                break;
            }
        };
        let mut told = report.done();
        // Between drives Windows does not always say it, so what counts is what is where.
        if moving {
            let known: HashSet<_> = told.iter().map(|t| folded(&t.0)).collect();
            for from in &given {
                let there = to.join(from.file_name().unwrap_or_default());
                if !known.contains(&folded(from))
                    && !taken.contains(&folded(&there))
                    && exists(&there)
                {
                    told.push((from.to_path_buf(), Some(there)));
                }
            }
        }
        results.extend(told);
        last = Some(report);
    }
    let there = |to: &Option<PathBuf>| to.clone().filter(|to| exists(to));
    let found = |(from, to): (PathBuf, _)| Some((from, there(&to)?));
    let results: Vec<_> = results.into_iter().filter_map(found).collect();
    // Moved for real only when it is no longer where it was.
    let results: Vec<_> = results
        .into_iter()
        .filter(|(from, _)| !moving || !exists(from))
        .collect();
    let verb = if moving { Verb::Moved } else { Verb::Copied };
    let mut tally = last.map(|r| r.tally(results.len(), wanted));
    if let (Some(tally), Some(why)) = (&mut tally, failed) {
        let prefix = words::files::FAILED.now().trim_end_matches("{}");
        tally.why = Some(why.strip_prefix(prefix).unwrap_or(&why).to_owned());
    }
    let mut done = Done {
        message: tally.and_then(|t| t.message(verb)),
        ..Done::default()
    };
    let mut places = HashSet::new();
    let replaced = |to: &Path, places: &mut HashSet<_>| {
        taken.contains(&folded(to)) || !places.insert(folded(to))
    };
    let mixed = results.iter().any(|(_, to)| replaced(to, &mut places));
    let step = match mixed {
        true => Step::Never(words::files::NEVER_REPLACED.now()),
        false if moving => moved_back(&results),
        false => made(results.iter().map(|r| r.1.as_path()), New::Copies),
    };
    if !results.is_empty() {
        done.undo_by(step);
    }
    let change = |(from, to)| (moving.then_some(from), Some(to));
    done.changes = results.into_iter().map(change).collect();
    Ok(done)
}

/// Whether something lies in a working folder of ours, in the part for what is finished.
fn is_finished(path: &Path) -> bool {
    let mut above = path.ancestors().skip(1);
    let out = above.find(|a| a.file_name().is_some_and(|n| n == talk::OUT));
    let work = out.and_then(|o| o.parent()?.file_name()?.to_str());
    work.is_some_and(talk::is_work)
}

/// Gives finished things their place. They only ever get names that are free, so nothing is replaced and nothing is asked.
fn place(all: &[Placed], to: &Path, told: &Told, desk: &Desk) -> Outcome {
    if !to.is_dir() || !guard::exact(&wide(to.as_os_str())) {
        return Err(words::files::NO_FOLDER.now().into());
    }
    let mut wanted = Vec::new();
    for one in all {
        match one {
            Placed::Named(item, name) => wanted.push((item.clone(), name.clone())),
            Placed::Inside(folder) => {
                let entries = std::fs::read_dir(folder).map_err(|e| said(e.into()))?;
                for entry in entries {
                    let path = entry.map_err(|e| said(e.into()))?.path();
                    let folder = path.symlink_metadata().is_ok_and(|m| is_folder(&m));
                    let name = name_of(&path);
                    wanted.push((Item { path, folder }, name));
                }
            }
        }
    }
    let mut chosen = HashSet::new();
    for (item, name) in &mut wanted {
        look(item)?;
        if !is_finished(&item.path) {
            return Err(words::files::NOT_DONE.now().into());
        }
        let taken = |n: &str| exists(&to.join(n)) || chosen.contains(&folded(Path::new(n)));
        *name = names::free(name, item.folder, taken);
        chosen.insert(folded(Path::new(name)));
    }
    let given: Vec<&Path> = wanted.iter().map(|(i, _)| i.path.as_path()).collect();
    // Should someone take one of the names in this very moment, Windows adds a number to ours.
    let flags = FOF_RENAMEONCOLLISION | FOFX_PRESERVEFILEEXTENSIONS | FOF_NOCONFIRMMKDIR;
    let report = perform(desk, flags, &given, |op| {
        let (folder, mut finder) = (bind(to)?, Finder::default());
        for (item, name) in &wanted {
            let name = HSTRING::from(name);
            unsafe { op.MoveItem(&finder.item(&item.path)?, &folder, &name, None) }
                .map_err(said)?;
        }
        Ok(())
    })?;
    let there = report.done().into_iter().filter_map(|d| d.1);
    let there: Vec<PathBuf> = there.filter(|to| exists(to)).collect();
    let mut done = Done::default();
    let Some(first) = there.first() else {
        return Err(report
            .message(Verb::Moved, 0, wanted.len())
            .unwrap_or_else(|| words::files::NOT_DONE.now().into()));
    };
    done.message = report
        .message(Verb::Moved, there.len(), wanted.len())
        .or_else(|| {
            let to = told.to.clone().unwrap_or_else(|| name_of(first));
            let text = told.text.fill(&[&told.what, &to]);
            Some(format!("{text} {}", told.more).trim_end().to_owned())
        });
    done.undo_by(made(there.iter().map(PathBuf::as_path), New::Copies));
    done.changes = there.into_iter().map(|to| (None, Some(to))).collect();
    Ok(done)
}

/// Whether there is a link to somewhere else in a folder.
fn has_link(folder: &Path) -> bool {
    let Ok(all) = std::fs::read_dir(folder) else {
        return false;
    };
    all.flatten().any(|entry| {
        let kind = entry.file_type();
        kind.is_ok_and(|k| k.is_symlink() || k.is_dir() && has_link(&entry.path()))
    })
}

/// The files on the clipboard as they are when they are read, or why there are none.
type Pasted = std::result::Result<(Vec<Item>, clipboard::Files), &'static str>;

fn on_clipboard(seen: &clipboard::Seen) -> Pasted {
    let files = clipboard::files(seen).map_err(|why| match why {
        clipboard::Failed::Newer => words::works::PASTE_NEWER.now(),
        _ => words::works::PASTE_BUSY.now(),
    })?;
    let files = files.ok_or(words::files::NO_FILES.now())?;
    Ok((as_they_are(files.paths.clone()), files))
}

/// What a text or a picture from the clipboard becomes.
fn as_file(thing: clipboard::Thing) -> Kind {
    let now = unsafe { GetLocalTime() };
    let (date, time) = (
        (now.wYear, now.wMonth, now.wDay),
        (now.wHour, now.wMinute, now.wSecond),
    );
    let at = format!(
        "{:04}-{:02}-{:02} {:02}.{:02}.{:02}",
        date.0, date.1, date.2, time.0, time.1, time.2
    );
    let (end, name, bytes) = match thing {
        clipboard::Thing::Png(png) => (".png", words::files::PICTURE_OF, png),
        clipboard::Thing::Text(text) => {
            let text = String::from_utf16_lossy(&text);
            (".txt", words::files::TEXT_OF, text.into_bytes())
        }
    };
    Kind {
        end: end.into(),
        title: String::new(),
        name: name.with(at),
        fill: Fill::Bytes(bytes),
    }
}

/// Items that others chose. That their paths look right is checked before anything is done with them.
fn as_they_are(paths: Vec<PathBuf>) -> Vec<Item> {
    let item = |path: PathBuf| Item {
        folder: path.symlink_metadata().is_ok_and(|m| is_folder(&m)),
        path,
    };
    paths.into_iter().map(item).collect()
}

/// Something in the Recycle Bin of which only the place is known.
fn as_deleted(item: Item) -> Deleted {
    let note = bin::note_of(&item.path);
    let name = note.map(|n| String::from_utf16_lossy(last_part(&n.was)));
    Deleted {
        name: name.unwrap_or_else(|| name_of(&item.path)),
        size: 0,
        item,
    }
}

fn paste(pasted: Pasted, to: &Path, desk: &Desk) -> Outcome {
    let (items, files) = pasted?;
    let done = match files.deleted {
        true => {
            let ids: Vec<_> = items.iter().map(|i| id_of(&i.path)).collect();
            let deleted: Vec<_> = items.into_iter().map(as_deleted).collect();
            restore(&deleted, &ids, Some(to), desk)?
        }
        false => transfer(&items, to, files.cut, desk)?,
    };
    if files.cut && done.message.is_none() && !done.declined {
        files.used_up();
    }
    Ok(done)
}

/// How to undo moves. Each is where it was and where it is.
fn moved_back(moves: &[(PathBuf, PathBuf)]) -> Step {
    let one = |(was, now): &(PathBuf, PathBuf)| {
        Some(Moved {
            now: now.clone(),
            was: was.clone(),
            id: id_of(now)?,
        })
    };
    let all: Option<Vec<_>> = moves.iter().map(one).collect();
    all.map_or(Step::Never(words::files::NEVER_UNKNOWN.now()), Step::Move)
}

/// How to undo making something new.
fn made<'a>(paths: impl Iterator<Item = &'a Path>, new: New) -> Step {
    let mut left = MOST_LOOKED_AT;
    let one = |path: &Path| {
        Some(Made {
            path: path.into(),
            id: id_of(path)?,
            print: print_of(path, &mut left)?,
        })
    };
    let all: Option<Vec<_>> = paths.map(one).collect();
    all.map_or(Step::Never(words::files::NEVER_UNKNOWN.now()), |all| {
        Step::Recycle(all, new)
    })
}

/// Undoing a copy of more files than this would mean looking at too many of them.
const MOST_LOOKED_AT: usize = 200_000;

/// A number that is another one when anything in a file or folder has changed. Only looks at names,
/// sizes and times, never into files, and follows no links.
fn print_of(path: &Path, left: &mut usize) -> Option<u64> {
    let m = path.symlink_metadata().ok()?;
    let mut all = Vec::new();
    look_in(path, &[], &m, left, &mut all)?;
    // The order in which a folder is listed may differ between drives.
    all.sort_unstable();
    let mut hash = DefaultHasher::new();
    all.hash(&mut hash);
    Some(hash.finish())
}

type Seen = (Vec<u16>, u64, u64);

fn look_in(
    path: &Path,
    name: &[u16],
    m: &Metadata,
    left: &mut usize,
    all: &mut Vec<Seen>,
) -> Option<()> {
    *left = left.checked_sub(1)?;
    if !is_folder(m) {
        all.push((name.to_vec(), m.file_size(), m.last_write_time()));
        return Some(());
    }
    // The times of folders change for reasons of their own.
    all.push((name.to_vec(), u64::MAX, 0));
    if m.file_type().is_symlink() {
        return Some(());
    }
    for entry in std::fs::read_dir(path).ok()? {
        let entry = entry.ok()?;
        let mut below = name.to_vec();
        below.push(b'\\' as u16);
        below.extend(wide(&entry.file_name()));
        look_in(&entry.path(), &below, &entry.metadata().ok()?, left, all)?;
    }
    Some(())
}

// Names ---------------------------------------------------------------------

fn rename(item: &Item, name: &[u16], desk: &Desk) -> Outcome {
    if let Some(problem) = guard::problem(name) {
        return Err(problem.into());
    }
    if guard::ends_inexactly(&wide(item.path.as_os_str())) {
        return rename_in_full(item, name, desk);
    }
    look(item)?;
    let only = std::slice::from_ref(item);
    let programs = check_protected(only)?;
    let to = item.path.with_file_name(os_string(name));
    if to == item.path {
        return Ok(Done::default());
    }
    // Only capitals may differ, and then this finds the same file.
    if exists(&to) && (id_of(&to).is_none() || id_of(&to) != id_of(&item.path)) {
        return Err(words::names::TAKEN.now().into());
    }
    if !programs.agreed(words::files::PROGRAMS_RENAME, only, desk)? {
        return Ok(Done::declined(None));
    }
    let new = HSTRING::from(os_string(name));
    // Should someone take the name in this very moment, Windows adds a number to ours.
    let report = perform(desk, FOF_RENAMEONCOLLISION, &[&item.path], |op| {
        unsafe { op.RenameItem(&bind(&item.path)?, &new, None) }.map_err(said)
    })?;
    let now = report.done().pop().and_then(|d| d.1);
    let Some(now) = now.filter(|now| exists(now)) else {
        return Err(report
            .message(Verb::Moved, 0, 1)
            .unwrap_or_else(|| words::files::NOT_DONE.now().into()));
    };
    let mut done = Done::default();
    if folded(&now) != folded(&to) {
        done.message = Some(about(words::files::OTHER_NAME, &now));
    }
    done.undo_by(moved_back(&[(item.path.clone(), now.clone())]));
    done.changes = vec![(Some(item.path.clone()), Some(now))];
    Ok(done)
}

/// The path written out in full. Then Windows leaves dots and spaces at the end of a name alone.
fn in_full(path: &Path) -> PathBuf {
    os_string(&search::without_limit(&wide(path.as_os_str()))).into()
}

/// The other way round.
fn as_known(path: &Path) -> PathBuf {
    os_string(&search::with_limit(&wide(path.as_os_str()))).into()
}

/// Gives one item another name in its folder, both written out in full, and never replaces anything. `IFileOperation` would
/// drop the dot or space at the end of the name and act on another file, so this is the one thing that is done without it.
fn change_name(from: &Path, to: &Path) -> std::result::Result<(), String> {
    if from.parent() != to.parent() {
        return Err(words::files::NOT_DONE.now().into());
    }
    let [from, to] = [from, to].map(|p| HSTRING::from(p.as_os_str()));
    // Without the flag for replacing, Windows refuses when something has that name.
    unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }.map_err(|e| {
        let taken = [ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS].map(|e| e.to_hresult());
        match taken.contains(&e.code()) {
            true => words::names::TAKEN.now().into(),
            false => said(e),
        }
    })
}

/// Renames something whose name ends with a dot or a space.
fn rename_in_full(item: &Item, name: &[u16], desk: &Desk) -> Outcome {
    let to = item.path.with_file_name(os_string(name));
    let (from, goal) = (in_full(&item.path), in_full(&to));
    let same = || {
        let m = from.symlink_metadata();
        let m = m.map_err(|_| about(words::files::GONE, &item.path))?;
        match is_folder(&m) == item.folder {
            true => Ok(id_of(&from)),
            false => Err(about(words::files::CHANGED, &item.path)),
        }
    };
    let id = same()?;
    let programs = check_protected(std::slice::from_ref(item))?;
    if exists(&goal) {
        return Err(words::names::TAKEN.now().into());
    }
    if let Some(text) = programs.text(words::files::PROGRAMS_RENAME.now()) {
        if !(desk.ask)(words::NAME, &text) {
            return Ok(Done::declined(None));
        }
        if same()? != id {
            return Err(about(words::files::CHANGED, &item.path));
        }
    }
    change_name(&from, &goal)?;
    let mut done = Done::default();
    done.undo_by(name_back(from, goal));
    done.changes = vec![(Some(item.path.clone()), Some(to))];
    Ok(done)
}

/// How to undo that. Both paths are written out in full.
fn name_back(was: PathBuf, now: PathBuf) -> Step {
    match id_of(&now) {
        Some(id) => Step::Name(Moved { now, was, id }),
        None => Step::Never(words::files::NEVER_UNKNOWN.now()),
    }
}

fn new_folder(at: &Path, desk: &Desk) -> Outcome {
    let new = make_folder(at, words::common::NEW_FOLDER.now(), desk)?;
    let mut done = Done::default();
    done.undo_by(made([new.as_path()].into_iter(), New::Folder));
    done.changes = vec![(None, Some(new))];
    Ok(done)
}

/// Makes an empty folder with the next name that is free.
fn make_folder(at: &Path, name: &str, desk: &Desk) -> std::result::Result<PathBuf, String> {
    if !at.is_dir() || !guard::exact(&wide(at.as_os_str())) {
        return Err(words::files::NO_FOLDER.now().into());
    }
    let name = guard::free_name(name, |n| exists(&at.join(n)));
    let flags = FOF_RENAMEONCOLLISION | FOF_NOCONFIRMMKDIR;
    let report = perform(desk, flags, &[], |op| {
        let (folder, name) = (bind(at)?, HSTRING::from(name));
        let kind = FILE_ATTRIBUTE_DIRECTORY.0;
        unsafe { op.NewItem(&folder, kind, &name, None, None) }.map_err(said)
    })?;
    let new = report.events.iter().find(|e| e.result.is_ok());
    let Some(new) = new.and_then(|e| e.to.clone()).filter(|n| n.is_dir()) else {
        return Err(report
            .message(Verb::Moved, 0, 1)
            .unwrap_or_else(|| words::files::NOT_DONE.now().into()));
    };
    Ok(new)
}

fn enclose(items: &[Item], name: &str, desk: &Desk) -> Outcome {
    look_at_all(items)?;
    let at = items.first().and_then(|i| i.path.parent());
    let at = at.filter(|at| items.iter().all(|i| i.path.parent() == Some(at)));
    let at = at.ok_or(words::files::NO_FOLDER.now())?;
    // What is refused is refused before there is a new folder.
    check_protected(items)?;
    let folder = make_folder(at, name, desk)?;
    let id = id_of(&folder);
    let mut done = transfer(items, &folder, true, desk).unwrap_or_else(Done::nothing);
    if done.changes.is_empty() && id.is_some_and(|id| take_folder(&folder, id, desk)) {
        return Ok(done);
    }
    // Some servers give no numbers. There it is done all the same, like moving, but cannot be undone.
    if let (Some(id), Some((Step::Move(moves), n))) = (id, &done.undo) {
        let (moves, folder) = (moves.clone(), folder.clone());
        done.undo = Some((Step::Enclose(Enclosed { moves, folder, id }), *n));
    }
    done.changes.push((None, Some(folder)));
    Ok(done)
}

/// Takes a folder away that was made here, unless something is in it or it is another one by now. Returns whether it is gone.
fn take_folder(folder: &Path, id: Id, desk: &Desk) -> bool {
    let empty = || std::fs::read_dir(folder).is_ok_and(|mut all| all.next().is_none());
    if id_of(folder) != Some(id) || !empty() {
        return false;
    }
    let step = made([folder].into_iter(), New::Folder);
    back(step, desk).is_ok() && !exists(folder)
}

/// Undoes `enclose`. As long as something is left to move, the folder stays too.
fn disclose(e: Enclosed, desk: &Desk) -> Outcome {
    let Enclosed { moves, folder, id } = e;
    let mut done = back(Step::Move(moves), desk)?;
    if let Some(Step::Move(moves)) = done.left {
        done.left = Some(Step::Enclose(Enclosed { moves, folder, id }));
        return Ok(done);
    }
    let name = last_part(&wide(folder.as_os_str())).to_vec();
    if let Some((Step::Move(all), n)) = &done.undo
        && done.message.is_none()
        && take_folder(&folder, id, desk)
    {
        let item = |m: &Moved| {
            let folder = (m.now.symlink_metadata()).is_ok_and(|m| is_folder(&m));
            let path = m.now.clone();
            (Item { path, folder }, m.id)
        };
        let all = all.iter().map(item).collect();
        done.undo = Some((Step::Gather(all, String::from_utf16_lossy(&name)), *n));
        done.changes.push((Some(folder), None));
    }
    Ok(done)
}

fn new_file(at: &Path, kind: &Kind) -> Outcome {
    if !at.is_dir() || !guard::exact(&wide(at.as_os_str())) {
        return Err(words::files::NO_FOLDER.now().into());
    }
    write_new(at, &kind.name, &kind.end, |file| match &kind.fill {
        Fill::Nothing => Ok(()),
        Fill::Bytes(bytes) => file.write_all(bytes),
        Fill::Like(other) => std::io::copy(&mut File::open(other)?, file).map(|_| ()),
    })
}

/// Writes a file that was not there before, with the next name that is free. Should another program take that name first, the one after it
/// is tried, so nothing is ever replaced. What could not be written to its end goes away again: by its handle, so that it cannot be another one.
fn write_new(
    at: &Path,
    name: &str,
    end: &str,
    mut fill: impl FnMut(&mut File) -> std::io::Result<()>,
) -> Outcome {
    for _ in 0..TRIES {
        let name = guard::free_file(name, end, |n| exists(&at.join(n)));
        let path = at.join(&name);
        if !guard::exact(&wide(path.as_os_str())) {
            let why = words::names::RESERVED.now();
            return Err(words::files::NOT_MADE.fill(&[&name, &why]));
        }
        let why = |e: std::io::Error| {
            let e = Error::from(e).message();
            words::files::NOT_MADE.fill(&[&name, &e])
        };
        let mut how = File::options();
        how.write(true).create_new(true).share_mode(0);
        how.access_mode(FILE_GENERIC_WRITE.0 | DELETE.0);
        let mut file = match how.open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(why(e)),
        };
        if let Err(e) = fill(&mut file) {
            let _ = goes_when_closed(&file);
            return Err(why(e));
        }
        drop(file);
        let mut done = Done::default();
        done.undo_by(made([path.as_path()].into_iter(), New::File));
        done.changes = vec![(None, Some(path))];
        return Ok(done);
    }
    Err(words::files::NOT_DONE.now().into())
}

/// How often another name is tried, when others make files in the same folder at the same time.
const TRIES: usize = 20;

// The mark of the internet --------------------------------------------------

/// The part of a file where its mark is.
pub fn part(path: &Path) -> PathBuf {
    let path = plain(path);
    let mut name = os_string(&path[..path.len() - 1]);
    name.push(mark::PART);
    name.into()
}

/// Opens that part and nothing else. What is done to it does not count as a change of the file, which keeps its date.
fn open_mark(path: &Path, access: u32, new: bool) -> std::io::Result<File> {
    let mut how = File::options();
    how.write(true)
        .create_new(new)
        .share_mode(FILE_SHARE_READ.0);
    how.access_mode(access | FILE_WRITE_ATTRIBUTES.0);
    how.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    let file = how.open(part(path))?;
    let same = FILETIME {
        dwLowDateTime: u32::MAX,
        dwHighDateTime: u32::MAX,
    };
    // Drives that do not know this only change the date.
    let _ = unsafe { SetFileTime(HANDLE(file.as_raw_handle()), None, None, Some(&same)) };
    Ok(file)
}

/// Deletes what is open when it is closed.
fn goes_when_closed(file: &File) -> Result<()> {
    let gone = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    let (handle, size) = (HANDLE(file.as_raw_handle()), size_of_val(&gone) as u32);
    let gone = std::ptr::from_ref(&gone).cast();
    unsafe { SetFileInformationByHandle(handle, FileDispositionInfo, gone, size) }
}

/// Takes the mark off one file and returns it. Nothing if it has none, or none that Windows is careful with. What is deleted is
/// what was read: the same open part of the file, which must be the file with this number.
fn take_mark(path: &Path, id: Id) -> std::result::Result<Option<Vec<u8>>, String> {
    let why = |e: std::io::Error| Error::from(e).message();
    let mut part = match open_mark(path, FILE_GENERIC_READ.0 | DELETE.0, false) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        part => part.map_err(why)?,
    };
    if id_of_open(HANDLE(part.as_raw_handle())) != Some(id) {
        return Err(about(words::files::CHANGED, path));
    }
    let mut mark = Vec::new();
    let limit = mark::MOST as u64 + 1;
    (&mut part)
        .take(limit)
        .read_to_end(&mut mark)
        .map_err(why)?;
    if mark.len() > mark::MOST || mark::zone(&mark).is_none() {
        return Ok(None);
    }
    goes_when_closed(&part).map_err(|e| e.message())?;
    Ok(Some(mark))
}

/// Gives a file its mark back, unless it has another one by now. If that fails, it also says whether it may work later.
fn put_mark(m: &Marked) -> std::result::Result<(), (String, bool)> {
    let why = |e: std::io::Error| {
        let later = e.kind() != std::io::ErrorKind::NotFound;
        (Error::from(e).message(), later)
    };
    // Without the file, Windows would make a new one for the mark. As long as this is open, nobody can take it away.
    let mut how = File::options();
    how.read(true);
    how.share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
    how.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    let held = how.open(as_known(&m.path)).map_err(why)?;
    if id_of_open(HANDLE(held.as_raw_handle())) != Some(m.id) {
        return Err((about(words::files::CHANGED, &m.path), false));
    }
    let mut part = match open_mark(&m.path, FILE_GENERIC_WRITE.0 | DELETE.0, true) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(()),
        part => part.map_err(why)?,
    };
    part.write_all(&m.mark).map_err(|e| {
        let _ = goes_when_closed(&part);
        why(e)
    })
}

fn unblock(items: &[Item]) -> Outcome {
    look_at_all(items)?;
    check_protected(items)?;
    let mut all = Vec::new();
    for item in items.iter().filter(|i| !i.folder) {
        let id = id_of(&item.path).ok_or_else(|| about(words::files::CHANGED, &item.path))?;
        all.push((item.path.clone(), id));
    }
    unmark(&all)
}

/// Takes the marks off. Each file is on its own, so one that cannot be changed does not keep the others from it.
fn unmark(all: &[(PathBuf, Id)]) -> Outcome {
    let (mut taken, mut failed) = (Vec::new(), Vec::new());
    for (path, id) in all {
        let (path, id) = (path.clone(), *id);
        match take_mark(&path, id) {
            Ok(Some(mark)) => taken.push(Marked { path, id, mark }),
            Ok(None) => {}
            Err(why) => failed.push((path, why)),
        }
    }
    let mut done = Done {
        message: not_unblocked(&failed, all.len()),
        ..Done::default()
    };
    if taken.is_empty() && failed.is_empty() {
        done.message = Some(words::files::NO_MARK.now().into());
    }
    done.undo_by(Step::Mark(taken));
    Ok(done)
}

fn not_unblocked(failed: &[(PathBuf, String)], of: usize) -> Option<String> {
    let (path, why) = failed.first()?;
    Some(match failed.len() {
        1 => words::files::NOT_UNBLOCKED.fill(&[&name_of(path), why]),
        n => {
            words::files::NOT_UNBLOCKED_ALL.fill(&[&format::grouped(n), &format::grouped(of), why])
        }
    })
}

fn mark_again(all: Vec<Marked>) -> Done {
    let (mut given, mut left, mut message) = (Vec::new(), Vec::new(), None);
    for m in all {
        match put_mark(&m) {
            Ok(()) => given.push((m.path, m.id)),
            Err((why, later)) => {
                let said = || words::files::NOT_MARKED.fill(&[&name_of(&m.path), &why]);
                message.get_or_insert_with(said);
                if later {
                    left.push(m);
                }
            }
        }
    }
    let mut done = Done {
        message,
        left: (!left.is_empty()).then_some(Step::Mark(left)),
        ..Done::default()
    };
    done.undo_by(Step::Unmark(given));
    done
}

// The Hidden mark -----------------------------------------------------------

/// With a folder among them that is not empty, it asks whether everything inside is meant as well.
fn hide(items: &[Item], hidden: bool, desk: &Desk) -> Outcome {
    look_at_all(items)?;
    // What lies in a folder of programs belongs to them as well.
    if let Some((name, folder)) = check_protected(items)?.0.into_iter().next() {
        return Err(words::files::WITH_PROGRAMS.fill(&[&name, &folder]));
    }
    let mut all = Vec::new();
    for item in items {
        let marks = look(item)?;
        if marks.file_attributes() & FILE_ATTRIBUTE_SYSTEM.0 != 0 {
            return Err(about(words::files::OF_WINDOWS, &item.path));
        }
        let id = id_of(&item.path).ok_or_else(|| about(words::files::CHANGED, &item.path))?;
        // A link is changed itself, and nothing where it leads.
        all.push((in_full(&item.path), id, item.folder && !marks.is_symlink()));
    }
    let (mut inside, until) = (false, Instant::now() + LOOKS_INSIDE);
    if let Some(folder) = all.iter().find(|a| a.2 && asks_about(&a.0, hidden, until)) {
        let folder = name_of(&folder.0);
        let (title, text) = match (hidden, items.len()) {
            (true, 1) => (words::menus::HIDE, words::files::HIDE_INSIDE.with(folder)),
            (false, 1) => {
                let text = words::files::SHOW_INSIDE.with(folder);
                (words::menus::SHOW_AGAIN, text)
            }
            (true, _) => {
                let text = words::files::HIDE_INSIDE_MANY.now().into();
                (words::menus::HIDE, text)
            }
            (false, _) => {
                let text = words::files::SHOW_INSIDE_MANY.now().into();
                (words::menus::SHOW_AGAIN, text)
            }
        };
        let only = match items.len() {
            1 => words::files::ONLY_FOLDER,
            _ => words::files::ONLY_CHOSEN,
        };
        let answers = [only.now(), words::files::INSIDE_TOO.now()];
        match (desk.choose)(title.now(), &text, answers) {
            Some(answer) => inside = answer,
            None => return Ok(Done::declined(None)),
        }
    }
    let mut marking = Marking::new(hidden, desk);
    for (path, id, folder) in all {
        // What is in a folder that stays as it is stays as well.
        if marking.one(path.clone(), Some(id)) && folder && inside {
            marking.inside(path);
        }
    }
    let mut done = marking.done();
    // It could only go back to how it was, and trying again is for the person.
    done.left = None;
    Ok(done)
}

/// How long to look whether anything in a folder is hidden, before asking anyway.
const LOOKS_INSIDE: Duration = Duration::from_secs(2);

/// What a folder holds, without what belongs to Windows: the path, the marks, and whether it is a folder to go into.
fn contents(folder: &Path) -> std::io::Result<impl Iterator<Item = (PathBuf, u32, bool)>> {
    Ok(std::fs::read_dir(folder)?.flatten().filter_map(|entry| {
        let marks = entry.metadata().ok()?;
        let goes_in = marks.is_dir() && !marks.is_symlink();
        let marks = marks.file_attributes();
        (marks & FILE_ATTRIBUTE_SYSTEM.0 == 0).then(|| (entry.path(), marks, goes_in))
    }))
}

/// Whether it makes a difference if everything in this folder is meant: it is not empty, or something in it is hidden.
fn asks_about(folder: &Path, hidden: bool, until: Instant) -> bool {
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for (path, marks, goes_in) in contents(&folder).into_iter().flatten() {
            if hidden || marks & FILE_ATTRIBUTE_HIDDEN.0 != 0 || Instant::now() > until {
                return true;
            }
            if goes_in {
                waiting.push(path);
            }
        }
    }
    false
}

/// Hides many items or shows them again. Each is on its own, so one that Windows refuses does not keep the others from it.
struct Marking<'a> {
    hidden: bool,
    desk: &'a Desk,
    /// Those that are different now, with their whole paths.
    set: Vec<(PathBuf, Id)>,
    /// So many were to be changed.
    of: usize,
    failed: usize,
    first: Option<(PathBuf, String)>,
    /// Those with a number that are still to be done.
    left: Vec<(PathBuf, Id)>,
    stopped: bool,
}

impl Marking<'_> {
    fn new(hidden: bool, desk: &Desk) -> Marking<'_> {
        Marking {
            hidden,
            desk,
            set: Vec::new(),
            of: 0,
            failed: 0,
            first: None,
            left: Vec::new(),
            stopped: false,
        }
    }

    /// Returns whether it is different now.
    fn one(&mut self, path: PathBuf, id: Option<Id>) -> bool {
        self.stopped |= !(self.desk.going)(self.hidden, self.set.len());
        if self.stopped {
            self.left.extend(id.map(|id| (path, id)));
            return false;
        }
        self.of += 1;
        match mark_hidden(&path, id, self.hidden) {
            Ok(Some(id)) => {
                self.set.push((path, id));
                return true;
            }
            // It was so already, and undoing leaves it alone.
            Ok(None) => {}
            Err(why) => {
                // The others may still go back when whatever keeps them from it is over.
                if let Some(id) = id.filter(|id| id_of(&path) == Some(*id)) {
                    self.left.push((path.clone(), id));
                }
                self.fails(path, why);
            }
        }
        false
    }

    fn fails(&mut self, path: PathBuf, why: String) {
        self.failed += 1;
        self.first.get_or_insert((path, why));
    }

    /// Everything in a folder, but nothing where links lead.
    fn inside(&mut self, folder: PathBuf) {
        let mut waiting = vec![folder];
        while let Some(folder) = waiting.pop() {
            let all = match contents(&folder) {
                Ok(all) => all,
                Err(e) => {
                    self.of += 1;
                    let why = Error::from(e).message();
                    self.fails(folder.clone(), why);
                    continue;
                }
            };
            for (path, marks, goes_in) in all {
                if (marks & FILE_ATTRIBUTE_HIDDEN.0 != 0) != self.hidden {
                    self.one(path.clone(), None);
                }
                if self.stopped {
                    return;
                }
                if goes_in {
                    waiting.push(path);
                }
            }
        }
    }

    fn done(self) -> Done {
        let (hidden, set) = (self.hidden, self.set);
        let mut done = Done::default();
        // Only the outermost ones, because the others lie in them.
        let those: HashSet<&Path> = set.iter().map(|s| s.0.as_path()).collect();
        let outer = (set.iter()).filter(|s| !s.0.ancestors().skip(1).any(|a| those.contains(a)));
        done.changes = outer
            .map(|(path, _)| as_known(path))
            .map(|path| (Some(path.clone()), Some(path)))
            .collect();
        done.hidden = Some(Hidden {
            hidden,
            inside: done.changes.len() < set.len(),
        });
        let mut said = Vec::new();
        if self.stopped {
            said.push(match (set.len(), hidden) {
                (0, _) => words::files::NOT_DONE.now().into(),
                (n, true) => words::files::HIDING_STOPPED.with(format::grouped(n)),
                (n, false) => words::files::SHOWING_STOPPED.with(format::grouped(n)),
            });
        }
        if let Some((path, why)) = self.first {
            let (one, more) = match hidden {
                true => (words::files::NOT_HIDDEN, words::files::NOT_HIDDEN_ALL),
                false => (words::files::NOT_SHOWN, words::files::NOT_SHOWN_ALL),
            };
            said.push(match self.failed {
                1 => one.fill(&[&name_of(&path), &why]),
                n => more.fill(&[&format::grouped(n), &format::grouped(self.of), &why]),
            });
        }
        done.message = (!said.is_empty()).then(|| said.join(" "));
        done.left = (!self.left.is_empty()).then_some(Step::Hide(self.left, hidden));
        done.undo_by(Step::Hide(set, !hidden));
        done
    }
}

fn set_hidden(all: Vec<(PathBuf, Id)>, hidden: bool, desk: &Desk) -> Done {
    let mut marking = Marking::new(hidden, desk);
    for (path, id) in all {
        marking.one(path, Some(id));
    }
    marking.done()
}

/// Sets the mark of the very item, not of what a link leads to, and keeps all others and its dates. With a number it has to have
/// that one. Returns its number if it was different before.
fn mark_hidden(
    path: &Path,
    id: Option<Id>,
    hidden: bool,
) -> std::result::Result<Option<Id>, String> {
    // Written out in full, so that a dot or space at the end of the name does not lead to another file.
    let name = HSTRING::from(in_full(path).as_os_str());
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let access = (FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES).0;
    let why = |e: Error| e.message();
    unsafe {
        let at = PCWSTR(name.as_ptr());
        let file = CreateFileW(at, access, share, None, OPEN_EXISTING, flags, None).map_err(why)?;
        let file = std::os::windows::io::OwnedHandle::from_raw_handle(file.0);
        let handle = HANDLE(file.as_raw_handle());
        let is = id_of_open(handle).filter(|is| id.is_none_or(|id| id == *is));
        let Some(is) = is else {
            return Err(about(words::files::CHANGED, path));
        };
        let mut info = FILE_BASIC_INFO::default();
        let size = size_of_val(&info) as u32;
        GetFileInformationByHandleEx(handle, FileBasicInfo, (&raw mut info).cast(), size)
            .map_err(why)?;
        if info.FileAttributes & FILE_ATTRIBUTE_SYSTEM.0 != 0 {
            return Err(about(words::files::OF_WINDOWS, path));
        }
        let mark = FILE_ATTRIBUTE_HIDDEN.0;
        if (info.FileAttributes & mark != 0) == hidden {
            return Ok(None);
        }
        let others = info.FileAttributes & !(mark | FILE_ATTRIBUTE_NORMAL.0);
        // Zeros mean that the dates stay, and for the marks that all of them do. So having none has a mark of its own.
        let new = FILE_BASIC_INFO {
            FileAttributes: match others | if hidden { mark } else { 0 } {
                0 => FILE_ATTRIBUTE_NORMAL.0,
                marks => marks,
            },
            ..Default::default()
        };
        SetFileInformationByHandle(handle, FileBasicInfo, (&raw const new).cast(), size)
            .map_err(why)?;
        Ok(Some(is))
    }
}

// Undo ----------------------------------------------------------------------

/// Whether something can go back to where it was.
fn free(was: &Path, id: Id) -> std::result::Result<(), String> {
    if exists(was) && id_of(was) != Some(id) {
        return Err(about(words::files::UNDO_TAKEN, was));
    }
    match was.parent().is_some_and(|p| p.is_dir()) {
        true => Ok(()),
        false => Err(about(words::files::UNDO_NO_FOLDER, was)),
    }
}

/// Whether something is still where it was before Windows was asked to move it.
fn stayed(results: &[(PathBuf, PathBuf)]) -> impl Fn(&Path, Id) -> bool + use<> {
    let moved: HashSet<_> = results.iter().map(|r| folded(&r.0)).collect();
    move |path, id| !moved.contains(&folded(path)) && id_of(path) == Some(id)
}

/// Makes sure that new items are the very same ones and as they were made, with all that is in them.
fn unchanged<'a>(all: impl Iterator<Item = &'a Made>) -> std::result::Result<(), String> {
    let mut left = MOST_LOOKED_AT;
    for m in all {
        if id_of(&m.path) != Some(m.id) || print_of(&m.path, &mut left) != Some(m.print) {
            return Err(about(words::files::UNDO_CHANGED, &m.path));
        }
    }
    Ok(())
}

/// Undoes something. What has changed since is given up. Whatever else keeps it from being done may
/// pass, and then `left` says what is still to do.
fn back(step: Step, desk: &Desk) -> Outcome {
    match step {
        Step::Never(why) => Err(why.into()),
        Step::Name(one) => {
            let changed = || match id_of(&one.now) == Some(one.id) {
                true => Ok(()),
                false => Err(about(words::files::UNDO_CHANGED, &one.now)),
            };
            changed()?;
            if let Err(why) = free(&one.was, one.id) {
                return Ok(Done::kept(why, Step::Name(one)));
            }
            let [now, was] = [&one.now, &one.was].map(|p| as_known(p));
            let items = [Item {
                folder: one.now.symlink_metadata().is_ok_and(|m| is_folder(&m)),
                path: now.clone(),
            }];
            let programs = look_for_protected(&items, false)?;
            if let Some(text) = programs.text(words::files::PROGRAMS_RENAME.now()) {
                if !(desk.ask)(words::NAME, &text) {
                    return Ok(Done::declined(Some(Step::Name(one))));
                }
                changed()?;
            }
            if let Err(why) = change_name(&one.now, &one.was) {
                return Ok(Done::kept(why, Step::Name(one)));
            }
            let mut done = Done::default();
            done.undo_by(name_back(one.now, one.was));
            done.changes = vec![(Some(now), Some(was))];
            Ok(done)
        }
        Step::Move(moves) => {
            for m in &moves {
                if id_of(&m.now) != Some(m.id) {
                    return Err(about(words::files::UNDO_CHANGED, &m.now));
                }
            }
            if let Some(why) = moves.iter().find_map(|m| free(&m.was, m.id).err()) {
                return Ok(Done::kept(why, Step::Move(moves)));
            }
            // They may have been moved into a folder of programs, or been in one all the time.
            let items = as_they_are(moves.iter().map(|m| m.now.clone()).collect());
            let renamed = moves.iter().all(|m| m.now.parent() == m.was.parent());
            let then = match renamed {
                true => words::files::PROGRAMS_RENAME,
                false => words::files::PROGRAMS_MOVE,
            };
            let programs = look_for_protected(&items, false)?;
            if !programs.agreed(then, &items, desk)? {
                return Ok(Done::declined(Some(Step::Move(moves))));
            }
            // Someone may have taken the old place while that was asked.
            if let Some(why) = moves.iter().find_map(|m| free(&m.was, m.id).err()) {
                return Ok(Done::kept(why, Step::Move(moves)));
            }
            let pairs: Vec<_> = moves
                .iter()
                .map(|m| (m.now.clone(), m.was.clone()))
                .collect();
            let (results, message) = match move_to(&pairs, desk) {
                Ok(moved) => moved,
                Err(why) => return Ok(Done::kept(why, Step::Move(moves))),
            };
            let stayed = stayed(&results);
            let left = moves.into_iter().filter(|m| stayed(&m.now, m.id));
            let left: Vec<_> = left.collect();
            let mut done = Done {
                message,
                left: (!left.is_empty()).then_some(Step::Move(left)),
                ..Done::default()
            };
            done.undo_by(moved_back(&results));
            let change = |(from, to)| (Some(from), Some(to));
            done.changes = results.into_iter().map(change).collect();
            Ok(done)
        }
        Step::Restore(all) => {
            for b in &all {
                if !exists(&b.bin) {
                    return Err(about(words::files::UNDO_EMPTIED, &b.was));
                }
                if id_of(&b.bin) != Some(b.id) {
                    return Err(about(words::files::UNDO_CHANGED, &b.was));
                }
            }
            if let Some(why) = all.iter().find_map(|b| free(&b.was, b.id).err()) {
                return Ok(Done::kept(why, Step::Restore(all)));
            }
            let pairs: Vec<_> = all.iter().map(|b| (b.bin.clone(), b.was.clone())).collect();
            let (results, message) = match move_to(&pairs, desk) {
                Ok(moved) => moved,
                Err(why) => return Ok(Done::kept(why, Step::Restore(all))),
            };
            let stayed = stayed(&results);
            let left = all.into_iter().filter(|b| stayed(&b.bin, b.id));
            let left: Vec<_> = left.collect();
            let mut done = Done {
                message,
                left: (!left.is_empty()).then_some(Step::Restore(left)),
                ..Done::default()
            };
            let paths = results.iter().map(|r| r.1.as_path());
            done.undo_by(made(paths, New::Returned));
            done.changes = results
                .into_iter()
                .map(|(_, to)| (None, Some(to)))
                .collect();
            Ok(done)
        }
        Step::Recycle(all, new) => unmake(all, new, desk),
        Step::Enclose(e) => disclose(e, desk),
        Step::Gather(all, name) => {
            if let Some((item, _)) = all.iter().find(|(i, id)| id_of(&i.path) != Some(*id)) {
                return Err(about(words::files::UNDO_CHANGED, &item.path));
            }
            let items: Vec<Item> = all.into_iter().map(|i| i.0).collect();
            enclose(&items, &name, desk)
        }
        Step::Mark(all) => Ok(mark_again(all)),
        Step::Unmark(all) => unmark(&all),
        Step::Hide(all, hidden) => Ok(set_hidden(all, hidden, desk)),
    }
}

/// Takes away what was made here. What cannot go to the Recycle Bin is deleted for good, if the person says yes to it.
fn unmake(all: Vec<Made>, new: New, desk: &Desk) -> Outcome {
    unchanged(all.iter())?;
    let items = as_they_are(all.iter().map(|m| m.path.clone()).collect());
    look_at_all(&items)?;
    let programs = check_protected(&items)?;
    if !programs.agreed(words::files::PROGRAMS_DELETE, &items, desk)? {
        return Ok(Done::declined(Some(Step::Recycle(all, new))));
    }
    // Also what is in them may have changed while that was asked.
    unchanged(all.iter())?;
    let refs: Vec<&Item> = items.iter().collect();
    let mut bin = Bin::default();
    let Binning {
        cannot,
        mut report,
        mut trouble,
    } = match to_bin(&refs, desk, &mut bin) {
        Ok(binning) => binning,
        Err(why) => return Ok(Done::kept(why, Step::Recycle(all, new))),
    };
    let names: HashSet<_> = cannot.iter().map(|i| folded(&i.path)).collect();
    let refused = |m: &&Made| names.contains(&folded(&m.path));
    let words = match new {
        New::Copies => Some((words::files::UNDO_COPY, words::files::UNDO_COPIES)),
        New::Folder => Some((words::files::UNDO_FOLDER, words::files::UNDO_FOLDER)),
        New::File => Some((words::files::UNDO_FILE, words::files::UNDO_FILE)),
        // These may be originals.
        New::Returned => None,
    };
    let asks = words.filter(|_| trouble.is_none() && !cannot.is_empty());
    let agreed = asks.is_some_and(|(one, many)| {
        (desk.ask)(words::files::DESTROY.now(), &question(one, many, &cannot))
    });
    let mut changed = None;
    if agreed {
        // The question may have been there for an hour, so everything is looked at again.
        match unchanged(all.iter().filter(refused)) {
            Ok(()) => match delete_now(&cannot, desk) {
                Ok(last) => report = last,
                Err(why) => trouble = Some(why),
            },
            Err(why) => changed = Some(why),
        }
    }
    let declined = asks.is_some() && !agreed;
    let gone = items.iter().filter(|i| !exists(&i.path));
    let changes: Vec<_> = gone.map(|i| (Some(i.path.clone()), None)).collect();
    let message = if let Some(why) = trouble.or(changed.clone()) {
        Some(stopped_by(why, changes.len(), items.len()))
    } else if declined && changes.is_empty() {
        None
    } else if declined && changes.len() + cannot.len() >= items.len() {
        let tally = Tally {
            wanted: items.len(),
            done: changes.len(),
            skipped: cannot.len(),
            ..Tally::default()
        };
        tally.message(Verb::Deleted)
    } else if words.is_none() && !cannot.is_empty() {
        Some(words::files::UNDO_NO_BIN.now().into())
    } else {
        report.message(Verb::Deleted, changes.len(), items.len())
    };
    // What has changed is given up, and so is what can only be deleted for good and must not be.
    let gives_up = changed.is_some() || words.is_none();
    let stayed = stayed(&[]);
    let left = all
        .iter()
        .filter(|m| !(gives_up && refused(m)) && stayed(&m.path, m.id));
    let left: Vec<_> = left.cloned().collect();
    let mut done = Done {
        message,
        left: (!left.is_empty()).then_some(Step::Recycle(left, new)),
        changes,
        declined,
        ..Done::default()
    };
    done.undo_by(Step::Restore(bin.binned));
    Ok(done)
}

/// Moves each to an exact place. Something that appears there meanwhile is not replaced: then
/// Windows chooses another name. Returns where each was and is, and what to tell the person.
#[allow(clippy::type_complexity)]
fn move_to(
    pairs: &[(PathBuf, PathBuf)],
    desk: &Desk,
) -> std::result::Result<(Vec<(PathBuf, PathBuf)>, Option<String>), String> {
    let given: Vec<&Path> = pairs.iter().map(|p| p.0.as_path()).collect();
    let flags = FOF_RENAMEONCOLLISION | FOF_NOCONFIRMMKDIR;
    let report = perform(desk, flags, &given, |op| {
        let mut finder = Finder::default();
        for (from, to) in pairs {
            let item = finder.item(from)?;
            let name = HSTRING::from(to.file_name().unwrap_or_default());
            let added = if from.parent() == to.parent() {
                unsafe { op.RenameItem(&item, &name, None) }
            } else {
                let folder = finder.goal(to.parent().unwrap_or(to))?;
                unsafe { op.MoveItem(&item, &folder, &name, None) }
            };
            added.map_err(said)?;
        }
        Ok(())
    })?;
    let found = |(from, to): (PathBuf, Option<PathBuf>)| {
        let to = to.filter(|to| exists(to))?;
        (!exists(&from) || folded(&from) == folded(&to)).then_some((from, to))
    };
    let mut told = report.done();
    // Between drives Windows does not always say it, so what counts is what is where.
    let known: HashSet<_> = told.iter().map(|t| folded(&t.0)).collect();
    let silent = pairs.iter().filter(|p| !known.contains(&folded(&p.0)));
    told.extend(silent.map(|(from, to)| (from.clone(), Some(to.clone()))));
    let results: Vec<_> = told.into_iter().filter_map(found).collect();
    let wanted: HashMap<_, _> = pairs.iter().map(|p| (folded(&p.0), &p.1)).collect();
    let other = results.iter().find(|(from, to)| {
        let wanted = wanted.get(&folded(from));
        wanted.is_some_and(|w| folded(w) != folded(to))
    });
    let message = report.message(Verb::Moved, results.len(), pairs.len());
    let message = message.or(other.map(|o| about(words::files::OTHER_NAME, &o.1)));
    Ok((results, message))
}

#[cfg(test)]
mod tests;
