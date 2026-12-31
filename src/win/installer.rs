//! Installs the program for this person, and removes it again. What goes into the registry is decided in `installing.rs` in
//! the folder above and written by `in_place.rs`.
//!
//! It writes and deletes only files with the fixed names in `Places`: in the one folder of the program, one shortcut in the
//! Start menu, and the settings if that was ticked. Folders are removed only when they are empty. It follows no links: where one
//! is in the way, it stops and says so. `tests/safety.rs` lists every line here that changes files.
//!
//! Removing changes nothing before it is certain that the program can go, and puts everything back if it cannot after all.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_REPARSE_POINT,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateGuid, CoCreateInstance, IPersistFile,
};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, PWSTR, s, w};

use super::{archiver, emblem, helper, in_place, look, menu, photos, shell, store, waiting};
use file_explorer::in_place::{Program, Registry, TO_WAIT, same, state, win_e_leads_to};
use file_explorer::installing::{self, Installed, Kind, kind};
use file_explorer::session::{self, Session};
use file_explorer::words::{self, Text, common, installer::*};

/// What the copy in the folder for temporary files is told: a running program cannot delete itself.
pub const LAST_STEP: &str = "--remove-last";
const WITH_SETTINGS: &str = "--with-settings";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long open windows have to close.
const PATIENCE: Duration = Duration::from_secs(15);
/// How long others may hold one of our files, as an antivirus does for a moment.
const MOMENT: Duration = Duration::from_secs(3);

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

/// Whether the place in the Start menu is free. "Add to Start" of Windows makes a shortcut there with the name of the program,
/// so one that leads to a copy of ours, or to one that is gone, becomes ours. Another program is called Comet as well, and that one stays.
fn may_link(places: &Places) -> Outcome<()> {
    match there(&places.shortcut)? {
        There::Nothing => return Ok(()),
        There::Folder => return Err(MENU_OTHER.now().into()),
        There::File => (),
    }
    let target = shell::shortcut_target(&places.shortcut);
    let target = target.ok_or_else(|| MENU_OTHER.now().to_owned())?;
    let ours = is_at(&target, &places.program) || in_place::gone(&target) || is_comet(&target);
    ours.then_some(())
        .ok_or_else(|| MENU_TAKEN.with(target.display()))
}

/// Whether a program is a version of ours: all of them know the first line of the settings.
fn is_comet(program: &Path) -> bool {
    let away = FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;
    let small = |m: &fs::Metadata| m.is_file() && m.len() < 64 << 20;
    let read = fs::metadata(program)
        .ok()
        .filter(|m| small(m) && m.file_attributes() & away == 0)
        .and_then(|_| fs::read(program).ok());
    let line = session::FIRST_LINE.as_bytes();
    read.is_some_and(|bytes| bytes.windows(line.len()).any(|w| w == line))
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
fn put_in_menu(places: &Places) -> Outcome<()> {
    may_link(places)?;
    let make = || unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(places.program.as_path()))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(places.shortcut.as_path()), true)
    };
    let made: windows::core::Result<()> = make();
    made.map_err(|e| MENU_REFUSED.with(e.message()))
}

/// Waits until nobody else has a file open, and says why not. It opens the file and writes nothing.
fn wait_for_free(path: &Path) -> Outcome<()> {
    if there(path)? != There::File {
        return Ok(());
    }
    let begin = Instant::now();
    loop {
        // Windows refuses this for a program that runs.
        match File::options().write(true).share_mode(0).open(path) {
            Ok(_) => return Ok(()),
            Err(e) if begin.elapsed() > MOMENT => return Err(about(path, e)),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Everything goes that was put there. The program goes first: if it cannot, all is as before, with what was switched on for it.
/// Once it is gone, the rest goes as far as it can, and Windows forgets the program last, so that installing again repairs it.
fn take_away(places: &Places, registry: &mut dyn Registry, settings: bool) -> Outcome<()> {
    look_at_folders(places)?;
    if places.known(registry).is_none() {
        return Err(NOT_THIS.now().into());
    }
    let mut files = vec![
        places.program.clone(),
        places.fresh.clone(),
        places.licences.clone(),
    ];
    if settings && there(&places.kept)? == There::Folder {
        files.extend(["settings.txt", "crashes.txt"].map(|name| places.kept.join(name)));
    }
    // Where it leads can be told only as long as the program is there.
    if there(&places.shortcut) == Ok(There::File) && links_here(places) {
        files.push(places.shortcut.clone());
    }
    // A link is found before anything has gone.
    for file in &files {
        there(file)?;
    }
    for file in &files {
        wait_for_free(file)?;
    }
    let program = places.as_program();
    let before = state(registry);
    let gone = (|| {
        if !installing::give_back(registry, &program) {
            return Err(NOT_GIVEN_BACK.now().into());
        }
        remove(&places.program)
    })();
    if gone.is_err() {
        // With another copy named there, nothing was given back.
        if before.path.is_none_or(|p| same(&p, &program.path)) {
            let mut on = before.on;
            on.start |= before.start_refused;
            file_explorer::in_place::apply(registry, &program, on);
        }
    }
    gone?;
    let rest = files.iter().map(|file| remove(file));
    let rest = rest.fold(Ok(()), Outcome::and);
    // Only if they are empty: something else in them is not ours.
    let _ = fs::remove_dir(&places.folder);
    if settings {
        let _ = fs::remove_dir(&places.kept);
    }
    rest?;
    match installing::leave(registry) {
        true => Ok(()),
        false => Err(STILL_LISTED.now().into()),
    }
}

// Programs that run --------------------------------------------------------

/// What a process of the program is there for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// A window, or whatever cannot be told. It ends by itself.
    Window,
    /// It works with files of the person, and ends by itself.
    Archive,
    /// Beside the clock, and for previews and photos. Nothing gets lost with it.
    Helper,
    /// The right-click menu. An entry of another program may still work in it, without a window and for as long as it likes.
    Menu,
}

fn part(command_line: &str) -> Part {
    match installing::first_word(command_line) {
        archiver::ARCHIVER => Part::Archive,
        TO_WAIT | helper::HELPER | photos::HELPER => Part::Helper,
        menu::maker::MAKER => Part::Menu,
        _ => Part::Window,
    }
}

/// Does something with a process, if it is still there.
fn with_process<T>(
    process: u32,
    rights: PROCESS_ACCESS_RIGHTS,
    what: impl FnOnce(HANDLE) -> Option<T>,
) -> Option<T> {
    unsafe {
        let open = OpenProcess(rights, false, process).ok()?;
        let out = what(open);
        let _ = CloseHandle(open);
        out
    }
}

fn image(open: HANDLE) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let to = PWSTR(path.as_mut_ptr());
    unsafe { QueryFullProcessImageNameW(open, PROCESS_NAME_WIN32, to, &mut len) }.ok()?;
    Some(String::from_utf16_lossy(&path[..len as usize]).into())
}

/// For how many seconds a process has been running.
fn age_of(process: u32) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    with_process(process, PROCESS_QUERY_LIMITED_INFORMATION, |open| {
        unsafe { GetProcessTimes(open, made, ended, kernel, user) }.ok()
    })?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    let now = ticks(unsafe { GetSystemTimeAsFileTime() });
    Some(now.saturating_sub(ticks(times[0])) / 10_000_000)
}

fn path_of(process: u32) -> Option<PathBuf> {
    with_process(process, PROCESS_QUERY_LIMITED_INFORMATION, image)
}

type Ask = unsafe extern "system" fn(HANDLE, u32, *mut usize, u32, *mut u32) -> i32;

fn command_line(process: u32) -> Option<String> {
    const COMMAND_LINE: u32 = 60;
    let ask = helper::function(w!("ntdll.dll"), s!("NtQueryInformationProcess"))?;
    let ask: Ask = unsafe { std::mem::transmute(ask) };
    // Two lengths in bytes, where the text is, and the text itself.
    let mut out = vec![0usize; (16 + 0x1_0000) / size_of::<usize>()];
    with_process(process, PROCESS_QUERY_LIMITED_INFORMATION, |open| {
        let size = size_of_val(&out[..]) as u32;
        let done = unsafe { ask(open, COMMAND_LINE, out.as_mut_ptr(), size, &mut 0) };
        (done >= 0).then_some(())
    })?;
    let (_, units, _) = unsafe { out[2..].align_to::<u16>() };
    let len = out[0] & 0xFFFF;
    Some(String::from_utf16_lossy(units.get(..len / 2)?))
}

/// Ends a process of this program that is there for `is`, and no other that got its number since.
fn end(process: u32, is: Part, program: &Path) {
    if !running(program).contains(&(process, is)) {
        return;
    }
    with_process(process, PROCESS_TERMINATE, |open| {
        unsafe { TerminateProcess(open, 1) }.ok()
    });
}

/// Other processes of this program, by its path, and what they are there for.
fn running(program: &Path) -> Vec<(u32, Part)> {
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
    let what = |p: u32| (p, command_line(p).map_or(Part::Window, |line| part(&line)));
    all.into_iter().filter(other).map(what).collect()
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
/// files are being changed closes only when that is done. Says what still runs if it does not end.
fn close(program: &Path, may_end_menu: impl FnOnce() -> bool) -> Outcome<()> {
    let all = running(program);
    let parts = |of: &[Part]| {
        let mut all = running(program);
        all.retain(|(_, is)| of.contains(is));
        all
    };
    // Found first and closed afterwards: from a window that is gone, Windows does not find the next one.
    let (mut windows, mut last) = (Vec::new(), None);
    while let Ok(window) = unsafe { FindWindowExW(None, last, super::CLASS, PCWSTR::null()) } {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if all.iter().any(|(p, _)| *p == process) {
            windows.push(window);
        }
        last = Some(window);
    }
    for window in windows {
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    waits_for(|| parts(&[Part::Window, Part::Archive]).is_empty());
    match parts(&[Part::Window, Part::Archive]).first() {
        Some((_, Part::Archive)) => return Err(STILL_PACKING.now().into()),
        Some(_) => return Err(STILL_OPEN.now().into()),
        None => (),
    }
    for (process, is) in parts(&[Part::Helper]) {
        end(process, is, program);
    }
    // It ends 10 seconds after its window, unless an entry holds it.
    if !waits_for(|| parts(&[Part::Menu]).is_empty()) {
        if !may_end_menu() {
            return Err(STILL_MENU.now().into());
        }
        for (process, is) in parts(&[Part::Menu]) {
            end(process, is, program);
        }
    }
    match waits_for(|| running(program).is_empty()) {
        true => Ok(()),
        false => Err(STILL_RUNS.now().into()),
    }
}

/// Leaves a note beside the settings, where those about crashes are: what failed, what of ours still runs, and what Win+E
/// leads to. It names no folder of the person and is sent nowhere.
fn note(places: &Places, step: &str, since: Instant, why: &str) {
    let runs = running(&places.program).into_iter().map(|(process, is)| {
        let age = age_of(process).map_or("?".into(), |s| s.to_string());
        format!("{is:?} for {age} s")
    });
    let runs = runs.collect::<Vec<_>>().join(", ");
    let program = places.program.to_string_lossy();
    let registry = in_place::registry();
    let win_e = win_e_leads_to(&registry, &program);
    let known = state(&registry);
    let keys = match (known.keys_off, known.seen) {
        (true, _) => "off in Windows",
        _ if known.on.catch => "caught",
        (_, Some(_)) => "seen to work",
        _ => "not seen to work",
    };
    // Notes are cut where a path begins, and the reason comes after it. These say nothing about the person.
    let mut why = why.to_owned();
    for base in ["LOCALAPPDATA", "APPDATA"] {
        if let Some(path) = std::env::var(base).ok().filter(|p| !p.is_empty()) {
            why = why.replace(&path, &format!("%{base}%"));
        }
    }
    let waited = since.elapsed().as_secs();
    let text = format!("after {waited} s; runs: [{runs}]; win+e: {win_e}, {keys}; {why}");
    store::note_crash("installer", step, &text);
}

/// Ending it could stop an entry of another program halfway, so that needs a yes.
fn may_end_menu() -> bool {
    ask(&Question {
        head: MENU_RUNS.now().into(),
        text: MENU_RUNS_WHY.now().into(),
        yes: Some(END_IT),
        no: common::CANCEL,
        tick: None,
        usual: false,
        icon: Some(TD_WARNING_ICON),
    })
    .0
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
    let settings = store::usual_path();
    if let Some(settings) = &settings {
        store::note_crashes(settings);
    }
    let text = settings.and_then(|p| store::read(&p));
    let session = text.as_deref().map(Session::read).unwrap_or_default();
    words::speak(look::language(session.choices.speaks));
    let look = look::read().with(session.choices.theme, session.choices.accent);
    look::set_windows(look.for_windows());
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
    let since = Instant::now();
    let done = close(&places.program, may_end_menu)
        .and_then(|()| put(&places, &mut registry, &bytes, VERSION));
    if let Err(why) = done {
        note(&places, "installing", since, &why);
        if let Some(program) = waited {
            start_waiting(&program);
        }
        return Err(match there {
            Some(_) => format!("{why}\n\n{}", KEPT.now()),
            None => why,
        });
    }
    let mut notes = vec![IN_MENU.now().to_owned()];
    if let Err(why) = put_in_menu(&places) {
        note(&places, "shortcut", since, &why);
        notes = vec![NOT_IN_MENU.fill(&[&why, &places.program.display()])];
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
    let registry = in_place::registry();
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
    let since = Instant::now();
    let done = close(&places.program, may_end_menu).and_then(|()| hand_over(settings));
    if let Err(why) = &done {
        note(&places, "removing", since, why);
    }
    // Another copy may be the one that waits, and that one stays. Ours is back if it cannot go.
    if let Some(program) = waited
        && (done.is_err() || !is_at(&program, &places.program))
    {
        start_waiting(&program);
    }
    done.map_err(|why| format!("{why}\n\n{}", STAYS.now()))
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
    let places = match Places::usual() {
        Ok(places) => places,
        Err(why) => return tell(NOT_REMOVED.now().into(), why, true),
    };
    let mut registry = in_place::registry();
    let since = Instant::now();
    // The one that started this ends by itself. Since then a window may have been opened again.
    let done = close(&places.program, may_end_menu).and_then(|()| match alone() {
        true => take_away(&places, &mut registry, settings),
        false => Err(ANOTHER.now().into()),
    });
    in_place::tell_windows();
    if let Err(why) = &done {
        note(&places, "removing, last step", since, why);
    }
    match done {
        Err(why) if there(&places.program) == Ok(There::File) => {
            if state(&registry).on.keep && waiting::process().is_none() {
                start_waiting(&places.program);
            }
            tell(
                NOT_REMOVED.now().into(),
                format!("{why}\n\n{}", STAYS.now()),
                true,
            );
        }
        Err(why) => tell(
            PARTLY_REMOVED.now().into(),
            format!("{why}\n\n{}", TO_FINISH.now()),
            true,
        ),
        Ok(()) => {
            let left = there(&places.kept) != Ok(There::Nothing);
            let left = left.then(|| SETTINGS_STAY.with(places.kept.display()));
            tell(REMOVED.now().into(), left.unwrap_or_default(), false);
        }
    }
}

#[cfg(test)]
mod tests;
