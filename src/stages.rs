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

/// The next one in the way of Glint: whatever is on screen comes before what is only near it, and of each what has to be looked up before
/// what has to be made. Again the one nearest to the end.
pub fn next_in_turn<T>(
    wants: &[T],
    stage: impl Fn(&T) -> Stage,
    ahead: impl Fn(&T) -> bool,
) -> Option<(usize, Stage)> {
    let find = |near: bool, what: Stage| {
        let i = wants
            .iter()
            .rposition(|w| ahead(w) == near && stage(w) == what)?;
        Some((i, what))
    };
    [false, true]
        .into_iter()
        .find_map(|near| find(near, Stage::Look).or_else(|| find(near, Stage::Make)))
}

/// Puts what is wanted in the order in which it was asked for first, with the oldest at the end. `known` says whether one is only near
/// the screen, and how many were before it when it waited already.
pub fn in_turn<T>(wants: Vec<T>, known: impl Fn(&T) -> (bool, Option<usize>)) -> Vec<T> {
    let all = wants.len();
    let mut turns: Vec<_> = wants
        .into_iter()
        .enumerate()
        .map(|(i, want)| {
            let (ahead, waited) = known(&want);
            let turn = waited.unwrap_or(all - i);
            ((ahead, waited.is_none(), turn), want)
        })
        .collect();
    turns.sort_by_key(|t| std::cmp::Reverse(t.0));
    turns.into_iter().map(|t| t.1).collect()
}

/// How many Glint makes at the same time, whether the page moves or not. Half of them at most are for what is only near the screen.
pub fn glints_makers(processors: usize) -> usize {
    (processors / 2).clamp(2, 8)
}

/// How many thumbnails are made at the same time on a PC with so many processors: while the page stands still, and while it moves.
/// One processor stays free for the window, and more than one when there are many.
pub fn makers(processors: usize) -> [usize; 2] {
    let still = match processors {
        ..=5 => processors.saturating_sub(1).clamp(1, 4),
        _ => (processors * 3 / 4).min(8),
    };
    // As many as Glint makes then: with more processors, half of them are enough to draw. Until 0.8.10 it was never more than 4.
    [still, (processors / 2).clamp(1, 8).min(still)]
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
        // Windows gave a picture that is too large for us. It would be the same again.
        0xA004_0004 => &[],
        _ => UNEXPLAINED,
    }
}

/// Documents that only have a thumbnail if the program that wrote them put a picture inside. Without one, Windows says that it could not.
pub fn none_inside(folded: &[u16], error: u32) -> bool {
    const KINDS: [&str; 18] = [
        "doc", "docx", "docm", "dot", "dotx", "xls", "xlsx", "xlsm", "xlsb", "xltx", "ppt", "pptx",
        "pptm", "ppsx", "potx", "odt", "ods", "odp",
    ];
    let is = |kind: &&str| kind.encode_utf16().eq(folded.iter().copied());
    error == 0x8004_B200 && KINDS.iter().any(is)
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
    fn in_the_way_of_glint_the_screen_comes_before_what_is_near_it() {
        // Those above 100 are only near the screen, and those below 0 have to be made.
        let stage = |w: &i32| if *w < 0 { Stage::Make } else { Stage::Look };
        let near = |w: &i32| w.abs() > 100;
        let next = |wants: &[i32]| next_in_turn(wants, stage, near);
        assert_eq!(next(&[1, 2, -3, 101]), Some((1, Stage::Look)));
        assert_eq!(next(&[101, -3, -4, 102]), Some((2, Stage::Make)));
        assert_eq!(next(&[-101, 101, -102]), Some((1, Stage::Look)));
        assert_eq!(next(&[-101, -102]), Some((1, Stage::Make)));
        assert_eq!(next(&[]), None);
    }

    #[test]
    fn who_asked_first_keeps_the_turn() {
        // The next one is at the end. 7 and 5 waited already, 7 longer. 9 is only near the screen.
        let known = |w: &i32| match w {
            7 => (false, Some(0)),
            5 => (false, Some(3)),
            9 => (true, Some(1)),
            _ => (*w > 100, None),
        };
        assert_eq!(
            in_turn(vec![101, 9, 7, 2, 5, 1], known),
            [101, 9, 2, 1, 5, 7]
        );
        assert_eq!([1, 4, 12, 32].map(glints_makers), [2, 2, 6, 8]);
    }

    #[test]
    fn more_processors_make_more() {
        let all: Vec<_> = [1, 2, 4, 6, 8, 12, 20].map(makers).into();
        let right = [[1, 1], [1, 1], [3, 2], [4, 3], [6, 4], [8, 6], [8, 8]];
        assert_eq!(all, right);
    }

    #[test]
    fn slow_ones_are_tried_longer_than_damaged_ones() {
        let tries = |error| (1..).map_while(|n| again(error, n)).count();
        assert_eq!(tries(0x8004_B201), 5);
        assert_eq!(tries(0x8007_06BE), 4);
        assert_eq!(tries(0x8004_B200), 2);
        assert_eq!(tries(0x8007_0002), 0);
        // One that is too large would be the same again. What else goes wrong here may be better the next time.
        assert_eq!(tries(0xA004_0004), 0);
        assert!([1, 2, 5, 6].iter().all(|n| tries(0xA004_0000 + n) == 2));
        assert_eq!(again(0x8004_B201, 0), None);
        assert!(unexplained(0x8000_4005) && unexplained(0x8004_B200));
        assert!(!unexplained(0x8004_B201) && !unexplained(0x8007_0002));
        let all: Vec<_> = (1..).map_while(|n| again(0x8004_B201, n)).collect();
        assert!(all.is_sorted());
    }

    #[test]
    fn a_document_without_a_picture_is_no_failure() {
        let none = |ext: &str, error| none_inside(&ext.encode_utf16().collect::<Vec<_>>(), error);
        assert!(none("xlsx", 0x8004_B200) && none("docx", 0x8004_B200));
        assert!(!none("xlsx", 0x8004_B201) && !none("mkv", 0x8004_B200) && !none("", 0x8004_B200));
    }
}
