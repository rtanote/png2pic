const CACHE_SIZE: usize = 128;

/// 128-entry LRU color cache using doubly-linked ring buffer.
/// Matches RECOIL's RecentInts implementation.
pub struct LruColorCache {
    value: [u32; CACHE_SIZE],
    prev: [u8; CACHE_SIZE],
    next: [u8; CACHE_SIZE],
    head: u8,
}

impl LruColorCache {
    pub fn new() -> Self {
        let mut prev = [0u8; CACHE_SIZE];
        let mut next = [0u8; CACHE_SIZE];
        for i in 0..CACHE_SIZE {
            prev[i] = ((i + 1) & (CACHE_SIZE - 1)) as u8;
            next[i] = ((i + CACHE_SIZE - 1) & (CACHE_SIZE - 1)) as u8;
        }
        Self {
            value: [0; CACHE_SIZE],
            prev,
            next,
            head: 0,
        }
    }

    /// Store a new value, evicting the least recently used entry.
    pub fn add(&mut self, value: u32) {
        self.head = self.prev[self.head as usize];
        self.value[self.head as usize] = value;
    }

    /// Retrieve value by key and promote to MRU.
    pub fn get(&mut self, key: u8) -> u32 {
        let k = key as usize;
        if key != self.head {
            // Disconnect key from list
            let prev_k = self.prev[k];
            let next_k = self.next[k];
            self.next[prev_k as usize] = next_k;
            self.prev[next_k as usize] = prev_k;

            // Insert key before current head (as new MRU)
            let tail = self.prev[self.head as usize];
            self.next[tail as usize] = key;
            self.prev[k] = tail;
            self.prev[self.head as usize] = key;
            self.next[k] = self.head;
            self.head = key;
        }
        self.value[k]
    }

    /// Find value in cache, promote to MRU, return key. Returns None if not found.
    pub fn find(&mut self, value: u32) -> Option<u8> {
        for i in 0..CACHE_SIZE {
            if self.value[i] == value {
                let key = i as u8;
                self.get(key);
                return Some(key);
            }
        }
        None
    }

    /// Current MRU index.
    pub fn head(&self) -> u8 {
        self.head
    }

    /// Get value without promoting (for testing).
    pub fn peek(&self, key: u8) -> u32 {
        self.value[key as usize]
    }
}

impl Default for LruColorCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_and_find() {
        let mut cache = LruColorCache::new();
        cache.add(0xFF0000);
        assert!(cache.find(0xFF0000).is_some());
    }

    #[test]
    fn test_find_not_present() {
        let mut cache = LruColorCache::new();
        cache.add(0xFF0000);
        assert!(cache.find(0x00FF00).is_none());
    }

    #[test]
    fn test_find_promotes() {
        let mut cache = LruColorCache::new();
        cache.add(100);
        cache.add(200);
        cache.add(300);
        let idx = cache.find(100).unwrap();
        assert_eq!(cache.head(), idx);
    }

    #[test]
    fn test_lru_eviction() {
        let mut cache = LruColorCache::new();
        for i in 0..128u32 {
            cache.add(i + 1);
        }
        // Adding one more should evict the first entry (1)
        cache.add(999);
        let mut found = false;
        for i in 0..128 {
            if cache.peek(i) == 1 {
                found = true;
            }
        }
        assert!(!found);
    }

    #[test]
    fn test_get_promotes_to_mru() {
        let mut cache = LruColorCache::new();
        cache.add(100);
        cache.add(200);
        cache.add(300);
        // Find entry with value 100 and promote
        for i in 0..128u8 {
            if cache.peek(i) == 100 {
                let val = cache.get(i);
                assert_eq!(val, 100);
                assert_eq!(cache.head(), i);
                break;
            }
        }
    }
}
