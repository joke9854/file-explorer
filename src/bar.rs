//! The row of buttons for files, and the menus of our own buttons: what is in them and where. All sizes are in 1/96
//! inch units.

use crate::frame::{BAR_PAD, BUTTON, Frame, rect};
use crate::grid::Rect;
pub use crate::popup::{
    Act, CHECK, CHECK_GAP, KEY_GAP, Menu, NUMBER, ROW_PAD, Row, SizeFor, Sub, TO_ANOTHER,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    New,
    /// In the Recycle Bin, in the place of `New`.
    Restore,
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
    Undo,
    More,
    Sort,
    Group,
    Dual,
    Preview,
}

impl Tool {
    /// Whether it opens a menu.
    pub fn opens(self) -> bool {
        matches!(self, Tool::New | Tool::Sort | Tool::Group)
    }
}

/// How wide the words on buttons are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Words {
    pub new: f32,
    pub sort: f32,
    pub group: f32,
    pub dual: f32,
    pub preview: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    pub tool: Tool,
    pub place: Rect,
    pub word: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub buttons: Vec<Button>,
    /// The left edges of the lines between groups of buttons.
    pub lines: Vec<f32>,
}

/// The icon on a button, and the space around it and around the word.
pub const ICON: f32 = 20.0;
pub const PAD: f32 = 7.0;
/// The small arrow of a button that opens a menu.
pub const ARROW: f32 = 12.0;
const AFTER_WORD: f32 = 9.0;
const GAP: f32 = 1.0;
const LINE_GAP: f32 = 6.0;
/// Up to these widths of the window there are no words at the right, none on New, no preview, and nothing that is
/// used rarely.
const NO_WORDS: f32 = 1180.0;
const NO_NEW: f32 = 620.0;
const NO_PREVIEW: f32 = 860.0;
const NO_RARE: f32 = 480.0;

fn width(tool: Tool, word: Option<f32>) -> f32 {
    let arrow = if tool.opens() { PAD + ARROW } else { 0.0 };
    match word {
        Some(w) => {
            let after = if tool.opens() { PAD } else { AFTER_WORD };
            PAD + ICON + PAD + w.ceil() + arrow + after
        }
        None if tool.opens() => 6.0 + ICON + 2.0 + ARROW + 6.0,
        None => BUTTON,
    }
}

impl Bar {
    /// `bin` is for the page of the Recycle Bin, where nothing new can be made.
    pub fn new(frame: &Frame, words: &Words, bin: bool) -> Bar {
        // Longer words of another language may need more room than there is. Then those at the right go first.
        let right = frame.width > NO_WORDS;
        let new = frame.width > NO_NEW;
        let group = frame.width > NO_RARE;
        let wishes = [
            (new, right, group),
            (new, false, group),
            (false, false, group),
            (false, false, false),
        ];
        let first = if bin { Tool::Restore } else { Tool::New };
        let tried =
            wishes.map(|(new, right, group)| Self::with(frame, words, first, (new, right, group)));
        let last = tried[3].clone();
        tried.into_iter().find(Self::fits).unwrap_or(last)
    }

    fn fits(&self) -> bool {
        let end = |tool| {
            let mut all = self.buttons.iter();
            all.find(|b| b.tool == tool).map(|b| b.place)
        };
        match (end(Tool::More), end(Tool::Sort)) {
            (Some(a), Some(b)) => a.x + a.w <= b.x,
            _ => true,
        }
    }

    fn with(
        frame: &Frame,
        words: &Words,
        first: Tool,
        (new, right, group): (bool, bool, bool),
    ) -> Bar {
        use Tool::*;
        let rare = frame.width > NO_RARE;
        let y = frame.tools().y + (frame.tools().h - 1.0 - BUTTON) / 2.0;
        let mut bar = Bar::default();
        let mut x = BAR_PAD;
        let left: &[&[Tool]] = &[
            &[first],
            &[Cut, Copy, Paste, Rename, Delete],
            if rare { &[Undo, More] } else { &[More] },
        ];
        for (n, group) in left.iter().enumerate() {
            if n > 0 {
                x += LINE_GAP - GAP;
                bar.lines.push(x);
                x += 1.0 + LINE_GAP;
            }
            for &tool in *group {
                let word = tool == first && new;
                let w = width(tool, word.then_some(words.new));
                bar.buttons.push(Button {
                    tool,
                    place: rect(x, y, w, BUTTON),
                    word,
                });
                x += w + GAP;
            }
        }
        let mut x = frame.width - BAR_PAD;
        let put = |bar: &mut Bar, x: &mut f32, tool, w: f32| {
            let w = width(tool, right.then_some(w));
            *x -= w;
            bar.buttons.push(Button {
                tool,
                place: rect(*x, y, w, BUTTON),
                word: right,
            });
            *x -= GAP;
        };
        if frame.width > NO_PREVIEW {
            put(&mut bar, &mut x, Preview, words.preview);
        }
        if rare {
            put(&mut bar, &mut x, Dual, words.dual);
            x -= LINE_GAP;
            bar.lines.push(x);
            x -= LINE_GAP;
        }
        if group {
            put(&mut bar, &mut x, Group, words.group);
        }
        put(&mut bar, &mut x, Sort, words.sort);
        bar
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Tool> {
        let mut all = self.buttons.iter();
        all.find(|b| b.place.contains(x, y)).map(|b| b.tool)
    }

    pub fn place(&self, tool: Tool) -> Option<Rect> {
        let mut all = self.buttons.iter();
        all.find(|b| b.tool == tool).map(|b| b.place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: Words = Words {
        new: 28.0,
        sort: 60.0,
        group: 64.0,
        dual: 62.0,
        preview: 46.0,
    };

    fn bar(width: f32, longer: f32) -> Bar {
        let frame = Frame {
            width,
            height: 700.0,
            ..Frame::default()
        };
        let words = Words {
            new: WORDS.new * longer,
            sort: WORDS.sort * longer,
            group: WORDS.group * longer,
            dual: WORDS.dual * longer,
            preview: WORDS.preview * longer,
        };
        Bar::new(&frame, &words, false)
    }

    #[test]
    fn buttons_never_overlap() {
        for longer in [1.0, 1.4, 3.0, 8.0] {
            for width in [440, 480, 481, 620, 621, 860, 861, 1180, 1181, 1536, 1920] {
                let width = width as f32;
                let mut all = bar(width, longer).buttons;
                all.sort_by(|a, b| a.place.x.total_cmp(&b.place.x));
                assert!(all[0].place.x >= 0.0);
                for two in all.windows(2) {
                    let (a, b) = (two[0].place, two[1].place);
                    assert!(a.x + a.w <= b.x, "{width} {two:?}");
                }
                let last = all[all.len() - 1].place;
                assert!(last.x + last.w <= width);
            }
        }
    }

    #[test]
    fn less_is_shown_in_a_narrow_window() {
        let has = |width, tool| bar(width, 1.0).place(tool).is_some();
        assert!(has(1000.0, Tool::Preview) && !has(860.0, Tool::Preview));
        assert!(has(500.0, Tool::Dual) && !has(480.0, Tool::Dual));
        assert!(has(1000.0, Tool::Group) && has(1000.0, Tool::Sort));
        assert!(!has(480.0, Tool::Undo) && has(480.0, Tool::Delete));
        let word = |width, longer, tool| {
            let all = bar(width, longer).buttons;
            all.iter().find(|b| b.tool == tool).unwrap().word
        };
        assert!(word(1200.0, 1.4, Tool::Dual) && !word(1180.0, 1.0, Tool::Dual));
        assert!(word(700.0, 1.4, Tool::New) && !word(620.0, 1.0, Tool::New));
        assert!(!word(1200.0, 8.0, Tool::Dual) && word(1200.0, 8.0, Tool::New));
        let b = bar(1000.0, 1.0);
        let delete = b.place(Tool::Delete).unwrap();
        assert_eq!(b.hit(delete.x + 1.0, delete.y + 1.0), Some(Tool::Delete));
        assert_eq!(b.hit(b.lines[0], delete.y + 1.0), None);
    }
}
