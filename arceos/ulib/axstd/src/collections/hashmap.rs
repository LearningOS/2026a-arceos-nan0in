use alloc::vec::Vec;
use core::{
    borrow::Borrow,
    hash::{Hash, Hasher},
};

/// A separate-chaining hash map for the teaching kernel.
///
/// This subset supports insertion, lookup, removal and iteration. The
/// deterministic FNV-1a hash needs no OS entropy, but is not HashDoS-resistant.
/// It is not a complete replacement for the Rust std HashMap API.
#[derive(Debug)]
pub struct HashMap<K, V> {
    buckets: Vec<Vec<(K, V)>>,
    len: usize,
}

struct FnvHasher(u64);
impl Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
        }
    }
}

impl<K: Eq + Hash, V> HashMap<K, V> {
    /// Creates an empty table. Buckets are allocated on first insertion.
    pub const fn new() -> Self {
        Self {
            buckets: Vec::new(),
            len: 0,
        }
    }

    fn index<Q: ?Sized + Hash>(key: &Q, buckets: usize) -> usize {
        let mut hash = FnvHasher(0xcbf29ce484222325);
        key.hash(&mut hash);
        hash.finish() as usize & (buckets - 1)
    }

    fn grow(&mut self) {
        let size = self
            .buckets
            .len()
            .checked_mul(2)
            .expect("hash table overflow")
            .max(16);
        let buckets = (0..size).map(|_| Vec::new()).collect();
        for bucket in core::mem::replace(&mut self.buckets, buckets) {
            for (key, value) in bucket {
                let index = Self::index(&key, size);
                self.buckets[index].push((key, value));
            }
        }
    }

    /// Inserts or replaces a value, returning the previous value if present.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if !self.buckets.is_empty() {
            let index = Self::index(&key, self.buckets.len());
            if let Some((_, old)) = self.buckets[index].iter_mut().find(|(k, _)| *k == key) {
                return Some(core::mem::replace(old, value));
            }
        }
        if self.len >= self.buckets.len() / 4 * 3 {
            self.grow();
        }
        let index = Self::index(&key, self.buckets.len());
        self.buckets[index].push((key, value));
        self.len += 1;
        None
    }

    /// Looks up a key, including borrowed forms such as &str for String keys.
    pub fn get<Q: ?Sized + Eq + Hash>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        if self.buckets.is_empty() {
            return None;
        }
        let index = Self::index(key, self.buckets.len());
        self.buckets[index]
            .iter()
            .find(|(k, _)| <K as Borrow<Q>>::borrow(k) == key)
            .map(|(_, v)| v)
    }

    /// Removes a key and returns its value if present.
    pub fn remove<Q: ?Sized + Eq + Hash>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        if self.buckets.is_empty() {
            return None;
        }
        let index = Self::index(key, self.buckets.len());
        let bucket = &mut self.buckets[index];
        let pos = bucket
            .iter()
            .position(|(k, _)| <K as Borrow<Q>>::borrow(k) == key)?;
        self.len -= 1;
        Some(bucket.swap_remove(pos).1)
    }

    /// Returns each key/value pair once, in unspecified order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.buckets
            .iter()
            .flat_map(|b| b.iter())
            .map(|(k, v)| (k, v))
    }

    /// Returns the number of entries.
    pub fn len(&self) -> usize {
        self.len
    }
    /// Returns whether the map contains no entries.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<K: Eq + Hash, V> Default for HashMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    #[derive(Eq, PartialEq)]
    struct Collision(u32);
    impl Hash for Collision {
        fn hash<H: Hasher>(&self, state: &mut H) {
            state.write_u8(0);
        }
    }

    #[test]
    fn colliding_keys_survive_growth_replacement_and_removal() {
        let mut map = HashMap::new();
        for i in 0..200 {
            assert_eq!(map.insert(Collision(i), i), None);
        }
        assert_eq!(map.len(), 200);
        for i in 0..200 {
            assert_eq!(map.get(&Collision(i)), Some(&i));
        }
        assert_eq!(map.insert(Collision(42), 999), Some(42));
        assert_eq!(map.len(), 200);
        assert_eq!(map.remove(&Collision(42)), Some(999));
        assert_eq!(map.get(&Collision(42)), None);
        assert_eq!(map.iter().count(), 199);
    }

    #[test]
    fn string_keys_support_borrowed_lookup() {
        let mut map = HashMap::new();
        assert!(map.is_empty());
        assert_eq!(map.get("missing"), None);
        map.insert(String::from("hello"), 123);
        assert_eq!(map.get("hello"), Some(&123));
        assert_eq!(map.remove("hello"), Some(123));
        assert!(map.is_empty());
    }
}
