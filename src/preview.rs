//! The preview pane: which files it can show, how it is divided, and scrolling in it.

use std::ops::Range;

use crate::grid::Rect;
use crate::listing;
use crate::motion;
use crate::sort;

/// How a file is shown, judged by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Pdf,
    Video,
    Sound,
    /// It may be text. A look at the start of the file tells.
    Unknown,
    /// Only its icon and what is known about it.
    Plain,
}

const PICTURES: &str = "jpg jpeg jpe jfif png gif bmp dib tif tiff ico cur webp heic heif hif avif \
    jxr wdp dds jxl dng cr2 cr3 crw nef nrw arw orf raf rw2 pef srw";
const VIDEOS: &str = "mp4 m4v mov avi wmv asf mkv webm 3gp 3g2 mts m2ts mpg mpeg mpe m2v divx";
const SOUNDS: &str = "mp3 m4a m4b aac wav wma flac ogg oga opus aif aiff ac3 amr";
/// Text as far as the bytes go, but not for people to read; and files that are never text, so that
/// they need not be opened.
const PLAIN: &str = "rtf lnk url website exe dll sys msi cab zip 7z rar gz iso vhd vhdx docx xlsx \
    pptx doc xls ppt odt ods odp epub ttf otf ttc psd";

/// How far it is to the item that probably comes next, from the one before and the present one: one further in the same
/// direction, or a whole row if that is how far it was.
pub fn step(from: Option<usize>, to: usize, columns: usize, before: isize) -> isize {
    let Some(from) = from else { return 1 };
    let far = to as isize - from as isize;
    match far.unsigned_abs() {
        0 => before,
        n if n == columns => far,
        _ => far.signum(),
    }
}

pub fn kind(name: &[u16]) -> Kind {
    let mut ext = Vec::new();
    sort::fold_into(listing::extension(name), &mut ext);
    let ext = String::from_utf16_lossy(&ext);
    let one_of = |all: &str| all.split_whitespace().any(|e| e.eq_ignore_ascii_case(&ext));
    match () {
        _ if ext.is_empty() => Kind::Unknown,
        _ if ext.eq_ignore_ascii_case("pdf") => Kind::Pdf,
        _ if one_of(PICTURES) => Kind::Picture,
        _ if one_of(VIDEOS) => Kind::Video,
        _ if one_of(SOUNDS) => Kind::Sound,
        _ if one_of(PLAIN) => Kind::Plain,
        _ => Kind::Unknown,
    }
}

/// A length of time as players show it.
pub fn clock(seconds: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.max(0.0) as u64
    } else {
        0
    };
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

// Places --------------------------------------------------------------------

/// The space at the left and right of everything in the pane.
pub const PAD: f32 = 16.0;
const TOP: f32 = 14.0;
const BOTTOM: f32 = 20.0;
const GAP: f32 = 12.0;
/// The name in the pane, for a line of it.
pub const TITLE_LINE: f32 = 19.0;
/// The part of a fact before its value, with the space between them. It is wider where a longer word needs it.
pub const LABEL: f32 = 94.0;
pub const LABEL_GAP: f32 = 12.0;
/// A picture is never higher than this.
const HIGHEST: f32 = 400.0;
/// Nor does a name with many lines leave less than this for it.
const LOWEST: f32 = 96.0;
/// The icon of a file without a picture, and the space above and below it.
pub const ICON: f32 = 110.0;
const ICON_ROOM: f32 = 130.0;
/// Pictures of several items, partly behind each other.
const STACK: f32 = 150.0;
/// The space between the border of a text and its letters.
const TEXT_PAD: (f32, f32) = (12.0, 10.0);
/// Above the list of what takes the most space, and above and in the button below it.
const LIST_ABOVE: f32 = 16.0;
const MORE_ABOVE: f32 = 2.0;
pub const MORE_PAD: f32 = 8.0;
const PLAYER: f32 = 30.0;
const VOLUME: f32 = 56.0;
/// Below this width the volume can only be turned off and on.
const VOLUME_FROM: f32 = 320.0;
/// Between two pages of a document.
pub const PAGE_GAP: f32 = 8.0;

/// Where the parts of the pane are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Parts {
    pub name: Rect,
    pub facts: Rect,
    /// What takes the most space in a folder, and the button for more of that. Without height for everything else.
    pub largest: Rect,
    pub more: Rect,
    /// The border around a text, with its scrollbar.
    pub frame: Rect,
    /// The most room that a picture can have.
    pub most: Rect,
    /// The picture, text, pages or video.
    pub contents: Rect,
    /// Plays or pauses, moves in the video, and tells the time; without height for other files.
    pub button: Rect,
    pub time: Rect,
    pub seek: Rect,
    pub sound: Rect,
    /// Without width where there is no room.
    pub volume: Rect,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
    }
}

/// What is shown of a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Only what is known about it.
    Nothing,
    Icon,
    Stack,
    /// A picture of this size, or a video.
    Picture(f32, f32),
    /// These go on to the bottom of the pane, below the facts.
    Text,
    Pages,
}

/// Divides the pane for a name of so many lines and facts of this height. Pictures come first, and text and pages
/// last, since they take all the room there is.
pub fn parts(pane: Rect, lines: usize, facts: f32, shape: Shape, player: bool) -> Parts {
    let (x, w) = (pane.x + PAD, pane.w - 2.0 * PAD);
    let end = pane.y + pane.h;
    let title = lines as f32 * TITLE_LINE;
    let bar = if player { PLAYER + GAP / 2.0 } else { 0.0 };
    let mut out = Parts::default();
    let mut y = pane.y + TOP;
    let below = bar + GAP + title + GAP + facts + BOTTOM;
    let most = (end - y - below).clamp(LOWEST, HIGHEST);
    // In a very low window, what plays a video is still there.
    out.most = rect(x, y, w, most.min(end - y - bar));
    let height = match shape {
        Shape::Picture(pw, ph) if pw > 0.0 && ph > 0.0 => {
            let scale = (out.most.w / pw).min(out.most.h / ph).min(1.0);
            Some((ph * scale).ceil())
        }
        Shape::Picture(..) | Shape::Icon => Some(ICON_ROOM),
        Shape::Stack => Some(STACK),
        Shape::Nothing | Shape::Text | Shape::Pages => None,
    };
    if let Some(height) = height {
        out.contents = rect(x, y, w, height.min(out.most.h));
        y += out.contents.h;
        if player {
            y += GAP / 2.0;
            out.button = rect(x, y, 32.0, PLAYER);
            let volume = if pane.w >= VOLUME_FROM { VOLUME } else { 0.0 };
            out.volume = rect(x + w - volume, y, volume, PLAYER);
            out.sound = rect(out.volume.x - 32.0, y, 28.0, PLAYER);
            out.time = rect(out.sound.x - 82.0, y, 80.0, PLAYER);
            let left = out.button.x + out.button.w + 6.0;
            out.seek = rect(left, y, out.time.x - 8.0 - left, PLAYER);
            y += PLAYER;
        }
        y += GAP;
    }
    out.name = rect(x, y, w, title);
    out.facts = rect(x, y + title + GAP, w, facts);
    let top = (out.facts.y + facts + GAP).min(end);
    match shape {
        Shape::Text => {
            out.frame = rect(x, top, w, end - GAP - top);
            let (h, v) = TEXT_PAD;
            let f = out.frame;
            out.contents = rect(f.x + h, f.y + v, f.w - 2.0 * h, f.h - 2.0 * v);
        }
        Shape::Pages => out.contents = rect(x, top, w, end - GAP - top),
        _ => {}
    }
    out
}

impl Parts {
    /// Adds the list below the facts, and moves everything up by so much. Returns how high all of it is.
    pub fn with_list(&mut self, pane: Rect, list: f32, more: (f32, f32), scroll: f32) -> f32 {
        let f = self.facts;
        let mut end = f.y + f.h;
        if list > 0.0 {
            self.largest = rect(f.x, end + LIST_ABOVE, f.w, list);
            end = self.largest.y + list;
        }
        if more.1 > 0.0 {
            // Its words begin where the names do.
            self.more = rect(
                f.x - MORE_PAD,
                end + MORE_ABOVE,
                more.0 + 2.0 * MORE_PAD,
                more.1,
            );
            end = self.more.y + more.1;
        }
        for r in [
            &mut self.name,
            &mut self.facts,
            &mut self.contents,
            &mut self.largest,
            &mut self.more,
        ] {
            r.y -= scroll;
        }
        end + BOTTOM - pane.y
    }
}

/// How far along a bar the mouse is, from 0 to 1.
pub fn part_at(bar: Rect, x: f32) -> f64 {
    ((x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0) as f64
}

// Scrolling -----------------------------------------------------------------

/// A place on a page that moves as smoothly as the folder view does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroller {
    pub at: f64,
    target: f64,
    most: f64,
}

impl Scroller {
    /// Call when the contents or their room change.
    pub fn set_room(&mut self, contents: f64, room: f64) {
        self.most = (contents - room).max(0.0);
        self.at = self.at.clamp(0.0, self.most);
        self.target = self.target.clamp(0.0, self.most);
    }

    pub fn jump(&mut self, to: f64) {
        self.at = to.clamp(0.0, self.most);
        self.target = self.at;
    }

    pub fn jump_by(&mut self, by: f64) {
        self.jump(self.at + by);
    }

    pub fn glide_by(&mut self, by: f64) {
        self.target = (self.target + by).clamp(0.0, self.most);
    }

    /// Moves the place along with contents that moved, without anyone seeing it.
    pub fn shift(&mut self, by: f64) {
        self.at += by;
        self.target += by;
    }

    pub fn moving(&self) -> bool {
        self.at != self.target
    }

    pub fn finish(&mut self) {
        self.at = self.target;
    }

    pub fn tick(&mut self, seconds: f64) {
        self.at = self.target - motion::glide(self.target - self.at, seconds);
    }

    /// The handle of the scrollbar, in the bar beside the contents.
    pub fn thumb(&self, bar: Rect) -> Option<Rect> {
        if self.most <= 0.0 || bar.h <= 0.0 {
            return None;
        }
        let room = bar.h as f64;
        let h = (room * room / (room + self.most)).max(32.0).min(room);
        let y = (room - h) * self.at / self.most;
        Some(rect(bar.x, bar.y + y as f32, bar.w, h as f32))
    }

    /// Moves so that the handle starts this far below the top of its bar.
    pub fn drag(&mut self, bar: Rect, top: f32) {
        if let Some(thumb) = self.thumb(bar) {
            let travel = (bar.h - thumb.h).max(1.0);
            self.jump((top / travel) as f64 * self.most);
        }
    }
}

// Documents -----------------------------------------------------------------

/// The pages of a document below each other, each as wide as the pane.
pub struct Pages {
    /// Height divided by width. Those that nobody knows yet are taken to be like the first one.
    shapes: Vec<f32>,
    width: f32,
    /// Where each page starts, and the end of the last one with the gap after it.
    tops: Vec<f64>,
}

/// More pages than anyone scrolls through. A damaged file may claim billions.
pub const MOST_PAGES: usize = 20_000;

impl Pages {
    pub fn new(count: usize, first: f32) -> Self {
        let mut pages = Pages {
            shapes: vec![sane(first); count.min(MOST_PAGES)],
            width: 0.0,
            tops: Vec::new(),
        };
        pages.place();
        pages
    }

    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    fn place(&mut self) {
        let mut y = 0.0;
        self.tops.clear();
        self.tops.push(0.0);
        for shape in &self.shapes {
            y += (self.width * shape) as f64 + PAGE_GAP as f64;
            self.tops.push(y);
        }
    }

    /// Changes something, and says how far what is at `scroll` has moved because of it.
    fn change(&mut self, scroll: f64, change: impl FnOnce(&mut Self)) -> f64 {
        let page = self.at(scroll);
        let height = |s: &Self| s.tops[page + 1] - s.tops[page];
        let (top, h) = (self.tops[page], height(self));
        let part = ((scroll - top) / h.max(1.0)).clamp(0.0, 1.0);
        change(self);
        self.place();
        // The start of a page stays there exactly.
        self.tops[page] + part * height(self) - scroll
    }

    pub fn set_width(&mut self, width: f32, scroll: f64) -> f64 {
        if width == self.width || self.is_empty() {
            return 0.0;
        }
        self.change(scroll, |s| s.width = width)
    }

    /// Takes the shapes of the pages from `first` on.
    pub fn learn(&mut self, first: usize, shapes: &[f32], scroll: f64) -> f64 {
        let end = first.saturating_add(shapes.len());
        if self.is_empty() || end > self.shapes.len() {
            return 0.0;
        }
        self.change(scroll, |s| {
            for (old, new) in s.shapes[first..end].iter_mut().zip(shapes) {
                *old = sane(*new);
            }
        })
    }

    pub fn height(&self) -> f64 {
        (self.tops.last().unwrap_or(&0.0) - PAGE_GAP as f64).max(0.0)
    }

    /// The page at this height, or the last one.
    pub fn at(&self, y: f64) -> usize {
        let after = self.tops.partition_point(|t| *t <= y);
        after.saturating_sub(1).min(self.len().saturating_sub(1))
    }

    /// The pages in a window of this height.
    pub fn visible(&self, scroll: f64, height: f32) -> Range<usize> {
        if self.is_empty() || height <= 0.0 {
            return 0..0;
        }
        self.at(scroll)..self.at(scroll + height as f64 - 1.0) + 1
    }

    /// Those on screen and one at each side, which are drawn before someone gets there.
    pub fn near(&self, seen: &Range<usize>) -> Range<usize> {
        seen.start.saturating_sub(1)..(seen.end + 1).min(self.len())
    }

    /// Top and height of a page.
    pub fn place_of(&self, page: usize) -> (f64, f32) {
        (self.tops[page], self.width * self.shapes[page])
    }
}

/// Which pages of a document are drawn, and which were asked for.
#[derive(Default)]
pub struct Drawn {
    /// In real pixels.
    width: u32,
    here: Vec<u32>,
    /// The last request, without what came of it. What stays in it could not be drawn, or is
    /// still to come.
    asked: Vec<u32>,
}

impl Drawn {
    /// Forgets the pages that are not near any more, as whoever has their pictures must do too,
    /// and says which to ask for now, instead of what was asked for before.
    pub fn want(
        &mut self,
        seen: &Range<usize>,
        near: &Range<usize>,
        width: u32,
    ) -> Option<Vec<u32>> {
        if width == 0 || seen.is_empty() {
            return None;
        }
        if self.width != width {
            *self = Drawn {
                width,
                ..Drawn::default()
            };
        }
        self.here.retain(|&n| near.contains(&(n as usize)));
        let beside = near.clone().filter(|n| !seen.contains(n));
        let wanted = seen.clone().chain(beside).map(|n| n as u32);
        let wanted: Vec<u32> = wanted.filter(|n| !self.here.contains(n)).collect();
        // A page that cannot be drawn is not asked for again and again.
        if wanted.iter().all(|n| self.asked.contains(n)) {
            return None;
        }
        self.asked = wanted.clone();
        Some(wanted)
    }

    pub fn arrived(&mut self, page: u32, width: u32) {
        if width == self.width {
            self.asked.retain(|&n| n != page);
            if !self.here.contains(&page) {
                self.here.push(page);
            }
        }
    }
}

/// No page is so long that pictures of it would fill the memory.
fn sane(shape: f32) -> f32 {
    if shape.is_finite() {
        shape.clamp(0.05, 8.0)
    } else {
        1.414
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(name: &str) -> Kind {
        kind(&name.encode_utf16().collect::<Vec<_>>())
    }

    /// Scrolls to all places in turn, with a helper that draws `quick` pages between two of them,
    /// and says whether in the end everything on screen is drawn.
    fn scrolls(count: usize, room: (f32, f32), quick: usize, places: &[f64]) -> bool {
        let mut pages = Pages::new(count, 1.414);
        pages.set_width(room.0, 0.0);
        let end = (pages.height() - room.1 as f64).max(0.0);
        let (mut drawn, mut queue) = (Drawn::default(), Vec::new());
        let mut pictures = std::collections::HashSet::new();
        let mut seen = 0..0;
        // It is drawn once more after the last answer.
        let rest = places.last().into_iter().cycle().take(count + 6);
        for part in places.iter().chain(rest) {
            seen = pages.visible(part * end, room.1);
            let near = pages.near(&seen);
            pictures.retain(|&n| near.contains(&(n as usize)));
            if let Some(wanted) = drawn.want(&seen, &near, 500) {
                queue = wanted;
            }
            for page in queue.drain(..quick.min(queue.len())) {
                drawn.arrived(page, 500);
                pictures.insert(page);
            }
        }
        seen.clone().all(|n| pictures.contains(&(n as u32)))
    }

    #[test]
    fn a_folder_scrolls_as_a_whole() {
        let pane = rect(500.0, 90.0, 260.0, 400.0);
        let of = |list, more, scroll| {
            let mut p = parts(pane, 1, 80.0, Shape::Icon, false);
            let high = p.with_list(pane, list, more, scroll);
            (p, high)
        };
        let (p, high) = of(100.0, (70.0, 26.0), 0.0);
        assert!(p.largest.y > p.facts.y + p.facts.h && p.more.y >= p.largest.y + 100.0);
        assert_eq!(high, p.more.y + p.more.h + BOTTOM - pane.y);
        let (q, same) = of(100.0, (70.0, 26.0), 30.0);
        assert_eq!(high, same);
        for (a, b) in [(p.name, q.name), (p.contents, q.contents), (p.more, q.more)] {
            assert_eq!(a.y - 30.0, b.y);
        }
        let (p, high) = of(0.0, (0.0, 0.0), 0.0);
        assert_eq!((p.largest.h, p.more.h), (0.0, 0.0));
        assert!(high < pane.h);
    }

    #[test]
    fn the_next_one_follows_in_the_same_direction() {
        assert_eq!(step(None, 7, 5, -1), 1);
        assert_eq!(step(Some(6), 7, 5, -1), 1);
        assert_eq!(step(Some(7), 6, 5, 1), -1);
        assert_eq!(step(Some(7), 12, 5, 1), 5);
        assert_eq!(step(Some(12), 7, 5, 1), -5);
        // Somewhere else, with the mouse.
        assert_eq!(step(Some(40), 3, 5, 1), -1);
        assert_eq!(step(Some(3), 3, 5, -5), -5);
        assert_eq!(step(Some(3), 4, 1, 1), 1);
    }

    #[test]
    fn pages_come_back_after_scrolling_to_and_fro() {
        for count in [1, 3, 10, 41] {
            for room in [
                (296.0, 400.0),
                (296.0, 600.0),
                (296.0, 800.0),
                (600.0, 700.0),
            ] {
                for quick in [1, 2, 9] {
                    for step in 1..60 {
                        // Away from an end by small steps, back a little, away again, and home.
                        let s = step as f64 / 60.0;
                        for end in [0.0, 1.0] {
                            let at = |v: f64| (end - v).abs().clamp(0.0, 1.0);
                            let places = [0.0, s / 2.0, s, s / 2.0, s * 0.7, s, 0.0].map(at);
                            let whole = scrolls(count, room, quick, &places);
                            assert!(
                                whole,
                                "{count} pages in {room:?}, {quick} at once, {places:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_page_that_cannot_be_drawn_is_asked_for_once() {
        let mut drawn = Drawn::default();
        assert_eq!(drawn.want(&(0..1), &(0..2), 500), Some(vec![0, 1]));
        drawn.arrived(1, 500);
        for _ in 0..3 {
            assert_eq!(drawn.want(&(0..1), &(0..2), 500), None);
        }
        // Another width is another picture, and one of the old width does not count.
        assert_eq!(drawn.want(&(0..1), &(0..2), 600), Some(vec![0, 1]));
        drawn.arrived(0, 500);
        assert_eq!(drawn.want(&(0..1), &(0..2), 600), None);
    }

    #[test]
    fn kinds_by_name() {
        assert_eq!(kind_of("IMG.JPG"), Kind::Picture);
        assert_eq!(kind_of("a.b.Pdf"), Kind::Pdf);
        assert_eq!(kind_of("film.mkv"), Kind::Video);
        assert_eq!(kind_of("song.mp3"), Kind::Sound);
        assert_eq!(kind_of("letter.docx"), Kind::Plain);
        // Both a kind of video and the source of a program.
        assert_eq!(kind_of("index.ts"), Kind::Unknown);
        assert_eq!(kind_of("LICENSE"), Kind::Unknown);
        assert_eq!(kind_of("notes.txt"), Kind::Unknown);
    }

    #[test]
    fn times() {
        for (s, text) in [
            (0.0, "0:00"),
            (59.9, "0:59"),
            (75.0, "1:15"),
            (3661.0, "1:01:01"),
            (f64::NAN, "0:00"),
            (-3.0, "0:00"),
        ] {
            assert_eq!(clock(s), text);
        }
    }

    #[test]
    fn everything_stays_in_the_pane() {
        for (w, h) in [
            (180.0, 200.0),
            (320.0, 600.0),
            (900.0, 1000.0),
            (200.0, 60.0),
        ] {
            for lines in [1, 3, 30] {
                for (shape, player) in [
                    (Shape::Nothing, false),
                    (Shape::Icon, true),
                    (Shape::Stack, false),
                    (Shape::Picture(4000.0, 3000.0), false),
                    (Shape::Picture(300.0, 9000.0), true),
                    (Shape::Text, false),
                    (Shape::Pages, false),
                ] {
                    let pane = rect(500.0, 80.0, w, h);
                    let p = parts(pane, lines, 80.0, shape, player);
                    for r in [
                        p.contents, p.most, p.frame, p.button, p.time, p.seek, p.sound, p.volume,
                    ] {
                        assert!(r.w >= 0.0 && r.h >= 0.0);
                        if r.h > 0.0 && r.w > 0.0 {
                            assert!(r.y >= 80.0 && r.y + r.h <= 80.0 + h, "{r:?} {shape:?}");
                            assert!(r.x >= 500.0 && r.x + r.w <= 500.0 + w, "{r:?}");
                        }
                    }
                    assert_eq!(p.button.h > 0.0, player);
                    if player {
                        assert!(p.contents.y + p.contents.h <= p.button.y);
                        assert!(p.seek.x + p.seek.w <= p.time.x || p.seek.w == 0.0);
                        assert!(p.name.y >= p.button.y + p.button.h);
                    }
                }
            }
        }
    }

    #[test]
    fn pictures_come_first_and_texts_last() {
        let pane = rect(0.0, 100.0, 332.0, 700.0);
        let p = parts(pane, 2, 100.0, Shape::Picture(3000.0, 2000.0), false);
        assert_eq!((p.contents.y, p.contents.h), (114.0, 200.0));
        assert_eq!(p.name, rect(16.0, 326.0, 300.0, 38.0));
        assert_eq!(p.facts.y, 376.0);
        // Small ones are not made larger, and high ones leave room for the rest.
        let p = parts(pane, 2, 100.0, Shape::Picture(48.0, 32.0), false);
        assert_eq!(p.contents.h, 32.0);
        let p = parts(pane, 2, 100.0, Shape::Picture(100.0, 900.0), false);
        assert_eq!(p.contents.h, 400.0);
        let p = parts(pane, 2, 100.0, Shape::Text, false);
        assert_eq!(p.name.y, 114.0);
        assert!(p.contents.y > p.frame.y && p.frame.y > p.facts.y + p.facts.h);
        assert_eq!(p.frame.y + p.frame.h, 788.0);
    }

    #[test]
    fn scrolling_stays_between_the_ends() {
        let mut s = Scroller::default();
        let bar = rect(0.0, 100.0, 8.0, 200.0);
        s.set_room(150.0, 200.0);
        s.glide_by(50.0);
        assert!(!s.moving() && s.thumb(bar).is_none());
        s.set_room(1000.0, 200.0);
        s.glide_by(5000.0);
        while s.moving() {
            s.tick(1.0 / 60.0);
        }
        assert_eq!(s.at, 800.0);
        let thumb = s.thumb(bar).unwrap();
        assert!((thumb.y + thumb.h - 300.0).abs() < 0.01 && thumb.h == 40.0);
        s.drag(bar, 80.0);
        assert!((s.at - 400.0).abs() < 0.01);
        s.set_room(300.0, 200.0);
        assert_eq!(s.at, 100.0);
    }

    #[test]
    fn pages_keep_their_place_when_others_change() {
        let mut p = Pages::new(10, 1.5);
        assert_eq!(p.set_width(100.0, 0.0), 0.0);
        assert_eq!(p.height(), 10.0 * 158.0 - 8.0);
        assert_eq!(p.visible(0.0, 150.0), 0..1);
        assert_eq!(p.visible(150.0, 300.0), 0..3);
        assert_eq!(p.visible(1e9, 300.0), 9..10);
        // At the top of page 4, when those before turn out to be half as high.
        let top = p.place_of(4).0;
        let moved = p.learn(0, &[0.75; 4], top);
        assert_eq!(p.place_of(4).0, top + moved);
        assert_eq!(moved, -4.0 * 75.0);
        // Something that does not fit is no reason to panic.
        assert_eq!(p.learn(8, &[1.0; 5], 0.0), 0.0);
        assert_eq!(p.learn(usize::MAX, &[1.0; 5], 0.0), 0.0);
        let none = Pages::new(0, f32::NAN);
        assert_eq!((none.visible(0.0, 100.0), none.height()), (0..0, 0.0));
        assert_eq!(Pages::new(usize::MAX, f32::NAN).len(), MOST_PAGES);
    }
}
