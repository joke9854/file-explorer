//! Splitting a file name over several lines.
//!
//! Text engines only break at spaces, but file names often have none
//! (`IMG_2026_edited_final.jpg`), so this decides the breaks itself.

/// One visible character, which can be several UTF-16 units.
#[derive(Clone, Copy, Debug)]
pub struct Cluster {
    pub units: u16,
    pub width: f32,
}

#[derive(Debug, PartialEq)]
pub struct Wrapped {
    /// The name with line breaks inserted.
    pub text: Vec<u16>,
    pub lines: usize,
    pub shortened: bool,
}

const SPACE: u16 = b' ' as u16;
const DOT: u16 = b'.' as u16;
const ELLIPSIS: u16 = 0x2026;
/// Break at a nice place only if the line is at least this full; otherwise fill it.
const MIN_FILL: f32 = 0.45;

struct Text<'a> {
    units: &'a [u16],
    /// Where each cluster starts, plus the end.
    starts: Vec<usize>,
    /// Total width before each cluster, plus the total.
    before: Vec<f32>,
    /// Cluster holding the dot of the extension.
    extension: Option<usize>,
}

impl Text<'_> {
    fn count(&self) -> usize {
        self.starts.len() - 1
    }
    fn width(&self, from: usize, to: usize) -> f32 {
        self.before[to] - self.before[from]
    }
    fn first(&self, c: usize) -> u16 {
        self.units[self.starts[c]]
    }
    fn slice(&self, from: usize, to: usize) -> &[u16] {
        &self.units[self.starts[from]..self.starts[to]]
    }

    /// Whether a line may nicely end just before cluster `c`.
    fn nice_break(&self, c: usize) -> bool {
        if self.extension == Some(c) {
            return true;
        }
        if self.extension == Some(c - 1) {
            return false;
        }
        let (left, right) = (self.first(c - 1), self.first(c));
        let is = |u: u16, set: &str| set.encode_utf16().any(|s| s == u);
        let letter =
            |u: u16, r: std::ops::RangeInclusive<u8>| u8::try_from(u).is_ok_and(|b| r.contains(&b));
        is(left, " _-.,;)]}+&=")
            || is(right, " ([{")
            || (letter(left, b'a'..=b'z') && letter(right, b'A'..=b'Z'))
    }

    /// The first cluster that no longer fits on a line starting at `from`.
    fn fill(&self, from: usize, max: f32) -> usize {
        let mut to = from + 1;
        while to < self.count() && self.width(from, to + 1) <= max {
            to += 1;
        }
        to
    }
}

/// Splits `name` into at most `max_lines` lines no wider than `max_width`.
/// If it still does not fit, the middle of the last line is replaced by an
/// ellipsis, so the end of the name and its extension stay visible.
pub fn wrap(
    name: &[u16],
    clusters: &[Cluster],
    max_width: f32,
    max_lines: usize,
    ellipsis_width: f32,
) -> Wrapped {
    let mut starts = vec![0];
    let mut before = vec![0.0];
    for c in clusters {
        starts.push(starts.last().unwrap() + c.units as usize);
        before.push(before.last().unwrap() + c.width);
    }
    debug_assert_eq!(*starts.last().unwrap(), name.len());
    let dot = name.iter().rposition(|&u| u == DOT).filter(|&p| p > 0);
    let extension = dot.and_then(|p| starts.binary_search(&p).ok());
    let text = Text {
        units: name,
        starts,
        before,
        extension,
    };

    let mut out = Vec::with_capacity(name.len() + max_lines.min(8));
    let (mut from, mut lines) = (0, 0);
    let n = text.count();
    while from < n {
        if lines > 0 {
            out.push(b'\n' as u16);
        }
        lines += 1;
        let full = text.fill(from, max_width);
        if full == n {
            out.extend_from_slice(text.slice(from, n));
            break;
        }
        if lines == max_lines {
            shorten(&text, from, max_width, ellipsis_width, &mut out);
            return Wrapped {
                text: out,
                lines,
                shortened: true,
            };
        }
        let mut nice = (from + 1..=full)
            .rev()
            .take_while(|&c| text.width(from, c) >= max_width * MIN_FILL)
            .filter(|&c| text.nice_break(c));
        let mut to = nice.next().unwrap_or(full);
        if text.extension == Some(to) {
            // The ending should not stand alone when there is an earlier place to break, unless
            // the last word would then not fit on the next line together with it.
            let fits = |&c: &usize| text.width(c, n) <= max_width;
            to = nice.next().filter(fits).unwrap_or(to);
        }
        let mut end = to;
        while end > from + 1 && text.first(end - 1) == SPACE {
            end -= 1;
        }
        out.extend_from_slice(text.slice(from, end));
        from = to;
        while from + 1 < n && text.first(from) == SPACE {
            from += 1;
        }
    }
    Wrapped {
        text: out,
        lines: lines.max(1),
        shortened: false,
    }
}

/// The lines of a name while it is being edited: where each starts and ends. Unlike in `wrap`, every
/// character belongs to one of them, since the caret can be at any.
pub fn rows(name: &[u16], clusters: &[Cluster], max_width: f32) -> Vec<std::ops::Range<usize>> {
    let (mut starts, mut before) = (vec![0], vec![0.0]);
    for c in clusters {
        starts.push(starts.last().unwrap() + c.units as usize);
        before.push(before.last().unwrap() + c.width);
    }
    let text = Text {
        units: name,
        starts,
        before,
        extension: None,
    };
    let (n, mut from, mut out) = (text.count(), 0, Vec::new());
    while from < n {
        let full = text.fill(from, max_width);
        let to = (from + 1..=full)
            .rev()
            .take_while(|&c| full < n && text.width(from, c) >= max_width * MIN_FILL)
            .find(|&c| text.nice_break(c))
            .unwrap_or(full);
        out.push(text.starts[from]..text.starts[to]);
        from = to;
    }
    if out.is_empty() {
        out.push(0..0);
    }
    out
}

/// How many lines the longest name of a folder needs, so that not more are kept free.
pub struct Needs {
    width: f32,
    most: usize,
    pub lines: usize,
}

impl Needs {
    pub fn new(width: f32, most: usize) -> Needs {
        Needs {
            width,
            most,
            lines: 1,
        }
    }

    /// Whether no other name can change it.
    pub fn is_full(&self) -> bool {
        self.lines >= self.most
    }

    pub fn add(&mut self, name: &[u16], clusters: &[Cluster], besides: usize) {
        let whole: f32 = clusters.iter().map(|c| c.width).sum();
        // All lines but the last are filled to a part at least, so most names need not be split to know this.
        let full = self.lines.saturating_sub(1 + besides) as f32;
        if self.is_full() || whole <= self.width * (1.0 + full * MIN_FILL) && self.lines > besides {
            return;
        }
        let wrapped = wrap(name, clusters, self.width, self.most, 0.0);
        self.lines = (wrapped.lines + besides).clamp(self.lines, self.most);
    }
}

fn shorten(text: &Text, from: usize, max: f32, ellipsis: f32, out: &mut Vec<u16>) {
    let n = text.count();
    let mut tail = n;
    while tail > from + 1 && text.width(tail - 1, n) <= (max - ellipsis) * 0.5 {
        tail -= 1;
    }
    let room = max - ellipsis - text.width(tail, n);
    let mut head = from;
    while head < tail && text.width(from, head + 1) <= room {
        head += 1;
    }
    out.extend_from_slice(text.slice(from, head));
    out.push(ELLIPSIS);
    out.extend_from_slice(text.slice(tail, n));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is one unit wide.
    fn lines(name: &str, width: f32, max_lines: usize) -> Vec<String> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let clusters: Vec<_> = name
            .chars()
            .map(|c| Cluster {
                units: c.len_utf16() as u16,
                width: 1.0,
            })
            .collect();
        let w = wrap(&units, &clusters, width, max_lines, 1.0);
        let s = String::from_utf16(&w.text).unwrap();
        let v: Vec<String> = s.split('\n').map(String::from).collect();
        assert_eq!(v.len(), w.lines);
        for l in &v {
            assert!(
                l.chars().count() as f32 <= width.max(1.0),
                "{l:?} is too wide"
            );
        }
        v
    }

    #[test]
    fn the_longest_name_says_how_many_lines_are_kept() {
        let all = [
            "a.txt",
            "short.txt",
            "exactly 16.jpeg1",
            "Meeting notes a.docx",
            "aBcDeFgHiJkLmNoPqRsTuVw",
            "IMG_20261222_184530_HDR_edited.jpg",
            "Meeting notes about the kitchen and all the rest of the house.docx",
        ];
        let clusters = |name: &str| {
            vec![
                Cluster {
                    units: 1,
                    width: 1.0
                };
                name.len()
            ]
        };
        for most in 1..6 {
            for width in [6.0, 10.0, 16.0, 24.0] {
                let mut needs = Needs::new(width, most);
                let mut longest = 1;
                for name in all {
                    let units: Vec<u16> = name.encode_utf16().collect();
                    needs.add(&units, &clusters(name), 0);
                    longest = longest.max(lines(name, width, 99).len());
                    assert_eq!(needs.lines, longest.min(most), "{name} {width} {most}");
                    // The same when it is the first one that is looked at.
                    let mut alone = Needs::new(width, most);
                    alone.add(&units, &clusters(name), 1);
                    let own = lines(name, width, 99).len() + 1;
                    assert_eq!(alone.lines, own.min(most), "{name} {width} {most}");
                }
            }
        }
    }

    #[test]
    fn short_names_stay_on_one_line() {
        assert_eq!(lines("short.txt", 16.0, 3), ["short.txt"]);
        assert_eq!(lines("", 16.0, 3), [""]);
    }

    #[test]
    fn breaks_at_spaces_and_drops_them() {
        assert_eq!(
            lines("Meeting notes about the kitchen.docx", 16.0, 3),
            ["Meeting notes", "about the", "kitchen.docx"]
        );
    }

    #[test]
    fn breaks_names_without_spaces() {
        assert_eq!(
            lines("IMG_20261222_184530_HDR_edited.jpg", 16.0, 3),
            ["IMG_20261222_", "184530_HDR_", "edited.jpg"]
        );
        assert_eq!(
            lines("aaaaaaaaaaaaaaaaaaaaaaa", 10.0, 3),
            ["aaaaaaaaaa", "aaaaaaaaaa", "aaa"]
        );
        assert_eq!(
            lines("myHolidayPictures.png", 12.0, 3),
            ["myHoliday", "Pictures.png"]
        );
    }

    #[test]
    fn extension_is_never_split_from_its_dot() {
        assert_eq!(
            lines("abcdefghijkl.jpeg", 13.0, 3),
            ["abcdefghijkl", ".jpeg"]
        );
    }

    #[test]
    fn the_ending_does_not_stand_alone() {
        let name = "Only in From here.txt";
        assert_eq!(lines(name, 17.0, 3), ["Only in From", "here.txt"]);
        assert_eq!(lines(name, 20.0, 3), ["Only in From", "here.txt"]);
        assert_eq!(lines(name, 21.0, 3), [name]);
        assert_eq!(
            lines("IMG_2026_edited.jpg", 16.0, 3),
            ["IMG_2026_", "edited.jpg"]
        );
        // With an earlier break, the first line would be almost empty.
        assert_eq!(
            lines("a verylongwordhere.txt", 18.0, 3),
            ["a verylongwordhere", ".txt"]
        );
        assert_eq!(lines("onelongword.txt", 12.0, 3), ["onelongword", ".txt"]);
    }

    #[test]
    fn long_names_keep_their_ending() {
        let v = lines(&format!("{}-part-07.mkv", "x".repeat(80)), 16.0, 3);
        assert_eq!(v.len(), 3);
        assert!(v[2].contains('…') && v[2].ends_with("07.mkv"), "{v:?}");
        assert_eq!(lines(&"y".repeat(255), 16.0, usize::MAX).len(), 16);
    }

    #[test]
    fn never_splits_an_emoji_and_survives_tiny_widths() {
        assert_eq!(lines("😀😀😀😀😀", 2.0, 9), ["😀😀", "😀😀", "😀"]);
        for name in ["a b.c", "    ", "....", " x ", ".gitignore", "a."] {
            for width in [0.5, 1.0, 2.0, 3.0] {
                for max in 1..5 {
                    let units: Vec<u16> = name.encode_utf16().collect();
                    let cl = vec![
                        Cluster {
                            units: 1,
                            width: 1.0
                        };
                        units.len()
                    ];
                    let w = wrap(&units, &cl, width, max, 1.0);
                    assert!(w.lines <= max);
                }
            }
        }
    }

    #[test]
    fn rows_keep_every_character() {
        for name in [
            "",
            "a",
            "one  two three.txt",
            "IMG_2026_edited_final.jpg",
            "   ",
            "ab  ",
        ] {
            let units: Vec<u16> = name.encode_utf16().collect();
            let clusters = vec![
                Cluster {
                    units: 1,
                    width: 1.0
                };
                units.len()
            ];
            for width in 1..12 {
                let rows = rows(&units, &clusters, width as f32);
                assert_eq!(rows[0].start, 0);
                assert!(
                    rows.windows(2)
                        .all(|r| r[0].end == r[1].start && !r[0].is_empty())
                );
                assert_eq!(rows.last().unwrap().end, units.len());
                assert!(rows.iter().all(|r| r.len() <= width));
            }
        }
    }
}
