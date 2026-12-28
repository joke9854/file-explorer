//! The process that compresses and extracts. Another one of this program, so that it can be stopped at any moment and
//! nothing that is wrong with an archive can harm the window.
//!
//! This is the one place besides `files.rs` that writes files that are meant for the person, and it does so by itself. So:
//! - It only writes in a new, hidden folder that it makes, beside the place where everything goes in the end.
//! - It is told of no other path but that one and what it reads, and gives none of them to what it writes.
//! - `files.rs` moves what is finished to its place, as it moves everything else.
//! - The folder goes again, whatever happens: when the window closes the pipe, this ends and removes it.
//!   If this process itself is ended, another one does it. It only removes a folder with its own mark in it.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FileTimeToLocalFileTime, GetDiskFreeSpaceExW, LocalFileTimeToFileTime,
    SetFileAttributesW,
};
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass,
};
use windows::core::HSTRING;

use super::seven::{self, Seven};
use super::{files, search, store};
use file_explorer::archive::own::{self, Item, Pack};
use file_explorer::archive::take::{Count, Entry, Sink, Take};
use file_explorer::archive::talk::{self, OUT, Order, Say};
use file_explorer::archive::{Fault, Form, Kind, Level, Result, Time, base, form};
use file_explorer::archive::{fits, is_small, kept_free, runs, seven as tell};
use file_explorer::guard;
use file_explorer::listing::{only_online, os_string, wide};

#[cfg(test)]
mod tests;

/// The first word on the command line of this process.
pub const ARCHIVER: &str = "--archiver";

/// The window is told so often how far it is.
const TELLS: Duration = Duration::from_millis(100);
/// While something is written whose size nobody knows, the room is looked at so often.
const LOOKS: Duration = Duration::from_millis(500);
/// The window waits at most so long for a stream to end, before the folder is removed anyway.
const PATIENCE: Duration = Duration::from_secs(5);

static STOP: AtomicBool = AtomicBool::new(false);

/// Says so when the window wants no more, or is gone.
pub fn stopped() -> Result<()> {
    match STOP.load(Relaxed) {
        true => Err(Fault::Stopped),
        false => Ok(()),
    }
}

fn say(what: &Say) {
    if cfg!(test) {
        return;
    }
    static ALONE: Mutex<()> = Mutex::new(());
    let _alone = ALONE.lock();
    // If nobody listens any more, the end of the other pipe says so too.
    let _ = what.send(&mut io::stdout().lock());
}

pub fn run() {
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        // Whoever goes on working does not notice it.
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    std::panic::set_hook(Box::new(|info| {
        let (place, message) = store::about(info);
        say(&Say::Crashed(place, message));
    }));
    let mut from = io::stdin();
    let Ok(order) = Order::receive(&mut from) else {
        return;
    };
    store::crash_for_a_test("archiver");
    let (ended, end) = mpsc::channel::<()>();
    let (over, all_over) = mpsc::channel::<()>();
    let work = PathBuf::from(os_string(order.work()));
    std::thread::spawn(move || {
        let _ = io::copy(&mut from, &mut io::sink());
        STOP.store(true, Relaxed);
        seven::stop();
        let _ = ended.send(());
        // A drive or server that does not answer must not keep what is unfinished for ever.
        if all_over.recv_timeout(PATIENCE).is_err() {
            clean(&work);
            std::process::exit(1);
        }
    });
    if let Order::Clean { work } = &order {
        clean(Path::new(&os_string(work)));
        return;
    }
    let work = Work::new(Path::new(&os_string(order.work())));
    let result = work
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|w| w.does(&order));
    say(&result.unwrap_or_else(Say::Failed));
    let _ = end.recv();
    if let Ok(work) = work {
        work.remove();
    }
    let _ = over.send(());
}

// The working folder --------------------------------------------------------

struct Work {
    path: PathBuf,
    mark: File,
}

/// Paths in the form that has no limit, for everything here.
fn long(path: &Path) -> PathBuf {
    os_string(&search::without_limit(&wide(path.as_os_str()))).into()
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Others keep out of a file that is opened like this.
fn alone() -> OpenOptions {
    let mut how = OpenOptions::new();
    how.read(true).share_mode(0);
    how
}

fn number(folder: &Path) -> String {
    files::number_of(folder).unwrap_or_else(|| "-".into())
}

impl Work {
    fn new(path: &Path) -> Result<Work> {
        let name = name(path);
        if !talk::is_work(&name) || !path.is_absolute() {
            return Err(Fault::Denied);
        }
        let path = long(path);
        fs::create_dir(&path).map_err(own::unwritten)?;
        let made = (|| {
            let hidden = HSTRING::from(path.as_os_str());
            unsafe { SetFileAttributesW(&hidden, FILE_ATTRIBUTE_HIDDEN) }
                .map_err(io::Error::from)?;
            let mut mark = alone()
                .write(true)
                .create_new(true)
                .open(path.join(talk::MARK))?;
            mark.write_all(talk::mark(&name, &number(&path)).as_bytes())?;
            mark.sync_all()?;
            fs::create_dir(path.join(OUT))?;
            Ok(mark)
        })();
        match made {
            Ok(mark) => Ok(Work { path, mark }),
            Err(e) => {
                // Only this has been made so far, and it is only removed if there is nothing else.
                let _ = fs::remove_file(path.join(talk::MARK));
                let _ = fs::remove_dir(&path);
                Err(own::unwritten(e))
            }
        }
    }

    fn remove(self) {
        drop(self.mark);
        remove(&self.path);
    }

    fn does(&self, order: &Order) -> Result<Say> {
        let allowed = |yes: &bool| yes.then(seven::find).flatten();
        match order {
            Order::Pack {
                items,
                kind,
                level,
                name,
                seven,
                ..
            } => self.pack(items, *kind, *level, name, allowed(seven)),
            Order::Unpack {
                archives, seven, ..
            } => self.unpack(archives, allowed(seven)),
            Order::Clean { .. } => Err(Fault::Empty),
        }
    }
}

/// Removes a folder whose mark has been looked at. A program that checks for viruses may still hold something in it.
fn remove(path: &Path) {
    for _ in 0..50 {
        // The mark goes last, so that what is left by a power cut in between is still known.
        let emptied = fs::remove_dir_all(path.join(OUT));
        let emptied = emptied.is_ok() || !path.join(OUT).exists();
        if emptied && (fs::remove_dir_all(path).is_ok() || !path.exists()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Removes what one that crashed has left, if it is certain that it is ours and nobody works in it.
fn clean(path: &Path) {
    let name = name(path);
    let path = long(path);
    let folder = path.symlink_metadata();
    if !talk::is_work(&name) || !folder.is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
        return;
    }
    let mark = path.join(talk::MARK);
    match alone().open(&mark) {
        Ok(mut file) => {
            let mut text = String::new();
            let read = (&mut file).take(4096).read_to_string(&mut text);
            drop(file);
            if read.is_ok() && text == talk::mark(&name, &number(&path)) {
                remove(&path);
            }
        }
        // It ended between making the folder and its mark. This only removes an empty one.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let _ = fs::remove_dir(&path);
        }
        // Another process still works in it, or nobody can tell.
        Err(_) => {}
    }
}

/// How much is free for this person, and how large the drive is.
fn free(at: &Path) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0, 0);
    let at = HSTRING::from(at.as_os_str());
    unsafe { GetDiskFreeSpaceExW(&at, Some(&mut free), Some(&mut all), None) }.ok()?;
    Some((free, all))
}

/// Whether hardly anything is free any more. Where that cannot be found out, writing will fail instead.
fn is_full(at: &Path) -> bool {
    free(at).is_some_and(|(free, all)| free < kept_free(all))
}

// Extracting ----------------------------------------------------------------

/// Writes what comes out of one archive.
struct Disk {
    to: PathBuf,
    open: Option<File>,
    /// What to write beside each file if the archive came from the internet.
    zone: Option<String>,
}

const ZONE: &str = ":Zone.Identifier";

fn beside(path: &Path, more: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(more);
    name.into()
}

/// Whether Windows has marked a file as coming from the internet, and how.
fn zone(archive: &Path) -> Option<String> {
    let mut text = Vec::new();
    let file = File::open(beside(archive, ZONE)).ok()?;
    file.take(4096).read_to_end(&mut text).ok()?;
    let text = String::from_utf8_lossy(&text);
    let mut lines = text.lines().map(str::trim);
    let zone: u8 = lines
        .find_map(|l| l.strip_prefix("ZoneId="))?
        .trim()
        .parse()
        .ok()?;
    // Only the number: where it came from is nobody's business who gets one of the files.
    (3..=4)
        .contains(&zone)
        .then(|| format!("[ZoneTransfer]\r\nZoneId={zone}\r\n"))
}

fn file_time(ticks: u64) -> FILETIME {
    FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    }
}

fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

impl Sink for Disk {
    fn folder(&mut self, path: &str) -> Result<()> {
        fs::create_dir(self.to.join(path)).map_err(own::unwritten)
    }

    fn file(&mut self, path: &str) -> Result<()> {
        let path = self.to.join(path);
        // Never one that is there already.
        let file = File::create_new(&path).map_err(own::unwritten)?;
        if let Some(zone) = &self.zone {
            // Drives that cannot keep it have no such marks at all.
            let _ = fs::write(beside(&path, ZONE), zone);
        }
        self.open = Some(file);
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        match &mut self.open {
            Some(file) => file.write_all(bytes).map_err(own::unwritten),
            None => Ok(()),
        }
    }

    fn end(&mut self, time: Time) -> Result<()> {
        let Some(file) = self.open.take() else {
            return Ok(());
        };
        let world = match time {
            Time::None => return Ok(()),
            Time::World(t) => t,
            Time::Local(t) => {
                let mut world = FILETIME::default();
                let local = file_time(t);
                match unsafe { LocalFileTimeToFileTime(&local, &mut world) } {
                    Ok(()) => ticks(world),
                    Err(_) => return Ok(()),
                }
            }
        };
        // Counted from 1970 in the library, and from 1601 by Windows.
        let from = SystemTime::UNIX_EPOCH - Duration::from_secs(11_644_473_600);
        let since = Duration::new(world / 10_000_000, (world % 10_000_000) as u32 * 100);
        if let Some(time) = from.checked_add(since) {
            let _ = file.set_modified(time);
        }
        Ok(())
    }

    fn room(&mut self, bytes: u64, files: u64) -> Result<()> {
        match free(&self.to) {
            Some((free, all)) if !fits(bytes, files, free, all) => Err(Fault::NoRoom),
            _ => Ok(()),
        }
    }
}

/// Letters as old programs wrote them on a PC with this language.
fn old_letters(bytes: &[u8]) -> String {
    let how = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let mut out = vec![0; bytes.len() * 2];
    let len = unsafe { MultiByteToWideChar(CP_OEMCP, how, bytes, Some(&mut out)) };
    String::from_utf16_lossy(&out[..len.max(0) as usize])
}

/// Tells the window how far it is, but not too often, and hears whether to stop.
struct Teller {
    last: Option<Instant>,
}

impl Teller {
    fn tell(&mut self, done: u64, all: u64) -> Result<()> {
        stopped()?;
        if self.last.is_none_or(|l| l.elapsed() >= TELLS) {
            self.last = Some(Instant::now());
            say(&Say::Going(done, all));
        }
        Ok(())
    }
}

impl Work {
    fn unpack(&self, archives: &[Vec<u16>], seven: Option<Seven>) -> Result<Say> {
        let paths: Vec<PathBuf> = archives.iter().map(|a| os_string(a).into()).collect();
        let sizes: Vec<u64> = paths
            .iter()
            .map(|p| fs::metadata(long(p)).map_or(0, |m| m.len()).max(1))
            .collect();
        let mut teller = Teller { last: None };
        let mut all = Count::default();
        let mut bad = Vec::new();
        for (i, path) in paths.iter().enumerate() {
            let to = self.path.join(OUT).join(i.to_string());
            fs::create_dir(&to).map_err(own::unwritten)?;
            let before: u64 = sizes[..i].iter().sum();
            let sum: u64 = sizes.iter().sum();
            let one = paths.len() == 1;
            // One is as far as its files are. Of several, each counts as much as it is large.
            let mut tell = |done: u64, total: u64| match (one, total) {
                (true, _) | (_, 0) => teller.tell(
                    if one { done } else { before },
                    if one { total } else { sum },
                ),
                _ => {
                    let share = done as f64 / total as f64 * sizes[i] as f64;
                    teller.tell(before + share as u64, sum)
                }
            };
            match unpack_one(path, &to, seven.as_ref(), &mut tell) {
                Ok(count) => all.add(count),
                Err(fault @ (Fault::Stopped | Fault::NoRoom)) => return Err(fault),
                Err(fault) => {
                    // Half of an archive is nothing to hand over.
                    let _ = fs::remove_dir_all(&to);
                    bad.push((i as u32, fault));
                }
            }
        }
        if bad.len() == paths.len()
            && let Some((_, fault)) = bad.first()
            && paths.len() == 1
        {
            return Err(fault.clone());
        }
        bad.into_iter()
            .for_each(|(i, fault)| say(&Say::Bad(i, fault)));
        Ok(Say::Done {
            count: all,
            by_seven: seven.is_some(),
            stored: (0, 0),
        })
    }
}

fn unpack_one(
    archive: &Path,
    to: &Path,
    seven: Option<&Seven>,
    tell: &mut dyn FnMut(u64, u64) -> Result<()>,
) -> Result<Count> {
    let name = name(archive);
    let from = long(archive);
    let open = || File::open(&from).map_err(|_| Fault::Unread(name.clone(), 1));
    let m = fs::metadata(&from).map_err(|_| Fault::Unread(name.clone(), 1))?;
    if only_online(m.file_attributes()) {
        return Err(Fault::Online(name));
    }
    // Whether it can be read at all is said better by Windows than by whoever fails to understand it.
    drop(open()?);
    let mut disk = Disk {
        to: to.to_path_buf(),
        open: None,
        zone: zone(&from),
    };
    let total = std::cell::Cell::new(0);
    let mut told = |done| tell(done, total.get());
    let mut take = Take::new(&mut disk, &mut told);
    let old: own::Letters = &old_letters;
    // What a file is called is only a hint. 7-Zip looks for itself.
    let form = form(&name).map_or(Form::Other, |f| f.0);
    let single = Entry {
        path: base(&name).into(),
        ..Entry::default()
    };
    match (seven, form) {
        (Some(seven), Form::Packed { .. }) => {
            seven.contents(archive, |from| own::untar(from, old, &mut take))?;
        }
        (Some(seven), Form::Single { .. }) => {
            seven.contents(archive, |from| {
                take.cut(from, std::slice::from_ref(&single))
            })?;
        }
        (Some(seven), _) => {
            let all = seven.list(archive)?;
            total.set(take.check(&all)?);
            seven.contents(archive, |from| take.cut(from, &all))?;
        }
        (None, Form::Zip) => own::unzip(open()?, old, &mut take, &mut |n| total.set(n))?,
        (None, Form::Tar) => own::untar(io::BufReader::new(open()?), old, &mut take)?,
        (None, Form::Packed { ours: true }) => {
            let mut from = own::gunzip(open()?);
            own::untar(&mut from, old, &mut take)?;
            // Its checksum comes after everything else.
            io::copy(&mut from, &mut io::sink()).map_err(|_| Fault::Damaged)?;
        }
        (None, Form::Single { ours: true }) => {
            take.cut(&mut own::gunzip(open()?), std::slice::from_ref(&single))?;
        }
        (None, _) => return Err(Fault::NeedsSeven),
    }
    let count = take.count();
    match count.files + count.folders + count.links + count.outside {
        0 => Err(Fault::Empty),
        _ => Ok(count),
    }
}

// Compressing ---------------------------------------------------------------

/// Everything that goes into an archive.
#[derive(Default)]
struct Found {
    items: Vec<Item>,
    /// Where each of them is.
    paths: Vec<PathBuf>,
    bytes: u64,
    links: u64,
}

impl Found {
    /// Adds a file, or a folder with all that is in it. Links are left out and counted. Returns whether there is anything of it.
    fn add(&mut self, path: PathBuf, name: String, own: &Path) -> Result<bool> {
        stopped()?;
        let gone = |_| Fault::Unread(name.clone(), 1);
        let m = path.symlink_metadata().map_err(gone)?;
        if only_online(m.file_attributes()) {
            return Err(Fault::Online(name));
        }
        if m.file_type().is_symlink() {
            self.links += 1;
            return Ok(false);
        }
        let (world, mut local) = (m.last_write_time(), FILETIME::default());
        let known = unsafe { FileTimeToLocalFileTime(&file_time(world), &mut local) }.is_ok();
        let item = Item {
            name: name.clone(),
            folder: m.is_dir(),
            size: if m.is_dir() { 0 } else { m.len() },
            times: (if known { ticks(local) } else { world }, world),
        };
        if m.is_dir() {
            let (mut some, mut left_out) = (false, false);
            for entry in fs::read_dir(&path).map_err(gone)? {
                let entry = entry.map_err(gone)?;
                let path = entry.path();
                if path == own {
                    continue;
                }
                let name = format!("{name}/{}", known_name(&entry.file_name())?);
                match self.add(path, name, own)? {
                    true => some = true,
                    false => left_out = true,
                }
            }
            // It is there by itself only if there is nothing in it. 7-Zip would take along what is behind links.
            if some || left_out {
                return Ok(some);
            }
        }
        self.bytes += item.size;
        self.items.push(item);
        self.paths.push(path);
        Ok(true)
    }
}

/// Names in archives are UTF-8. Windows has a few that cannot be written in it.
fn known_name(name: &OsStr) -> Result<String> {
    let text = name.to_str().map(str::to_owned);
    text.ok_or_else(|| Fault::Name(name.to_string_lossy().into_owned()))
}

impl Work {
    fn pack(
        &self,
        items: &[Vec<u16>],
        kind: Kind,
        level: Level,
        title: &str,
        seven: Option<Seven>,
    ) -> Result<Say> {
        let wanted: Vec<_> = guard::outermost(items)
            .into_iter()
            .map(|i| &items[i])
            .collect();
        let mut found = Found::default();
        // The folders that the items are in, with the numbers of what is from there.
        let mut groups: Vec<(PathBuf, Vec<usize>)> = Vec::new();
        let mut names = HashSet::new();
        for item in wanted {
            let path = PathBuf::from(os_string(item));
            let (Some(name), Some(above)) = (path.file_name(), path.parent()) else {
                return Err(Fault::Empty);
            };
            let name = known_name(name)?;
            if !names.insert(guard::folded(&name.encode_utf16().collect::<Vec<_>>())) {
                return Err(Fault::Twins(name));
            }
            let from = found.items.len();
            found.add(long(&path), name, &self.path)?;
            let new = from..found.items.len();
            match groups.iter_mut().find(|g| g.0 == above) {
                Some(group) => group.1.extend(new),
                None => groups.push((above.to_path_buf(), new.collect())),
            }
        }
        if found.items.is_empty() {
            return Err(Fault::Empty);
        }
        let to = self.path.join(OUT).join(title);
        // How small the others will be, nobody knows before.
        if kind == Kind::Tar
            && let Some((free, all)) = free(&self.path)
            && !fits(found.bytes, found.items.len() as u64, free, all)
        {
            return Err(Fault::NoRoom);
        }
        // From one folder 7-Zip takes the names as they are. For several, or where the path is too long to start a program in,
        // our own way does it if it can.
        let easy = groups.len() == 1 && wide(groups[0].0.as_os_str()).len() < search::LONG;
        let seven = seven.filter(|_| easy || kind == Kind::SevenZip);
        let stored = match &seven {
            Some(seven) => self.pack_by_seven(seven, kind, level, &to, &found, &groups)?,
            None => self.pack_ourselves(kind, level, &to, &found)?,
        };
        let folders = found.items.iter().filter(|i| i.folder).count() as u64;
        Ok(Say::Done {
            count: Count {
                files: found.items.len() as u64 - folders,
                folders,
                links: found.links,
                ..Count::default()
            },
            by_seven: seven.is_some(),
            stored: (stored, found.bytes),
        })
    }

    /// Returns how many bytes were only stored.
    fn pack_ourselves(&self, kind: Kind, level: Level, to: &Path, found: &Found) -> Result<u64> {
        let out = File::create_new(to).map_err(own::unwritten)?;
        let mut teller = Teller { last: None };
        let mut looked = Instant::now();
        let mut told = |done| {
            if looked.elapsed() > LOOKS {
                looked = Instant::now();
                if is_full(&self.path) {
                    return Err(Fault::NoRoom);
                }
            }
            teller.tell(done, found.bytes)
        };
        let mut open = |i: usize| {
            let file = File::open(&found.paths[i]);
            let name = || found.items[i].name.clone();
            let file =
                file.map_err(|_| found.unread().unwrap_or_else(|| Fault::Unread(name(), 1)))?;
            Ok(Box::new(file) as Box<dyn Read>)
        };
        let mut pack = Pack {
            level,
            open: &mut open,
            told: &mut told,
        };
        pack.write(kind, &out, &found.items)?;
        // On a stick, writing can still fail long after.
        out.sync_all().map_err(own::unwritten)?;
        let small = |i: &&Item| kind == Kind::Zip && own::only_stores(level, i);
        Ok(found.items.iter().filter(small).map(|i| i.size).sum())
    }

    /// Returns how many bytes were only stored.
    fn pack_by_seven(
        &self,
        seven: &Seven,
        kind: Kind,
        level: Level,
        to: &Path,
        found: &Found,
        groups: &[(PathBuf, Vec<usize>)],
    ) -> Result<u64> {
        let mut teller = Teller { last: None };
        let mut looked = Instant::now();
        let mut before = 0;
        let mut parts = Vec::new();
        for (folder, all) in groups.iter().filter(|g| !g.1.is_empty()) {
            let asks = kind != Kind::Tar && level != Level::Smallest;
            let of = |&i: &usize| {
                let item = &found.items[i];
                (i, item.size, asks && !item.folder && is_small(&item.name))
            };
            let sizes: Vec<_> = all.iter().map(of).collect();
            // The first archive is there until the second is done.
            let spare = free(&self.path).is_some_and(|(free, all)| {
                let twice = found.bytes.saturating_add(found.bytes / 2);
                free > twice.saturating_add(kept_free(all))
            });
            parts.extend(runs(&sizes, spare).into_iter().map(|part| (folder, part)));
        }
        for (n, (folder, (all, stored))) in parts.iter().enumerate() {
            let list = self.path.join(format!("list{n}.txt"));
            let names: Vec<String> = all
                .iter()
                .map(|&i| found.items[i].name.replace('/', "\\"))
                .collect();
            let text = tell::list_file(names.iter().map(String::as_str));
            fs::write(&list, text).map_err(own::unwritten)?;
            let bytes: u64 = all.iter().map(|&i| found.items[i].size).sum();
            let mut told = |percent: u8| {
                if looked.elapsed() > LOOKS {
                    looked = Instant::now();
                    if is_full(&self.path) {
                        return Err(Fault::NoRoom);
                    }
                }
                teller.tell(before + bytes / 100 * percent as u64, found.bytes)
            };
            let said = tell::pack(kind, level, *stored, &short(&list));
            let (code, complaint) = seven.pack(&said, to, folder, &mut told)?;
            if code != 0 {
                return Err(self.why(code, &complaint, found));
            }
            before += bytes;
        }
        // Whether everything is in there under its own name is looked up, not believed.
        let there = seven.list(to)?;
        let mut there: HashMap<String, bool> = there
            .into_iter()
            .map(|e| (e.path.replace('/', "\\"), e.folder))
            .collect();
        for item in &found.items {
            if there.remove(&item.name.replace('/', "\\")) != Some(item.folder) {
                return Err(Fault::Changed(item.name.clone()));
            }
        }
        let only = parts.iter().filter(|(_, (_, stored))| *stored);
        let sizes = only.flat_map(|(_, (all, _))| all.iter().map(|&i| found.items[i].size));
        Ok(sizes.sum())
    }

    /// Why 7-Zip did not make an archive, or left something out.
    fn why(&self, code: i32, complaint: &str, found: &Found) -> Fault {
        if code == tell::NO_MEMORY {
            return Fault::Memory;
        }
        if is_full(&self.path) {
            return Fault::NoRoom;
        }
        let said = complaint.lines().map(str::trim).filter(|l| !l.is_empty());
        let said = said.take(3).collect::<Vec<_>>().join(" ");
        found.unread().unwrap_or(Fault::Other(match said.as_str() {
            "" => format!("7-Zip: {code}"),
            said => said.into(),
        }))
    }
}

impl Found {
    /// Which of the files cannot be opened. Only asked when something went wrong.
    fn unread(&self) -> Option<Fault> {
        let all = self.items.iter().zip(&self.paths);
        let mut bad = all.filter(|(i, p)| !i.folder && File::open(p).is_err());
        let first = bad.next()?.0.name.clone();
        Some(Fault::Unread(first, 1 + bad.count() as u64))
    }
}

/// The path of the list for 7-Zip, as it is usually written.
fn short(path: &Path) -> String {
    let path = search::with_limit(&wide(path.as_os_str()));
    String::from_utf16_lossy(&path)
}
