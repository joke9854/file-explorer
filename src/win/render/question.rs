//! Draws the window of a question.

use windows::Win32::Graphics::DirectWrite::*;
use windows::core::Result;

use super::{Renderer, color};
use crate::win::question::{Hit, Places};
use file_explorer::grid::Rect;
use file_explorer::settings::{CROSS, TITLE};
use file_explorer::words::common;

const WIDE: f32 = 460.0;
const PAD: (f32, f32) = (22.0, 18.0);
const BUTTON: f32 = 32.0;
const FOOT: f32 = BUTTON + 26.0;
const NARROWEST_BUTTON: f32 = 88.0;

pub struct AskScene<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub places: Places,
    /// Which button Enter is for.
    pub yes: bool,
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
    pub fn arrange_question(&mut self, title: &str, text: &str) -> Result<Places> {
        // A long title makes the window wider, as far as that goes.
        let w = (self.text_width(title) + 40.0 + CROSS + 12.0).clamp(WIDE, 1.4 * WIDE);
        let (_, text_h) = self.paragraphs(text, w - 2.0 * PAD.0)?;
        let h = TITLE + PAD.1 + text_h.ceil() + PAD.1 + FOOT;
        let mut right = w - PAD.0;
        let [no, yes] = [common::CANCEL, common::OK].map(|words| {
            let w = (self.text_width(words.now()) + 28.0).max(NARROWEST_BUTTON);
            let w = w.ceil();
            right -= w + 8.0;
            Rect {
                x: right + 8.0,
                y: h - FOOT + 13.0,
                w,
                h: BUTTON,
            }
        });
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
            no,
            yes,
        })
    }

    pub fn draw_question(&mut self, scene: &AskScene) -> Result<()> {
        let (t, places) = (self.theme, scene.places);
        let (text, _) = self.paragraphs(scene.text, places.size.0 - 2.0 * PAD.0)?;
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&color(t.ground)));
        }
        let hot = scene.hover == Some(Hit::Close);
        self.small_title(scene.title, places.title, places.close, scene.focused, hot);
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
        for (words, r, yes) in [
            (common::OK, places.yes, true),
            (common::CANCEL, places.no, false),
        ] {
            let hot = scene.hover == Some(Hit::Answer(yes));
            self.word_button(words.now(), r, hot, scene.yes == yes);
            if scene.yes == yes && scene.focused {
                self.ring(r);
            }
        }
        unsafe { self.context.EndDraw(None, None) }
    }
}
