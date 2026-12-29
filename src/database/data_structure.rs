use super::Bytes;
use ordered_float::OrderedFloat;
use std::collections::{BTreeSet, HashMap};

#[derive(Default)]
pub struct SortedSet {
    scores: HashMap<Bytes, OrderedFloat<f64>>,
    pub ordered: BTreeSet<(OrderedFloat<f64>, Bytes)>,
}
impl SortedSet {
    pub fn add(&mut self, member: Bytes, score: f64) -> bool {
        let fresh = !self.remove(&member);
        self.scores.insert(member.clone(), OrderedFloat(score));
        self.ordered.insert((OrderedFloat(score), member));
        fresh
    }
    pub fn remove(&mut self, member: &[u8]) -> bool {
        if let Some((key, score)) = self.scores.remove_entry(member) {
            self.ordered.remove(&(score, key))
        } else {
            false
        }
    }
    pub fn score(&self, member: &[u8]) -> Option<f64> {
        self.scores.get(member).map(|s| s.0)
    }
}
