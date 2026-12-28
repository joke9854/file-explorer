//! Drawing the windows with options for compressing and extracting (`src/form.rs`), over everything else.

use super::chrome::ROUND;
use super::*;
use file_explorer::form::{Focus, Form, Measure, Part, What};
use file_explorer::settings::Control;

/// For `Renderer::edit`, beside the path bar and the search.
const NAME: usize = 2;

pub struct FormScene<'a> {
    pub form: &'a Form,
    /// Whether the keys were used last, so that a line shows where they are.
    pub keys: bool,
    pub pressed: bool,
}

/// Where the name is typed: the field without what comes after the name.
fn typed(r: Rect, end: f32) -> Rect {
    Rect { w: r.w - end, ..r }
}

impl Renderer {
    /// Finds the places of everything, which depend on how wide the words are.
    pub fn arrange_form(&self, form: &mut Form, size: (f32, f32)) {
        let measure = Measure {
            title: &|s| self.text_width_in(s, &self.fonts.heading),
            bar: &|s| self.text_width_in(s, &self.fonts.bar),
            small: &|s| self.text_width_in(s, &self.fonts.cells),
        };
        form.arrange(size, &measure, &|v| self.snap(v));
    }

    /// The place in the name that is nearest to the mouse.
    pub fn form_field_hit(&self, r: Rect, field: &Field, x: f32) -> usize {
        self.edit_hit(NAME, r.x + EDIT_PAD, field, x)
    }

    pub fn form(&mut self, scene: &Scene) -> Result<()> {
        let Some(FormScene {
            form,
            keys,
            pressed,
        }) = scene.form
        else {
            return Ok(());
        };
        let t = self.theme;
        self.veil(scene);
        self.sheet(form.sheet, 8.0);
        for (text, r) in &form.heading {
            self.text(text, &self.fonts.heading, *r, t.text);
        }
        let hover = match scene.hover {
            Some(Hit::Form(part)) => Some(part),
            _ => None,
        };
        for (i, (line, p)) in form.lines.iter().zip(&form.placed).enumerate() {
            let hot = hover == Some(Part::Line(i));
            let here = form.focus == Focus::Line(i);
            let switch = matches!(line.control, Control::Switch(_));
            let rgb = match (line.usable, switch) {
                (false, _) => t.off,
                (_, true) => t.text,
                _ => t.dim,
            };
            self.text(&line.label, &self.fonts.bar, p.label, rgb);
            if line.what == What::Name {
                self.field(p.control, hot as u8 as f32, here);
                if let Some((field, end)) = &form.field {
                    let wide = self.text_width(end) + EDIT_PAD;
                    let r = typed(p.control, wide);
                    self.edit(r, field, here, form.caret, NAME)?;
                    let after = Rect {
                        x: r.x + r.w,
                        w: wide,
                        ..r
                    };
                    self.text(end, &self.fonts.bar, after, t.dim);
                }
            } else if line.usable {
                self.control(
                    &line.control,
                    p.control,
                    &[],
                    hot.then_some(0),
                    hot && pressed,
                );
            } else if let Control::Picker { words, on } = &line.control {
                self.outline_round(p.control, ROUND, t.line2);
                let r = Rect {
                    x: p.control.x + EDIT_PAD,
                    ..p.control
                };
                self.text(&words[*on], &self.fonts.bar, r, t.off);
            }
            if here && keys && line.what != What::Name && form.open.is_none() {
                let r = p.control;
                self.ring(Rect {
                    x: r.x - 3.0,
                    y: r.y - 3.0,
                    w: r.w + 6.0,
                    h: r.h + 6.0,
                });
            }
            let wrong = line.what == What::Name && form.problem.is_some();
            for (text, r) in &p.note {
                self.text(
                    text,
                    &self.fonts.cells,
                    *r,
                    if wrong { t.bad } else { t.dim },
                );
            }
        }
        self.sheet_foot(form.sheet, form.foot);
        for (n, words) in form.buttons.iter().enumerate() {
            let (yes, r) = (n == 0, form.answers[n]);
            let hot = hover == Some(Part::Button(yes));
            if yes && form.problem.is_some() {
                self.outline_round(r, ROUND, t.line2);
                let x = r.x + (r.w - self.text_width(words)) / 2.0;
                self.text(words, &self.fonts.bar, Rect { x, ..r }, t.off);
            } else {
                self.word_button(words, r, hot, yes);
            }
            if keys && form.focus == Focus::Button(yes) {
                self.ring(r);
            }
        }
        if let (Some((list, entries)), Focus::Line(i)) = (form.list(), form.focus)
            && let Control::Picker { words, on } = &form.lines[i].control
        {
            let marked = match hover {
                Some(Part::Entry(n)) if !keys => Some(n),
                _ => form.open,
            };
            self.choices(words, *on, marked, list, &entries);
        }
        Ok(())
    }
}
