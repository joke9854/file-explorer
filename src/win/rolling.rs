//! `--bench <file> --scroll <folder>`: turns the wheel downwards through a folder, from its beginning and as fast as a person does,
//! and says how much of the screen had no thumbnail yet. For folders that are new to Windows.

use std::time::{Duration, Instant};

use super::{App, photos, system};
use file_explorer::wheel;

/// Clicks of the wheel, and how many come without a pause.
const CLICKS: usize = 120;
const TOGETHER: usize = 12;

pub struct Rolling {
    left: usize,
    next: Instant,
    last: Option<Instant>,
    /// In seconds: all of it, the time with more than half of the screen without thumbnails, and each moment times the part that
    /// had none.
    time: f64,
    bare: f64,
    lacking: f64,
    /// The most memory, of the window and of the process that makes thumbnails.
    memory: (usize, usize),
}

impl Default for Rolling {
    fn default() -> Self {
        Rolling {
            left: CLICKS,
            next: Instant::now(),
            last: None,
            time: 0.0,
            bare: 0.0,
            lacking: 0.0,
            memory: (0, 0),
        }
    }
}

impl App {
    /// Goes on with it. Returns whether there is more to come.
    pub fn bench_rolls(&mut self) -> bool {
        let Some(mut b) = self.bench.as_mut().and_then(|b| b.rolling.take()) else {
            return false;
        };
        let now = Instant::now();
        if let Some(last) = b.last.replace(now) {
            let passed = (now - last).as_secs_f64();
            let view = &self.tabs.now.pane().view;
            let all = view.grid.visible(view.scroll).len().max(1);
            let missing = self.renderer.as_ref().map_or(0, |r| r.missing.0);
            let part = missing as f64 / all as f64;
            b.time += passed;
            b.lacking += part * passed;
            if part > 0.5 {
                b.bare += passed;
            }
        }
        if b.left == 0 && !self.gliding() {
            let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
            let pace = self.pace_text();
            let [still, moving] = photos::threads();
            let report = format!(
                "scroll: {still} at a time, {moving} while it moves\n\
                 scroll: {:.0} % of the screen lacked thumbnails, and more than half of it for {:.0} % of the time\n\
                 scroll: {pace}\n\
                 scroll: memory: {:.1} MB at most, the process that makes new ones {:.1} MB at most\n",
                100.0 * b.lacking / b.time,
                100.0 * b.bare / b.time,
                mb(b.memory.0),
                mb(b.memory.1),
            );
            self.bench.as_mut().unwrap().report += &report;
            return false;
        }
        if b.left > 0 && now >= b.next {
            b.left -= 1;
            let pause = if b.left % TOGETHER == 0 { 500 } else { 60 };
            b.next = now + Duration::from_millis(pause);
            b.memory.0 = b.memory.0.max(system::memory());
            b.memory.1 = b.memory.1.max(photos::memory());
            self.glide(0, 3.0 * wheel::LINE);
            // As for a real click, so that the usual loop decides what is drawn next.
            self.redraw();
        } else if !self.glide_step() {
            if self.moving.changed.get() {
                self.paint();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.bench.as_mut().unwrap().rolling = Some(b);
        true
    }
}
