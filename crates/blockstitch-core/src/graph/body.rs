//! [`Body`], the instruction list strands and nested bodies use. It is an
//! imbl tree vector of shared instructions, so a copy shares all an edit leaves alone.

use crate::graph::instruction::Instruction;
use serde::{Deserialize, Serialize};
use std::ops::{Bound, Index, IndexMut, RangeBounds};
use std::sync::Arc;

type Shared<K> = Arc<Instruction<K>>;
type Tree<K> = imbl::Vector<Shared<K>>;
type TreeIter<'a, K> = imbl::vector::Iter<'a, Shared<K>, imbl::shared_ptr::DefaultSharedPtr>;
type TreeIterMut<'a, K> = imbl::vector::IterMut<'a, Shared<K>, imbl::shared_ptr::DefaultSharedPtr>;
type TreeDrain<K> = imbl::vector::ConsumingIter<Shared<K>, imbl::shared_ptr::DefaultSharedPtr>;

/// Iterates a [`Body`] by reference.
pub type BodyIter<'a, K> = std::iter::Map<TreeIter<'a, K>, fn(&'a Shared<K>) -> &'a Instruction<K>>;
/// Iterates a [`Body`] mutably, copying each shared instruction it reaches.
pub type BodyIterMut<'a, K> =
    std::iter::Map<TreeIterMut<'a, K>, fn(&'a mut Shared<K>) -> &'a mut Instruction<K>>;
/// Iterates a [`Body`] by value.
pub type BodyIntoIter<K> = std::iter::Map<TreeDrain<K>, fn(Shared<K>) -> Instruction<K>>;

/// An instruction list. Copies share every instruction and chunk an edit leaves
/// alone; the `Vec` names below keep hosts' list code as it was.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
#[serde(bound(
    serialize = "K: Serialize",
    deserialize = "K: Deserialize<'de> + Clone"
))]
pub struct Body<K>(Tree<K>);

// Instructions sit behind an Arc so a short body's chunk holds pointers, not blocks.
fn shared<K>(ins: Instruction<K>) -> Shared<K> {
    Arc::new(ins)
}

fn owned<K: Clone>(ins: Shared<K>) -> Instruction<K> {
    Arc::unwrap_or_clone(ins)
}

fn by_ref<K>(ins: &Shared<K>) -> &Instruction<K> {
    ins
}

fn by_mut<K: Clone>(ins: &mut Shared<K>) -> &mut Instruction<K> {
    Arc::make_mut(ins)
}

impl<K> Clone for Body<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: std::fmt::Debug> std::fmt::Debug for Body<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

// A shared tree or instruction is equal without a walk.
impl<K: PartialEq> PartialEq for Body<K> {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
            || (self.0.len() == other.0.len()
                && self
                    .0
                    .iter()
                    .zip(other.0.iter())
                    .all(|(a, b)| Arc::ptr_eq(a, b) || a == b))
    }
}

impl<K: Eq> Eq for Body<K> {}

impl<K: std::hash::Hash> std::hash::Hash for Body<K> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.len().hash(state);
        for ins in self.iter() {
            ins.hash(state);
        }
    }
}

impl<K> Body<K> {
    pub fn new() -> Self {
        Self(imbl::Vector::new())
    }

    pub fn first(&self) -> Option<&Instruction<K>> {
        self.0.front().map(by_ref)
    }

    pub fn last(&self) -> Option<&Instruction<K>> {
        self.0.back().map(by_ref)
    }

    /// True when both share one tree, so neither was edited since the copy.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }

    /// True when the instruction at `index` is the same allocation in both.
    pub fn shares(&self, other: &Self, index: usize) -> bool {
        matches!((self.0.get(index), other.0.get(index)), (Some(a), Some(b)) if Arc::ptr_eq(a, b))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> BodyIter<'_, K> {
        self.0
            .iter()
            .map(by_ref as fn(&Shared<K>) -> &Instruction<K>)
    }

    pub fn get(&self, index: usize) -> Option<&Instruction<K>> {
        self.0.get(index).map(by_ref)
    }

    pub fn push(&mut self, ins: Instruction<K>) {
        self.0.push_back(shared(ins));
    }

    pub fn insert(&mut self, index: usize, ins: Instruction<K>) {
        self.0.insert(index, shared(ins));
    }

    /// A copy of `range`, sharing its chunks with this list.
    pub fn range(&self, range: impl RangeBounds<usize>) -> Self {
        let (start, end) = self.bounds(range);
        Self(self.0.skip(start).take(end - start))
    }

    pub fn split_off(&mut self, at: usize) -> Self {
        Self(self.0.split_off(at))
    }

    pub fn append(&mut self, other: Self) {
        self.0.append(other.0);
    }

    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        self.0.swap(a, b);
    }

    fn bounds(&self, range: impl RangeBounds<usize>) -> (usize, usize) {
        let start = match range.start_bound() {
            Bound::Included(&i) => i,
            Bound::Excluded(&i) => i + 1,
            Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            Bound::Included(&i) => i + 1,
            Bound::Excluded(&i) => i,
            Bound::Unbounded => self.0.len(),
        };
        assert!(
            start <= end && end <= self.0.len(),
            "range {start}..{end} out of bounds"
        );
        (start, end)
    }
}

impl<K: Clone> Body<K> {
    pub fn first_mut(&mut self) -> Option<&mut Instruction<K>> {
        self.0.front_mut().map(by_mut)
    }

    pub fn last_mut(&mut self) -> Option<&mut Instruction<K>> {
        self.0.back_mut().map(by_mut)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Instruction<K>> {
        self.0.get_mut(index).map(by_mut)
    }

    pub fn iter_mut(&mut self) -> BodyIterMut<'_, K> {
        self.0
            .iter_mut()
            .map(by_mut as fn(&mut Shared<K>) -> &mut Instruction<K>)
    }

    pub fn pop(&mut self) -> Option<Instruction<K>> {
        self.0.pop_back().map(owned)
    }

    pub fn remove(&mut self, index: usize) -> Instruction<K> {
        owned(self.0.remove(index))
    }

    /// Takes `range` out and returns it, like `Vec::drain`.
    pub fn drain(&mut self, range: impl RangeBounds<usize>) -> std::vec::IntoIter<Instruction<K>> {
        let (start, end) = self.bounds(range);
        let mut middle = self.0.split_off(start);
        let tail = middle.split_off(end - start);
        self.0.append(tail);
        middle
            .into_iter()
            .map(owned)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// Replaces `range` with `items` and returns what it held, like `Vec::splice`.
    pub fn splice(
        &mut self,
        range: impl RangeBounds<usize>,
        items: impl IntoIterator<Item = Instruction<K>>,
    ) -> std::vec::IntoIter<Instruction<K>> {
        let (start, end) = self.bounds(range);
        let mut middle = self.0.split_off(start);
        let tail = middle.split_off(end - start);
        self.0.extend(items.into_iter().map(shared));
        self.0.append(tail);
        middle
            .into_iter()
            .map(owned)
            .collect::<Vec<_>>()
            .into_iter()
    }

    pub fn to_vec(&self) -> Vec<Instruction<K>> {
        self.iter().cloned().collect()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Instruction<K>) -> bool) {
        self.0.retain(|ins| keep(ins));
    }
}

impl<K> Default for Body<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K> Index<usize> for Body<K> {
    type Output = Instruction<K>;
    fn index(&self, index: usize) -> &Instruction<K> {
        &self.0[index]
    }
}

impl<K: Clone> IndexMut<usize> for Body<K> {
    fn index_mut(&mut self, index: usize) -> &mut Instruction<K> {
        Arc::make_mut(&mut self.0[index])
    }
}

impl<K> From<Vec<Instruction<K>>> for Body<K> {
    fn from(list: Vec<Instruction<K>>) -> Self {
        list.into_iter().collect()
    }
}

impl<K, const N: usize> From<[Instruction<K>; N]> for Body<K> {
    fn from(list: [Instruction<K>; N]) -> Self {
        list.into_iter().collect()
    }
}

impl<K: Clone> From<Body<K>> for Vec<Instruction<K>> {
    fn from(body: Body<K>) -> Self {
        body.into_iter().collect()
    }
}

impl<K> FromIterator<Instruction<K>> for Body<K> {
    fn from_iter<I: IntoIterator<Item = Instruction<K>>>(iter: I) -> Self {
        Self(iter.into_iter().map(shared).collect())
    }
}

impl<K> Extend<Instruction<K>> for Body<K> {
    fn extend<I: IntoIterator<Item = Instruction<K>>>(&mut self, iter: I) {
        self.0.extend(iter.into_iter().map(shared));
    }
}

impl<K: Clone> IntoIterator for Body<K> {
    type Item = Instruction<K>;
    type IntoIter = BodyIntoIter<K>;
    fn into_iter(self) -> Self::IntoIter {
        self.0
            .into_iter()
            .map(owned as fn(Shared<K>) -> Instruction<K>)
    }
}

impl<'a, K> IntoIterator for &'a Body<K> {
    type Item = &'a Instruction<K>;
    type IntoIter = BodyIter<'a, K>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, K: Clone> IntoIterator for &'a mut Body<K> {
    type Item = &'a mut Instruction<K>;
    type IntoIter = BodyIterMut<'a, K>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<K: PartialEq> PartialEq<Vec<Instruction<K>>> for Body<K> {
    fn eq(&self, other: &Vec<Instruction<K>>) -> bool {
        self.0.len() == other.len() && self.iter().eq(other.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: usize) -> Body<u32> {
        (0..n as u32).map(Instruction::new).collect()
    }

    fn kinds(body: &Body<u32>) -> Vec<u32> {
        body.iter().map(|i| i.kind).collect()
    }

    #[test]
    fn drain_and_splice_match_vec() {
        let mut body = list(200);
        let taken: Vec<u32> = body.drain(10..20).map(|i| i.kind).collect();
        assert_eq!(taken, (10..20).collect::<Vec<_>>());
        assert_eq!(body.len(), 190);
        body.splice(5..5, list(3));
        assert_eq!(kinds(&body)[..9], [0, 1, 2, 3, 4, 0, 1, 2, 5]);
        assert_eq!(kinds(&body.range(1..3)), [1, 2]);
    }

    #[test]
    fn a_copy_shares_until_edited() {
        let body = list(500);
        let mut copy = body.clone();
        assert!(copy.ptr_eq(&body));
        copy[0].kind = 9;
        assert!(!copy.ptr_eq(&body));
        assert_eq!(body[0].kind, 0);
    }
}
