//! How a folder is drawn: a back, pictures from inside, and a front. All places are in a drawing of 48 by 40.

use crate::art::{Fill, Shape, Stop};
use crate::grid::Rect;

pub const WIDE: f32 = 48.0;
pub const HIGH: f32 = 40.0;

/// What the person chose for folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Looks {
    /// Up to two pictures stand above the folder.
    #[default]
    Top,
    /// Up to three, fanned out.
    Fan,
    /// One behind a low front, as in Windows.
    Inside,
    /// Always shut. Then no folder is looked into.
    Shut,
}

pub const LOOKS: [Looks; 4] = [Looks::Top, Looks::Fan, Looks::Inside, Looks::Shut];

/// One picture in a folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    /// The newest is 0.
    pub of: usize,
    /// With its white edge, if it has one.
    pub all: Rect,
    /// The picture itself.
    pub picture: Rect,
    /// In degrees, around the middle of the lower end.
    pub turned: f32,
    /// How far it comes up under the mouse.
    pub rises: f32,
}

const EDGE: f32 = 1.0;

impl Looks {
    /// How many pictures it shows at most.
    pub fn most(self) -> usize {
        match self {
            Looks::Top => 2,
            Looks::Fan => 3,
            Looks::Inside => 1,
            Looks::Shut => 0,
        }
    }

    /// The size of the picture that is so many-th newest, however many there are.
    pub fn room(self) -> (f32, f32) {
        let all = self.prints(1)[0].picture;
        (all.w, all.h)
    }

    /// The pictures from behind to the front, if there are so many of them.
    pub fn prints(self, count: usize) -> Vec<Print> {
        let print = |of, x, y, w, h, turned| Print {
            of,
            all: Rect { x, y, w, h },
            picture: Rect {
                x: x + EDGE,
                y: y + EDGE,
                w: w - 2.0 * EDGE,
                h: h - 2.0 * EDGE,
            },
            turned,
            rises: if of == 0 { 1.6 } else { 2.4 },
        };
        let mut all = match (self, count) {
            (Looks::Shut, _) | (_, 0) => Vec::new(),
            (Looks::Inside, _) => {
                let all = Rect {
                    x: 4.0,
                    y: 9.2,
                    w: 40.0,
                    h: 22.0,
                };
                vec![Print {
                    of: 0,
                    all,
                    picture: all,
                    turned: 0.0,
                    rises: 1.6,
                }]
            }
            (Looks::Top, _) => vec![
                print(1, 10.5, -2.6, 27.0, 20.0, 0.0),
                print(0, 7.0, 0.6, 34.0, 24.0, 0.0),
            ],
            (Looks::Fan, 2) => vec![
                print(1, 12.5 - 3.4, -0.2, 24.0, 23.0, -8.0),
                print(0, 11.5 + 3.4, -0.2, 24.0, 23.0, 6.0),
            ],
            (Looks::Fan, _) => vec![
                print(2, 12.5 + 3.0, 1.7, 23.0, 22.0, 11.0),
                print(1, 12.5 - 3.0, 1.7, 23.0, 22.0, -11.0),
                print(0, 11.5, -1.5, 25.0, 24.0, 0.0),
            ],
        };
        all.retain(|p| p.of < count);
        all
    }

    /// How round the corners of the white edge are, if there is one.
    pub fn edge(self) -> Option<f32> {
        (self != Looks::Inside).then_some(1.6)
    }

    /// What lies over the pictures: a shade and the front.
    pub fn front(self) -> &'static [Shape] {
        match self {
            Looks::Top => TOP,
            Looks::Fan => FAN,
            Looks::Inside => WAVE,
            Looks::Shut => SHUT,
        }
    }
}

const SHADE: &[Stop] = &[(0.0, 0, 0.0), (1.0, 0, 0.34)];
const LIGHT: f32 = 0.62;

const fn shape(path: &'static str, fill: Fill) -> Shape {
    Shape {
        path,
        fill,
        seen: 1.0,
        even: false,
    }
}

const fn shade(path: &'static str, top: f32, end: f32, seen: f32) -> Shape {
    let fill = Fill::Along {
        from: (0.0, top),
        to: (0.0, end),
        stops: SHADE,
    };
    Shape {
        path,
        fill,
        seen,
        even: false,
    }
}

/// The line of light, as an outline.
const fn light(path: &'static str) -> Shape {
    Shape {
        path,
        fill: Fill::Flat(0xFFFFFF),
        seen: LIGHT,
        even: false,
    }
}

/// From light to less light, a little slanted. In SVG the ends are parts of the width and height of the front.
const fn front(top: f32) -> Fill {
    // At right angles to the lines of the same colour, which are slanted as the box is not square.
    let (w, h) = (44.0, 38.0 - top);
    let part = (0.35 * 0.35 + 1.0) / ((0.35 / w) * (0.35 / w) + 1.0 / (h * h));
    Fill::Along {
        from: (2.0, top),
        to: (2.0 + part * 0.35 / w, top + part / h),
        stops: &[(0.0, 0xFFDC82, 1.0), (1.0, 0xF4B93C, 1.0)],
    }
}

pub const BACK: &[Shape] = &[shape(
    "M2 7a4 4 0 0 1 4-4h9.6a4 4 0 0 1 2.8 1.2L21.5 7.2H42a4 4 0 0 1 4 4V34a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z",
    Fill::Along {
        from: (0.0, 3.0),
        to: (0.0, 38.0),
        stops: &[(0.0, 0xE2A52F, 1.0), (1.0, 0xB97C16, 1.0)],
    },
)];
const SHUT: &[Shape] = &[
    shape(
        "M2 15.5a4 4 0 0 1 4-4h36a4 4 0 0 1 4 4V34a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z",
        front(11.5),
    ),
    light("M5.5 11.5h37a.55 .55 0 0 1 0 1.1h-37a.55 .55 0 0 1 0-1.1z"),
];
const TOP: &[Shape] = &[
    shade("M7 15h34v5h-34z", 15.0, 20.0, 0.6),
    shape(
        "M2 23.5a4 4 0 0 1 4-4h36a4 4 0 0 1 4 4V34a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z",
        front(19.5),
    ),
    light("M5.5 19.5h37a.55 .55 0 0 1 0 1.1h-37a.55 .55 0 0 1 0-1.1z"),
];
const FAN: &[Shape] = &[
    shade("M6 15.5h36v5.5h-36z", 15.5, 21.0, 0.5),
    shape(
        "M2 24.5a4 4 0 0 1 4-4h36a4 4 0 0 1 4 4V34a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z",
        front(20.5),
    ),
    light("M5.5 20.5h37a.55 .55 0 0 1 0 1.1h-37a.55 .55 0 0 1 0-1.1z"),
];
const WAVE: &[Shape] = &[
    shade("M4 17.2h40v8h-40z", 17.2, 25.2, 1.0),
    shape(
        "M2 27.5a3 3 0 0 1 3-3h11.5a4 4 0 0 0 2.7-1.1l2.2-2.1a4 4 0 0 1 2.7-1.1H43a3 3 0 0 1 3 3V34a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4z",
        front(20.2),
    ),
    // The upper edge there and one unit lower back.
    light(
        "M5 24.5h11.5a4 4 0 0 0 2.7-1.1l2.2-2.1a4 4 0 0 1 2.7-1.1H43v1H24.1a3 3 0 0 0-2 .8l-2.2 2.1a5 5 0 0 1-3.4 1.4H5z",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::steps;

    #[test]
    fn pictures_stay_near_the_folder() {
        for look in LOOKS {
            assert_eq!(look.prints(0), []);
            for count in 1..=5 {
                let prints = look.prints(count);
                assert_eq!(prints.len(), count.min(look.most()));
                // The newest lies in front of all others.
                assert!(prints.last().is_none_or(|p| p.of == 0));
                for p in &prints {
                    let (a, b) = (p.all, p.picture);
                    assert!(a.x >= 4.0 && a.x + a.w <= 44.0 && a.y >= -3.0);
                    // The front covers its lower end.
                    assert!(a.y + a.h > 17.0 && a.y + a.h < 36.0, "{look:?} {p:?}");
                    assert!(b.x >= a.x && b.w <= a.w && b.h <= a.h);
                }
            }
        }
    }

    #[test]
    fn a_picture_fills_its_place_in_every_number() {
        for look in LOOKS.into_iter().filter(|l| l.most() > 0) {
            let (w, h) = look.room();
            for print in (1..=3).flat_map(|n| look.prints(n)) {
                let p = print.picture;
                assert!(p.w <= w + 0.01 && p.h <= h + 0.01, "{look:?} {print:?}");
            }
        }
    }

    #[test]
    fn the_parts_can_be_drawn() {
        for look in LOOKS {
            for shape in look.front().iter().chain(BACK) {
                let last = steps(shape.path).pop();
                assert_eq!(last, Some(crate::art::Step::Close), "{}", shape.path);
            }
        }
    }
}
