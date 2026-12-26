//! Which keys are kept out of a window of Windows that comes into view while someone is typing in ours. They look at our
//! window and do not mean the button that is ready to be pressed in the new one. All times are in milliseconds.

/// Keys that follow each other faster than this belong together.
const TOGETHER: u64 = 500;
/// After so long nobody can have missed the window.
const NOTICED: u64 = 3000;
/// Esc works sooner, because it is how one stops what should not be.
const ESC_NOTICED: u64 = 1000;

/// `last` is how long ago the last key was that belongs to our window, and `came` how long the window can be seen.
pub fn kept_out(last: u64, came: u64, esc: bool) -> bool {
    last < TOGETHER && came < if esc { ESC_NOTICED } else { NOTICED }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_typed_on() {
        assert!(kept_out(100, 0, false) && kept_out(100, 0, true));
        assert!(kept_out(499, 2999, false));
        // After a pause, or once the window has been there for long, a key is meant for it.
        assert!(!kept_out(500, 0, false) && !kept_out(500, 0, true));
        assert!(!kept_out(10, 3000, false));
        assert!(!kept_out(10, 1000, true));
    }
}
