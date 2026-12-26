//! The light that the wallpaper gives a frosted window: only its colours, blurred until nothing else is left, and
//! never so bright (or, in light, so dark) that text on it could not be read.

use crate::messages::Pixels;
use crate::theme::{brightness, mix, over, veil};

/// So much is kept of a wallpaper. More could not be seen after the blur.
const ACROSS: usize = 16;
const DOWN: usize = 10;
/// The picture that is drawn. Between its pixels, the graphics card finds the colours in between.
pub const WIDTH: usize = 96;
pub const HEIGHT: usize = 64;

/// Below everything in the dark one.
pub const CARBON: u32 = 0x111313;
/// The light at its fullest.
const MOST: f32 = 0.36;
/// The sheet with the files, on top of the light.
pub const SHEET: u32 = veil(0xF5F5FF, 4);
/// No place may get brighter than this in dark, nor darker than this below the tabs in light, whose veil is the
/// thinnest. Both leave the quieter text a contrast of 4.5.
const DARK_LIMIT: f32 = 0.055;
const LIGHT_LIMIT: f32 = 0.50;

/// The colours of a wallpaper in a coarse grid, and which wallpaper it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Wallpaper {
    pub key: u64,
    colours: Vec<u32>,
}

/// What is drawn below the window.
pub struct Light {
    /// Four bytes for each pixel, multiplied by how solid it is.
    pub pixels: Vec<u8>,
    /// How much of it is seen.
    pub part: f32,
}

impl Wallpaper {
    /// One colour everywhere.
    pub fn plain(rgb: u32) -> Self {
        Wallpaper {
            key: rgb as u64,
            colours: vec![rgb; ACROSS * DOWN],
        }
    }

    /// `None` for a picture without pixels.
    pub fn new(key: u64, picture: &Pixels) -> Option<Self> {
        let (w, h) = (picture.width as usize, picture.height as usize);
        if w == 0 || h == 0 || picture.bytes.len() < w * h * 4 {
            return None;
        }
        let pixels = picture.bytes.as_chunks::<4>().0;
        let mut colours = Vec::with_capacity(ACROSS * DOWN);
        for down in 0..DOWN {
            for across in 0..ACROSS {
                let part = |n: usize, of: usize, all: usize| {
                    let from = n * all / of;
                    from..((n + 1) * all / of).max(from + 1)
                };
                let (mut sum, mut n) = ([0u32; 3], 0);
                for y in part(down, DOWN, h) {
                    for p in &pixels[y * w..][part(across, ACROSS, w)] {
                        (0..3).for_each(|c| sum[c] += p[c] as u32);
                        n += 1;
                    }
                }
                let [b, g, r] = sum.map(|s| s / n);
                colours.push(r << 16 | g << 8 | b);
            }
        }
        Some(Wallpaper { key, colours })
    }

    /// One line for the settings file, so that the next start needs no look at the wallpaper.
    pub fn write(&self) -> String {
        use std::fmt::Write;
        let mut out = format!("{:016x} ", self.key);
        for c in &self.colours {
            let _ = write!(out, "{c:06x}");
        }
        out
    }

    pub fn read(text: &str) -> Option<Self> {
        let (key, colours) = text.split_once(' ')?;
        if colours.len() != ACROSS * DOWN * 6 || !colours.is_ascii() {
            return None;
        }
        let each = colours.as_bytes().chunks(6);
        let each = each.map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok());
        Some(Wallpaper {
            key: u64::from_str_radix(key, 16).ok()?,
            colours: each.collect::<Option<_>>()?,
        })
    }

    /// The blurred part between these places, which go from 0 to 1.
    fn blurred(&self, across: [f32; 2], down: [f32; 2], blur: [f32; 2]) -> Vec<[f32; 3]> {
        let weights = |n: usize, cells: usize, [from, to]: [f32; 2], blur: f32| -> Vec<Vec<f32>> {
            let one = |i: usize| {
                let at = from + (to - from) * (i as f32 + 0.5) / n as f32;
                let near = |c: usize| {
                    let far = ((c as f32 + 0.5) / cells as f32 - at) / blur;
                    (-0.5 * far * far).exp()
                };
                let all: f32 = (0..cells).map(near).sum();
                (0..cells).map(|c| near(c) / all).collect()
            };
            (0..n).map(one).collect()
        };
        let sum = |parts: &mut dyn Iterator<Item = ([f32; 3], f32)>| {
            parts.fold([0.0; 3], |s, (c, w)| [0, 1, 2].map(|i| s[i] + c[i] * w))
        };
        let columns = weights(WIDTH, ACROSS, across, blur[0]);
        let rows = weights(HEIGHT, DOWN, down, blur[1]);
        let mut wide = Vec::with_capacity(WIDTH * DOWN);
        for row in self.colours.chunks(ACROSS) {
            for w in &columns {
                let mut parts = row.iter().map(|&c| parts(c)).zip(w.iter().copied());
                wide.push(sum(&mut parts));
            }
        }
        let mut out = Vec::with_capacity(WIDTH * HEIGHT);
        for w in &rows {
            for x in 0..WIDTH {
                let column = wide[x..].iter().step_by(WIDTH).copied();
                out.push(sum(&mut column.zip(w.iter().copied())));
            }
        }
        out
    }

    /// Fullest at the top left, and gone at about 60 % of the height.
    pub fn dark(&self) -> Light {
        // The model shows this part of the wallpaper, large.
        let blurred = self.blurred([0.044, 0.48], [0.27, 0.73], [0.03, 0.05]);
        let mut part = MOST;
        let mut pixels = Vec::with_capacity(blurred.len() * 4);
        for (i, c) in blurred.into_iter().enumerate() {
            let x = ((i % WIDTH) as f32 + 0.5) / WIDTH as f32;
            let y = ((i / WIDTH) as f32 + 0.5) / HEIGHT as f32;
            let seen = fades((x / 1.2).hypot(y / 0.62));
            let c = saturated(c, 1.9);
            let rgb = whole(c);
            while part > 0.0 && brightness(over(SHEET, mix(rgb, CARBON, part * seen))) > DARK_LIMIT
            {
                part -= 0.01;
            }
            pixels.extend([c[2], c[1], c[0], 1.0].map(|v| (v * seen * 255.0).round() as u8));
        }
        Light {
            pixels,
            part: part.max(0.0),
        }
    }

    /// Bright and even below the whole window.
    pub fn bright(&self) -> Light {
        let blurred = self.blurred([0.0, 1.0], [0.0, 1.0], [0.035, 0.05]);
        let colours = blurred.into_iter();
        let colours: Vec<_> = colours
            .map(|c| whole(saturated(c, 1.35).map(|v| (v * 1.1).min(1.0))))
            .collect();
        let mut white = 0.0;
        for &c in &colours {
            while white < 1.0 && brightness(over(BEHIND, mix(0xFFFFFF, c, white))) < LIGHT_LIMIT {
                white += 0.01;
            }
        }
        let pixels = colours.iter().flat_map(|&c| {
            let [_, r, g, b] = mix(0xFFFFFF, c, white).to_be_bytes();
            [b, g, r, 255]
        });
        Light {
            pixels: pixels.collect(),
            part: 1.0,
        }
    }
}

/// The veil below the tabs in light.
pub const BEHIND: u32 = veil(0xFFFFFF, 44);

fn fades(far: f32) -> f32 {
    let between = |from: f32, to: f32| ((far - from) / (to - from)).clamp(0.0, 1.0);
    1.0 - between(0.12, 0.45) / 3.0 - between(0.45, 1.0) * 2.0 / 3.0
}

fn parts(rgb: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (rgb >> s & 0xFF) as f32 / 255.0)
}

fn whole(c: [f32; 3]) -> u32 {
    c.iter()
        .fold(0, |all, v| all << 8 | (v * 255.0).round() as u32)
}

fn saturated(c: [f32; 3], more: f32) -> [f32; 3] {
    let grey = 0.213 * c[0] + 0.715 * c[1] + 0.072 * c[2];
    c.map(|v| (grey + (v - grey) * more).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choices::{ACCENTS, Theme as Chosen};
    use crate::theme::{Look, Theme, contrast};

    fn half(a: [u8; 4], b: [u8; 4]) -> Wallpaper {
        let bytes = (0..40 * 30).flat_map(|i| if i % 40 < 20 { a } else { b });
        let picture = Pixels {
            width: 40,
            height: 30,
            bytes: bytes.collect(),
        };
        Wallpaper::new(7, &picture).unwrap()
    }

    fn all() -> Vec<Wallpaper> {
        let mut out: Vec<_> = [
            0, 0xFFFFFF, 0x808080, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xD0E8F0,
        ]
        .map(Wallpaper::plain)
        .into();
        out.push(half([0, 0, 0, 255], [255; 4]));
        out.push(half([255; 4], [0, 0, 60, 255]));
        out
    }

    #[test]
    fn text_can_be_read_on_any_wallpaper() {
        for wallpaper in all() {
            for chosen in [Chosen::FrostedDark, Chosen::FrostedLight] {
                for accent in ACCENTS {
                    let t = Theme::new(&Look::default().with(chosen, accent));
                    let light = if t.light {
                        wallpaper.bright()
                    } else {
                        wallpaper.dark()
                    };
                    let places: Vec<u32> = light
                        .pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&[b, g, r, a]| {
                            let whole = u32::from_be_bytes([0, r, g, b]);
                            if a == 255 && t.light {
                                return whole;
                            }
                            let rest = mix(CARBON, 0, 1.0 - a as f32 / 255.0 * light.part);
                            rest + mix(whole, 0, light.part)
                        })
                        .collect();
                    for at in places.into_iter().step_by(37) {
                        let sheet = if t.light { at } else { over(SHEET, at) };
                        for ground in [
                            over(t.behind, at),
                            over(t.shell, at),
                            over(t.side, at),
                            over(t.ground, sheet),
                            over(t.pane, sheet),
                        ] {
                            assert!(contrast(t.text, ground) > 7.0);
                            assert!(contrast(t.dim, ground) >= 4.45, "{ground:x} {chosen:?}");
                            assert!(contrast(t.place, ground) >= 3.0, "{ground:x} {accent:?}");
                            assert!(contrast(t.on_hover, over(t.press, ground)) > 4.5);
                        }
                        let files = over(t.ground, sheet);
                        for mark in [t.selected, t.selected_hover, t.selected_off, t.hover] {
                            assert!(contrast(t.on_selected, over(mark, files)) > 4.5);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_light_comes_from_the_top_left() {
        let light = half([200, 80, 40, 255], [40, 80, 200, 255]).dark();
        assert_eq!(light.pixels.len(), WIDTH * HEIGHT * 4);
        let solid = |x: usize, y: usize| light.pixels[(y * WIDTH + x) * 4 + 3];
        assert_eq!(solid(0, 0), 255);
        assert!(solid(WIDTH / 2, 0) > solid(WIDTH - 1, 0));
        assert_eq!(solid(0, HEIGHT * 2 / 3), 0);
        assert!(light.part > 0.2);
        // A bright wallpaper gives less of its light.
        assert!(Wallpaper::plain(0xFFFFFF).dark().part < 0.25);
        assert_eq!(Wallpaper::plain(0).dark().part, MOST);
    }

    #[test]
    fn kept_in_one_line() {
        let w = half([1, 2, 3, 255], [250, 128, 0, 255]);
        assert_eq!(w.colours[0], 0x030201);
        assert_eq!(w.colours[ACROSS - 1], 0x0080FA);
        assert_eq!(Wallpaper::read(&w.write()), Some(w));
        for bad in ["", "7", "7 abc", "x 00"] {
            assert_eq!(Wallpaper::read(bad), None);
        }
        let nothing = Pixels {
            width: 0,
            height: 0,
            bytes: Vec::new(),
        };
        assert_eq!(Wallpaper::new(1, &nothing), None);
    }
}
