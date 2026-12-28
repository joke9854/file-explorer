//! Our own drawings: folders with what is in them, and the icons of places. Their parts are drawn once for every size and
//! then kept as pictures, so that a page full of folders costs no more than one full of icons.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

use super::super::icons::{Picture, What};
use super::super::insides::{Contents, Inside, Key, Piece, Shown, fill};
use super::super::measures::Cover;
use super::super::thumbs::{Stamp, Thumb, Use};
use super::{FADE, KEPT_FOR, LEAST_THUMB, On, PaneScene, Renderer, chrome, color, d2d};
use file_explorer::art::{Fill, PLACES, Place, Shape, Step, Stop, steps};
use file_explorer::cache::Cache;
use file_explorer::choices::Icons;
use file_explorer::folders::{BACK, HIGH, Looks, Print, WIDE};
use file_explorer::grid::Rect;
use file_explorer::listing;
use file_explorer::moves::step;

/// For what is in folders, in bytes. Hundreds of folders with their pictures.
const LIMIT: usize = 16 << 20;
/// So many drawings are kept. There are a few of each in the sizes that are on screen.
const MOST_DRAWN: usize = 120;
/// How long the pictures take to come up under the mouse, and to go down.
const RISES: Duration = Duration::from_millis(160);
/// The colours of lines with a fill of so much.
const FILLED: f32 = 0.2;
const LINE: f32 = 1.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Drawn {
    Back,
    Front(Looks),
    Shut,
    /// All places beside each other, in one picture: many small ones of their own made the start slower.
    Full,
    /// The same as lines, in colours for light or dark ground.
    Lines(bool),
    /// What is in the folders of the settings.
    Sample(usize),
}

impl Drawn {
    /// So many are in one picture.
    fn count(self) -> u32 {
        match self {
            Drawn::Full | Drawn::Lines(_) => PLACES.len() as u32,
            _ => 1,
        }
    }
}

/// Three little pictures, 30 by 22.
const SAMPLES: [&[Shape]; 3] = [
    &[
        sky(&[(0.0, 0x9CCBF0, 1.0), (1.0, 0xF3E3C4, 1.0)]),
        flat("M0 13L8 6l7 6 6-4 9 6v8H0z", 0x5B7F95),
        flat("M0 16h30v6H0z", 0x3C6E8C),
    ],
    &[
        sky(&[(0.0, 0x1D2450, 1.0), (1.0, 0x6A4C86, 1.0)]),
        flat("M23 3a3 3 0 1 1 0 6 3 3 0 1 1 0-6z", 0xF4E9C8),
        flat("M0 17l9-5 8 4 6-3 7 4v5H0z", 0x141A33),
    ],
    &[
        sky(&[(0.0, 0xF7C48A, 1.0), (1.0, 0xF9E6CF, 1.0)]),
        flat("M2 22V10l5-4 5 4v12z", 0xC4573E),
        flat("M12 22V13l5-4 5 4v9z", 0xE0A458),
        flat("M22 22V11l4-3 4 3v11z", 0x7A9E7E),
    ],
];

const fn flat(path: &'static str, rgb: u32) -> Shape {
    Shape {
        path,
        fill: Fill::Flat(rgb),
        seen: 1.0,
        even: false,
    }
}

const fn sky(stops: &'static [Stop]) -> Shape {
    Shape {
        path: "M0 0h30v22H0z",
        fill: Fill::Along {
            from: (0.0, 0.0),
            to: (0.0, 22.0),
            stops,
        },
        seen: 1.0,
        even: false,
    }
}

/// Something in a folder.
enum Ready {
    Picture(ID2D1Bitmap1),
    /// The helper is asked for it.
    Document(PathBuf, Stamp),
}

struct Within {
    of: Inside,
    more: bool,
    /// The number of the folder it was in when it was on screen last, and when that was left.
    shown: u64,
    left: Option<Instant>,
    /// It came while its folder was on screen.
    came: Option<Instant>,
    pieces: Vec<Ready>,
}

/// Pictures that come up in a folder, or go down again.
struct Raise {
    of: Key,
    from: f32,
    since: Instant,
    up: bool,
}

impl Raise {
    /// How far up they are, and whether they still move.
    fn now(&self) -> (f32, bool) {
        let part = self.since.elapsed().as_secs_f64() / RISES.as_secs_f64();
        let to = self.up as u8 as f32;
        (self.from + (to - self.from) * step(part), part < 1.0)
    }
}

pub struct Art {
    /// Draws on pictures of its own, so that this can be done while the window is drawn.
    easel: Option<ID2D1DeviceContext>,
    drawn: HashMap<(Drawn, u32, u32), ID2D1Bitmap1>,
    /// How long it took to get ready for drawing, to make the first one, and all of them, in milliseconds.
    took: [f64; 3],
    insides: Cache<Key, Within>,
    /// Folders on screen that have to be looked into.
    pub looks: Vec<Inside>,
    raised: Vec<Raise>,
    pub folders: Looks,
    pub places: Icons,
    /// Whether anything may move.
    pub moves: bool,
}

impl Default for Art {
    fn default() -> Self {
        Art {
            easel: None,
            drawn: HashMap::new(),
            took: [0.0; 3],
            insides: Cache::new(LIMIT),
            looks: Vec::new(),
            raised: Vec::new(),
            folders: Looks::default(),
            places: Icons::default(),
            moves: true,
        }
    }
}

/// Where a folder is drawn when it is so wide, and its middle is there.
pub fn folder_at(middle: (f32, f32), wide: f32) -> Rect {
    let h = wide * HIGH / WIDE;
    Rect {
        x: middle.0 - wide / 2.0,
        y: middle.1 - h / 2.0,
        w: wide,
        h,
    }
}

impl Art {
    pub fn next_frame(&mut self) {
        self.insides.next_frame();
    }

    /// Those of folders that were left stay for a while, like thumbnails. Returns the same as `Renderer::forget_icons`.
    pub fn left(&mut self, on_screen: &[u64]) -> (bool, bool) {
        let before = self.insides.len();
        let mut waits = false;
        self.insides.retain(|key, within| {
            if on_screen.contains(&within.shown) && key.shown == Shown::Item {
                return true;
            }
            let left = within.left.get_or_insert_with(Instant::now).elapsed();
            waits |= left < KEPT_FOR;
            left < KEPT_FOR
        });
        (self.insides.len() < before, waits)
    }

    pub fn forget_old(&mut self, all: bool) -> (bool, bool) {
        let before = self.insides.len();
        let mut waits = false;
        self.insides.retain(|_, within| {
            let left = within.left.map(|l| l.elapsed());
            let keep = left.is_none_or(|l| !all && l < KEPT_FOR);
            waits |= keep && left.is_some();
            keep
        });
        (self.insides.len() < before, waits)
    }

    /// For measuring: how many drawings there are, and what they took.
    pub fn work(&self) -> (usize, [f64; 3]) {
        (self.drawn.len(), self.took)
    }

    /// How many folders are kept, and their bytes.
    pub fn kept(&self) -> (usize, usize) {
        (self.insides.len(), self.insides.bytes())
    }
}

impl Renderer {
    // Drawings --------------------------------------------------------------

    fn shapes(&self, on: &ID2D1DeviceContext, shapes: &[Shape]) -> Result<()> {
        for shape in shapes {
            let outline = self.outline(shape.path, shape.even)?;
            let brush = brush(on, &shape.fill)?;
            unsafe {
                brush.SetOpacity(shape.seen);
                on.FillGeometry(&outline, &brush, None);
            }
        }
        Ok(())
    }

    fn outline(&self, path: &str, even: bool) -> Result<ID2D1PathGeometry> {
        let at = |p: (f32, f32)| Vector2 { x: p.0, y: p.1 };
        unsafe {
            let shape = self.context.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.SetFillMode(match even {
                true => D2D1_FILL_MODE_ALTERNATE,
                false => D2D1_FILL_MODE_WINDING,
            });
            let mut open = false;
            for step in steps(path) {
                match step {
                    Step::Move(p) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(at(p), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    Step::Line(p) => sink.AddLine(at(p)),
                    Step::Curve(a, b, to) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: at(a),
                        point2: at(b),
                        point3: at(to),
                    }),
                    Step::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(shape)
        }
    }

    fn colour_lines(&self, on: &ID2D1DeviceContext, place: Place, light: bool) -> Result<()> {
        let art = place.lines();
        let rgb = if light { art.light } else { art.dark };
        unsafe {
            let brush = on.CreateSolidColorBrush(&color(rgb), None)?;
            let round = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 1.0,
                ..Default::default()
            };
            let round = self.context.GetFactory()?.CreateStrokeStyle(&round, None)?;
            for path in art.paths {
                let outline = self.outline(path, false)?;
                brush.SetOpacity(FILLED);
                on.FillGeometry(&outline, &brush, None);
                brush.SetOpacity(1.0);
                on.DrawGeometry(&outline, &brush, LINE, &round);
            }
        }
        Ok(())
    }

    fn make(&self, on: &ID2D1DeviceContext, what: Drawn, w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        let (wide, high) = match what {
            Drawn::Back | Drawn::Front(_) | Drawn::Shut => (WIDE, HIGH),
            Drawn::Full => (20.0, 20.0),
            Drawn::Lines(_) => (24.0, 24.0),
            Drawn::Sample(_) => (30.0, 22.0),
        };
        unsafe {
            let bitmap = on.CreateBitmap(
                D2D_SIZE_U {
                    width: what.count() * w,
                    height: h,
                },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )?;
            on.SetTarget(&bitmap);
            on.BeginDraw();
            on.Clear(None);
            let to = |n: usize| Matrix3x2 {
                m11: w as f32 / wide,
                m22: h as f32 / high,
                m31: n as f32 * w as f32,
                ..Matrix3x2::identity()
            };
            on.SetTransform(&to(0));
            // Nothing may reach into the one beside it.
            let each = |one: &dyn Fn(Place) -> Result<()>| {
                PLACES.iter().enumerate().try_for_each(|(n, &place)| {
                    on.SetTransform(&to(n));
                    let r = D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: wide,
                        bottom: high,
                    };
                    on.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED);
                    let drawn = one(place);
                    on.PopAxisAlignedClip();
                    drawn
                })
            };
            let drawn = match what {
                Drawn::Back => self.shapes(on, BACK),
                Drawn::Front(look) => self.shapes(on, look.front()),
                Drawn::Shut => self
                    .shapes(on, BACK)
                    .and_then(|_| self.shapes(on, Looks::Shut.front())),
                Drawn::Sample(n) => self.shapes(on, SAMPLES[n]),
                Drawn::Full => each(&|place| self.shapes(on, place.full())),
                Drawn::Lines(light) => each(&|place| self.colour_lines(on, place, light)),
            };
            let ended = on.EndDraw(None, None);
            on.SetTarget(None);
            drawn.and(ended)?;
            Ok(bitmap)
        }
    }

    /// One of them in so many pixels. Lost graphics are noticed elsewhere, and everything is made again then.
    fn drawn(&mut self, what: Drawn, w: u32, h: u32) -> Option<ID2D1Bitmap1> {
        if !self.art.drawn.contains_key(&(what, w, h)) {
            let began = Instant::now();
            let ms = || began.elapsed().as_secs_f64() * 1000.0;
            if self.art.easel.is_none() {
                let new = unsafe {
                    self.device
                        .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                };
                self.art.easel = new.ok();
                self.art.took[0] = ms();
            }
            let easel = self.art.easel.clone()?;
            let ready = ms();
            let new = self.make(&easel, what, w, h).ok()?;
            if self.art.drawn.is_empty() {
                self.art.took[1] = ms() - ready;
            }
            self.art.took[2] += ms() - ready;
            if self.art.drawn.len() >= MOST_DRAWN {
                self.art.drawn.clear();
            }
            self.art.drawn.insert((what, w, h), new);
        }
        self.art.drawn.get(&(what, w, h)).cloned()
    }

    /// Draws one of them, with whole pixels.
    fn drawing(&mut self, what: Drawn, r: Rect, seen: f32) {
        self.nth_drawing(what, 0, r, seen);
    }

    fn nth_drawing(&mut self, what: Drawn, n: usize, r: Rect, seen: f32) {
        let scale = self.dpi / 96.0;
        let px = |v: f32| (v * scale).round().max(1.0) as u32;
        let (w, h) = (px(r.w), px(r.h));
        let Some(bitmap) = self.drawn(what, w, h) else {
            return;
        };
        let to = Rect {
            x: self.snap(r.x),
            y: self.snap(r.y),
            w: w as f32 / scale,
            h: h as f32 / scale,
        };
        let from = D2D_RECT_F {
            left: (n as u32 * w) as f32,
            top: 0.0,
            right: ((n as u32 + 1) * w) as f32,
            bottom: h as f32,
        };
        unsafe {
            self.context.DrawBitmap(
                &bitmap,
                Some(&d2d(to)),
                seen,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&from),
                None,
            );
        }
    }

    /// One of the places in the colours that were chosen, or in `rgb` if they have only one.
    pub(super) fn place_icon(
        &mut self,
        place: Place,
        middle: (f32, f32),
        size: chrome::Size,
        rgb: u32,
    ) {
        // Contrast themes have no other colours than those of the person.
        let style = match self.theme.contrast {
            true => Icons::One,
            false => self.art.places,
        };
        self.place_in(style, place, middle, size, rgb);
    }

    pub(super) fn place_in(
        &mut self,
        style: Icons,
        place: Place,
        middle: (f32, f32),
        size: chrome::Size,
        rgb: u32,
    ) {
        let what = match style {
            Icons::One => return self.glyph(chrome::glyph_of(place), size, middle, rgb),
            Icons::Lines => Drawn::Lines(self.theme.light),
            Icons::Full => Drawn::Full,
        };
        let side = chrome::GLYPH_SIZES[size as usize];
        let r = Rect {
            x: middle.0 - side / 2.0,
            y: middle.1 - side / 2.0,
            w: side,
            h: side,
        };
        let n = PLACES.iter().position(|&p| p == place).unwrap_or(0);
        self.nth_drawing(what, n, r, 1.0);
    }

    // Folders ---------------------------------------------------------------

    pub(super) fn shut_folder(&mut self, r: Rect, seen: f32) {
        self.drawing(Drawn::Shut, r, seen);
    }

    /// Whatever is known of the inside of a folder. Asks for it if that is not all.
    fn within(&mut self, key: Key, modified: u64, wide: f32, shown: u64) -> bool {
        let look = self.art.folders;
        if look == Looks::Shut {
            return false;
        }
        let part = wide / WIDE * self.dpi / 96.0;
        let (w, h) = look.room();
        let inside = Inside {
            key,
            modified,
            look,
            room: (
                (w * part).round().max(1.0) as u32,
                (h * part).round().max(1.0) as u32,
            ),
        };
        let mut covers = Vec::new();
        let ready = self.art.insides.get_mut(&inside.key);
        let (known, some) = ready.map_or((false, false), |within| {
            (within.shown, within.left) = (shown, None);
            for piece in &within.pieces {
                if let Ready::Document(path, stamp) = piece {
                    covers.push(Cover {
                        thumb: Thumb::new(path, Use::Inside),
                        stamp: *stamp,
                        path: path.clone(),
                    });
                }
            }
            let picture = |p: &Ready| matches!(p, Ready::Picture(_));
            (
                within.of == inside && !within.more,
                within.pieces.iter().any(picture) && within.of.look == look,
            )
        });
        self.covers.append(&mut covers);
        if !known && !self.art.looks.contains(&inside) {
            self.art.looks.push(inside);
        }
        some
    }

    /// A folder among the files, if it is one that we draw. Returns false for all others.
    pub(super) fn item_folder(
        &mut self,
        pane: &PaneScene,
        i: usize,
        what: &What,
        r: Rect,
        seen: f32,
    ) -> bool {
        if *what != What::Folder {
            return false;
        }
        let facts = pane.view.items.facts(i);
        let grid = &pane.view.grid;
        let small = if grid.list {
            grid.list_level == 0
        } else {
            grid.level == 0
        };
        let here = facts.kind == listing::Kind::Folder && !small && !grid.cards;
        let path = super::path_in(&pane.shown.1, &pane.view.items.path(i));
        let key = Key {
            path: listing::wide(path.as_os_str()),
            shown: Shown::Item,
        };
        if !here || !self.within(key.clone(), facts.modified, r.w, pane.shown.0) {
            self.shut_folder(r, seen);
            return true;
        }
        let up = self.raise(&key, pane.hover == Some(On::Item(i)));
        if seen < 1.0 {
            self.see_through(seen);
        }
        self.open_folder(&key, r, up);
        if seen < 1.0 {
            self.solid(Some(()));
        }
        true
    }

    /// The same in the preview.
    pub(super) fn preview_folder(&mut self, path: Vec<u16>, modified: u64, r: Rect) {
        let key = Key {
            path,
            shown: Shown::Preview,
        };
        if self.within(key.clone(), modified, r.w, 0) {
            self.open_folder(&key, r, 0.0);
        } else {
            self.shut_folder(r, 1.0);
        }
    }

    /// How far up the pictures are.
    fn raise(&mut self, key: &Key, hovered: bool) -> f32 {
        if !self.art.moves {
            self.art.raised.clear();
            return 0.0;
        }
        let at = self.art.raised.iter().position(|r| r.of == *key);
        let Some(at) = at else {
            if hovered {
                // Those that nobody sees any more are of no use.
                self.art.raised.retain(|r| r.up || r.now().1);
                self.art.raised.truncate(8);
                self.art.raised.push(Raise {
                    of: key.clone(),
                    from: 0.0,
                    since: Instant::now(),
                    up: true,
                });
                self.fading = true;
            }
            return 0.0;
        };
        let raise = &mut self.art.raised[at];
        if raise.up != hovered {
            (raise.from, raise.since, raise.up) = (raise.now().0, Instant::now(), hovered);
        }
        let (now, moves) = raise.now();
        self.fading |= moves;
        if !moves && !hovered {
            self.art.raised.remove(at);
        }
        now
    }

    fn open_folder(&mut self, key: &Key, r: Rect, up: f32) {
        let Some(within) = self.art.insides.get_mut(key) else {
            return;
        };
        within.came.take_if(|came| came.elapsed() >= FADE);
        let came = within
            .came
            .map_or(1.0, |c| c.elapsed().as_secs_f32() / FADE.as_secs_f32());
        let look = within.of.look;
        let pictures: Vec<ID2D1Bitmap1> = within
            .pieces
            .iter()
            .filter_map(|p| match p {
                Ready::Picture(bitmap) => Some(bitmap.clone()),
                Ready::Document(..) => None,
            })
            .collect();
        self.fading |= came < 1.0;
        self.filled_folder(look, &pictures, r, up, came);
    }

    /// One of the looks, for the settings.
    pub(super) fn sample_folder(&mut self, look: Looks, r: Rect) {
        let px = |v: f32| (v * 3.0 * self.dpi / 96.0) as u32;
        let (w, h) = (px(30.0), px(22.0));
        let samples = (0..look.most().min(SAMPLES.len()))
            .filter_map(|n| self.drawn(Drawn::Sample(n), w, h))
            .collect::<Vec<_>>();
        if look == Looks::Shut {
            self.shut_folder(r, 1.0);
        } else {
            self.filled_folder(look, &samples, r, 0.0, 1.0);
        }
    }

    fn filled_folder(
        &mut self,
        look: Looks,
        pictures: &[ID2D1Bitmap1],
        r: Rect,
        up: f32,
        came: f32,
    ) {
        let r = Rect {
            x: self.snap(r.x),
            y: self.snap(r.y),
            ..r
        };
        self.drawing(Drawn::Back, r, 1.0);
        for print in look.prints(pictures.len()) {
            self.print(look, &print, &pictures[print.of], r, up, came);
        }
        self.drawing(Drawn::Front(look), r, 1.0);
        if came < 1.0 {
            self.drawing(Drawn::Front(Looks::Shut), r, 1.0 - came);
        }
    }

    /// One picture, between the back and the front.
    fn print(
        &self,
        look: Looks,
        print: &Print,
        bitmap: &ID2D1Bitmap1,
        r: Rect,
        up: f32,
        seen: f32,
    ) {
        let part = r.w / WIDE;
        let to = |p: Rect| Rect {
            x: r.x + p.x * part,
            y: r.y + p.y * part,
            w: p.w * part,
            h: p.h * part,
        };
        let mut inner = to(print.picture);
        inner.y -= up * print.rises * part;
        // Upright ones have whole pixels, unless they move.
        if print.turned == 0.0 {
            (inner.x, inner.w) = (self.snap(inner.x), self.snap(inner.w));
            inner.h = self.snap(inner.h);
            if up == 0.0 || up == 1.0 {
                inner.y = self.snap(inner.y);
            }
        }
        let mut was = Matrix3x2::identity();
        unsafe {
            self.context.GetTransform(&mut was);
            if print.turned != 0.0 {
                let middle = Vector2 {
                    x: r.x + WIDE / 2.0 * part,
                    y: r.y + HIGH * part,
                };
                let turn = Matrix3x2::rotation_around(print.turned, middle);
                self.context.SetTransform(&(turn * was));
            }
        }
        let around = |by: f32| Rect {
            x: inner.x - by * part,
            y: inner.y - by * part,
            w: inner.w + 2.0 * by * part,
            h: inner.h + 2.0 * by * part,
        };
        let clip = look.edge().is_none().then(|| to(print.all));
        unsafe {
            if let Some(clip) = clip {
                self.context
                    .PushAxisAlignedClip(&d2d(clip), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            if let Some(round) = look.edge() {
                self.brush.SetOpacity(0.28 * seen);
                self.round(around(1.4), 2.0 * part, 0);
                self.brush.SetOpacity(seen);
                self.round(around(1.0), round * part, 0xFFFFFF);
                self.brush.SetOpacity(1.0);
            }
            // A small picture is stretched here, and one for another size until the right one is there.
            let how = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
            self.context
                .DrawBitmap(bitmap, Some(&d2d(inner)), seen, how, None, None);
            if clip.is_some() {
                self.context.PopAxisAlignedClip();
            }
            self.context.SetTransform(&was);
        }
    }

    /// Takes what was found in a folder. Returns whether that is worth drawing.
    pub fn add_inside(
        &mut self,
        of: Inside,
        found: Contents,
        more: bool,
        fades: bool,
    ) -> Result<bool> {
        let mut pieces = Vec::new();
        let mut bytes = 0;
        for piece in found.pieces {
            pieces.push(match piece {
                Piece::Picture(picture) => {
                    bytes += picture.pixels.len().max(LEAST_THUMB);
                    let Some(bitmap) = self.bitmap(Some(&picture))? else {
                        continue;
                    };
                    Ready::Picture(bitmap)
                }
                Piece::Document {
                    path,
                    modified,
                    size,
                } => {
                    let most = of.room.0.max(of.room.1) * 2;
                    let stamp = Stamp {
                        modified,
                        size,
                        room: (most, most),
                    };
                    bytes += LEAST_THUMB;
                    Ready::Document(path, stamp)
                }
            });
        }
        let before = self.art.insides.peek(&of.key);
        let had = before.is_some_and(|w| w.pieces.iter().any(|p| matches!(p, Ready::Picture(_))));
        let some = !pieces.is_empty();
        let now = Instant::now();
        let within = Within {
            more,
            // The next frame says that it is still wanted.
            shown: 0,
            left: Some(now),
            came: (fades && !had).then_some(now),
            pieces,
            of,
        };
        self.art
            .insides
            .insert(within.of.key.clone(), within, bytes);
        // One without pictures is shut already.
        Ok(some || had)
    }

    /// The first page of a document in some folder, or nothing if it has none.
    pub fn add_page(
        &mut self,
        path: &[u16],
        picture: Option<&Picture>,
        fades: bool,
    ) -> Result<bool> {
        let waits = |p: &Ready| match p {
            Ready::Document(file, _) => listing::wide(file.as_os_str()) == path,
            Ready::Picture(_) => false,
        };
        let mut found: Vec<(Key, (u32, u32))> = Vec::new();
        self.art.insides.retain(|key, within| {
            if within.pieces.iter().any(waits) {
                found.push((key.clone(), within.of.room));
            }
            true
        });
        for (key, room) in &found {
            let page = picture.map(|p| fill(p, *room, true));
            let page = self.bitmap(page.as_ref())?;
            let Some(within) = self.art.insides.get_mut(key) else {
                continue;
            };
            let first = !within.pieces.iter().any(|p| matches!(p, Ready::Picture(_)));
            if let Some(at) = within.pieces.iter().position(waits) {
                match page {
                    Some(page) => within.pieces[at] = Ready::Picture(page),
                    None => drop(within.pieces.remove(at)),
                }
            }
            if first && fades {
                within.came = Some(Instant::now());
            }
        }
        Ok(!found.is_empty())
    }
}

/// The colours to fill with, in the measure of the drawing.
fn brush(on: &ID2D1DeviceContext, fill: &Fill) -> Result<ID2D1Brush> {
    let stops = |stops: &[Stop]| unsafe {
        let all: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, rgb, seen)| D2D1_GRADIENT_STOP {
                position,
                color: D2D1_COLOR_F {
                    a: seen,
                    ..color(rgb)
                },
            })
            .collect();
        on.cast::<ID2D1RenderTarget>()?
            .CreateGradientStopCollection(&all, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
    };
    unsafe {
        match *fill {
            Fill::Flat(rgb) => on.CreateSolidColorBrush(&color(rgb), None)?.cast(),
            Fill::Along {
                from,
                to,
                stops: all,
            } => {
                let place = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        x: from.0,
                        y: from.1,
                    },
                    endPoint: Vector2 { x: to.0, y: to.1 },
                };
                on.CreateLinearGradientBrush(&place, None, &stops(all)?)?
                    .cast()
            }
            Fill::Round { place, stops: all } => {
                let circle = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    radiusX: 1.0,
                    radiusY: 1.0,
                    ..Default::default()
                };
                let brush = on.CreateRadialGradientBrush(&circle, None, &stops(all)?)?;
                let [m11, m12, m21, m22, m31, m32] = place;
                brush.SetTransform(&Matrix3x2 {
                    m11,
                    m12,
                    m21,
                    m22,
                    m31,
                    m32,
                });
                brush.cast()
            }
        }
    }
}
