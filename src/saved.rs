//! Thumbnails of large JPEGs from a small part of the file. Windows reads and decodes all of such a photo.
//!
//! - Many cameras save a picture of some 1600 pixels behind the photo, and an index of the pictures in the file (CIPA DC-007, the
//!   Multi-Picture Format).
//! - A progressive JPEG begins with the photo at an eighth of its size (ITU T.81, annex G).
//!
//! Nothing in a file is trusted. Whatever is not as it is understood here, was changed since the camera wrote it, or has colours other than
//! those of a usual screen is `None`, and then Windows makes the thumbnail.
//!
//! Adapted from Glint (licences/glint.txt).

use std::io::{BufRead, Read, Seek, SeekFrom};

/// Photos with fewer pixels are quick to read as a whole.
const LEAST: u64 = 8_000_000;
/// For thumbnails larger than 256 a saved picture is only faster with photos from this size on: of 12 million pixels Windows was a little faster.
const LEAST_FOR_LARGE: u64 = 16_000_000;
/// More than any camera's.
const MOST: u64 = 1 << 29;
/// No picture that a camera saves for showing it quickly has more bytes.
const MOST_SAVED: u32 = 16 << 20;
/// The averages of 500 million pixels have less.
const MOST_SCAN: usize = 64 << 20;

/// What the thumbnail can be made from. Not yet upright.
#[derive(Debug, PartialEq)]
pub enum Part {
    /// A whole JPEG.
    Saved(Vec<u8>),
    /// The photo at an eighth of its size: width, height and four bytes for each pixel, blue first.
    Eighth(u32, u32, Vec<u8>),
}

#[derive(Debug, PartialEq)]
pub struct Found {
    pub part: Part,
    /// How the camera was held, as a number from 1 to 8. What the part says about itself does not count.
    pub orientation: u16,
}

/// What a thumbnail of this `size` can be made from, if a part of the photo is enough.
pub fn find(file: &mut (impl BufRead + Seek), size: u32) -> Option<Found> {
    let mut photo = Photo::open(file)?;
    let scan = photo.next_scan()?;
    let frame = photo.frame.clone()?;
    let pixels = u64::from(frame.width) * u64::from(frame.height);
    if pixels < LEAST || !photo.usual_colours() {
        return None;
    }
    let orientation = photo.orientation();
    let worth = size <= 256 || pixels >= LEAST_FOR_LARGE;
    let part = match photo.saved(size).filter(|_| worth) {
        Some(bytes) => Part::Saved(bytes),
        None => photo.eighth(scan, size)?,
    };
    Some(Found { part, orientation })
}

/// One of the parts that colours are split into: brightness, and two for the rest.
#[derive(Clone, Debug)]
struct Plane {
    id: u8,
    /// How many of its blocks are in a unit, across and down.
    blocks: (usize, usize),
    /// Which table has the steps of its numbers.
    steps: usize,
}

#[derive(Clone, Debug)]
struct Frame {
    width: u32,
    height: u32,
    progressive: bool,
    planes: Vec<Plane>,
}

impl Frame {
    fn read(bytes: &[u8], progressive: bool) -> Option<Frame> {
        let (&[8, y0, y1, x0, x1, count], rest) = bytes.split_first_chunk()? else {
            return None;
        };
        let plane = |&[id, blocks, steps]: &[u8; 3]| {
            let blocks = (usize::from(blocks >> 4), usize::from(blocks & 15));
            let sound = (1..=4).contains(&blocks.0) && (1..=4).contains(&blocks.1);
            sound.then_some(Plane {
                id,
                blocks,
                steps: usize::from(steps),
            })
        };
        let planes: Option<Vec<_>> = rest.as_chunks().0.iter().map(plane).collect();
        let frame = Frame {
            width: u16::from_be_bytes([x0, x1]).into(),
            height: u16::from_be_bytes([y0, y1]).into(),
            progressive,
            planes: planes?,
        };
        let pixels = u64::from(frame.width) * u64::from(frame.height);
        let whole = frame.planes.len() == usize::from(count) && count > 0;
        (whole && (1..=MOST).contains(&pixels)).then_some(frame)
    }

    /// The most blocks in a unit, across and down.
    fn most(&self) -> (usize, usize) {
        let most = |of: fn(&Plane) -> usize| self.planes.iter().map(of).max().unwrap_or(1);
        (most(|p| p.blocks.0), most(|p| p.blocks.1))
    }

    fn units(&self) -> (usize, usize) {
        let most = self.most();
        let count = |side: u32, blocks: usize| (side as usize).div_ceil(8 * blocks);
        (count(self.width, most.0), count(self.height, most.1))
    }

    /// How many blocks a plane has, without those outside of the photo.
    fn blocks_of(&self, blocks: (usize, usize)) -> (usize, usize) {
        let most = self.most();
        let count =
            |side: u32, own: usize, most: usize| (side as usize * own).div_ceil(most).div_ceil(8);
        (
            count(self.width, blocks.0, most.0),
            count(self.height, blocks.1, most.1),
        )
    }

    /// Whether another picture has the same shape, apart from rounding. Otherwise the photo was cut since.
    fn like(&self, other: &Frame) -> bool {
        let one = u64::from(self.width) * u64::from(other.height);
        let two = u64::from(other.width) * u64::from(self.height);
        one.abs_diff(two) * 50 <= one
    }
}

/// The head of a scan.
#[derive(Debug)]
struct Scan {
    /// Which planes are in it, and which table has the codes of each.
    planes: Vec<(usize, usize)>,
    /// Which of the 64 numbers of a block it begins with. The average is the first.
    from: u8,
    /// How many of their last bits an earlier scan left out.
    before: u8,
    left_out: u8,
}

impl Scan {
    fn read(bytes: &[u8], frame: &Frame) -> Option<Scan> {
        let (count, rest) = bytes.split_first()?;
        let (planes, rest) = rest.split_at_checked(usize::from(*count) * 2)?;
        let place = |&[id, tables]: &[u8; 2]| {
            let plane = frame.planes.iter().position(|p| p.id == id)?;
            Some((plane, usize::from(tables >> 4)))
        };
        let &[from, _, bits, ..] = rest else {
            return None;
        };
        let planes: Option<Vec<_>> = planes.as_chunks().0.iter().map(place).collect();
        Some(Scan {
            planes: planes?,
            from,
            before: bits >> 4,
            left_out: bits & 15,
        })
    }

    /// Whether it has the averages for the first time.
    fn averages(&self) -> bool {
        self.from == 0 && self.before == 0
    }
}

const EXIF: &[u8] = b"Exif\0\0";
const PROFILE: &[u8] = b"ICC_PROFILE\0";
const INDEX: &[u8] = b"MPF\0";

/// A JPEG, as far as it was read.
struct Photo<'a, R> {
    file: &'a mut R,
    /// The marker behind the last scan.
    next: Option<u8>,
    frame: Option<Frame>,
    exif: Vec<u8>,
    profile: Vec<u8>,
    /// The index of the pictures, and the place that it counts from.
    index: Option<(u64, Vec<u8>)>,
    /// Adobe's programs can leave colours as red, green and blue.
    split: bool,
    codes: [Option<Codes>; 4],
    steps: [Option<i32>; 4],
    restart: usize,
}

impl<'a, R: BufRead + Seek> Photo<'a, R> {
    fn open(file: &'a mut R) -> Option<Self> {
        let mut start = [0; 2];
        file.read_exact(&mut start).ok()?;
        (start == [0xFF, 0xD8]).then(|| Photo {
            file,
            next: None,
            frame: None,
            exif: Vec::new(),
            profile: Vec::new(),
            index: None,
            split: true,
            codes: Default::default(),
            steps: [None; 4],
            restart: 0,
        })
    }

    fn byte(&mut self) -> Option<u8> {
        let mut byte = [0];
        self.file.read_exact(&mut byte).ok()?;
        Some(byte[0])
    }

    fn marker(&mut self) -> Option<u8> {
        if let Some(next) = self.next.take() {
            return Some(next);
        }
        if self.byte()? != 0xFF {
            return None;
        }
        // Any number of these can be in front of it.
        loop {
            match self.byte()? {
                0xFF => {}
                code => return Some(code),
            }
        }
    }

    fn length(&mut self) -> Option<u16> {
        u16::from_be_bytes([self.byte()?, self.byte()?]).checked_sub(2)
    }

    fn segment(&mut self) -> Option<Vec<u8>> {
        let mut segment = vec![0; self.length()?.into()];
        self.file.read_exact(&mut segment).ok()?;
        Some(segment)
    }

    /// Reads up to the next scan and its head.
    fn next_scan(&mut self) -> Option<Scan> {
        loop {
            match self.marker()? {
                code @ 0xC0..=0xC2 => {
                    self.frame = Some(Frame::read(&self.segment()?, code == 0xC2)?);
                }
                0xC4 => self.take_codes()?,
                0xDA => return Scan::read(&self.segment()?, self.frame.as_ref()?),
                0xDB => self.take_steps()?,
                0xDD => self.restart = u16::from_be_bytes(*self.segment()?.first_chunk()?).into(),
                0xE1 => {
                    let segment = self.segment()?;
                    if self.exif.is_empty()
                        && let Some(exif) = segment.strip_prefix(EXIF)
                    {
                        self.exif = exif.to_vec();
                    }
                }
                0xE2 => {
                    let segment = self.segment()?;
                    if self.profile.is_empty() && segment.starts_with(PROFILE) {
                        self.profile = segment;
                    } else if self.index.is_none()
                        && let Some(index) = segment.strip_prefix(INDEX)
                    {
                        let end = self.file.stream_position().ok()?;
                        self.index = Some((end - index.len() as u64, index.to_vec()));
                    }
                }
                0xEE => {
                    let segment = self.segment()?;
                    self.split &= !segment.starts_with(b"Adobe") || segment.get(11) != Some(&0);
                }
                // The end, or another picture.
                0xD8 | 0xD9 => return None,
                // Nothing follows these.
                0x01 | 0xD0..=0xD7 => {}
                _ => {
                    let length = self.length()?;
                    self.file.seek_relative(length.into()).ok()?;
                }
            }
        }
    }

    fn take_codes(&mut self) -> Option<()> {
        let segment = self.segment()?;
        let mut rest = &segment[..];
        while let Some(([place, counts @ ..], after)) = rest.split_first_chunk::<17>() {
            let count = counts.iter().map(|&c| usize::from(c)).sum();
            let (symbols, after) = after.split_at_checked(count)?;
            // The others are for what comes after the averages.
            if place >> 4 == 0 {
                *self.codes.get_mut(usize::from(*place))? = Some(Codes::new(counts, symbols)?);
            }
            rest = after;
        }
        Some(())
    }

    fn take_steps(&mut self) -> Option<()> {
        let segment = self.segment()?;
        let mut rest = &segment[..];
        while let Some((place, table)) = rest.split_first() {
            let (first, after) = if place >> 4 == 0 {
                let (table, after) = table.split_first_chunk::<64>()?;
                (table[0].into(), after)
            } else {
                let (table, after) = table.split_first_chunk::<128>()?;
                (u16::from_be_bytes([table[0], table[1]]).into(), after)
            };
            *self.steps.get_mut(usize::from(place & 15))? = Some(first);
            rest = after;
        }
        Some(())
    }

    /// Reads to the end of the scan, and returns what is in it if that is `wanted`.
    fn scan(&mut self, wanted: bool) -> Option<Vec<u8>> {
        let mut scan = Vec::new();
        let mut marked = false;
        while scan.len() <= MOST_SCAN {
            let held = self.file.fill_buf().ok()?;
            let ends = |&byte: &u8| {
                // A 0 makes the 0xFF before it an ordinary number, and some markers are inside of a scan.
                let end = marked && !matches!(byte, 0 | 0xD0..=0xD7 | 0xFF);
                marked = byte == 0xFF;
                end
            };
            let end = held.iter().position(ends);
            let last = end.or_else(|| held.len().checked_sub(1))?;
            if wanted {
                scan.extend(&held[..=last]);
            }
            self.next = end.map(|end| held[end]);
            self.file.consume(last + 1);
            if self.next.is_some() {
                scan.truncate(scan.len().saturating_sub(2));
                return Some(scan);
            }
        }
        None
    }

    fn orientation(&self) -> u16 {
        let number = || {
            let (fields, list) = Fields::open(&self.exif)?;
            u16::try_from(fields.number(list, 0x0112)?).ok()
        };
        number().unwrap_or(1)
    }

    /// Whether its colours are those of a usual screen.
    fn usual_colours(&self) -> bool {
        let said = || {
            let (fields, list) = Fields::open(&self.exif)?;
            let more = fields.number(list, 0x8769)?;
            fields.number(more as usize, 0xA001)
        };
        // Its name is written in one of these ways, depending on the kind of profile.
        let named = |name: &[u8]| self.profile.windows(name.len()).any(|w| w == name);
        let profile = self.profile.is_empty() || named(b"sRGB") || named(b"s\0R\0G\0B");
        profile && said().is_none_or(|said| said == 1)
    }

    /// The smallest picture saved behind the photo that is enough.
    fn saved(&mut self, size: u32) -> Option<Vec<u8>> {
        let (start, index) = self.index.clone()?;
        let back = self.file.stream_position().ok()?;
        let found = self.look_for_saved(start, &index, size);
        self.file.seek(SeekFrom::Start(back)).ok()?;
        found
    }

    fn look_for_saved(&mut self, start: u64, index: &[u8], size: u32) -> Option<Vec<u8>> {
        let all = pictures(index)?;
        // The photo itself is the first. If it does not end where the index says, a program has written it anew.
        let first = all.first().filter(|first| first.place == 0)?;
        if !self.ends_at(first.length.into())? {
            return None;
        }
        let mut saved: Vec<_> = all.iter().filter(|p| p.is_saved()).collect();
        saved.sort_by_key(|p| p.length);
        let frame = self.frame.clone()?;
        saved.into_iter().find_map(|p| {
            let place = start + u64::from(p.place);
            if p.length > MOST_SAVED || place < u64::from(first.length) {
                return None;
            }
            self.file.seek(SeekFrom::Start(place)).ok()?;
            let mut bytes = Vec::new();
            let mut part = self.file.by_ref().take(p.length.into());
            part.read_to_end(&mut bytes).ok()?;
            if bytes.len() != p.length as usize {
                return None;
            }
            let mut cursor = std::io::Cursor::new(&bytes);
            let mut photo = Photo::open(&mut cursor)?;
            photo.next_scan()?;
            let own = photo.frame.as_ref()?;
            let good = own.width.max(own.height) >= size && own.like(&frame);
            (good && photo.usual_colours()).then_some(bytes)
        })
    }

    /// Whether a JPEG ends at this place of the file, but for zeros that fill it up.
    fn ends_at(&mut self, end: u64) -> Option<bool> {
        let start = end.saturating_sub(4096);
        self.file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = vec![0; (end - start) as usize];
        self.file.read_exact(&mut tail).ok()?;
        let filled = tail.iter().rposition(|&b| b != 0)?;
        Some(tail[..=filled].ends_with(&[0xFF, 0xD9]))
    }

    /// The photo at an eighth of its size, from its first scans, the first of which is `scan`.
    fn eighth(&mut self, mut scan: Scan, size: u32) -> Option<Part> {
        let frame = self.frame.clone()?;
        let (width, height) = (frame.width.div_ceil(8), frame.height.div_ceil(8));
        let known = match &frame.planes[..] {
            [_] => true,
            [first, _, _] => self.split && first.id != b'R',
            _ => false,
        };
        if !frame.progressive || !known || width.max(height) < size {
            return None;
        }
        let mut found: Vec<Option<Averages>> = frame.planes.iter().map(|_| None).collect();
        loop {
            let wanted = scan.averages();
            let data = self.scan(wanted)?;
            if wanted {
                read_averages(&data, &scan, &frame, &self.codes, self.restart, &mut found)?;
            }
            if found.iter().all(Option::is_some) {
                break;
            }
            scan = self.next_scan()?;
        }
        let found: Vec<Averages> = found.into_iter().flatten().collect();
        let steps = frame.planes.iter().map(|p| *self.steps.get(p.steps)?);
        let steps: Option<Vec<i32>> = steps.collect();
        let pixels = colours(&frame, &found, &steps?, (width as usize, height as usize));
        Some(Part::Eighth(width, height, pixels))
    }
}

/// One of the pictures in the index.
struct Listed {
    kind: u32,
    length: u32,
    /// Counted from the start of the index, and 0 for the photo itself.
    place: u32,
}

impl Listed {
    /// Whether it is a smaller copy of the photo. What a phone saves about how bright things are is not.
    fn is_saved(&self) -> bool {
        (0x01_0001..=0x01_FFFF).contains(&(self.kind & 0xFF_FFFF))
    }
}

fn pictures(index: &[u8]) -> Option<Vec<Listed>> {
    let (fields, list) = Fields::open(index)?;
    let field = fields.find(list, 0xB002)?;
    let count = fields.long(field + 4)? as usize / 16;
    let start = fields.long(field + 8)? as usize;
    // No camera saves more.
    (0..count.min(16))
        .map(|n| {
            let at = start + n * 16;
            Some(Listed {
                kind: fields.long(at)?,
                length: fields.long(at + 4)?,
                place: fields.long(at + 8)?,
            })
        })
        .collect()
}

/// Numbered fields as in a TIFF, which is what the notes of a camera and the index are made of.
#[derive(Clone, Copy)]
struct Fields<'a> {
    bytes: &'a [u8],
    /// Whether the low byte of a number comes first.
    little: bool,
}

impl<'a> Fields<'a> {
    /// The fields, and where the first list of them is.
    fn open(bytes: &'a [u8]) -> Option<(Self, usize)> {
        let little = match bytes.first_chunk()? {
            b"II\x2A\0" => true,
            b"MM\0\x2A" => false,
            _ => return None,
        };
        let fields = Fields { bytes, little };
        Some((fields, fields.long(4)? as usize))
    }

    fn short(self, at: usize) -> Option<u16> {
        let bytes = *self.bytes.get(at..)?.first_chunk()?;
        Some(match self.little {
            true => u16::from_le_bytes(bytes),
            false => u16::from_be_bytes(bytes),
        })
    }

    fn long(self, at: usize) -> Option<u32> {
        let bytes = *self.bytes.get(at..)?.first_chunk()?;
        Some(match self.little {
            true => u32::from_le_bytes(bytes),
            false => u32::from_be_bytes(bytes),
        })
    }

    fn find(self, list: usize, tag: u16) -> Option<usize> {
        let count = usize::from(self.short(list)?);
        let mut places = (0..count).map(|n| list + 2 + n * 12);
        places.find(|&place| self.short(place) == Some(tag))
    }

    fn number(self, list: usize, tag: u16) -> Option<u32> {
        let place = self.find(list, tag)?;
        match self.short(place + 2)? {
            3 => self.short(place + 8).map(u32::from),
            4 => self.long(place + 8),
            _ => None,
        }
    }
}

/// The average of each block of 8 by 8 pixels of a plane.
struct Averages {
    across: usize,
    numbers: Vec<i16>,
}

/// Reads the averages in `data`. After `restart` units each plane begins anew, unless that is 0.
fn read_averages(
    data: &[u8],
    scan: &Scan,
    frame: &Frame,
    codes: &[Option<Codes>],
    restart: usize,
    found: &mut [Option<Averages>],
) -> Option<()> {
    struct Reading<'a> {
        codes: &'a Codes,
        blocks: (usize, usize),
        averages: Averages,
        /// Each number is written as the difference from the one before.
        last: i32,
        plane: usize,
    }
    let mut units = frame.units();
    let mut all = Vec::with_capacity(scan.planes.len());
    for &(plane, table) in &scan.planes {
        let blocks = frame.planes.get(plane)?.blocks;
        let across = units.0 * blocks.0;
        all.push(Reading {
            codes: codes.get(table)?.as_ref()?,
            blocks,
            averages: Averages {
                across,
                numbers: vec![0; across * units.1 * blocks.1],
            },
            last: 0,
            plane,
        });
    }
    match &mut all[..] {
        [] => return None,
        // On its own, a plane has one block in each unit, and none outside of the photo.
        [only] => {
            units = frame.blocks_of(only.blocks);
            only.blocks = (1, 1);
        }
        _ => {}
    }
    let mut bits = Bits::new(data);
    // The middle of what the bits that were left out could be.
    let half = (1i64 << scan.left_out) >> 1;
    for unit in 0..units.0 * units.1 {
        if restart > 0 && unit > 0 && unit % restart == 0 {
            bits.restart()?;
            all.iter_mut().for_each(|r| r.last = 0);
        }
        let (x, y) = (unit % units.0, unit / units.0);
        for r in &mut all {
            for block in 0..r.blocks.0 * r.blocks.1 {
                r.last = r.last.checked_add(r.codes.difference(&mut bits)?)?;
                let x = x * r.blocks.0 + block % r.blocks.0;
                let y = y * r.blocks.1 + block / r.blocks.0;
                let number = i16::try_from((i64::from(r.last) << scan.left_out) + half).ok()?;
                *r.averages.numbers.get_mut(y * r.averages.across + x)? = number;
            }
        }
    }
    if !bits.were_there() {
        return None;
    }
    for r in all {
        *found.get_mut(r.plane)? = Some(r.averages);
    }
    Some(())
}

/// Four bytes for each pixel, blue first.
fn colours(frame: &Frame, all: &[Averages], steps: &[i32], size: (usize, usize)) -> Vec<u8> {
    let most = frame.most();
    let mut out = Vec::with_capacity(size.0 * size.1 * 4);
    for y in 0..size.1 {
        for x in 0..size.0 {
            // Each from 0 in the middle. The number of a block is 8 times its average.
            let mut levels = [0; 3];
            for (n, (averages, plane)) in all.iter().zip(&frame.planes).enumerate() {
                let (x, y) = (x * plane.blocks.0 / most.0, y * plane.blocks.1 / most.1);
                let number = averages.numbers.get(y * averages.across + x);
                let number = i32::from(number.copied().unwrap_or(0)) * steps[n];
                // A damaged file can have anything.
                levels[n] = ((number + 4) >> 3).clamp(-1024, 1024);
            }
            let [light, blue, red] = levels;
            let level = |of_blue: i32, of_red: i32| {
                let more = (of_blue * blue + of_red * red + (1 << 15)) >> 16;
                (light + 128 + more).clamp(0, 255) as u8
            };
            out.extend([
                level(116_130, 0),
                level(-22_554, -46_802),
                level(0, 91_881),
                255,
            ]);
        }
    }
    out
}

/// Huffman codes, by their lengths of up to 16 bits.
#[derive(Debug)]
struct Codes {
    /// For each length, the lowest 16 bits that begin with none of its codes nor a shorter one.
    ends: [u32; 16],
    /// What makes the place of its symbol out of a code.
    places: [u32; 16],
    symbols: Vec<u8>,
}

impl Codes {
    fn new(counts: &[u8; 16], symbols: &[u8]) -> Option<Codes> {
        let (mut ends, mut places) = ([0; 16], [0; 16]);
        let (mut code, mut place) = (0u32, 0u32);
        for (n, &count) in counts.iter().enumerate() {
            places[n] = place.wrapping_sub(code);
            code += u32::from(count);
            place += u32::from(count);
            if code > 2 << n {
                return None;
            }
            ends[n] = code << (15 - n);
            code <<= 1;
        }
        let symbols = symbols.to_vec();
        Some(Codes {
            ends,
            places,
            symbols,
        })
    }

    /// The next number: how many bits it has, and then those. The lower half stands for numbers below 0.
    fn difference(&self, bits: &mut Bits) -> Option<i32> {
        bits.fill();
        let next = bits.next(16);
        let n = self.ends.iter().position(|&end| next < end)?;
        bits.skip(n as u32 + 1);
        let place = (next >> (15 - n)).wrapping_add(self.places[n]);
        let length = u32::from(*self.symbols.get(place as usize)?);
        // With 8 bits for a colour, no average differs by more.
        if length > 11 {
            return None;
        }
        let number = bits.next(length) as i32;
        bits.skip(length);
        let lower = length > 0 && number >> (length - 1) == 0;
        Some(if lower {
            number - (1 << length) + 1
        } else {
            number
        })
    }
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    /// The next ones, from the highest on.
    held: u64,
    count: u32,
    /// How many of them are zeros that stand for what comes after the last one.
    made_up: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits {
            data,
            at: 0,
            held: 0,
            count: 0,
            made_up: 0,
        }
    }

    fn fill(&mut self) {
        while self.count <= 56 {
            let byte = match self.data.get(self.at..) {
                Some([0xFF, 0, ..]) => {
                    self.at += 2;
                    0xFF
                }
                Some(&[byte @ 0..=0xFE, ..]) => {
                    self.at += 1;
                    byte
                }
                _ => {
                    self.made_up += 8;
                    0
                }
            };
            self.held |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    fn next(&self, many: u32) -> u32 {
        (self.held >> 48 >> (16 - many)) as u32
    }

    fn skip(&mut self, many: u32) {
        self.held <<= many;
        self.count = self.count.saturating_sub(many);
    }

    fn were_there(&self) -> bool {
        self.made_up <= self.count
    }

    fn restart(&mut self) -> Option<()> {
        if !self.were_there() {
            return None;
        }
        let rest = self.data.get(self.at..)?;
        let filled = rest.iter().take_while(|&&b| b == 0xFF).count();
        if filled == 0 || !matches!(rest.get(filled), Some(0xD0..=0xD7)) {
            return None;
        }
        let at = self.at + filled + 1;
        *self = Bits {
            at,
            ..Bits::new(self.data)
        };
        Some(())
    }
}

#[cfg(test)]
mod tests;
