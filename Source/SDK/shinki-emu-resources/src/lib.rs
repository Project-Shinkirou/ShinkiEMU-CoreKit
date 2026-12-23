//! Session-local memory cache. Weights count retained payloads, not externally held references.
#![forbid(unsafe_code)]
use lru::LruCache;
use std::hash::Hash;
pub struct ResourceCache<K, V> {
    entries: LruCache<K, (V, usize)>,
    max_items: usize,
    budget: usize,
    used: usize,
}
impl<K: Hash + Eq, V> ResourceCache<K, V> {
    pub fn new(max_items: usize, budget: usize) -> Self {
        Self {
            entries: LruCache::unbounded(),
            max_items,
            budget,
            used: 0,
        }
    }
    pub fn get<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.entries.get(key).map(|(value, _)| value)
    }
    pub fn used_bytes(&self) -> usize {
        self.used
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.used = 0;
    }
    /// Replacing a key always invalidates its old value, even if the new payload is too large.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> bool {
        if let Some((_, old)) = self.entries.pop(&key) {
            self.used -= old;
        }
        if self.max_items == 0 || bytes > self.budget {
            return false;
        }
        while self.entries.len() >= self.max_items || self.used > self.budget - bytes {
            let (_, (_, old)) = self.entries.pop_lru().expect("nonempty cache over budget");
            self.used -= old;
        }
        self.entries.put(key, (value, bytes));
        self.used += bytes;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_promotes_and_weight_evicts() {
        let mut c = ResourceCache::new(3, 8);
        c.insert(1, "a", 3);
        c.insert(2, "b", 3);
        assert_eq!(c.get(&1), Some(&"a"));
        c.insert(3, "c", 4);
        assert!(c.get(&2).is_none());
        assert_eq!(c.used_bytes(), 7);
        assert!(!c.insert(1, "huge", 9));
        assert!(c.get(&1).is_none());
        assert_eq!(c.used_bytes(), 4);
        c.clear();
        assert_eq!(c.used_bytes(), 0);
        assert!(c.get(&3).is_none());
    }
    #[test]
    fn eviction_does_not_revoke_handles() {
        use std::sync::Arc;
        let mut c = ResourceCache::new(1, 8);
        c.insert(1, Arc::new(17), 4);
        let saved = c.get(&1).unwrap().clone();
        c.insert(2, Arc::new(21), 4);
        assert!(c.get(&1).is_none());
        assert_eq!(*saved, 17);
        assert_eq!(c.used_bytes(), 4);
    }
    #[test]
    fn disabled_and_overflow() {
        assert!(!ResourceCache::new(0, 1).insert(1, (), 0));
        let mut c = ResourceCache::new(2, usize::MAX);
        c.insert(1, (), usize::MAX);
        c.insert(2, (), 1);
        assert_eq!(c.used_bytes(), 1);
    }
}
