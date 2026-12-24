//! How often something is tried that another program may hold for a moment, like the clipboard.

use std::time::Duration;

/// Clipboard history and programs like it open the clipboard right after every copy, some of them
/// for longer than 200 ms.
const PAUSES: [u16; 8] = [25, 50, 100, 200, 200, 200, 200, 200];

/// The pause after so many tries that failed, or nothing when it is time to give up.
pub fn pause(failed: usize) -> Option<Duration> {
    let pause = PAUSES.get(failed.checked_sub(1)?)?;
    Some(Duration::from_millis((*pause).into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gives_up_after_about_a_second() {
        let all: Vec<_> = (1..).map_while(pause).collect();
        assert_eq!(all[0], Duration::from_millis(25));
        let whole: Duration = all.iter().sum();
        assert!((1000..=1200).contains(&whole.as_millis()));
        assert!(all.is_sorted());
    }
}
