//! What Windows and other programs add to the right-click menu, and which of it is shown directly.
//!
//! The process that asks them (`win/menu/maker.rs`) sends a list. What is ours or has a row of its own does not come with it.

use crate::messages::Pixels;

/// No picture in a menu is larger.
pub const LARGEST: u32 = 256;
/// The menu with the programs for a file, which is not one of Windows, and that for new files.
pub const OPEN_WITH: u32 = 0x4_0000;
pub const NEW: u32 = 0x5_0000;
/// So many are shown directly by themselves, until the person has chosen in the settings.
const DIRECT: usize = 3;
/// So many are remembered for the settings.
const MOST: usize = 60;

/// An entry in the menu of Windows. One without a title is a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub number: u32,
    /// As it is shown, without the marks for keys.
    pub title: String,
    /// Its name that is the same in every language, or that of the first entry in its menu, if there is any.
    pub verb: String,
    pub picture: Option<Pixels>,
    pub grey: bool,
    pub ticked: bool,
    /// It opens a menu.
    pub menu: bool,
}

/// Entries of Windows that have rows of their own in our menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    OpenWith,
    Admin,
    Eject,
    Share,
    Properties,
}

const KNOWN: [(&str, Known); 5] = [
    ("openas", Known::OpenWith),
    ("runas", Known::Admin),
    ("eject", Known::Eject),
    ("windows.modernshare", Known::Share),
    ("properties", Known::Properties),
];

impl Known {
    pub fn of(verb: &str) -> Option<Known> {
        let verb = verb.trim();
        let found = KNOWN.iter().find(|k| k.0.eq_ignore_ascii_case(verb));
        found.map(|k| k.1)
    }

    pub fn number(self) -> u8 {
        KNOWN.iter().position(|k| k.1 == self).unwrap_or(0) as u8
    }

    pub fn numbered(number: u8) -> Option<Known> {
        KNOWN.get(number as usize).map(|k| k.1)
    }
}

/// Whether we copy the path ourselves, so that it need not be there twice.
pub fn copies_path(verb: &str) -> bool {
    verb.trim().eq_ignore_ascii_case("copyaspath")
}

/// What else belongs to Windows and is not of a program.
const OF_WINDOWS: [&str; 26] = [
    "open",
    "opennewwindow",
    "opennewprocess",
    "print",
    "printto",
    "edit",
    "extract",
    "find",
    "explore",
    "format",
    "link",
    "pintohome",
    "pintohomefile",
    "pintostartscreen",
    "previousversions",
    "rotate90",
    "rotate270",
    "runasuser",
    "setdesktopwallpaper",
    "troubleshoot",
    "encrypt-bde",
    "encrypt-bde-elev",
    "manage-bde",
    "manage-bde-elev",
    "unlock-bde",
    "resume-bde",
];

/// What a program has drawn of its picture into a strip three times as wide as high, with its place in the middle: many draw
/// to the left of it. Nothing if it has drawn nothing. Old programs do not say how solid their points are.
pub fn drawn_part(strip: &[u8], side: usize) -> Option<Vec<u8>> {
    let points = strip.as_chunks::<4>().0;
    let wide = 3 * side;
    if side == 0 || points.len() != wide * side {
        return None;
    }
    let filled = |x: &usize| (0..side).any(|y| points[y * wide + x] != [0; 4]);
    let first = (0..wide).find(filled)?;
    let last = (0..wide).rev().find(filled)?;
    let from = match first / side == last / side {
        true => first / side * side,
        false => first.min(wide - side),
    };
    let solid = points.iter().any(|p| p[3] != 0);
    let mut out = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for p in &points[y * wide + from..][..side] {
            let alpha = if solid || *p == [0; 4] { p[3] } else { 255 };
            out.extend([p[0], p[1], p[2], alpha]);
        }
    }
    Some(out)
}

/// A title as Windows keeps it, with "&" before the letter for a key and the keys after a tab.
pub fn plain(title: &str) -> String {
    let title = title.split('\t').next().unwrap_or_default();
    let mut out = String::with_capacity(title.len());
    let mut marked = false;
    for c in title.chars() {
        if c == '&' && !marked {
            marked = true;
            continue;
        }
        marked = false;
        out.push(c);
    }
    // In some languages the letter stands in brackets at the end.
    let end = title.trim_end().trim_end_matches('.');
    if let Some(start) = end.rfind("(&").filter(|s| end[*s..].chars().count() == 4) {
        let cut = plain(&end[..start]);
        return cut.trim_end().to_string();
    }
    out.trim().to_string()
}

impl Offer {
    pub fn is_line(&self) -> bool {
        self.title.is_empty()
    }

    /// Whether it is from a program and not from Windows, as far as that can be told: with a picture, or a name that is not
    /// one of Windows.
    pub fn of_program(&self) -> bool {
        let known = |v: &&str| self.verb.eq_ignore_ascii_case(v);
        if self.is_line() || OF_WINDOWS.iter().any(known) {
            return false;
        }
        // "Send to" and "Give access to" of Windows are menus and have neither. What is no menu can only be of a program.
        self.picture.is_some() || !self.verb.is_empty() || !self.menu
    }

    /// What it is known by from one time to the next. The name of the file is not part of it.
    fn key(&self, file: &str) -> String {
        if self.menu || self.verb.is_empty() {
            return without(&self.title, file);
        }
        self.verb.to_lowercase()
    }
}

/// A title without the name of the file in it, such as "Add to "name.zip"".
fn without(title: &str, file: &str) -> String {
    if file.is_empty() {
        return title.to_string();
    }
    let stem = file.rsplit_once('.').map_or(file, |f| f.0);
    let mut title = title.replace(file, "\u{2026}");
    // A short one could be part of a word.
    if stem.chars().count() > 2 {
        title = title.replace(stem, "\u{2026}");
    }
    title
}

/// A program that has been in the menu before, for the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub key: String,
    pub title: String,
    pub direct: bool,
}

/// Remembers those that are new. Returns whether there were any. The first ones are shown directly, but after the person has
/// `chosen` nothing is any more by itself.
pub fn learn(programs: &mut Vec<Program>, offers: &[Offer], file: &str, chosen: bool) -> bool {
    let before = programs.len();
    for offer in offers.iter().filter(|o| o.of_program()) {
        let key = offer.key(file);
        if programs.len() >= MOST || key.is_empty() || programs.iter().any(|p| p.key == key) {
            continue;
        }
        let direct = !chosen && programs.iter().filter(|p| p.direct).count() < DIRECT;
        programs.push(Program {
            key,
            title: without(&offer.title, file),
            direct,
        });
    }
    programs.len() > before
}

/// The places of those that are shown directly, in the order that was chosen, and of all others as Windows has them, with
/// lines only between two entries.
pub fn sorted(programs: &[Program], offers: &[Offer], file: &str) -> (Vec<usize>, Vec<usize>) {
    let mut direct = Vec::new();
    for program in programs.iter().filter(|p| p.direct) {
        let all = 0..offers.len();
        direct
            .extend(all.filter(|&i| offers[i].of_program() && offers[i].key(file) == program.key));
    }
    let mut rest: Vec<usize> = Vec::new();
    for (i, offer) in offers.iter().enumerate() {
        let line = |r: &Vec<usize>| r.last().is_none_or(|&l| offers[l].is_line());
        if !(direct.contains(&i) || offer.is_line() && line(&rest)) {
            rest.push(i);
        }
    }
    rest.pop_if(|i| offers[*i].is_line());
    (direct, rest)
}

/// Shows so many directly: the next ones in the list are added, or the last ones taken away.
pub fn show_directly(programs: &mut [Program], wanted: usize) {
    let mut now = programs.iter().filter(|p| p.direct).count();
    for p in programs.iter_mut().filter(|p| !p.direct) {
        if now < wanted {
            p.direct = true;
            now += 1;
        }
    }
    for p in programs.iter_mut().rev().filter(|p| p.direct) {
        if now > wanted {
            p.direct = false;
            now -= 1;
        }
    }
}

/// For the settings file.
pub fn write(programs: &[Program], out: &mut String) {
    for p in programs {
        let way = if p.direct { "direct" } else { "more" };
        let clean = |t: &str| t.replace(char::is_control, " ");
        *out += &format!("program {way} {}\t{}\n", clean(&p.key), clean(&p.title));
    }
}

pub fn read(programs: &mut Vec<Program>, line: &str) {
    let Some((way, rest)) = line.split_once(' ') else {
        return;
    };
    let Some((key, title)) = rest.split_once('\t') else {
        return;
    };
    let new = !programs.iter().any(|p| p.key == key) && programs.len() < MOST;
    if new && !key.is_empty() && !title.is_empty() && matches!(way, "direct" | "more") {
        programs.push(Program {
            key: key.to_string(),
            title: title.to_string(),
            direct: way == "direct",
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(title: &str, verb: &str) -> Offer {
        Offer {
            title: title.into(),
            verb: verb.into(),
            ..Offer::default()
        }
    }

    #[test]
    fn titles_lose_what_is_only_for_keys() {
        for (from, to) in [
            ("Open wit&h...", "Open with..."),
            ("Cu&t\tCtrl+X", "Cut"),
            ("This && that", "This & that"),
            ("開く(&O)", "開く"),
            ("開く(&O)...", "開く"),
            ("Edit (all)", "Edit (all)"),
            ("", ""),
            ("&", ""),
        ] {
            assert_eq!(plain(from), to, "{from}");
        }
    }

    #[test]
    fn a_picture_is_found_where_a_program_drew_it() {
        let side = 4;
        let strip = |from: usize, alpha: u8| {
            let mut all = vec![0u8; 3 * side * side * 4];
            for y in 0..side {
                for x in from..from + side {
                    let at = (y * 3 * side + x) * 4;
                    all[at..at + 4].copy_from_slice(&[9, 8, 7, alpha]);
                }
            }
            all
        };
        let whole = [9, 8, 7, 255].repeat(side * side);
        for from in [0, side, side + 2, 2 * side] {
            assert_eq!(drawn_part(&strip(from, 0), side), Some(whole.clone()));
            assert_eq!(drawn_part(&strip(from, 255), side), Some(whole.clone()));
        }
        assert_eq!(drawn_part(&[0; 3 * 16 * 4], side), None);
        assert_eq!(drawn_part(&[], side), None);
        assert_eq!(drawn_part(&[], 0), None);
    }

    #[test]
    fn known_ones_are_found_by_name() {
        assert_eq!(Known::of("Properties"), Some(Known::Properties));
        assert_eq!(Known::of("Windows.ModernShare"), Some(Known::Share));
        assert_eq!(Known::of(""), None);
        for (_, known) in KNOWN {
            assert_eq!(Known::numbered(known.number()), Some(known));
        }
        assert_eq!(Known::numbered(99), None);
    }

    #[test]
    fn programs_are_told_from_windows() {
        assert!(offer("Open with Code", "VSCode").of_program());
        assert!(!offer("Print", "Print").of_program());
        // "Give access to" and "Send to" have neither a picture nor a name.
        let mut send = offer("Send to", "");
        send.menu = true;
        assert!(!send.of_program());
        // Microsoft Defender had neither for us, and could not be chosen.
        assert!(offer("Scan with Microsoft Defender…", "").of_program());
        let mut pictured = offer("Scan", "");
        pictured.picture = Some(Pixels {
            width: 1,
            height: 1,
            bytes: vec![0; 4],
        });
        assert!(pictured.of_program());
        assert!(!Offer::default().of_program());
    }

    #[test]
    fn the_first_are_shown_directly_and_the_choice_stays() {
        let offers = [
            offer("Print", "print"),
            offer("7-Zip", "SevenZip"),
            offer("", ""),
            offer("Edit with Notepad++", "npp"),
            offer("Add to \"photo.zip\"", "zip"),
            offer("Scan", "scan"),
            offer("", ""),
            offer("", ""),
            Offer {
                menu: true,
                ..offer("Send to", "")
            },
            offer("", ""),
        ];
        let mut programs = Vec::new();
        assert!(learn(&mut programs, &offers, "photo.jpg", false));
        assert!(!learn(&mut programs, &offers, "photo.jpg", false));
        let direct: Vec<_> = programs.iter().map(|p| p.direct).collect();
        assert_eq!(direct, [true, true, true, false]);
        assert_eq!(programs[2].title, "Add to \"\u{2026}.zip\"");
        let (first, rest) = sorted(&programs, &offers, "photo.jpg");
        assert_eq!(first, [1, 3, 4]);
        assert_eq!(rest, [0, 2, 5, 6, 8]);
        show_directly(&mut programs, 4);
        assert!(programs.iter().all(|p| p.direct));
        show_directly(&mut programs, 1);
        assert!(programs[0].direct && !programs[1].direct);
        show_directly(&mut programs, 3);
        programs.swap(0, 3);
        programs[0].direct = true;
        programs[1].direct = false;
        let (first, rest) = sorted(&programs, &offers, "photo.jpg");
        assert_eq!(first, [5, 4, 1]);
        assert_eq!(rest, [0, 2, 3, 6, 8]);
        assert_eq!(sorted(&programs, &[], ""), (vec![], vec![]));
    }

    #[test]
    fn nothing_is_chosen_after_the_person_has() {
        let mut programs = Vec::new();
        learn(&mut programs, &[offer("One", "one")], "", false);
        programs[0].direct = false;
        let more = [offer("One", "one"), offer("Two", "two")];
        assert!(learn(&mut programs, &more, "", true));
        assert_eq!(programs.len(), 2);
        assert!(programs.iter().all(|p| !p.direct));
    }

    #[test]
    fn a_menu_is_known_whatever_the_file_is_called() {
        let mut zip = offer("Pack holiday", "");
        zip.menu = true;
        zip.verb = "packs".into();
        let mut programs = Vec::new();
        learn(
            &mut programs,
            std::slice::from_ref(&zip),
            "holiday.txt",
            false,
        );
        zip.title = "Pack work".into();
        assert!(!learn(&mut programs, &[zip], "work.txt", false));
    }

    #[test]
    fn the_file_keeps_them() {
        let mut programs = Vec::new();
        learn(
            &mut programs,
            &[offer("A\tb", "x y"), offer("Zwei", "z")],
            "",
            false,
        );
        programs[1].direct = false;
        let mut out = String::new();
        write(&programs, &mut out);
        let mut back = Vec::new();
        for line in out
            .lines()
            .chain(["program", "program direct", "program odd a\tb"])
        {
            read(
                &mut back,
                line.strip_prefix("program").unwrap().trim_start(),
            );
        }
        programs[0].title = "A b".into();
        assert_eq!(back, programs);
    }
}
