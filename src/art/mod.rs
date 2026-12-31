//! Drawings of this program: folders, and the icons of places. They are made of outlines as in SVG, so that they are sharp
//! in every size. `src/win/render/art.rs` draws them.

pub mod full;
pub mod lines;

/// How far along a gradient, the colour, and how solid it is there.
pub type Stop = (f32, u32, f32);

#[derive(Clone, Copy, Debug)]
pub enum Fill {
    Flat(u32),
    /// From one point to another.
    Along {
        from: (f32, f32),
        to: (f32, f32),
        stops: &'static [Stop],
    },
    /// Outwards in a circle around zero with a radius of 1, which is moved, turned and stretched by this.
    Round {
        place: [f32; 6],
        stops: &'static [Stop],
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub path: &'static str,
    pub fill: Fill,
    pub seen: f32,
    /// Whether what is enclosed twice is a hole.
    pub even: bool,
}

/// What has an icon of its own among the places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Home,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    Drive,
    /// One that can be taken out.
    Stick,
    /// The Recycle Bin, empty and with something in it.
    Bin,
    FullBin,
}

pub const PLACES: [Place; 11] = [
    Place::Home,
    Place::Desktop,
    Place::Downloads,
    Place::Documents,
    Place::Pictures,
    Place::Music,
    Place::Videos,
    Place::Drive,
    Place::Stick,
    Place::Bin,
    Place::FullBin,
];

impl Place {
    /// A usual folder, by the name it always has on the disk.
    pub fn of(name: &str) -> Option<Place> {
        Some(match name.to_ascii_lowercase().as_str() {
            "desktop" => Place::Desktop,
            "downloads" => Place::Downloads,
            "documents" => Place::Documents,
            "pictures" => Place::Pictures,
            "music" => Place::Music,
            "videos" => Place::Videos,
            _ => return None,
        })
    }

    /// In full colour, 20 by 20.
    pub fn full(self) -> &'static [Shape] {
        match self {
            Place::Home => full::HOME,
            Place::Desktop => full::DESKTOP,
            Place::Downloads => full::DOWNLOADS,
            Place::Documents => full::DOCUMENTS,
            Place::Pictures => full::PICTURES,
            Place::Music => full::MUSIC,
            Place::Videos => full::VIDEOS,
            Place::Drive => full::DRIVE,
            Place::Stick => full::STICK,
            Place::Bin => full::BIN,
            Place::FullBin => full::FULL_BIN,
        }
    }

    /// As lines in colour, 24 by 24.
    pub fn lines(self) -> &'static lines::Lines {
        match self {
            Place::Home => &lines::HOME,
            Place::Desktop => &lines::DESKTOP,
            Place::Downloads => &lines::DOWNLOADS,
            Place::Documents => &lines::DOCUMENTS,
            Place::Pictures => &lines::PICTURES,
            Place::Music => &lines::MUSIC,
            Place::Videos => &lines::VIDEOS,
            Place::Drive => &lines::DRIVE,
            Place::Stick => &lines::STICK,
            Place::Bin => &lines::BIN,
            Place::FullBin => &lines::FULL_BIN,
        }
    }
}

type Point = (f32, f32);

/// One step along an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Begins a new one here.
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

/// A part of an ellipse as curves of at most a quarter each. This way round corners look the same everywhere, also in Wine,
/// which draws straight lines for them. The formulas are those in the description of SVG.
fn arc(
    from: Point,
    to: Point,
    radii: Point,
    turned: f32,
    large: bool,
    clockwise: bool,
) -> Vec<Step> {
    let (mut rx, mut ry) = (radii.0.abs() as f64, radii.1.abs() as f64);
    let (x1, y1) = (from.0 as f64, from.1 as f64);
    let (x2, y2) = (to.0 as f64, to.1 as f64);
    if rx == 0.0 || ry == 0.0 || from == to {
        return vec![Step::Line(to)];
    }
    let (sin, cos) = (turned as f64).to_radians().sin_cos();
    let half = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let x = cos * half.0 + sin * half.1;
    let y = cos * half.1 - sin * half.0;
    // Too small ones are made just large enough.
    let need = (x / rx).powi(2) + (y / ry).powi(2);
    if need > 1.0 {
        (rx, ry) = (rx * need.sqrt(), ry * need.sqrt());
    }
    let below = (rx * y).powi(2) + (ry * x).powi(2);
    let above = ((rx * ry).powi(2) - below).max(0.0);
    let side = if large == clockwise { -1.0 } else { 1.0 };
    let far = side * (above / below).sqrt();
    let (cx, cy) = (far * rx * y / ry, -far * ry * x / rx);
    let middle = (
        cos * cx - sin * cy + (x1 + x2) / 2.0,
        sin * cx + cos * cy + (y1 + y2) / 2.0,
    );
    let start = ((y - cy) / ry).atan2((x - cx) / rx);
    let end = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let whole = std::f64::consts::TAU;
    let sweep = if clockwise {
        (end - start).rem_euclid(whole)
    } else {
        -(start - end).rem_euclid(whole)
    };
    let many = (sweep.abs() / (whole / 4.0) - 1e-6).ceil().max(1.0);
    let part = sweep / many;
    let pull = 4.0 / 3.0 * (part / 4.0).tan();
    let at = |x: f64, y: f64| {
        (
            (middle.0 + cos * rx * x - sin * ry * y) as f32,
            (middle.1 + sin * rx * x + cos * ry * y) as f32,
        )
    };
    let curve = |i: u32| {
        let (s0, c0) = (start + part * i as f64).sin_cos();
        let (s1, c1) = (start + part * (i + 1) as f64).sin_cos();
        // The last one ends exactly where it should.
        let end = if i + 1 == many as u32 { to } else { at(c1, s1) };
        Step::Curve(
            at(c0 - pull * s0, s0 + pull * c0),
            at(c1 + pull * s1, s1 - pull * c1),
            end,
        )
    };
    (0..many as u32).map(curve).collect()
}

/// Reads an outline as SVG has them. What it does not understand ends it.
pub fn steps(path: &str) -> Vec<Step> {
    let mut text = Reader(path.as_bytes());
    let mut out = Vec::new();
    let (mut now, mut start) = ((0.0, 0.0), (0.0, 0.0));
    // The second point of the last curve, which the next one may continue.
    let mut before: Option<(u8, Point)> = None;
    let mut letter = b'M';
    let mut arcs = Vec::new();
    loop {
        match text.letter() {
            Some(new) => letter = new,
            None if text.at_end() || matches!(letter, b'Z' | b'z') => return out,
            // More numbers after a start are lines.
            None if letter == b'M' && !out.is_empty() => letter = b'L',
            None if letter == b'm' => letter = b'l',
            None => {}
        }
        let kind = letter.to_ascii_uppercase();
        let from = if letter.is_ascii_lowercase() {
            now
        } else {
            (0.0, 0.0)
        };
        let step = (|| {
            let mut number = || text.number();
            let mut point = || Some((from.0 + number()?, from.1 + number()?));
            let mirrored = |kinds: [u8; 2]| match before {
                Some((k, p)) if kinds.contains(&k) => (2.0 * now.0 - p.0, 2.0 * now.1 - p.1),
                _ => now,
            };
            // One of the second degree as one of the third.
            let raise = |q: Point, to: Point| {
                let part =
                    |p: Point| (p.0 + (q.0 - p.0) * 2.0 / 3.0, p.1 + (q.1 - p.1) * 2.0 / 3.0);
                (Step::Curve(part(now), part(to), to), to, Some(q))
            };
            Some(match kind {
                b'M' => point().map(|p| (Step::Move(p), p, None))?,
                b'L' => point().map(|p| (Step::Line(p), p, None))?,
                b'H' => {
                    let p = (from.0 + number()?, now.1);
                    (Step::Line(p), p, None)
                }
                b'V' => {
                    let p = (now.0, from.1 + number()?);
                    (Step::Line(p), p, None)
                }
                b'C' => {
                    let (a, b, to) = (point()?, point()?, point()?);
                    (Step::Curve(a, b, to), to, Some(b))
                }
                b'S' => {
                    let (b, to) = (point()?, point()?);
                    (Step::Curve(mirrored(*b"CS"), b, to), to, Some(b))
                }
                b'Q' => raise(point()?, point()?),
                b'T' => raise(mirrored(*b"QT"), point()?),
                b'A' => {
                    let radii = (number()?, number()?);
                    let turned = number()?;
                    let (large, clockwise) = (text.flag()?, text.flag()?);
                    let to = (from.0 + text.number()?, from.1 + text.number()?);
                    arcs = arc(now, to, radii, turned, large, clockwise);
                    (arcs.pop()?, to, None)
                }
                b'Z' => (Step::Close, start, None),
                _ => return None,
            })
        })();
        let Some((step, to, second)) = step else {
            return out;
        };
        if let Step::Move(p) = step {
            start = p;
        } else if out.last() == Some(&Step::Close) && step != Step::Close {
            // Goes on where the last one was closed.
            out.push(Step::Move(now));
        }
        out.append(&mut arcs);
        out.push(step);
        now = to;
        before = second.map(|p| (kind, p));
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn space(&mut self) {
        let more = |c: &u8| !c.is_ascii_whitespace() && *c != b',';
        let at = self.0.iter().position(more).unwrap_or(self.0.len());
        self.0 = &self.0[at..];
    }

    fn at_end(&mut self) -> bool {
        self.space();
        self.0.is_empty()
    }

    fn letter(&mut self) -> Option<u8> {
        self.space();
        let first = *self.0.first().filter(|c| c.is_ascii_alphabetic())?;
        self.0 = &self.0[1..];
        Some(first)
    }

    /// They need nothing between them where it is clear: "-.6.3" are two.
    fn number(&mut self) -> Option<f32> {
        self.space();
        let mut dot = false;
        let end = self.0.iter().enumerate().position(|(i, c)| match c {
            b'-' | b'+' => i > 0,
            b'.' => std::mem::replace(&mut dot, true),
            c => !c.is_ascii_digit(),
        });
        let (number, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
        let number = std::str::from_utf8(number).ok()?.parse().ok()?;
        self.0 = rest;
        Some(number)
    }

    /// Always one character.
    fn flag(&mut self) -> Option<bool> {
        self.space();
        let first = *self.0.first().filter(|c| matches!(c, b'0' | b'1'))?;
        self.0 = &self.0[1..];
        Some(first == b'1')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_are_read() {
        use Step::*;
        assert_eq!(
            steps("M2 7h3v-1L0 0l1-.5.5.5z"),
            [
                Move((2.0, 7.0)),
                Line((5.0, 7.0)),
                Line((5.0, 6.0)),
                Line((0.0, 0.0)),
                Line((1.0, -0.5)),
                Line((1.5, 0.0)),
                Close
            ]
        );
        // Flags without anything between them, and a new outline after a closed one.
        let arc = steps("M1 1a2 3 0 012 2zm1 0h1");
        assert!(matches!(arc[1], Curve(_, _, (3.0, 3.0))));
        assert_eq!(arc[2..], [Close, Move((2.0, 1.0)), Line((3.0, 1.0))]);
        let smooth = steps("M0 0C0 1 1 2 2 2S4 3 4 4");
        assert_eq!(smooth[2], Curve((3.0, 2.0), (4.0, 3.0), (4.0, 4.0)));
        assert!(steps("M1 1 L nonsense").len() == 1 && steps("").is_empty());
    }

    #[test]
    fn arcs_are_round() {
        // How far the middle of every curve is from the middle of the circle.
        let far = |path: &str, middle: Point| {
            let mut now = (0.0, 0.0);
            let mut all = Vec::new();
            for step in steps(path) {
                match step {
                    Step::Curve(a, b, to) => {
                        let half =
                            |a: f32, b: f32, c: f32, d: f32| (a + 3.0 * b + 3.0 * c + d) / 8.0;
                        let x = half(now.0, a.0, b.0, to.0) - middle.0;
                        let y = half(now.1, a.1, b.1, to.1) - middle.1;
                        all.push((x.hypot(y) * 100.0).round() / 100.0);
                        now = to;
                    }
                    Step::Move(p) | Step::Line(p) => now = p,
                    Step::Close => {}
                }
            }
            all
        };
        // Two halves are a whole circle, the long way round is three quarters, and one the other way is a quarter.
        assert_eq!(
            far("M2 10a8 8 0 1 0 16 0a8 8 0 1 0-16 0z", (10.0, 10.0)),
            [8.0; 4]
        );
        assert_eq!(far("M10 2A8 8 0 1 0 18 10", (10.0, 10.0)), [8.0; 3]);
        assert_eq!(far("M10 2A8 8 0 0 1 18 10", (10.0, 10.0)), [8.0; 1]);
        assert_eq!(far("M10 2A8 8 0 0 0 18 10", (18.0, 2.0)), [8.0; 1]);
        // Too small.
        assert_eq!(far("M0 0a1 1 0 0 1 8 0", (4.0, 0.0)), [4.0; 2]);
    }

    #[test]
    fn all_drawings_are_whole() {
        let end = |s: &Step| match *s {
            Step::Move(p) | Step::Line(p) | Step::Curve(_, _, p) => Some(p),
            Step::Close => None,
        };
        let check = |path: &str, wide: f32| {
            let steps = steps(path);
            // Every letter of the text has at least one step.
            let letters = path.bytes().filter(u8::is_ascii_alphabetic).count();
            assert!(steps.len() >= letters, "{path}");
            let inside = |p: Point| [p.0, p.1].iter().all(|v| (-0.1..=wide).contains(v));
            assert!(steps.iter().filter_map(end).all(inside), "{path}");
        };
        for place in PLACES {
            assert!(!place.full().is_empty() && !place.lines().paths.is_empty());
            place.full().iter().for_each(|s| check(s.path, 20.0));
            place.lines().paths.iter().for_each(|p| check(p, 24.0));
        }
        assert_eq!(Place::of("Music"), Some(Place::Music));
        assert_eq!(Place::of("Trip"), None);
    }
}
