//! What to tell 7-Zip, and what it answers.
//!
//! It never writes a file when unpacking: it gives the contents of all files as one stream, in the order of its list. Left
//! to itself it changes names and replaces files without a word.

use super::take::Entry;
use super::{Kind, Level, Time};

/// The same for every call: its answers and the lists in UTF-8, no questions, and `*` in a name is only a `*`.
const ALWAYS: [&str; 4] = ["-sccUTF-8", "-scsUTF-16LE", "-spd", "-y"];

/// What to say to make an archive of what is in `list`, seen from the folder it is started in, or to add to one. The path of the
/// archive comes last. With `stored` nothing is made smaller.
pub fn pack(kind: Kind, level: Level, stored: bool, list: &str) -> Vec<String> {
    let mut all: Vec<&str> = vec!["a"];
    // More threads or larger dictionaries take more memory than a PC with 8 GB can spare.
    all.extend(match (kind, level) {
        (Kind::Tar, _) => &["-ttar"][..],
        (Kind::Zip, _) if stored => &["-tzip", "-mcu=on", "-mx=0"],
        (Kind::SevenZip, _) if stored => &["-t7z", "-mx=0"],
        // Without `-mcu` it writes accents in the letters of this PC and does not say so.
        (Kind::Zip, Level::Fastest) => &["-tzip", "-mcu=on", "-mx=1"],
        (Kind::Zip, Level::Normal) => &["-tzip", "-mcu=on", "-mx=5"],
        (Kind::Zip, Level::Smallest) => &["-tzip", "-mcu=on", "-mx=9"],
        (Kind::SevenZip, Level::Fastest) => &["-t7z", "-mx=1"],
        (Kind::SevenZip, Level::Normal) => &["-t7z", "-mx=5", "-md=16m", "-mmt=2"],
        (Kind::SevenZip, Level::Smallest) => &["-t7z", "-mx=7", "-md=32m", "-mmt=2"],
    });
    all.extend(ALWAYS);
    // Files that are open in another program are taken too, as when copying. Only its progress is said.
    all.extend(["-ssw", "-bso0", "-bse2", "-bsp1"]);
    let list = format!("-i@{list}");
    all.push(&list);
    all.push("--");
    all.into_iter().map(str::to_owned).collect()
}

/// `-p` without a password: it then says at once that there is one, and does not ask.
fn reading(what: &'static str) -> Vec<&'static str> {
    [&[what][..], &ALWAYS, &["-p", "-bd"]].concat()
}

/// What to say to get the list. `utf8` is for ZIP files that do not say what their names are written in.
pub fn list(utf8: bool) -> Vec<&'static str> {
    let mut all = reading("l");
    all.extend(["-slt", "-ba"]);
    if utf8 {
        all.push("-mcp=65001");
    }
    all.push("--");
    all
}

/// What to say to get the contents of all files.
pub fn contents() -> Vec<&'static str> {
    let mut all = reading("x");
    all.extend(["-so", "--"]);
    all
}

/// A list of files for it. In quotes, or spaces at the ends of a name get lost. No name on Windows has quotes in it.
/// In UTF-16, because some versions (23.01 for one) refuse emoji in UTF-8.
pub fn list_file<'a>(names: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut all = String::new();
    for name in names {
        all.push('"');
        all += name;
        all += "\"\r\n";
    }
    all.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// How far it is, from what it writes over and over in one line: "  42% 3 + a.txt".
pub fn percent(said: &[u8]) -> Option<u8> {
    let end = said.iter().rposition(|&b| b == b'%')?;
    let digits = said[..end].iter().rev().take_while(|b| b.is_ascii_digit());
    let start = end - digits.count();
    // The name of a file can have such a number in it too, but not at the start of the line.
    let before = said[..start].iter().rev().find(|&&b| b != b' ');
    if before.is_some_and(|b| !matches!(b, 8 | b'\r' | b'\n')) {
        return percent(&said[..end]);
    }
    let number = std::str::from_utf8(&said[start..end]).ok()?;
    number.parse().ok().filter(|n| *n <= 100)
}

/// Whether what it complained about is a password.
pub fn wants_password(complaint: &str) -> bool {
    let words = ["Wrong password", "encrypted archive", "Break signaled"];
    words.iter().any(|w| complaint.contains(w))
}

/// Codes it ends with.
pub const NO_MEMORY: i32 = 8;

/// Reads the answer to `list`, line by line.
#[derive(Default)]
pub struct List {
    all: Vec<Entry>,
    open: Option<Entry>,
}

impl List {
    /// One line without its end. Between two entries there is an empty one.
    pub fn line(&mut self, line: &str) {
        if line.is_empty() {
            self.all.extend(self.open.take());
            return;
        }
        let Some((name, value)) = line.split_once(" =") else {
            return;
        };
        // Exactly one space is not part of it: names can begin with one.
        let value = value.strip_prefix(' ').unwrap_or(value);
        if name == "Path" {
            self.all.extend(self.open.take());
            self.open = Some(Entry {
                path: value.into(),
                ..Entry::default()
            });
            return;
        }
        let entry = self.open.get_or_insert_default();
        match name {
            "Folder" => entry.folder |= value == "+",
            "Size" => entry.size = value.parse().ok(),
            "Modified" => entry.time = time(value),
            "Encrypted" => entry.locked = value == "+",
            "CRC" => entry.crc = u32::from_str_radix(value, 16).ok(),
            "Symbolic Link" | "Hard Link" | "Copy Link" => entry.link |= !value.is_empty(),
            "Alternate Stream" => entry.link |= value == "+",
            "Attributes" | "Mode" => attributes(value, entry),
            _ => {}
        }
    }

    pub fn finish(mut self) -> Vec<Entry> {
        self.all.extend(self.open.take());
        self.all
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.open.is_none()
    }
}

/// Letters as on Windows, "RHDA", or as on Linux, "drwxr-xr-x", or both.
fn attributes(value: &str, entry: &mut Entry) {
    for word in value.split_whitespace() {
        let linux = word.len() >= 10 && word.is_ascii() && word[1..].contains(['-', 'x', 'w']);
        if linux {
            match word.as_bytes()[0] {
                b'd' => entry.folder = true,
                b'-' => {}
                _ => entry.link = true,
            }
        } else {
            entry.folder |= word.contains('D');
            // A place that leads somewhere else.
            entry.link |= word.contains('L');
        }
    }
}

/// "2026-12-28 10:01:02.1234567"; the time can be missing, and a Z at the end tells that it is not by our clock.
fn time(value: &str) -> Time {
    let (value, world) = match value.strip_suffix('Z') {
        Some(rest) => (rest, true),
        None => (value, false),
    };
    let (date, time) = value.split_once(' ').unwrap_or((value, "00:00:00"));
    let (time, rest) = time.split_once('.').unwrap_or((time, ""));
    let three = |s: &str, by| {
        let all: Vec<u32> = s.split(by).map_while(|n| n.parse().ok()).collect();
        <[u32; 3]>::try_from(all).ok()
    };
    let (Some(date), Some(time)) = (three(date, '-'), three(time, ':')) else {
        return Time::None;
    };
    let digits = rest.bytes().chain(std::iter::repeat(b'0')).take(7);
    let units = digits.fold(0, |n, d| n * 10 + (d.wrapping_sub(b'0') % 10) as u64);
    match Time::local(date, time, units) {
        Time::Local(t) if world => Time::World(t),
        time => time,
    }
}

/// Whether names were read as UTF-8 that are not: such letters stand for bytes that could not be understood.
pub fn garbled(all: &[Entry]) -> bool {
    let bad = |c: char| c == '\u{FFFD}' || ('\u{E000}'..='\u{F8FF}').contains(&c);
    all.iter().any(|e| e.path.contains(bad))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_list_is_understood() {
        let text = "Path = a = b\\ c\nFolder = -\nSize = 12\nPacked Size = 3\nModified = 2026-12-28 10:01:02.5000000\nAttributes = A\nEncrypted = -\nCRC = 0000ABCD\nMethod = Deflate\n\n\
                    Path =  first\nSize = 0\nModified = \nAttributes = D\nCRC = \nEncrypted = +\n\n\
                    Path = l\nFolder = -\nSize = 5\nMode = lrwxrwxrwx\nSymbolic Link = /etc\nHard Link = \n\n\
                    Path = d\nFolder = +\nSize = 0\nMode = drwxr-xr-x\nSymbolic Link = \nHard Link = \n\n\
                    Path = Data\nAttributes = A -rw-r--r--\nSize = 7\nPath = e\nAttributes = D_ drwxr-xr-x\n";
        let mut list = List::default();
        text.lines().for_each(|l| list.line(l));
        let all = list.finish();
        assert_eq!(all.len(), 6);
        assert_eq!(all[0].path, "a = b\\ c");
        assert_eq!((all[0].size, all[0].crc), (Some(12), Some(0xABCD)));
        let Time::Local(ticks) = all[0].time else {
            panic!()
        };
        assert_eq!(crate::archive::civil(ticks), [2026, 12, 28, 10, 1, 2]);
        assert_eq!(ticks % 10_000_000, 5_000_000);
        assert_eq!(all[1].path, " first");
        assert!(all[1].folder && all[1].locked && all[1].crc.is_none());
        assert!(all[2].link && !all[2].folder);
        assert!(all[3].folder && !all[3].link);
        assert!(!all[4].folder && !all[4].link);
        assert!(all[5].folder);
    }

    #[test]
    fn progress_is_found_among_names() {
        assert_eq!(percent(b"  0%\r    \r 42% 3 + a.txt"), Some(42));
        assert_eq!(percent(b" 42% 3 + 100% sure.txt"), Some(42));
        assert_eq!(percent(b"100%"), Some(100));
        assert_eq!(percent(b"\x08\x08\x08 7%"), Some(7));
        assert_eq!(percent(b"nothing"), None);
        assert_eq!(percent(b"999%"), None);
    }

    #[test]
    fn times_and_names() {
        assert_eq!(time("2026-12-28"), Time::local([2026, 12, 28], [0; 3], 0));
        assert!(matches!(time("2026-12-28 10:00:00Z"), Time::World(_)));
        assert_eq!(time("soon"), Time::None);
        assert_eq!(time(""), Time::None);
        let names = [" a ", "日本.txt"];
        let text = list_file(names.into_iter());
        let text: Vec<u16> = text
            .chunks(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(
            String::from_utf16_lossy(&text),
            "\" a \"\r\n\"日本.txt\"\r\n"
        );
        let named = |path: &str| Entry {
            path: path.into(),
            ..Entry::default()
        };
        assert!(garbled(&[named("a"), named("\u{FFFD}b")]));
        assert!(!garbled(&[named("è日")]));
    }

    #[test]
    fn what_it_is_told_ends_with_the_archive() {
        for kind in super::super::KINDS {
            for level in super::super::LEVELS {
                assert_eq!(pack(kind, level, false, "x").last().unwrap(), "--");
            }
        }
        assert!(list(true).contains(&"-mcp=65001") && !list(false).contains(&"-mcp=65001"));
        assert!(contents().contains(&"-p") && list(false).contains(&"-p"));
    }
}
