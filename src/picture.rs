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

/// How much each old pixel along one side adds to a new one: the first old one, and the parts.
fn spans(old: u32, new: u32) -> Vec<(usize, Vec<f32>)> {
    let step = old as f64 / new as f64;
    let span = |n: u32| {
        let (from, to) = (n as f64 * step, ((n + 1) as f64 * step).min(old as f64));
        let first = from as usize;
        let last = (to.ceil() as usize).min(old as usize);
        let part = |i: usize| (to.min(i as f64 + 1.0) - from.max(i as f64)) / step;
        (first, (first..last).map(|i| part(i) as f32).collect())
    };
    (0..new).map(span).collect()
}

/// Every new pixel is the average of the old ones it covers, so nothing flickers or gets lost.
pub fn shrink(pixels: &[u8], old: (u32, u32), new: (u32, u32)) -> Vec<u8> {
    let columns = spans(old.0, new.0);
    let row_bytes = old.0 as usize * 4;
    let mut out = Vec::with_capacity(new.0 as usize * new.1 as usize * 4);
    let mut sums = vec![0f32; new.0 as usize * 4];
    for (first, parts) in spans(old.1, new.1) {
        sums.fill(0.0);
        let rows = pixels.chunks_exact(row_bytes).skip(first);
        for (row, down) in rows.zip(&parts) {
            let row = row.as_chunks::<4>().0;
            for (sum, (first, parts)) in sums.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                for (pixel, across) in row[*first..].iter().zip(parts) {
                    for c in 0..4 {
                        sum[c] += pixel[c] as f32 * across * down;
                    }
                }
            }
        }
        out.extend(sums.iter().map(|s| (s + 0.5) as u8));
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
    fn averages_what_it_covers() {
        // Black and white columns become grey.
        let picture: Vec<u8> = (0..16).flat_map(|i| [(i % 2 * 200) as u8; 4]).collect();
        assert_eq!(shrink(&picture, (4, 4), (2, 2)), [100; 16]);
        assert_eq!(shrink(&picture, (4, 4), (4, 4)), picture);
        // A single colour stays exactly that at any size.
        for (old, new) in [((7, 5), (3, 2)), ((1024, 3), (333, 1)), ((9, 9), (8, 8))] {
            let picture = [10, 20, 255, 255].repeat((old.0 * old.1) as usize);
            let small = shrink(&picture, old, new);
            assert_eq!(small.len(), (new.0 * new.1 * 4) as usize);
            assert!(small.chunks(4).all(|p| p == [10, 20, 255, 255]), "{old:?}");
        }
    }
}
