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
    pub pixels: u32,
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

/// Windows' cache, opened when it is needed first. Every worker has its own.
#[derive(Default)]
pub struct Source(Option<IThumbnailCache>);

impl Source {
    pub fn load(&mut self, path: &Path, pixels: u32) -> Option<Picture> {
        // Asked now, since a file may have moved online after the folder was read. Making a
        // thumbnail reads the file, which would download it.
        let how = if listing::only_online(attributes(path)?) {
            WTS_INCACHEONLY
        } else {
            WTS_EXTRACT
        };
        let item = shell::item(path).ok()?;
        if self.0.is_none() {
            let new = unsafe { CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER) };
            self.0 = new.ok();
        }
        let cache = self.0.as_ref()?;
        let (found, see_through) = unsafe {
            let mut shared: Option<ISharedBitmap> = None;
            cache
                .GetThumbnail(&item, pixels, how, Some(&mut shared), None, None)
                .ok()?;
            let shared = shared?;
            // The bitmap still belongs to `shared`, so it must not be deleted here.
            let found = icons::pixels(shared.GetSharedBitmap().ok()?)?;
            (found, shared.GetFormat().is_ok_and(|f| f == WTSAT_ARGB))
        };
        let old = (found.width, found.height);
        // Windows gives the next larger size it has.
        let new = picture::fit(old.0, old.1, pixels);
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

// PROBE, only to find out what Windows gives. To be removed.
pub fn probe(folder: &Path, out: &Path) {
    let _com = super::shell::Com::start();
    let cache: IThumbnailCache =
        unsafe { CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let mut report = String::new();
    let mut files: Vec<_> = std::fs::read_dir(std::path::absolute(folder).unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let ask = |path: &Path, px: u32, how: WTS_FLAGS| unsafe {
        let item = shell::item(path).ok()?;
        let started = std::time::Instant::now();
        let mut shared: Option<ISharedBitmap> = None;
        let mut flags = WTS_CACHEFLAGS::default();
        let result = cache.GetThumbnail(&item, px, how, Some(&mut shared), Some(&mut flags), None);
        let took = started.elapsed().as_secs_f64() * 1000.0;
        if let Err(e) = result {
            return Some((format!("{px}: {e} {took:.0} ms"), None));
        }
        let p = icons::pixels(shared?.GetSharedBitmap().ok()?)?;
        Some((
            format!(
                "{px}: {}x{} flags {} {took:.1} ms",
                p.width, p.height, flags.0
            ),
            Some(p),
        ))
    };
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // A name like "72 something.jpg" is asked for that size first, when nothing is stored.
        let first: u32 = name.split(' ').next().unwrap().parse().unwrap();
        report += &format!("== {name}\n");
        for (what, px, how) in [("cold", first, WTS_EXTRACT), ("again", first, WTS_EXTRACT)]
            .into_iter()
            .chain(
                [
                    48, 72, 90, 96, 97, 128, 160, 192, 256, 257, 320, 512, 768, 1024,
                ]
                .map(|p| ("stored", p, WTS_INCACHEONLY)),
            )
            .chain(
                [48, 90, 96, 97, 160, 192, 256, 257, 512, 768, 1024]
                    .map(|p| ("then", p, WTS_EXTRACT)),
            )
        {
            let Some((text, picture)) = ask(&path, px, how) else {
                continue;
            };
            report += &format!("{what} {text}\n");
            if let Some(p) = picture.filter(|_| what == "cold") {
                let mut bmp = b"BM".to_vec();
                for v in [
                    54 + p.pixels.len() as u32,
                    0,
                    54,
                    40,
                    p.width,
                    (p.height as i32).wrapping_neg() as u32,
                    1 | 32 << 16,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ] {
                    bmp.extend(v.to_le_bytes());
                }
                bmp.extend(&p.pixels);
                std::fs::write(out.join(format!("{name}.bmp")), bmp).unwrap();
            }
        }
    }
    std::fs::write(out.join("probe.txt"), report).unwrap();
}
