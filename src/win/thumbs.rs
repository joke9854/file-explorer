//! Thumbnails from Windows' own cache, which is shared with File Explorer. What is not in there yet
//! is made in another process, so a damaged file cannot harm this one. Only workers may ask.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::*;
use windows::core::{PCWSTR, PWSTR, w};

use super::icons::{self, Picture};
use super::shell;
use super::system::attributes;
use file_explorer::{listing, picture};

/// One thumbnail: the number of the opened folder, and the name of the item in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Thumb {
    pub folder: u64,
    pub name: Vec<u16>,
}

/// What a thumbnail was made from. When this is different, it has to be made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub modified: u64,
    pub size: u64,
    /// The largest width and height in real pixels.
    pub room: (u32, u32),
}

/// Which types have thumbnails, by folded extension.
static TYPES: LazyLock<Mutex<HashMap<Vec<u16>, bool>>> = LazyLock::new(Default::default);
const MOST_TYPES: usize = 2000;

pub fn known_type(ext: &[u16]) -> Option<bool> {
    TYPES.lock().unwrap().get(ext).copied()
}

/// Finds out whether some program makes thumbnails for this type. Only reads the registry, so that
/// files of other types are never opened in vain.
pub fn find_type(ext: &[u16]) {
    // The two kinds of thumbnail makers: IThumbnailProvider and the older IExtractImage.
    let makers = [
        w!("{E357FCCD-A995-4576-B01F-234630154E96}"),
        w!("{BB2E617C-0920-11D1-9A0B-00C04FC2D6C1}"),
    ];
    let dotted: Vec<u16> = [b'.' as u16]
        .iter()
        .chain(ext)
        .chain(&[0])
        .copied()
        .collect();
    let found = makers.iter().any(|maker| {
        let mut answer = [0u16; 64];
        let mut length = answer.len() as u32;
        let result = unsafe {
            AssocQueryStringW(
                ASSOCF_NOTRUNCATE,
                ASSOCSTR_SHELLEXTENSION,
                PCWSTR(dotted.as_ptr()),
                *maker,
                Some(PWSTR(answer.as_mut_ptr())),
                &mut length,
            )
        };
        result.is_ok() && answer[0] != 0
    });
    let mut types = TYPES.lock().unwrap();
    if types.len() >= MOST_TYPES {
        types.clear();
    }
    types.insert(ext.to_vec(), found);
}

/// Windows keeps thumbnails of 48, 96, 256, 768 and more pixels, and gives the next larger one it has.
/// Those below 256 were made small already, so making them a little smaller again blurs them.
/// Larger ones than 768 would only be needed for the largest tiles at more than 300%.
const LEAST: u32 = 256;
const MOST: u32 = 768;
/// What lists of Windows itself ask for.
const SMALL: u32 = 96;

/// What came of asking for a thumbnail.
pub enum Found {
    Picture(Picture),
    /// Windows has none yet, and it can be made.
    Missing,
    /// There is none.
    Never,
}

/// Windows' cache, opened when it is needed first. Every worker has its own.
#[derive(Default)]
pub struct Source(Option<IThumbnailCache>);

impl Source {
    /// Asks for the thumbnail of a file. Without `make` it only looks for what Windows has.
    pub fn load(&mut self, path: &Path, room: (u32, u32), make: bool) -> Found {
        let Some(attributes) = attributes(path) else {
            return Found::Never;
        };
        // Asked now, since a file may have moved online after the folder was read. Making a
        // thumbnail reads the file, which would download it.
        let online = listing::only_online(attributes);
        match self.find(path, room, online, make && !online) {
            Some(picture) => Found::Picture(picture),
            None if make || online => Found::Never,
            None => Found::Missing,
        }
    }

    fn find(&mut self, path: &Path, room: (u32, u32), online: bool, make: bool) -> Option<Picture> {
        let how = if make { WTS_EXTRACT } else { WTS_INCACHEONLY };
        // Of a file that is only online, Windows may have nothing but a smaller one, which is
        // still better than an icon.
        let size = room.0.max(room.1).clamp(LEAST, MOST);
        let sizes = [size, LEAST, SMALL];
        let sizes = if online { &sizes[..] } else { &sizes[..1] };
        let item = shell::item(path).ok()?;
        if self.0.is_none() {
            let new = unsafe { CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER) };
            self.0 = new.ok();
        }
        let cache = self.0.as_ref()?;
        let (mut found, see_through) = unsafe {
            let get = |&size: &u32| {
                let mut shared: Option<ISharedBitmap> = None;
                let mut flags = WTS_CACHEFLAGS::default();
                cache
                    .GetThumbnail(&item, size, how, Some(&mut shared), Some(&mut flags), None)
                    .ok()?;
                // A smaller one than asked for would be blurred, and a better one can be made.
                let poor = flags.contains(WTS_LOWQUALITY) && !make && !online;
                shared.filter(|_| !poor)
            };
            let shared = sizes.iter().find_map(get)?;
            // The bitmap still belongs to `shared`, so it must not be deleted here.
            let found = icons::pixels(shared.GetSharedBitmap().ok()?)?;
            (found, shared.GetFormat().is_ok_and(|f| f == WTSAT_ARGB))
        };
        if see_through {
            picture::multiply_alpha(&mut found.pixels);
        }
        let old = (found.width, found.height);
        let new = picture::fit_box(old.0, old.1, room);
        let mut small = Picture {
            width: new.0,
            height: new.1,
            pixels: if new == old {
                found.pixels
            } else {
                picture::shrink(&found.pixels, old, new)
            },
        };
        if see_through {
            small.limit_to_alpha();
        } else {
            let pixels = small.pixels.as_chunks_mut::<4>().0;
            pixels.iter_mut().for_each(|p| p[3] = 255);
        }
        Some(small)
    }
}

/// For the list of what was found out, in the report of a measurement.
pub fn types_with_thumbnails() -> String {
    let types = TYPES.lock().unwrap();
    let mut names: Vec<String> = types
        .iter()
        .map(|(ext, yes)| {
            let sign = if *yes { "+" } else { "-" };
            format!("{sign}{}", String::from_utf16_lossy(ext))
        })
        .collect();
    names.sort();
    names.join(" ")
}
