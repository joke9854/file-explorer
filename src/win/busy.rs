//! "Who is using it?": finds the programs that have a file or folder in use, and shows them in a list (`src/holders.rs`).
//!
//! Windows tells for one file or folder at a time which processes have it open, as their working folder too
//! (`FileProcessIdsUsingFileInformation`). It says nothing about what is inside, so everything in a folder is asked about one by one,
//! on a worker and with an end. Nothing is ended by force: "Close" only asks a window to close, as its cross does.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_FileDescription;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::IShellItem2;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, PWSTR, s, w};

use super::controls::Fresh;
use super::files::Item;
use super::render::Hit;
use super::shell::{self, Com};
use super::{App, News, Post, held, helper, search};
use file_explorer::format::grouped;
use file_explorer::guard;
use file_explorer::holders::{Button, Holders, Key, Part, Row, Words};
use file_explorer::listing::{only_online, os_string, wide};
use file_explorer::words::{busy as texts, common};

pub const TIMER_LOOK_AGAIN: usize = 38;
/// How long a program gets to close before the list is made again, in milliseconds.
const CLOSES: u32 = 1200;
/// How long is looked at what is in folders, and how many paths may wait for it.
const PATIENCE: Duration = Duration::from_secs(4);
const MOST: usize = 50_000;
/// The same after an operation that failed, which the person waits for.
const SHORT: Duration = Duration::from_millis(800);
/// So many are asked about at the same time.
const ASKERS: usize = 4;
/// So many questions may be waiting for a drive that does not answer.
const MOST_LOOKS: usize = 4;
/// Stands for the list in the button of the message. No operation has this number.
pub const WHO: u64 = u64::MAX - 2;

/// A program that has something in use.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: String,
    program: Option<PathBuf>,
    /// Its window, as a number, and the process that this belongs to.
    window: Option<(usize, u32)>,
    /// Whether it is clear which window to close.
    ends: bool,
    of_windows: bool,
    /// What it has in use, and how many more.
    pub uses: PathBuf,
    more: usize,
    /// That is where it was started from.
    runs: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub programs: Vec<Program>,
    looked: usize,
    /// There was more than could be looked at.
    rest: bool,
    /// Windows did not tell about so many.
    untold: usize,
}

// Asking Windows ------------------------------------------------------------

type Query = unsafe extern "system" fn(HANDLE, *mut [usize; 2], *mut c_void, u32, i32) -> i32;

/// From the kit for drivers, and therefore not in the usual lists of functions.
const FILE_PROCESS_IDS: i32 = 47;
const TOO_SHORT: i32 = 0xC0000004_u32 as i32;

fn query() -> Option<Query> {
    static QUERY: OnceLock<Option<Query>> = OnceLock::new();
    *QUERY.get_or_init(|| {
        let found = helper::function(w!("ntdll.dll"), s!("NtQueryInformationFile"))?;
        // This is how Windows describes it.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(found) })
    })
}

fn open(path: &Path, access: u32) -> windows::core::Result<OwnedHandle> {
    let mut name = search::without_limit(&wide(path.as_os_str()));
    name.push(0);
    unsafe {
        let file = CreateFileW(
            PCWSTR(name.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            // Neither follows a link nor fetches a file that is only online.
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL,
            None,
        )?;
        Ok(OwnedHandle::from_raw_handle(file.0))
    }
}

/// The processes that have exactly this open. Nothing if Windows does not tell.
fn holders(path: &Path) -> Option<Vec<u32>> {
    let query = query()?;
    let file = open(path, FILE_READ_ATTRIBUTES.0).ok()?;
    // The number of them, and then each, as large as a pointer.
    let mut told = vec![0_usize; 64];
    loop {
        let (mut status, size) = ([0; 2], size_of_val(&told[..]) as u32);
        let to = told.as_mut_ptr().cast();
        let code = unsafe {
            query(
                HANDLE(file.as_raw_handle()),
                &mut status,
                to,
                size,
                FILE_PROCESS_IDS,
            )
        };
        match code {
            0 => {
                let count = (told[0] as u32 as usize).min(told.len() - 1);
                return Some(told[1..=count].iter().map(|&p| p as u32).collect());
            }
            TOO_SHORT if told.len() < 1 << 16 => told.resize(told.len() * 4, 0),
            _ => return None,
        }
    }
}

/// Everything that is running: the process that started each, and the name of its file.
struct Running(HashMap<u32, (u32, String)>);

impl Running {
    fn now() -> Running {
        let mut all = HashMap::new();
        unsafe {
            let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Running(all);
            };
            let list = OwnedHandle::from_raw_handle(list.0);
            let list = HANDLE(list.as_raw_handle());
            let mut one = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(list, &mut one).is_ok();
            while more {
                let len = one.szExeFile.iter().position(|&c| c == 0);
                let name = String::from_utf16_lossy(&one.szExeFile[..len.unwrap_or_default()]);
                all.insert(one.th32ProcessID, (one.th32ParentProcessID, name));
                more = Process32NextW(list, &mut one).is_ok();
            }
        }
        Running(all)
    }

    /// This process and its helpers. They let go of everything before an operation, so they never are in the way.
    fn is_ours(&self, process: u32) -> bool {
        let own = std::process::id();
        let name = |p| self.0.get(&p).map(|p| &p.1);
        let child = self.0.get(&process).is_some_and(|p| p.0 == own) && name(process) == name(own);
        process == own || child
    }

    /// Who of these is worth a word. Other windows of this Comet watch what they show and make way when Windows asks them to, so
    /// they only count when one is run from here, or keeps the item and nobody else has it.
    fn others(&self, all: Vec<u32>, path: &Path) -> Vec<u32> {
        let own = program_of(std::process::id());
        let comet = |p: &u32| own.is_some() && program_of(*p) == own;
        let all = all.into_iter().filter(|&p| !self.is_ours(p));
        let (comets, others): (Vec<_>, Vec<_>) = all.partition(comet);
        let runs = own.is_some_and(|own| same(&own, path));
        match comets.is_empty() || !runs && (!others.is_empty() || !keeps(path)) {
            true => others,
            false => others.into_iter().chain(comets).collect(),
        }
    }

    /// Who started a process, unless that has ended and another one has its number now.
    fn above(&self, process: u32) -> Option<u32> {
        let above = self.0.get(&process)?.0;
        (began(above)? <= began(process)?).then_some(above)
    }
}

fn process(id: u32) -> Option<OwnedHandle> {
    unsafe {
        let open = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        Some(OwnedHandle::from_raw_handle(open.0))
    }
}

fn began(id: u32) -> Option<u64> {
    let open = process(id)?;
    let [mut began, mut a, mut b, mut c] = [FILETIME::default(); 4];
    let open = HANDLE(open.as_raw_handle());
    unsafe { GetProcessTimes(open, &mut began, &mut a, &mut b, &mut c) }.ok()?;
    Some((began.dwHighDateTime as u64) << 32 | began.dwLowDateTime as u64)
}

fn program_of(id: u32) -> Option<PathBuf> {
    let open = process(id)?;
    let mut path = vec![0; 32768];
    let mut len = path.len() as u32;
    let to = PWSTR(path.as_mut_ptr());
    let open = HANDLE(open.as_raw_handle());
    unsafe { QueryFullProcessImageNameW(open, PROCESS_NAME_WIN32, to, &mut len) }.ok()?;
    Some(os_string(&path[..len as usize]).into())
}

/// What the program calls itself, as in the Task Manager.
fn described(program: &Path) -> Option<String> {
    unsafe {
        let item: IShellItem2 = shell::item(program).ok()?.cast().ok()?;
        let text = item.GetString(&PKEY_FileDescription).ok()?;
        let said = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        let said = said.trim();
        (!said.is_empty()).then(|| said.to_owned())
    }
}

/// The windows that the person can go to, the last used first, with their process and title.
fn windows() -> Vec<(HWND, u32, String)> {
    unsafe extern "system" fn each(hwnd: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let all = &mut *(to.0 as *mut Vec<(HWND, u32, String)>);
            let mut cloaked = 0_u32;
            let size = size_of_val(&cloaked) as u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size);
            let tool = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            let mut title = [0; 512];
            // This asks Windows and not the program, which may not answer.
            let len = InternalGetWindowText(hwnd, &mut title) as usize;
            if IsWindowVisible(hwnd).as_bool() && cloaked == 0 && !tool && !owned && len > 0 {
                let mut process = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut process));
                all.push((hwnd, process, String::from_utf16_lossy(&title[..len])));
            }
        }
        true.into()
    }
    let mut all = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut all) as isize)) };
    all
}

fn windows_folder() -> PathBuf {
    std::env::var_os("SystemRoot").map_or(r"C:\Windows".into(), PathBuf::from)
}

/// Whether a process belongs to Windows: a service, the system itself or its desktop.
fn of_windows(id: u32, program: Option<&Path>) -> bool {
    let mut session = 0;
    let known = unsafe { ProcessIdToSessionId(id, &mut session) }.is_ok();
    let desktop = windows_folder().join("explorer.exe");
    let is_desktop = |p: &Path| p.as_os_str().eq_ignore_ascii_case(&desktop);
    id <= 4 || known && session == 0 || program.is_some_and(is_desktop)
}

/// Whether two paths are the same for Windows.
fn same(a: &Path, b: &Path) -> bool {
    let fold = |p: &Path| guard::folded(&search::with_limit(&wide(p.as_os_str())));
    fold(a) == fold(b)
}

// Looking -------------------------------------------------------------------

/// In which order what is in a folder gets its turn: folders, then what is most often in use, then the rest.
fn turn(path: &Path, folder: bool) -> usize {
    const LIKELY: [&str; 12] = [
        "exe", "dll", "com", "scr", "ocx", "sys", "db", "sqlite", "sqlite3", "mdb", "accdb", "pst",
    ];
    let ending = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let likely = LIKELY.iter().any(|l| ending.eq_ignore_ascii_case(l));
    if folder { 0 } else { 2 - usize::from(likely) }
}

/// Goes through the items and what is in them, the likely ones first, until `until` or as long as somebody wants to know.
/// `each` gets what was asked about, with the processes, and says whether to go on.
fn walk(
    items: &[PathBuf],
    until: Instant,
    wanted: &dyn Fn() -> bool,
    each: &mut dyn FnMut(&Path, Option<Vec<u32>>) -> bool,
) -> (usize, bool) {
    // By turn. What was asked about comes before everything else.
    let mut waiting: [VecDeque<PathBuf>; 3] = Default::default();
    waiting[0].extend(items.iter().cloned());
    let (mut looked, mut rest) = (0, false);
    while waiting.iter().any(|w| !w.is_empty()) {
        if Instant::now() > until || !wanted() {
            return (looked, true);
        }
        let mut some = Vec::new();
        for turn in &mut waiting {
            some.extend(turn.drain(..turn.len().min(64 - some.len())));
        }
        let part = some.len().div_ceil(ASKERS);
        // Whether it is a folder to look into is found out beside it.
        let told = |path: &PathBuf| {
            let goes_in = path
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !m.is_symlink() && !only_online(m.file_attributes()));
            (holders(path), goes_in)
        };
        let answers: Vec<_> = std::thread::scope(|all| {
            let parts = some.chunks(part);
            let asked: Vec<_> = parts
                .map(|part| all.spawn(move || part.iter().map(told).collect::<Vec<_>>()))
                .collect();
            let answers = asked.into_iter().flat_map(|a| a.join().unwrap_or_default());
            answers.collect()
        });
        for (path, (answer, goes_in)) in some.iter().zip(answers) {
            looked += 1;
            if !each(path, answer) {
                return (looked, rest);
            }
            if !goes_in {
                continue;
            }
            for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                let path = entry.path();
                let waiting =
                    &mut waiting[turn(&path, entry.file_type().is_ok_and(|t| t.is_dir()))];
                match waiting.len() < MOST {
                    true => waiting.push_back(path),
                    false => rest = true,
                }
            }
        }
    }
    (looked, rest)
}

/// Who has these in use. Only for a worker.
fn look(items: &[PathBuf], until: Instant, wanted: &dyn Fn() -> bool) -> Found {
    let _com = Com::start();
    let running = Running::now();
    let mut found = Found::default();
    // By process, in the order in which they were found.
    let mut uses: Vec<(u32, PathBuf, usize)> = Vec::new();
    let mut untold = 0;
    (found.looked, found.rest) = walk(items, until, wanted, &mut |path, told| {
        match told {
            None => untold += 1,
            Some(all) => {
                let all: HashSet<u32> = all.into_iter().collect();
                for process in running.others(all.into_iter().collect(), path) {
                    match uses.iter_mut().find(|u| u.0 == process) {
                        Some(known) => known.2 += 1,
                        None => uses.push((process, path.to_path_buf(), 0)),
                    }
                }
            }
        }
        true
    });
    found.untold = untold;
    if !wanted() {
        return found;
    }
    let windows = windows();
    for (process, uses, more) in uses {
        let one = program(process, uses, more, &running, &windows);
        // Many programs are several processes, which mean one thing for the person.
        let same = |p: &&mut Program| {
            p.program.is_some() && p.program == one.program && p.window == one.window
        };
        match found.programs.iter_mut().find(same) {
            Some(known) => {
                let other = usize::from(known.uses != one.uses);
                known.more = known.more.max(one.more) + other;
            }
            None => found.programs.push(one),
        }
    }
    // Those about which something can be done come first.
    found
        .programs
        .sort_by_key(|p| (p.of_windows, p.window.is_none()));
    found
}

fn program(
    process: u32,
    uses: PathBuf,
    more: usize,
    running: &Running,
    windows: &[(HWND, u32, String)],
) -> Program {
    let program = program_of(process);
    let name = program.as_deref().and_then(described);
    let name = name.or_else(|| {
        let file = running.0.get(&process).map(|p| p.1.clone());
        file.filter(|n| !n.is_empty())
    });
    let of_windows = of_windows(process, program.as_deref());
    let (mut window, mut ends) = (None, false);
    if !of_windows {
        // Programs in a terminal, and parts of larger programs, are in the window of the one that started them.
        let (mut at, mut own) = (Some(process), true);
        for _ in 0..4 {
            let Some(id) = at else { break };
            let file = program_of(id);
            if super::busy::of_windows(id, file.as_deref()) {
                break;
            }
            own &= file == program;
            let of: Vec<_> = windows.iter().filter(|w| w.1 == id).collect();
            if !of.is_empty() {
                let stem = uses.file_stem().unwrap_or_default().to_string_lossy();
                let stem = stem.to_lowercase();
                let about = |w: &&&(HWND, u32, String)| {
                    !stem.is_empty() && w.2.to_lowercase().contains(&stem)
                };
                let named = of.iter().find(about);
                // With several windows, the wrong one must not be closed.
                ends = own && (of.len() == 1 || named.is_some());
                let chosen = named.unwrap_or(&of[0]);
                window = Some((chosen.0.0 as usize, id));
                break;
            }
            at = running.above(id);
        }
    }
    Program {
        name: name.unwrap_or_else(|| texts::UNKNOWN.with(process)),
        runs: program.as_deref().is_some_and(|p| same(p, &uses)),
        program,
        window,
        ends,
        of_windows,
        uses,
        more,
    }
}

/// Whether someone keeps this from being moved or deleted. Opening it with this right does nothing to it, but is refused then.
fn keeps(path: &Path) -> bool {
    let busy = ERROR_SHARING_VIOLATION.to_hresult();
    open(path, DELETE.0).is_err_and(|e| e.code() == busy)
}

/// After something failed: the program that is in the way, if there is one, with what it has in use.
pub fn in_the_way(items: &[PathBuf]) -> Option<(String, PathBuf)> {
    let _com = Com::start();
    let (running, mut found) = (Running::now(), None);
    let until = Instant::now() + SHORT;
    walk(items, until, &|| true, &mut |path, told| {
        let all = told.unwrap_or_default();
        let others = running.others(all, path);
        if others.is_empty() {
            return true;
        }
        // Some only look on and are in nobody's way, and a program can be opened but not deleted while it runs.
        let in_way = keeps(path);
        let in_way = |&p: &u32| in_way || program_of(p).is_some_and(|f| same(&f, path));
        found = others
            .into_iter()
            .find(in_way)
            .map(|p| (p, path.to_path_buf()));
        found.is_none()
    });
    let (process, path) = found?;
    Some((program(process, path.clone(), 0, &running, &[]).name, path))
}

// In the window -------------------------------------------------------------

/// The list on screen.
pub struct Open {
    pub list: Holders,
    items: Vec<PathBuf>,
    programs: Vec<Program>,
    ticket: u64,
    /// Gone as soon as nobody waits for the answer any more.
    wanted: Arc<()>,
}

#[derive(Default)]
pub struct Busy {
    pub open: Option<Open>,
    ticket: u64,
    /// Every worker that is looking has one that points here.
    looks: Arc<()>,
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn row(p: &Program) -> Row {
    let name = name_of(&p.uses);
    let uses = match p.more {
        _ if p.runs => texts::RUNS.with(name),
        0 => texts::USES.with(name),
        1 => texts::USES_TWO.with(name),
        n => texts::USES_MORE.fill(&[&name, &grouped(n)]),
    };
    let says = match p.window {
        _ if p.of_windows => texts::OF_WINDOWS.now(),
        None => texts::NO_WINDOW.now(),
        Some(_) => "",
    };
    Row {
        name: p.name.clone(),
        uses,
        says: says.into(),
        go: p.window.is_some(),
        end: p.window.is_some() && p.ends,
    }
}

fn notes(found: &Found, items: usize) -> Vec<String> {
    let mut notes = Vec::new();
    let all_untold = found.untold > 0 && found.untold == found.looked;
    if all_untold {
        return vec![texts::NOT_TOLD_HERE.now().into()];
    }
    if found.programs.is_empty() {
        let text = match (found.rest || found.untold > 0, items) {
            (true, _) => texts::NOBODY_SEEN,
            (_, 1) => texts::NOBODY,
            _ => texts::NOBODY_MANY,
        };
        notes.push(text.now().into());
    }
    if found.rest {
        notes.push(texts::NOT_ALL.with(grouped(found.looked)));
    }
    if found.untold > 0 {
        notes.push(texts::NOT_TOLD.with(grouped(found.untold)));
    }
    notes
}

impl App {
    /// Opens the list for these and looks.
    pub fn who_uses(&mut self, items: Vec<PathBuf>) {
        let Some(first) = items.first() else { return };
        let title = match items.len() {
            1 => texts::TITLE.with(name_of(first)),
            n => texts::TITLE_MANY.with(grouped(n)),
        };
        let words = Words {
            go: texts::GO.now().into(),
            end: texts::END.now().into(),
            done: common::OK.now().into(),
            again: texts::AGAIN.now().into(),
        };
        self.hide_tip();
        self.close_menu();
        self.stop_asking();
        self.notice_ends();
        self.busy.open = Some(Open {
            list: Holders::new(title, words),
            items,
            programs: Vec::new(),
            ticket: 0,
            wanted: Arc::new(()),
        });
        self.set_hover(None);
        self.appears(Fresh::Question);
        self.look_who();
    }

    /// Looks again. What is in the list stays until the answer comes.
    pub fn look_who(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_LOOK_AGAIN) };
        let Some(open) = &mut self.busy.open else {
            return;
        };
        // One before it that is still going on is no longer wanted.
        open.wanted = Arc::new(());
        open.list.looking = true;
        if open.programs.is_empty() {
            open.list.notes = vec![texts::LOOKING.now().into()];
        }
        open.list.renewed();
        if Arc::weak_count(&self.busy.looks) >= MOST_LOOKS {
            // Those before have only to notice that nobody waits for them.
            unsafe { SetTimer(Some(self.hwnd), TIMER_LOOK_AGAIN, 200, None) };
            return self.redraw();
        }
        self.busy.ticket += 1;
        open.ticket = self.busy.ticket;
        let (items, ticket) = (open.items.clone(), open.ticket);
        let (wanted, counted) = (
            Arc::downgrade(&open.wanted),
            Arc::downgrade(&self.busy.looks),
        );
        let post: Post = self.post.clone();
        std::thread::spawn(move || {
            let _counted = counted;
            let until = Instant::now() + PATIENCE;
            let found = look(&items, until, &|| wanted.strong_count() > 0);
            post.send(News::Users(ticket, found));
        });
        self.redraw();
    }

    pub fn users_came(&mut self, ticket: u64, found: Found) {
        let Some(open) = self.busy.open.as_mut().filter(|o| o.ticket == ticket) else {
            return;
        };
        // The keys stay with the same program.
        let at = match open.list.focus {
            Button::Go(i) | Button::End(i) => open.programs.get(i).map(|p| (i, p.window)),
            _ => None,
        };
        open.list.notes = notes(&found, open.items.len());
        open.list.rows = found.programs.iter().map(row).collect();
        open.programs = found.programs;
        open.list.looking = false;
        if let Some((i, window)) = at
            && open.programs.get(i).is_none_or(|p| p.window != window)
        {
            open.list.focus = Button::Done;
        }
        open.list.renewed();
        self.redraw();
    }

    pub fn busy_ends(&mut self) {
        if self.busy.open.is_some() {
            self.goes(Fresh::Question);
            self.busy.open = None;
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_LOOK_AGAIN) };
            self.redraw();
        }
    }

    pub fn busy_pressed(&mut self, button: Button) {
        let Some(open) = &mut self.busy.open else {
            return;
        };
        match button {
            Button::Done => self.busy_ends(),
            Button::Again => self.look_who(),
            Button::Go(i) | Button::End(i) => {
                let Some(p) = open.programs.get(i) else {
                    return;
                };
                let Some((window, process)) = p.window else {
                    return;
                };
                let window = HWND(window as *mut _);
                // Another window could have got its number by now.
                let mut now = 0;
                unsafe { GetWindowThreadProcessId(window, Some(&mut now)) };
                let Some(row) = open.list.rows.get_mut(i) else {
                    return;
                };
                if now != process {
                    row.says = texts::GONE.now().into();
                    (row.go, row.end) = (false, false);
                    open.list.renewed();
                    return self.redraw();
                }
                if let Button::Go(_) = button {
                    unsafe {
                        if IsIconic(window).as_bool() {
                            let _ = ShowWindowAsync(window, SW_RESTORE);
                        }
                        let _ = SetForegroundWindow(window);
                    }
                    return self.busy_ends();
                }
                // What the cross of a window sends.
                let asked =
                    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok();
                row.says = match asked {
                    true => texts::ASKED.now().into(),
                    // It runs with more rights.
                    false => texts::REFUSED.now().into(),
                };
                row.end = false;
                open.list.renewed();
                if asked {
                    unsafe { SetTimer(Some(self.hwnd), TIMER_LOOK_AGAIN, CLOSES, None) };
                }
                self.redraw();
            }
        }
    }

    /// Takes what is typed and pressed while there is the list. `None` leaves it to the rest of the window.
    pub fn busy_input(&mut self, msg: u32, wp: WPARAM) -> Option<LRESULT> {
        let open = self.busy.open.as_mut()?;
        let key = VIRTUAL_KEY(wp.0 as u16);
        match msg {
            WM_KEYDOWN => {
                let key = match key {
                    VK_ESCAPE => Key::Escape,
                    VK_RETURN | VK_SPACE if self.repeated => return Some(LRESULT(0)),
                    VK_RETURN | VK_SPACE => Key::Press,
                    VK_TAB if held(VK_SHIFT) => Key::Before,
                    VK_TAB | VK_RIGHT => Key::Next,
                    VK_LEFT => Key::Before,
                    VK_UP => Key::Up,
                    VK_DOWN => Key::Down,
                    _ => return Some(LRESULT(0)),
                };
                let pressed = open.list.key(key);
                self.controls.keys = true;
                if let Some(button) = pressed {
                    self.busy_pressed(button);
                }
                self.redraw();
            }
            WM_MOUSEWHEEL => {
                open.list.scroll((wp.0 >> 16) as i16 <= 0);
                self.redraw();
            }
            // Closing the window and its menu are for Windows.
            WM_SYSKEYDOWN if matches!(key, VK_F4 | VK_SPACE | VK_MENU) => return None,
            WM_SYSKEYDOWN | WM_CHAR | WM_CONTEXTMENU => {}
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP
            | WM_XBUTTONDOWN | WM_XBUTTONUP => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// What of the list is at a place. Everything beside it does nothing.
    pub fn hit_busy(&self, x: f32, y: f32) -> Option<Hit> {
        let open = self.busy.open.as_ref()?;
        Some(Hit::Busy(open.list.hit(x, y)))
    }

    pub fn busy_click(&mut self, part: Part) {
        if let Part::Button(button) = part {
            if let Some(open) = &mut self.busy.open {
                open.list.focus = button;
            }
            self.busy_pressed(button);
        }
    }

    /// Finds the places of everything in the list, before it is drawn.
    pub fn arrange_busy(&mut self) {
        let size = self.frame();
        if let (Some(open), Some(r)) = (&mut self.busy.open, &self.renderer) {
            r.arrange_busy(&mut open.list, (size.width, size.height));
        }
    }

    /// The pictures of the programs in the list, by their files.
    pub fn busy_icons(&self) -> Vec<Option<PathBuf>> {
        let programs = self.busy.open.as_ref().map(|o| &o.programs[..]);
        let programs = programs.unwrap_or_default().iter();
        programs.map(|p| p.program.clone()).collect()
    }
}

/// The paths of items.
pub fn paths(items: &[Item]) -> Vec<PathBuf> {
    items.iter().map(|i| i.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;
    use std::process::{Child, Command, Stdio};
    use std::slice::from_ref;

    struct Room(PathBuf, Vec<Child>);

    impl Room {
        fn new(name: &str) -> Room {
            let name = format!("file-explorer-busy-{}-{name}", std::process::id());
            let root = std::env::temp_dir().join(name);
            fs::create_dir(&root).unwrap();
            Room(root, Vec::new())
        }

        fn folder(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(&path).unwrap();
            path
        }

        /// Another program that stays in this folder until the end.
        fn works_in(&mut self, program: &Path, folder: &Path) {
            let mut start = Command::new(program);
            start.arg("/k").current_dir(folder);
            let quiet = start.stdin(Stdio::piped()).stdout(Stdio::null());
            self.1.push(quiet.spawn().unwrap());
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            for child in &mut self.1 {
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn cmd() -> PathBuf {
        windows_folder().join(r"System32\cmd.exe")
    }

    fn who(items: &[PathBuf]) -> Found {
        look(items, Instant::now() + Duration::from_secs(20), &|| true)
    }

    /// Wine cannot say it.
    fn told(path: &Path) -> bool {
        let told = holders(path).is_some();
        assert!(told || std::env::var_os("GITHUB_ACTIONS").is_none());
        told
    }

    #[test]
    fn a_program_in_a_folder_is_named_from_above_as_well() {
        let mut room = Room::new("folder");
        let inside = room.folder(r"outer\inside");
        let beside = room.folder("beside");
        room.works_in(&cmd(), &inside);
        if !told(&inside) {
            return;
        }
        let outer = room.0.join("outer");
        for items in [[inside.clone()], [outer.clone()]] {
            let found = who(&items);
            assert_eq!(found.programs.len(), 1, "{found:?}");
            let one = &found.programs[0];
            assert!(one.program.as_deref().is_some_and(|p| same(p, &cmd())));
            assert!(same(&one.uses, &inside) && !one.of_windows && !one.runs);
            assert!(!found.rest && found.untold == 0);
            let (name, path) = in_the_way(&items).unwrap();
            assert!(!name.is_empty() && same(&path, &inside));
        }
        assert!(who(from_ref(&beside)).programs.is_empty());
        assert!(in_the_way(from_ref(&beside)).is_none());
        // Both at once, and nobody wants to know any more.
        assert_eq!(who(&[beside, outer.clone()]).programs.len(), 1);
        assert!(
            look(&[outer], Instant::now(), &|| false)
                .programs
                .is_empty()
        );
    }

    #[test]
    fn a_program_that_runs_from_a_folder_is_in_the_way() {
        let mut room = Room::new("runs");
        let folder = room.folder("here");
        let copy = folder.join("mine.exe");
        fs::copy(cmd(), &copy).unwrap();
        room.works_in(&copy, &windows_folder());
        if !told(&copy) {
            return;
        }
        let found = who(from_ref(&folder));
        assert!(
            found.programs.len() == 1 && found.programs[0].runs,
            "{found:?}"
        );
        assert!(row(&found.programs[0]).uses.contains("mine.exe"));
        assert!(same(&in_the_way(&[folder]).unwrap().1, &copy));
    }

    #[test]
    fn what_we_have_open_ourselves_is_left_out() {
        let room = Room::new("ours");
        let path = room.folder("a").join("open.txt");
        fs::write(&path, "x").unwrap();
        if !told(&path) {
            return;
        }
        let mut how = fs::File::options();
        let open = how.read(true).share_mode(0).open(&path).unwrap();
        assert!(holders(&path).is_some_and(|all| all.contains(&std::process::id())));
        let found = who(from_ref(&room.0));
        assert!(found.programs.is_empty(), "{found:?}");
        assert!(in_the_way(from_ref(&room.0)).is_none());
        drop(open);
    }

    #[test]
    fn folders_and_programs_get_their_turn_first() {
        let turn = |name: &str, folder| super::turn(Path::new(name), folder);
        assert_eq!([turn("a.exe", true), turn("b", true)], [0, 0]);
        assert_eq!([turn("a.EXE", false), turn("b.db", false)], [1, 1]);
        assert_eq!([turn("a.txt", false), turn("dll", false)], [2, 2]);
        let room = Room::new("turns");
        for i in 0..200 {
            fs::write(room.0.join(format!("{i}.txt")), "x").unwrap();
        }
        fs::write(room.folder("z").join("z.dll"), "x").unwrap();
        let mut seen = Vec::new();
        let until = Instant::now() + Duration::from_secs(20);
        walk(from_ref(&room.0), until, &|| true, &mut |path, _| {
            seen.push(path.to_path_buf());
            true
        });
        let at = seen.iter().position(|p| p.ends_with("z.dll")).unwrap();
        assert!(seen.len() == 203 && at < 70, "{at} of {}", seen.len());
    }

    #[test]
    fn a_large_folder_has_an_end() {
        let room = Room::new("many");
        let folder = room.folder("many");
        for i in 0..3000 {
            fs::write(folder.join(format!("{i}.txt")), "x").unwrap();
        }
        if !told(&folder) {
            return;
        }
        let since = Instant::now();
        let all = look(from_ref(&folder), since + Duration::from_secs(60), &|| true);
        println!("3,000 files: {:?}", since.elapsed());
        assert!(
            all.looked == 3001 && !all.rest && all.untold == 0,
            "{all:?}"
        );
        let some = look(
            &[folder],
            Instant::now() + Duration::from_millis(50),
            &|| true,
        );
        assert!(some.rest && some.looked < 3001);
        assert!(notes(&some, 1).len() == 2);
    }

    #[test]
    fn windows_itself_and_its_desktop_are_only_named() {
        assert!(of_windows(4, None));
        assert!(of_windows(0, Some(&windows_folder().join("EXPLORER.exe"))));
        assert!(
            !of_windows(std::process::id(), Some(&cmd()))
                || std::env::var_os("GITHUB_ACTIONS").is_some()
        );
    }
}
