//! A small number that is being typed, such as the size of pictures.

/// Enough for all that are typed so.
const DIGITS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    text: String,
    /// All of it is selected, so that the next digit takes its place.
    whole: bool,
}

impl Number {
    pub fn new(number: u32) -> Number {
        Number {
            text: number.to_string(),
            whole: true,
        }
    }

    pub fn digit(&mut self, digit: u8) {
        if std::mem::take(&mut self.whole) {
            self.text.clear();
        }
        if self.text.len() < DIGITS && digit < 10 {
            self.text.push((b'0' + digit) as char);
        }
    }

    pub fn back(&mut self) {
        match std::mem::take(&mut self.whole) {
            true => self.text.clear(),
            false => drop(self.text.pop()),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn whole(&self) -> bool {
        self.whole && !self.text.is_empty()
    }

    /// What was typed, or nothing if it is still as it was or empty.
    pub fn typed(&self) -> Option<u32> {
        self.text.parse().ok().filter(|_| !self.whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_take_the_place_of_what_is_selected() {
        let mut n = Number::new(128);
        assert!(n.whole() && n.typed().is_none() && n.text() == "128");
        for d in [1, 1, 3, 9] {
            n.digit(d);
        }
        assert_eq!((n.text(), n.typed()), ("113", Some(113)));
        n.back();
        assert_eq!(n.typed(), Some(11));
        (0..3).for_each(|_| n.back());
        assert_eq!((n.text(), n.typed(), n.whole()), ("", None, false));
        let mut n = Number::new(48);
        n.back();
        assert_eq!((n.text(), n.typed()), ("", None));
    }
}
