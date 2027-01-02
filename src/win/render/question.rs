//! Draws the window of a question.

use windows::Win32::Graphics::DirectWrite::*;
use windows::core::Result;

use super::{Renderer, color};
use crate::win::question::{Hit, Places, Question};
use file_explorer::grid::Rect;
use file_explorer::settings::{CROSS, TITLE};

const WIDE: f32 = 460.0;
const PAD: (f32, f32) = (22.0, 18.0);
const BUTTON: f32 = 32.0;
const FOOT: f32 = BUTTON + 26.0;
const NARROWEST_BUTTON: f32 = 88.0;

pub struct AskScene<'a> {
    pub question: &'a Question,
    pub places: &'a Places,
    /// The number of the button that Enter is for.
    pub chosen: usize,
    pub hover: Option<Hit>,
    pub focused: bool,
}

impl Renderer {
    /// A text with empty lines in it, and how high it is. A name that is wider than a line goes on in the next one.
    fn paragraphs(&self, text: &str, wide: f32) -> Result<(IDWriteTextLayout, f32)> {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = (self.write).CreateTextLayout(&units, &self.fonts.notice, wide, 1e4)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            let mut size = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut size)?;
            Ok((layout, size.height))
        }
    }

    /// Finds the places of everything, and how high the window is.
    pub fn arrange_question(&mut self, question: &Question) -> Result<Places> {
        let wide = |words: &str| (self.text_width(words) + 28.0).max(NARROWEST_BUTTON);
        let wide: Vec<f32> = question.buttons().iter().map(|b| wide(b).ceil()).collect();
        let row = wide.iter().sum::<f32>() + 8.0 * (wide.len() - 1) as f32;
        // A long title or many buttons make the window wider, as far as that goes.
        let title = self.text_width(&question.title) + 40.0 + CROSS + 12.0;
        let w = title.max(row + 2.0 * PAD.0).clamp(WIDE, 1.4 * WIDE).ceil();
        let (_, text_h) = self.paragraphs(&question.text, w - 2.0 * PAD.0)?;
        let h = TITLE + PAD.1 + text_h.ceil() + PAD.1 + FOOT;
        let mut left = w - PAD.0 - row;
        let buttons = wide.into_iter().map(|w| {
            let x = left;
            left += w + 8.0;
            Rect {
                x,
                y: h - FOOT + 13.0,
                w,
                h: BUTTON,
            }
        });
        let buttons = buttons.collect();
        Ok(Places {
            size: (w, h),
            title: Rect {
                w,
                h: TITLE,
                ..Rect::default()
            },
            close: Rect {
                x: w - CROSS,
                y: 0.0,
                w: CROSS,
                h: TITLE,
            },
            buttons,
        })
    }

    pub fn draw_question(&mut self, scene: &AskScene) -> Result<()> {
        let (t, places) = (self.theme, scene.places);
        let (text, _) = self.paragraphs(&scene.question.text, places.size.0 - 2.0 * PAD.0)?;
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&color(t.ground)));
        }
        let hot = scene.hover == Some(Hit::Close);
        self.small_title(
            &scene.question.title,
            places.title,
            places.close,
            scene.focused,
            hot,
        );
        self.layout(&text, PAD.0, TITLE + PAD.1, t.text);
        let foot = Rect {
            x: 0.0,
            y: self.snap(places.size.1 - FOOT),
            w: places.size.0,
            // The window can be a part of a unit higher.
            h: FOOT + 1.0,
        };
        self.fill(foot, t.behind);
        self.fill(Rect { h: 1.0, ..foot }, t.line);
        // The one that Enter is for stands out, and that is the safe one until the person chooses.
        for (i, (words, r)) in scene
            .question
            .buttons()
            .iter()
            .zip(&places.buttons)
            .enumerate()
        {
            let (hot, chosen) = (scene.hover == Some(Hit::Answer(i)), scene.chosen == i);
            self.word_button(words, *r, hot, chosen);
            if chosen && scene.focused {
                self.ring(*r);
            }
        }
        unsafe { self.context.EndDraw(None, None) }
    }
}
