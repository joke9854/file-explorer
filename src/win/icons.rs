//! Loads icons from Windows in the background.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{Interface, PCWSTR};

use super::shell::{self, Com};
use super::system::{attributes, terminated};
use super::{News, Post};
use file_explorer::listing;
use file_explorer::sidebar::DriveKind;

/// What an icon belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Folder,
    /// All files with this folded extension.
    Type(Vec<u16>),
    /// One item with an icon of its own, in the folder opened with this number.
    Own(u64, Vec<u16>),
    Place(PathBuf),
    /// A favourite, if it has an icon of its own.
    Pinned(PathBuf),
    Drive(DriveKind),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Icon {
    pub what: What,
    /// Its size in real pixels, so that it is never scaled on screen, except for the largest.
    pub pixels: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// With the path to ask, if it is about one item.
    Icon(Icon, Option<PathBuf>),
    TypeName(Option<Vec<u16>>),
}

/// Colours are blue, green, red, alpha, already multiplied by alpha.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Default)]
struct Queue {
    /// The next one is at the end.
    wants: Vec<Want>,
    busy: Vec<Want>,
    workers: usize,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

/// A few threads working through what is wanted.
#[derive(Default)]
struct Lane {
    shared: Shared,
    idle: bool,
}

/// Icons of types only need the registry. Icons of items need their drive, which may be slow
/// or gone, so every drive has a lane of its own. The one for types has no name.
pub struct Loader {
    post: Post,
    lanes: HashMap<String, Lane>,
}

/// Threads without work end after this long, and what Windows loaded for them goes with them.
const REST: Duration = Duration::from_secs(20);

impl Loader {
    pub fn new(post: Post) -> Self {
        Loader {
            post,
            lanes: HashMap::new(),
        }
    }

    /// Replaces everything still waiting, so what has scrolled out of sight is never loaded.
    pub fn want(&mut self, wants: Vec<Want>) {
        let mut sorted: HashMap<String, Vec<Want>> = HashMap::new();
        for want in wants.into_iter().rev() {
            sorted.entry(want.lane()).or_default().push(want);
        }
        for (name, lane) in &mut self.lanes {
            lane.want(sorted.remove(name).unwrap_or_default(), &self.post);
        }
        for (name, wants) in sorted {
            self.lanes.entry(name).or_default().want(wants, &self.post);
        }
    }
}

impl Want {
    fn lane(&self) -> String {
        match self {
            Want::Icon(_, Some(path)) => listing::volume(path),
            Want::Icon(_, None) | Want::TypeName(_) => String::new(),
        }
    }
}

impl Lane {
    fn want(&mut self, wants: Vec<Want>, post: &Post) {
        const MOST: usize = 1;
        let idle = wants.is_empty();
        if idle && self.idle {
            return;
        }
        self.idle = idle;
        let (queue, more) = &*self.shared;
        let mut q = queue.lock().unwrap();
        q.wants = wants;
        let Queue { wants, busy, .. } = &mut *q;
        wants.retain(|w| !busy.contains(w));
        more.notify_all();
        while q.workers < MOST.min(q.wants.len() + q.busy.len()) {
            q.workers += 1;
            let (shared, post) = (self.shared.clone(), post.clone());
            std::thread::spawn(move || work(&shared, &post));
        }
    }
}

fn work((queue, more): &(Mutex<Queue>, Condvar), post: &Post) {
    let _com = Com::start();
    loop {
        let want = {
            let mut q = queue.lock().unwrap();
            loop {
                if let Some(w) = q.wants.pop() {
                    q.busy.push(w.clone());
                    break w;
                }
                let (back, rest) = more.wait_timeout(q, REST).unwrap();
                q = back;
                if rest.timed_out() && q.wants.is_empty() {
                    q.workers -= 1;
                    return;
                }
            }
        };
        match &want {
            Want::Icon(icon, path) => {
                let picture = load(icon, path.clone());
                post.send(News::Icon(icon.clone(), picture));
            }
            Want::TypeName(ext) => {
                shell::type_name(ext.as_deref());
                post.send(News::TypeName);
            }
        }
        queue.lock().unwrap().busy.retain(|w| *w != want);
    }
}

fn load(icon: &Icon, path: Option<PathBuf>) -> Option<Picture> {
    let px = icon.pixels;
    match &icon.what {
        What::Drive(kind) => stock(*kind, px),
        What::Type(ext) => {
            let mut name: Vec<u16> = "C:\\x".encode_utf16().collect();
            if !ext.is_empty() {
                name.push(b'.' as u16);
                name.extend_from_slice(ext);
            }
            name.push(0);
            let made_up = unsafe {
                // Describes a file without looking whether it exists.
                let id = SHSimpleIDListFromPath(PCWSTR(name.as_ptr()));
                let item = (!id.is_null()).then(|| SHCreateItemFromIDList::<IShellItem>(id));
                CoTaskMemFree(Some(id as *const c_void));
                item
            };
            made_up
                .and_then(|i| image(&i.ok()?, px))
                .or_else(|| simple(&name, FILE_ATTRIBUTE_NORMAL, true, px))
        }
        // Any folder without settings of its own will do.
        What::Folder => of_path(PathBuf::from(std::env::var_os("SystemRoot")?), px),
        What::Own(..) | What::Place(_) => of_path(path?, px),
        What::Pinned(path) => {
            let name = listing::wide(path.as_os_str());
            let own = listing::has_own_icon(attributes(path)?, &name);
            own.then(|| of_path(path.clone(), px)).flatten()
        }
    }
}

fn of_path(path: PathBuf, px: u32) -> Option<Picture> {
    let item = shell::item(&path).ok()?;
    image(&item, px).or_else(|| {
        let name = terminated(path.as_os_str());
        simple(&name, Default::default(), false, px)
    })
}

/// The best Windows can do at this exact size.
fn image(item: &IShellItem, px: u32) -> Option<Picture> {
    let size = SIZE {
        cx: px as i32,
        cy: px as i32,
    };
    unsafe {
        let source: IShellItemImageFactory = item.cast().ok()?;
        let bitmap = source.GetImage(size, SIIGBF_ICONONLY).ok()?;
        let picture = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        let mut picture = picture?;
        if picture.pixels.iter().skip(3).step_by(4).all(|&a| a == 0) {
            return None;
        }
        for p in picture.pixels.as_chunks_mut::<4>().0 {
            // No colour can be stronger than its alpha; some icons get this wrong and glow.
            let a = p[3];
            p[..3].iter_mut().for_each(|v| *v = (*v).min(a));
        }
        Some(picture)
    }
}

/// The older way, which only knows two sizes.
fn simple(
    name: &[u16],
    attributes: FILE_FLAGS_AND_ATTRIBUTES,
    made_up: bool,
    px: u32,
) -> Option<Picture> {
    let mut info = SHFILEINFOW::default();
    let mut flags = SHGFI_ICON
        | if px <= 16 {
            SHGFI_SMALLICON
        } else {
            SHGFI_LARGEICON
        };
    if made_up {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    unsafe {
        SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        );
    }
    from_icon(info.hIcon)
}

/// Icons for kinds of drives, which do not need the drive to answer.
fn stock(kind: DriveKind, px: u32) -> Option<Picture> {
    let id = match kind {
        DriveKind::Fixed => SIID_DRIVEFIXED,
        DriveKind::Removable => SIID_DRIVEREMOVE,
        DriveKind::Network => SIID_DRIVENET,
        DriveKind::Disc => SIID_DRIVECD,
    };
    // Sizes these icons come in; anything between is scaled down when drawn.
    let source = [16, 20, 24, 32, 48]
        .into_iter()
        .find(|&s| s >= px)
        .unwrap_or(256);
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    let mut icon = HICON::default();
    unsafe {
        SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info).ok()?;
        let _ = SHDefExtractIconW(
            PCWSTR(info.szPath.as_ptr()),
            info.iIcon,
            0,
            Some(&mut icon),
            None,
            source,
        );
    }
    from_icon(icon)
}

/// Takes over the icon.
fn from_icon(icon: HICON) -> Option<Picture> {
    if icon.is_invalid() {
        return None;
    }
    unsafe {
        let mut info = ICONINFO::default();
        let found = GetIconInfo(icon, &mut info);
        let _ = DestroyIcon(icon);
        found.ok()?;
        let colour = pixels(info.hbmColor);
        let mask = pixels(info.hbmMask);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let (mut colour, mask) = (colour?, mask?);
        let no_alpha = colour.pixels.iter().skip(3).step_by(4).all(|&a| a == 0);
        for (c, m) in colour
            .pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.pixels.as_chunks::<4>().0)
        {
            if no_alpha {
                // Old icons say what is see-through in a separate black and white picture.
                c[3] = 255 - m[0];
            }
            let a = c[3] as u32;
            c[..3]
                .iter_mut()
                .for_each(|v| *v = (*v as u32 * a / 255) as u8);
        }
        Some(colour)
    }
}

fn pixels(bitmap: HBITMAP) -> Option<Picture> {
    unsafe {
        let mut shape = BITMAP::default();
        let size = size_of::<BITMAP>() as i32;
        if GetObjectW(bitmap.into(), size, Some((&raw mut shape).cast())) == 0 {
            return None;
        }
        let (w, h) = (shape.bmWidth, shape.bmHeight.abs());
        if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative means from top to bottom.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let screen = GetDC(None);
        let rows = GetDIBits(
            screen,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        (rows == h).then_some(Picture {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }
}
