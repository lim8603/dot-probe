//! A list whose items each carry a revision that moves whenever the item is
//! handed out to be changed.
//!
//! Whoever keeps a copy of an item, as the order ledger keeps each order and its
//! missions, tells by the revision whether the copy may be stale, with no item
//! read. A revision that moved says the item was handed out to be changed, not
//! that it changed; one that did not move says the item is as it was. That only
//! holds while no way in changes an item and leaves its revision: an item is
//! changed by [`Stamped::get_mut`] or by its place (`list[place]`), and the list
//! is read as a slice but never handed out as a mutable one.

use std::ops::{Deref, Index, IndexMut};

/// The items, in the order they came in, each with its revision.
#[derive(Debug, Clone)]
pub struct Stamped<T> {
    items: Vec<T>,
    /// Each item's revision, by its place: the reading of `clock` when it came
    /// in or was last handed out to be changed.
    revisions: Vec<u64>,
    /// Counts the revisions given out, so no two are alike.
    clock: u64,
}

impl<T> Default for Stamped<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            revisions: Vec::new(),
            clock: 0,
        }
    }
}

impl<T> Stamped<T> {
    /// Adds `item` after those held, with a revision of its own.
    pub fn push(&mut self, item: T) {
        self.clock += 1;
        self.items.push(item);
        self.revisions.push(self.clock);
    }

    /// The item at `place`, to change it: it is given a new revision.
    pub fn get_mut(&mut self, place: usize) -> Option<&mut T> {
        let revision = self.revisions.get_mut(place)?;
        self.clock += 1;
        *revision = self.clock;
        self.items.get_mut(place)
    }

    /// The revision of the item at `place`: unlike any an item of the list had
    /// before, and the same until the item is next handed out to be changed.
    #[must_use]
    pub fn revision(&self, place: usize) -> Option<u64> {
        self.revisions.get(place).copied()
    }

    /// Takes out the items `gone` picks, in their order. Those left keep their
    /// order and their revisions.
    pub fn take_where(&mut self, mut gone: impl FnMut(&T) -> bool) -> Vec<T> {
        let mut taken = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        let mut revisions = Vec::with_capacity(self.items.len());
        for (item, revision) in self.items.drain(..).zip(self.revisions.drain(..)) {
            if gone(&item) {
                taken.push(item);
            } else {
                kept.push(item);
                revisions.push(revision);
            }
        }
        self.items = kept;
        self.revisions = revisions;
        taken
    }

    /// Puts the items in the order of `key`, those of one key as they stood. Each
    /// keeps its revision.
    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        let mut all: Vec<(T, u64)> = self.items.drain(..).zip(self.revisions.drain(..)).collect();
        all.sort_by_key(|(item, _)| key(item));
        (self.items, self.revisions) = all.into_iter().unzip();
    }
}

/// Read as a slice. There is no `DerefMut`: an item changed through the slice
/// would keep its revision.
impl<T> Deref for Stamped<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.items
    }
}

impl<T> Index<usize> for Stamped<T> {
    type Output = T;

    fn index(&self, place: usize) -> &T {
        &self.items[place]
    }
}

/// The item at `place`, to change it: it is given a new revision.
impl<T> IndexMut<usize> for Stamped<T> {
    fn index_mut(&mut self, place: usize) -> &mut T {
        self.clock += 1;
        self.revisions[place] = self.clock;
        &mut self.items[place]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every item's revision, in the list's order.
    fn revisions(list: &Stamped<&str>) -> Vec<u64> {
        (0..list.len())
            .map(|place| list.revision(place).expect("a revision"))
            .collect()
    }

    /// Each way an item is handed out to be changed gives that item, and no
    /// other, a revision the list has not given before; reading gives none.
    #[test]
    fn an_item_handed_out_to_change_has_a_new_revision() {
        let mut list = Stamped::default();
        for item in ["a", "b", "c"] {
            list.push(item);
        }
        let mut seen = revisions(&list);
        assert!(
            seen[0] != seen[1] && seen[1] != seen[2] && seen[0] != seen[2],
            "{seen:?}"
        );
        let mut given = seen.clone();

        let _ = (list[1], list.iter().count(), list.first(), list.len());
        assert_eq!(revisions(&list), seen, "reading moves nothing");

        let mut changed = |list: &Stamped<&str>, place: usize, by: &str| {
            let now = revisions(list);
            for (other, (before, after)) in seen.iter().zip(&now).enumerate() {
                if other == place {
                    assert!(!given.contains(after), "{by}: one not given before");
                } else {
                    assert_eq!(after, before, "{by}: no other item's moved");
                }
            }
            given.push(now[place]);
            seen = now;
        };
        *list.get_mut(0).expect("an item") = "a2";
        changed(&list, 0, "get_mut");
        list[2] = "c2";
        changed(&list, 2, "a place");
        // Handed out and left as it was, it has a new revision all the same.
        let _ = list.get_mut(1);
        changed(&list, 1, "get_mut, unchanged");
        assert!(list.get_mut(3).is_none());
        assert!(list.revision(3).is_none());
        assert_eq!(*list, ["a2", "b", "c2"]);
    }

    /// Items taken out come back in their order; those left keep their order and
    /// their revisions, and one that comes in after has a revision of its own.
    #[test]
    fn items_left_keep_their_revisions() {
        let mut list = Stamped::default();
        for item in ["a", "b", "c", "d"] {
            list.push(item);
        }
        let before = revisions(&list);
        let taken = list.take_where(|item| matches!(*item, "a" | "c"));
        assert_eq!(taken, ["a", "c"]);
        assert_eq!(*list, ["b", "d"]);
        assert_eq!(revisions(&list), [before[1], before[3]]);
        list.push("e");
        let after = revisions(&list);
        assert!(!before.contains(&after[2]), "{before:?} {after:?}");
        assert!(list.take_where(|_| false).is_empty());
        assert_eq!(revisions(&list), after);
    }
}
