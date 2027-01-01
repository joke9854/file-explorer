//! A cache with a limit in bytes that drops what was used longest ago.

use std::collections::HashMap;
use std::hash::Hash;

struct Slot<V> {
    value: V,
    bytes: usize,
    used: u64,
}

pub struct Cache<K, V> {
    slots: HashMap<K, Slot<V>>,
    limit: usize,
    bytes: usize,
    frame: u64,
}

impl<K: Hash + Eq + Clone, V> Cache<K, V> {
    pub fn new(limit: usize) -> Self {
        Cache {
            slots: HashMap::new(),
            limit,
            bytes: 0,
            frame: 0,
        }
    }

    /// Call before each frame. What a frame used is never dropped before the next one,
    /// because it would be loaded again at once, for ever.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.get_mut(key).map(|v| &*v)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let slot = self.slots.get_mut(key)?;
        slot.used = self.frame;
        Some(&mut slot.value)
    }

    /// Without noting that it is still in use.
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.slots.get(key).map(|s| &s.value)
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.slots.keys()
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        // Even an empty slot takes some room.
        let bytes = bytes + 64;
        let slot = Slot {
            value,
            bytes,
            used: self.frame,
        };
        self.bytes += bytes;
        if let Some(old) = self.slots.insert(key, slot) {
            self.bytes -= old.bytes;
        }
        while self.bytes > self.limit {
            let oldest = self.slots.iter().min_by_key(|(_, s)| s.used);
            match oldest.map(|(k, s)| (k.clone(), s.used)) {
                Some((k, used)) if used + 1 < self.frame => self.remove(&k),
                _ => break,
            }
        }
    }

    fn remove(&mut self, key: &K) {
        if let Some(s) = self.slots.remove(key) {
            self.bytes -= s.bytes;
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        self.slots.retain(|k, s| keep(k, &mut s.value));
        self.bytes = self.slots.values().map(|s| s.bytes).sum();
    }
}

/// How many of these have to go, the first ones first, so that no more than `most` are left and no more than `items` in all of them.
/// The last one always stays.
pub fn spare(sizes: &[usize], most: usize, items: usize) -> usize {
    let mut sum = 0;
    let mut fits = |&size: &usize| {
        sum += size;
        sum <= items
    };
    let kept = sizes.iter().rev().take(most).take_while(|s| fits(s));
    sizes.len() - kept.count().max(1).min(sizes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_oldest_but_never_what_is_on_screen() {
        let mut c = Cache::new(10 * 164);
        for i in 0..100 {
            c.next_frame();
            c.get(&0);
            c.insert(i, i, 100);
        }
        assert!(c.slots.len() <= 10 && c.bytes <= c.limit);
        assert_eq!(c.get(&0), Some(&0));
        assert_eq!(c.get(&99), Some(&99));
        assert_eq!(c.get(&50), None);

        // One frame needs more than the limit: keep it all, and shrink afterwards.
        c.next_frame();
        for i in 200..230 {
            c.insert(i, i, 100);
        }
        assert!((200..230).all(|i| c.get(&i).is_some()));
        for _ in 0..3 {
            c.next_frame();
        }
        c.insert(300, 300, 100);
        assert!(c.bytes <= c.limit);
        c.retain(|k, _| *k == 300);
        assert_eq!((c.slots.len(), c.bytes), (1, 164));
    }

    #[test]
    fn the_oldest_lists_go_first() {
        assert_eq!(spare(&[], 8, 10), 0);
        assert_eq!(spare(&[1; 8], 8, 10), 0);
        assert_eq!(spare(&[1; 9], 8, 10), 1);
        assert_eq!(spare(&[1, 6, 3], 8, 10), 0);
        assert_eq!(spare(&[2, 6, 3], 8, 10), 1);
        // One that is too large alone stays, but nothing beside it.
        assert_eq!(spare(&[1, 1, 50], 8, 10), 2);
    }
}
