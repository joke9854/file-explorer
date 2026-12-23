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
    let columns = spans(old.0, new.0);
    let row_bytes = old.0 as usize * 4;
    let mut small = Vec::with_capacity(new.0 as usize * new.1 as usize);
    let mut sums = vec![0f32; row_bytes];
    for (first, parts) in spans(old.1, new.1) {
        sums.fill(0.0);
        let rows = pixels.chunks_exact(row_bytes).skip(first);
        for (row, down) in rows.zip(&parts) {
            for (sum, v) in sums.iter_mut().zip(row) {
                *sum += *v as f32 * down;
            }
        }
        let sums = sums.as_chunks::<4>().0;
        small.extend(columns.iter().map(|(first, parts)| {
            let mut out = [0f32; 4];
            for (pixel, across) in sums[*first..].iter().zip(parts) {
                for c in 0..4 {
                    out[c] += pixel[c] * across;
                }
            }
            out
        }));
    }
    sharpen(&small, new.0 as usize)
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
