//! Pictures that workers have finished. Handing one to the graphics takes time on the thread of the window, so while the page
//! moves only some are taken over before each frame, and the others wait for the next one.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::App;
use super::icons::{Origin, Picture, Want};
use super::thumbs::{Stamp, Thumb};

/// So much of a frame may go to them. At 75 frames a second there are 13 ms for everything.
const EACH_FRAME: Duration = Duration::from_millis(2);

#[derive(Default)]
pub struct Arriving {
    waiting: VecDeque<(Thumb, Stamp, Option<Picture>, Origin)>,
    /// While measuring: how many were taken over, how long that took in all, and the longest before one frame.
    count: usize,
    spent: Duration,
    longest: Duration,
    /// The most that waited for another frame.
    most: usize,
}

impl Arriving {
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Those that wait here must not be asked for again.
    pub fn without_waiting(&self, wants: &mut Vec<Want>) {
        if self.waiting.is_empty() {
            return;
        }
        let waits = |thumb: &Thumb, stamp: &Stamp| {
            let mut all = self.waiting.iter();
            all.any(|w| w.0 == *thumb && w.1 == *stamp)
        };
        wants.retain(|w| !matches!(w, Want::Thumb(thumb, stamp, _) if waits(thumb, stamp)));
    }

    pub fn text(&self) -> String {
        let ms = |t: Duration| t.as_secs_f64() * 1000.0;
        format!(
            "taking over a picture: {:.2} ms each, {:.1} ms at most before one frame, {} waited at most",
            ms(self.spent) / self.count.max(1) as f64,
            ms(self.longest),
            self.most
        )
    }
}

impl App {
    fn page_moves(&self) -> bool {
        self.gliding() || self.bench_scrolls()
    }

    pub fn thumb_comes(
        &mut self,
        thumb: Thumb,
        stamp: Stamp,
        picture: Option<Picture>,
        origin: Origin,
    ) {
        let arriving = &mut self.arriving;
        arriving.waiting.push_back((thumb, stamp, picture, origin));
        if !self.page_moves() {
            self.take_over();
        }
    }

    /// Call before every frame. At least one is taken each time, so all of them come.
    pub fn take_over(&mut self) {
        if self.arriving.is_empty() {
            return;
        }
        let (started, moves) = (Instant::now(), self.page_moves());
        while let Some((thumb, stamp, picture, origin)) = self.arriving.waiting.pop_front() {
            self.thumb_is(thumb, stamp, picture, origin);
            self.arriving.count += 1;
            if moves && started.elapsed() >= EACH_FRAME {
                break;
            }
        }
        let took = started.elapsed();
        let all = &mut self.arriving;
        all.spent += took;
        all.longest = all.longest.max(took);
        all.most = all.most.max(all.waiting.len());
    }
}
