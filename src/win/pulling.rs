//! `--bench <file> --sizes <folder>`: pulls the slider for the size of pictures from one end to the other and back, and says how long
//! each picture of the window took to make. Then it stays at the largest size until all pictures are there.

use std::time::{Duration, Instant};

use super::{App, photos, system};

const STEPS: usize = 120;
/// Longer than this nobody would wait for the pictures of one screen.
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Pulling {
    took: Vec<f64>,
    /// Since the slider was let go at the largest size.
    since: Option<Instant>,
    /// The first moment without missing pictures.
    full: Option<Duration>,
}

impl App {
    /// Goes on with it. Returns whether there is more to come.
    pub fn bench_pulls(&mut self) -> bool {
        let Some(mut b) = self.bench.as_mut().and_then(|b| b.pulling.take()) else {
            return false;
        };
        let Some(s) = self.frame().slider() else {
            return false;
        };
        if b.took.len() < STEPS {
            let started = Instant::now();
            // To the right end, back, and to the right end again.
            let part = (b.took.len() * 3) as f32 / STEPS as f32;
            let part = if part as u32 == 1 {
                2.0 - part
            } else {
                part.fract()
            };
            if b.took.is_empty() {
                self.slider_down(s.x);
            }
            let last = b.took.len() + 1 == STEPS;
            self.slide(s.x + if last { 1.0 } else { part } * s.w);
            self.fit();
            let before = started.elapsed().as_secs_f64() * 1000.0;
            self.paint();
            b.took.push(before + self.stats.frame);
        } else if let Some(since) = b.since {
            let passed = since.elapsed();
            if passed > Duration::from_millis(400) {
                let missing = self.renderer.as_ref().map_or(0, |r| r.missing.0);
                if missing == 0 && b.full.is_none() {
                    b.full = Some(passed);
                }
                if b.full.is_some_and(|f| passed > f + Duration::from_secs(2)) || passed > PATIENCE
                {
                    let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
                    b.took.sort_by(f64::total_cmp);
                    let kept = self.renderer.as_ref().map_or(0, |r| r.thumbs_kept().1);
                    let grid = &self.tabs.now.pane().view.grid;
                    let report = format!(
                        "sizes: pulling the slider, a picture of the window took {:.1} ms typically and {:.1} ms at most\n\
                         sizes: at {} all pictures were there after {:.0} ms\n\
                         sizes: memory: {:.1} MB, thumbnails {:.1} MB, the process that makes new ones {:.1} MB\n",
                        b.took[STEPS / 2],
                        b.took[STEPS - 1],
                        grid.size(),
                        b.full.unwrap_or(passed).as_secs_f64() * 1000.0,
                        mb(system::memory()),
                        mb(kept),
                        mb(photos::memory()),
                    );
                    self.bench.as_mut().unwrap().report += &report;
                    return false;
                }
            }
            // The usual loop draws when something has come.
            if self.moving.changed.get() {
                self.paint();
            }
            std::thread::sleep(Duration::from_millis(2));
        } else {
            self.controls.sliding = None;
            b.since = Some(Instant::now());
        }
        self.bench.as_mut().unwrap().pulling = Some(b);
        true
    }
}
