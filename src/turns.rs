//! Which operations go on and which wait. For now those that can take long go one after the other,
//! because Windows shows them all in one window. Later they shall go on at the same time (see
//! `PLAN.md`), and then this is what gets replaced.

use std::collections::VecDeque;

/// `T` is what it takes to start an operation. Each has a number, and later ones have higher ones.
pub struct Turns<T> {
    /// Whether it is one of those that go one after the other.
    going_on: Vec<(u64, bool)>,
    waiting: VecDeque<(u64, T)>,
}

impl<T> Default for Turns<T> {
    fn default() -> Self {
        Turns {
            going_on: Vec::new(),
            waiting: VecDeque::new(),
        }
    }
}

impl<T> Turns<T> {
    /// Whether one more of those that go one after the other would have to wait.
    pub fn busy(&self) -> bool {
        !self.waiting.is_empty() || self.going_on.iter().any(|g| g.1)
    }

    /// Gives `work` back if it may start now. Otherwise it comes back from `end` or `cancel`.
    pub fn add(&mut self, id: u64, in_turn: bool, work: T) -> Option<T> {
        if in_turn && self.busy() {
            self.waiting.push_back((id, work));
            return None;
        }
        self.going_on.push((id, in_turn));
        Some(work)
    }

    /// One is over. Returns the one that starts now, if any.
    pub fn end(&mut self, id: u64) -> Option<(u64, T)> {
        self.going_on.retain(|g| g.0 != id);
        if self.going_on.iter().any(|g| g.1) {
            return None;
        }
        let next = self.waiting.pop_front()?;
        self.going_on.push((next.0, true));
        Some(next)
    }

    /// Takes away the one that would start last.
    pub fn cancel(&mut self) -> Option<(u64, T)> {
        self.waiting.pop_back()
    }

    pub fn waits(&self, id: u64) -> bool {
        self.waiting.iter().any(|w| w.0 == id)
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// What decides which operation undoing takes next. Every operation has a number, and later ones have higher ones.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Next {
    /// Something else comes first: files that still wait to be pasted, or a step that is just being undone.
    pub first: bool,
    /// The latest that goes on or waits.
    pub going_on: Option<u64>,
    /// The latest that is done and can be undone.
    pub done: Option<u64>,
}

impl Next {
    pub fn id(self) -> Option<u64> {
        self.going_on.max(self.done).filter(|_| !self.first)
    }

    /// Whether undoing now would undo exactly this one, which is done.
    pub fn is(self, about: u64) -> bool {
        self.done == Some(about) && self.id() == Some(about)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoing_what_a_message_is_about() {
        let done = Next {
            done: Some(2),
            ..Next::default()
        };
        assert!(done.is(2) && !done.is(1) && !done.is(3));
        // An older one that takes long still goes on. Undoing takes the newer one all the same.
        let older = Next {
            going_on: Some(1),
            ..done
        };
        assert!(older.is(2));
        // A newer one goes on or waits, and undoing would be for that.
        let newer = Next {
            going_on: Some(3),
            ..done
        };
        assert_eq!(newer.id(), Some(3));
        assert!(!newer.is(2) && !newer.is(3));
        let first = Next {
            first: true,
            ..done
        };
        assert!(first.id().is_none() && !first.is(2));
        // Nothing was done, or it has been undone already.
        assert!(!Next::default().is(0) && Next::default().id().is_none());
    }

    #[test]
    fn one_after_the_other() {
        let mut turns = Turns::default();
        assert_eq!(turns.add(1, true, "copy"), Some("copy"));
        assert_eq!(turns.add(2, true, "delete"), None);
        // A new name does not wait, and its end does not let others start.
        assert_eq!(turns.add(3, false, "rename"), Some("rename"));
        assert_eq!(turns.add(4, true, "move"), None);
        assert_eq!(turns.end(3), None);
        assert_eq!(turns.waiting(), 2);
        assert_eq!(turns.end(1), Some((2, "delete")));
        assert_eq!(turns.end(2), Some((4, "move")));
        assert_eq!(turns.end(4), None);
        assert!(!turns.busy());
    }

    #[test]
    fn cancelled() {
        let mut turns = Turns::default();
        turns.add(1, true, "copy");
        turns.add(2, true, "delete");
        turns.add(3, true, "move");
        assert!(turns.waits(3) && !turns.waits(1));
        assert_eq!(turns.cancel(), Some((3, "move")));
        assert_eq!(turns.end(1), Some((2, "delete")));
        // What goes on already cannot be cancelled here.
        assert_eq!(turns.cancel(), None);
        assert!(turns.busy());
    }

    #[test]
    fn a_name_does_not_hold_others_up() {
        let mut turns = Turns::default();
        turns.add(1, false, "rename");
        assert_eq!(turns.add(2, true, "copy"), Some("copy"));
        assert_eq!(turns.add(3, true, "delete"), None);
        assert_eq!(turns.end(1), None);
        assert_eq!(turns.end(2), Some((3, "delete")));
    }
}
