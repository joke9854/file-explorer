//! What is drawn around changing files: the field for a new name, and messages.

use super::*;

/// A line of the title of a question.
const HEADING_LINE: f32 = 24.0;

/// A question with two buttons: the one that changes nothing first.
pub struct QuestionScene<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub buttons: [&'a str; 2],
    /// Whether Enter is for the second one.
    pub chosen: bool,
}

/// A new name being typed for an item.
pub struct RenameScene<'a> {
    pub i: usize,
    pub field: &'a Field,
    pub caret: bool,
    pub problem: Option<&'a str>,
}

/// Where the field for a name was drawn the last time, for the mouse and the caret.
pub struct NameField {
    space: Rect,
    rows: Vec<Row>,
}

struct Row {
    y: f32,
    /// Every place in it where the caret can be: the position in the text, and where that is.
    stops: Vec<(usize, f32)>,
}

impl Row {
    fn nearest(&self, x: f32) -> usize {
        let near = |s: &&(usize, f32)| (s.1 - x).abs();
        let nearest = self.stops.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        nearest.map_or(0, |s| s.0)
    }

    fn x_of(&self, at: usize) -> f32 {
        let after = self.stops.partition_point(|s| s.0 <= at);
        self.stops[after.max(1) - 1].1
    }
}

impl NameField {
    /// The line the caret is in at a position. Between two lines it is in the later one.
    fn row_of(&self, at: usize) -> usize {
        let after = self.rows.partition_point(|r| r.stops[0].0 <= at);
        after.max(1) - 1
    }
}

impl Renderer {
    /// The field over the name of an item.
    pub fn name_field(&mut self, pane: &PaneScene, scene: &RenameScene, tile: Rect) -> Result<()> {
        const PAD: f32 = 4.0;
        const LEAST: f32 = 116.0;
        let (area, grid) = (pane.area.items, &pane.view.grid);
        let (x, w) = if grid.list {
            let columns = frame::columns(grid.width, pane.chosen);
            let width = frame::list_name_width(&columns, grid).max(LEAST);
            (tile.x + frame::name_left(grid) - PAD, width + 2.0 * PAD)
        } else {
            let width = grid.text_width().max(LEAST) + 2.0 * PAD;
            (tile.x + (tile.w - width) / 2.0, width)
        };
        let w = w.min(area.w);
        let x = self.snap(x.clamp(area.x, area.x + area.w - w));
        let name = scene.field.text();
        let clusters = self.measure(name)?;
        let lines = names::rows(name, &clusters, w - 2.0 * PAD - 1.0);
        let h = lines.len() as f32 * line_height() + 6.0;
        let y = if grid.list {
            // On the name, which stands a little higher with a folder below it.
            let up = if grid.below { 8.0 } else { 0.0 };
            tile.y + (tile.h - line_height() - 6.0) / 2.0 - up
        } else {
            tile.y + grid.text_top() - 3.0
        };
        let y = self.snap(y.min(area.y + area.h - h).max(area.y));
        let space = Rect { x, y, w, h };
        let t = self.theme;
        let line = if scene.problem.is_some() {
            t.bad
        } else {
            t.accent
        };
        self.round(space, 3.0, t.solid);
        self.round(space, 3.0, t.field);
        self.outline_round(space, 3.0, line);

        let mut rows = Vec::new();
        let mut each = clusters.iter();
        for (n, line) in lines.into_iter().enumerate() {
            let (mut at, mut width) = (line.start, 0.0);
            let mut stops = vec![(at, 0.0)];
            while at < line.end {
                let Some(c) = each.next() else { break };
                at += c.units as usize;
                width += c.width;
                stops.push((at, width));
            }
            let left = match grid.list {
                true => x + PAD,
                false => x + ((w - width) / 2.0).max(PAD),
            };
            stops.iter_mut().for_each(|s| s.1 += left);
            let y = y + 3.0 + n as f32 * line_height();
            rows.push((Row { y, stops }, line, width));
        }
        let marked = scene.field.selection();
        for (row, line, width) in &rows {
            let (from, to) = (marked.start.max(line.start), marked.end.min(line.end));
            let mark = (from < to).then(|| {
                let (from, to) = (row.x_of(from), row.x_of(to));
                Rect {
                    x: from,
                    y: row.y,
                    w: to - from,
                    h: line_height(),
                }
            });
            let layout = unsafe {
                self.write.CreateTextLayout(
                    &name[line.clone()],
                    &self.fonts.names,
                    width + 4.0,
                    line_height(),
                )?
            };
            unsafe { layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)? };
            self.markable(&layout, row.stops[0].1, row.y, mark);
        }
        let rows = rows.into_iter().map(|r| r.0).collect();
        let field = NameField { space, rows };
        if scene.caret {
            let row = &field.rows[field.row_of(scene.field.caret())];
            let line = Rect {
                x: self.snap(row.x_of(scene.field.caret())),
                y: row.y,
                w: 1.0,
                h: line_height(),
            };
            self.fill(line, t.text);
        }
        self.named = Some(field);
        Ok(())
    }

    /// Why a name is not possible, below its field, or above it where there is no room.
    pub fn name_problem(&mut self, scene: &Scene) -> Result<()> {
        let mut panes = scene.panes.iter();
        let problem = panes.find_map(|p| p.rename.as_ref()?.problem);
        let (Some(problem), Some(space)) = (problem, self.named.as_ref().map(|n| n.space)) else {
            return Ok(());
        };
        let middle = space.x + space.w / 2.0;
        self.boxed(scene, problem, self.theme.bad, |w, h| {
            let below = space.y + space.h + 4.0;
            let y = if below + h > scene.frame.height {
                space.y - h - 4.0
            } else {
                below
            };
            (middle - w / 2.0, y)
        })
    }

    /// A message in the corner at the bottom, with a button if there is something to do about it.
    pub fn notice(&mut self, scene: &Scene) -> Result<()> {
        const RIGHT: f32 = 14.0;
        const BOTTOM: f32 = 40.0;
        const LEFT: f32 = 14.0;
        const PAD: f32 = 9.0;
        const BUTTON: f32 = 28.0;
        let Some((text, button)) = scene.notice else {
            return Ok(());
        };
        let format = self.fonts.notice.clone();
        let button_w = button.map_or(0.0, |b| (self.text_width(b.0) + 24.0).ceil());
        let gap = if button.is_some() { 14.0 } else { 4.0 };
        let beside = LEFT + gap + button_w + 10.0;
        let most = (scene.frame.width - 2.0 * RIGHT).min(frame::NOTICE_WIDEST) - beside;
        let (layout, width, lines) = self.wrapped(text, &format, most)?;
        let words = lines as f32 * frame::notice_line();
        let (w, h) = (width + beside, words.max(BUTTON) + 2.0 * PAD);
        let r = Rect {
            x: self.snap(scene.frame.width - w - RIGHT),
            y: self.snap((scene.frame.height - h - BOTTOM).max(0.0)),
            w,
            h,
        };
        self.sheet(r, 8.0);
        let y = self.snap(r.y + (h - words) / 2.0);
        self.layout(&layout, r.x + LEFT, y, self.theme.text);
        let place = button.map(|(words, id)| {
            let place = Rect {
                x: r.x + w - 10.0 - button_w,
                y: r.y + (h - BUTTON) / 2.0,
                w: button_w,
                h: BUTTON,
            };
            let hot = scene.hover == Some(Hit::NoticeButton(id));
            self.word_button(words, place, hot, false);
            (place, id)
        });
        self.notice_places = Some((r, place));
        Ok(())
    }

    /// Darkens the window below a question. Returns its place.
    pub(super) fn veil(&self, scene: &Scene) -> Rect {
        let all = Rect {
            w: scene.frame.width,
            h: scene.frame.height,
            ..Rect::default()
        };
        if !self.unveiled {
            self.veiled(scene, 1.0);
        }
        all
    }

    /// Darkens the window as far as the question can be seen.
    pub(super) fn veiled(&self, scene: &Scene, seen: f32) {
        let all = Rect {
            w: scene.frame.width,
            h: scene.frame.height,
            ..Rect::default()
        };
        let dark = if self.theme.light { 27 } else { 53 };
        unsafe { self.brush.SetOpacity(seen) };
        self.fill(all, theme::veil(0, dark));
        unsafe { self.brush.SetOpacity(1.0) };
    }

    /// The part of a question with its buttons.
    pub(super) fn sheet_foot(&self, sheet: Rect, foot: Rect) {
        let t = self.theme;
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(foot), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        self.round(sheet, 8.0, t.side);
        self.fill(Rect { h: 1.0, ..foot }, t.line);
        unsafe { self.context.PopAxisAlignedClip() };
        self.outline_round(sheet, 8.0, t.menu_line);
    }

    /// A question in the middle, over the rest of the window, which is dark meanwhile.
    pub fn question(&mut self, scene: &Scene) -> Result<()> {
        const WIDEST: f32 = 460.0;
        const PAD: (f32, f32) = (22.0, 20.0);
        const BUTTON: f32 = 32.0;
        self.answers = None;
        let Some(question) = &scene.question else {
            return Ok(());
        };
        let t = self.theme;
        let all = self.veil(scene);
        let w = (all.w - 28.0).min(WIDEST);
        let most = w - 2.0 * PAD.0;
        let (heading, notice) = (self.fonts.heading.clone(), self.fonts.notice.clone());
        let (title, _, title_lines) = self.wrapped(question.title, &heading, most)?;
        let (text, _, text_lines) = self.wrapped(question.text, &notice, most)?;
        // The font for titles puts them in the middle of their room otherwise.
        unsafe { title.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)? };
        let title_h = title_lines as f32 * HEADING_LINE;
        let text_h = text_lines as f32 * frame::notice_line();
        let foot = BUTTON + 26.0;
        let h = PAD.1 + title_h + 14.0 + text_h + PAD.1 + foot;
        let r = Rect {
            x: self.snap((all.w - w) / 2.0),
            y: self.snap(((all.h - h) / 2.0).max(0.0)),
            w,
            h,
        };
        self.sheet(r, 8.0);
        let below = Rect {
            y: self.snap(r.y + h - foot),
            h: foot,
            ..r
        };
        self.sheet_foot(r, below);
        let (x, y) = (r.x + PAD.0, r.y + PAD.1);
        self.layout(&title, x, y, t.text);
        self.layout(&text, x, y + title_h + 14.0, t.dim);
        // The main one is at the left of the other, as in the model.
        let mut right = r.x + r.w - PAD.0;
        let places = question.buttons.map(|words| {
            let w = (self.text_width(words) + 28.0).ceil();
            right -= w;
            let place = Rect {
                x: right,
                y: below.y + 13.0,
                w,
                h: BUTTON,
            };
            right -= 8.0;
            place
        });
        for (n, words) in question.buttons.into_iter().enumerate() {
            let yes = n == 1;
            let hot = scene.hover == Some(Hit::Answer(yes));
            self.word_button(words, places[n], hot, yes);
            if question.chosen == yes {
                self.ring(places[n]);
            }
        }
        self.answers = Some(places);
        Ok(())
    }

    /// A text over as many lines as it needs: its width and the number of lines.
    fn wrapped(
        &mut self,
        text: &str,
        format: &IDWriteTextFormat,
        most: f32,
    ) -> Result<(IDWriteTextLayout, f32, usize)> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let clusters = self.measure_in(&units, format)?;
        // Every line of the text is wrapped for itself.
        let lines = units.split(|&c| c == b'\n' as u16).count();
        let mut widest = 0.0_f32;
        let mut line = 0.0;
        let mut at = 0;
        for c in &clusters {
            if units[at] == b'\n' as u16 {
                line = 0.0;
            }
            line += c.width;
            widest = widest.max(line);
            at += c.units as usize;
        }
        let width = (widest + 1.0).min(most.max(40.0)).ceil();
        let wrapped = names::wrap(&units, &clusters, width, usize::MAX, self.fonts.ellipsis);
        let layout = unsafe {
            // Slightly wider, for differences in letter spacing.
            let layout = self
                .write
                .CreateTextLayout(&wrapped.text, format, width + 4.0, 1e4)?;
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            layout
        };
        Ok((layout, width, wrapped.lines.max(lines)))
    }

    /// A text of any length in a box. `place` gets its size and says where it goes.
    fn boxed(
        &mut self,
        scene: &Scene,
        text: &str,
        rgb: u32,
        place: impl FnOnce(f32, f32) -> (f32, f32),
    ) -> Result<()> {
        const PAD: (f32, f32) = (8.0, 5.0);
        let most = (scene.frame.width - 2.0 * PAD.0 - 20.0).min(420.0);
        let format = self.fonts.names.clone();
        let (layout, width, lines) = self.wrapped(text, &format, most)?;
        let w = width + 2.0 * PAD.0;
        let h = lines as f32 * line_height() + 2.0 * PAD.1;
        let (x, y) = place(w, h);
        let r = Rect {
            x: self.snap(x.min(scene.frame.width - w - 4.0).max(4.0)),
            y: self.snap(y.max(0.0)),
            w,
            h,
        };
        self.sheet(r, 4.0);
        self.layout(&layout, r.x + PAD.0, r.y + PAD.1, rgb);
        Ok(())
    }

    /// What there is to see while files are held over the window: the folder that would get them, the
    /// panels with subfolders, and the words at the mouse if Windows does not show them.
    pub fn held(&mut self, scene: &Scene) -> Result<()> {
        let Some(held) = &scene.held else {
            return Ok(());
        };
        let t = self.theme;
        for panel in &held.panels {
            let place = panel.rows.place;
            self.sheet(place, 8.0);
            unsafe {
                let mode = D2D1_ANTIALIAS_MODE_ALIASED;
                let space = d2d(panel.rows.space());
                self.context.PushAxisAlignedClip(&space, mode);
            }
            for i in panel.rows.visible() {
                let mut r = panel.rows.row(i);
                r.y = self.snap(r.y);
                if panel.open == Some(i) {
                    self.round(r, 4.0, t.hover_menu);
                }
                let y = r.y + (r.h - SMALL_ICON) / 2.0;
                self.icon(None, &What::Folder, r.x + 8.0, y, SMALL_ICON);
                let text = Rect {
                    x: r.x + frame::PANEL_NAME,
                    w: r.w - frame::PANEL_NAME - frame::PANEL_END / 2.0,
                    ..r
                };
                let name = String::from_utf16_lossy(panel.names.name(i));
                self.text(&name, &self.fonts.cells, text, t.text);
            }
            unsafe { self.context.PopAxisAlignedClip() };
        }
        if let Some(target) = held.target {
            unsafe { self.brush.SetOpacity(0.16) };
            self.round(target, 5.0, t.accent);
            unsafe { self.brush.SetOpacity(1.0) };
            self.outline_round(target, 5.0, t.accent);
        }
        let Some((words, x, y)) = &held.words else {
            return Ok(());
        };
        self.boxed(scene, words, t.text, |w, h| {
            // Beside the picture of what is dragged.
            let x = x + 20.0;
            let y = (y + 26.0).min(scene.frame.height - h - 4.0);
            (x.min(scene.frame.width - w - 4.0), y)
        })
    }

    pub fn name_width(&self, name: &[u16]) -> f32 {
        self.text_width_in(&String::from_utf16_lossy(name), &self.fonts.cells)
    }

    /// The position in the name being typed that is nearest to the mouse. Outside of the field only
    /// when `anywhere` is true.
    pub fn rename_hit(&self, x: f32, y: f32, anywhere: bool) -> Option<usize> {
        let field = self.named.as_ref()?;
        if !anywhere && !field.space.contains(x, y) {
            return None;
        }
        let first = field.rows.first()?.y;
        let n = ((y - first) / line_height()).floor().max(0.0) as usize;
        Some(field.rows[n.min(field.rows.len() - 1)].nearest(x))
    }

    /// Where the caret comes to in the line above or below.
    pub fn rename_line(&self, at: usize, up: bool) -> usize {
        let Some(field) = &self.named else { return at };
        let n = field.row_of(at);
        let x = field.rows[n].x_of(at);
        let end = field.rows.last().and_then(|r| r.stops.last());
        match (up, n) {
            (true, 0) => 0,
            (true, n) => field.rows[n - 1].nearest(x),
            (false, n) if n + 1 < field.rows.len() => field.rows[n + 1].nearest(x),
            (false, _) => end.map_or(at, |s| s.0),
        }
    }
}
