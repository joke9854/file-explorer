//! Making pictures smaller. They have four bytes per pixel, already multiplied by alpha.

/// The largest size that fits in a square of this many pixels with the same proportions.
/// Small pictures keep their size.
pub fn fit(width: u32, height: u32, most: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= most {
        return (width, height);
    }
    let part = |n: u32| {
        let scaled = (n as u64 * most as u64 + long as u64 / 2) / long as u64;
        (scaled as u32).max(1)
    };
    (part(width), part(height))
}

/// Multiplies the colours by alpha, unless they are already. Windows gives thumbnails of see-through
/// pictures without that, although other programs that make thumbnails may differ. Where a colour is
/// stronger than its alpha, it cannot have been done.
pub fn multiply_alpha(pixels: &mut [u8]) {
    let pixels = pixels.as_chunks_mut::<4>().0;
    // Rounding can make a difference of one.
    let plain = |p: &[u8; 4]| p[..3].iter().any(|&c| c > p[3].saturating_add(1));
    if pixels.iter().any(plain) {
        for p in pixels {
            let a = p[3] as u32;
            p[..3]
                .iter_mut()
                .for_each(|c| *c = ((*c as u32 * a + 127) / 255) as u8);
        }
    }
}

/// How much each old pixel along one side adds to a new one: the first old one, and the parts.
/// These are the weights of Lanczos, which keeps far more detail than an average of what is covered.
fn spans(old: u32, new: u32) -> Vec<(usize, Vec<f32>)> {
    const LOBES: f64 = 3.0;
    let step = old as f64 / new as f64;
    let sinc = |x: f64| {
        let x = x * std::f64::consts::PI;
        if x == 0.0 { 1.0 } else { x.sin() / x }
    };
    let span = |n: u32| {
        let middle = (n as f64 + 0.5) * step;
        let first = (middle - LOBES * step).max(0.0) as usize;
        let last = ((middle + LOBES * step).ceil() as usize).min(old as usize);
        let part = |i: usize| {
            let x = (i as f64 + 0.5 - middle) / step;
            if x.abs() < LOBES {
                sinc(x) * sinc(x / LOBES)
            } else {
                0.0
            }
        };
        let parts: Vec<f64> = (first..last).map(part).collect();
        // Fewer reach beyond the edge, so they have to be made whole again.
        let sum: f64 = parts.iter().sum();
        (first, parts.iter().map(|p| (p / sum) as f32).collect())
    };
    (0..new).map(span).collect()
}

/// Makes a picture smaller in one go, and a little sharper, since small ones look soft.
pub fn shrink(pixels: &[u8], old: (u32, u32), new: (u32, u32)) -> Vec<u8> {
    let mut shrinker = Shrinker::new(old, new);
    let rows = pixels.chunks_exact(old.0 as usize * 4);
    rows.for_each(|row| shrinker.row(row));
    shrinker.finish()
}

/// The same for a picture that arrives row by row, so that a huge one never has to be in memory.
pub struct Shrinker {
    /// So many pixels to each side are averaged first where there are far more than needed. This
    /// takes a fraction of the time and looks the same.
    block: usize,
    width: usize,
    /// The sums of the rows of a block so far, and how many rows that were.
    sums: Vec<[u32; 4]>,
    summed: usize,
    columns: Vec<(usize, Vec<f32>)>,
    /// The parts of the new rows, and which old row comes next.
    rows: Vec<(usize, Vec<f32>)>,
    next: usize,
    /// The new rows as far as they are known. Those before `done` are complete.
    small: Vec<[f32; 4]>,
    done: usize,
}

impl Shrinker {
    pub fn new(old: (u32, u32), new: (u32, u32)) -> Self {
        /// How many pixels for each new one are left for Lanczos.
        const SPARE: u32 = 4;
        let block = (old.0 / new.0).min(old.1 / new.1) / SPARE;
        let block = block.max(1);
        let (w, h) = (old.0.div_ceil(block), old.1.div_ceil(block));
        Shrinker {
            block: block as usize,
            width: old.0 as usize,
            sums: vec![[0; 4]; if block > 1 { w as usize } else { 0 }],
            summed: 0,
            columns: spans(w, new.0),
            rows: spans(h, new.1),
            next: 0,
            small: vec![[0.0; 4]; new.0 as usize * new.1 as usize],
            done: 0,
        }
    }

    /// Takes the next row.
    pub fn row(&mut self, row: &[u8]) {
        let pixels = row.as_chunks::<4>().0;
        if self.block == 1 {
            let columns = std::mem::take(&mut self.columns);
            let reduced = columns.iter().map(|(first, parts)| {
                let mut out = [0f32; 4];
                for (pixel, part) in pixels[*first..].iter().zip(parts) {
                    for c in 0..4 {
                        out[c] += pixel[c] as f32 * part;
                    }
                }
                out
            });
            let reduced: Vec<[f32; 4]> = reduced.collect();
            self.columns = columns;
            return self.add(&reduced);
        }
        for (sum, block) in self.sums.iter_mut().zip(pixels.chunks(self.block)) {
            for pixel in block {
                for c in 0..4 {
                    sum[c] += pixel[c] as u32;
                }
            }
        }
        self.summed += 1;
        if self.summed == self.block {
            self.end_block();
        }
    }

    fn end_block(&mut self) {
        let mut row = Vec::with_capacity(self.sums.len());
        for (n, sum) in self.sums.iter_mut().enumerate() {
            let across = self.block.min(self.width - n * self.block);
            let count = (across * self.summed) as f32;
            row.push(sum.map(|s| s as f32 / count));
            *sum = [0; 4];
        }
        self.summed = 0;
        let reduced = self.columns.iter().map(|(first, parts)| {
            let mut out = [0f32; 4];
            for (pixel, part) in row[*first..].iter().zip(parts) {
                for c in 0..4 {
                    out[c] += pixel[c] * part;
                }
            }
            out
        });
        let reduced: Vec<[f32; 4]> = reduced.collect();
        self.add(&reduced);
    }

    /// Adds a row that has its new width already to the new rows it is part of.
    fn add(&mut self, reduced: &[[f32; 4]]) {
        let at = self.next;
        self.next += 1;
        let width = reduced.len();
        for (n, (first, parts)) in self.rows.iter().enumerate().skip(self.done) {
            if *first > at {
                break;
            }
            let Some(part) = parts.get(at - first) else {
                self.done = n + 1;
                continue;
            };
            let row = &mut self.small[n * width..][..width];
            for (sum, v) in row.iter_mut().zip(reduced) {
                for c in 0..4 {
                    sum[c] += v[c] * part;
                }
            }
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        if self.summed > 0 {
            self.end_block();
        }
        sharpen(&self.small, self.columns.len())
    }
}

/// The largest size that fits in a box with the same proportions. Small pictures keep their size.
pub fn fit_box(width: u32, height: u32, room: (u32, u32)) -> (u32, u32) {
    if width <= room.0 && height <= room.1 {
        return (width, height);
    }
    let (w, h) = (width as u64, height as u64);
    let (rw, rh) = (room.0.max(1) as u64, room.1.max(1) as u64);
    let part = |n: u64, by: u64, of: u64| ((n * by + of / 2) / of).max(1) as u32;
    if w * rh >= h * rw {
        (rw as u32, part(h, rw, w).min(rh as u32))
    } else {
        (part(w, rh, h).min(rw as u32), rh as u32)
    }
}

/// The part of a picture that has the proportions of the room, made as small as that. A small one stays as large as it is.
/// Of pages it is the upper part, else the middle. Returns the pixels with their width and height.
pub fn fill(pixels: &[u8], old: (u32, u32), room: (u32, u32), page: bool) -> (Vec<u8>, u32, u32) {
    let (w, h) = (old.0.max(1) as u64, old.1.max(1) as u64);
    let (rw, rh) = (room.0.max(1) as u64, room.1.max(1) as u64);
    // As wide or as high as the picture, whichever is less.
    let part = if w * rh > h * rw {
        ((h * rw / rh).max(1), h)
    } else {
        (w, (w * rh / rw).max(1))
    };
    let left = (w - part.0) / 2;
    let top = if page { 0 } else { (h - part.1) / 2 };
    let new = (part.0.min(rw) as u32, part.1.min(rh) as u32);
    let mut small = Shrinker::new((part.0 as u32, part.1 as u32), new);
    let cut = part.0 as usize * 4;
    for row in pixels
        .chunks_exact(w as usize * 4)
        .skip(top as usize)
        .take(part.1 as usize)
    {
        small.row(&row[left as usize * 4..][..cut]);
    }
    (small.finish(), new.0, new.1)
}

/// Whether width and height change places for a picture to be upright. The number from 1 to 8 is what
/// a camera writes about how it was held.
pub fn is_on_its_side(orientation: u16) -> bool {
    (5..=8).contains(&orientation)
}

/// Turns and mirrors a picture so that it is upright.
pub fn upright(pixels: Vec<u8>, width: u32, height: u32, orientation: u16) -> (Vec<u8>, u32, u32) {
    if !(2..=8).contains(&orientation) {
        return (pixels, width, height);
    }
    let (w, h) = (width as usize, height as usize);
    let old = pixels.as_chunks::<4>().0;
    let (new_w, new_h) = if is_on_its_side(orientation) {
        (h, w)
    } else {
        (w, h)
    };
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..new_h {
        for x in 0..new_w {
            let (from_x, from_y) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            out.extend(old[from_y * w + from_x]);
        }
    }
    (out, new_w as u32, new_h as u32)
}

/// Adds a part of the difference to a slightly blurred copy. More than this looks grainy, and
/// leaves bright lines beside dark edges.
fn sharpen(pixels: &[[f32; 4]], width: usize) -> Vec<u8> {
    const AMOUNT: f32 = 0.4;
    /// What a neighbour adds to the blurred copy, along each side: a bell curve of radius 0.6.
    const BESIDE: f32 = 0.166;
    const MIDDLE: f32 = 1.0 - 2.0 * BESIDE;
    let height = pixels.len() / width;
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for y in 0..height {
        let row = |y: usize| &pixels[y * width..][..width];
        let (above, here, below) = (
            row(y.saturating_sub(1)),
            row(y),
            row((y + 1).min(height - 1)),
        );
        for x in 0..width {
            let (left, right) = (x.saturating_sub(1), (x + 1).min(width - 1));
            let sharp = |c: usize| {
                let down = |x: usize| (above[x][c] + below[x][c]) * BESIDE + here[x][c] * MIDDLE;
                let blurred = (down(left) + down(right)) * BESIDE + down(x) * MIDDLE;
                let v = here[x][c];
                v + AMOUNT * (v - blurred)
            };
            // Nothing can be more than solid. Cutting off only the alpha would change the colour.
            let alpha = sharp(3);
            let part = if alpha > 255.0 { 255.0 / alpha } else { 1.0 };
            // This also cuts off what is below 0 or above 255.
            out.extend([0, 1, 2, 3].map(|c| (sharp(c) * part + 0.5) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_proportions() {
        assert_eq!(fit(4000, 3000, 256), (256, 192));
        assert_eq!(fit(3000, 4000, 256), (192, 256));
        assert_eq!(fit(100, 50, 256), (100, 50));
        assert_eq!(fit(1024, 1, 256), (256, 1));
        assert_eq!(fit(256, 256, 256), (256, 256));
    }

    #[test]
    fn fits_in_a_box() {
        assert_eq!(fit_box(4000, 3000, (400, 400)), (400, 300));
        assert_eq!(fit_box(3000, 4000, (400, 400)), (300, 400));
        assert_eq!(fit_box(4000, 3000, (1000, 300)), (400, 300));
        assert_eq!(fit_box(300, 200, (400, 400)), (300, 200));
        assert_eq!(fit_box(100_000, 1, (400, 10)), (400, 1));
        assert_eq!(fit_box(u32::MAX, u32::MAX, (0, 0)), (1, 1));
    }

    #[test]
    fn fills_a_room_with_a_part() {
        // Every pixel says in which column and row it is.
        let picture = |w: u32, h: u32| -> Vec<u8> {
            let all = (0..h).flat_map(|y| (0..w).map(move |x| [x as u8, y as u8, 0, 255]));
            all.flatten().collect()
        };
        for (old, room, page) in [
            ((200, 100), (40, 30), false),
            ((100, 200), (40, 30), false),
            ((100, 200), (40, 30), true),
            ((30, 30), (30, 30), false),
        ] {
            let (pixels, w, h) = fill(&picture(old.0, old.1), old, room, page);
            assert_eq!((w, h), room);
            assert_eq!(pixels.len() as u32, w * h * 4);
            let middle = &pixels[((h / 2 * w + w / 2) * 4) as usize..];
            let near = |v: u8, to: u32| (v as i32 - to as i32).abs() <= 4;
            assert!(near(middle[0], old.0 / 2), "{old:?} {}", middle[0]);
            assert!(page || near(middle[1], old.1 / 2), "{old:?}");
            assert!(!page || pixels[1] < 5, "from the top");
        }
        // Small ones are not made larger, but get the proportions.
        let (pixels, w, h) = fill(&picture(10, 10), (10, 10), (40, 20), false);
        assert_eq!((w, h, pixels.len()), (10, 5, 200));
        assert_eq!(fill(&picture(1, 300), (1, 300), (40, 20), false).1, 1);
    }

    #[test]
    fn turns_pictures_upright() {
        // A picture of 3 by 2, whose pixels are numbered in the order they should be seen in, as
        // a camera held in each of the eight ways stores it.
        let stored: [(&[u8], u32); 8] = [
            (&[1, 2, 3, 4, 5, 6], 3),
            (&[3, 2, 1, 6, 5, 4], 3),
            (&[6, 5, 4, 3, 2, 1], 3),
            (&[4, 5, 6, 1, 2, 3], 3),
            (&[1, 4, 2, 5, 3, 6], 2),
            (&[3, 6, 2, 5, 1, 4], 2),
            (&[6, 3, 5, 2, 4, 1], 2),
            (&[4, 1, 5, 2, 6, 3], 2),
        ];
        for (n, (pixels, width)) in stored.into_iter().enumerate() {
            let height = 6 / width;
            let four: Vec<u8> = pixels.iter().flat_map(|&v| [v; 4]).collect();
            let (out, w, h) = upright(four, width, height, n as u16 + 1);
            let seen: Vec<u8> = out.iter().step_by(4).copied().collect();
            assert_eq!((w, h, seen), (3, 2, vec![1, 2, 3, 4, 5, 6]), "{}", n + 1);
        }
    }

    #[test]
    fn huge_pictures_are_averaged_first() {
        // Dark on the left and bright on the right, with sizes that no block fits exactly.
        let (w, h) = (4001, 1003);
        let mut shrinker = Shrinker::new((w, h), (100, 25));
        assert!(shrinker.block == 10 && shrinker.sums.len() == 401);
        let row: Vec<u8> = (0..w)
            .flat_map(|x| [if x < w / 2 { 50 } else { 200 }, 0, 0, 255])
            .collect();
        (0..h).for_each(|_| shrinker.row(&row));
        let small = shrinker.finish();
        assert_eq!(small.len(), 100 * 25 * 4);
        for row in small.chunks(400) {
            assert!(row[47 * 4] < 60 && row[52 * 4] > 190);
            assert!(row.chunks(4).all(|p| p[3] == 255 && p[1] == 0));
        }
    }

    #[test]
    fn multiplies_colours_by_alpha_once() {
        let mut orange = [0, 165, 255, 255, 0, 165, 255, 128, 0, 165, 255, 0];
        let done = [0, 165, 255, 255, 0, 83, 128, 128, 0, 0, 0, 0];
        multiply_alpha(&mut orange);
        assert_eq!(orange, done);
        multiply_alpha(&mut orange);
        assert_eq!(orange, done);
    }

    fn grey(width: usize, height: usize, at: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let all = (0..width * height).map(|i| at(i % width, i / width));
        all.flat_map(|v| [v, v, v, 255]).collect()
    }

    #[test]
    fn keeps_single_colours() {
        for (old, new) in [
            ((7, 5), (3, 2)),
            ((1024, 3), (333, 1)),
            ((9, 9), (8, 8)),
            ((256, 1), (90, 1)),
        ] {
            let picture = [10, 20, 255, 255].repeat((old.0 * old.1) as usize);
            let small = shrink(&picture, old, new);
            assert_eq!(small.len(), (new.0 * new.1 * 4) as usize);
            assert!(small.chunks(4).all(|p| p == [10, 20, 255, 255]), "{old:?}");
        }
    }

    #[test]
    fn edges_stay_sharp_and_in_place() {
        // Dark on the left, bright on the right, and the same from top to bottom.
        for sideways in [true, false] {
            let picture = grey(256, 256, |x, y| {
                if (if sideways { x } else { y }) < 128 {
                    50
                } else {
                    200
                }
            });
            let small = shrink(&picture, (256, 256), (90, 90));
            let at =
                |i: usize| small[(if sideways { 40 * 90 + i } else { i * 90 + 40 }) * 4] as i32;
            // From dark to bright from one pixel to the next.
            assert!(at(44) < 60 && at(45) > 190, "{} {}", at(44), at(45));
            // The line beside the edge that comes with sharpening is faint, and nothing else changes.
            assert!((0..90).all(|i| (28..=222).contains(&at(i))));
            assert!((0..39).all(|i| (48..=52).contains(&at(i))));
            assert!((51..90).all(|i| (198..=202).contains(&at(i))));
        }
    }

    #[test]
    fn keeps_more_detail_than_an_average() {
        // Lines two of the new pixels apart are still clear, and those too fine to be shown
        // become an even grey instead of a false pattern.
        let lines = |every: usize| {
            let picture = grey(256, 8, |x, _| if x % every < every / 2 { 0 } else { 200 });
            let small = shrink(&picture, (256, 8), (96, 3));
            let row: Vec<i32> = small[96 * 4..][..96 * 4]
                .chunks(4)
                .map(|p| p[0] as i32)
                .collect();
            let steps = row[10..86].windows(2).map(|w| (w[0] - w[1]).abs());
            steps.sum::<i32>() / 75
        };
        assert!(lines(8) > 90, "{}", lines(8));
        assert!(lines(2) <= 1, "{}", lines(2));
    }

    #[test]
    fn see_through_edges_get_no_other_colour() {
        // A single colour on nothing: every pixel stays that colour, only more or less of it.
        let picture: Vec<u8> = (0..200 * 200)
            .flat_map(|i| {
                if (i % 200usize).abs_diff(100).pow(2) + (i / 200usize).abs_diff(100).pow(2) < 6000
                {
                    [200, 100, 50, 255]
                } else {
                    [0; 4]
                }
            })
            .collect();
        for p in shrink(&picture, (200, 200), (72, 72)).as_chunks::<4>().0 {
            let part = |c: u32| (p[3] as u32 * c / 255) as u8;
            assert!(p[0].abs_diff(part(200)) <= 1, "{p:?}");
            assert!(p[1].abs_diff(part(100)) <= 1, "{p:?}");
            assert!(p[2].abs_diff(part(50)) <= 1, "{p:?}");
        }
    }
}
