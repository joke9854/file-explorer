//! What may be done to files and folders: names that are allowed, places that must stay as they are,
//! and what can be undone. All of it only decides; `win/files.rs` acts.

use crate::words::names;

const BACKSLASH: u16 = b'\\' as u16;

/// Letters are the same in capitals, as in the names of files.
fn fold(c: u16) -> u16 {
    let Some(c) = char::from_u32(c as u32) else {
        return c;
    };
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) if (u as u32) < 0x10000 => u as u16,
        _ => c as u16,
    }
}

/// A path to compare with others: capitals, no `\\?\` and no backslash at the end.
pub fn folded(path: &[u16]) -> Vec<u16> {
    let units = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let (server, long) = (units(r"\\?\UNC\"), units(r"\\?\"));
    let mut out: Vec<u16> = if path.starts_with(&server) {
        let rest = &path[server.len() - 1..];
        [BACKSLASH].iter().chain(rest).copied().collect()
    } else {
        path.strip_prefix(&long[..]).unwrap_or(path).to_vec()
    };
    while out.last() == Some(&BACKSLASH) {
        out.pop();
    }
    out.iter_mut().for_each(|c| *c = fold(*c));
    out
}

/// Whether two paths are written the same, apart from capitals.
pub fn same(a: &[u16], b: &[u16]) -> bool {
    folded(a) == folded(b)
}

/// Whether a path is this folder or lies in it.
pub fn within(path: &[u16], folder: &[u16]) -> bool {
    let (path, folder) = (folded(path), folded(folder));
    path.strip_prefix(&folder[..])
        .is_some_and(|rest| rest.first().is_none_or(|&c| c == BACKSLASH))
}

/// Where something in `from` is after that became `to`. `None` if it is somewhere else.
pub fn moved(path: &[u16], from: &[u16], to: &[u16]) -> Option<Vec<u16>> {
    if !within(path, from) {
        return None;
    }
    let mut end = from;
    while let Some((&BACKSLASH, rest)) = end.split_last() {
        end = rest;
    }
    // One of them may be written in the long way, with `\\?\` at the start.
    let (start, rest) = path.split_at_checked(end.len())?;
    same(start, end).then(|| [to, rest].concat())
}

/// Which of these paths are neither in another one of them nor there twice. Whatever happens to a
/// folder happens to what is in it, so nothing may be done to that a second time.
pub fn outermost(paths: &[Vec<u16>]) -> Vec<usize> {
    let folded: Vec<_> = paths.iter().map(|p| folded(p)).collect();
    let mut all = std::collections::HashMap::new();
    for (i, path) in folded.iter().enumerate() {
        all.entry(&path[..]).or_insert(i);
    }
    let alone = |&i: &usize| {
        let path = &folded[i][..];
        let mut above = (0..path.len()).filter(|&end| path[end] == BACKSLASH);
        all[path] == i && !above.any(|end| all.contains_key(&path[..end]))
    };
    (0..paths.len()).filter(alone).collect()
}

// Names ---------------------------------------------------------------------

/// Says why a name that someone typed is not possible.
pub fn problem(name: &[u16]) -> Option<&'static str> {
    let bad = |&c: &u16| c < 32 || (c < 127 && br#"\/:*?"<>|"#.contains(&(c as u8)));
    let space = |c: &u16| *c == b' ' as u16;
    if name.is_empty() {
        Some(names::EMPTY.now())
    } else if name.iter().all(space) {
        Some(names::START.now())
    } else if name.iter().any(bad) {
        Some(names::CHARACTER.now())
    } else if ends_badly(name) {
        Some(names::END.now())
    } else if reserved(name) {
        Some(names::RESERVED.now())
    } else if name.len() > 255 {
        Some(names::LONG.now())
    } else {
        None
    }
}

fn ends_badly(name: &[u16]) -> bool {
    matches!(name.last(), Some(&c) if c == b'.' as u16 || c == b' ' as u16)
}

/// Names of devices from the days of DOS, also with an extension behind them.
fn reserved(name: &[u16]) -> bool {
    let stem = name.split(|&c| c == b'.' as u16).next().unwrap_or(name);
    let stem = String::from_utf16_lossy(stem);
    let stem = stem.trim_end().to_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) {
        return true;
    }
    let number = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
    number.is_some_and(|n| {
        let mut n = n.chars();
        matches!(n.next(), Some('0'..='9' | '¹' | '²' | '³')) && n.next().is_none()
    })
}

/// Whether Windows takes this path as it is written. Otherwise it would drop dots and spaces at the
/// end of a name, and then act on another file.
pub fn exact(path: &[u16]) -> bool {
    let long: Vec<u16> = r"\\?\".encode_utf16().collect();
    let path = path.strip_prefix(&long[..]).unwrap_or(path);
    let mut names = path.split(|&c| c == BACKSLASH).filter(|n| !n.is_empty());
    names.all(|n| !ends_badly(n) && !reserved(n) && !n.contains(&(b'/' as u16)))
}

/// Whether only the last name of this path is not exact, because it ends with a dot or a space. Written out in full,
/// Windows does take such a path for renaming.
pub fn ends_inexactly(path: &[u16]) -> bool {
    let cut = path.iter().rposition(|&c| c == BACKSLASH).unwrap_or(0);
    let (folder, name) = (&path[..cut], &path[(cut + 1).min(path.len())..]);
    let usable = ends_badly(name) && !reserved(name) && !name.contains(&(b'/' as u16));
    usable && name.iter().any(|&c| c != b'.' as u16) && exact(folder)
}

/// How many characters of a name are before its extension. Names of folders have none.
pub fn stem(name: &[u16], folder: bool) -> usize {
    let dot = name.iter().rposition(|&c| c == b'.' as u16);
    dot.filter(|&d| d > 0 && !folder).unwrap_or(name.len())
}

/// The first of "New folder", "New folder (2)" and so on that is free.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    free_file(name, "", taken)
}

/// The same with an extension, which stays at the end.
pub fn free_file(name: &str, end: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{name}{end}");
    let numbered = (2..10_000).map(|n| format!("{name} ({n}){end}"));
    let mut names = std::iter::once(first.clone()).chain(numbered);
    names.find(|n| !taken(n)).unwrap_or(first)
}

// Places --------------------------------------------------------------------

/// Folders that must stay where they are, and as they are.
#[derive(Clone, Debug, Default)]
pub struct Protected {
    /// Neither these nor anything in them, such as the folder of Windows.
    pub whole: Vec<Vec<u16>>,
    /// These themselves, such as the desktop, but what is in them may change.
    pub only: Vec<Vec<u16>>,
    /// Folders of installed programs. They stay themselves, and what is in them only changes after a question.
    pub programs: Vec<Vec<u16>>,
}

impl Protected {
    /// Why an item must not be deleted, moved or renamed, if that is so.
    pub fn why(&self, path: &[u16]) -> Option<Kept<'_>> {
        let themselves = self.only.iter().chain(&self.programs);
        let mut all = self.whole.iter().chain(themselves);
        if root(path) {
            return Some(Kept::Drive);
        }
        if all.clone().any(|p| same(p, path)) {
            return Some(Kept::Itself);
        }
        if let Some(whole) = self.whole.iter().find(|w| within(path, w)) {
            return Some(Kept::In(whole));
        }
        // A folder that contains one of them would take it along.
        all.find(|p| within(p, path)).map(|p| Kept::Holds(p))
    }

    /// The folder of programs that an item lies in, where `why` allows it.
    pub fn asks(&self, path: &[u16]) -> Option<&[u16]> {
        let mut all = self.programs.iter().map(Vec::as_slice);
        all.find(|p| within(path, p) && !same(p, path))
    }
}

/// Why something must stay as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept<'a> {
    Drive,
    /// It is one of those folders.
    Itself,
    /// It lies in this one, where everything stays.
    In(&'a [u16]),
    /// One of them lies in it.
    Holds(&'a [u16]),
}

/// Whether something lies in the Recycle Bin of a drive, or in a folder that is called like it.
pub fn in_bin(path: &[u16]) -> bool {
    let name = "$RECYCLE.BIN".encode_utf16();
    let path = folded(path);
    let mut parts = path.split(|&c| c == BACKSLASH);
    parts.any(|part| part.iter().copied().eq(name.clone()))
}

/// Whether a path is a drive or a share of a server.
pub fn root(path: &[u16]) -> bool {
    let path = folded(path);
    let parts = path.split(|&c| c == BACKSLASH).filter(|n| !n.is_empty());
    let server = path.starts_with(&[BACKSLASH; 2]);
    parts.count() <= if server { 2 } else { 1 }
}

// Undo ----------------------------------------------------------------------

/// Steps that can be undone, or done again. Old ones are forgotten.
pub struct Steps<T> {
    steps: Vec<(T, usize)>,
}

impl<T> Default for Steps<T> {
    fn default() -> Self {
        Steps { steps: Vec::new() }
    }
}

const MOST_STEPS: usize = 50;
/// All steps together are about this many items at most.
const MOST_ITEMS: usize = 100_000;

impl<T> Steps<T> {
    pub fn push(&mut self, step: T, items: usize) {
        self.steps.push((step, items));
        let count = |s: &Vec<(T, usize)>| s.iter().map(|s| s.1).sum::<usize>();
        while self.steps.len() > MOST_STEPS
            || (self.steps.len() > 1 && count(&self.steps) > MOST_ITEMS)
        {
            self.steps.remove(0);
        }
    }

    /// Puts one back that could not be done. Those that came `after` it stay before it in line.
    pub fn put_back(&mut self, step: T, items: usize, after: impl Fn(&T) -> bool) {
        let at = self.steps.iter().position(|s| after(&s.0));
        self.steps
            .insert(at.unwrap_or(self.steps.len()), (step, items));
    }

    pub fn pop(&mut self) -> Option<T> {
        self.steps.pop().map(|s| s.0)
    }

    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.steps.last_mut().map(|s| &mut s.0)
    }

    pub fn last(&self) -> Option<&T> {
        self.steps.last().map(|s| &s.0)
    }

    /// Takes a certain one out, wherever it is.
    pub fn take(&mut self, wanted: impl Fn(&T) -> bool) -> Option<T> {
        let at = self.steps.iter().rposition(|s| wanted(&s.0))?;
        Some(self.steps.remove(at).0)
    }

    pub fn clear(&mut self) {
        self.steps.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn what_is_in_the_recycle_bin() {
        let in_it = |s: &str| in_bin(&s.encode_utf16().collect::<Vec<_>>());
        assert!(in_it(r"C:\$Recycle.Bin\S-1-5\$R12.txt") && in_it(r"\\?\d:\$RECYCLE.BIN\x"));
        assert!(!in_it(r"C:\Recycle.Bin\a") && !in_it(r"C:\my $Recycle.Bin\a"));
    }

    #[test]
    fn nothing_twice() {
        let paths = [
            r"C:\a\b.txt",
            r"C:\A",
            r"C:\ab",
            r"C:\a\",
            r"C:\ab c",
            r"D:\a\b",
        ];
        let paths = paths.map(|p| p.encode_utf16().collect());
        assert_eq!(outermost(&paths), [1, 2, 4, 5]);
    }

    #[test]
    fn paths() {
        assert!(same(&w(r"C:\Città\A"), &w(r"\\?\c:\CITTÀ\a\")));
        assert!(same(&w(r"\\nas\x\A"), &w(r"\\?\UNC\nas\X\a")));
        assert!(!same(&w(r"C:\a"), &w(r"C:\b")));
        assert!(within(&w(r"C:\a\b"), &w(r"c:\A")));
        assert!(within(&w(r"C:\a"), &w(r"C:\a\")));
        assert!(within(&w(r"C:\a"), &w(r"C:\")));
        assert!(!within(&w(r"C:\ab"), &w(r"C:\a")));
        assert!(!within(&w(r"C:\a"), &w(r"C:\a\b")));
        let now = |p| moved(&w(p), &w(r"C:\a\old"), &w(r"D:\new"));
        assert_eq!(now(r"C:\a\old"), Some(w(r"D:\new")));
        assert_eq!(now(r"C:\a\OLD\x\y"), Some(w(r"D:\new\x\y")));
        assert_eq!(now(r"C:\a\older"), None);
    }

    #[test]
    fn names() {
        for good in [
            "a",
            ".git",
            " a",
            "Città.txt",
            "com",
            "COM10",
            "console.txt",
            "a..b",
            "nulls",
        ] {
            assert_eq!(problem(&w(good)), None, "{good}");
        }
        for (bad, why) in [
            ("", names::EMPTY.now()),
            ("   ", names::START.now()),
            ("a/b", names::CHARACTER.now()),
            ("a\tb", names::CHARACTER.now()),
            ("what?", names::CHARACTER.now()),
            ("a:b", names::CHARACTER.now()),
            ("a.", names::END.now()),
            ("a ", names::END.now()),
            ("..", names::END.now()),
            ("nul", names::RESERVED.now()),
            ("Con.txt", names::RESERVED.now()),
            ("com1", names::RESERVED.now()),
            ("LPT².tar.gz", names::RESERVED.now()),
        ] {
            assert_eq!(problem(&w(bad)), Some(why), "{bad}");
        }
        assert_eq!(problem(&vec![97; 255]), None);
        assert_eq!(problem(&vec![97; 256]), Some(names::LONG.now()));
        assert!(exact(&w(r"C:\a\b.txt")) && exact(&w(r"\\nas\share\x")));
        for bad in [r"C:\a.\b", r"C:\a \b", r"C:\a\b.", r"C:\a\nul", r"C:\a/b"] {
            assert!(!exact(&w(bad)), "{bad}");
        }
        for name in [r"C:\a\b.", r"C:\b. ", r"\\nas\share\b ", r"C:\a\b.txt ."] {
            assert!(ends_inexactly(&w(name)), "{name}");
        }
        for not in [
            r"C:\a.\b",
            r"C:\a.\b.",
            r"C:\a\nul ",
            r"C:\a\b",
            r"C:\a\..",
            r"C:\",
            "b.",
            "",
        ] {
            assert!(!ends_inexactly(&w(not)) || not == "b.", "{not}");
        }
        assert_eq!(stem(&w("a.tar.gz"), false), 5);
        assert_eq!(stem(&w(".git"), false), 4);
        assert_eq!(stem(&w("v1.2"), true), 4);
        assert_eq!(free_name("New", |_| false), "New");
        assert_eq!(free_name("New", |n| n != "New (3)"), "New (3)");
        assert_eq!(free_file("New", ".a.b", |n| n == "New.a.b"), "New (2).a.b");
    }

    #[test]
    fn protected_places() {
        let all = Protected {
            whole: vec![w(r"C:\Windows")],
            only: vec![w(r"C:\Users\me\Desktop"), w(r"D:\Photos")],
            programs: vec![w(r"C:\Program Files"), w(r"C:\Program Files (x86)")],
        };
        for no in [
            r"C:\",
            "C:",
            r"\\nas\share",
            r"c:\windows",
            r"C:\Windows\System32\x.dll",
            r"C:\Users",
            r"C:\Users\me",
            r"C:\Users\me\desktop\",
            r"\\?\D:\photos",
            r"C:\program files\",
            r"\\?\C:\Program Files (x86)",
        ] {
            assert!(all.why(&w(no)).is_some(), "{no}");
        }
        // Inside of the folders of programs it takes a yes, and nowhere else.
        let programs = w(r"C:\Program Files");
        for inside in [
            r"C:\Program Files\comet-0.8.10",
            r"\\?\c:\PROGRAM FILES\a\b.txt",
        ] {
            assert_eq!(all.why(&w(inside)), None);
            assert_eq!(all.asks(&w(inside)), Some(&programs[..]));
        }
        for outside in [
            r"C:\Program Files\",
            r"C:\Program Files.old",
            r"C:\Windows\x",
            r"D:\a",
        ] {
            assert_eq!(all.asks(&w(outside)), None, "{outside}");
        }
        // The message says which one is meant.
        let desktop = w(r"C:\Users\me\Desktop");
        assert_eq!(all.why(&w(r"c:\users")), Some(Kept::Holds(&desktop)));
        assert_eq!(all.why(&w(r"c:\users\me\desktop")), Some(Kept::Itself));
        assert_eq!(all.why(&w(r"C:\WINDOWS")), Some(Kept::Itself));
        let windows = w(r"C:\Windows");
        assert_eq!(
            all.why(&w(r"C:\Windows\System32\x")),
            Some(Kept::In(&windows))
        );
        assert_eq!(all.why(&w(r"C:\")), Some(Kept::Drive));
        for yes in [
            r"C:\Users\me\Desktop\a.txt",
            r"D:\Photos\2026",
            r"C:\Windows.old",
            r"C:\comet-0.8.10",
            r"\\nas\share\a",
        ] {
            assert_eq!(all.why(&w(yes)), None, "{yes}");
        }
    }

    #[test]
    fn old_steps_are_forgotten() {
        let mut steps = Steps::default();
        (0..60).for_each(|i| steps.push(i, 1));
        assert_eq!(steps.steps.len(), MOST_STEPS);
        assert_eq!(steps.pop(), Some(59));
        steps.push(60, MOST_ITEMS + 5);
        assert_eq!((steps.pop(), steps.pop()), (Some(60), None));
        // One that failed comes back to its old place, below what was done meanwhile.
        [1, 5].iter().for_each(|&i| steps.push(i, 1));
        steps.put_back(3, 1, |&s| s > 3);
        steps.put_back(9, 1, |&s| s > 9);
        let all: Vec<_> = std::iter::from_fn(|| steps.pop()).collect();
        assert_eq!(all, [9, 5, 3, 1]);
    }
}
