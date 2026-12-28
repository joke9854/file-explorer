//! Where things out of an archive go. Whatever a name in it says, it ends up below the folder it is unpacked to, with a
//! name that Windows can have, and never in the place of something else.

use std::collections::HashMap;

use crate::guard;

/// Paths longer than this are more than Windows can have.
const LONGEST: usize = 30_000;

/// The name as Windows can have it, and whether that is another one.
pub fn allowed(name: &str) -> (String, bool) {
    let bad = |c: char| (c as u32) < 32 || r#"\/:*?"<>|"#.contains(c);
    let mut new: String = name.chars().map(|c| if bad(c) { '_' } else { c }).collect();
    // Windows drops them at the end without a word.
    let kept = new.trim_end_matches(['.', ' ']).len();
    let end = "_".repeat(new.len() - kept);
    new.replace_range(kept.., &end);
    if new.is_empty() {
        new.push('_');
    }
    let units = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    if !guard::exact(&units(&new)) {
        new.insert(0, '_');
    }
    new = shortened(&new, 255);
    let other = new != name;
    (new, other)
}

/// At most so long, with the ending in place. Counted as Windows does.
fn shortened(name: &str, most: usize) -> String {
    let len = |s: &str| s.encode_utf16().count();
    let too_long = len(name).saturating_sub(most);
    if too_long == 0 {
        return name.into();
    }
    let dot = name.rfind('.').filter(|&d| d > 0 && len(&name[d..]) < 32);
    let (stem, end) = name.split_at(dot.unwrap_or(name.len()));
    let room = most - len(end);
    let mut used = 0;
    let fits = stem.char_indices().find(|(_, c)| {
        used += c.len_utf16();
        used > room
    });
    let stem = &stem[..fits.map_or(stem.len(), |f| f.0)];
    format!("{stem}{end}")
}

/// "a (2).txt" for "a.txt".
pub fn numbered(name: &str, folder: bool, n: usize) -> String {
    let dot = name.rfind('.').filter(|&d| d > 0 && !folder);
    let (stem, end) = name.split_at(dot.unwrap_or(name.len()));
    let number = format!(" ({n})");
    let room = 255_usize.saturating_sub(number.len() + end.encode_utf16().count());
    format!("{}{number}{end}", shortened(stem, room.max(1)))
}

/// The first name that is free, beginning with this one.
pub fn free(name: &str, folder: bool, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.into();
    }
    let mut all = (2..).map(|n| numbered(name, folder, n));
    all.find(|n| !taken(n)).unwrap_or_default()
}

fn folded(name: &str) -> Vec<u16> {
    let units: Vec<u16> = name.encode_utf16().collect();
    guard::folded(&units)
}

/// A folder by its number. The first is the one that all of it goes to.
type Folder = usize;

/// Gives every file and folder of an archive its place.
pub struct Namer {
    /// Their paths, with `\` between the names.
    folders: Vec<String>,
    /// Which folder a name in the archive stands for.
    known: HashMap<(Folder, Vec<u16>), Folder>,
    taken: HashMap<(Folder, Vec<u16>), ()>,
    /// The number to try next, so that thousands of the same name do not take for ever.
    next: HashMap<(Folder, Vec<u16>), usize>,
    /// So many have another name than in the archive.
    pub renamed: u64,
}

impl Default for Namer {
    fn default() -> Namer {
        Namer {
            folders: vec![String::new()],
            known: HashMap::new(),
            taken: HashMap::new(),
            next: HashMap::new(),
            renamed: 0,
        }
    }
}

/// The names in a path. `None` if it leads out of the folder it starts in, or nowhere.
fn parts(path: &str) -> Option<Vec<&str>> {
    let all = path.split(['/', '\\']);
    let all: Vec<&str> = all.filter(|p| !p.is_empty() && *p != ".").collect();
    (!all.is_empty() && !all.contains(&"..")).then_some(all)
}

impl Namer {
    /// A free name in a folder, which is taken from now on.
    fn place(&mut self, at: Folder, name: &str, folder: bool) -> Option<String> {
        let (mut new, mut other) = allowed(name);
        let first = (at, folded(&new));
        if self.taken.contains_key(&first) {
            let mut n = self.next.get(&first).copied().unwrap_or(2);
            loop {
                let next = numbered(&new, folder, n);
                n += 1;
                if !self.taken.contains_key(&(at, folded(&next))) {
                    new = next;
                    break;
                }
            }
            self.next.insert(first, n);
            other = true;
        }
        let path = match self.folders[at].as_str() {
            "" => new.clone(),
            above => format!("{above}\\{new}"),
        };
        if path.len() > LONGEST {
            return None;
        }
        self.renamed += u64::from(other);
        self.taken.insert((at, folded(&new)), ());
        Some(path)
    }

    /// Goes through folders and tells `new` of those that were not there yet, the outer ones first.
    fn walk(&mut self, names: &[&str], new: &mut dyn FnMut(&str)) -> Option<Folder> {
        let mut at = 0;
        for name in names {
            // Two folders that differ only in capitals are one on Windows, and nothing in them is lost by that.
            let key = (at, folded(name));
            at = match self.known.get(&key) {
                Some(&there) => there,
                None => {
                    let path = self.place(at, name, true)?;
                    new(&path);
                    self.folders.push(path);
                    let number = self.folders.len() - 1;
                    self.known.insert(key, number);
                    number
                }
            };
        }
        Some(at)
    }

    /// Returns whether it has a place.
    pub fn folder(&mut self, path: &str, new: &mut dyn FnMut(&str)) -> bool {
        // "./" stands for the folder itself.
        let itself = !path.contains("..") && parts(path).is_none();
        itself || parts(path).is_some_and(|p| self.walk(&p, new).is_some())
    }

    /// Where a file goes. `None` if it may not be anywhere.
    pub fn file(&mut self, path: &str, new: &mut dyn FnMut(&str)) -> Option<String> {
        let all = parts(path)?;
        let (name, above) = all.split_last()?;
        let at = self.walk(above, new)?;
        self.place(at, name, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(files: &[&str]) -> (Vec<Option<String>>, Vec<String>, u64) {
        let (mut namer, mut folders) = (Namer::default(), Vec::new());
        let mut new = |p: &str| folders.push(p.to_owned());
        let mut one = |f: &&str| match f.strip_suffix('>') {
            Some(folder) => namer.folder(folder, &mut new).then(String::new),
            None => namer.file(f, &mut new),
        };
        let places = files.iter().map(&mut one).collect();
        (places, folders, namer.renamed)
    }

    #[test]
    fn nothing_gets_out_of_the_folder() {
        let bad = [
            r"..\up.txt",
            "a/../../b",
            "..",
            r"a\..",
            "../",
            "",
            "/",
            "..\\>",
            "a/../b>",
        ];
        for path in bad {
            assert_eq!(put(&[path]).0, [None], "{path}");
        }
        for (path, wanted) in [
            ("/etc/passwd", r"etc\passwd"),
            (r"C:\Windows\x", r"C_\Windows\x"),
            (r"\\server\share\x", r"server\share\x"),
            (r"\\?\C:\x", r"_\C_\x"),
            ("./a/./b", r"a\b"),
            ("a//b", r"a\b"),
            ("file.txt:stream", "file.txt_stream"),
            ("...", "___"),
        ] {
            let place = put(&[path]).0.pop().unwrap().unwrap();
            assert_eq!(place, wanted);
            let long: Vec<u16> = place.encode_utf16().collect();
            assert!(guard::exact(&long), "{place}");
        }
    }

    #[test]
    fn names_that_windows_cannot_have_get_another_one() {
        for (name, wanted) in [
            ("CON", "_CON"),
            ("nul.txt", "_nul.txt"),
            ("dot.", "dot_"),
            ("space ", "space_"),
            ("a. .", "a___"),
            ("a\tb", "a_b"),
            ("what?", "what_"),
            (" first", " first"),
            ("日本語 😀.txt", "日本語 😀.txt"),
        ] {
            assert_eq!(allowed(name), (wanted.to_owned(), wanted != name));
            assert!(guard::problem(&wanted.encode_utf16().collect::<Vec<_>>()).is_none());
        }
        let long = format!("{}😀.txt", "è".repeat(300));
        let (short, other) = allowed(&long);
        assert!(other && short.ends_with("è.txt") && short.encode_utf16().count() == 255);
        assert_eq!(allowed(&"😀".repeat(200)).0.encode_utf16().count(), 254);
    }

    #[test]
    fn nothing_takes_the_place_of_something_else() {
        let (places, folders, renamed) = put(&["Case.txt", "case.txt", "case.txt", "case (2).txt"]);
        let places: Vec<_> = places.into_iter().flatten().collect();
        assert_eq!(
            places,
            [
                "Case.txt",
                "case (2).txt",
                "case (3).txt",
                "case (2) (2).txt"
            ]
        );
        assert_eq!((folders.len(), renamed), (0, 3));
        // Two that only become the same by being made possible.
        let places = put(&["a?.txt", "a*.txt"]).0;
        assert_eq!(places[1].as_deref(), Some("a_ (2).txt"));
        // A file and a folder with one name, in both orders.
        let (places, folders, _) = put(&["x", "x/a", "x/b", "y/a", "y"]);
        let places: Vec<_> = places.into_iter().flatten().collect();
        assert_eq!(places, ["x", r"x (2)\a", r"x (2)\b", r"y\a", "y (2)"]);
        assert_eq!(folders, ["x (2)", "y"]);
    }

    #[test]
    fn folders_are_made_once() {
        let (places, folders, renamed) = put(&["A/b>", "a/B/c", "A/d>", "./>"]);
        assert_eq!(folders, ["A", r"A\b", r"A\d"]);
        assert_eq!(places[1].as_deref(), Some(r"A\b\c"));
        assert!(places[3].is_some() && renamed == 0);
        // One that Windows cannot have still is the same for all that is in it.
        let (places, folders, renamed) = put(&["con/a", "con/b", "_con/c"]);
        assert_eq!(folders, ["_con", "_con (2)"]);
        assert_eq!(places[1].as_deref(), Some(r"_con\b"));
        assert_eq!(renamed, 2);
    }

    #[test]
    fn many_of_one_name_and_very_deep_ones() {
        let all = vec!["same"; 20_000];
        assert_eq!(put(&all).0[19_999].as_deref(), Some("same (20000)"));
        let deep = "folder/".repeat(10_000) + "x";
        assert_eq!(put(&[&deep]).0, [None]);
    }
}
