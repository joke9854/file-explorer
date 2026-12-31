//! What files say about themselves: how long a film is, who sings, when a photo was taken. A helper reads that from each file,
//! only while a column, the order or the groups need it, and it is kept for as long as the folder is open.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use crate::format;
use crate::listing::{self, Column, Facts, Listing};
use crate::messages::Detail;
use crate::preview::{self, Kind};
use crate::words::{self, Language, columns as says};

/// Texts are cut after so many letters. Nobody reads more than that in a column.
const LONGEST: usize = 200;

/// A text among all others: where it starts and how long it is.
type Span = (u32, u16);

/// Together 56 bytes. Zero stands for what the file does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Record {
    /// Of the file as it was when it was read.
    stamp: u32,
    /// In thousandths of a second.
    length: u32,
    pixels: (u32, u32),
    /// By the clock where the photo was taken, in Windows' unit.
    taken: u64,
    /// Thousandths of pictures a second.
    rate: u32,
    artist: Span,
    album: Span,
    title: Span,
}

/// Something to order files by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Number(u64),
    Text(&'a [u16]),
}

/// What is known about the files of one folder.
#[derive(Clone, Debug, Default)]
pub struct Details {
    /// By the path from the folder. Its hash is enough, and takes much less room.
    known: HashMap<u64, Record>,
    /// Every text once, since songs of an album share most of them.
    texts: Vec<u16>,
    spans: HashMap<u64, Span>,
    state: RandomState,
    /// All files were read for these. What comes later is put in its place with what is known of it.
    settled: Vec<Column>,
}

/// Whether files of this kind can have something for a column.
pub fn has(column: Column, kind: Kind) -> bool {
    match column {
        Column::Length | Column::Title => matches!(kind, Kind::Video | Kind::Sound),
        Column::Pixels => matches!(kind, Kind::Picture | Kind::Video),
        Column::Taken => kind == Kind::Picture,
        Column::Artist | Column::Album => kind == Kind::Sound,
        Column::Rate => kind == Kind::Video,
        _ => false,
    }
}

/// The columns that some file in a list can have something for.
pub fn fitting(list: &Listing) -> Vec<Column> {
    let all = Column::READ.to_vec();
    let kinds = (0..list.len()).filter(|&i| list.kind(i) == listing::Kind::File);
    let mut seen = HashSet::new();
    let mut found: Vec<Column> = Vec::new();
    for i in kinds {
        let name = list.name(i);
        if seen.insert(listing::extension(name)) {
            let kind = preview::kind(name);
            found.extend(all.iter().filter(|&&c| has(c, kind)));
        }
    }
    all.into_iter().filter(|c| found.contains(c)).collect()
}

/// Tells for many files whether they have something for one of these columns.
pub struct Fits {
    columns: Vec<Column>,
    ends: HashMap<Vec<u16>, bool>,
}

impl Fits {
    pub fn new(columns: Vec<Column>) -> Fits {
        Fits {
            columns,
            ends: HashMap::new(),
        }
    }

    fn item(&mut self, list: &Listing, i: usize) -> bool {
        list.kind(i) == listing::Kind::File && self.file(list.name(i))
    }

    pub fn file(&mut self, name: &[u16]) -> bool {
        let end = listing::extension(name);
        if let Some(fits) = self.ends.get(end) {
            return *fits;
        }
        let kind = preview::kind(name);
        let fits = self.columns.iter().any(|&c| has(c, kind));
        self.ends.insert(end.to_vec(), fits);
        fits
    }
}

/// Goes through all files of a folder, for those that still have to be read.
pub struct Round {
    fits: Fits,
    next: usize,
    /// How many files there are to know, and how many are known already.
    all: usize,
    done: usize,
    /// Whether anything was read since the files were put in order.
    pub read: bool,
}

impl Round {
    pub fn new(list: &Listing, columns: Vec<Column>) -> Round {
        let mut fits = Fits::new(columns);
        let all = (0..list.len()).filter(|&i| fits.item(list, i)).count();
        Round {
            fits,
            next: 0,
            all,
            done: 0,
            read: false,
        }
    }

    pub fn columns(&self) -> &[Column] {
        &self.fits.columns
    }

    /// The next file that nobody has read yet or is reading now.
    pub fn next(
        &mut self,
        list: &Listing,
        details: &Details,
        read: impl Fn(&[u16]) -> bool,
    ) -> Option<usize> {
        while self.next < list.len() {
            let i = self.next;
            self.next += 1;
            if !self.fits.item(list, i) {
                continue;
            }
            let path = list.path(i);
            if details.knows(&path, &list.facts(i)) {
                self.done += 1;
            } else if !read(&path) {
                return Some(i);
            }
        }
        None
    }

    /// Whether there is no next one.
    pub fn ends(&self, list: &Listing) -> bool {
        self.next >= list.len()
    }

    /// One of them was read.
    pub fn told(&mut self) {
        self.done = (self.done + 1).min(self.all);
        self.read = true;
    }

    pub fn progress(&self) -> String {
        progress(self.done, self.all)
    }
}

/// Tells a file from what it was before.
fn stamp(modified: u64, size: u64) -> u32 {
    const ODD: u64 = 0x9E37_79B9_7F4A_7C15;
    let mixed = (modified.wrapping_mul(ODD) ^ size).wrapping_mul(ODD);
    (mixed >> 32) as u32
}

impl Details {
    fn key(&self, path: &[u16]) -> u64 {
        self.state.hash_one(path)
    }

    fn keep(&mut self, text: &[u16]) -> Span {
        // Line breaks would make a row higher.
        let clean = |&c: &u16| if c < 32 { 32 } else { c };
        let mut text: Vec<u16> = text.iter().map(clean).take(LONGEST).collect();
        while text.last().is_some_and(|c| *c == 32) {
            text.pop();
        }
        if text.is_empty() {
            return (0, 0);
        }
        let key = self.key(&text);
        *self.spans.entry(key).or_insert_with(|| {
            let start = self.texts.len() as u32;
            self.texts.extend_from_slice(&text);
            (start, text.len() as u16)
        })
    }

    /// Notes what a file said, or that it says nothing.
    pub fn put(&mut self, path: &[u16], (modified, size): (u64, u64), said: &Detail) {
        let seconds = if said.seconds.is_finite() {
            said.seconds.clamp(0.0, 4e6)
        } else {
            0.0
        };
        let record = Record {
            stamp: stamp(modified, size),
            length: (seconds * 1000.0).round() as u32,
            pixels: said.size,
            taken: said.taken,
            rate: said.rate,
            artist: self.keep(&said.artist),
            album: self.keep(&said.album),
            title: self.keep(&said.title),
        };
        self.known.insert(self.key(path), record);
    }

    /// Whether the file was read as it is now.
    pub fn knows(&self, path: &[u16], facts: &Facts) -> bool {
        let known = self.known.get(&self.key(path));
        known.is_some_and(|r| r.stamp == stamp(facts.modified, facts.size))
    }

    /// Whether a list can be put in order by these columns.
    pub fn is_settled(&self, columns: &[Column]) -> bool {
        columns.iter().all(|c| self.settled.contains(c))
    }

    pub fn settle(&mut self, columns: &[Column]) {
        for &c in columns {
            if !self.settled.contains(&c) {
                self.settled.push(c);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.known.capacity() * (size_of::<(u64, Record)>() + 1)
            + self.texts.capacity() * 2
            + self.spans.capacity() * (size_of::<(u64, Span)>() + 1)
    }

    /// What a file has for a column. While a changed file is being read again, this is what it said before.
    pub fn value(&self, path: &[u16], column: Column) -> Option<Value<'_>> {
        let r = self.known.get(&self.key(path))?;
        let number = |n: u64| (n > 0).then_some(Value::Number(n));
        let text = |(start, len): Span| {
            let text = &self.texts[start as usize..][..len as usize];
            (len > 0).then_some(Value::Text(text))
        };
        match column {
            Column::Length => number(r.length.into()),
            Column::Pixels => number(r.pixels.0 as u64 * r.pixels.1 as u64),
            Column::Taken => number(r.taken),
            Column::Rate => number(r.rate.into()),
            Column::Artist => text(r.artist),
            Column::Album => text(r.album),
            Column::Title => text(r.title),
            _ => None,
        }
    }

    /// The same as it is written in a column. `date` writes a time by the clock.
    pub fn text(&self, path: &[u16], column: Column, date: impl Fn(u64) -> String) -> String {
        match (column, self.value(path, column)) {
            (Column::Pixels, Some(_)) => {
                let (w, h) = self.known[&self.key(path)].pixels;
                format!("{w} × {h}")
            }
            (Column::Length, Some(Value::Number(n))) => preview::clock(n as f64 / 1000.0),
            (Column::Rate, Some(Value::Number(n))) => rate(n as u32),
            (Column::Taken, Some(Value::Number(n))) => date(n),
            (_, Some(Value::Text(text))) => String::from_utf16_lossy(text),
            _ => String::new(),
        }
    }
}

/// Pictures a second, with as many digits as say something: 25, 29.97.
pub fn rate(thousandths: u32) -> String {
    let hundredths = (thousandths + 5) / 10;
    let text = match (hundredths / 100, hundredths % 100) {
        (n, 0) => n.to_string(),
        (n, part) => format!("{n}.{part:02}").trim_end_matches('0').into(),
    };
    let text = match words::language() {
        Language::English => text,
        Language::Italian => text.replace('.', ","),
    };
    says::A_SECOND.with(text)
}

/// The time in what a camera writes, "2026:05:01 12:33:00", in Windows' unit.
pub fn taken(text: &str) -> Option<u64> {
    let mut parts = text
        .trim_matches(['\0', ' '])
        .splitn(6, [':', ' ', '-', 'T']);
    let mut next = |least: u16, most: u16| -> Option<u16> {
        let n = parts.next()?;
        // Parts of a second and time zones may follow.
        let n: String = n.chars().take_while(char::is_ascii_digit).collect();
        n.parse().ok().filter(|n| (least..=most).contains(n))
    };
    let day = crate::groups::Day {
        year: next(1601, 9999)?,
        month: next(1, 12)? as u8,
        day: next(1, 31)? as u8,
    };
    let [hour, minute, second] = [next(0, 23)?, next(0, 59)?, next(0, 60)?].map(u64::from);
    let seconds = day.number() as u64 * 86_400 + hour * 3600 + minute * 60 + second;
    Some(seconds * 10_000_000)
}

/// How far reading all files is, in words.
pub fn progress(done: usize, all: usize) -> String {
    says::READING.fill(&[&format::grouped(done), &format::grouped(all)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn song(artist: &str, seconds: f64) -> Detail {
        Detail {
            artist: w(artist),
            seconds,
            ..Detail::default()
        }
    }

    #[test]
    fn a_file_is_known_as_it_was_read() {
        let mut d = Details::default();
        let facts = Facts {
            modified: 7,
            size: 9,
            ..Facts::new(listing::Kind::File)
        };
        assert!(!d.knows(&w("a.mp3"), &facts));
        d.put(&w("a.mp3"), (7, 9), &song("Mina\r\n", 61.5));
        assert!(d.knows(&w("a.mp3"), &facts) && !d.knows(&w("b.mp3"), &facts));
        let text = |d: &Details, column| d.text(&w("a.mp3"), column, |_| String::new());
        assert_eq!(text(&d, Column::Artist), "Mina");
        assert_eq!(text(&d, Column::Length), "1:01");
        assert_eq!(text(&d, Column::Album), "");
        // Changed since, what it said before is still there.
        let changed = Facts { size: 10, ..facts };
        assert!(!d.knows(&w("a.mp3"), &changed));
        assert!(d.value(&w("a.mp3"), Column::Artist).is_some());
        assert_eq!(d.value(&w("a.mp3"), Column::Title), None);
    }

    #[test]
    fn a_text_is_kept_once() {
        let mut d = Details::default();
        for n in 0..1000 {
            d.put(&w(&n.to_string()), (1, n), &song("The same", 1.0));
        }
        assert_eq!(d.texts.len(), 8);
        d.put(&w("long"), (1, 1), &song(&"x".repeat(5000), f64::NAN));
        assert_eq!(d.texts.len(), 8 + LONGEST);
        assert_eq!(size_of::<Record>(), 56);
        assert!(d.bytes() < 1000 * 200);
    }

    #[test]
    fn a_round_finds_every_file_once() {
        let mut l = Listing::default();
        for name in ["a.txt", "b.mp3", "c.mp3", "d.mp3"] {
            l.push(&w(name), Facts::new(listing::Kind::File));
        }
        let mut d = Details::default();
        d.put(&w("c.mp3"), (0, 0), &song("", 1.0));
        let columns = vec![Column::Length];
        let mut round = Round::new(&l, columns.clone());
        let next = round.next(&l, &d, |name| name == w("d.mp3"));
        assert_eq!((next, round.ends(&l)), (Some(1), false));
        assert_eq!(round.next(&l, &d, |name| name == w("d.mp3")), None);
        assert!(round.ends(&l));
        assert_eq!((round.done, round.all), (1, 3));
        round.told();
        round.told();
        assert_eq!((round.done, round.read), (3, true));
        assert!(!d.is_settled(&columns));
        d.settle(&columns);
        assert!(d.is_settled(&columns) && !d.is_settled(&[Column::Taken]));
    }

    #[test]
    fn columns_fit_the_files_of_a_folder() {
        let mut l = Listing::default();
        for name in ["a.txt", "b.MP3", "c.mp3"] {
            l.push(&w(name), Facts::new(listing::Kind::File));
        }
        l.push(&w("film.mp4"), Facts::new(listing::Kind::Folder));
        use Column::*;
        assert_eq!(fitting(&l), [Length, Artist, Album, Title]);
        l.push(&w("d.jpg"), Facts::new(listing::Kind::File));
        assert!(fitting(&l).contains(&Taken) && !fitting(&l).contains(&Rate));
        let mut fits = Fits::new(vec![Taken]);
        assert!(fits.file(&w("x.JPG")) && fits.file(&w("y.JPG")) && !fits.file(&w("a.mp3")));
        assert!(!fits.file(&w("none")));
    }

    #[test]
    fn numbers_and_times_are_written_out() {
        for (n, text) in [(25_000, "25"), (29_970, "29.97"), (12_500, "12.5")] {
            assert!(rate(n).starts_with(&format!("{text} ")), "{}", rate(n));
        }
        let day = 864_000_000_000;
        assert_eq!(taken("1601:01:02 00:00:01\0"), Some(day + 10_000_000));
        assert_eq!(taken("1601:01:01 12:00:00.55+02:00"), Some(day / 2));
        for bad in [
            "",
            "0000:00:00 00:00:00",
            "    :  :     :  :  ",
            "2026:13:01 1:1:1",
        ] {
            assert_eq!(taken(bad), None, "{bad}");
        }
    }
}
