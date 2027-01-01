//! Thumbnails from Windows' own cache, which is shared with File Explorer. What is not in there yet
//! is made in another process, so a damaged file cannot harm this one. Only workers may ask.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::*;
use windows::core::{Error, HRESULT, PCWSTR, PWSTR, Result, w};

use super::icons::{self, Picture, Refused, Shape};
use super::photos;
use super::render::folded_extension;
use super::shell;
use super::system::attributes;
use file_explorer::{listing, picture, stages};

/// Where a thumbnail is shown. Each has a size of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use {
    Tile,
    /// On Home.
    Card,
    /// In the preview, larger than all others.
    Still,
    /// In the picture of the folder it is in.
    Inside,
}

/// One thumbnail: of which file, whatever folder that is shown in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Thumb {
    pub path: Vec<u16>,
    pub shown_as: Use,
}

/// On Home or in a folder.
pub fn shown_as(cards: bool) -> Use {
    if cards { Use::Card } else { Use::Tile }
}

impl Thumb {
    pub fn new(path: &Path, shown_as: Use) -> Self {
        Thumb {
            path: listing::wide(path.as_os_str()),
            shown_as,
        }
    }
}

/// What a thumbnail was made from. When this is different, it has to be made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub modified: u64,
    pub size: u64,
    /// The largest width and height in real pixels.
    pub room: (u32, u32),
}

/// Who makes the thumbnails for a type.
#[derive(Clone, Copy, PartialEq)]
enum Maker {
    Nobody,
    /// Windows' own reader for photos.
    Photos,
    Other,
}

/// Which types have thumbnails, by folded extension.
static TYPES: LazyLock<Mutex<HashMap<Vec<u16>, Maker>>> = LazyLock::new(Default::default);
const MOST_TYPES: usize = 2000;

pub fn known_type(ext: &[u16]) -> Option<bool> {
    let types = TYPES.lock().unwrap();
    types.get(ext).map(|m| *m != Maker::Nobody)
}

/// Whether new thumbnails of this file may be made by `photos`.
pub fn is_photo(path: &Path) -> bool {
    let name = listing::wide(path.as_os_str());
    let ext = folded_extension(&name);
    TYPES.lock().unwrap().get(&ext) == Some(&Maker::Photos)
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
    let found = makers.iter().find_map(|maker| {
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
        let end = answer.iter().position(|&c| c == 0).unwrap_or(0);
        (result.is_ok() && end > 0).then(|| String::from_utf16_lossy(&answer[..end]))
    });
    let maker = match found {
        None => Maker::Nobody,
        Some(id) if id.eq_ignore_ascii_case(photos::READER) && photos::is_photo(ext) => {
            Maker::Photos
        }
        Some(_) => Maker::Other,
    };
    let mut types = TYPES.lock().unwrap();
    if types.len() >= MOST_TYPES {
        types.clear();
    }
    types.insert(ext.to_vec(), maker);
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
    /// There is none, or Windows failed with this error.
    Never(HRESULT),
}

/// What went wrong here and not in Windows. The bit for errors of programs keeps them apart from its own.
const NOTHING_CAME: HRESULT = HRESULT(0xA004_0001_u32 as i32);
const UNREADABLE: HRESULT = HRESULT(0xA004_0002_u32 as i32);
const NO_STORE: HRESULT = HRESULT(0xA004_0003_u32 as i32);
const TOO_LARGE: HRESULT = HRESULT(0xA004_0004_u32 as i32);
const NO_MEMORY: HRESULT = HRESULT(0xA004_0005_u32 as i32);
const NO_ROWS: HRESULT = HRESULT(0xA004_0006_u32 as i32);
const EMPTY: HRESULT = HRESULT(0xA004_0007_u32 as i32);

/// Programs that make thumbnails for Windows may give larger ones than they were asked for, as some codecs for videos do.
/// They are only shrunk.
const MOST_GIVEN: i32 = 4096;
/// Those larger than this take tens of megabytes until they are shrunk, so there is only one at a time.
const USUAL: i32 = 1024;
static LARGE: Mutex<()> = Mutex::new(());

/// How often Windows could not make one, by its error and the kind of file, and how long the slowest took. For the box with figures.
#[derive(Default)]
struct Failures {
    counts: BTreeMap<u32, BTreeMap<String, u32>>,
    again: u32,
    /// How many came after all.
    came: u32,
    slowest: Duration,
    /// The last picture that Windows gave and that could not be used.
    refused: Option<Shape>,
}

static FAILURES: LazyLock<Mutex<Failures>> = LazyLock::new(Default::default);

/// Notes a failure, and whether it is going to be tried again.
pub fn failed(path: &Path, error: HRESULT, again: bool) {
    let mut failures = FAILURES.lock().unwrap();
    let kind = path.extension().map_or("none".into(), |e| {
        let text = e.to_string_lossy().to_lowercase();
        text.chars().take(12).collect::<String>()
    });
    let kinds = failures.counts.entry(error.0 as u32).or_default();
    // Nobody has so many kinds of files, but names can end in anything.
    if kinds.len() < 20 || kinds.contains_key(&kind) {
        *kinds.entry(kind).or_default() += 1;
    } else {
        *kinds.entry("others".into()).or_default() += 1;
    }
    failures.again += again as u32;
}

/// Whether the file just has no picture in it, which is no failure.
pub fn none_inside(path: &Path, error: HRESULT) -> bool {
    let name = listing::wide(path.as_os_str());
    stages::none_inside(&folded_extension(&name), error.0 as u32)
}

/// One that had failed is there now.
pub fn came_after_all() {
    FAILURES.lock().unwrap().came += 1;
}

/// What the box with figures says about it.
pub fn failures() -> String {
    let failures = FAILURES.lock().unwrap();
    let name = |error| match error {
        0x8004_B200 => " (could not)",
        0x8004_B201 => " (too slow)",
        0x8004_B202 => " (no process)",
        0x8004_B205 => " (still at it)",
        e if e == NOTHING_CAME.0 as u32 => " (nothing came)",
        e if e == UNREADABLE.0 as u32 => " (not readable)",
        e if e == NO_STORE.0 as u32 => " (no store)",
        e if e == TOO_LARGE.0 as u32 => " (too large)",
        e if e == NO_MEMORY.0 as u32 => " (no memory)",
        e if e == NO_ROWS.0 as u32 => " (rows missing)",
        e if e == EMPTY.0 as u32 => " (empty)",
        _ => "",
    };
    let lines = failures.counts.iter().map(|(error, kinds)| {
        let all: u32 = kinds.values().sum();
        let mut kinds: Vec<_> = kinds.iter().collect();
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
        let some = kinds.iter().take(4).map(|(kind, n)| format!("{n} {kind}"));
        let some = some.collect::<Vec<_>>().join(", ");
        let more = if kinds.len() > 4 { ", others" } else { "" };
        format!("\n{all} x {error:X}{}: {some}{more}", name(*error))
    });
    let lines: String = lines.collect();
    let refused = failures.refused.map_or(String::new(), |(w, h, bits)| {
        format!("\nThe last one not used: {w} x {h}, {bits} bits")
    });
    let none = if lines.is_empty() { " none" } else { "" };
    format!(
        "Thumbnails that failed:{none}{lines}{refused}\nTried again: {}, came then: {}, slowest: {:.1} s",
        failures.again,
        failures.came,
        failures.slowest.as_secs_f64()
    )
}

/// How much Windows is asked to do for a thumbnail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effort {
    /// Only look for what it has.
    Look,
    Make,
    /// Make it although it failed before. Windows remembers that, and would not even try.
    MakeAgain,
    /// Take a smaller one that it has, because none can be made in the right size.
    Smaller,
}

/// Windows' cache, opened when it is needed first. Every worker has its own.
#[derive(Default)]
pub struct Source(Option<IThumbnailCache>);

/// The size of the thumbnail to ask Windows for.
pub fn size_for(room: (u32, u32)) -> u32 {
    room.0.max(room.1).clamp(LEAST, MOST)
}

/// Makes a picture as small as it is shown.
pub fn fitted(found: Picture, room: (u32, u32)) -> Picture {
    let old = (found.width, found.height);
    let new = picture::fit_box(old.0, old.1, room);
    Picture {
        width: new.0,
        height: new.1,
        pixels: if new == old {
            found.pixels
        } else {
            picture::shrink(&found.pixels, old, new)
        },
    }
}

impl Source {
    /// Has Windows make the thumbnail of a file in this very process and keep it. Only for the process that is there for that.
    pub fn store(&mut self, path: &Path, size: u32) -> bool {
        // Making it reads the file, which would download one that is only online.
        if attributes(path).is_none_or(listing::only_online) {
            return false;
        }
        let Ok(item) = shell::item(path) else {
            return false;
        };
        let mut shared: Option<ISharedBitmap> = None;
        let made = self.cache().map(|cache| unsafe {
            cache.GetThumbnail(
                &item,
                size,
                WTS_EXTRACTINPROC,
                Some(&mut shared),
                None,
                None,
            )
        });
        made.is_some_and(|m| m.is_ok()) && shared.is_some()
    }

    fn cache(&mut self) -> Option<&IThumbnailCache> {
        if self.0.is_none() {
            let new = unsafe { CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER) };
            self.0 = new.ok();
        }
        self.0.as_ref()
    }

    /// Asks for the thumbnail of a file.
    pub fn load(&mut self, path: &Path, room: (u32, u32), effort: Effort) -> Found {
        let make = matches!(effort, Effort::Make | Effort::MakeAgain);
        let Some(attributes) = attributes(path) else {
            return Found::Never(ERROR_FILE_NOT_FOUND.into());
        };
        // Asked now, since a file may have moved online after the folder was read. Making a
        // thumbnail reads the file, which would download it.
        let online = listing::only_online(attributes);
        let started = Instant::now();
        let found = self.find(
            path,
            room,
            online,
            if online { Effort::Look } else { effort },
        );
        if make {
            let mut failures = FAILURES.lock().unwrap();
            failures.slowest = failures.slowest.max(started.elapsed());
        }
        match found {
            Ok(picture) => Found::Picture(picture),
            // Nothing more can be done for it.
            Err(_) if online => Found::Never(ERROR_FILE_NOT_FOUND.into()),
            Err(error) if make => Found::Never(error.code()),
            Err(_) => Found::Missing,
        }
    }

    fn find(
        &mut self,
        path: &Path,
        room: (u32, u32),
        online: bool,
        effort: Effort,
    ) -> Result<Picture> {
        let (how, make) = match effort {
            Effort::Look | Effort::Smaller => (WTS_INCACHEONLY, false),
            Effort::Make => (WTS_EXTRACT, true),
            Effort::MakeAgain => (WTS_FORCEEXTRACTION, true),
        };
        // Of a file that is only online, Windows may have nothing but a smaller one, which is
        // still better than an icon.
        let size = size_for(room);
        let sizes = [size, LEAST, SMALL];
        let smaller = online || effort == Effort::Smaller;
        let sizes = if smaller { &sizes[..] } else { &sizes[..1] };
        let item = shell::item(path)?;
        let cache = self.cache().ok_or(NO_STORE)?;
        let (mut found, see_through, _large) = unsafe {
            let get = |&size: &u32, how| {
                let mut shared: Option<ISharedBitmap> = None;
                let mut flags = WTS_CACHEFLAGS::default();
                cache.GetThumbnail(&item, size, how, Some(&mut shared), Some(&mut flags), None)?;
                // A smaller one than asked for would be blurred, and a better one can be made.
                let poor = flags.contains(WTS_LOWQUALITY) && !make && !smaller;
                shared.filter(|_| !poor).ok_or(Error::from(NOTHING_CAME))
            };
            let mut found = get(&sizes[0], how);
            for size in &sizes[1..] {
                found = found.or_else(|_| get(size, how));
            }
            let shared = found?;
            // The bitmap still belongs to `shared`, so it must not be deleted here.
            let read = |shared: &ISharedBitmap| -> Result<_> {
                let size = shared.GetSize();
                let large = size.is_ok_and(|s| s.cx.max(s.cy) > USUAL);
                let turn = large.then(|| LARGE.lock().unwrap());
                let found = icons::pixels(shared.GetSharedBitmap()?, MOST_GIVEN);
                let found = found.map_err(|(why, shape)| {
                    FAILURES.lock().unwrap().refused = Some(shape);
                    Error::from(match why {
                        Refused::Unknown => UNREADABLE,
                        Refused::Size => TOO_LARGE,
                        Refused::Empty => EMPTY,
                        Refused::Memory => NO_MEMORY,
                        Refused::Rows => NO_ROWS,
                    })
                })?;
                let see_through = shared.GetFormat().is_ok_and(|f| f == WTSAT_ARGB);
                Ok((found, see_through, turn))
            };
            match read(&shared) {
                // Windows can make it smaller. Not as sharp as we do, so only then.
                Err(e) if e.code() == TOO_LARGE => {
                    let how = if make { WTS_EXTRACT } else { how };
                    read(&get(&size, how | WTS_SCALETOREQUESTEDSIZE)?)?
                }
                other => other?,
            }
        };
        // Some say so of a picture that has no alpha at all, and nothing would be left of it.
        let see_through = see_through && found.pixels.iter().skip(3).step_by(4).any(|&a| a != 0);
        if see_through {
            picture::multiply_alpha(&mut found.pixels);
        }
        let mut small = fitted(found, room);
        if see_through {
            small.limit_to_alpha();
        } else {
            let pixels = small.pixels.as_chunks_mut::<4>().0;
            pixels.iter_mut().for_each(|p| p[3] = 255);
        }
        Ok(small)
    }
}

/// For the list of what was found out, in the report of a measurement.
pub fn types_with_thumbnails() -> String {
    let types = TYPES.lock().unwrap();
    let mut names: Vec<String> = types
        .iter()
        .map(|(ext, maker)| {
            let sign = match maker {
                Maker::Nobody => "-",
                Maker::Photos => "*",
                Maker::Other => "+",
            };
            format!("{sign}{}", String::from_utf16_lossy(ext))
        })
        .collect();
    names.sort();
    names.join(" ")
}
