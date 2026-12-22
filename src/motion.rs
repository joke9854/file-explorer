//! Smooth scrolling: the curve of a movement, a clock that follows the screen, and a record of
//! how evenly the frames were really shown. Times are in seconds.

use std::collections::VecDeque;

/// How quickly a movement slows down, per second: of what is left, 0.41 remain after 26.7 ms. This
/// is how File Pilot moves, measured from a recording.
const RATE: f64 = 33.0;
/// It heads for a place this much further, so that it arrives at a visible speed instead of
/// creeping for several frames.
const BEYOND: f64 = 2.0;

/// How much of a way is `left` after some more time. It starts at full speed and slows down.
/// Only what is left matters, so ways simply add up, and the frames may be uneven.
pub fn glide(left: f64, seconds: f64) -> f64 {
    let beyond = left.abs() + BEYOND;
    let left_then = beyond * (-RATE * seconds.max(0.0)).exp() - BEYOND;
    left_then.max(0.0).copysign(left)
}

/// Counts the time of a movement in whole refreshes of the screen. The moment a frame is
/// calculated varies, but frames are shown at even distances, and movement must fit those.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    at: f64,
}

impl Clock {
    /// `period` is the time between two refreshes.
    pub fn start(&mut self, now: f64, period: f64) {
        // The first frame moves already: it is seen one refresh later.
        self.at = now - period;
    }

    /// How far the next frame is after the one before.
    pub fn next(&mut self, now: f64, period: f64) -> f64 {
        let before = self.at;
        // Only when clearly late has a refresh been missed.
        let refreshes = ((now - before) / period + 0.25).floor().max(1.0);
        self.at = before + refreshes * period;
        // Frames came faster than the screen is said to refresh, so that cannot be right.
        if self.at > now + 1.5 * period {
            self.at = now.max(before);
        }
        self.at - before
    }
}

/// What Windows says about the last frame that was really shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The number of the frame, and of the refresh at which it appeared.
    pub frame: u32,
    pub refresh: u32,
    /// The number of a recent refresh, and when it was, in ticks of the clock.
    pub sync: u32,
    pub ticks: i64,
}

/// How evenly frames were shown while gliding, for the last ones.
#[derive(Debug, Default)]
pub struct Pace {
    /// The frame number before the movement, once known.
    before: u32,
    first: Option<Shown>,
    last: Option<Shown>,
    /// When the last frame was handed over, for when Windows does not tell.
    handed: Option<f64>,
    /// As measured from the screen itself.
    measured: Option<f64>,
    frames: VecDeque<Frame>,
    /// Whether Windows tells what was really shown.
    pub real: bool,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    refreshes: u32,
    missed: u32,
    gap: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub refreshes: u32,
    pub missed: u32,
    /// The longest time that one frame stayed, in seconds.
    pub longest: f64,
}

/// About five seconds of movement at 60 refreshes a second.
const KEPT: usize = 300;
/// A pause longer than this is not a missed refresh but something else, such as a sleeping PC.
const PAUSE: u32 = 1000;

impl Pace {
    /// A movement starts. `before` is the number of the last frame before it.
    pub fn start(&mut self, before: u32) {
        self.before = before;
        (self.first, self.last, self.handed) = (None, None, None);
    }

    /// The window is on another screen. What was missed on the last one says nothing about this one.
    pub fn forget_screen(&mut self) {
        self.measured = None;
        self.frames.clear();
        (self.first, self.last, self.handed) = (None, None, None);
    }

    /// The time between two refreshes, if it is known better than `said`.
    pub fn period(&self, said: f64) -> f64 {
        self.measured.unwrap_or(said)
    }

    /// A frame of the movement was handed to the screen at `now`. `rate` is the ticks a second.
    pub fn frame(&mut self, now: f64, shown: Option<Shown>, rate: f64, said: f64) {
        let Some(shown) = shown else {
            // The best guess: handing over a frame waits for the screen.
            if let Some(before) = self.handed.replace(now)
                && !self.real
            {
                let refreshes = ((now - before) / said).round().max(1.0) as u32;
                self.keep(refreshes, refreshes - 1, now - before);
            }
            return;
        };
        if !self.real {
            self.real = true;
            self.frames.clear();
        }
        // Still about a frame from before the movement.
        if (shown.frame.wrapping_sub(self.before) as i32) <= 0 {
            return;
        }
        let first = *self.first.get_or_insert(shown);
        let refreshes = shown.sync.wrapping_sub(first.sync);
        if (8..PAUSE).contains(&refreshes) {
            let period = (shown.ticks - first.ticks) as f64 / rate / refreshes as f64;
            if (0.002..0.05).contains(&period) {
                self.measured = Some(period);
            }
        }
        let Some(last) = self.last.replace(shown) else {
            return;
        };
        let frames = shown.frame.wrapping_sub(last.frame);
        let refreshes = shown.refresh.wrapping_sub(last.refresh);
        if frames > 0 && frames < PAUSE && refreshes < PAUSE {
            let missed = refreshes.saturating_sub(frames);
            self.keep(refreshes, missed, (missed + 1) as f64 * self.period(said));
        }
    }

    fn keep(&mut self, refreshes: u32, missed: u32, gap: f64) {
        self.frames.push_back(Frame {
            refreshes,
            missed,
            gap,
        });
        if self.frames.len() > KEPT {
            self.frames.pop_front();
        }
    }

    pub fn summary(&self) -> Summary {
        self.frames.iter().fold(Summary::default(), |s, f| Summary {
            refreshes: s.refreshes + f.refreshes,
            missed: s.missed + f.missed,
            longest: s.longest.max(f.gap),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;

    /// The steps of a movement in real pixels, at a scaling of 125%.
    fn steps(way: f64, frame: f64) -> Vec<f64> {
        let mut left = way;
        let mut steps = Vec::new();
        while left != 0.0 {
            let before = (left * 1.25).round();
            left = glide(left, frame);
            steps.push(before - (left * 1.25).round());
        }
        steps
    }

    #[test]
    fn moves_like_file_pilot() {
        // One click there is 96 pixels, and the recording has 37.5 frames a second.
        let ours = steps(96.0 / 1.25, 1.0 / 37.5);
        for (n, theirs) in [60.0, 22.0, 9.0, 3.0, 1.0, 1.0].iter().enumerate() {
            let ours = ours.get(n).copied().unwrap_or(0.0);
            assert!((ours - theirs).abs() <= 3.0, "{n}: {ours}, not {theirs}");
        }
    }

    #[test]
    fn arrives_soon_and_without_creeping() {
        let s = steps(3.0 * crate::wheel::LINE, FRAME);
        assert_eq!(s.iter().sum::<f64>(), 113.0);
        assert!(s.is_sorted_by(|a, b| a >= b), "{s:?}");
        assert!(s.len() <= 8, "{s:?}");
        assert!(s.iter().filter(|s| **s <= 1.0).count() <= 1, "{s:?}");
    }

    #[test]
    fn uneven_frames_end_at_the_same_place() {
        let frames = [0.004, 0.03, 0.0, 0.011, 0.005];
        let uneven = frames.iter().fold(-300.0, |left, f| glide(left, *f));
        assert!((uneven - glide(-300.0, 0.05)).abs() < 1e-9 && uneven < 0.0);
        assert_eq!(glide(-300.0, 1.0), 0.0);
        assert_eq!(glide(0.0, 0.01), 0.0);
    }

    #[test]
    fn the_clock_makes_even_steps_of_uneven_ones() {
        let mut c = Clock::default();
        c.start(10.0, FRAME);
        let mut now = 10.0;
        for n in 0..100 {
            // Up to 5 ms late or early, but never drifting.
            let jitter = [0.0, 0.005, -0.004, 0.002][n % 4];
            assert!((c.next(now + jitter, FRAME) - FRAME).abs() < 1e-9, "{n}");
            now += FRAME;
        }
        // One refresh was missed: the page is where it should be, not behind.
        now += FRAME;
        assert!((c.next(now, FRAME) - 2.0 * FRAME).abs() < 1e-9);
        // A screen twice as fast as thought does not double the speed.
        let mut sum = 0.0;
        for _ in 0..200 {
            now += FRAME / 2.0;
            sum += c.next(now, FRAME);
        }
        assert!((sum - 100.0 * FRAME).abs() < 3.0 * FRAME, "{sum}");
    }

    fn shown(frame: u32, refresh: u32) -> Option<Shown> {
        Some(Shown {
            frame,
            refresh,
            sync: refresh,
            ticks: refresh as i64 * 1000,
        })
    }

    #[test]
    fn counts_refreshes_without_a_new_frame() {
        let mut p = Pace::default();
        p.start(5);
        // The first is about a frame from before, long ago.
        for (n, s) in [(5, 10), (6, 900), (7, 901), (7, 901), (8, 904), (10, 906)]
            .iter()
            .enumerate()
        {
            p.frame(n as f64, shown(s.0, s.1), 144_000.0, FRAME);
        }
        let s = p.summary();
        assert_eq!((s.refreshes, s.missed), (6, 2));
        assert!((s.longest - 3.0 * FRAME).abs() < 1e-9);
        // The screen itself tells how fast it is.
        p.frame(9.0, shown(14, 910), 144_000.0, FRAME);
        assert!((p.period(FRAME) - 1.0 / 144.0).abs() < 1e-9);
        // The next movement does not count the rest in between.
        p.start(14);
        p.frame(20.0, shown(15, 5000), 144_000.0, FRAME);
        p.frame(20.1, shown(16, 5001), 144_000.0, FRAME);
        assert_eq!(p.summary().missed, 2);
        // Another screen starts from nothing.
        p.forget_screen();
        assert_eq!(p.period(FRAME), FRAME);
        let s = p.summary();
        assert_eq!((s.refreshes, s.missed, s.longest), (0, 0, 0.0));
    }

    #[test]
    fn guesses_when_windows_does_not_tell() {
        let mut p = Pace::default();
        p.start(0);
        for now in [0.0, 0.017, 0.033, 0.083] {
            p.frame(now, None, 1.0, FRAME);
        }
        let s = p.summary();
        assert_eq!((p.real, s.refreshes, s.missed), (false, 5, 2));
        assert!((s.longest - 0.05).abs() < 1e-9);
    }
}
