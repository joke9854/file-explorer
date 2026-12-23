//! Which of many items are selected, one bit for each.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    bits: Vec<u64>,
    count: usize,
}

impl Marks {
    /// How many are marked.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn contains(&self, i: usize) -> bool {
        let bits = self.bits.get(i / 64);
        bits.is_some_and(|b| b >> (i % 64) & 1 == 1)
    }

    pub fn set(&mut self, i: usize, on: bool) {
        if self.contains(i) == on {
            return;
        }
        if self.bits.len() <= i / 64 {
            self.bits.resize(i / 64 + 1, 0);
        }
        self.bits[i / 64] ^= 1 << (i % 64);
        self.count = if on { self.count + 1 } else { self.count - 1 };
    }

    /// Marks these too.
    pub fn add(&mut self, range: std::ops::RangeInclusive<usize>) {
        range.for_each(|i| self.set(i, true));
    }

    /// Unmarks everything, and gives the memory back.
    pub fn clear(&mut self) {
        *self = Marks::default();
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.bits.iter().enumerate().flat_map(|(n, &bits)| {
            let some = |b: u64| (b != 0).then_some(b);
            // Taking away one from a number clears its lowest bit and sets those below.
            std::iter::successors(some(bits), move |b| some(b & (b - 1)))
                .map(move |b| n * 64 + b.trailing_zeros() as usize)
        })
    }

    /// The marked one that is nearest to this place.
    pub fn nearest(&self, i: usize) -> Option<usize> {
        self.iter().min_by_key(|m| m.abs_diff(i))
    }
}

impl FromIterator<usize> for Marks {
    fn from_iter<T: IntoIterator<Item = usize>>(all: T) -> Self {
        let mut marks = Marks::default();
        all.into_iter().for_each(|i| marks.set(i, true));
        marks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_counts() {
        let mut m = Marks::default();
        assert!(m.is_empty() && !m.contains(5) && m.nearest(3).is_none());
        for i in [0, 63, 64, 1000, 64] {
            m.set(i, true);
        }
        assert_eq!(m.len(), 4);
        assert_eq!(m.iter().collect::<Vec<_>>(), [0, 63, 64, 1000]);
        assert_eq!(m.nearest(70), Some(64));
        m.set(63, false);
        m.set(5000, false);
        assert_eq!(m.iter().collect::<Marks>().len(), 3);
        m.add(60..=64);
        assert_eq!(m.len(), 7);
        m.clear();
        assert_eq!(m, Marks::default());
    }
}
