//! `--bench <file> --preview`: shows every file of the folder in the preview pane, one after the
//! other, plays those that can be played, and says how long everything took and how much memory.

use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::{
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT,
};

use super::super::{App, system};
use super::Contents;

/// Between two items, so that each is loaded at once, as after a short rest.
const PAUSE: Duration = Duration::from_millis(300);
const AT_MOST: Duration = Duration::from_secs(12);
const PLAYS: Duration = Duration::from_millis(1500);
/// Windows takes back the memory of pictures a few seconds after they are gone.
const AFTER: Duration = Duration::from_secs(6);
/// The pause between two items while an arrow key is held, and how many there are.
const HELD: Duration = Duration::from_millis(33);
const PRESSES: usize = 60;

pub struct Bench {
    step: Step,
    since: Instant,
    item: usize,
    before: (usize, u64),
    most: (usize, usize, u64),
    /// Where the video was when it was paused.
    at: f64,
    worst: f64,
    pub report: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Start,
    Pause,
    Shown,
    FirstFrame,
    Playing,
    Paused,
    Sought,
    Held(usize),
    Closed,
}

impl Bench {
    pub fn new() -> Self {
        Bench {
            step: Step::Start,
            since: Instant::now(),
            item: 0,
            before: (0, 0),
            most: (0, 0, 0),
            at: 0.0,
            worst: 0.0,
            report: String::new(),
        }
    }

    fn go(&mut self, step: Step) {
        (self.step, self.since) = (step, Instant::now());
    }
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1_048_576.0
}

impl App {
    /// Returns false when everything is measured.
    pub fn bench_preview(&mut self, b: &mut Bench) -> bool {
        let passed = b.since.elapsed();
        let ms = passed.as_secs_f64() * 1000.0;
        let graphics = self.renderer.as_ref().map_or(0, |r| r.graphics_memory());
        b.most.0 = b.most.0.max(system::memory());
        b.most.1 = b.most.1.max(self.preview.memory());
        b.most.2 = b.most.2.max(graphics);
        let count = self.tabs.now.panes[0].view.items.len();
        let (at, playing) = match &self.preview.contents {
            Contents::Player(p) => (p.at, p.playing),
            _ => (0.0, false),
        };
        match b.step {
            Step::Start => {
                self.paint();
                b.before = (system::memory(), graphics);
                self.preview.open = true;
                self.paint();
                b.go(Step::Pause);
            }
            Step::Pause if passed > PAUSE => {
                if b.item == count {
                    b.go(Step::Held(0));
                } else {
                    self.preview_select(b.item);
                    b.go(Step::Shown);
                }
            }
            Step::Shown if self.preview.shown_after.is_some() || passed > AT_MOST => {
                let took = self.preview.shown_after.map(|t| t.as_secs_f64() * 1000.0);
                let took = took.map_or("never".into(), |ms| format!("after {ms:.0} ms"));
                let name = self.preview.subject.as_ref().map(|s| s.title.clone());
                b.report += &format!(
                    "preview: {}: {} shown {took}, helper {:.1} MB\n",
                    String::from_utf16_lossy(&name.unwrap_or_default()),
                    self.preview.described(),
                    mb(self.preview.memory()),
                );
                b.item += 1;
                self.preview.frames = 0;
                if self.play_or_pause() {
                    b.go(Step::FirstFrame);
                } else {
                    b.go(Step::Pause);
                }
            }
            Step::FirstFrame if matches!(self.preview.contents, Contents::Plain(_)) => {
                b.report += &format!("preview:   does not play: {}\n", self.preview.described());
                b.go(Step::Pause);
            }
            Step::FirstFrame if self.preview.frames > 0 || at > 0.05 || passed > AT_MOST => {
                b.report += &format!("preview:   plays after {ms:.0} ms\n");
                self.preview.frames = 0;
                b.at = at;
                b.go(Step::Playing);
            }
            Step::Playing if passed > PLAYS => {
                b.report += &format!(
                    "preview:   in {ms:.0} ms: {} frames, {:.2} s further, helper {:.1} MB, {}\n",
                    self.preview.frames,
                    at - b.at,
                    mb(self.preview.memory()),
                    self.preview.described(),
                );
                if playing {
                    self.play_or_pause();
                }
                b.go(Step::Paused);
            }
            Step::Paused if passed > PAUSE * 2 => {
                let still = if playing { "still plays" } else { "paused" };
                b.report += &format!("preview:   {still} at {at:.2} s\n");
                self.preview.frames = 0;
                self.preview_seek_to(0.5);
                b.go(Step::Sought);
            }
            Step::Sought if passed > PAUSE * 2 => {
                b.report += &format!(
                    "preview:   after going to 0.50 s: at {at:.2} s, {} new frames\n",
                    self.preview.frames
                );
                b.go(Step::Pause);
            }
            Step::Held(n) if passed > HELD => {
                if n == PRESSES || count == 0 {
                    b.report += &format!(
                        "preview: holding an arrow key: a frame took {:.1} ms at most\n",
                        b.worst
                    );
                    self.toggle_preview();
                    b.go(Step::Closed);
                } else {
                    self.preview_select(n % count);
                    b.worst = b.worst.max(self.stats.frame);
                    b.go(Step::Held(n + 1));
                }
            }
            Step::Closed if passed > AFTER => {
                b.report += &format!(
                    "preview: memory: {:.1} MB before, {:.1} MB at most, {:.1} MB after closing\n\
                     preview: memory of the helper: {:.1} MB at most, {:.1} MB after closing\n\
                     preview: memory for graphics: {:.1} MB before, {:.1} MB at most, {:.1} MB after closing\n",
                    mb(b.before.0),
                    mb(b.most.0),
                    mb(system::memory()),
                    mb(b.most.1),
                    mb(self.preview.memory()),
                    mb(b.before.1 as usize),
                    mb(b.most.2 as usize),
                    mb(graphics as usize),
                );
                return false;
            }
            // Until something arrives.
            _ => unsafe {
                MsgWaitForMultipleObjectsEx(None, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            },
        }
        true
    }

    fn preview_select(&mut self, i: usize) {
        self.tabs.now.panes[0].view.selected = Some(i);
        self.selection_changed(0, false);
        self.paint();
    }
}
