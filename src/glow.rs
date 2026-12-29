//! What the mouse is on gets lighter within a moment and darker again after it. How far that is, for everything that is not at
//! rest. Nothing is kept for anything else.

use std::time::{Duration, Instant};

const COMES: f32 = 0.07;
const GOES: f32 = 0.16;
/// What was asked for now is seen one refresh later, so it has begun by then.
const AHEAD: f32 = 0.016;
/// So many can be on their way out. A quick mouse leaves more behind, of which the oldest have hardly any light left.
const MOST: usize = 12;

#[derive(Clone, Debug)]
pub struct Glow<T> {
    on: Option<T>,
    /// How much of its light it has.
    light: f32,
    going: Vec<(T, f32)>,
    at: Option<Instant>,
    /// Everything takes so many times as long.
    slowed: f32,
    /// It comes quickly at first, and the last of it goes slowly.
    bent: bool,
}

impl<T> Default for Glow<T> {
    fn default() -> Self {
        Glow {
            slowed: 1.0,
            bent: false,
            on: None,
            light: 1.0,
            going: Vec::new(),
            at: None,
        }
    }
}

impl<T: Copy + PartialEq> Glow<T> {
    pub fn slowed(times: f32) -> Self {
        Glow {
            slowed: times,
            ..Glow::default()
        }
    }

    /// How long everything takes from now on, and whether it is `bent`.
    pub fn paced(&mut self, slowed: f32, bent: bool) {
        (self.slowed, self.bent) = (slowed, bent);
    }

    /// How much light something shows that comes, or goes.
    fn shows(&self, light: f32, comes: bool) -> f32 {
        let light = light.clamp(0.0, 1.0);
        match (self.bent, comes) {
            (false, _) => light,
            (true, true) => 1.0 - (1.0 - light) * (1.0 - light),
            (true, false) => light * light,
        }
    }

    /// What it has to be, on the way back, to show as much as now.
    fn turned(&self, light: f32, comes: bool) -> f32 {
        let shown = self.shows(light, !comes);
        match (self.bent, comes) {
            (false, _) => light,
            (true, true) => 1.0 - (1.0 - shown).sqrt(),
            (true, false) => shown.sqrt(),
        }
    }

    /// Before each picture: what the mouse is on. If nothing `fades`, all is at once as it will be.
    pub fn next(&mut self, now: Instant, on: Option<T>, fades: bool) {
        if !fades {
            (self.on, self.light) = (on, 1.0);
            self.going.clear();
            return;
        }
        // At rest nobody counts the time.
        let since = self.at.filter(|_| self.moves());
        let passed = since.map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        let passed = passed.as_secs_f32() / self.slowed;
        self.at = Some(now);
        self.light = (self.light + passed / COMES).min(1.0);
        self.going.retain_mut(|(_, light)| {
            *light -= passed / GOES;
            *light > 0.0
        });
        if on == self.on {
            return;
        }
        if let Some(left) = self.on.take() {
            let light = self.turned(self.light, false) - AHEAD / self.slowed / GOES;
            if light > 0.0 {
                self.going.push((left, light));
            }
        }
        let had = self.going.iter().position(|(t, _)| Some(*t) == on);
        let had = had.map_or(0.0, |n| self.going.remove(n).1);
        let had = self.turned(had, true);
        if self.going.len() > MOST {
            self.going.remove(0);
        }
        self.light = if on.is_some() {
            (had + AHEAD / self.slowed / COMES).min(1.0)
        } else {
            1.0
        };
        self.on = on;
    }

    /// Whether the next picture will be another one.
    pub fn moves(&self) -> bool {
        self.light < 1.0 || !self.going.is_empty()
    }

    /// How much light something has, from 0 to 1.
    pub fn of(&self, what: T) -> f32 {
        if self.on == Some(what) {
            return self.shows(self.light, true);
        }
        let going = self.going.iter().find(|(t, _)| *t == what);
        going.map_or(0.0, |(_, light)| self.shows(*light, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_round_without_a_jump() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut g = Glow::default();
        g.paced(10.0, true);
        g.next(at(0), Some(1), true);
        g.next(at(300), Some(1), true);
        let shown = g.of(1);
        assert!(shown > 0.6 && shown < 0.8, "{shown}");
        g.next(at(300), None, true);
        assert!((g.of(1) - shown).abs() < 0.2);
        g.next(at(500), None, true);
        let shown = g.of(1);
        g.next(at(500), Some(1), true);
        assert!(g.of(1) >= shown && g.of(1) < shown + 0.4);
    }

    #[test]
    fn comes_quickly_and_goes_slowly() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut g = Glow::default();
        g.next(at(0), Some(1), true);
        // The first picture shows something of it already.
        assert!((0.2..0.3).contains(&g.of(1)) && g.moves());
        g.next(at(60), Some(1), true);
        assert_eq!((g.of(1), g.moves()), (1.0, false));
        // However long it rested there.
        g.next(at(9000), Some(2), true);
        assert!(g.of(1) > 0.85 && g.of(2) < 0.3);
        g.next(at(9070), Some(2), true);
        assert!((0.4..0.6).contains(&g.of(1)) && g.of(2) == 1.0);
        // Back to the first one, which still has some light.
        let left = g.of(1);
        g.next(at(9070), Some(1), true);
        assert!(g.of(1) > left && g.of(2) > 0.85);
        g.next(at(9300), None, true);
        assert!(g.of(1) > 0.85 && g.of(2) == 0.0);
        g.next(at(9500), None, true);
        assert_eq!((g.of(1), g.moves()), (0.0, false));
    }

    #[test]
    fn without_fading_all_is_there_at_once() {
        let now = Instant::now();
        let mut g = Glow::default();
        g.next(now, Some(1), true);
        g.next(now, Some(2), false);
        assert_eq!((g.of(1), g.of(2), g.moves()), (0.0, 1.0, false));
        g.next(now, None, false);
        assert_eq!((g.of(2), g.moves()), (0.0, false));
        // A quick mouse does not leave more and more behind.
        for n in 0..1000 {
            g.next(now, Some(n), true);
        }
        assert!(g.going.len() <= MOST + 1);
    }
}
