//! What is drawn around changing files: the field for a new name, and messages.

use super::*;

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

const MARKED: u32 = 0x2F6EA3;

impl Renderer {
    /// The field over the name of an item.
    pub fn name_field(&mut self, pane: &PaneScene, scene: &RenameScene, tile: Rect) -> Result<()> {
        const PAD: f32 = 4.0;
        const LEAST: f32 = 116.0;
        let (area, grid) = (pane.area.items, &pane.view.grid);
        let (x, w) = if grid.list {
            let columns = frame::columns(true, grid.width, pane.widths, grid.below);
            let width = frame::list_name_width(&columns).max(LEAST);
            (
                tile.x + ICON_LEFT + SMALL_ICON + 8.0 - PAD,
                width + 2.0 * PAD,
            )
        } else {
            let width = grid.text_width().max(LEAST) + 2.0 * PAD;
            (tile.x + (tile.w - width) / 2.0, width)
        };
        let w = w.min(area.w);
        let x = self.snap(x.clamp(area.x, area.x + area.w - w));
        let name = scene.field.text();
        let clusters = self.measure(name)?;
        let lines = names::rows(name, &clusters, w - 2.0 * PAD - 1.0);
        let h = lines.len() as f32 * LINE_HEIGHT + 6.0;
        let y = if grid.list {
            tile.y + (ROW_HEIGHT - LINE_HEIGHT - 6.0) / 2.0
        } else {
            tile.y + grid.text_top() - 3.0
        };
        let y = self.snap(y.min(area.y + area.h - h).max(area.y));
        let space = Rect { x, y, w, h };
        self.fill(space, BOX);
        self.outline_square(space, ACCENT);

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
            let y = y + 3.0 + n as f32 * LINE_HEIGHT;
            rows.push((Row { y, stops }, line, width));
        }
        let marked = scene.field.selection();
        for (row, line, width) in &rows {
            let (from, to) = (marked.start.max(line.start), marked.end.min(line.end));
            if from < to {
                let (from, to) = (row.x_of(from), row.x_of(to));
                let mark = Rect {
                    x: from,
                    y: row.y,
                    w: to - from,
                    h: LINE_HEIGHT,
                };
                self.fill(mark, MARKED);
            }
            let layout = unsafe {
                self.write.CreateTextLayout(
                    &name[line.clone()],
                    &self.name_format,
                    width + 4.0,
                    LINE_HEIGHT,
                )?
            };
            unsafe { layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)? };
            self.layout(&layout, row.stops[0].1, row.y, TEXT);
        }
        let rows = rows.into_iter().map(|r| r.0).collect();
        let field = NameField { space, rows };
        if scene.caret {
            let row = &field.rows[field.row_of(scene.field.caret())];
            let line = Rect {
                x: self.snap(row.x_of(scene.field.caret())),
                y: row.y,
                w: 1.0,
                h: LINE_HEIGHT,
            };
            self.fill(line, TEXT);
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
        self.boxed(scene, problem, PROBLEM, false, |w, h| {
            let below = space.y + space.h + 4.0;
            let y = if below + h > scene.frame.height {
                space.y - h - 4.0
            } else {
                below
            };
            (middle - w / 2.0, y)
        })
    }

    /// A message at the bottom of the window.
    pub fn notice(&mut self, scene: &Scene) -> Result<()> {
        let Some(text) = scene.notice else {
            return Ok(());
        };
        let (width, height) = (scene.frame.width, scene.frame.height);
        self.boxed(scene, text, TEXT, true, |w, h| {
            ((width - w) / 2.0, height - h - frame::NOTICE_BELOW)
        })
    }

    /// A text of any length in a box. `place` gets its size and says where it goes.
    fn boxed(
        &mut self,
        scene: &Scene,
        text: &str,
        rgb: u32,
        large: bool,
        place: impl FnOnce(f32, f32) -> (f32, f32),
    ) -> Result<()> {
        let (format, line, pad, widest) = if large {
            let format = self.notice_format.clone();
            let widest = frame::NOTICE_WIDEST;
            (format, frame::NOTICE_LINE, frame::NOTICE_PAD, widest)
        } else {
            (self.name_format.clone(), LINE_HEIGHT, (10.0, 9.0), 520.0)
        };
        let units: Vec<u16> = text.encode_utf16().collect();
        let clusters = self.measure_in(&units, &format)?;
        let full: f32 = clusters.iter().map(|c| c.width).sum();
        let most = (scene.frame.width - 2.0 * pad.0 - 20.0).clamp(40.0, widest);
        let width = (full + 1.0).min(most);
        let wrapped = names::wrap(&units, &clusters, width, usize::MAX, self.ellipsis);
        let layout = unsafe {
            // Slightly wider, for differences in letter spacing.
            let layout = self
                .write
                .CreateTextLayout(&wrapped.text, &format, width + 4.0, 1e4)?;
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            layout
        };
        let w = width + 2.0 * pad.0;
        let h = wrapped.lines as f32 * line + 2.0 * pad.1;
        let (x, y) = place(w, h);
        let r = Rect {
            x: self.snap(x.min(scene.frame.width - w - 4.0).max(4.0)),
            y: self.snap(y.max(0.0)),
            w,
            h,
        };
        self.round(r, 5.0, TIP);
        self.outline(r, FAINT);
        self.layout(&layout, r.x + pad.0, r.y + pad.1, rgb);
        Ok(())
    }

    /// What there is to see while files are held over the window: the folder that would get them, the
    /// panels with subfolders, and the words at the mouse if Windows does not show them.
    pub fn held(&mut self, scene: &Scene) -> Result<()> {
        let Some(held) = &scene.held else {
            return Ok(());
        };
        for panel in &held.panels {
            let place = panel.rows.place;
            self.round(place, 5.0, TIP);
            self.outline(place, FAINT);
            unsafe {
                let mode = D2D1_ANTIALIAS_MODE_ALIASED;
                let space = d2d(panel.rows.space());
                self.context.PushAxisAlignedClip(&space, mode);
            }
            for i in panel.rows.visible() {
                let mut r = panel.rows.row(i);
                r.y = self.snap(r.y);
                if panel.open == Some(i) {
                    self.fill(r, HOVER_BAR);
                }
                let y = r.y + (r.h - SMALL_ICON) / 2.0;
                self.icon(None, &What::Folder, r.x + ICON_LEFT, y, SMALL_ICON);
                let text = Rect {
                    x: r.x + frame::PANEL_NAME,
                    w: r.w - frame::PANEL_NAME - frame::PANEL_END / 2.0,
                    ..r
                };
                let name = String::from_utf16_lossy(panel.names.name(i));
                self.text(&name, &self.cell_format, text, TEXT);
            }
            unsafe { self.context.PopAxisAlignedClip() };
        }
        if let Some(target) = held.target {
            unsafe { self.brush.SetOpacity(0.16) };
            self.round(target, 5.0, ACCENT);
            unsafe { self.brush.SetOpacity(1.0) };
            self.outline(target, ACCENT);
        }
        let Some((words, x, y)) = &held.words else {
            return Ok(());
        };
        self.boxed(scene, words, TEXT, false, |w, h| {
            // Beside the picture of what is dragged.
            let x = x + 20.0;
            let y = (y + 26.0).min(scene.frame.height - h - 4.0);
            (x.min(scene.frame.width - w - 4.0), y)
        })
    }

    pub fn name_width(&self, name: &[u16]) -> f32 {
        self.text_width_in(&String::from_utf16_lossy(name), &self.cell_format)
    }

    /// The position in the name being typed that is nearest to the mouse. Outside of the field only
    /// when `anywhere` is true.
    pub fn rename_hit(&self, x: f32, y: f32, anywhere: bool) -> Option<usize> {
        let field = self.named.as_ref()?;
        if !anywhere && !field.space.contains(x, y) {
            return None;
        }
        let first = field.rows.first()?.y;
        let n = ((y - first) / LINE_HEIGHT).floor().max(0.0) as usize;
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
