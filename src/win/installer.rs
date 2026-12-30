//! Installs the program for this person, and removes it again. What goes into the registry is decided in `installing.rs` in
//! the folder above and written by `in_place.rs`.
//!
//! It writes and deletes only files with the fixed names in `Places`: in the one folder of the program, one shortcut in the
//! Start menu, and the settings if that was ticked. Folders are removed only when they are empty. It follows no links: where one
//! is in the way, it stops and says so. `tests/safety.rs` lists every line here that changes files.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateGuid, CoCreateInstance, IPersistFile,
};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, PWSTR, s, w};

use super::{emblem, helper, in_place, look, shell, store, waiting};
use file_explorer::in_place::{Program, Registry, TO_WAIT, same, state};
use file_explorer::installing::{self, Installed, Kind, kind};
use file_explorer::session::Session;
use file_explorer::words::{self, Text, common, installer::*};

/// What the copy in the folder for temporary files is told: a running program cannot delete itself.
pub const LAST_STEP: &str = "--remove-last";
const WITH_SETTINGS: &str = "--with-settings";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long open windows have to close.
const PATIENCE: Duration = Duration::from_secs(15);

const LICENCES: &str = concat!(
    include_str!("../../licences/archives.txt"),
    "\n\n",
    include_str!("../../licences/fluent-icons.txt"),
    "\n\n",
    include_str!("../../licences/glint.txt"),
    "\n\n",
    include_str!("../../licences/lucide.txt"),
);

type Outcome<T> = std::result::Result<T, String>;

/// Everything that this may touch.
struct Places {
    /// Where programs lie that are only for this person. It stays, whoever made it.
    programs: PathBuf,
    folder: PathBuf,
    program: PathBuf,
    /// The new program, until it is complete.
    fresh: PathBuf,
    licences: PathBuf,
    shortcut: PathBuf,
    /// Where the settings lie.
    kept: PathBuf,
}

impl Places {
    fn below(local: &Path, start_menu: &Path) -> Places {
        let programs = local.join("Programs");
        let folder = programs.join(words::NAME);
        Places {
            program: folder.join("comet.exe"),
            fresh: folder.join("comet-new.exe"),
            licences: folder.join("licences.txt"),
            shortcut: start_menu.join("Comet.lnk"),
            kept: local.join(words::NAME),
            programs,
            folder,
        }
    }

    fn usual() -> Outcome<Places> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let local = local.filter(|p| p.is_absolute());
        let menu = shell::known_folder(&FOLDERID_Programs, KF_FLAG_DEFAULT);
        let both = local.zip(menu).ok_or(NO_PLACE.now())?;
        Ok(Places::below(&both.0, &both.1))
    }

    fn as_program(&self) -> Program {
        in_place::program_at(&self.program)
    }

    /// What Windows knows to be installed here.
    fn known(&self, registry: &dyn Registry) -> Option<Installed> {
        installing::installed(registry).filter(|i| same(&i.folder, &self.folder.to_string_lossy()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum There {
    Nothing,
    Folder,
    File,
}

/// What is there. A link is never followed, whatever it leads to.
fn there(path: &Path) -> Outcome<There> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 => {
            Err(LINK.with(path.display()))
        }
        Ok(m) if m.is_dir() => Ok(There::Folder),
        Ok(_) => Ok(There::File),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(There::Nothing),
        Err(e) => Err(about(path, e)),
    }
}

fn about(path: &Path, e: std::io::Error) -> String {
    CANNOT.fill(&[&path.display(), &e])
}

/// The way to the folder and it itself must be real folders, or not there yet.
fn look_at_folders(places: &Places) -> Outcome<There> {
    for folder in [&places.programs, &places.folder] {
        if there(folder)? == There::File {
            return Err(FOREIGN.with(folder.display()));
        }
    }
    there(&places.folder)
}

/// Removes one of our files, if it is there.
fn remove(path: &Path) -> Outcome<()> {
    match there(path)? {
        There::Nothing => Ok(()),
        There::Folder => Err(FOREIGN.with(path.display())),
        There::File => fs::remove_file(path).map_err(|e| about(path, e)),
    }
}

/// Writes a file that is not there yet and looks whether all of it arrived.
fn write_new(path: &Path, bytes: &[u8]) -> Outcome<()> {
    let written = (|| {
        let mut file = File::create_new(path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let mut again = Vec::new();
        File::open(path)?.read_to_end(&mut again)?;
        Ok(again == bytes)
    })();
    match written {
        Ok(true) => Ok(()),
        Ok(false) => Err(NOT_WHOLE.with(path.display())),
        Err(e) => Err(about(path, e)),
    }
}

/// Puts the program in its place. After an error, the version that was there still works, or nothing is left of the new one.
fn put(places: &Places, registry: &mut dyn Registry, bytes: &[u8], version: &str) -> Outcome<()> {
    let folder = look_at_folders(places)?;
    let known = places.known(registry).is_some();
    for file in [&places.program, &places.fresh, &places.licences] {
        match there(file)? {
            There::Nothing => (),
            There::File if known => (),
            // Another program may have the same name.
            _ => return Err(FOREIGN.with(file.display())),
        }
    }
    let first = there(&places.program)? == There::Nothing;
    if there(&places.programs)? == There::Nothing {
        fs::create_dir(&places.programs).map_err(|e| about(&places.programs, e))?;
    }
    if folder == There::Nothing {
        fs::create_dir(&places.folder).map_err(|e| about(&places.folder, e))?;
    }
    let done = put_files(places, registry, bytes, version, first);
    if done.is_err() {
        let _ = remove(&places.fresh);
        if first {
            let _ = remove(&places.licences);
            installing::leave(registry);
            // Only if it is empty.
            let _ = fs::remove_dir(&places.folder);
        }
    }
    done
}

fn put_files(
    places: &Places,
    registry: &mut dyn Registry,
    bytes: &[u8],
    version: &str,
    first: bool,
) -> Outcome<()> {
    let path = places.program.to_string_lossy();
    let mut enter = || installing::enter(registry, words::NAME, &path, version, bytes.len() as u64);
    // Windows knows of it before anything is there: should the power fail in between, what lies there is still known to be ours.
    if first && !enter() {
        return Err(NOT_LISTED.now().into());
    }
    // Left over when an earlier time was interrupted.
    remove(&places.fresh)?;
    write_new(&places.fresh, bytes)?;
    remove(&places.licences)?;
    write_new(&places.licences, LICENCES.as_bytes())?;
    // In a single step, so that there is always a whole program with this name.
    fs::rename(&places.fresh, &places.program).map_err(|e| about(&places.program, e))?;
    // The new program is there and works. At worst the list of Windows still shows the number of the old one.
    if !first {
        enter();
    }
    Ok(())
}

/// Whether the shortcut in the Start menu is ours, or its place is free.
fn may_link(places: &Places) -> bool {
    match there(&places.shortcut) {
        Ok(There::Nothing) => true,
        Ok(There::File) => links_here(places),
        _ => false,
    }
}

/// Whether both name the same place, also when one is in the short form of old times or leads through a link.
fn is_at(path: &Path, program: &Path) -> bool {
    let real = |p| fs::canonicalize(p).ok();
    same(&path.to_string_lossy(), &program.to_string_lossy())
        || real(path).is_some_and(|p| Some(p) == real(program))
}

fn links_here(places: &Places) -> bool {
    let target = shell::shortcut_target(&places.shortcut);
    target.is_some_and(|t| is_at(&t, &places.program))
}

/// Puts the program in the Start menu. What somebody else has there under this name stays.
fn put_in_menu(places: &Places) -> bool {
    let make = || unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(places.program.as_path()))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(places.shortcut.as_path()), true)
    };
    may_link(places) && make().is_ok()
}

/// Everything goes that was put there, and Windows forgets the program last, so that one can try again.
fn take_away(places: &Places, registry: &mut dyn Registry, settings: bool) -> Outcome<()> {
    look_at_folders(places)?;
    if places.known(registry).is_none() {
        return Err(NOT_THIS.now().into());
    }
    // The program goes last, so that one can try again as long as it is there.
    let mut files = vec![places.fresh.clone(), places.licences.clone()];
    if settings && there(&places.kept)? == There::Folder {
        files.extend(["settings.txt", "crashes.txt"].map(|name| places.kept.join(name)));
    }
    files.push(places.program.clone());
    // A link is found before anything has gone.
    for file in &files {
        there(file)?;
    }
    if !installing::give_back(registry, &places.as_program()) {
        return Err(NOT_GIVEN_BACK.now().into());
    }
    if there(&places.shortcut) == Ok(There::File) && links_here(places) {
        remove(&places.shortcut)?;
    }
    for file in &files {
        remove(file)?;
    }
    // Only if they are empty: something else in them is not ours.
    let _ = fs::remove_dir(&places.folder);
    if settings {
        let _ = fs::remove_dir(&places.kept);
    }
    match installing::leave(registry) {
        true => Ok(()),
        false => Err(STILL_LISTED.now().into()),
    }
}

// Programs that run --------------------------------------------------------

fn path_of(process: u32) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        let open = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let to = PWSTR(path.as_mut_ptr());
        let found = QueryFullProcessImageNameW(open, PROCESS_NAME_WIN32, to, &mut len);
        let _ = CloseHandle(open);
        found.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..len as usize]).into())
}

/// Other processes of this program, by its path.
fn running(program: &Path) -> Vec<u32> {
    let mut all = vec![0u32; 8192];
    let mut bytes = 0;
    let size = size_of_val(&all[..]) as u32;
    if unsafe { EnumProcesses(all.as_mut_ptr(), size, &mut bytes) }.is_err() {
        return vec![];
    }
    all.truncate(bytes as usize / size_of::<u32>());
    let real = fs::canonicalize(program).ok();
    let real = real.map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
    let named = program.to_string_lossy();
    let ours = |path: PathBuf| {
        let path = path.to_string_lossy();
        same(&path, &named) || real.as_ref().is_some_and(|r| same(&path, r))
    };
    let this = std::process::id();
    let other = |p: &u32| *p != this && path_of(*p).is_some_and(ours);
    all.into_iter().filter(other).collect()
}

fn waits_for(done: impl Fn() -> bool) -> bool {
    let begin = Instant::now();
    while !done() {
        if begin.elapsed() > PATIENCE {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Closes the windows of a program like their button does, and waits until nothing of it runs any more. A window in which
/// files are being changed closes only when that is done.
fn close(program: &Path) -> bool {
    let all = running(program);
    // Found first and closed afterwards: from a window that is gone, Windows does not find the next one.
    let (mut windows, mut last) = (Vec::new(), None);
    while let Ok(window) = unsafe { FindWindowExW(None, last, super::CLASS, PCWSTR::null()) } {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if all.contains(&process) {
            windows.push(window);
        }
        last = Some(window);
    }
    for window in windows {
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    waits_for(|| running(program).is_empty())
}

/// Which copy of the program waits beside the clock. It ends.
fn stop_waiting() -> Option<PathBuf> {
    let path = path_of(waiting::process()?);
    waiting::stop();
    waits_for(|| waiting::process().is_none());
    path
}

fn start_waiting(program: &Path) {
    let _ = Command::new(program).arg(TO_WAIT).spawn();
}

// What the person sees -----------------------------------------------------

struct Question {
    head: String,
    text: String,
    /// What the button does. Without one the box only says something.
    yes: Option<Text>,
    no: Text,
    tick: Option<Text>,
    /// Whether Enter means yes.
    usual: bool,
    icon: Option<PCWSTR>,
}

type Dialog = unsafe extern "system" fn(
    *const TASKDIALOGCONFIG,
    *mut i32,
    *mut i32,
    *mut windows::core::BOOL,
) -> HRESULT;

const YES: i32 = 100;

/// Whether yes was chosen, and whether the box was ticked.
fn ask(question: &Question) -> (bool, bool) {
    let title = HSTRING::from(words::NAME);
    let (head, text) = (HSTRING::from(&question.head), HSTRING::from(&question.text));
    let yes = HSTRING::from(question.yes.map_or("", Text::now));
    let no = HSTRING::from(question.no.now());
    let tick = HSTRING::from(question.tick.map_or("", Text::now));
    let button = |id, text: &HSTRING| TASKDIALOG_BUTTON {
        nButtonID: id,
        pszButtonText: PCWSTR(text.as_ptr()),
    };
    let all = [button(YES, &yes), button(IDCANCEL.0, &no)];
    let all = &all[usize::from(question.yes.is_none())..];
    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(head.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        cButtons: all.len() as u32,
        pButtons: all.as_ptr(),
        nDefaultButton: if question.usual { YES } else { IDCANCEL.0 },
        ..Default::default()
    };
    if question.tick.is_some() {
        config.pszVerificationText = PCWSTR(tick.as_ptr());
    }
    match question.icon {
        Some(icon) => config.Anonymous1.pszMainIcon = icon,
        None => {
            if let Some(icon) = emblem::load(64) {
                let flags = config.dwFlags;
                config.dwFlags = flags | TDF_USE_HICON_MAIN;
                config.Anonymous1.hMainIcon = icon;
            }
        }
    }
    let (mut chosen, mut ticked) = (0, windows::core::BOOL(0));
    // Linked the usual way, it would make every start of the window slower.
    let shown = helper::function(w!("comctl32.dll"), s!("TaskDialogIndirect")).is_some_and(|f| {
        let show: Dialog = unsafe { std::mem::transmute(f) };
        unsafe { show(&config, &mut chosen, std::ptr::null_mut(), &mut ticked) }.is_ok()
    });
    if shown {
        return (chosen == YES, ticked.as_bool());
    }
    // Without the newer kind of box, nothing can be ticked.
    let text = HSTRING::from(format!("{}\n\n{}", question.head, question.text));
    let look = match (question.yes, question.usual) {
        (None, _) => MB_OK,
        (_, true) => MB_OKCANCEL,
        (_, false) => MB_OKCANCEL | MB_DEFBUTTON2,
    };
    let answer = unsafe { MessageBoxW(None, &text, &title, look) };
    (question.yes.is_some() && answer == IDOK, false)
}

fn tell(head: String, text: String, wrong: bool) {
    ask(&Question {
        head,
        text,
        yes: None,
        no: CLOSE,
        tick: None,
        usual: false,
        icon: wrong.then_some(TD_WARNING_ICON),
    });
}

/// In the language of the settings, if there are any.
fn begin() {
    super::follow_scaling();
    let text = store::usual_path().and_then(|p| store::read(&p));
    let session = text.as_deref().map(Session::read).unwrap_or_default();
    words::speak(look::language(session.choices.speaks));
}

/// Whether this file is there to install.
pub fn is_setup() -> bool {
    let path = std::env::current_exe().ok();
    let name = path.as_deref().and_then(Path::file_name);
    name.is_some_and(|n| installing::is_setup(&n.to_string_lossy()))
}

/// Only one at a time installs or removes.
fn alone() -> bool {
    // It lasts as long as this process.
    let made = unsafe { CreateMutexW(None, true, w!("Local\\CometSetup")) };
    made.is_ok() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

fn only_one(what: fn() -> Outcome<()>) -> Outcome<()> {
    match alone() {
        true => what(),
        false => Err(ANOTHER.now().into()),
    }
}

pub fn install() {
    begin();
    let _com = shell::Com::start();
    if let Err(why) = only_one(install_here) {
        tell(NOT_INSTALLED.now().into(), why, true);
    }
}

fn install_here() -> Outcome<()> {
    let places = Places::usual()?;
    let mut registry = in_place::registry();
    look_at_folders(&places)?;
    let there = places.known(&registry);
    let is = kind(there.as_ref(), VERSION);
    let old = there.as_ref().map_or("", |t| &t.version);
    let folder = places.folder.display();
    let (head, mut text, yes) = match is {
        Kind::New => (INSTALL.with(VERSION), WHERE.with(folder), DO_INSTALL),
        Kind::Newer => (INSTALL.with(VERSION), REPLACES.with(old), DO_INSTALL),
        Kind::Again => (AGAIN.with(VERSION), REPAIRS.now().into(), DO_INSTALL),
        Kind::Older => (OLDER.with(VERSION), NEWER_THERE.with(old), DO_REPLACE),
    };
    if !running(&places.program).is_empty() {
        text = format!("{text}\n\n{}", WILL_CLOSE.now());
    }
    let question = Question {
        head,
        text,
        yes: Some(yes),
        no: common::CANCEL,
        tick: None,
        usual: is != Kind::Older,
        icon: None,
    };
    if !ask(&question).0 {
        return Ok(());
    }
    let this = std::env::current_exe().map_err(|e| e.to_string())?;
    let bytes = fs::read(&this).map_err(|e| about(&this, e))?;
    let waited = stop_waiting();
    let done = match close(&places.program) {
        true => put(&places, &mut registry, &bytes, VERSION),
        false => Err(STILL_OPEN.now().into()),
    };
    if let Err(why) = done {
        if let Some(program) = waited {
            start_waiting(&program);
        }
        return Err(match there {
            Some(_) => format!("{why}\n\n{}", KEPT.now()),
            None => why,
        });
    }
    let mut notes = vec![IN_MENU.now().to_owned()];
    if !put_in_menu(&places) {
        notes = vec![NOT_IN_MENU.with(places.program.display())];
    }
    let before = state(&registry).path;
    let elsewhere = before.filter(|p| !same(p, &places.program.to_string_lossy()));
    let moved = installing::use_here(&mut registry, &places.as_program());
    in_place::tell_windows();
    if let Some(other) = elsewhere {
        let exists = Path::new(&other).exists();
        match moved {
            true if exists => notes.push(OLD_COPY.with(other)),
            true => (),
            false => notes.push(NOT_MOVED.with(other)),
        }
    }
    if state(&registry).on.keep {
        start_waiting(&places.program);
    }
    let question = Question {
        head: INSTALLED.with(VERSION),
        text: notes.join("\n\n"),
        yes: Some(OPEN),
        no: CLOSE,
        tick: None,
        usual: true,
        icon: None,
    };
    if ask(&question).0
        && let Ok(child) = Command::new(&places.program).spawn()
    {
        let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    }
    Ok(())
}

pub fn remove_it() {
    begin();
    let _com = shell::Com::start();
    if let Err(why) = only_one(remove_here) {
        tell(NOT_REMOVED.now().into(), why, true);
    }
}

fn remove_here() -> Outcome<()> {
    let places = Places::usual()?;
    let mut registry = in_place::registry();
    look_at_folders(&places)?;
    if places.known(&registry).is_none() {
        return Err(NOT_THIS.now().into());
    }
    let (yes, settings) = ask(&Question {
        head: REMOVE.now().into(),
        text: REMOVE_WHY.now().into(),
        yes: Some(DO_REMOVE),
        no: common::CANCEL,
        tick: Some(SETTINGS_TOO),
        usual: false,
        icon: None,
    });
    if !yes {
        return Ok(());
    }
    let waited = stop_waiting();
    let done = match close(&places.program) {
        true => match installing::give_back(&mut registry, &places.as_program()) {
            true => hand_over(settings),
            false => Err(NOT_GIVEN_BACK.now().into()),
        },
        false => Err(STILL_OPEN.now().into()),
    };
    in_place::tell_windows();
    // Another copy may be the one that waits, and that one stays.
    let ours = |p: &PathBuf| same(&p.to_string_lossy(), &places.program.to_string_lossy());
    if let Some(program) = waited
        && (!ours(&program) || state(&registry).on.keep)
    {
        start_waiting(&program);
    }
    done
}

/// Starts a copy of this program, in a new folder of its own whose name nobody can know before.
fn hand_over(settings: bool) -> Outcome<()> {
    let this = std::env::current_exe().map_err(|e| e.to_string())?;
    let bytes = fs::read(&this).map_err(|e| about(&this, e))?;
    let name = unsafe { CoCreateGuid() }.map_err(|e| e.message())?;
    let folder = std::env::temp_dir().join(format!("comet-{name:?}"));
    // Fails if there is anything by this name.
    fs::create_dir(&folder).map_err(|e| about(&folder, e))?;
    let copy = folder.join("comet.exe");
    write_new(&copy, &bytes)?;
    let mut start = Command::new(&copy);
    start.arg(LAST_STEP).current_dir(&folder);
    if settings {
        start.arg(WITH_SETTINGS);
    }
    let child = start.spawn().map_err(|e| about(&copy, e))?;
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    Ok(())
}

pub fn last_step() {
    begin();
    let _com = shell::Com::start();
    let settings = std::env::args_os()
        .nth(2)
        .is_some_and(|a| a == WITH_SETTINGS);
    let done = Places::usual().and_then(|places| {
        // The one that started this ends by itself.
        if !waits_for(|| running(&places.program).is_empty()) || !alone() {
            return Err(STILL_OPEN.now().into());
        }
        take_away(&places, &mut in_place::registry(), settings)?;
        Ok(places)
    });
    in_place::tell_windows();
    match done {
        Err(why) => tell(NOT_REMOVED.now().into(), why, true),
        Ok(places) => {
            let left = there(&places.kept) != Ok(There::Nothing);
            let left = left.then(|| SETTINGS_STAY.with(places.kept.display()));
            tell(REMOVED.now().into(), left.unwrap_or_default(), false);
        }
    }
}

#[cfg(test)]
mod tests;
