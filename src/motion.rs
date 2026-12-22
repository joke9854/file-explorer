//! Smooth scrolling: the curve of a movement, a clock that follows the screen, and a record of
//! how evenly the frames were really shown. Times are in seconds.

use std::collections::VecDeque;

/// How long one movement takes. Browsers take 0.15 to 0.2 s for one click of a mouse wheel.
const LENGTH: f64 = 0.2;
/// Closer than this counts as arrived, so that the end does not creep.
const ARRIVED: f64 = 0.5;

/// A movement that keeps the speed it starts with, speeds up briefly, and slows down to a stop.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    from: f64,
    distance: f64,
    /// At the start, per second.
    speed: f64,
    length: f64,
    at: f64,
}

impl Glide {
    /// `speed` is the one of the movement before, or 0.
    pub fn new(from: f64, to: f64, speed: f64) -> Self {
        let distance = to - from;
        // After a change of direction it never goes the wrong way first.
        let speed = if speed * distance > 0.0 { speed } else { 0.0 };
        // Being fast already means arriving sooner. Any longer, and it would overshoot.
        let length = if speed == 0.0 {
            LENGTH
        } else {
            LENGTH.min(4.0 * distance / speed)
        };
        Glide {
            from,
            distance,
            speed,
            length,
            at: 0.0,
        }
    }

    /// Moves on, and returns the new place, or nothing at the end.
    pub fn tick(&mut self, seconds: f64) -> Option<f64> {
        self.at += seconds.max(0.0);
        let u = self.at / self.length;
        if u.is_nan() || u >= 1.0 {
            return None;
        }
        // The speed is this one's derivative: 12 u (1 - u)^2, which is highest after a third of
        // the time, plus the speed from before, which fades out.
        let curve = u * u * (6.0 - 8.0 * u + 3.0 * u * u);
        let place = self.distance * curve + self.speed * self.length * u * (1.0 - u).powi(3);
        let left = (self.distance - place).abs();
        (u < 0.5 || left >= ARRIVED).then_some(self.from + place)
    }

    pub fn speed(&self) -> f64 {
        let u = self.at / self.length;
        if u.is_nan() || u >= 1.0 {
            return 0.0;
        }
        let rest = (1.0 - u) * (1.0 - u);
        self.distance / self.length * 12.0 * u * rest + self.speed * rest * (1.0 - 4.0 * u)
    }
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

    /// The window is on another screen.
    pub fn forget_screen(&mut self) {
        self.measured = None;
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

    /// Follows a movement of these clicks of the wheel, each at a time and with a distance.
    fn follow(clicks: &[(f64, f64)], frame: impl Fn(usize) -> f64) -> Vec<(f64, f64)> {
        let (mut place, mut target, mut now) = (0.0, 0.0, 0.0);
        let mut glide: Option<Glide> = None;
        let mut clicks = clicks.iter().peekable();
        let mut out = vec![(0.0, 0.0)];
        for n in 0.. {
            while let Some(c) = clicks.next_if(|c| c.0 <= now + 1e-9) {
                target += c.1;
                let speed = glide.map_or(0.0, |g| g.speed());
                glide = Some(Glide::new(place, target, speed));
            }
            now += frame(n);
            if let Some(g) = &mut glide {
                match g.tick(frame(n)) {
                    Some(p) => place = p,
                    None => (place, glide) = (target, None),
                }
            } else if clicks.peek().is_none() {
                break;
            }
            out.push((now, place));
        }
        out
    }

    fn steps(path: &[(f64, f64)]) -> Vec<f64> {
        path.windows(2).map(|w| w[1].1 - w[0].1).collect()
    }

    #[test]
    fn one_click_speeds_up_briefly_and_ends_cleanly() {
        let path = follow(&[(0.0, 108.0)], |_| FRAME);
        let s = steps(&path);
        let top = (0..s.len()).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap();
        assert!((2..=5).contains(&top), "{s:?}");
        assert!(s[..top].is_sorted(), "{s:?}");
        assert!(s[top..].is_sorted_by(|a, b| a >= b), "{s:?}");
        // It reacts at once, and most is done soon.
        assert!(s[0] > 2.0, "{s:?}");
        assert!(path[8].1 > 0.8 * 108.0, "{path:?}");
        assert!(path.len() <= 14 && path.last().unwrap().1 == 108.0);
        // Hardly any steps too small to be seen as movement.
        assert!(
            s.iter().filter(|s| **s > 0.0 && **s < 1.0).count() <= 1,
            "{s:?}"
        );
    }

    #[test]
    fn more_clicks_keep_the_speed() {
        for apart in [0.03, 0.05, 0.08, 0.12] {
            let clicks: Vec<_> = (0..20).map(|n| (n as f64 * apart, 108.0)).collect();
            let path = follow(&clicks, |_| 1.0 / 240.0);
            assert_eq!(path.last().unwrap().1, 2160.0);
            let s = steps(&path);
            assert!(s.iter().all(|s| *s >= 0.0), "{apart}: {s:?}");
            // No jolt: from one 240th of a second to the next the speed changes only a little.
            let top = s.iter().copied().fold(0.0, f64::max);
            for w in s.windows(2) {
                assert!((w[1] - w[0]).abs() <= 0.16 * top, "{apart}: {w:?} of {top}");
            }
        }
    }

    #[test]
    fn turning_around_never_goes_the_wrong_way() {
        let path = follow(&[(0.0, 300.0), (0.1, -200.0)], |_| FRAME);
        let turn = path.iter().position(|p| p.0 > 0.1 + 1e-9).unwrap();
        let s = steps(&path);
        assert!(s[..turn - 1].iter().all(|s| *s >= 0.0), "{s:?}");
        assert!(s[turn..].iter().all(|s| *s <= 0.0), "{s:?}");
        assert_eq!(path.last().unwrap().1, 100.0);
    }

    #[test]
    fn uneven_frames_follow_the_same_curve() {
        let clicks = [(0.0, 108.0)];
        let even = follow(&clicks, |_| 0.001);
        let uneven = follow(&clicks, |n| [0.004, 0.03, 0.011, 0.05][n % 4]);
        for (now, place) in uneven {
            let near = even
                .iter()
                .min_by(|a, b| (a.0 - now).abs().total_cmp(&(b.0 - now).abs()));
            assert!((near.unwrap().1 - place).abs() < 1.0, "at {now}: {place}");
        }
    }

    #[test]
    fn a_fast_movement_never_overshoots_the_end() {
        for (distance, speed) in [
            (1.0, 9000.0),
            (50.0, 3000.0),
            (-30.0, -8000.0),
            (0.0, 500.0),
        ] {
            let mut g = Glide::new(0.0, distance, speed);
            let mut last = 0.0;
            while let Some(p) = g.tick(0.001) {
                assert!((p - last) * distance >= -1e-9 && p.abs() <= distance.abs() + 1e-9);
                last = p;
            }
        }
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
        p.forget_screen();
        assert_eq!(p.period(FRAME), FRAME);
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
