//! What Windows notes beside each file in the Recycle Bin. A deleted file lies there under a made-up name, `$RABC123.txt`, and beside it
//! is a small one, `$IABC123.txt`, that says what it was called, where it was, when it was deleted and how large it is.
//! These notes are only read. (Adapted from Glint's `recycle.rs`, MIT: see `licences/glint.txt`.)

use crate::frame::{Columns, Set};
use crate::guard;
use crate::listing::{Column, Dirs, Order, folder_of, last_part};

/// What the note about a deleted file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// Of a folder it is everything that is in it.
    pub size: u64,
    /// In Windows' unit, as in `Facts`.
    pub deleted: u64,
    /// The whole path that it had.
    pub was: Vec<u16>,
}

/// The largest note there can be: a path of the greatest length that Windows knows.
pub const LARGEST: u64 = 28 + 2 * 0x8000;

/// Reads a note. Windows Vista to 8.1 kept 260 characters for the path, later ones say first how long it is.
/// `None` if it is broken or of a kind that is not known.
pub fn read(note: &[u8]) -> Option<Note> {
    let number = |at: usize| Some(u64::from_le_bytes(note.get(at..at + 8)?.try_into().ok()?));
    let (size, deleted) = (number(8)?, number(16)?);
    let path = match number(0)? {
        1 => note.get(24..24 + 520)?,
        2 => {
            let length = u32::from_le_bytes(note.get(24..28)?.try_into().ok()?) as usize;
            note.get(28..length.checked_mul(2)?.checked_add(28)?)?
        }
        _ => return None,
    };
    let units = path
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&u| u16::from_le_bytes(u));
    let was: Vec<u16> = units.take_while(|&u| u != 0).collect();
    // Only a whole path says where it was. Nothing is ever put anywhere else because of a strange note.
    let begins = matches!(was[..], [_, 0x3a, 0x5c, ..] | [0x5c, 0x5c, ..]);
    let whole = begins && guard::exact(&was) && !guard::root(&was) && !last_part(&was).is_empty();
    whole.then_some(Note { size, deleted, was })
}

/// Whether this is the name of a deleted file or folder, or that of the note about one. What comes behind it is the same for both.
pub fn part_of(name: &[u16]) -> Option<(bool, &[u16])> {
    let (start, rest) = name.split_at_checked(2)?;
    let letter = (start[0] == b'$' as u16).then_some(start[1])?;
    match u8::try_from(letter).ok()? {
        b'R' | b'r' => Some((true, rest)),
        b'I' | b'i' => Some((false, rest)),
        _ => None,
    }
}

/// Whether a path is that of a deleted file or folder itself, and not of something in one: `C:\$Recycle.Bin\S-1-5…\$RABC123.txt`.
pub fn is_deleted(path: &[u16]) -> bool {
    let path = guard::folded(path);
    let (person, name) = (folder_of(&path), last_part(&path));
    let bin = folder_of(person);
    let its = matches!(part_of(name), Some((true, _)));
    let there = last_part(bin)
        .iter()
        .copied()
        .eq("$RECYCLE.BIN".encode_utf16());
    let of_a_person = last_part(person).starts_with(&[b'S' as u16, b'-' as u16]);
    its && there && of_a_person && guard::root(folder_of(bin))
}

/// The columns that are nowhere else.
pub const ONLY: [Column; 2] = [Column::Where, Column::Deleted];

/// The columns there are in the Recycle Bin.
pub const COLUMNS: [Column; 5] = [
    Column::Name,
    Column::Where,
    Column::Deleted,
    Column::Type,
    Column::Size,
];

/// Those that it has until someone chooses others.
pub fn columns() -> Columns {
    Columns {
        set: Some(Set::of(COLUMNS)),
        ..Columns::default()
    }
}

/// The latest first, folders among the files.
pub fn order() -> Order {
    Order {
        by: Column::Deleted,
        descending: true,
        dirs: Dirs::Mixed,
        group: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn note(version: u64, path: &str) -> Vec<u8> {
        let mut out: Vec<u8> = [version, 1234, 99]
            .iter()
            .flat_map(|n| n.to_le_bytes())
            .collect();
        let mut path = w(path);
        path.push(0);
        match version {
            1 => path.resize(260, 0),
            _ => out.extend((path.len() as u32).to_le_bytes()),
        }
        out.extend(path.iter().flat_map(|c| c.to_le_bytes()));
        out
    }

    #[test]
    fn both_kinds_of_notes() {
        for version in [1, 2] {
            let n = read(&note(version, r"C:\Foto\è 🌊.jpg")).unwrap();
            assert_eq!(
                (n.size, n.deleted, n.was),
                (1234, 99, w(r"C:\Foto\è 🌊.jpg"))
            );
        }
    }

    #[test]
    fn broken_notes_say_nothing() {
        let good = note(2, r"C:\a.txt");
        for end in 0..good.len() {
            // Without only the zero at the end, or a part of it, it says it is longer than it is.
            assert_eq!(read(&good[..end]), None, "{end}");
        }
        assert_eq!(read(&note(3, r"C:\a.txt")), None);
        let mut long = good.clone();
        long[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(read(&long), None);
        for path in [
            "",
            r"a.txt",
            r"C:\",
            r"C:\a\..\b",
            r"\a.txt",
            r"x\a.txt",
            r"C:\a. ",
        ] {
            assert_eq!(read(&note(2, path)), None, "{path}");
        }
    }

    #[test]
    fn names_in_the_bin() {
        assert_eq!(part_of(&w("$RAB12.txt")), Some((true, &w("AB12.txt")[..])));
        assert_eq!(part_of(&w("$IAB12.txt")), Some((false, &w("AB12.txt")[..])));
        for other in ["desktop.ini", "$", "", "$X1", "R$1"] {
            assert_eq!(part_of(&w(other)), None, "{other}");
        }
    }

    #[test]
    fn only_deleted_files_themselves() {
        let is = |p: &str| is_deleted(&w(p));
        assert!(is(r"C:\$Recycle.Bin\S-1-5-21-1\$RAB.txt") && is(r"V:\$RECYCLE.BIN\S-1-5\$R1"));
        for other in [
            r"C:\$Recycle.Bin\S-1-5\$IAB.txt",
            r"C:\$Recycle.Bin\S-1-5\$RAB\inside.txt",
            r"C:\$Recycle.Bin\S-1-5\$RAB\$Rinside.txt",
            r"C:\$Recycle.Bin\$RAB.txt",
            r"C:\folder\$Recycle.Bin\S-1-5\$RAB.txt",
            r"C:\Foto\$RAB.txt",
        ] {
            assert!(!is(other), "{other}");
        }
    }
}
