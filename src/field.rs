//! A line of text being edited. Positions count UTF-16 units, as Windows does.

use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    text: Vec<u16>,
    caret: usize,
    /// The other end of the selection; the same as the caret when nothing is selected.
    anchor: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

fn low_surrogate(u: u16) -> bool {
    (0xDC00..0xE000).contains(&u)
}

/// Characters at which jumping by word stops, chosen for paths.
fn separates(u: u16) -> bool {
    r"\/ .-_".encode_utf16().any(|s| s == u)
}

impl Field {
    /// Starts with everything selected, so that typing replaces it.
    pub fn new(text: Vec<u16>) -> Self {
        Field {
            caret: text.len(),
            anchor: 0,
            text,
        }
    }

    pub fn text(&self) -> &[u16] {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn selected(&self) -> &[u16] {
        &self.text[self.selection()]
    }

    /// Replaces the selection. Line breaks and other control characters are left out.
    pub fn insert(&mut self, new: &[u16]) {
        let new: Vec<u16> = new
            .iter()
            .copied()
            .filter(|&c| c >= 0x20 && c != 0x7F)
            .collect();
        let at = self.selection();
        self.caret = at.start + new.len();
        self.anchor = self.caret;
        self.text.splice(at, new);
    }

    /// Removes the selection, or what lies between the caret and where `go` leads.
    pub fn delete(&mut self, go: Go) {
        if self.selection().is_empty() {
            self.caret = self.target(go);
        }
        self.insert(&[]);
    }

    pub fn go(&mut self, go: Go, select: bool) {
        let range = self.selection();
        self.caret = match go {
            // Without Shift, the arrows first let go of the selection.
            Go::Left if !select && !range.is_empty() => range.start,
            Go::Right if !select && !range.is_empty() => range.end,
            _ => self.target(go),
        };
        if !select {
            self.anchor = self.caret;
        }
    }

    /// Puts the caret somewhere, for example where the mouse is.
    pub fn place(&mut self, at: usize, select: bool) {
        self.caret = at.min(self.text.len());
        if self
            .text
            .get(self.caret)
            .copied()
            .is_some_and(low_surrogate)
        {
            self.caret -= 1;
        }
        if !select {
            self.anchor = self.caret;
        }
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }

    fn target(&self, go: Go) -> usize {
        let t = &self.text;
        let mut i = self.caret;
        match go {
            Go::Start => 0,
            Go::End => t.len(),
            Go::Left => {
                i = i.saturating_sub(1);
                i - (i > 0 && t.get(i).copied().is_some_and(low_surrogate)) as usize
            }
            Go::Right => {
                i = (i + 1).min(t.len());
                i + t.get(i).copied().is_some_and(low_surrogate) as usize
            }
            Go::WordLeft => {
                while i > 0 && separates(t[i - 1]) {
                    i -= 1;
                }
                while i > 0 && !separates(t[i - 1]) {
                    i -= 1;
                }
                i
            }
            Go::WordRight => {
                while i < t.len() && !separates(t[i]) {
                    i += 1;
                }
                while i < t.len() && separates(t[i]) {
                    i += 1;
                }
                i
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn text(f: &Field) -> String {
        String::from_utf16(f.text()).unwrap()
    }

    #[test]
    fn typing_replaces_what_is_selected() {
        let mut f = Field::new(w(r"C:\old"));
        f.insert(&w("D:\r\n\\new\t"));
        assert_eq!(text(&f), r"D:\new");
        assert_eq!(f.caret(), 6);
        f.go(Go::WordLeft, true);
        assert_eq!(f.selected(), w("new"));
        f.delete(Go::Left);
        assert_eq!(text(&f), r"D:\");
        f.select_all();
        f.delete(Go::Right);
        f.delete(Go::Left);
        f.delete(Go::Right);
        assert_eq!(text(&f), "");
    }

    #[test]
    fn moves_by_character_and_word() {
        let mut f = Field::new(w(r"C:\My files\a😀b"));
        f.go(Go::Left, false);
        assert_eq!(f.caret(), 0);
        f.go(Go::WordRight, false);
        f.go(Go::WordRight, false);
        assert_eq!(f.caret(), 6);
        f.go(Go::End, false);
        f.go(Go::Left, false);
        f.delete(Go::Left);
        assert_eq!(text(&f), r"C:\My files\ab");
        f.insert(&w("😀"));
        f.go(Go::Left, false);
        f.place(f.caret() + 1, false);
        f.delete(Go::Right);
        assert_eq!(text(&f), r"C:\My files\ab");
        f.place(3, false);
        f.place(5, true);
        assert_eq!(f.selected(), w("My"));
        f.go(Go::Right, false);
        assert_eq!((f.caret(), f.selection().len()), (5, 0));
    }
}
