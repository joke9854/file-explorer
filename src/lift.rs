//! What makes the active tab look raised: two soft shadows below it and a light line along its upper edge. It is one
//! small picture, drawn once and then stretched to the width of the tab, so that it costs next to nothing.

/// Around the tab, in 1/96 inch units: so far the shadow reaches at the sides and above, and below.
pub const AROUND: f32 = 10.0;
pub const BELOW: f32 = 14.0;
pub const RADIUS: f32 = 8.0;
/// The width of a tab in the picture. Only its middle is stretched.
const WIDTH: f32 = 48.0;

/// How dark the shadows are and how bright the lines.
struct Look {
    /// How far down, how soft, and how dark.
    shadows: [(f32, f32, f32); 2],
    /// All around the edge, and along the upper one.
    ring: f32,
    top: f32,
}

const DARK: Look = Look {
    shadows: [(3.0, 8.0, 0.533), (1.0, 2.0, 0.4)],
    ring: 0.07,
    top: 0.122,
};
const LIGHT: Look = Look {
    shadows: [(3.0, 8.0, 0.122), (1.0, 2.0, 0.141)],
    ring: 0.0,
    top: 1.0,
};

/// The picture around a tab. The tab itself is left out, as its ground can be seen through.
#[derive(Clone, Debug, PartialEq)]
pub struct Lift {
    pub width: usize,
    pub height: usize,
    /// Four bytes for each pixel, multiplied by how solid it is.
    pub pixels: Vec<u8>,
    /// How many pixels at the left and the right are never stretched.
    pub end: usize,
}

impl Lift {
    /// For a tab of this height, on a screen with so many pixels for each unit.
    pub fn new(height: f32, scale: f32, light: bool) -> Lift {
        let look = if light { LIGHT } else { DARK };
        let px = |v: f32| (v * scale).round() as usize;
        let (side, below) = (px(AROUND), px(BELOW));
        let (tab_w, tab_h) = (px(WIDTH), px(height));
        let (width, all) = (tab_w + 2 * side, tab_h + side + below);
        let radius = RADIUS * scale;
        // How much of a pixel is inside a tab that lies `down` further down, or is smaller by `less` on all sides.
        let inside = |x: usize, y: usize, down: f32, less: f32| {
            let half = (tab_w as f32 / 2.0 - less, tab_h as f32 / 2.0 - less);
            let r = (radius - less).max(0.0);
            let dx = (x as f32 + 0.5 - width as f32 / 2.0).abs() - half.0 + r;
            let middle = side as f32 + tab_h as f32 / 2.0 + down;
            let dy = (y as f32 + 0.5 - middle).abs() - half.1 + r;
            let out = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            (0.5 - out).clamp(0.0, 1.0)
        };
        let shape = |down: f32| -> Vec<f32> {
            let places = (0..all).flat_map(|y| (0..width).map(move |x| (x, y)));
            places.map(|(x, y)| inside(x, y, down, 0.0)).collect()
        };
        let shadows = look.shadows.map(|(down, soft, dark)| {
            let blurred = blur(&shape(down * scale), width, soft / 2.0 * scale);
            blurred.into_iter().map(move |v| v * dark)
        });
        let line = scale.round().max(1.0);
        let mut pixels = Vec::with_capacity(width * all * 4);
        let [first, second] = shadows;
        for (i, (a, b)) in first.zip(second).enumerate() {
            let (x, y) = (i % width, i / width);
            let here = inside(x, y, 0.0, 0.0);
            let dark = (1.0 - (1.0 - a) * (1.0 - b)) * (1.0 - here);
            let ring = (here - inside(x, y, 0.0, line)).max(0.0) * look.ring;
            let top = (here - inside(x, y, line, 0.0)).max(0.0) * look.top;
            let white = 1.0 - (1.0 - ring) * (1.0 - top);
            let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
            let solid = white + dark * (1.0 - white);
            pixels.extend([byte(white), byte(white), byte(white), byte(solid)]);
        }
        Lift {
            width,
            height: all,
            pixels,
            end: (width - 1) / 2,
        }
    }
}

/// A Gauss blur, one way after the other.
fn blur(from: &[f32], width: usize, sigma: f32) -> Vec<f32> {
    let reach = (sigma * 3.0).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach)
        .map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = weights.iter().sum();
    let height = from.len() / width;
    let once = |from: &[f32], step: (isize, isize)| -> Vec<f32> {
        let at = |x: isize, y: isize| {
            let there = (0..width as isize).contains(&x) && (0..height as isize).contains(&y);
            if there {
                from[y as usize * width + x as usize]
            } else {
                0.0
            }
        };
        let places = (0..height as isize).flat_map(|y| (0..width as isize).map(move |x| (x, y)));
        places
            .map(|(x, y)| {
                let all = weights.iter().zip(-reach..=reach);
                all.map(|(w, d)| w * at(x + d * step.0, y + d * step.1))
                    .sum::<f32>()
                    / sum
            })
            .collect()
    };
    once(&once(from, (1, 0)), (0, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(lift: &Lift, x: usize, y: usize) -> u8 {
        lift.pixels[(y * lift.width + x) * 4 + 3]
    }

    #[test]
    fn it_is_dark_below_and_leaves_the_tab_out() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for light in [false, true] {
                let l = Lift::new(28.0, scale, light);
                assert_eq!(l.pixels.len(), l.width * l.height * 4);
                let (middle, top) = (l.width / 2, (AROUND * scale).round() as usize);
                let bottom = top + (28.0 * scale).round() as usize;
                assert_eq!(solid(&l, middle, (top + bottom) / 2), 0);
                let (above, below) = (solid(&l, middle, top - 1), solid(&l, middle, bottom));
                assert!(below > above + 10, "{above} {below}");
                // It has faded away at the edges, so that nothing ends all at once.
                for x in 0..l.width {
                    assert!(solid(&l, x, 0) < 8 && solid(&l, x, l.height - 1) < 8);
                }
                for y in 0..l.height {
                    assert!(solid(&l, 0, y) < 8);
                    assert_eq!(solid(&l, 0, y), solid(&l, l.width - 1, y));
                }
            }
        }
    }

    #[test]
    fn its_middle_can_be_stretched() {
        let l = Lift::new(28.0, 1.25, false);
        for y in 0..l.height {
            let middle = solid(&l, l.end, y);
            for x in l.end - 3..l.width - l.end + 3 {
                assert!(solid(&l, x, y).abs_diff(middle) <= 1);
            }
        }
    }

    #[test]
    fn the_line_along_the_upper_edge_is_light() {
        for (light, least) in [(false, 40), (true, 250)] {
            let l = Lift::new(28.0, 1.0, light);
            let at = (AROUND as usize * l.width + l.width / 2) * 4;
            assert!(l.pixels[at] >= least);
            assert!(l.pixels[at + l.width * 4 * 3] == 0);
        }
    }
}
