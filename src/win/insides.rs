//! The newest pictures, videos and documents in a folder, which are shown in its picture. A worker looks into one folder after
//! the other, only on drives of this PC, never through links or into folders that are only online, and lets go of a folder as
//! soon as nobody wants to see it any more.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::ahead::may_be_read;
use super::icons::Picture;
use super::photos;
use super::render::folded_extension;
use super::thumbs::{self, Effort, Found, Source};
use file_explorer::folders::Looks;
use file_explorer::listing;
use file_explorer::picture;
use file_explorer::preview;

/// So many of the newest files are tried, in case some have no picture.
const TRIED: usize = 8;
/// So many items of a folder are looked at. It takes a tenth of a second, and few folders have more.
const MOST_ITEMS: usize = 20_000;
/// Between two looks whether to go on.
const STEPS: usize = 64;

/// Where a folder is shown. Each place has a size of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shown {
    Item,
    Preview,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: Vec<u16>,
    pub shown: Shown,
}

/// A folder to look into. When anything of this is different, it is done again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Inside {
    pub key: Key,
    pub modified: u64,
    pub look: Looks,
    /// The room for a picture in real pixels.
    pub room: (u32, u32),
}

/// One of the things in it.
pub enum Piece {
    Picture(Picture),
    /// A document that no program of Windows has a thumbnail for. The helper makes it, as in the folder itself.
    Document {
        path: PathBuf,
        modified: u64,
        size: u64,
    },
}

/// What was found, the newest first.
pub struct Contents {
    pub pieces: Vec<Piece>,
    /// Whether others are still to be made.
    pub more: bool,
}

struct File {
    path: PathBuf,
    modified: u64,
    size: u64,
}

/// The newest files that can have a picture. Nothing if it was stopped.
fn newest(path: &Path, goes_on: &dyn Fn() -> bool) -> Option<Vec<File>> {
    let mut found: Vec<File> = Vec::new();
    let Ok(entries) = std::fs::read_dir(path) else {
        return Some(found);
    };
    // On Windows the facts come with the list and cost no extra access.
    for (n, entry) in entries.take(MOST_ITEMS).enumerate() {
        if n % STEPS == 0 && !goes_on() {
            return None;
        }
        let Some((entry, facts)) = entry.ok().and_then(|e| e.metadata().ok().map(|f| (e, f)))
        else {
            continue;
        };
        let (attributes, modified) = (facts.file_attributes(), facts.last_write_time());
        let full = found.len() == TRIED;
        if facts.is_dir()
            || listing::hidden(attributes)
            || listing::only_online(attributes)
            || full && found.last().is_some_and(|f| f.modified >= modified)
        {
            continue;
        }
        use preview::Kind::{Pdf, Picture, Video};
        let name = listing::wide(&entry.file_name());
        if !matches!(preview::kind(&name), Picture | Video | Pdf) {
            continue;
        }
        let at = found.partition_point(|f| f.modified >= modified);
        let file = File {
            path: entry.path(),
            modified,
            size: facts.file_size(),
        };
        found.insert(at, file);
        found.truncate(TRIED);
    }
    Some(found)
}

/// Looks into a folder. Only with `make`, thumbnails that Windows does not have yet are made. Nothing if it was stopped.
pub fn look(
    inside: &Inside,
    source: &mut Source,
    make: bool,
    goes_on: &dyn Fn() -> bool,
) -> Option<Contents> {
    let path = PathBuf::from(listing::os_string(&inside.key.path));
    let mut out = Contents {
        pieces: Vec::new(),
        more: false,
    };
    if !may_be_read(&path) {
        return Some(out);
    }
    // Large enough to fill the room, whatever its proportions.
    let (w, h) = inside.room;
    let most = w.max(h) * 2;
    let mut missing = 0;
    for file in newest(&path, goes_on)? {
        // One that has to be made will probably have its place.
        if out.pieces.len() + missing >= inside.look.most() {
            break;
        }
        if !goes_on() {
            return None;
        }
        let ext = folded_extension(&listing::wide(file.path.as_os_str()));
        if thumbs::known_type(&ext).is_none() {
            thumbs::find_type(&ext);
        }
        if thumbs::known_type(&ext) != Some(true) {
            if preview::kind(&listing::wide(file.path.as_os_str())) == preview::Kind::Pdf {
                out.pieces.push(Piece::Document {
                    path: file.path,
                    modified: file.modified,
                    size: file.size,
                });
            }
            continue;
        }
        let mut found = source.load(&file.path, (most, most), Effort::Look);
        if matches!(found, Found::Missing) && make {
            let size = thumbs::size_for((most, most));
            if thumbs::is_photo(&file.path) {
                match photos::make(&file.path, size) {
                    photos::New::Stored => {
                        found = source.load(&file.path, (most, most), Effort::Look);
                    }
                    photos::New::Here(picture) => {
                        found = Found::Picture(thumbs::fitted(picture, (most, most)));
                    }
                    photos::New::None => {}
                }
            }
            // The drive may have to be let go since then.
            if !goes_on() {
                return None;
            }
            if matches!(found, Found::Missing) {
                found = source.load(&file.path, (most, most), Effort::Make);
            }
        }
        match found {
            Found::Picture(picture) => {
                let tall =
                    preview::kind(&listing::wide(file.path.as_os_str())) == preview::Kind::Pdf;
                out.pieces
                    .push(Piece::Picture(fill(&picture, inside.room, tall)));
            }
            Found::Missing => missing += 1,
            Found::Never(_) => {}
        }
    }
    out.more = missing > 0;
    Some(out)
}

/// Fills the room with a picture. Of pages the upper part is shown, of everything else the middle.
pub fn fill(of: &Picture, room: (u32, u32), page: bool) -> Picture {
    let (pixels, width, height) = picture::fill(&of.pixels, (of.width, of.height), room, page);
    Picture {
        width,
        height,
        pixels,
    }
}
