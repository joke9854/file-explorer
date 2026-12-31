//! The path bar: the parts to click, and what a typed path means.

use std::path::{Path, PathBuf};

use crate::listing::{Location, os_string, wide};
use crate::words::{
    self,
    common::{BIN, HOME, THIS_PC},
};

/// The short name of a place.
pub fn label(place: &Location) -> String {
    match place {
        Location::Home => HOME.now().into(),
        Location::Drives => THIS_PC.now().into(),
        Location::Bin => BIN.now().into(),
        Location::Folder(p) => p
            .file_name()
            .unwrap_or(p.as_os_str())
            .to_string_lossy()
            .trim_end_matches('\\')
            .trim_start_matches(r"\\?\")
            .to_owned(),
    }
}

/// All of a place's path.
pub fn full(place: &Location) -> Vec<u16> {
    match place {
        Location::Home => HOME.now().encode_utf16().collect(),
        Location::Drives => THIS_PC.now().encode_utf16().collect(),
        Location::Bin => BIN.now().encode_utf16().collect(),
        Location::Folder(p) => wide(p.as_os_str()),
    }
}

/// Every place from the list of drives down to this one.
pub fn parts(here: &Location) -> Vec<(String, Location)> {
    let mut out = Vec::new();
    let mut next = Some(here.clone());
    while let Some(location) = next {
        let label = label(&location);
        next = location.parent();
        out.push((label, location));
    }
    out.reverse();
    out
}

/// Which parts to show when there is not room for all: the last ones, since they say where
/// you are. Always at least one.
pub fn first_part(widths: &[f32], room: f32) -> usize {
    let mut used = 0.0;
    let fitting = widths.iter().rev().take_while(|&&w| {
        used += w;
        used <= room
    });
    widths.len() - fitting.count().max(1).min(widths.len())
}

/// Whether someone typed the name of the Home page or of the Recycle Bin. A folder with that name goes first.
pub fn named(text: &[u16]) -> Option<Location> {
    let text = String::from_utf16_lossy(text);
    let is = |name: words::Text| words::is(name, text.trim());
    match () {
        _ if is(HOME) => Some(Location::Home),
        _ if is(BIN) => Some(Location::Bin),
        _ => None,
    }
}

/// What someone typed or pasted. `None` if there is nothing in it.
/// Variables such as `%TEMP%` must already be filled in.
pub fn typed(text: &[u16], here: &Location) -> Option<Location> {
    let text = String::from_utf16_lossy(text);
    // "Copy as path" puts quotes around it.
    let text = text.trim().trim_matches('"').trim();
    if text.is_empty() {
        return None;
    }
    if words::is(THIS_PC, text) {
        return Some(Location::Drives);
    }
    // The last one is what Windows Explorer calls it.
    if words::is(BIN, text) && !matches!(here, Location::Folder(_))
        || text.eq_ignore_ascii_case("shell:RecycleBinFolder")
    {
        return Some(Location::Bin);
    }
    if words::is(HOME, text) && !matches!(here, Location::Folder(_)) {
        return Some(Location::Home);
    }
    let text = match text.get(..8) {
        Some(start) if start.eq_ignore_ascii_case("file:///") => &text[8..],
        _ => text,
    };
    let units: Vec<u16> = text
        .encode_utf16()
        .map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c })
        .collect();
    let mut path = PathBuf::from(os_string(&units));
    let bytes = text.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        // Without the backslash it would mean "the current folder of that drive".
        path.push("\\");
    } else if let Location::Folder(here) = here {
        path = here.join(path);
    }
    Some(Location::Folder(path))
}

/// The nearest folder above one that is gone, and what is gone right below it. Nothing if it is there
/// after all, or if nothing above it is.
pub fn nearest(gone: &Path, there: impl Fn(&Path) -> bool) -> Option<(PathBuf, PathBuf)> {
    let mut below = gone;
    for above in gone.ancestors() {
        if there(above) {
            return (above != gone).then(|| (above.into(), below.into()));
        }
        below = above;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(p: &str) -> Vec<String> {
        let parts = parts(&Location::Folder(p.into()));
        parts.into_iter().map(|p| p.0).collect()
    }

    #[test]
    fn the_nearest_folder_that_is_there() {
        let there = |p: &Path| ["/a", "/"].contains(&p.to_str().unwrap());
        let found = |p: &str| {
            let (above, below) = nearest(Path::new(p), there)?;
            Some((above.to_str()?.to_owned(), below.to_str()?.to_owned()))
        };
        let pair = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(found("/a/b/c/d"), pair("/a", "/a/b"));
        assert_eq!(found("/a/b"), pair("/a", "/a/b"));
        assert_eq!(found("/x/y"), pair("/", "/x"));
        assert_eq!(found("/a"), None);
        assert!(nearest(Path::new("/a/b"), |_| false).is_none());
    }

    #[test]
    fn keeps_the_last_parts_that_fit() {
        assert_eq!(first_part(&[10.0, 20.0, 30.0], 100.0), 0);
        assert_eq!(first_part(&[10.0, 20.0, 30.0], 55.0), 1);
        assert_eq!(first_part(&[10.0, 20.0, 30.0], 5.0), 2);
        assert_eq!(first_part(&[], 5.0), 0);
    }

    #[test]
    fn the_drive_list_and_nothing() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(typed(&w("  \"\" "), &Location::Drives), None);
        assert_eq!(
            typed(&w("this pc"), &Location::Drives),
            Some(Location::Drives)
        );
        assert_eq!(parts(&Location::Drives).len(), 1);
        assert_eq!(parts(&Location::Home), [("Home".into(), Location::Home)]);
        assert_eq!(typed(&w("home"), &Location::Drives), Some(Location::Home));
        // In a folder it may be the name of something there.
        let here = Location::Folder("a".into());
        let there = Location::Folder(PathBuf::from("a").join("home"));
        assert_eq!(typed(&w("home"), &here), Some(there));
        assert_eq!(named(&w(" Home ")), Some(Location::Home));
        assert_eq!(named(&w("cestino")), Some(Location::Bin));
        assert_eq!(named(&w("home/a")), None);
        assert!(labels("a").ends_with(&["a".into()]));
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(labels(r"C:\Users\me"), ["This PC", "C:", "Users", "me"]);
        assert_eq!(
            labels(r"\\nas\films\new"),
            ["This PC", r"\\nas\films", "new"]
        );
        let here = Location::Folder(r"C:\Users".into());
        for (text, path) in [
            (r#" "D:\My files" "#, r"D:\My files"),
            ("d:", r"d:\"),
            ("me/docs", r"C:\Users\me\docs"),
            ("file:///C:/a b", r"C:\a b"),
            (r"\\nas\films", r"\\nas\films"),
            ("è", r"C:\Users\è"),
        ] {
            assert_eq!(typed(&w(text), &here), Some(Location::Folder(path.into())));
        }
    }
}
