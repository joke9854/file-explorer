//! Which thumbnail a worker takes next, and when one that could not be made is tried again.
//! What Windows has already comes first, so each one is only looked up at first. What is not there
//! has to be made, which can take a hundred times as long, so only some of the workers may do that
//! at the same time.

use std::time::Duration;

/// What has to be done for one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Look whether Windows has it.
    Look,
    /// Have it made.
    Make,
    /// Not now: others are being made, or it was tried a moment ago.
    Wait,
}

/// The next one, which is as near to the end as possible, and what to do.
pub fn next<T>(wants: &[T], stage: impl Fn(&T) -> Stage) -> Option<(usize, Stage)> {
    let find = |stage_: Stage| Some((wants.iter().rposition(|w| stage(w) == stage_)?, stage_));
    find(Stage::Look).or_else(|| find(Stage::Make))
}

/// Whether an error says nothing at all, except that whoever makes the thumbnail could not.
///
/// Windows remembers such a failure and then says so again without trying. So when this comes at once, it probably did not try, and it
/// is worth telling it to, without waiting.
pub fn unexplained(error: u32) -> bool {
    pauses(error) == UNEXPLAINED
}

/// So quickly nobody makes a thumbnail of a video.
pub const AT_ONCE: Duration = Duration::from_millis(300);

/// Some that cannot do it only cannot while they have much to do.
const UNEXPLAINED: &[u64] = &[2, 5];

/// How long to wait before it is tried again, after Windows failed so many times, the last time with this error. Nothing when
/// it is time to give up.
///
/// Some errors say nothing about the file: Windows only allows a few seconds for each thumbnail, and makes most of them one
/// after the other in a process that has to be started first. That can be too slow when a folder with many videos is opened.
pub fn again(error: u32, failed: u32) -> Option<Duration> {
    let pause = pauses(error).get((failed as usize).checked_sub(1)?)?;
    Some(Duration::from_secs(*pause))
}

/// In seconds.
fn pauses(error: u32) -> &'static [u64] {
    match error {
        // Took too long; the process for it is not there; it is still being made.
        0x8004_B201 | 0x8004_B202 | 0x8004_B205 => &[1, 2, 4, 8, 15],
        // That process ended, or did not answer.
        0x8001_0000..=0x8001_FFFF | 0x8007_06A4..=0x8007_06FF | 0x8008_0005 => &[1, 2, 4, 8],
        // Another program is writing the file.
        0x8007_0020 | 0x8007_0021 => &[2, 4, 8, 15],
        // The file is not there, or may not be read, or nobody makes thumbnails for it.
        0x8007_0002 | 0x8007_0003 | 0x8007_0005 | 0x8004_B206 | 0x8004_B207 | 0x8004_0154 => &[],
        _ => UNEXPLAINED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_comes_before_making() {
        let stage = |w: &i32| match w {
            0 => Stage::Wait,
            1.. => Stage::Look,
            _ => Stage::Make,
        };
        assert_eq!(next(&[1, 2, -3], stage), Some((1, Stage::Look)));
        assert_eq!(next(&[-1, -2], stage), Some((1, Stage::Make)));
        assert_eq!(next(&[-1, 0], stage), Some((0, Stage::Make)));
        assert_eq!(next(&[0, 0], stage), None);
        assert_eq!(next(&[], stage), None);
    }

    #[test]
    fn slow_ones_are_tried_longer_than_damaged_ones() {
        let tries = |error| (1..).map_while(|n| again(error, n)).count();
        assert_eq!(tries(0x8004_B201), 5);
        assert_eq!(tries(0x8007_06BE), 4);
        assert_eq!(tries(0x8004_B200), 2);
        assert_eq!(tries(0x8007_0002), 0);
        assert_eq!(again(0x8004_B201, 0), None);
        assert!(unexplained(0x8000_4005) && unexplained(0x8004_B200));
        assert!(!unexplained(0x8004_B201) && !unexplained(0x8007_0002));
        let all: Vec<_> = (1..).map_while(|n| again(0x8004_B201, n)).collect();
        assert!(all.is_sorted());
    }
}
