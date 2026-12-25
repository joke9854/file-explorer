//! Drawing the preview pane.

use std::collections::HashMap;
use std::ops::Range;

use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{Result, w};

use super::super::icons::{Picture, Want};
use super::super::preview::{Contents, Player, Subject};
use super::super::thumbs::{self, Stamp, Thumb};
use super::super::{shell, system};
use super::*;
use file_explorer::picture;
use file_explorer::preview::{Parts, clock};

/// The number of the "folder" that the larger thumbnails for the pane belong to.
pub const STILL: u64 = u64::MAX;
/// Their size. Windows has none between 256 and 768, and those of 1280 take too much memory.
const STILL_PIXELS: u32 = 768;
const CUT: &str = "Only the start of this file is shown.";

/// The parts of the preview pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InPreview {
    Contents,
    Scrollbar,
    Play,
    Seek,
    Sound,
    Volume,
    /// Its empty places, the name and the facts.
    Nothing,
}

pub struct PreviewScene<'a> {
    pub area: Rect,
    /// Whether the line at its left is used.
    pub hot_edge: bool,
    pub subject: Option<&'a Subject>,
    pub contents: &'a Contents,
    pub parts: Parts,
    pub scroll: f64,
    pub thumb: Option<Rect>,
    pub hover: Option<InPreview>,
    /// More is coming, soon or `late`.
    pub loading: bool,
    pub late: bool,
    pub volume: f32,
}

/// What is prepared for the pane.
#[derive(Default)]
pub struct Kept {
    /// The name, with the width it was divided for.
    name: Option<(Vec<u16>, f32, Name)>,
    /// For text, with the width of its letters.
    code: Option<(IDWriteTextFormat, f32)>,
    /// The rows on screen.
    rows: HashMap<usize, IDWriteTextLayout>,
    /// The pages near the screen, or the only picture, with their size in real pixels.
    pictures: HashMap<usize, (ID2D1Bitmap1, u32, u32)>,
}

impl Renderer {
    /// Call when the pane is about something else, or closes.
    pub fn forget_preview(&mut self) {
        self.preview.pictures.clear();
        self.preview.rows.clear();
    }

    pub fn forget_rows(&mut self) {
        self.preview.rows.clear();
    }

    /// Divides the name for this width, and says how many lines it takes.
    pub fn preview_name(&mut self, title: &[u16], width: f32) -> usize {
        let name = self.preview.name.take();
        let name = name.filter(|n| n.1 == width && n.0 == title);
        let name = name.or_else(|| {
            let name = self
                .name_layout(title, "", width.max(20.0), usize::MAX)
                .ok()?;
            unsafe {
                name.layout
                    .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)
                    .ok()?
            };
            Some((title.to_vec(), width, name))
        });
        self.preview.name = name;
        self.preview.name.as_ref().map_or(1, |n| n.2.lines)
    }

    /// The width of a letter in a text.
    pub fn code_width(&mut self) -> f32 {
        if self.preview.code.is_none() {
            self.preview.code = self.code_format().ok();
        }
        self.preview.code.as_ref().map_or(7.0, |c| c.1)
    }

    fn code_format(&self) -> Result<(IDWriteTextFormat, f32)> {
        unsafe {
            let format = self.write.CreateTextFormat(
                w!("Consolas"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                grid::TEXT_SIZE,
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, LINE_HEIGHT, 12.0)?;
            // Measured over many letters, because of rounding.
            let width = self.text_width_in(&"0".repeat(100), &format) / 100.0;
            format.SetIncrementalTabStop(width * file_explorer::text::TAB as f32)?;
            Ok((format, width.max(1.0)))
        }
    }

    fn code_row(&self, row: &[u16]) -> Result<IDWriteTextLayout> {
        let (format, _) = self
            .preview
            .code
            .as_ref()
            .ok_or(windows::core::Error::empty())?;
        unsafe { self.write.CreateTextLayout(row, format, 1e5, LINE_HEIGHT) }
    }

    /// The place in a row of text that is nearest to `x`.
    pub fn code_hit(&self, row: &[u16], x: f32) -> usize {
        let stops = self
            .code_row(row)
            .and_then(|l| self.edit_stops(&l, row.len()))
            .unwrap_or_default();
        let near = |s: &(usize, f32)| (s.1 - x).abs();
        let nearest = stops.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        nearest.map_or(0, |s| s.0)
    }

    pub fn keep_pages(&mut self, near: &Range<usize>) {
        self.preview.pictures.retain(|n, _| near.contains(n));
    }

    pub fn has_pages(&self) -> bool {
        !self.preview.pictures.is_empty()
    }

    /// Takes a page, the picture itself, or the next frame of a video.
    pub fn add_preview(&mut self, n: usize, new: &Picture) -> Result<()> {
        if let Some((bitmap, w, h)) = self.preview.pictures.get(&n)
            && (*w, *h) == (new.width, new.height)
        {
            let start = new.pixels.as_ptr().cast();
            return unsafe { bitmap.CopyFromMemory(None, start, new.width * 4) };
        }
        if let Some(bitmap) = self.bitmap(Some(new))? {
            let picture = (bitmap, new.width, new.height);
            self.preview.pictures.insert(n, picture);
        }
        Ok(())
    }

    pub(super) fn preview(&mut self, scene: &Scene) -> Result<()> {
        let Some(pane) = &scene.preview else {
            return Ok(());
        };
        if let Some(space) = scene.frame.preview_edge() {
            self.edge(space, pane.hot_edge);
        }
        self.fill(pane.area, self.theme.pane);
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(pane.area), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let result = match pane.subject {
            Some(subject) => self.preview_of(pane, subject),
            None => {
                self.nothing_selected(pane.area);
                Ok(())
            }
        };
        unsafe { self.context.PopAxisAlignedClip() };
        result
    }

    fn nothing_selected(&self, area: Rect) {
        let w = self.text_width(NOTHING_SELECTED).min(area.w);
        let r = Rect {
            x: area.x + (area.w - w) / 2.0,
            y: area.y + 40.0,
            w: w + 2.0,
            h: 30.0,
        };
        self.text(NOTHING_SELECTED, &self.ui_format, r, self.theme.faint);
    }

    fn preview_of(&mut self, pane: &PreviewScene, subject: &Subject) -> Result<()> {
        let parts = pane.parts;
        if let Some((_, _, name)) = &self.preview.name {
            let (x, y) = (self.snap(parts.name.x), self.snap(parts.name.y));
            self.layout(&name.layout, x, y, self.theme.text);
        }
        for (n, text) in self.known(pane, subject).iter().enumerate() {
            let line = Rect {
                y: self.snap(parts.facts.y + n as f32 * LINE_HEIGHT),
                h: LINE_HEIGHT,
                ..parts.facts
            };
            self.text(text, &self.cell_format, line, self.theme.dim);
        }
        let room = parts.contents;
        if room.h > 0.0 {
            unsafe {
                self.context
                    .PushAxisAlignedClip(&d2d(room), D2D1_ANTIALIAS_MODE_ALIASED);
            }
            let result = self.contents(pane, subject);
            unsafe { self.context.PopAxisAlignedClip() };
            result?;
        }
        if let Some(thumb) = pane.thumb {
            let hot = pane.hover == Some(InPreview::Scrollbar);
            self.round(
                thumb,
                thumb.w / 2.0,
                if hot {
                    self.theme.dim
                } else {
                    self.theme.faint
                },
            );
        }
        if let Contents::Player(player) = pane.contents
            && parts.button.h > 0.0
        {
            self.player(pane, player);
        }
        Ok(())
    }

    /// The lines below the name: the type, how large it is, and when it was changed.
    fn known(&mut self, pane: &PreviewScene, subject: &Subject) -> [String; 3] {
        let facts = &subject.facts;
        let drive = matches!(facts.kind, Kind::Drive | Kind::Computer);
        let ext = facts
            .kind
            .is_file()
            .then(|| folded_extension(&subject.title));
        let kind = match shell::known_type(ext.as_deref()) {
            _ if drive => String::new(),
            Some(name) => String::from_utf16_lossy(&name),
            None => {
                self.want(Want::TypeName(ext));
                String::new()
            }
        };
        let mut large = Vec::new();
        if facts.kind.is_file() && facts.modified != 0 {
            large.push(format::bytes(facts.size));
        }
        let mut picture = |size: (u32, u32)| {
            if size.0 > 0 {
                large.push(format!("{} × {}", size.0, size.1));
            }
        };
        match pane.contents {
            Contents::Picture(full) => picture(*full),
            Contents::Player(player) => {
                picture(player.size);
                if player.seconds > 0.0 {
                    large.push(clock(player.seconds));
                }
            }
            Contents::Document(doc) => large.push(match doc.pages.len() {
                1 => "1 page".into(),
                n => format!("{} pages", format::grouped(n)),
            }),
            _ => {}
        }
        if drive {
            return [subject.free.clone(), String::new(), String::new()];
        }
        let large = large.join("  ·  ");
        let date = system::date(facts.modified);
        match large.is_empty() {
            true => [kind, date, String::new()],
            false => [kind, large, date],
        }
    }

    fn want(&mut self, want: Want) {
        if !self.wants.contains(&want) {
            self.wants.push(want);
        }
    }

    fn contents(&mut self, pane: &PreviewScene, subject: &Subject) -> Result<()> {
        let room = pane.parts.contents;
        match pane.contents {
            Contents::Nothing => self.still(pane, subject, (0, 0)),
            Contents::Plain(why) => {
                let below = self.still(pane, subject, (0, 0));
                if let (Some(y), Some(why)) = (below, why) {
                    let r = Rect {
                        y: y + 12.0,
                        h: (room.y + room.h - y - 12.0).max(0.0),
                        ..room
                    };
                    self.text(why, &self.hint_format, r, self.theme.dim);
                }
                None
            }
            Contents::Picture(full) => {
                if !self.final_picture(pane, *full) {
                    self.still(pane, subject, *full);
                }
                None
            }
            Contents::Player(player) => {
                if !self.final_picture(pane, player.size) {
                    self.still(pane, subject, player.size);
                }
                None
            }
            Contents::Text(page) => {
                self.rows(pane, page)?;
                None
            }
            Contents::Document(doc) => {
                self.pages(pane, &doc.pages);
                None
            }
        };
        Ok(())
    }

    /// Draws a picture of so many pixels as large as it is, or as fits. Returns where it ends.
    fn place(&self, bitmap: &ID2D1Bitmap1, has: (u32, u32), full: (u32, u32), room: Rect) -> f32 {
        let scale = self.dpi / 96.0;
        let px = |v: f32| (v * scale).floor().max(1.0) as u32;
        let (w, h) = picture::fit_box(full.0, full.1, (px(room.w), px(room.h)));
        let r = Rect {
            x: self.snap(room.x + (room.w - w as f32 / scale) / 2.0),
            y: self.snap(room.y),
            w: w as f32 / scale,
            h: h as f32 / scale,
        };
        let how = if (w, h) == has {
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR
        } else {
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
        };
        unsafe {
            self.context
                .DrawBitmap(bitmap, Some(&d2d(r)), 1.0, how, None, None);
        }
        r.y + r.h
    }

    /// Draws the picture itself, or the last frame of the video, if it is there.
    fn final_picture(&self, pane: &PreviewScene, full: (u32, u32)) -> bool {
        let Some((bitmap, w, h)) = self.preview.pictures.get(&0) else {
            return false;
        };
        let full = if full.0 == 0 { (*w, *h) } else { full };
        self.place(bitmap, (*w, *h), full, pane.parts.contents);
        true
    }

    /// Draws a thumbnail or the icon, and returns where it ends. Of what is still loading, only a
    /// thumbnail that is there already, until that takes long.
    fn still(&mut self, pane: &PreviewScene, subject: &Subject, full: (u32, u32)) -> Option<f32> {
        let room = pane.parts.contents;
        let waiting = matches!(pane.contents, Contents::Nothing | Contents::Picture(_));
        let mut found = None;
        if subject.facts.kind.is_file() {
            let asked = matches!(pane.contents, Contents::Plain(_)) && !pane.loading;
            if asked || matches!(pane.contents, Contents::Player(_)) {
                self.want_still(subject);
            }
            let large = Thumb {
                folder: STILL,
                name: listing::wide(subject.path.as_os_str()),
            };
            let mut ready = |thumb: &Thumb| {
                let ready = self.thumbs.get(thumb)?;
                let (bitmap, w, h) = ready.picture.clone()?;
                // Whatever fills all it could have is probably larger.
                Some((
                    bitmap,
                    (w, h),
                    w >= ready.stamp.room.0 || h >= ready.stamp.room.1,
                ))
            };
            found = ready(&large).or_else(|| ready(&subject.thumb));
        }
        if let Some((bitmap, has, larger)) = found {
            let full = match full {
                (0, _) if larger => (has.0 * 100, has.1 * 100),
                (0, _) => has,
                full => full,
            };
            return Some(self.place(&bitmap, has, full, room));
        }
        if waiting && !pane.late {
            return None;
        }
        let size = frame::PREVIEW_ICON.min(room.w).min(room.h);
        let mut what = subject.what.clone();
        if let Some(own) = &subject.own
            && let Some(Some(_)) = self.find_icon(None, own, size)
        {
            what = own.clone();
        }
        let (x, y) = (room.x + (room.w - size) / 2.0, room.y + 8.0);
        self.icon(Some(&subject.place), &what, x, y, size);
        Some(y + size)
    }

    /// Asks Windows for a larger thumbnail than those of the items.
    fn want_still(&mut self, subject: &Subject) {
        let ext = folded_extension(&subject.title);
        if ext.is_empty() || matches!(subject.what, What::Own(..)) || subject.own.is_some() {
            return;
        }
        match thumbs::known_type(&ext) {
            Some(true) => {}
            Some(false) => return,
            None => return self.want(Want::HasThumbs(ext)),
        }
        let thumb = Thumb {
            folder: STILL,
            name: listing::wide(subject.path.as_os_str()),
        };
        let stamp = Stamp {
            modified: subject.facts.modified,
            size: subject.facts.size,
            room: (STILL_PIXELS, STILL_PIXELS),
        };
        if self.thumbs.get(&thumb).is_none_or(|t| t.stamp != stamp) {
            self.want(Want::Thumb(thumb, stamp, subject.path.clone()));
        }
    }

    fn rows(&mut self, pane: &PreviewScene, page: &file_explorer::text::Page) -> Result<()> {
        let room = pane.parts.contents;
        let scale = self.dpi as f64 / 96.0;
        let scroll = (pane.scroll * scale).round() / scale;
        let first = (scroll / LINE_HEIGHT as f64) as usize;
        let last = ((scroll + room.h as f64) / LINE_HEIGHT as f64) as usize + 1;
        let seen = first..last.min(page.rows());
        self.preview.rows.retain(|n, _| seen.contains(n));
        self.code_width();
        let mark = page.mark();
        for n in seen {
            if !self.preview.rows.contains_key(&n) {
                let row = self.code_row(page.row(n))?;
                self.preview.rows.insert(n, row);
            }
            let Some(row) = self.preview.rows.get(&n) else {
                continue;
            };
            let y = room.y + (n as f64 * LINE_HEIGHT as f64 - scroll) as f32;
            let units = page.row_range(n);
            if let Some(mark) = &mark
                && mark.start <= units.end
                && mark.end > units.start
            {
                let stops = self.edit_stops(row, units.len())?;
                let x_of = |at: usize| {
                    let at = at.clamp(units.start, units.end) - units.start;
                    let after = stops.partition_point(|s| s.0 <= at);
                    stops[after - 1].1
                };
                let (from, to) = (x_of(mark.start), x_of(mark.end));
                // The end of the line is marked too.
                let beyond = if mark.end > units.end { 5.0 } else { 0.0 };
                let r = Rect {
                    x: room.x + from,
                    y,
                    w: to - from + beyond,
                    h: LINE_HEIGHT,
                };
                self.fill(r, self.marked());
            }
            self.layout(row, room.x, y, self.theme.text);
        }
        if page.cut {
            let y = (page.rows() as f64 + 0.5) * LINE_HEIGHT as f64 - scroll;
            if y < room.h as f64 {
                let r = Rect {
                    y: room.y + y as f32,
                    h: LINE_HEIGHT,
                    ..room
                };
                self.text(CUT, &self.cell_format, r, self.theme.dim);
            }
        }
        Ok(())
    }

    fn pages(&mut self, pane: &PreviewScene, pages: &file_explorer::preview::Pages) {
        let room = pane.parts.contents;
        for n in pages.visible(pane.scroll, room.h) {
            let (top, h) = pages.place_of(n);
            let r = Rect {
                x: self.snap(room.x),
                y: self.snap(room.y + (top - pane.scroll) as f32),
                w: room.w,
                h,
            };
            match self.preview.pictures.get(&n) {
                Some((bitmap, w, h)) => {
                    let scale = self.dpi / 96.0;
                    let real = Rect {
                        w: *w as f32 / scale,
                        h: *h as f32 / scale,
                        ..r
                    };
                    // Exactly its own pixels, unless it was made for another width.
                    let exact = (real.w - r.w).abs() * scale < 1.5;
                    let (r, how) = if exact {
                        (real, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR)
                    } else {
                        (r, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC)
                    };
                    unsafe {
                        self.context
                            .DrawBitmap(bitmap, Some(&d2d(r)), 1.0, how, None, None);
                    }
                }
                // Paper is white, so the page does not flash when it comes.
                None => self.fill(r, 0xFFFFFF),
            }
        }
    }

    /// The button, the time and the two bars below a video or sound.
    fn player(&self, pane: &PreviewScene, player: &Player) {
        let parts = &pane.parts;
        let back = |on: InPreview, r: Rect| {
            if pane.hover == Some(on) {
                self.round(r, 5.0, self.theme.hover);
            }
            (r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        let (x, y) = back(InPreview::Play, parts.button);
        if player.playing {
            for dx in [-5.0, 1.5] {
                let r = Rect {
                    x: x + dx,
                    y: y - 6.0,
                    w: 3.5,
                    h: 12.0,
                };
                self.fill(r, self.theme.text);
            }
        } else {
            self.triangle(x, y);
        }
        let bar = |r: Rect, part: f32, hot: bool| {
            if r.w < 10.0 {
                return;
            }
            let line = Rect {
                y: r.y + r.h / 2.0 - 2.0,
                h: 4.0,
                ..r
            };
            self.round(line, 2.0, self.theme.faint);
            let part = part.clamp(0.0, 1.0);
            let done = Rect {
                w: line.w * part,
                ..line
            };
            self.round(done, 2.0, self.theme.accent);
            if hot {
                let knob = Rect {
                    x: line.x + line.w * part - 5.0,
                    y: line.y - 3.0,
                    w: 10.0,
                    h: 10.0,
                };
                self.round(knob, 5.0, self.theme.text);
            }
        };
        let part = if player.seconds > 0.0 {
            (player.at / player.seconds) as f32
        } else {
            0.0
        };
        bar(parts.seek, part, pane.hover == Some(InPreview::Seek));
        let time = if player.seconds > 0.0 {
            format!("{} / {}", clock(player.at), clock(player.seconds))
        } else {
            clock(player.at)
        };
        let w = self.text_width_in(&time, &self.cell_format) + 1.0;
        let place = Rect {
            x: parts.time.x + (parts.time.w - w).max(0.0) / 2.0,
            w: w.min(parts.time.w),
            ..parts.time
        };
        self.text(&time, &self.cell_format, place, self.theme.dim);
        let (x, y) = back(InPreview::Sound, parts.sound);
        let box_ = [
            (x - 7.0, y - 2.5),
            (x - 4.0, y - 2.5),
            (x, y - 6.0),
            (x, y + 6.0),
            (x - 4.0, y + 2.5),
            (x - 7.0, y + 2.5),
            (x - 7.0, y - 2.5),
        ];
        self.stroke(&box_, self.theme.text, 1.3);
        if pane.volume > 0.0 {
            self.stroke(
                &[(x + 3.0, y - 3.0), (x + 4.5, y), (x + 3.0, y + 3.0)],
                self.theme.text,
                1.3,
            );
        } else {
            self.stroke(
                &[(x + 3.0, y - 2.5), (x + 8.0, y + 2.5)],
                self.theme.text,
                1.3,
            );
            self.stroke(
                &[(x + 3.0, y + 2.5), (x + 8.0, y - 2.5)],
                self.theme.text,
                1.3,
            );
        }
        bar(
            parts.volume,
            pane.volume,
            pane.hover == Some(InPreview::Volume),
        );
    }

    fn triangle(&self, x: f32, y: f32) {
        // Lines close to each other, since it is only a few pixels large.
        for n in 0..11 {
            let half = 6.0 - n as f32 * 0.55;
            let x = x - 4.0 + n as f32;
            self.stroke(&[(x, y - half), (x, y + half)], self.theme.text, 1.2);
        }
    }
}

const NOTHING_SELECTED: &str = "Nothing is selected.";
