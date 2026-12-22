//! Back and forward.

use crate::listing::Location;

#[derive(Clone, Debug)]
pub struct Visit {
    pub location: Location,
    pub scroll: f64,
    pub selected: Option<Vec<u16>>,
}

impl Visit {
    pub fn new(location: Location) -> Self {
        Visit {
            location,
            scroll: 0.0,
            selected: None,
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

    pub fn go(&mut self, visit: Visit) {
        self.visits.truncate(self.at + 1);
        self.visits.push(visit);
        if self.visits.len() > LIMIT {
            self.visits.remove(0);
        }
        self.at = self.visits.len() - 1;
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
    fn stays_within_its_limit() {
        let mut h = History::new(v("start"));
        for i in 0..1000 {
            h.go(v(&i.to_string()));
        }
        assert_eq!(h.visits.len(), LIMIT);
        assert_eq!(h.current().location, v("999").location);
    }
}
