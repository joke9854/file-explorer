//! Compressing and extracting, as far as it does not need Windows. All of it works on lists and streams; what is written
//! and where is up to a `Sink`, which is `win/archiver.rs` in the program.
//!
//! There are two ways, 7-Zip and our own. Both end in the same two things: a list of what is in an archive, and
//! its contents as streams. So names, links, sizes and checksums are looked at here, whichever is at work.

pub mod names;
pub mod own;
pub mod seven;
pub mod take;
pub mod talk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zip,
    SevenZip,
    Tar,
}

pub const KINDS: [Kind; 3] = [Kind::Zip, Kind::SevenZip, Kind::Tar];

impl Kind {
    pub fn ending(self) -> &'static str {
        match self {
            Kind::Zip => ".zip",
            Kind::SevenZip => ".7z",
            Kind::Tar => ".tar",
        }
    }
}

/// How hard to try to make it small. The quickest one is always the first choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Fastest,
    Normal,
    Smallest,
}

pub const LEVELS: [Level; 3] = [Level::Fastest, Level::Normal, Level::Smallest];

/// Why something did not work. The window has the words for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The contents do not match what the archive says, or it ends too early.
    Damaged,
    Password,
    NoRoom,
    /// Only 7-Zip can do this, and it is not installed.
    NeedsSeven,
    /// Neither can do it.
    Unknown,
    Memory,
    /// These could not be read: the first one, and how many there are.
    Unread(String, u64),
    /// This changed or went away while it was being read.
    Changed(String),
    /// A name that cannot be in an archive.
    Name(String),
    /// Files with the same name from different folders.
    Twins(String),
    /// Only online. Reading it would download it.
    Online(String),
    /// The folder does not let us write.
    Denied,
    /// There was nothing to put in or take out.
    Empty,
    Stopped,
    /// Something else, in the words of Windows or as a number.
    Other(String),
}

pub type Result<T> = std::result::Result<T, Fault>;

/// When a file was last changed, in units of 100 ns since 1601 as Windows counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Time {
    #[default]
    None,
    /// By the clock on the wall.
    Local(u64),
    World(u64),
}

const SECOND: u64 = 10_000_000;
/// From 1601 to 1970.
const UNIX: i64 = 11_644_473_600;

impl Time {
    pub fn unix(seconds: i64) -> Time {
        let all = seconds
            .checked_add(UNIX)
            .and_then(|s| u64::try_from(s).ok());
        let all = all.and_then(|s| s.checked_mul(SECOND));
        all.filter(|&t| t > 0).map_or(Time::None, Time::World)
    }

    /// A date and time by the clock on the wall. `None` if there is no such day.
    pub fn local(date: [u32; 3], time: [u32; 3], units: u64) -> Time {
        let ([y, m, d], [h, min, s]) = (date, time);
        if !(1601..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return Time::None;
        }
        if h > 23 || min > 59 || s > 60 {
            return Time::None;
        }
        let days = days(y as i64, m as i64, d as i64) - days(1601, 1, 1);
        let seconds = days as u64 * 86400 + (h * 3600 + min * 60 + s) as u64;
        Time::Local(seconds * SECOND + units % SECOND)
    }
}

pub fn to_unix(ticks: u64) -> i64 {
    (ticks / SECOND) as i64 - UNIX
}

/// Days since the first of March of the year 0, so that leap days come last in a year.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 1
}

/// Year, month, day, hour, minute and second of such a number.
pub fn civil(ticks: u64) -> [u32; 6] {
    let seconds = ticks / SECOND;
    let day = (seconds / 86400) as i64 + days(1601, 1, 1);
    let mut y = (day * 400 + 399) / 146_097;
    while days(y, 3, 1) > day {
        y -= 1;
    }
    while days(y + 1, 3, 1) <= day {
        y += 1;
    }
    let rest = day - days(y, 3, 1);
    let m = (rest * 5 + 2) / 153;
    let d = rest - (m * 153 + 2) / 5 + 1;
    let (y, m) = if m < 10 { (y, m + 3) } else { (y + 1, m - 9) };
    let s = seconds % 86400;
    let [y, m, d, h, min, s] = [y as u64, m as u64, d as u64, s / 3600, s / 60 % 60, s % 60];
    [y, m, d, h, min, s].map(|n| n as u32)
}

/// Files of these kinds are compressed already. Trying again takes nearly all of the time and saves a hundredth or two.
const SMALL: [&str; 47] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "gif", "webp", "heic", "heif", "avif", "jxl", "cr3",
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "m2ts", "mts", "3gp", "flv",
    "mp3", "m4a", "aac", "ogg", "opus", "wma", "flac", "zip", "7z", "rar", "gz", "tgz", "bz2",
    "xz", "zst", "cab", "docx", "xlsx", "pptx", "apk", "epub", "msix",
];

pub fn is_small(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|n| n.1);
    end.is_some_and(|end| SMALL.iter().any(|s| s.eq_ignore_ascii_case(end)))
}

/// What is given to 7-Zip at once, by numbers, and whether that is only stored. It has one way for all files of a run. A second
/// run copies the archive of the first, so the smaller part comes first, and it is only worth it from some size on. `spare`
/// says whether there is room on the drive for both archives at the same time.
pub fn runs(sizes: &[(usize, u64, bool)], spare: bool) -> Vec<(Vec<usize>, bool)> {
    let (small, others): (Vec<_>, Vec<_>) = sizes.iter().partition(|s| s.2);
    let bytes = |part: &[(usize, u64, bool)]| part.iter().map(|s| s.1).sum::<u64>();
    let (some, rest) = (bytes(&small), bytes(&others));
    let numbers = |part: &[(usize, u64, bool)]| part.iter().map(|s| s.0).collect::<Vec<_>>();
    if others.is_empty() {
        return vec![(numbers(&small), true)];
    }
    if small.is_empty() || some < WORTH || !spare {
        return vec![(numbers(sizes), false)];
    }
    let mut all = vec![(numbers(&small), true), (numbers(&others), false)];
    if rest < some {
        all.reverse();
    }
    all
}

const WORTH: u64 = 32 << 20;

// Which files are archives --------------------------------------------------

/// How an archive has to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Zip,
    Tar,
    /// A TAR in something that makes it smaller. If `ours`, we can read it without 7-Zip.
    Packed {
        ours: bool,
    },
    /// One file, made smaller, without a name of its own.
    Single {
        ours: bool,
    },
    /// Whatever only 7-Zip knows.
    Other,
}

const FORMS: [(&str, Form); 28] = [
    (".tar.gz", Form::Packed { ours: true }),
    (".tgz", Form::Packed { ours: true }),
    (".tar.bz2", Form::Packed { ours: false }),
    (".tbz2", Form::Packed { ours: false }),
    (".tbz", Form::Packed { ours: false }),
    (".tar.xz", Form::Packed { ours: false }),
    (".txz", Form::Packed { ours: false }),
    (".tar.zst", Form::Packed { ours: false }),
    (".tzst", Form::Packed { ours: false }),
    (".tar.lzma", Form::Packed { ours: false }),
    (".zip.001", Form::Other),
    (".7z.001", Form::Other),
    (".zip", Form::Zip),
    (".tar", Form::Tar),
    (".7z", Form::Other),
    (".rar", Form::Other),
    (".cab", Form::Other),
    (".arj", Form::Other),
    (".lzh", Form::Other),
    (".lha", Form::Other),
    (".cpio", Form::Other),
    (".iso", Form::Other),
    (".gz", Form::Single { ours: true }),
    (".bz2", Form::Single { ours: false }),
    (".xz", Form::Single { ours: false }),
    (".zst", Form::Single { ours: false }),
    (".lzma", Form::Single { ours: false }),
    (".z", Form::Single { ours: false }),
];

/// What the name of a file says about it, and how much of the name is before the ending.
pub fn form(name: &str) -> Option<(Form, usize)> {
    let ends = |end: &str| {
        let at = name.len().checked_sub(end.len()).filter(|&at| at > 0)?;
        let rest = name.get(at..)?;
        rest.eq_ignore_ascii_case(end).then_some(at)
    };
    let mut all = FORMS.iter();
    all.find_map(|&(end, form)| Some((form, ends(end)?)))
}

/// The name for the folder that an archive goes to.
pub fn base(name: &str) -> &str {
    let base = form(name).map_or(name, |(_, at)| &name[..at]);
    // The parts of a large one are "name.part1.rar" and so on.
    let part = base.rsplit_once('.').filter(|(start, end)| {
        let number = end.get(..4).filter(|p| p.eq_ignore_ascii_case("part"));
        let digits = number.and(end.get(4..)).unwrap_or_default();
        !start.is_empty() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
    });
    part.map_or(base, |(start, _)| start)
}

/// The name of a new archive for these items, without the ending. `folder` is where they are.
pub fn title(items: &[(String, bool)], folder: Option<&str>) -> String {
    let title = match (items, folder) {
        ([(name, true)], _) => name.as_str(),
        ([(name, false), ..], None) | ([(name, false)], _) => match name.rfind('.') {
            Some(dot) if dot > 0 => &name[..dot],
            _ => name,
        },
        (_, Some(folder)) => folder,
        ([(name, true), ..], None) => name,
        ([], None) => "",
    };
    names::allowed(title).0
}

// Room ----------------------------------------------------------------------

/// This much stays free on a drive, so that nothing else runs into trouble: 1 % of it, but at most 256 MB.
pub fn kept_free(drive: u64) -> u64 {
    (drive / 100).min(256 << 20)
}

/// Whether so many bytes in so many files fit.
pub fn fits(bytes: u64, files: u64, free: u64, drive: u64) -> bool {
    // A file takes at least one cluster, and something in the list of its folder.
    let more = files.saturating_mul(4096).min(free / 2);
    let need = bytes.saturating_add(more);
    need <= free.saturating_sub(kept_free(drive))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_small_already_is_only_stored() {
        assert!(is_small("a/IMG_1.JPG") && is_small("b.tar.gz"));
        assert!(!is_small("a.jpg.txt") && !is_small("jpg") && !is_small("a.bmp"));
        let mb = 1 << 20;
        let all = [(0, 100 * mb, true), (1, mb, false), (2, 0, false)];
        assert_eq!(runs(&all, true), [(vec![1, 2], false), (vec![0], true)]);
        assert_eq!(runs(&all, false), [(vec![0, 1, 2], false)]);
        assert_eq!(runs(&all[..1], false), [(vec![0], true)]);
        assert_eq!(runs(&all[1..], true), [(vec![1, 2], false)]);
        let few = [(0, mb, true), (1, 100 * mb, false)];
        assert_eq!(runs(&few, true), [(vec![0, 1], false)]);
        let most = [(0, 40 * mb, true), (1, 100 * mb, false)];
        assert_eq!(runs(&most, true), [(vec![0], true), (vec![1], false)]);
    }

    #[test]
    fn dates_there_and_back() {
        let times = [
            ([1601, 1, 1], [0, 0, 0]),
            ([1980, 1, 1], [0, 0, 0]),
            ([1999, 12, 31], [23, 59, 58]),
            ([2000, 2, 29], [12, 0, 0]),
            ([2024, 2, 29], [1, 2, 3]),
            ([2026, 3, 1], [0, 0, 0]),
            ([2100, 2, 28], [23, 0, 1]),
        ];
        for (date, time) in times {
            let Time::Local(ticks) = Time::local(date, time, 0) else {
                panic!("{date:?}")
            };
            let [y, m, d, h, min, s] = civil(ticks);
            assert_eq!(([y, m, d], [h, min, s]), (date, time));
        }
        // What Windows says for the first of January 1970.
        let unix = Time::local([1970, 1, 1], [0, 0, 0], 0);
        assert_eq!(unix, Time::Local(116_444_736_000_000_000));
        assert_eq!(Time::unix(0), Time::World(116_444_736_000_000_000));
        assert_eq!(to_unix(116_444_736_000_000_000), 0);
        assert_eq!(Time::local([2026, 13, 1], [0, 0, 0], 0), Time::None);
        assert_eq!(Time::unix(i64::MAX), Time::None);
        assert_eq!(Time::unix(i64::MIN), Time::None);
    }

    #[test]
    fn archives_are_known_by_their_names() {
        let is = |name: &str| form(name).map(|f| f.0);
        assert_eq!(is("Foto.ZIP"), Some(Form::Zip));
        assert_eq!(is("a.tar.gz"), Some(Form::Packed { ours: true }));
        assert_eq!(is("a.gz"), Some(Form::Single { ours: true }));
        assert_eq!(is("a.rar"), Some(Form::Other));
        assert_eq!(is(".zip"), None);
        assert_eq!(is("zip"), None);
        assert_eq!(is("report.docx"), None);
        assert_eq!(is("è"), None);
        for (name, wanted) in [
            ("Foto.zip", "Foto"),
            ("a.b.tar.gz", "a.b"),
            ("Film.part01.rar", "Film"),
            ("Film.partly.rar", "Film.partly"),
            ("x.7z.001", "x"),
            ("日本語.7z", "日本語"),
        ] {
            assert_eq!(base(name), wanted);
        }
    }

    #[test]
    fn a_new_archive_is_named_after_what_is_in_it() {
        let item = |name: &str, folder| (name.to_owned(), folder);
        assert_eq!(title(&[item("a.b.txt", false)], Some("Docs")), "a.b");
        assert_eq!(title(&[item("a.b", true)], Some("Docs")), "a.b");
        assert_eq!(title(&[item(".gitignore", false)], None), ".gitignore");
        let two = [item("a.txt", false), item("b", true)];
        assert_eq!(title(&two, Some("Docs")), "Docs");
        assert_eq!(title(&two, None), "a");
        // The name of a drive is none for a file.
        assert_eq!(title(&two, Some("D:")), "D_");
    }

    #[test]
    fn room_is_left_on_the_drive() {
        let gb = 1 << 30;
        assert!(fits(gb, 1, 2 * gb, 100 * gb));
        assert!(!fits(2 * gb, 1, 2 * gb, 100 * gb));
        assert!(!fits(u64::MAX, u64::MAX, 2 * gb, 100 * gb));
        // A small stick is not refused for a small file.
        assert!(fits(1 << 20, 1, 8 << 20, 16 << 20));
    }
}
