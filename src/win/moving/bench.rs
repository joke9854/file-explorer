//! `--bench <file> --moves <folder>`: opens and closes a folder in it, the preview and tabs, first without movement and then
//! with it, and says how soon everything was on screen and how evenly it moved.

use std::time::{Duration, Instant};

use super::super::{App, system};
use super::SEEN_BY_THEN;
use file_explorer::history::Visit;
use file_explorer::listing::{Column, Kind, Location};
use file_explorer::motion::{Pace, Summary};

/// Our own way moves nothing between list and grid.
const KINDS: [&str; 7] = [
    "a folder",
    "the preview",
    "a tab",
    "new pictures",
    "list and grid",
    "a group",
    "list and grid with groups",
];
/// From this one on, the files are in groups.
const WITH_GROUPS: usize = 5;
/// How often each is opened and closed again.
const TIMES: usize = 12;

#[derive(Default)]
pub struct Bench {
    /// So many things were done, the first half of them without movement.
    done: usize,
    asked: Option<Instant>,
    /// The folder, and the one it is in.
    folders: Option<(Location, Location)>,
    /// For each kind: how long until it was on screen, without and with movement, and how long drawing took while it moved,
    /// all in milliseconds.
    shown: [[Vec<f64>; 2]; KINDS.len()],
    frames: [Vec<f64>; KINDS.len()],
    pace: [Summary; KINDS.len()],
    /// The way that was still left when the new files could be seen well, for each step into the folder, in percent of their size.
    ways: [Vec<f64>; KINDS.len()],
    way: f64,
    /// Before, and the most while something moved, in bytes.
    graphics: (u64, u64),
}

impl Bench {
    /// Whether things move now.
    pub fn moves(&self) -> bool {
        // The last one of each half still belongs to it.
        self.done > KINDS.len() * TIMES * 2
    }

    /// The kind of the last thing done, and whether it moved.
    fn last(&self) -> (usize, usize) {
        let n = self.done.saturating_sub(1) / (TIMES * 2);
        (n % KINDS.len(), n / KINDS.len())
    }
}

impl App {
    /// Goes on with it. Returns whether there is more to come.
    pub fn bench_moves(&mut self) -> bool {
        let Some(bench) = self.bench.as_mut() else {
            return false;
        };
        let Some(mut b) = bench.moves.take() else {
            return false;
        };
        // Whoever asks meanwhile whether things move gets the right answer.
        bench.moves = Some(Bench {
            done: b.done,
            ..Bench::default()
        });
        let (kind, how) = b.last();
        let moving = self.moving();
        if moving {
            self.glide_step();
            if let Some(pose) = self.moving.moves.comes().filter(|p| p.solid > 0.6) {
                b.way = b.way.max((1.0 - pose.scale as f64) * 100.0);
            }
            b.frames[kind].push(self.stats.frame);
            let graphics = self.renderer.as_ref().map_or(0, |r| r.graphics_memory());
            b.graphics.1 = b.graphics.1.max(graphics);
        } else if self.moving.changed.get() {
            // Some of what a picture brings about asks for another one, so this goes on without it.
            self.paint();
        }
        if let Some(asked) = b.asked.take() {
            b.shown[kind][how].push(asked.elapsed().as_secs_f64() * 1000.0);
        }
        if self.moving() {
            self.bench.as_mut().unwrap().moves = Some(b);
            return true;
        }
        let way = std::mem::take(&mut b.way);
        if way > 0.0 {
            b.ways[kind].push(way);
        }
        if how == 1 {
            self.wait_until_seen();
            b.pace[kind] = self.moving.pace.summary();
        }
        if b.done == KINDS.len() * TIMES * 4 {
            let report = self.moves_report(b);
            let bench = self.bench.as_mut().unwrap();
            bench.report += &report;
            bench.moves = None;
            return false;
        }
        if b.done == 0 {
            let pane = self.tabs.now.pane();
            let first = (0..pane.view.items.len()).find(|&i| {
                pane.item(i)
                    .is_some_and(|(kind, _)| matches!(kind, Kind::Folder))
            });
            let folder = first.and_then(|i| pane.item(i));
            b.folders = folder.map(|f| (Location::Folder(f.1), pane.here().clone()));
            b.graphics.0 = self.renderer.as_ref().map_or(0, |r| r.graphics_memory());
        }
        let n = b.done;
        let grouped = n / (TIMES * 2) % KINDS.len() >= WITH_GROUPS;
        let pane = self.tabs.now.pane();
        if pane.sorts() || pane.order().group.is_some() != grouped {
            if !pane.sorts() {
                self.group_by(0, grouped.then_some(Column::Name));
            }
            self.bench.as_mut().unwrap().moves = Some(b);
            return true;
        }
        b.done += 1;
        let (kind, _) = b.last();
        if n % (TIMES * 2) == 0 {
            self.moving.pace = Pace::default();
        }
        b.asked = Some(Instant::now());
        let folders = b.folders.clone();
        self.bench.as_mut().unwrap().moves = Some(b);
        let opens = n % 2 == 0;
        match (kind, folders) {
            (0 | 3, Some((inside, around))) => {
                if kind == 3
                    && let Some(r) = self.renderer.as_mut().filter(|_| opens)
                {
                    r.forget_old(true);
                }
                let to = if opens { inside } else { around };
                self.go_in(0, Visit::new(to));
            }
            (0 | 3, None) => {}
            (1, _) => self.toggle_preview(),
            (4 | 6, _) => self.switch_view(),
            (5, _) => self.fold_one(0, 0),
            _ if opens => {
                let last = self.tabs.len();
                self.new_tab(last, Visit::new(Location::Home));
                self.show_tab(last);
            }
            _ => self.close_tab(self.tabs.at()),
        }
        self.redraw();
        true
    }

    /// So that all of the movement is counted before the next one.
    fn wait_until_seen(&mut self) {
        std::thread::sleep(Duration::from_millis(SEEN_BY_THEN as u64));
        self.moves_seen();
    }

    fn moves_report(&self, mut b: Bench) -> String {
        let middle = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            let last = v.last().copied().unwrap_or(0.0);
            (v.get(v.len() / 2).copied().unwrap_or(0.0), last)
        };
        let mut out = String::new();
        for (k, what) in KINDS.iter().enumerate() {
            let [still, moves] = &mut b.shown[k];
            let (still, moves) = (middle(still), middle(moves));
            let frame = middle(&mut b.frames[k]);
            let pace = &b.pace[k];
            out += &format!(
                "moves: {what}: on screen after {:.1} ms typical, {:.1} ms worst; without movement {:.1} ms, {:.1} ms\n\
                 moves: {what}: drawing a frame: {:.2} ms typical, {:.2} ms worst\n\
                 moves: {what}: {} of {} refreshes were missed, longest {:.0} ms\n",
                moves.0,
                moves.1,
                still.0,
                still.1,
                frame.0,
                frame.1,
                pace.missed,
                pace.refreshes,
                pace.longest * 1000.0,
            );
            let ways = middle(&mut b.ways[k]);
            if !b.ways[k].is_empty() {
                let least = b.ways[k][0];
                out += &format!(
                    "moves: {what}: {:.1} % of the size were still to come when the new files could be seen, typical, and {least:.1} % at least\n",
                    ways.0
                );
            }
        }
        let mb = |bytes: u64| bytes as f64 / 1_048_576.0;
        let now = self.renderer.as_ref().map_or(0, |r| r.graphics_memory());
        out + &format!(
            "moves: memory for graphics: {:.1} MB before, {:.1} MB at most, {:.1} MB afterwards\n\
             moves: old graphics objects: {}\n",
            mb(b.graphics.0),
            mb(b.graphics.1),
            mb(now),
            system::graphics_objects()
        )
    }
}
