//! Showing the start of a text file: finding out whether it is text and how it is written, and
//! dividing it into rows. Letters are all equally wide, so that rows need no measuring.

use std::borrow::Cow;
use std::ops::Range;

/// So much is read of a file. Longer ones are shown up to here.
pub const MOST_BYTES: usize = 512 << 10;
/// How far a tab goes, in letters.
pub const TAB: usize = 4;

/// How the letters of a file are written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// Two bytes each, with the lower one first or last.
    Utf16 {
        big: bool,
    },
    /// The older way, with one byte for a letter, which depends on the language of Windows.
    Old,
}

/// Recognises text by its first bytes, and says how many of them only mark the encoding.
/// `None` if it is no text.
pub fn recognise(bytes: &[u8]) -> Option<(Encoding, usize)> {
    match bytes {
        // The mark of UTF-32 starts like that of UTF-16, but nobody uses that for files.
        [0xFF, 0xFE, 0, 0, ..] => return None,
        [0xEF, 0xBB, 0xBF, rest @ ..] => return sound(rest).then_some((Encoding::Utf8, 3)),
        [0xFF, 0xFE, ..] => return Some((Encoding::Utf16 { big: false }, 2)),
        [0xFE, 0xFF, ..] => return Some((Encoding::Utf16 { big: true }, 2)),
        _ => {}
    }
    if bytes.contains(&0) {
        // Western text in UTF-16 has a zero in every second byte.
        let pairs = bytes.as_chunks::<2>().0;
        let zeros = |n: usize| pairs.iter().filter(|p| p[n] == 0).count();
        let (first, second) = (zeros(0), zeros(1));
        let mostly = |n: usize| pairs.len() >= 2 && n * 10 >= pairs.len() * 7;
        let big = first > second;
        if !mostly(first.max(second)) || first.min(second) > 0 {
            return None;
        }
        let units: Vec<u8> = pairs.iter().map(|p| p[big as usize]).collect();
        return sound(&units).then_some((Encoding::Utf16 { big }, 0));
    }
    if !sound(bytes) {
        return None;
    }
    let utf8 = match std::str::from_utf8(bytes) {
        Ok(_) => true,
        // The part that was read may end in the middle of a letter.
        Err(e) => e.error_len().is_none() && e.valid_up_to() > 0,
    };
    if utf8 {
        return Some((Encoding::Utf8, 0));
    }
    // Most letters are plain ones in any language that uses such a file here.
    let odd = bytes.iter().filter(|b| **b >= 0x80).count();
    (odd * 10 <= bytes.len() * 4).then_some((Encoding::Old, 0))
}

/// Whether there are only characters that belong in a text.
fn sound(bytes: &[u8]) -> bool {
    // Tab, new line, new page, and the start of a colour in what programs print.
    let odd = |b: &&u8| **b < 0x20 && !matches!(**b, 9 | 10 | 12 | 13 | 27);
    bytes.iter().filter(odd).count() == 0
}

/// Turns the bytes after the mark into characters. `old` does so for the older encodings.
pub fn decode(bytes: &[u8], encoding: Encoding, old: impl Fn(&[u8]) -> Vec<u16>) -> Vec<u16> {
    let units = match encoding {
        Encoding::Utf8 => {
            let end = match std::str::from_utf8(bytes) {
                // Leaves out half a letter at the end.
                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                _ => bytes.len(),
            };
            let text: Cow<str> = String::from_utf8_lossy(&bytes[..end]);
            text.encode_utf16().collect()
        }
        Encoding::Utf16 { big } => {
            let pairs = bytes.as_chunks::<2>().0.iter();
            let unit = |p: &[u8; 2]| match big {
                true => u16::from_be_bytes(*p),
                false => u16::from_le_bytes(*p),
            };
            pairs.map(unit).collect()
        }
        Encoding::Old => old(bytes),
    };
    // What cannot be seen would only confuse, such as marks that turn the direction around.
    let hidden = |c: u16| {
        (c < 0x20 && !matches!(c, 9 | 10 | 13))
            || matches!(c, 0x7F | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFEFF)
    };
    units.into_iter().filter(|c| !hidden(*c)).collect()
}

/// A text divided into rows.
#[derive(Default)]
pub struct Page {
    units: Vec<u16>,
    /// Where each row starts and ends, without the character that ends the line.
    rows: Vec<(u32, u32)>,
    columns: usize,
    /// Whether the file goes on after this.
    pub cut: bool,
    /// The part that someone marked: where that began, and where it is now.
    pub marked: Option<(usize, usize)>,
}

impl Page {
    pub fn new(units: Vec<u16>, cut: bool) -> Self {
        Page {
            units,
            cut,
            ..Page::default()
        }
    }

    /// Divides it anew for rows of this many letters. Returns whether anything changed.
    pub fn wrap(&mut self, columns: usize) -> bool {
        let columns = columns.max(TAB * 2);
        if self.columns == columns {
            return false;
        }
        self.columns = columns;
        self.rows.clear();
        let text = &self.units;
        // Where the row starts, how wide it is so far, and after which space it can be divided.
        let (mut start, mut width, mut space) = (0, 0, None);
        let mut i = 0;
        while i < text.len() {
            let c = text[i];
            if c == 10 || c == 13 {
                self.rows.push((start as u32, i as u32));
                if c == 13 && text.get(i + 1) == Some(&10) {
                    i += 1;
                }
                i += 1;
                (start, width, space) = (i, 0, None);
                continue;
            }
            let pair =
                (0xD800..0xDC00).contains(&c) && matches!(text.get(i + 1), Some(0xDC00..0xE000));
            let w = match c {
                9 => TAB - width % TAB,
                _ if pair => 2,
                _ => cells(c),
            };
            if width + w > columns && i > start {
                if c == 32 {
                    // It would only be a space at the start of the next row.
                    self.rows.push((start as u32, i as u32));
                    i += 1;
                    (start, width, space) = (i, 0, None);
                    continue;
                }
                let end = space.unwrap_or(i);
                self.rows.push((start as u32, end as u32));
                (i, start, width, space) = (end, end, 0, None);
                continue;
            }
            width += w;
            i += 1 + pair as usize;
            if c == 32 || c == 9 || c == b'-' as u16 {
                space = Some(i);
            }
        }
        if start < text.len() || self.rows.is_empty() {
            self.rows.push((start as u32, text.len() as u32));
        }
        self.rows.shrink_to_fit();
        true
    }

    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn row(&self, n: usize) -> &[u16] {
        &self.units[self.row_range(n)]
    }

    pub fn row_range(&self, n: usize) -> Range<usize> {
        self.rows
            .get(n)
            .map_or(0..0, |r| r.0 as usize..r.1 as usize)
    }

    /// The row that a place in the text is in.
    pub fn row_of(&self, at: usize) -> usize {
        let after = self.rows.partition_point(|r| r.0 as usize <= at);
        after.saturating_sub(1)
    }

    /// The marked part in the order of the text, if it is not empty.
    pub fn mark(&self) -> Option<Range<usize>> {
        let (a, b) = self.marked?;
        (a != b).then(|| a.min(b)..a.max(b))
    }

    pub fn marked_text(&self) -> Option<&[u16]> {
        self.units.get(self.mark()?)
    }
}

/// How many letters wide a character is. Those of East Asia take the room of two.
fn cells(c: u16) -> usize {
    match c {
        // Marks that are put on the letter before.
        0x0300..0x0370 | 0x200B..=0x200D | 0xFE00..=0xFE0F => 0,
        0x1100..0x1160 | 0x2E80..0xA4D0 | 0xAC00..0xD7A4 | 0xF900..0xFB00 | 0xFE30..0xFE70 => 2,
        0xFF01..0xFF61 => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Option<String> {
        let (encoding, mark) = recognise(bytes)?;
        let old = |b: &[u8]| b.iter().map(|&b| b as u16).collect();
        Some(String::from_utf16(&decode(&bytes[mark..], encoding, old)).unwrap())
    }

    #[test]
    fn the_usual_encodings() {
        let text = "Città, perché?\r\n日本 🎉\tfine";
        let units: Vec<u16> = text.encode_utf16().collect();
        let little: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let big: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        assert_eq!(read(text.as_bytes()).as_deref(), Some(text));
        for (mark, bytes) in [
            (&[0xEF, 0xBB, 0xBF][..], text.as_bytes()),
            (&[0xFF, 0xFE], &little),
            (&[0xFE, 0xFF], &big),
        ] {
            assert_eq!(read(&[mark, bytes].concat()).as_deref(), Some(text));
        }
        // Without a mark.
        let plain: Vec<u16> = "Plain text\r\n".encode_utf16().collect();
        let bytes: Vec<u8> = plain.iter().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(read(&bytes).as_deref(), Some("Plain text\r\n"));
        let bytes: Vec<u8> = plain.iter().flat_map(|u| u.to_be_bytes()).collect();
        assert_eq!(read(&bytes).as_deref(), Some("Plain text\r\n"));
        assert_eq!(
            read(b"Citt\xE0 pi\xF9 bella").as_deref(),
            Some("Città più bella")
        );
        assert_eq!(read(b"").as_deref(), Some(""));
    }

    #[test]
    fn what_was_read_may_end_inside_a_letter() {
        let bytes = "perché".as_bytes();
        assert_eq!(read(&bytes[..bytes.len() - 1]).as_deref(), Some("perch"));
        assert_eq!(read(&[0xFF, 0xFE, 65, 0, 66]).as_deref(), Some("A"));
    }

    #[test]
    fn other_files_are_not_text() {
        let all: Vec<u8> = (0..=255).collect();
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        let zip = b"PK\x03\x04\x14\0\x06\0\x08\0";
        let program = b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xFF\xFF";
        for bytes in [
            &all[..],
            png,
            zip,
            program,
            &[0; 64],
            &all[1..],
            &all[128..],
        ] {
            assert_eq!(recognise(bytes), None, "{bytes:?}");
        }
        assert_eq!(recognise(&[0xFF, 0xFE, 0, 0, 65, 0, 0, 0]), None);
    }

    fn rows(text: &str, columns: usize) -> Vec<String> {
        let mut page = Page::new(text.encode_utf16().collect(), false);
        assert!(page.wrap(columns) && !page.wrap(columns));
        let row = |n| String::from_utf16(page.row(n)).unwrap();
        (0..page.rows()).map(row).collect()
    }

    #[test]
    fn rows_end_at_spaces_where_possible() {
        assert_eq!(
            rows("one\ntwo\r\n\rthree\n", 10),
            ["one", "two", "", "three"]
        );
        assert_eq!(rows("aaaa bbbb cccc", 9), ["aaaa bbbb", "cccc"]);
        assert_eq!(rows("aaaa bbbb cccc", 11), ["aaaa bbbb ", "cccc"]);
        assert_eq!(rows("abcdefghijkl", 8), ["abcdefgh", "ijkl"]);
        assert_eq!(rows("日本日本日本", 8), ["日本日本", "日本"]);
        assert_eq!(rows("🎉🎉🎉🎉🎉", 9), ["🎉🎉🎉🎉", "🎉"]);
        assert_eq!(rows("a\tb\tcd", 9), ["a\tb\t", "cd"]);
        assert_eq!(rows("", 9), [""]);
        // However narrow, there is always some progress.
        assert_eq!(rows("abcdefghi", 0), ["abcdefgh", "i"]);
    }

    #[test]
    fn marking_goes_both_ways() {
        let mut page = Page::new("one two\nthree".encode_utf16().collect(), false);
        page.wrap(20);
        assert_eq!(page.marked_text(), None);
        for marked in [(4, 9), (9, 4)] {
            page.marked = Some(marked);
            let text = String::from_utf16(page.marked_text().unwrap()).unwrap();
            assert_eq!(text, "two\nt");
        }
        assert_eq!((page.row_of(0), page.row_of(7), page.row_of(8)), (0, 0, 1));
        page.marked = Some((3, 3));
        assert_eq!(page.mark(), None);
    }

    #[test]
    fn a_long_text_is_divided_fast() {
        let text = "some words in a line that is long enough to be divided\n".repeat(9000);
        let mut page = Page::new(text.encode_utf16().collect(), true);
        let started = std::time::Instant::now();
        page.wrap(40);
        assert_eq!(page.rows(), 18_000);
        assert!(started.elapsed().as_millis() < 500);
    }
}
