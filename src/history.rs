//! Back and forward.

use crate::listing::Location;
use crate::view::Place;

#[derive(Clone, Debug)]
pub struct Visit {
    pub location: Location,
    /// What was at the top; `None` when we have not been there yet.
    pub place: Option<Place>,
    /// Its path from here, which is just its name unless it is a result.
    pub selected: Option<Vec<u16>>,
    /// When this is not the folder itself but what was found in and below it.
    pub search: Option<Search>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub text: Vec<u16>,
    /// Tells whether results that were kept are the ones of this search.
    pub id: u64,
}

impl Visit {
    pub fn new(location: Location) -> Self {
        Visit {
            location,
            place: None,
            selected: None,
            search: None,
        }
    }
}

const LIMIT: usize = 200;

pub struct History {
    visits: Vec<Visit>,
    at: usize,
}

impl History {
    pub fn new(first: Visit) -> Self {
        History {
            visits: vec![first],
            at: 0,
        }
    }

    pub fn current(&self) -> &Visit {
        &self.visits[self.at]
    }

    pub fn current_mut(&mut self) -> &mut Visit {
        &mut self.visits[self.at]
    }

    /// Where `back` leads.
    pub fn before(&self) -> Option<&Visit> {
        self.visits.get(self.at.checked_sub(1)?)
    }

    pub fn go(&mut self, visit: Visit) {
        self.visits.truncate(self.at + 1);
        self.visits.push(visit);
        if self.visits.len() > LIMIT {
            self.visits.remove(0);
        }
        self.at = self.visits.len() - 1;
    }

    /// Leaves a place that is gone, forgetting everything else that went with it, so that going
    /// back never leads there again.
    pub fn leave(&mut self, to: Visit, gone: impl Fn(&Location) -> bool) {
        self.visits[self.at] = to;
        let mut kept: Vec<Visit> = Vec::with_capacity(self.visits.len());
        let mut at = 0;
        for (i, visit) in self.visits.drain(..).enumerate() {
            let same = |v: &Visit| v.location == visit.location && v.search == visit.search;
            let again = kept.last().is_some_and(same);
            if !again && !gone(&visit.location) {
                kept.push(visit);
            }
            if i == self.at {
                at = kept.len() - 1;
            }
        }
        (self.visits, self.at) = (kept, at);
    }

    /// Lets every place be another one: `new` says where it is now, if it has moved.
    pub fn follow(&mut self, new: impl Fn(&Location) -> Option<Location>) {
        for visit in &mut self.visits {
            if let Some(location) = new(&visit.location) {
                visit.location = location;
            }
        }
    }

    pub fn can_back(&self) -> bool {
        self.at > 0
    }

    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.visits.len()
    }

    pub fn back(&mut self) -> bool {
        let ok = self.can_back();
        self.at -= ok as usize;
        ok
    }

    pub fn forward(&mut self) -> bool {
        let ok = self.can_forward();
        self.at += ok as usize;
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Visit {
        Visit::new(Location::Folder(s.into()))
    }

    #[test]
    fn a_new_folder_drops_the_forward_part() {
        let mut h = History::new(v("a"));
        assert!(!h.back() && !h.forward());
        h.go(v("b"));
        h.go(v("c"));
        assert!(h.back() && h.back());
        assert_eq!(h.current().location, v("a").location);
        h.go(v("d"));
        assert!(!h.can_forward());
        assert!(h.back());
        assert_eq!(h.current().location, v("a").location);
    }

    #[test]
    fn leaving_a_removed_drive_forgets_it() {
        let gone = |l: &Location| l.drive() == Some('F');
        let drives = || Visit::new(Location::Drives);
        let mut h = History::new(v(r"C:\a"));
        for place in [r"F:\", r"F:\x", r"C:\b", r"F:\y"] {
            h.go(v(place));
        }
        h.back();
        h.back(); // at F:\x, with C:\b ahead
        h.leave(drives(), gone);
        assert_eq!(h.current().location, Location::Drives);
        assert!(h.forward() && h.current().location == v(r"C:\b").location);
        assert!(!h.can_forward());
        assert!(h.back() && h.back() && h.current().location == v(r"C:\a").location);
        assert!(!h.can_back());

        // Coming from the list of drives, it does not appear twice.
        let mut h = History::new(drives());
        h.go(v(r"F:\"));
        h.leave(drives(), gone);
        assert!(!h.can_back() && !h.can_forward());
        assert_eq!(h.current().location, Location::Drives);
    }

    #[test]
    fn stays_within_its_limit() {
        let mut h = History::new(v("start"));
        for i in 0..1000 {
            h.go(v(&i.to_string()));
        }
        assert_eq!(h.visits.len(), LIMIT);
        assert_eq!(h.current().location, v("999").location);
    }
}
