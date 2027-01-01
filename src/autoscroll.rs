//! Scrolling with the middle button: towards the mouse, and faster the farther it is from where the button went down.
//! How fast is taken from Glint (`autoscroll.rs`), Copyright (c) 2025-2026 Shadi Sadi, MIT licence: see `licences/glint.txt`.

/// So near to where it began, nothing moves.
const REST: f32 = 12.0;
/// In a second.
const FASTEST: f32 = 8000.0;
/// A press that moves less is a click.
const CLICK: f32 = 5.0;

/// How far to scroll in a second when the mouse is so far below, or above, where the button went down.
pub fn speed(down: f32) -> f32 {
    let past = (down.abs() - REST).max(0.0);
    (past * (4.0 + past / 20.0)).min(FASTEST).copysign(down)
}

/// What letting go of the button means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Let {
    /// It was a click.
    Clicked,
    /// The mouse was moved, so that is all.
    Ended,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// The button is down.
    Held { moved: bool },
    /// It was a click, and only the mouse says where to go until something ends it.
    Free,
}

#[derive(Clone, Copy, Debug)]
pub struct Autoscroll {
    /// The pane that scrolls.
    pub pane: usize,
    pub from: (f32, f32),
    at: (f32, f32),
    state: State,
}

impl Autoscroll {
    pub fn new(pane: usize, from: (f32, f32)) -> Autoscroll {
        Autoscroll {
            pane,
            from,
            at: from,
            state: State::Held { moved: false },
        }
    }

    pub fn mouse(&mut self, x: f32, y: f32) {
        self.at = (x, y);
        if let State::Held { moved } = &mut self.state {
            *moved |= (x - self.from.0).hypot(y - self.from.1) >= CLICK;
        }
    }

    pub fn is_held(&self) -> bool {
        matches!(self.state, State::Held { .. })
    }

    pub fn let_go(&self) -> Let {
        match self.state {
            State::Held { moved: false } => Let::Clicked,
            State::Held { moved: true } => Let::Ended,
            State::Free => Let::Nothing,
        }
    }

    /// Goes on without the button.
    pub fn go_on(&mut self) {
        self.state = State::Free;
    }

    /// Whether to show where it began. Not for what is probably a click on a folder.
    pub fn shows(&self) -> bool {
        self.state != State::Held { moved: false }
    }

    pub fn speed(&self) -> f32 {
        match self.shows() {
            true => speed(self.at.1 - self.from.1),
            false => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rests_near_the_start_and_is_faster_farther_away() {
        for down in [0.0, 5.0, -5.0, REST, -REST] {
            assert_eq!(speed(down), 0.0);
        }
        // A few lines in a second at first, so that what goes by can be read.
        assert!((20.0..100.0).contains(&speed(REST + 10.0)));
        assert_eq!(speed(-60.0), -speed(60.0));
        let mut last = 0.0;
        for down in 13..400 {
            let now = speed(down as f32);
            assert!(now > last || now == FASTEST);
            last = now;
        }
        assert_eq!(speed(1e6), FASTEST);
    }

    #[test]
    fn a_click_goes_on_and_a_drag_ends() {
        let mut a = Autoscroll::new(0, (100.0, 100.0));
        a.mouse(102.0, 103.0);
        assert!(a.is_held() && !a.shows());
        assert_eq!(a.let_go(), Let::Clicked);
        a.go_on();
        assert!(a.shows() && !a.is_held());
        a.mouse(100.0, 150.0);
        assert!(a.speed() > 0.0);
        assert_eq!(a.let_go(), Let::Nothing);

        let mut a = Autoscroll::new(0, (100.0, 100.0));
        a.mouse(100.0, 40.0);
        assert!(a.speed() < 0.0);
        // Back at the start it is still no click.
        a.mouse(100.0, 100.0);
        assert_eq!((a.speed(), a.let_go()), (0.0, Let::Ended));
    }
}
