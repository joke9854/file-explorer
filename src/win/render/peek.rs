//! Pictures that look out of a folder. The folder itself is a picture of our own then, in two parts, so that they can be
//! between its back and its front.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::core::Result;
use windows_numerics::Matrix3x2;

use super::super::icons::{Picture, What};
use super::super::peek::Which;
use super::{PaneScene, Renderer};
use file_explorer::grid::Rect;
use file_explorer::moves::ease;

const BACK: u32 = 0xD99A26;
const FRONT: u32 = 0xF7CB5B;
/// How long they take to come out, and to go.
const COMES: Duration = Duration::from_millis(220);
const GOES: Duration = Duration::from_millis(160);
/// The largest width and height of a picture, as parts of the size of the icon.
const WIDE: f32 = 0.5;
const HIGH: f32 = 0.42;
/// For one, two and three pictures: where the middle of each is, and how far it is turned, in degrees. The last is in front.
const PLACES: [&[(f32, f32)]; 3] = [
    &[(0.5, -3.0)],
    &[(0.34, -7.0), (0.66, 6.0)],
    &[(0.31, -9.0), (0.69, 8.0), (0.5, -1.0)],
];

pub struct Peeking {
    pub of: Which,
    pictures: Vec<(ID2D1Bitmap1, u32, u32)>,
    /// How far out they were, when that began, and whether they are going.
    from: f32,
    since: Instant,
    goes: bool,
}

impl Peeking {
    /// How far out they are, and whether they still move.
    fn out(&self) -> (f32, bool) {
        let (to, time) = if self.goes { (0.0, GOES) } else { (1.0, COMES) };
        let part = self.since.elapsed().as_secs_f64() / time.as_secs_f64();
        if part >= 1.0 {
            return (to, false);
        }
        (self.from + (to - self.from) * ease(part), true)
    }
}

impl Renderer {
    /// The room for one of them, in real pixels.
    pub fn peek_room(&self, icon: f32) -> (u32, u32) {
        let px = |part: f32| (icon * part * self.dpi / 96.0).round() as u32;
        (px(WIDE), px(HIGH))
    }

    pub fn peek_begins(&mut self, of: Which, pictures: &[Picture], moves: bool) -> Result<()> {
        let mut all = Vec::new();
        for picture in pictures.iter().take(PLACES.len()) {
            if let Some(bitmap) = self.bitmap(Some(picture))? {
                all.push((bitmap, picture.width, picture.height));
            }
        }
        self.peek = Some(Peeking {
            of,
            pictures: all,
            from: if moves { 0.0 } else { 1.0 },
            since: Instant::now(),
            goes: false,
        });
        Ok(())
    }

    /// They go back into the folder. Returns whether there were any.
    pub fn peek_ends(&mut self, moves: bool) -> bool {
        let Some(peek) = &mut self.peek else {
            return false;
        };
        if !moves {
            self.peek = None;
        } else if !peek.goes {
            (peek.from, peek.since, peek.goes) = (peek.out().0, Instant::now(), true);
        }
        true
    }

    /// Draws them in place of the icon of their folder. Returns false if this is another folder.
    pub(super) fn peeking(
        &mut self,
        pane: &PaneScene,
        i: usize,
        what: &What,
        (x, y, size): (f32, f32, f32),
        seen: f32,
    ) -> bool {
        let of = |peek: &Peeking| {
            peek.of.shown == pane.shown.0 && *peek.of.path == *pane.view.items.path(i)
        };
        let Some(peek) = self.peek.take_if(|peek| of(peek)) else {
            return false;
        };
        let (out, moves) = peek.out();
        if peek.goes && !moves {
            return false;
        }
        self.fading |= moves;
        // Our folder is there early, and then the icon of Windows goes, so that nothing shines through on the way.
        let ours = (out * 4.0).min(1.0);
        let icon = (2.0 - out * 4.0).clamp(0.0, 1.0);
        if icon > 0.0 {
            self.icon_seen(Some(&pane.shown.1), what, (x, y), size, seen * icon);
        }
        let part = |x0: f32, y0: f32, x1: f32, y1: f32| Rect {
            x: x + size * (0.03 + 0.94 * x0 / 48.0),
            y: y + size * (0.11 + 0.94 * y0 / 48.0),
            w: size * 0.94 * (x1 - x0) / 48.0,
            h: size * 0.94 * (y1 - y0) / 48.0,
        };
        let corner = size * 0.94 / 48.0 * 3.5;
        self.see_through(seen * ours);
        self.round(part(2.0, 2.0, 21.0, 20.0), corner, BACK);
        self.round(part(2.0, 6.5, 46.0, 38.0), corner, BACK);
        let count = peek.pictures.len();
        for ((bitmap, w, h), (middle, turn)) in peek.pictures.iter().zip(PLACES[count.max(1) - 1]) {
            let scale = self.dpi / 96.0;
            let (w, h) = (*w as f32 / scale, *h as f32 / scale);
            // Small ones are not made larger. The lower edge always stays behind the front.
            let top = (size * 0.41 - h).max(size * 0.01);
            let r = Rect {
                x: x + size * middle - w / 2.0,
                y: y + top + (size * 0.36 - top).max(0.0) * (1.0 - out),
                w,
                h,
            };
            let (sin, cos) = (turn * out).to_radians().sin_cos();
            let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let turned = Matrix3x2 {
                m11: cos,
                m12: sin,
                m21: -sin,
                m22: cos,
                m31: cx - cx * cos + cy * sin,
                m32: cy - cx * sin - cy * cos,
            };
            unsafe { self.context.SetTransform(&turned) };
            self.picture(bitmap, r, false, 3.0, 1.0);
            self.picture_edge(r, 3.0, false);
            unsafe { self.context.SetTransform(&Matrix3x2::identity()) };
        }
        self.round(part(2.0, 11.0, 46.0, 38.0), corner, FRONT);
        self.solid(Some(()));
        self.peek = Some(peek);
        true
    }
}
