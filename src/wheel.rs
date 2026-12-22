//! Telling a touchpad from a mouse wheel, since Windows sends the same message for both.

/// How far a touchpad scrolls compared to a mouse wheel for the same step.
pub const TOUCHPAD_SPEED: f64 = 0.6;

/// How far one line scrolls with a mouse wheel. Windows says how many lines one click is, and that
/// is usually 3.
pub const LINE: f64 = 30.0;
/// The same for a touchpad.
pub const TOUCHPAD_LINE: f64 = 36.0;

/// One click of a mouse wheel, as Windows counts.
pub const NOTCH: i32 = 120;

/// Steps closer together than this, in milliseconds, belong to the same movement.
const SAME_MOVEMENT: u32 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub touchpad: bool,
    pub delta: i32,
    /// When, in milliseconds since some moment. It may wrap around.
    pub time: u32,
}

/// `known_touchpad` is what Windows says about the device. It is only trusted when it says yes:
/// it is not documented whether every touchpad is reported as one.
pub fn step(last: Option<Step>, delta: i32, time: u32, known_touchpad: bool) -> Step {
    // Touchpads send many small steps. One of them can happen to be a whole notch.
    let continues = last.is_some_and(|l| l.touchpad && time.wrapping_sub(l.time) < SAME_MOVEMENT);
    Step {
        touchpad: known_touchpad || delta % NOTCH != 0 || continues,
        delta,
        time,
    }
}

impl Step {
    /// How far to scroll, given the distance for one click of a mouse wheel.
    pub fn distance(&self, notch: f64) -> f64 {
        let speed = if self.touchpad { TOUCHPAD_SPEED } else { 1.0 };
        -(self.delta as f64) / NOTCH as f64 * notch * speed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_wheel_keeps_its_speed() {
        let a = step(None, -120, 1000, false);
        let b = step(Some(a), -240, 1010, false);
        assert_eq!((a.touchpad, a.distance(108.0)), (false, 108.0));
        assert_eq!((b.touchpad, b.distance(108.0)), (false, 216.0));
    }

    #[test]
    fn a_touchpad_is_slower_even_when_a_step_is_a_whole_notch() {
        let a = step(None, 30, u32::MAX - 5, false);
        assert!(a.touchpad && (a.distance(100.0) + 15.0).abs() < 1e-9);
        let b = step(Some(a), 120, 10, false);
        assert!(b.touchpad, "the clock wrapped around in between");
        // Later, a whole notch is a mouse again, unless Windows knows better.
        assert!(!step(Some(b), 120, 1000, false).touchpad);
        assert!(step(None, 120, 1000, true).touchpad);
    }
}
