use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ratatui_image::sliced::SlicedProtocol;

use crate::document::Fingerprint;

pub struct SheetCache {
    store: Mutex<Store>,
}

struct Store {
    images: HashMap<Fingerprint, (Arc<SlicedProtocol>, u64)>,
    capacity: usize,
    reserved: usize,
    clock: u64,
}

impl SheetCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            store: Mutex::new(Store {
                images: HashMap::with_capacity(capacity),
                capacity,
                reserved: 0,
                clock: 0,
            }),
        }
    }

    pub fn get(&self, fingerprint: Fingerprint) -> Option<Arc<SlicedProtocol>> {
        let store = self
            .store
            .lock()
            .expect("a panic on another thread already ended the program");
        store
            .images
            .get(&fingerprint)
            .map(|(image, _)| Arc::clone(image))
    }

    pub fn mark_used(&self, fingerprint: Fingerprint) -> bool {
        let mut store = self
            .store
            .lock()
            .expect("a panic on another thread already ended the program");
        let store = &mut *store;
        let Some((_, used)) = store.images.get_mut(&fingerprint) else {
            return false;
        };
        store.clock += 1;
        *used = store.clock;
        true
    }

    pub fn insert(&self, fingerprint: Fingerprint, image: Arc<SlicedProtocol>) {
        let mut store = self
            .store
            .lock()
            .expect("a panic on another thread already ended the program");
        store.clock += 1;
        let used = store.clock;
        store.images.insert(fingerprint, (image, used));
        let limit = store.capacity.max(store.reserved);
        while store.images.len() > limit {
            let oldest = store
                .images
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(fingerprint, _)| *fingerprint)
                .expect("more images than the limit means at least one");
            store.images.remove(&oldest);
        }
    }

    pub fn reserve(&self, images: usize) {
        let mut store = self
            .store
            .lock()
            .expect("a panic on another thread already ended the program");
        store.reserved = images;
    }
}

#[cfg(test)]
mod tests {
    use image::DynamicImage;
    use ratatui_image::picker::Picker;

    use super::*;

    fn image() -> Arc<SlicedProtocol> {
        let protocol =
            SlicedProtocol::new(&Picker::halfblocks(), DynamicImage::new_rgba8(10, 20), None)
                .expect("halfblocks encode any image");
        Arc::new(protocol)
    }

    fn stored(cache: &SheetCache, fingerprints: [u128; 3]) -> [bool; 3] {
        fingerprints.map(|fingerprint| cache.get(Fingerprint(fingerprint)).is_some())
    }

    #[test]
    fn evicts_the_least_recently_used_beyond_the_capacity() {
        let cache = SheetCache::new(2);
        cache.insert(Fingerprint(1), image());
        cache.insert(Fingerprint(2), image());
        cache.insert(Fingerprint(3), image());
        assert_eq!(stored(&cache, [1, 2, 3]), [false, true, true]);
    }

    #[test]
    fn mark_used_makes_an_entry_recent() {
        let cache = SheetCache::new(2);
        cache.insert(Fingerprint(1), image());
        cache.insert(Fingerprint(2), image());
        assert!(cache.mark_used(Fingerprint(1)));
        assert!(!cache.mark_used(Fingerprint(9)));
        cache.insert(Fingerprint(3), image());
        assert_eq!(stored(&cache, [1, 2, 3]), [true, false, true]);
    }

    #[test]
    fn get_does_not_make_an_entry_recent() {
        let cache = SheetCache::new(2);
        cache.insert(Fingerprint(1), image());
        cache.insert(Fingerprint(2), image());
        assert!(cache.get(Fingerprint(1)).is_some());
        cache.insert(Fingerprint(3), image());
        assert_eq!(stored(&cache, [1, 2, 3]), [false, true, true]);
    }

    #[test]
    fn reserve_raises_the_limit_above_the_capacity() {
        let cache = SheetCache::new(1);
        cache.reserve(3);
        cache.insert(Fingerprint(1), image());
        cache.insert(Fingerprint(2), image());
        cache.insert(Fingerprint(3), image());
        assert_eq!(stored(&cache, [1, 2, 3]), [true, true, true]);
        cache.reserve(0);
        cache.insert(Fingerprint(4), image());
        assert_eq!(stored(&cache, [1, 2, 3]), [false, false, false]);
        assert!(cache.get(Fingerprint(4)).is_some());
    }
}
