//! Questions to the Windows shell. All of these can be slow, so only workers may ask them.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, Interface, PCWSTR, Result};

use super::system::{terminated, text};
use super::{News, Post};
use file_explorer::listing::{self, Facts, Kind, Listing, Location};
use file_explorer::path;
use file_explorer::sidebar::{Drive, DriveKind, Place};
use file_explorer::words;

/// Shell functions need this on every thread that uses them.
pub struct Com(bool);

impl Com {
    pub fn start() -> Com {
        let flags = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
        Com(unsafe { CoInitializeEx(None, flags) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

// Names of types ------------------------------------------------------------

type Types = HashMap<Option<Vec<u16>>, Arc<[u16]>>;

/// Shared by sorting and drawing. Keys are folded extensions; `None` is for folders.
static TYPES: LazyLock<Mutex<Types>> = LazyLock::new(Default::default);
const MOST_TYPES: usize = 2000;

/// What was found out is asked again, since some of it is in our words.
pub fn forget_types() {
    TYPES.lock().unwrap().clear();
}

pub fn known_type(ext: Option<&[u16]>) -> Option<Arc<[u16]>> {
    TYPES
        .lock()
        .unwrap()
        .get(&ext.map(<[u16]>::to_vec))
        .cloned()
}

pub fn type_name(ext: Option<&[u16]>) -> Arc<[u16]> {
    if let Some(known) = known_type(ext) {
        return known;
    }
    let mut info = SHFILEINFOW::default();
    let mut name: Vec<u16> = "x".encode_utf16().collect();
    if let Some(ext) = ext.filter(|e| !e.is_empty()) {
        name.push(b'.' as u16);
        name.extend_from_slice(ext);
    }
    name.push(0);
    unsafe {
        // With these flags only the registry is asked, and the file need not exist.
        SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            if ext.is_some() {
                FILE_ATTRIBUTE_NORMAL
            } else {
                FILE_ATTRIBUTE_DIRECTORY
            },
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        );
    }
    let units = info.szTypeName;
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let found: Arc<[u16]> = if end == 0 {
        plain_type(ext).into()
    } else {
        units[..end].into()
    };
    let mut types = TYPES.lock().unwrap();
    if types.len() >= MOST_TYPES {
        types.clear();
    }
    types.insert(ext.map(<[u16]>::to_vec), found.clone());
    found
}

/// What Windows would answer for a type it does not know.
fn plain_type(ext: Option<&[u16]>) -> Vec<u16> {
    match ext {
        None => words::common::FOLDER.now().encode_utf16().collect(),
        Some(e) => {
            let ext = String::from_utf16_lossy(e).to_uppercase();
            words::common::SOME_FILE
                .with(ext)
                .trim()
                .encode_utf16()
                .collect()
        }
    }
}

/// Asks Windows only so many times: a folder may hold thousands of made-up extensions.
pub fn type_name_for_sorting() -> impl FnMut(Option<&[u16]>) -> Vec<u16> {
    let mut asked = 0;
    move |ext| {
        asked += 1;
        if asked < MOST_TYPES / 2 {
            type_name(ext).to_vec()
        } else {
            plain_type(ext)
        }
    }
}

// Drives and usual folders --------------------------------------------------

fn drive_roots() -> impl Iterator<Item = String> {
    // Asks nothing of the drives, so it never waits for one.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(move |i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
}

/// Whether Windows knows this drive letter now. Does not ask the drive itself.
pub fn drive_exists(letter: char) -> bool {
    drive_roots().any(|root| root.starts_with(letter))
}

/// Whether it is a disk in or at this computer, and not one in the network.
pub fn on_this_pc(letter: char) -> bool {
    let root = terminated(std::ffi::OsStr::new(&format!("{letter}:\\")));
    let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    // DRIVE_REMOVABLE and DRIVE_FIXED.
    matches!(kind, 2 | 3)
}

pub fn drive_items() -> Listing {
    let mut list = Listing::default();
    for root in drive_roots() {
        let name: Vec<u16> = root.encode_utf16().collect();
        list.push(&name, Facts::new(Kind::Drive));
    }
    list
}

/// Sends the drives at once, then what each of them answers, each on its own thread so that
/// a sleeping or unreachable one holds up nothing.
pub fn ask_drives(post: Post) {
    static WAITING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    std::thread::spawn(move || {
        let drives: Vec<Drive> = drive_roots()
            .map(|root| {
                let name = terminated(root.as_ref());
                // The values are DRIVE_REMOVABLE, DRIVE_REMOTE and DRIVE_CDROM.
                let kind = match unsafe { GetDriveTypeW(PCWSTR(name.as_ptr())) } {
                    2 => DriveKind::Removable,
                    4 => DriveKind::Network,
                    5 => DriveKind::Disc,
                    _ => DriveKind::Fixed,
                };
                Drive {
                    root,
                    kind,
                    name: String::new(),
                    space: None,
                }
            })
            .collect();
        post.send(News::Drives(drives.clone()));
        for mut drive in drives {
            // One that still has not answered the last time is not asked again.
            if !WAITING.lock().unwrap().insert(drive.root.clone()) {
                continue;
            }
            let post = post.clone();
            std::thread::spawn(move || {
                let root = terminated(drive.root.as_ref());
                let root = PCWSTR(root.as_ptr());
                let mut name = [0u16; 261];
                let (mut free, mut total) = (0, 0);
                unsafe {
                    if GetVolumeInformationW(root, Some(&mut name), None, None, None, None).is_ok()
                    {
                        drive.name = text(&name);
                    }
                    if GetDiskFreeSpaceExW(root, Some(&mut free), Some(&mut total), None).is_ok() {
                        drive.space = Some((free, total));
                    }
                }
                WAITING.lock().unwrap().remove(&drive.root);
                post.send(News::Drive(drive));
            });
        }
    });
}

pub fn known_folder(id: &GUID, flags: KNOWN_FOLDER_FLAG) -> Option<PathBuf> {
    unsafe {
        let found = SHGetKnownFolderPath(id, flags, None).ok()?;
        let path = PathBuf::from(listing::os_string(found.as_wide()));
        CoTaskMemFree(Some(found.0.cast()));
        Some(path)
    }
}

/// Finds the usual folders. With `known` ones from the last time, only the final answer is sent.
pub fn ask_places(post: Post, known: bool) {
    std::thread::spawn(move || {
        let _com = Com::start();
        let ids = [
            FOLDERID_Profile,
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Pictures,
            FOLDERID_Music,
            FOLDERID_Videos,
        ];
        // First without touching them, because one may be on a drive that is not there.
        let quick = ids.iter().filter(|_| !known).filter_map(|id| {
            let path = known_folder(id, KF_FLAG_DONT_VERIFY)?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            Some(Place { name, path })
        });
        let quick: Vec<Place> = quick.collect();
        if !quick.is_empty() {
            post.send(News::Places(quick));
        }
        // Then only the ones that exist, with their names in the user's language.
        let checked = ids.iter().filter_map(|id| {
            let path = known_folder(id, KF_FLAG_DEFAULT)?;
            let name = display_name(&path)
                .or_else(|| Some(path.file_name()?.to_string_lossy().into_owned()))?;
            Some(Place { name, path })
        });
        post.send(News::Places(checked.collect()));
    });
}

pub fn item(path: &Path) -> Result<IShellItem> {
    let name = terminated(path.as_os_str());
    unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }
}

/// An ID list of the shell, which has to be freed.
pub struct Ids(pub *mut ITEMIDLIST);

impl Drop for Ids {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) };
    }
}

impl Ids {
    pub fn of(path: &Path) -> Option<Ids> {
        let name = terminated(path.as_os_str());
        let mut ids = std::ptr::null_mut();
        let found = unsafe {
            SHParseDisplayName(PCWSTR(name.as_ptr()), None::<&IBindCtx>, &mut ids, 0, None)
        };
        (found.is_ok() && !ids.is_null()).then_some(Ids(ids))
    }

    fn within(&self, folder: &IShellFolder, name: &OsStr) -> Option<Ids> {
        let name = terminated(name);
        let (mut child, mut nothing) = (std::ptr::null_mut(), 0);
        unsafe {
            let name = PCWSTR(name.as_ptr());
            let none = None::<&IBindCtx>;
            let found = folder.ParseDisplayName(
                HWND::default(),
                none,
                name,
                None,
                &mut child,
                &mut nothing,
            );
            found.ok()?;
            let child = Ids(child);
            let all = ILCombine(Some(self.0), Some(child.0));
            (!all.is_null()).then_some(Ids(all))
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        unsafe {
            let size = ILGetSize(Some(self.0)) as usize;
            std::slice::from_raw_parts(self.0.cast::<u8>(), size).to_vec()
        }
    }
}

/// `CLSID_ShellFSFolder`, which is missing in the `windows` crate.
const USUAL: GUID = GUID::from_u128(0xf3364ba0_65b9_11ce_a9ba_00aa004ae837);

/// A folder in which several things are looked up. Looking each up by its whole path takes the shell forty times as long.
pub struct Near {
    path: PathBuf,
    /// `None` when the shell does not find the folder, which is not tried again for everything in it.
    found: Option<(Ids, IShellFolder)>,
}

impl Near {
    /// The folder of this. What was looked up last is used again while it is the same one.
    pub fn of<'a>(last: &'a mut Option<Near>, path: &Path) -> Option<&'a Near> {
        let folder = path.parent()?;
        if last.as_ref().is_none_or(|l| l.path != folder) {
            let found = Ids::of(folder).and_then(|ids| {
                let none = (None::<&IShellFolder>, None::<&IBindCtx>);
                let folder = unsafe { SHBindToObject(none.0, ids.0, none.1) }.ok()?;
                Some((ids, folder))
            });
            *last = Some(Near {
                path: folder.to_path_buf(),
                found,
            });
        }
        last.as_ref()
    }

    pub fn ids(&self, path: &Path) -> Option<Ids> {
        let (ids, folder) = self.found.as_ref()?;
        let name = path.file_name().filter(|n| !n.is_empty())?;
        ids.within(folder, name)
    }

    /// Whether it is a usual folder. The Recycle Bin, fonts and the like are folders of the shell with their own rules.
    pub fn is_usual(&self) -> bool {
        let usual = |folder: &IShellFolder| unsafe {
            folder.cast::<IPersist>()?.GetClassID().map(|c| c == USUAL)
        };
        let folder = self.found.as_ref().map(|f| &f.1);
        folder.is_some_and(|f| usual(f).unwrap_or(false))
    }

    pub fn item(&self, path: &Path) -> Option<IShellItem> {
        unsafe { SHCreateItemFromIDList(self.ids(path)?.0) }.ok()
    }
}

fn display_name(path: &Path) -> Option<String> {
    unsafe {
        let name = item(path).ok()?.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let copy = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        copy.filter(|n| !n.is_empty())
    }
}

// Opening -------------------------------------------------------------------

/// Opens a file in its usual program, or, for a shortcut to a folder, tells where it leads.
pub fn open(path: PathBuf, post: Post, generation: u64) {
    std::thread::spawn(move || {
        let _com = Com::start();
        let ext = path.extension().unwrap_or_default();
        if ext.eq_ignore_ascii_case("lnk")
            && let Some(folder) = shortcut_folder(&path)
        {
            post.send(News::Shortcut(generation, folder));
            return;
        }
        let file = terminated(path.as_os_str());
        let folder = path.parent().map(|p| terminated(p.as_os_str()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpFile: PCWSTR(file.as_ptr()),
            lpDirectory: folder
                .as_ref()
                .map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // Windows tells the user itself when something cannot be opened.
        let _ = unsafe { ShellExecuteExW(&mut info) };
    });
}

/// What only Windows Explorer can show. Started like this it opens a window itself and never asks which program is
/// for folders, so it cannot come back to us.
pub fn leave_to_explorer(name: &str) {
    if let Some(windows) = std::env::var_os("SystemRoot") {
        let explorer = PathBuf::from(windows).join("explorer.exe");
        let _ = std::process::Command::new(explorer).arg(name).spawn();
    }
}

fn shortcut_folder(path: &Path) -> Option<PathBuf> {
    shortcut_target(path).filter(|target| target.is_dir())
}

/// What a shortcut leads to, which may be gone.
pub fn shortcut_target(path: &Path) -> Option<PathBuf> {
    let file = terminated(path.as_os_str());
    let mut target = [0u16; 1024];
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let saved: IPersistFile = link.cast().ok()?;
        // Only reads the shortcut. Windows' own repair of broken ones could change it.
        saved.Load(PCWSTR(file.as_ptr()), STGM_READ).ok()?;
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
    }
    let end = target.iter().position(|&c| c == 0)?;
    (end > 0).then(|| PathBuf::from(listing::os_string(&target[..end])))
}

/// Where a typed path leads, and which item to select there.
pub type Target = std::result::Result<(Location, Option<Vec<u16>>), String>;

pub fn find(typed: Vec<u16>, here: Location, post: Post, ticket: u64) {
    std::thread::spawn(move || {
        let answer = match path::typed(&super::system::expand(&typed), &here) {
            None => Ok((here, None)),
            Some(Location::Folder(p)) => match find_folder(p) {
                Err(why) => path::named(&typed).map_or(Err(why), |place| Ok((place, None))),
                found => found,
            },
            Some(place) => Ok((place, None)),
        };
        post.send(News::Found(ticket, answer));
    });
}

fn find_folder(path: PathBuf) -> Target {
    // Tidies "..", doubled and trailing backslashes.
    let path = std::path::absolute(&path).unwrap_or(path);
    let path: PathBuf = path.components().collect();
    match std::fs::metadata(&path) {
        Ok(m) if m.is_dir() => Ok((Location::Folder(path), None)),
        // A path to a file shows the file in its folder.
        Ok(_) => {
            let name = path.file_name().map(|n| n.encode_wide().collect());
            let folder = path.parent().unwrap_or(&path).to_path_buf();
            Ok((Location::Folder(folder), name))
        }
        Err(e) => Err(super::explain(&e)),
    }
}
