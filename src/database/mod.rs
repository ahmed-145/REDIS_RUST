use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};
use tokio::{sync::RwLock, time::Instant};
mod data_structure;
use data_structure::SortedSet;

pub type Bytes = Vec<u8>;
#[derive(Default)]
pub struct Store {
    pub strings: HashMap<Bytes, Bytes>,
    pub expiry: HashMap<Bytes, Instant>,
    pub lists: HashMap<Bytes, VecDeque<Bytes>>,
    pub sets: HashMap<Bytes, HashSet<Bytes>>,
    pub sorted: HashMap<Bytes, SortedSet>,
}

impl Store {
    fn expired(&self, key: &[u8]) -> bool {
        self.expiry.get(key).is_some_and(|t| Instant::now() >= *t)
    }
    pub fn purge(&mut self, key: &[u8]) {
        if self.expired(key) {
            self.strings.remove(key);
            self.expiry.remove(key);
        }
    }
    pub fn exists(&self, key: &[u8]) -> bool {
        self.strings.contains_key(key)
            || self.lists.contains_key(key)
            || self.sets.contains_key(key)
            || self.sorted.contains_key(key)
    }
    pub fn delete(&mut self, key: &[u8]) -> bool {
        self.expiry.remove(key);
        // Evaluate every removal even when multiple namespaces contain this key.
        self.strings.remove(key).is_some()
            | self.lists.remove(key).is_some()
            | self.sets.remove(key).is_some()
            | self.sorted.remove(key).is_some()
    }
}

#[derive(Clone, Default)]
pub struct Database {
    pub store: Arc<RwLock<Store>>,
}
impl Database {
    pub async fn get(&self, key: impl AsRef<[u8]>) -> Option<Bytes> {
        let key = key.as_ref();
        if self.store.read().await.expired(key) {
            self.store.write().await.purge(key);
        }
        // Check again under the read lock in case the value changed.
        let store = self.store.read().await;
        if store.expired(key) {
            return None;
        }
        store.strings.get(key).cloned()
    }
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }
    #[cfg(test)]
    pub async fn zscore(&self, key: &str, member: &str) -> Option<f64> {
        self.store
            .read()
            .await
            .sorted
            .get(key.as_bytes())?
            .score(member.as_bytes())
    }
}
