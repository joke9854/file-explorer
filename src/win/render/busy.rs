//! Drawing the list of programs that have something in use (`src/holders.rs`), over everything else.

use super::*;
use file_explorer::holders::{Button, Holders, ICON, Measure, Part};

pub struct BusyScene<'a> {
    pub list: &'a Holders,
    /// The file of each program, whose icon it has.
    pub icons: Vec<Option<PathBuf>>,
    /// Whether the keys were used last, so that a line shows where they are.
    pub keys: bool,
}

impl Renderer {
    /// Finds the places of everything, which depend on how wide the words are.
    pub fn arrange_busy(&self, list: &mut Holders, size: (f32, f32)) {
        let measure = Measure {
            title: &|s| self.text_width_in(s, &self.fonts.heading),
            bar: &|s| self.text_width_in(s, &self.fonts.bar),
            small: &|s| self.text_width_in(s, &self.fonts.cells),
        };
        list.arrange(size, &measure, &|v| self.snap(v));
    }

    pub fn busy(&mut self, scene: &Scene) {
        let Some(BusyScene { list, icons, keys }) = &scene.busy else {
            return;
        };
        let t = self.theme;
        self.veil(scene);
        self.sheet(list.sheet, 8.0);
        for (text, r) in &list.heading {
            self.text(text, &self.fonts.heading, *r, t.text);
        }
        let hover = match scene.hover {
            Some(Hit::Busy(Part::Button(button))) => Some(button),
            _ => None,
        };
        for (n, p) in list.placed.iter().enumerate() {
            let i = list.top + n;
            let Some(row) = list.rows.get(i) else { break };
            let what = match icons.get(i).cloned().flatten() {
                Some(path) => What::Place(path),
                None => What::Type("exe".encode_utf16().collect()),
            };
            self.icon(None, &what, p.icon.x, p.icon.y, ICON);
            self.text(&row.name, &self.fonts.bar, p.name, t.text);
            self.text(&row.uses, &self.fonts.cells, p.uses, t.dim);
            self.text(&row.says, &self.fonts.cells, p.says, t.dim);
            for (r, words, button) in [
                (p.go, &list.words.go, Button::Go(i)),
                (p.end, &list.words.end, Button::End(i)),
            ] {
                let Some(r) = r else { continue };
                self.word_button(words, r, hover == Some(button), false);
                if *keys && list.focus == button {
                    self.ring(r);
                }
            }
        }
        if let Some(thumb) = list.thumb {
            self.scroll_thumb(thumb, 0.0);
        }
        for (text, r) in &list.said {
            self.text(text, &self.fonts.cells, *r, t.dim);
        }
        self.sheet_foot(list.sheet, list.foot);
        let (done, again) = (Button::Done, Button::Again);
        self.word_button(&list.words.done, list.done, hover == Some(done), true);
        if list.looking {
            self.outline_round(list.again, chrome::ROUND, t.line2);
            let r = list.again;
            let x = r.x + (r.w - self.text_width(&list.words.again)) / 2.0;
            let place = Rect { x, ..r };
            self.text(&list.words.again, &self.fonts.bar, place, t.off);
        } else {
            self.word_button(&list.words.again, list.again, hover == Some(again), false);
        }
        for (button, r) in [(done, list.done), (again, list.again)] {
            if *keys && list.focus == button {
                self.ring(r);
            }
        }
    }
}
