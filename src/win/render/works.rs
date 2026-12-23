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
        self.boxed(scene, problem, PROBLEM, |w, h| {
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
        self.boxed(scene, text, TEXT, |w, h| {
            ((width - w) / 2.0, height - h - 16.0)
        })
    }

    /// A text of any length in a box. `place` gets its size and says where it goes.
    fn boxed(
        &mut self,
        scene: &Scene,
        text: &str,
        rgb: u32,
        place: impl FnOnce(f32, f32) -> (f32, f32),
    ) -> Result<()> {
        const PAD: f32 = 10.0;
        const WIDEST: f32 = 520.0;
        let units: Vec<u16> = text.encode_utf16().collect();
        let full: f32 = self.measure(&units)?.iter().map(|c| c.width).sum();
        let most = (scene.frame.width - 4.0 * PAD).clamp(40.0, WIDEST);
        let text = self.name_layout(&units, "", (full + 1.0).min(most), usize::MAX)?;
        unsafe {
            text.layout
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?
        };
        let w = (full + 1.0).min(most) + 2.0 * PAD;
        let h = text.lines as f32 * LINE_HEIGHT + 2.0 * PAD - 2.0;
        let (x, y) = place(w, h);
        let r = Rect {
            x: self.snap(x.min(scene.frame.width - w - 4.0).max(4.0)),
            y: self.snap(y.max(0.0)),
            w,
            h,
        };
        self.round(r, 4.0, TIP);
        self.outline(r, FAINT);
        self.layout(&text.layout, r.x + PAD, r.y + PAD - 1.0, rgb);
        Ok(())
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
