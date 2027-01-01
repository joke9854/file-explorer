use super::*;
use std::io::Cursor;

/// Bits as they are written in a scan.
#[derive(Default)]
struct Written {
    bytes: Vec<u8>,
    byte: u8,
    count: u8,
}

impl Written {
    fn put(&mut self, number: i32, bits: u32) {
        for bit in (0..bits).rev() {
            self.byte = self.byte << 1 | (number >> bit & 1) as u8;
            self.count += 1;
            if self.count == 8 {
                self.bytes.push(self.byte);
                if self.byte == 0xFF {
                    self.bytes.push(0);
                }
                (self.byte, self.count) = (0, 0);
            }
        }
    }

    /// Its length as a code of 4 bits, and then the number itself.
    fn difference(&mut self, number: i32) {
        let length = 32 - number.unsigned_abs().leading_zeros();
        self.put(length as i32, 4);
        self.put(if number < 0 { number - 1 } else { number }, length);
    }

    fn end(&mut self) {
        while self.count > 0 {
            self.put(1, 1);
        }
    }
}

/// A JPEG that has the averages of its blocks and nothing more.
#[derive(Clone)]
struct Made {
    size: (u16, u16),
    progressive: bool,
    planes: Vec<(u8, u8)>,
    /// Whether each plane has a scan of its own.
    apart: bool,
    restart: u16,
    left_out: u8,
    segments: Vec<(u8, Vec<u8>)>,
}

const LARGE: (u16, u16) = (3600, 2400);

fn made(size: (u16, u16)) -> Made {
    Made {
        size,
        progressive: true,
        planes: vec![(2, 2), (1, 1), (1, 1)],
        apart: false,
        restart: 0,
        left_out: 0,
        segments: Vec::new(),
    }
}

/// How bright, blue and red the quarters are: red and green above, blue and yellow below.
fn quarters(plane: usize, x: usize, y: usize) -> i32 {
    let plane = plane.min(2);
    match (x < 50, y < 50) {
        (true, true) => [76, 85, 230][plane],
        (false, true) => [150, 44, 40][plane],
        (true, false) => [60, 220, 107][plane],
        (false, false) => [210, 16, 146][plane],
    }
}

impl Made {
    fn with(mut self, marker: u8, content: Vec<u8>) -> Made {
        self.segments.push((marker, content));
        self
    }

    fn file(&self) -> Vec<u8> {
        let mut file = vec![0xFF, 0xD8];
        let mut put = |marker: u8, content: &[u8]| {
            file.extend([0xFF, marker]);
            file.extend((content.len() as u16 + 2).to_be_bytes());
            file.extend(content);
        };
        for (marker, content) in &self.segments {
            put(*marker, content);
        }
        // With steps of 8, a number is as large as the average is over 128.
        put(0xDB, &[&[0][..], &[8; 64]].concat());
        let [width, height] = [self.size.0, self.size.1].map(u16::to_be_bytes);
        let count = self.planes.len() as u8;
        let mut frame = vec![8, height[0], height[1], width[0], width[1], count];
        for (id, plane) in (1..).zip(&self.planes) {
            frame.extend([id, plane.0 << 4 | plane.1, 0]);
        }
        put(if self.progressive { 0xC2 } else { 0xC0 }, &frame);
        // 12 codes of 4 bits.
        let counts = [0, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let symbols: Vec<u8> = (0..12).collect();
        put(0xC4, &[&[0][..], &counts, &symbols].concat());
        put(0xDD, &self.restart.to_be_bytes());
        let read = Frame::read(&frame, true).unwrap();
        let all: Vec<usize> = (0..self.planes.len()).collect();
        for scan in all.chunks(if self.apart { 1 } else { all.len() }) {
            let mut head = vec![scan.len() as u8];
            head.extend(scan.iter().flat_map(|&p| [p as u8 + 1, 0]));
            head.extend([0, 0, self.left_out]);
            file.extend([0xFF, 0xDA]);
            file.extend((head.len() as u16 + 2).to_be_bytes());
            file.extend(head);
            file.extend(self.scan(scan, &read));
        }
        file.extend([0xFF, 0xD9]);
        file
    }

    fn scan(&self, scan: &[usize], frame: &Frame) -> Vec<u8> {
        let alone = scan.len() == 1;
        let units = match alone {
            true => frame.blocks_of(frame.planes[scan[0]].blocks),
            false => frame.units(),
        };
        let (mut bits, mut last) = (Written::default(), [0; 4]);
        for unit in 0..units.0 * units.1 {
            let restart = usize::from(self.restart);
            if restart > 0 && unit > 0 && unit % restart == 0 {
                bits.end();
                let n = unit / restart - 1;
                bits.bytes.extend([0xFF, 0xD0 + (n % 8) as u8]);
                last = [0; 4];
            }
            for &plane in scan {
                let all = frame.planes[plane].blocks;
                let blocks = if alone { (1, 1) } else { all };
                let (across, down) = frame.blocks_of(all);
                for block in 0..blocks.0 * blocks.1 {
                    let x = unit % units.0 * blocks.0 + block % blocks.0;
                    let y = unit / units.0 * blocks.1 + block / blocks.0;
                    let level = quarters(plane, x * 100 / across, y * 100 / down);
                    let number = (level - 128) >> self.left_out;
                    bits.difference(number - last[plane]);
                    last[plane] = number;
                }
            }
        }
        bits.end();
        bits.bytes
    }
}

fn look(file: &[u8], size: u32) -> Option<Found> {
    find(&mut Cursor::new(file), size)
}

/// The first letters of the colours in the quarters.
fn seen(found: &Found) -> String {
    let Part::Eighth(width, height, pixels) = &found.part else {
        return "saved".into();
    };
    let places = [(1, 1), (3, 1), (1, 3), (3, 3)];
    let letters = places.iter().map(|(x, y)| {
        let at = height * y / 4 * width + width * x / 4;
        let [blue, green, red, alpha] = pixels.as_chunks::<4>().0[at as usize];
        assert_eq!(alpha, 255);
        match (red > 128, green > 128, blue > 128) {
            (true, false, false) => 'r',
            (false, true, false) => 'g',
            (false, false, true) => 'b',
            (true, true, false) => 'y',
            _ => '?',
        }
    });
    letters.collect()
}

#[test]
fn the_first_scans_show_the_whole_photo() {
    for planes in [
        vec![(1, 1); 3],
        vec![(2, 2), (1, 1), (1, 1)],
        vec![(2, 1), (1, 1), (1, 1)],
    ] {
        for (apart, restart, left_out) in [(false, 0, 0), (true, 0, 1), (false, 7, 1), (true, 5, 0)]
        {
            let file = Made {
                planes: planes.clone(),
                apart,
                restart,
                left_out,
                ..made((3601, 2399))
            };
            let found = look(&file.file(), 256).unwrap();
            assert_eq!(seen(&found), "rgby", "{planes:?} {apart} {restart}");
            let Part::Eighth(width, height, pixels) = found.part else {
                unreachable!()
            };
            assert_eq!((width, height), (451, 300));
            assert_eq!(pixels.len(), 451 * 300 * 4);
        }
    }
    // Grey: as bright as it was.
    let grey = Made {
        planes: vec![(1, 1)],
        ..made(LARGE)
    };
    let Part::Eighth(_, _, pixels) = look(&grey.file(), 256).unwrap().part else {
        unreachable!()
    };
    assert_eq!(pixels[..4], [76, 76, 76, 255]);
}

#[test]
fn whatever_is_not_understood_is_left_to_windows() {
    let good = made(LARGE);
    assert!(look(&good.file(), 450).is_some());
    assert!(
        look(&good.file(), 451).is_none(),
        "not enough for that size"
    );
    assert!(look(&made((3000, 2000)).file(), 256).is_none(), "small");
    let whole = Made {
        progressive: false,
        ..good.clone()
    };
    assert!(look(&whole.file(), 256).is_none(), "not progressive");
    let inks = Made {
        planes: vec![(1, 1); 4],
        ..good.clone()
    };
    assert!(look(&inks.file(), 256).is_none(), "colours for printing");
    let adobe = |split: u8| [&b"Adobe\0\x64\0\0\0\0"[..], &[split]].concat();
    assert!(look(&good.clone().with(0xEE, adobe(0)).file(), 256).is_none());
    assert!(look(&good.clone().with(0xEE, adobe(1)).file(), 256).is_some());
    let profile = |name: &[u8]| [PROFILE, &[1, 1], name].concat();
    for (name, usual) in [
        (&b"desc sRGB IEC61966-2.1"[..], true),
        (b"\0s\0R\0G\0B", true),
        (b"Display P3", false),
        (b"Adobe RGB (1998)", false),
    ] {
        let found = look(&good.clone().with(0xE2, profile(name)).file(), 256);
        assert_eq!(found.is_some(), usual);
    }
    // What the camera says about colours: 1 is usual.
    for (colours, usual) in [(1, true), (2, false), (0xFFFF, false)] {
        let file = good.clone().with(0xE1, exif(1, colours)).file();
        assert_eq!(look(&file, 256).is_some(), usual, "{colours}");
    }
}

#[test]
fn a_damaged_photo_never_does_harm() {
    let file = Made {
        restart: 900,
        ..made(LARGE)
    };
    let file = file.file();
    for end in (0..700)
        .step_by(3)
        .chain((700..file.len() - 1).step_by(99_973))
    {
        assert!(look(&file[..end], 256).is_none(), "{end}");
    }
    for at in (150..330)
        .step_by(2)
        .chain((330..file.len()).step_by(299_993))
    {
        for byte in [0, 1, 0x7F, 0xD9, 0xFF] {
            let mut file = file.clone();
            file[at] = byte;
            let _ = look(&file, 256);
        }
    }
}

/// Notes of a camera: how it was held, and its colours.
fn exif(held: u16, colours: u16) -> Vec<u8> {
    let mut out = [EXIF, b"MM\0\x2A\0\0\0\x08\0\x02"].concat();
    let mut field = |tag: u16, kind: u16, number: u32| {
        out.extend(tag.to_be_bytes());
        out.extend(kind.to_be_bytes());
        out.extend(1u32.to_be_bytes());
        out.extend(number.to_be_bytes());
    };
    field(0x0112, 3, u32::from(held) << 16);
    field(0x8769, 4, 38);
    out.extend([0; 4]);
    out.extend(1u16.to_be_bytes());
    out.extend(0xA001u16.to_be_bytes());
    out.extend(3u16.to_be_bytes());
    out.extend(1u32.to_be_bytes());
    out.extend((u32::from(colours) << 16).to_be_bytes());
    out.extend([0; 4]);
    out
}

fn index(all: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut out = [INDEX, b"II\x2A\0\x08\0\0\0\x01\0\x02\xB0\x07\0"].concat();
    out.extend((all.len() as u32 * 16).to_le_bytes());
    out.extend(26u32.to_le_bytes());
    out.extend([0; 4]);
    for &(kind, length, place) in all {
        out.extend([kind, length, place, 0].map(u32::to_le_bytes).concat());
    }
    out
}

/// A usual photo with pictures behind it, each with its kind in the index.
fn with_saved(saved: &[(u32, Vec<u8>)]) -> Vec<u8> {
    with_saved_in(LARGE, saved)
}

fn with_saved_in(size: (u16, u16), saved: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let photo = |first: u32| {
        let photo = Made {
            progressive: false,
            ..made(size)
        };
        let photo = photo.with(0xE1, exif(6, 1));
        // The index counts from behind its mark.
        let before = 2 + photo.segments[0].1.len() as u32 + 4 + 8;
        let mut all = vec![(0x2003_0000, first, 0)];
        let mut place = first.wrapping_sub(before);
        for (kind, bytes) in saved {
            all.push((*kind, bytes.len() as u32, place));
            place = place.wrapping_add(bytes.len() as u32);
        }
        photo.with(0xE2, index(&all)).file()
    };
    let mut file = photo(photo(0).len() as u32);
    saved.iter().for_each(|(_, bytes)| file.extend(bytes));
    file
}

const SAVED: u32 = 0x01_0002;

#[test]
fn the_smallest_saved_picture_that_is_enough_is_taken() {
    let (small, large) = (made((300, 200)).file(), made((1620, 1080)).file());
    let file = with_saved(&[(SAVED, large.clone()), (0x01_0001, small.clone())]);
    let found = look(&file, 256).unwrap();
    // The photo itself says how the camera was held.
    assert_eq!(found.orientation, 6);
    assert_eq!(found.part, Part::Saved(small.clone()));
    // For a large thumbnail that is only worth it with a larger photo.
    assert!(look(&file, 768).is_none());
    let in_large = with_saved_in(
        (6000, 4000),
        &[(SAVED, large.clone()), (SAVED, small.clone())],
    );
    assert_eq!(look(&in_large, 768).unwrap().part, Part::Saved(large));
    assert!(look(&file, 1700).is_none());
    // What a phone saves about brightness, and one that was cut in another way.
    assert!(look(&with_saved(&[(0x05_0000, small.clone())]), 256).is_none());
    assert!(look(&with_saved(&[(0, small)]), 256).is_none());
    assert!(look(&with_saved(&[(SAVED, made((300, 300)).file())]), 256).is_none());
    let strange = made((300, 200)).with(0xE2, [PROFILE, b"\x01\x01Display P3"].concat());
    assert!(look(&with_saved(&[(SAVED, strange.file())]), 256).is_none());
}

#[test]
fn a_photo_that_was_changed_does_not_show_how_it_was() {
    let small = made((300, 200)).file();
    let file = with_saved(&[(SAVED, small.clone())]);
    let end = file.len() - small.len();
    assert!(look(&file, 256).is_some());
    // A program wrote the photo anew and left the index and what is behind it: longer or shorter than it was.
    let mut longer = file.clone();
    longer.splice(end - 2..end - 2, [1, 2, 3, 4]);
    assert!(look(&longer, 256).is_none());
    let mut shorter = file.clone();
    shorter.drain(end - 40..end - 30);
    assert!(look(&shorter, 256).is_none());
    // Or left out what was behind it.
    assert!(look(&file[..end], 256).is_none());
    assert!(look(&file[..file.len() - 1], 256).is_none());
}
