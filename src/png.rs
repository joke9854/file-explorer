//! Writes a picture as PNG, for what was copied as a picture and is pasted as a file.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

/// What every PNG begins with.
pub const HEAD: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
/// Blue, green, red and one that means nothing, as Windows has them.
const FROM: usize = 4;
const TO: usize = 3;
/// Nearly as small as the best, and several times as fast.
const PRESSED: Compression = Compression::new(4);

/// The picture from the top left, without gaps between its rows.
pub fn of(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let row = width as usize * FROM;
    if width == 0 || height == 0 || pixels.len() != row.checked_mul(height as usize)? {
        return None;
    }
    let mut to = ZlibEncoder::new(Vec::new(), PRESSED);
    let long = width as usize * TO;
    let (mut above, mut now) = (vec![0u8; long], vec![0u8; long]);
    let mut tries = [
        vec![0u8; long + 1],
        vec![0u8; long + 1],
        vec![0u8; long + 1],
    ];
    for from in pixels.chunks(row) {
        let from = from.as_chunks::<FROM>().0;
        for (to, from) in now.as_chunks_mut::<TO>().0.iter_mut().zip(from) {
            (to[0], to[1], to[2]) = (from[2], from[1], from[0]);
        }
        // As it is, compared with the pixel to the left, and with the one above. The one with the smallest numbers is pressed best.
        for (way, line) in tries.iter_mut().enumerate() {
            line[0] = way as u8;
            for i in 0..long {
                let other = match way {
                    0 => 0,
                    1 => i.checked_sub(TO).map_or(0, |i| now[i]),
                    _ => above[i],
                };
                line[i + 1] = now[i].wrapping_sub(other);
            }
        }
        let size = |line: &&Vec<u8>| -> u64 {
            let far = |&b: &u8| u64::from((b as i8).unsigned_abs());
            line[1..].iter().map(far).sum()
        };
        to.write_all(tries.iter().min_by_key(size)?).ok()?;
        std::mem::swap(&mut above, &mut now);
    }
    let data = to.finish().ok()?;
    let mut all = HEAD.to_vec();
    let mut part = |kind: &[u8; 4], data: &[u8]| {
        all.extend((data.len() as u32).to_be_bytes());
        let start = all.len();
        all.extend(kind);
        all.extend(data);
        let sum = crc32fast::hash(&all[start..]);
        all.extend(sum.to_be_bytes());
    };
    let mut first = [width.to_be_bytes(), height.to_be_bytes()].concat();
    // Eight bits for each of three colours, pressed and compared in the usual way, all at once.
    first.extend([8, 2, 0, 0, 0]);
    part(b"IHDR", &first);
    for data in data.chunks(1 << 30) {
        part(b"IDAT", data);
    }
    part(b"IEND", &[]);
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Reads back what `of` wrote, as others would.
    fn read(png: &[u8]) -> (u32, u32, Vec<u8>) {
        assert!(png.starts_with(&HEAD));
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        let (mut at, mut data, mut size, mut kinds) = (8, Vec::new(), (0, 0), Vec::new());
        while at < png.len() {
            let len = number(at) as usize;
            let all = &png[at + 4..at + 8 + len];
            assert_eq!(number(at + 8 + len), crc32fast::hash(all));
            match &all[..4] {
                b"IHDR" => size = (number(at + 8), number(at + 12)),
                b"IDAT" => data.extend(&all[4..]),
                _ => {}
            }
            kinds.push(all[..4].to_vec());
            at += 12 + len;
        }
        assert_eq!(kinds.last().unwrap(), b"IEND");
        let mut lines = Vec::new();
        flate2::read::ZlibDecoder::new(&data[..])
            .read_to_end(&mut lines)
            .unwrap();
        let long = size.0 as usize * 3;
        let mut out: Vec<u8> = Vec::new();
        for (y, line) in lines.chunks(long + 1).enumerate() {
            for i in 0..long {
                let other = match line[0] {
                    0 => 0,
                    1 if i < 3 => 0,
                    1 => out[y * long + i - 3],
                    _ if y == 0 => 0,
                    _ => out[(y - 1) * long + i],
                };
                out.push(line[i + 1].wrapping_add(other));
            }
        }
        (size.0, size.1, out)
    }

    #[test]
    fn pictures_stay_as_they_are() {
        for (w, h) in [(1, 1), (3, 2), (64, 40), (5, 300)] {
            let mut pixels = Vec::new();
            let mut wanted = Vec::new();
            for i in 0..w * h {
                let (x, y) = (i % w, i / w);
                // Flat, smooth and noisy parts, so that every way of comparing is used.
                let at = match y % 3 {
                    0 => [7, 200, 90],
                    1 => [(x * 4) as u8, (x + y) as u8, 255],
                    _ => [
                        (i * 7919 % 251) as u8,
                        (i * 104_729 % 241) as u8,
                        (i % 13) as u8,
                    ],
                };
                pixels.extend([at[0], at[1], at[2], 99]);
                wanted.extend([at[2], at[1], at[0]]);
            }
            assert_eq!(read(&of(w, h, &pixels).unwrap()), (w, h, wanted));
        }
        assert_eq!(of(0, 5, &[]), None);
        assert_eq!(of(2, 2, &[0; 15]), None);
    }

    #[test]
    fn plain_areas_take_no_room() {
        let png = of(1000, 1000, &[250; 4_000_000]).unwrap();
        assert!(png.len() < 20_000, "{}", png.len());
    }
}
