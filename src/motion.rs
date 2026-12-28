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

/// The clock of a movement that must be seen from its beginning. Drawing its first picture takes longest, because everything in it
/// is new, and a clock that goes on meanwhile would leave out the beginning, where most of the movement is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patient {
    clock: Clock,
    /// Whether its first picture has been handed to the screen.
    seen: bool,
    /// So much later than planned it may still get.
    spare: f64,
}

/// After slow pictures a movement goes on where it was, until it is late by this much. Then it catches up, so that it always ends soon.
const SPARE: f64 = 0.1;

impl Patient {
    pub fn start(&mut self) {
        *self = Patient {
            spare: SPARE,
            ..Patient::default()
        };
    }

    /// How far the next picture is after the one before. No more than one refresh is left out.
    pub fn next(&mut self, now: f64, period: f64) -> f64 {
        if !self.seen {
            return period;
        }
        let passed = self.clock.next(now, period);
        let waits = (passed - 2.0 * period).clamp(0.0, self.spare);
        self.spare -= waits;
        passed - waits
    }

    /// A picture was handed to the screen.
    pub fn shown(&mut self, now: f64) {
        if !self.seen {
            self.seen = true;
            self.clock.at = now;
        }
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
    /// When each frame of a short movement was handed over. Windows tells about a frame only two or three later, which would leave
    /// out most of such a movement.
    short: Option<Vec<f64>>,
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
        self.short = None;
        (self.first, self.last, self.handed) = (None, None, None);
    }

    /// The same for a movement of a few frames, of which each counts. `ends` belongs to it.
    pub fn start_short(&mut self, before: u32) {
        self.start(before);
        self.short = Some(Vec::new());
    }

    /// Whether the end of a short movement has not been counted yet.
    pub fn waits(&self) -> bool {
        self.short.as_ref().is_some_and(|s| !s.is_empty())
    }

    /// The last frames of a short movement can be seen by now.
    pub fn ends(&mut self, shown: Option<Shown>, rate: f64, said: f64) {
        let handed = self.short.take().unwrap_or_default();
        let (Some(shown), Some(last)) = (shown, self.last) else {
            return;
        };
        let count = handed.len() as u32;
        let left = (self.before.wrapping_add(count)).wrapping_sub(last.frame) as i32;
        if left <= 0 {
            return;
        }
        let since = shown.frame.wrapping_sub(self.before);
        if since == 0 || since > PAUSE {
            return;
        }
        // Others came after it, so when the last one was seen follows from when it was handed over.
        let refresh = if since <= count {
            shown.refresh
        } else {
            let period = self.period(said);
            let after = refresh_after(&last, handed[self.at(&last)], rate, period);
            let delay = last.refresh.wrapping_sub(after);
            refresh_after(&last, handed[count as usize - 1], rate, period).wrapping_add(delay)
        };
        let frame = shown.frame.min(self.before.wrapping_add(count));
        self.count(&last, frame, refresh, said);
    }

    /// Which frame of the movement it is.
    fn at(&self, shown: &Shown) -> usize {
        (shown.frame.wrapping_sub(self.before) as usize).max(1) - 1
    }

    fn count(&mut self, last: &Shown, frame: u32, refresh: u32, said: f64) {
        let frames = frame.wrapping_sub(last.frame);
        // Never less than one for each.
        let refreshes = refresh.wrapping_sub(last.refresh);
        if frames > 0 && frames < PAUSE && refreshes < PAUSE {
            let missed = refreshes.saturating_sub(frames);
            self.keep(refreshes, missed, (missed + 1) as f64 * self.period(said));
        }
    }

    /// The window is on another screen. What was missed on the last one says nothing about this one.
    pub fn forget_screen(&mut self) {
        self.measured = None;
        self.frames.clear();
        (self.first, self.last, self.handed) = (None, None, None);
        self.short = None;
    }

    /// The time between two refreshes, if it is known better than `said`.
    pub fn period(&self, said: f64) -> f64 {
        self.measured.unwrap_or(said)
    }

    /// A frame of the movement was handed to the screen at `now`. `rate` is the ticks a second.
    pub fn frame(&mut self, now: f64, shown: Option<Shown>, rate: f64, said: f64) {
        if let Some(short) = &mut self.short {
            short.push(now);
        }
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
        let last = match self.last.replace(shown) {
            Some(last) => last,
            None => match self.first_of_short(&shown, rate, said) {
                Some(first) => first,
                None => return,
            },
        };
        self.count(&last, shown.frame, shown.refresh, said);
    }

    /// The first frame of a short movement, if the first one that Windows told about is a later one. When it was seen follows from
    /// when it was handed over, as long as the way to the screen took both the same time.
    fn first_of_short(&self, shown: &Shown, rate: f64, said: f64) -> Option<Shown> {
        let handed = self.short.as_ref()?;
        let at = self.at(shown);
        let (one, other) = (*handed.first()?, *handed.get(at)?);
        let period = self.period(said);
        let between = refresh_after(shown, other, rate, period)
            .wrapping_sub(refresh_after(shown, one, rate, period));
        (at > 0).then_some(Shown {
            frame: self.before.wrapping_add(1),
            refresh: shown.refresh.wrapping_sub(between.max(at as u32)),
            ..*shown
        })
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

/// The number of the first refresh after a moment.
fn refresh_after(shown: &Shown, moment: f64, rate: f64, period: f64) -> u32 {
    let back = (shown.ticks as f64 / rate - moment) / period;
    shown.sync.wrapping_add_signed(-(back.floor() as i32))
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

    #[test]
    fn a_slow_first_picture_does_not_cost_the_beginning() {
        let mut c = Patient::default();
        c.start();
        assert_eq!(c.next(5.0, FRAME), FRAME);
        // It took 90 ms to draw.
        c.shown(5.09);
        let mut now = 5.0905;
        assert!((c.next(now, FRAME) - FRAME).abs() < 1e-9);
        c.shown(now);
        now += FRAME;
        assert!((c.next(now, FRAME) - FRAME).abs() < 1e-9);
        // The one that is drawn is always one ahead. Of the four that passed, only one is left out.
        now += 5.0 * FRAME;
        assert!((c.next(now, FRAME) - 2.0 * FRAME).abs() < 1e-9);
        // But when every picture is slow, it catches up in the end.
        let mut sum = 0.0;
        for _ in 0..10 {
            now += 5.0 * FRAME;
            sum += c.next(now, FRAME);
        }
        assert!(
            (sum - (50.0 * FRAME - (SPARE - 2.0 * FRAME))).abs() < 1e-6,
            "{sum}"
        );
    }

    #[test]
    fn counts_all_of_a_short_movement() {
        // Frame 6 is seen at refresh 100, 7 at 103, and then one at each. Windows tells two frames later.
        let seen = |frame: u32| if frame == 6 { 100 } else { 96 + frame };
        let tells = |frame: u32| {
            shown(frame, seen(frame)).map(|s| Shown {
                ticks: s.refresh as i64 * 1000,
                ..s
            })
        };
        let handed = |frame: u32| (seen(frame) as f64 - 1.5) * FRAME;
        let mut p = Pace::default();
        p.start_short(5);
        for frame in 6..=12 {
            p.frame(handed(frame), tells((frame - 2).max(5)), 60_000.0, FRAME);
        }
        let mut other = p;
        assert!(other.waits());
        // Nothing was drawn since then.
        other.ends(tells(12), 60_000.0, FRAME);
        let s = other.summary();
        assert_eq!((s.refreshes, s.missed), (8, 2));
        assert!((s.longest - 3.0 * FRAME).abs() < 1e-9 && !other.waits());

        // Much was drawn since then.
        let mut p = Pace::default();
        p.start_short(5);
        for frame in 6..=12 {
            p.frame(handed(frame), tells((frame - 2).max(5)), 60_000.0, FRAME);
        }
        p.ends(tells(40), 60_000.0, FRAME);
        let s = p.summary();
        assert_eq!((s.refreshes, s.missed), (8, 2));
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
