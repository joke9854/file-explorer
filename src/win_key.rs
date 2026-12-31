//! Finding Win+E among the keys, for the option that catches it in the program that waits beside the clock (`win/keys.rs`).
//! Of all other keys nothing is kept, not even that they were pressed.
//!
//! Adapted from Glint (`glint-win/src/hotkey/taken.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see
//! `licences/glint.txt`.

const E: u32 = 0x45;
const LEFT_WIN: u32 = 0x5B;
const RIGHT_WIN: u32 = 0x5C;

/// For how many milliseconds it counts that a Windows key went down, where Windows does not say that it is down. Not longer,
/// because letting go of it on the lock screen is not seen, and an E typed later must stay one.
const SEEN_FOR: u32 = 1000;

/// For how many milliseconds after an E that was kept another one is the same, still held. Windows repeats a held key after two
/// seconds at the latest. Later it is a new one, because letting go of it is not seen on the lock screen or in a program with
/// more rights.
const HELD_FOR: u32 = 2500;

/// Which of the keys that are held with a letter are down.
#[derive(Clone, Copy, Default)]
pub struct Held {
    pub win: bool,
    /// Ctrl, Alt or Shift, which make it something else.
    pub others: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// It goes on to the other programs.
    Other,
    /// Win+E was pressed.
    Pressed,
    /// The same E, still held or let go of.
    Kept,
}

#[derive(Clone, Copy, Default)]
pub struct Watch {
    /// When a Windows key went down, until it is let go of.
    win: Option<u32>,
    /// When the E that is down came last. No other program knows of it.
    kept: Option<u32>,
}

impl Watch {
    pub const fn new() -> Watch {
        Watch {
            win: None,
            kept: None,
        }
    }

    /// What it means that a key goes down, or up, at a time in milliseconds. `held` is only asked for an E.
    pub fn hear(&mut self, key: u32, down: bool, time: u32, held: impl Fn() -> Held) -> Heard {
        if key == LEFT_WIN || key == RIGHT_WIN {
            self.win = down.then_some(time);
            return Heard::Other;
        }
        if key != E {
            return Heard::Other;
        }
        // This clock begins again every 49.7 days.
        let within = |since: Option<u32>, most| since.is_some_and(|s| time.wrapping_sub(s) <= most);
        if !down {
            return match self.kept.take() {
                Some(_) => Heard::Kept,
                None => Heard::Other,
            };
        }
        if within(self.kept, HELD_FOR) {
            self.kept = Some(time);
            return Heard::Kept;
        }
        self.kept = None;
        let held = held();
        let seen = within(self.win, SEEN_FOR);
        if held.others || !(held.win || seen) {
            return Heard::Other;
        }
        self.kept = Some(time);
        Heard::Pressed
    }

    /// Windows did not take what stands for it, so the E goes on as if nobody had looked.
    pub fn let_go(&mut self) {
        self.kept = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Held = Held {
        win: false,
        others: false,
    };
    const WIN: Held = Held {
        win: true,
        others: false,
    };

    #[test]
    fn it_counts_once_however_long_it_is_held() {
        let mut w = Watch::default();
        assert_eq!(w.hear(LEFT_WIN, true, 0, || NONE), Heard::Other);
        assert_eq!(w.hear(E, true, 5000, || WIN), Heard::Pressed);
        assert_eq!(w.hear(E, true, 5500, || WIN), Heard::Kept);
        // The Windows key is let go of first: the E still belongs to it.
        assert_eq!(w.hear(LEFT_WIN, false, 5600, || NONE), Heard::Other);
        assert_eq!(w.hear(E, true, 5700, || NONE), Heard::Kept);
        assert_eq!(w.hear(E, false, 5800, || NONE), Heard::Kept);
        assert_eq!(w.hear(E, true, 5900, || NONE), Heard::Other);
        assert_eq!(w.hear(E, false, 6000, || NONE), Heard::Other);
        // Pressed again while the Windows key stays down.
        w.hear(RIGHT_WIN, true, 7000, || NONE);
        assert_eq!(w.hear(E, true, 7100, || WIN), Heard::Pressed);
        assert_eq!(w.hear(E, false, 7200, || WIN), Heard::Kept);
        assert_eq!(w.hear(E, true, 7300, || WIN), Heard::Pressed);
    }

    #[test]
    fn an_e_that_was_let_go_of_unseen_swallows_no_other() {
        let mut w = Watch::default();
        assert_eq!(w.hear(E, true, u32::MAX - 100, || WIN), Heard::Pressed);
        // Held, it is repeated, however long that goes on.
        for n in 0..10 {
            assert_eq!(w.hear(E, true, n * 2000, || WIN), Heard::Kept);
        }
        // The lock screen came. Afterwards somebody types.
        assert_eq!(w.hear(E, true, 60_000, || NONE), Heard::Other);
        assert_eq!(w.hear(E, false, 60_050, || NONE), Heard::Other);
        assert_eq!(w.hear(E, true, 60_100, || WIN), Heard::Pressed);
        // Win+E again after that opens a window again.
        assert_eq!(w.hear(E, true, 70_000, || WIN), Heard::Pressed);
        assert_eq!(w.hear(E, false, 70_050, || WIN), Heard::Kept);
    }

    #[test]
    fn everything_else_goes_on() {
        let mut w = Watch::default();
        assert_eq!(w.hear(E, true, 0, || NONE), Heard::Other);
        assert_eq!(w.hear(0x52, true, 0, || WIN), Heard::Other, "Win+R");
        let more = Held {
            win: true,
            others: true,
        };
        assert_eq!(w.hear(E, true, 0, || more), Heard::Other, "Ctrl+Win+E");
        assert_eq!(w.hear(E, false, 10, || more), Heard::Other);
        assert_eq!(w.hear(E, true, 20, || WIN), Heard::Pressed);
        w.let_go();
        assert_eq!(w.hear(E, false, 30, || WIN), Heard::Other);
    }

    #[test]
    fn a_windows_key_that_only_we_saw_counts_for_a_moment() {
        let mut w = Watch::default();
        w.hear(LEFT_WIN, true, u32::MAX - 100, || NONE);
        assert_eq!(w.hear(E, true, 200, || NONE), Heard::Pressed);
        w.hear(E, false, 250, || NONE);
        assert_eq!(w.hear(E, true, 5000, || NONE), Heard::Other);
        w.hear(LEFT_WIN, true, 6000, || NONE);
        w.hear(LEFT_WIN, false, 6100, || NONE);
        assert_eq!(w.hear(E, true, 6200, || NONE), Heard::Other);
    }
}
