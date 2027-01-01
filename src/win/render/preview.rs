//! Drawing the preview pane.

use std::collections::HashMap;
use std::ops::Range;

use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{Result, w};

use super::super::icons::{Picture, Want};
use super::super::preview::{Contents, Player, Several, Subject};
use super::super::thumbs::{self, Stamp, Thumb, Use};
use super::super::weights::Told;
use super::super::{shell, system};
use super::chrome::RING_ROOM;
use super::*;
use file_explorer::format;
use file_explorer::picture;
use file_explorer::preview::{self, Parts, Shape, clock};
use file_explorer::weigh::FEW;
use file_explorer::words;

/// The size of the larger thumbnails for the pane. Windows has none between 256 and 768, and those of 1280 take too much memory.
const FACT_GAP: f32 = 5.0;
/// A value over more lines than this is cut.
const FACT_LINES: usize = 3;
/// Between the rows of what takes the most space.
const LARGEST_GAP: f32 = 7.0;
const BAR: f32 = 3.0;
/// For the arrow in the button below them, and how much higher than its words it is.
const MORE_ARROW: f32 = 18.0;
const MORE_HIGHER: f32 = 10.0;
const STILL_PIXELS: u32 = 768;
/// Of the corners of pictures and frames of videos.
const ROUNDING: f32 = 8.0;

/// The parts of the preview pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InPreview {
    Contents,
    Scrollbar,
    Play,
    Seek,
    Sound,
    Volume,
    /// Shows more or less of what takes the most space.
    More,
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

/// A thumbnail with its size, and that of the picture it may be of.
type Still = (ID2D1Bitmap1, (u32, u32), (u32, u32));
/// What it is and its value. Without the first, the value belongs to the one before.
type Fact = (&'static str, String);

/// What is prepared for the pane.
#[derive(Default)]
pub struct Kept {
    /// The name, with the width it was divided for.
    name: Option<(Vec<u16>, f32, Name)>,
    /// What is known about the file, with the width that the lines are divided for.
    /// How wide the words before them are.
    label: f32,
    facts: Vec<(Fact, f32, Name)>,
    /// The largest things in a folder.
    largest: Vec<Large>,
    /// What the button below them says, and whether all of them are shown.
    more: Option<(&'static str, bool)>,
    /// For text, with the width of its letters.
    code: Option<(IDWriteTextFormat, f32)>,
    /// The rows on screen.
    rows: HashMap<usize, IDWriteTextLayout>,
    /// The pages near the screen, or the only picture, with their size in real pixels.
    pictures: HashMap<usize, (ID2D1Bitmap1, u32, u32)>,
}

/// One of the largest things in a folder.
struct Large {
    name: Vec<u16>,
    /// The width that the name is divided for.
    room: f32,
    text: Name,
    bytes: String,
    wide: f32,
    /// How long its bar is.
    part: Option<f32>,
    /// Below the start of the list.
    y: f32,
}

impl Kept {
    /// Forgets everything that depends on the size of letters.
    pub fn forget_text(&mut self) {
        (self.name, self.code) = (None, None);
        self.facts.clear();
        self.largest.clear();
        self.rows.clear();
    }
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

    /// Prepares the name and the facts for this width. Says how many lines the name takes, and how high the facts are.
    pub fn describe(&mut self, subject: &Subject, contents: &Contents, width: f32) -> (usize, f32) {
        let title: Cow<[u16]> = match &subject.several {
            Some(several) => several.title().encode_utf16().collect(),
            None => Cow::Borrowed(&subject.title),
        };
        let name = self.preview.name.take();
        let name = name.filter(|n| n.1 == width && n.0 == *title);
        self.preview.name = name.or_else(|| {
            let name = self
                .wrapped_in(&title, width, 12, &self.fonts.strong[2].clone())
                .ok()?;
            Some((title.into_owned(), width, name))
        });
        let mut old = std::mem::take(&mut self.preview.facts);
        let known = self.known(contents, subject);
        let labels = known
            .iter()
            .map(|f| self.text_width_in(f.0, &self.fonts.cells));
        let widest = labels.fold(0.0, f32::max).ceil() + preview::LABEL_GAP;
        // Not more than half of a narrow pane.
        self.preview.label = widest.max(preview::LABEL).min(width / 2.0);
        let room = (width - self.preview.label).max(40.0);
        let mut height = 0.0;
        for fact in known {
            let kept = old.iter().position(|f| f.0 == fact && f.1 == room);
            let new = match kept {
                Some(n) => Ok(old.swap_remove(n)),
                None => {
                    let text: Vec<u16> = fact.1.encode_utf16().collect();
                    let format = self.fonts.names.clone();
                    let made = self.wrapped_in(&text, room, FACT_LINES, &format);
                    made.map(|m| (fact, room, m))
                }
            };
            if let Ok(new) = new {
                height += new.2.lines as f32 * line_height() + FACT_GAP;
                self.preview.facts.push(new);
            }
        }
        let lines = self.preview.name.as_ref().map_or(1, |n| n.2.lines);
        (lines, (height - FACT_GAP).max(0.0))
    }

    fn wrapped_in(
        &mut self,
        text: &[u16],
        width: f32,
        lines: usize,
        format: &IDWriteTextFormat,
    ) -> Result<Name> {
        let clusters = self.measure_in(text, format)?;
        let wrapped = names::wrap(
            text,
            &clusters,
            width.max(20.0),
            lines,
            self.fonts.ellipsis * 1.2,
        );
        let layout = unsafe {
            let layout = self
                .write
                .CreateTextLayout(&wrapped.text, format, width + 4.0, 1e4)?;
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            if format == &self.fonts.strong[2] {
                let line = preview::TITLE_LINE;
                layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, 14.5)?;
            }
            layout
        };
        Ok(Name {
            layout,
            lines: wrapped.lines,
            shortened: wrapped.shortened,
            marks: Vec::new(),
        })
    }

    /// The shape of what there is to see, or nothing if that is not known yet.
    pub fn preview_shape(
        &self,
        subject: &Subject,
        contents: &Contents,
        late: bool,
    ) -> Option<Shape> {
        if subject.here {
            return Some(Shape::Nothing);
        }
        if subject.several.is_some() {
            return Some(Shape::Stack);
        }
        let scale = self.dpi / 96.0;
        let picture = |(w, h): (u32, u32)| Shape::Picture(w as f32 / scale, h as f32 / scale);
        let known = match contents {
            Contents::Text(_) => return Some(Shape::Text),
            Contents::Document(_) => return Some(Shape::Pages),
            Contents::Picture(full) => *full,
            Contents::Player(player) => player.size,
            _ => (0, 0),
        };
        if known.0 > 0 {
            return Some(picture(known));
        }
        if let Some((_, _, full)) = self.kept_still(subject) {
            return Some(picture(full));
        }
        let waiting = matches!(contents, Contents::Nothing | Contents::Picture(_));
        (!waiting || late).then_some(Shape::Icon)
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
                grid::text_size(),
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetLineSpacing(
                DWRITE_LINE_SPACING_METHOD_UNIFORM,
                line_height(),
                12.0 + grid::grown(),
            )?;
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
        unsafe { self.write.CreateTextLayout(row, format, 1e5, line_height()) }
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
        self.fill(pane.area, self.theme.pane);
        if let Some(space) = scene.frame.preview_edge() {
            self.edge(space, pane.hot_edge);
        }
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(pane.area), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let result = match pane.subject {
            Some(subject) => self.preview_of(pane, subject),
            None => Ok(()),
        };
        unsafe { self.context.PopAxisAlignedClip() };
        result
    }

    fn preview_of(&mut self, pane: &PreviewScene, subject: &Subject) -> Result<()> {
        let parts = pane.parts;
        if let Some((_, _, name)) = &self.preview.name {
            let (x, y) = (self.snap(parts.name.x), self.snap(parts.name.y));
            self.layout(&name.layout, x, y, self.theme.text);
        }
        let mut y = parts.facts.y;
        for ((label, _), _, value) in &self.preview.facts {
            let line = Rect {
                y: self.snap(y),
                w: self.preview.label - 8.0,
                h: line_height(),
                ..parts.facts
            };
            self.text(label, &self.fonts.cells, line, self.theme.dim);
            let mut x = self.snap(parts.facts.x + self.preview.label);
            let counting = subject.weight.as_ref().is_some_and(|w| w.ring);
            if counting && *label == words::common::SIZE.now() {
                self.turning(x, line.y + line_height() / 2.0);
                x += RING_ROOM;
            }
            self.layout(&value.layout, x, line.y, self.theme.text);
            y += value.lines as f32 * line_height() + FACT_GAP;
        }
        self.largest(pane);
        if let Contents::Plain(Some(why)) = &pane.contents {
            let y = parts.facts.y + parts.facts.h + 14.0;
            let r = Rect {
                y,
                h: (pane.area.y + pane.area.h - y).max(0.0),
                ..parts.facts
            };
            self.text(why, &self.fonts.hint, r, self.theme.dim);
        }
        if parts.frame.h > 0.0 {
            self.round(parts.frame, 4.0, self.theme.paper);
            self.outline_round(parts.frame, 4.0, self.theme.line);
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

    /// Prepares what takes the most space in a folder, all of it if `more`. Returns how high that is, and the size of the button for more or
    /// less of it.
    pub fn list_largest(
        &mut self,
        told: Option<&Told>,
        width: f32,
        more: bool,
    ) -> (f32, (f32, f32)) {
        let mut old = std::mem::take(&mut self.preview.largest);
        self.preview.more = None;
        let all = told.map_or(Vec::new(), |t| t.largest());
        if all.is_empty() {
            return (0.0, (0.0, 0.0));
        }
        let bars = told.is_some_and(|t| t.bars);
        let most = all[0].bytes.max(1) as f32;
        let few = if more { all.len() } else { FEW };
        let mut y = line_height() + LARGEST_GAP;
        for part in all.iter().take(few) {
            let bytes = format::bytes(part.bytes);
            let bytes = match part.counting {
                true => words::sizes::SO_FAR.with(bytes),
                false => bytes,
            };
            let wide = self.text_width_in(&bytes, &self.fonts.cells).ceil() + 1.0;
            // In steps, so that names are not divided again with every number.
            let room = (width - (wide / 16.0).ceil() * 16.0 - 8.0).max(40.0);
            let kept = old
                .iter()
                .position(|l| l.name == part.name && l.room == room);
            let text = match kept {
                Some(n) => old.swap_remove(n).text,
                None => {
                    let format = self.fonts.names.clone();
                    match self.wrapped_in(&part.name, room, FACT_LINES, &format) {
                        Ok(text) => text,
                        Err(_) => continue,
                    }
                }
            };
            let lines = text.lines as f32 * line_height();
            let part_of = bars.then(|| (part.bytes as f32 / most).max(0.01));
            self.preview.largest.push(Large {
                name: part.name.clone(),
                room,
                text,
                bytes,
                wide,
                part: part_of,
                y,
            });
            let bar = if bars { BAR + 3.0 } else { 0.0 };
            y += lines + bar + LARGEST_GAP;
        }
        if all.len() <= FEW {
            return (y, (0.0, 0.0));
        }
        let words = match more {
            true => words::sizes::LESS.now(),
            false => words::sizes::MORE.now(),
        };
        self.preview.more = Some((words, more));
        let wide = self.text_width_in(words, &self.fonts.cells).ceil() + MORE_ARROW;
        (y, (wide, line_height() + MORE_HIGHER))
    }

    /// What takes the most space in a folder, below what is known about it.
    fn largest(&mut self, pane: &PreviewScene) {
        let (parts, area) = (pane.parts, pane.area);
        let list = parts.largest;
        if list.h <= 0.0 {
            return;
        }
        let heading = Rect {
            y: self.snap(list.y),
            h: line_height(),
            ..list
        };
        let words = words::sizes::LARGEST.now();
        self.text(words, &self.fonts.cells, heading, self.theme.dim);
        for row in &self.preview.largest {
            let y = self.snap(list.y + row.y);
            let lines = row.text.lines as f32 * line_height();
            if y + lines + 8.0 < area.y || y > area.y + area.h {
                continue;
            }
            self.layout(&row.text.layout, self.snap(list.x), y, self.theme.text);
            let right = Rect {
                x: list.x + list.w - row.wide,
                y,
                w: row.wide,
                h: line_height(),
            };
            self.text(&row.bytes, &self.fonts.cells, right, self.theme.dim);
            if let Some(part) = row.part {
                let bar = Rect {
                    x: list.x,
                    y: self.snap(y + lines + 3.0),
                    w: list.w,
                    h: BAR,
                };
                self.round(bar, BAR / 2.0, self.theme.line2);
                let part = Rect {
                    w: bar.w * part,
                    ..bar
                };
                self.round(part, BAR / 2.0, self.theme.accent);
            }
        }
        let Some((words, open)) = self.preview.more else {
            return;
        };
        let r = parts.more;
        if pane.hover == Some(InPreview::More) {
            self.hovered(r, 5.0, 1.0, self.theme.text);
        }
        let line = Rect {
            x: r.x + preview::MORE_PAD,
            y: self.snap(r.y + (r.h - line_height()) / 2.0),
            w: r.w,
            h: line_height(),
        };
        self.text(words, &self.fonts.cells, line, self.theme.text);
        let arrow = if open { glyph::UP_SMALL } else { glyph::DOWN };
        let at = (r.x + r.w - preview::MORE_PAD - 4.0, r.y + r.h / 2.0);
        self.glyph(arrow, Size::Small, at, self.theme.dim);
    }

    /// The lines below the name.
    fn known(&mut self, contents: &Contents, subject: &Subject) -> Vec<Fact> {
        let facts = &subject.facts;
        let mut out: Vec<Fact> = Vec::new();
        if let Some(several) = &subject.several {
            if let Some(bytes) = several.bytes {
                out.push((words::common::SIZE.now(), format::bytes(bytes)));
            }
            for (ext, n) in &several.types {
                if let Some(name) = self.type_of(ext.clone()).filter(|n| !n.is_empty()) {
                    let label = if out.iter().any(|f| f.0 == words::preview::TYPES.now()) {
                        ""
                    } else {
                        words::preview::TYPES.now()
                    };
                    out.push((label, format!("{} × {name}", format::grouped(*n))));
                }
            }
            return out;
        }
        let drive = matches!(facts.kind, Kind::Drive | Kind::Computer);
        if !drive && !subject.here {
            let file = facts.kind.is_file();
            let ext = file.then(|| folded_extension(&subject.title));
            // Its line is there from the start, so that the others do not move when it comes.
            let name = self.type_of(ext);
            if name.as_ref().is_none_or(|n| !n.is_empty()) {
                out.push((words::common::TYPE.now(), name.unwrap_or_default()));
            }
        }
        if let Some(contains) = &subject.contains {
            out.push((words::controls::CONTAINS.now(), contains.clone()));
        }
        let bin = subject.place == Location::Bin;
        // Its line is there from the start too.
        if let Some(weight) = &subject.weight {
            out.push((words::common::SIZE.now(), weight.text.clone()));
        }
        if !subject.free.is_empty() {
            out.push((words::controls::FREE.now(), subject.free.clone()));
        }
        if (facts.kind.is_file() || bin) && facts.modified != 0 {
            out.push((words::common::SIZE.now(), format::bytes(facts.size)));
        }
        let mut size = |size: (u32, u32)| {
            if size.0 > 0 {
                out.push((
                    words::controls::DIMENSIONS.now(),
                    format!("{} × {}", size.0, size.1),
                ));
            }
        };
        match contents {
            Contents::Picture(full) => size(*full),
            Contents::Player(player) => {
                size(player.size);
                if player.seconds > 0.0 {
                    out.push((words::preview::DURATION.now(), clock(player.seconds)));
                }
                if let Some(codec) = player.mute {
                    let said = match codec {
                        Some(codec) => words::preview::MUTE_OF.with(codec.name()),
                        None => words::preview::MUTE.now().into(),
                    };
                    out.push((words::preview::SOUND.now(), said));
                }
            }
            Contents::Document(doc) => {
                let pages = match doc.pages.len() {
                    1 => words::preview::ONE_PAGE.now().into(),
                    n => words::preview::PAGES.with(format::grouped(n)),
                };
                out.push((words::preview::LENGTH.now(), pages));
            }
            _ => {}
        }
        if facts.modified != 0 {
            out.push((
                match bin {
                    true => words::bin::DELETED_ON.now(),
                    false => words::common::CHANGED.now(),
                },
                system::long_date(facts.modified),
            ));
        }
        if let Some(folder) = &subject.folder {
            out.push((
                match bin {
                    true => words::bin::WHERE.now(),
                    false => words::common::FOLDER.now(),
                },
                String::from_utf16_lossy(folder),
            ));
        }
        out
    }

    /// The name of a type. Windows tells it a moment later.
    fn type_of(&mut self, ext: Option<Vec<u16>>) -> Option<String> {
        let known = shell::known_type(ext.as_deref());
        if known.is_none() {
            self.want(Want::TypeName(ext));
        }
        known.map(|name| String::from_utf16_lossy(&name))
    }

    pub fn want(&mut self, want: Want) {
        if !self.wants.contains(&want) {
            self.wants.push(want);
        }
    }

    /// The first of several items, partly behind each other.
    fn stack(&mut self, room: Rect, subject: &Subject, several: &Several) {
        const WIDTH: f32 = 176.0;
        const HEIGHT: f32 = 142.0;
        const APART: f32 = 46.0;
        let last = several.stack.len().max(1) - 1;
        for (n, (what, own, thumb)) in several.stack.iter().enumerate().rev() {
            let less = 1.0 - n as f32 * 0.14;
            let x = room.x + room.w / 2.0 + (n as f32 - last as f32 / 2.0) * APART;
            let y = room.y + room.h / 2.0;
            let ready = self.thumbs.get(thumb).and_then(|t| t.picture.clone());
            if let Some((bitmap, w, h)) = ready {
                let part = (WIDTH / w as f32).min(HEIGHT / h as f32) * less;
                let (w, h) = (w as f32 * part, h as f32 * part);
                let r = Rect {
                    x: x - w / 2.0,
                    y: y - h / 2.0,
                    w,
                    h,
                };
                self.round(grown(r, 3.0), ROUNDING + 3.0, self.theme.pane);
                self.picture(&bitmap, r, false, ROUNDING, 1.0);
            } else {
                let size = 96.0 * less;
                let at = (x - size / 2.0, y - size / 2.0);
                let place = Some(&subject.place);
                let own = own.as_ref().filter(|own| {
                    let ready = self.find_icon(place, own, size);
                    ready.is_some_and(|r| r.is_some())
                });
                self.icon(place, own.unwrap_or(what), at.0, at.1, size);
            }
        }
    }

    fn contents(&mut self, pane: &PreviewScene, subject: &Subject) -> Result<()> {
        if let Some(several) = &subject.several {
            self.stack(pane.parts.contents, subject, several);
            return Ok(());
        }
        match pane.contents {
            Contents::Nothing => self.still(pane, subject, (0, 0)),
            Contents::Plain(_) => self.still(pane, subject, (0, 0)),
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
        let exact = how == D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
        self.picture(bitmap, r, exact, ROUNDING, 1.0);
        self.picture_edge(r, ROUNDING, false);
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
            found = self.kept_still(subject);
        }
        if let Some((bitmap, has, may)) = found {
            let full = if full.0 == 0 { may } else { full };
            return Some(self.place(&bitmap, has, full, room));
        }
        if waiting && !pane.late {
            return None;
        }
        let size = preview::ICON.min(room.w).min(room.h);
        let mut what = subject.what.clone();
        if let Some(own) = &subject.own
            && let Some(Some(_)) = self.find_icon(Some(&subject.place), own, size)
        {
            what = own.clone();
        }
        if what == What::Folder {
            let r = super::art::folder_at((room.x + room.w / 2.0, room.y + room.h / 2.0), size);
            self.preview_folder(
                listing::wide(subject.path.as_os_str()),
                subject.facts.modified,
                r,
            );
            return Some(r.y + r.h);
        }
        let (x, y) = (
            room.x + (room.w - size) / 2.0,
            room.y + (room.h - size) / 2.0,
        );
        self.icon(Some(&subject.place), &what, x, y, size);
        Some(y + size)
    }

    /// The best thumbnail there is, with its size and that of the picture it may be of.
    fn kept_still(&self, subject: &Subject) -> Option<Still> {
        if !subject.facts.kind.is_file() {
            return None;
        }
        let large = Thumb::new(&subject.path, Use::Still);
        let ready = |thumb: &Thumb| {
            let ready = self.thumbs.peek(thumb)?;
            let (bitmap, w, h) = ready.picture.clone()?;
            // Whatever fills all it could have is probably larger.
            let larger = w >= ready.stamp.room.0 || h >= ready.stamp.room.1;
            let full = if larger { (w * 100, h * 100) } else { (w, h) };
            Some((bitmap, (w, h), full))
        };
        ready(&large).or_else(|| ready(&subject.thumb))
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
        let thumb = Thumb::new(&subject.path, Use::Still);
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
        let first = (scroll / line_height() as f64) as usize;
        let last = ((scroll + room.h as f64) / line_height() as f64) as usize + 1;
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
            let y = room.y + (n as f64 * line_height() as f64 - scroll) as f32;
            let units = page.row_range(n);
            let mut marked = None;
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
                marked = Some(Rect {
                    x: room.x + from,
                    y,
                    w: to - from + beyond,
                    h: line_height(),
                });
            }
            self.markable(row, room.x, y, marked);
        }
        if page.cut {
            let y = (page.rows() as f64 + 0.5) * line_height() as f64 - scroll;
            if y < room.h as f64 {
                let r = Rect {
                    y: room.y + y as f32,
                    h: line_height(),
                    ..room
                };
                self.text(
                    words::preview::START_ONLY.now(),
                    &self.fonts.cells,
                    r,
                    self.theme.dim,
                );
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
                self.hovered(r, 5.0, 1.0, self.theme.text);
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
        let w = self.text_width_in(&time, &self.fonts.cells) + 1.0;
        let place = Rect {
            x: parts.time.x + (parts.time.w - w).max(0.0) / 2.0,
            w: w.min(parts.time.w),
            ..parts.time
        };
        self.text(&time, &self.fonts.cells, place, self.theme.dim);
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
        if pane.volume > 0.0 && player.mute.is_none() {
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
            if player.mute.is_some() {
                0.0
            } else {
                pane.volume
            },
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

fn grown(r: Rect, by: f32) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2.0 * by,
        h: r.h + 2.0 * by,
    }
}
