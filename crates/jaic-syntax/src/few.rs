//! [`Few`]: a list of `Copy` items that holds one item without allocating.
//!
//! Most lists the checker builds per name or per expression hold exactly one item: the entity
//! a name is bound to, the one step to a struct field. So do the names of a declaration. A `Vec`
//! allocates for that one item; `Few` keeps it inline and allocates only from the second item on.
//!
//! ```
//! use jaic_syntax::few::Few;
//!
//! let mut ids = Few::one(3);
//!
//! assert_eq!(&ids[..], &[3]);
//! ids.push(5);
//! ids.retain(|&id| id != 3);
//! assert_eq!(ids.into_iter().collect::<Vec<_>>(), vec![5]);
//! ```
use std::ops::{Deref, DerefMut};

/// A list of `Copy` items, stored inline while it holds one item. It reads as a slice.
#[derive(Clone)]
pub struct Few<T: Copy>(Repr<T>);

#[derive(Clone)]
enum Repr<T: Copy> {
    One(T),
    /// Any number of items (an empty `Vec` does not allocate).
    Many(Vec<T>),
}

impl<T: Copy> Few<T> {
    /// The empty list.
    #[must_use]
    pub const fn new() -> Self {
        Few(Repr::Many(Vec::new()))
    }

    /// The list of just `item`.
    #[must_use]
    pub const fn one(item: T) -> Self {
        Few(Repr::One(item))
    }

    /// The items as a slice.
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        self
    }

    /// Appends `item`.
    pub fn push(&mut self, item: T) {
        match &mut self.0 {
            Repr::One(first) => self.0 = Repr::Many(vec![*first, item]),
            Repr::Many(items) if items.is_empty() && items.capacity() == 0 => {
                self.0 = Repr::One(item);
            }
            Repr::Many(items) => items.push(item),
        }
    }

    /// Keeps only the items `keep` accepts, in order.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        match &mut self.0 {
            Repr::One(item) => {
                if !keep(item) {
                    *self = Few::new();
                }
            }
            Repr::Many(items) => items.retain(keep),
        }
    }

    /// The items as a `Vec`.
    #[must_use]
    pub fn into_vec(self) -> Vec<T> {
        match self.0 {
            Repr::One(item) => vec![item],
            Repr::Many(items) => items,
        }
    }
}

impl<T: Copy> Default for Few<T> {
    fn default() -> Self {
        Few::new()
    }
}

impl<T: Copy> Deref for Few<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        match &self.0 {
            Repr::One(item) => std::slice::from_ref(item),
            Repr::Many(items) => items,
        }
    }
}

impl<T: Copy> DerefMut for Few<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        match &mut self.0 {
            Repr::One(item) => std::slice::from_mut(item),
            Repr::Many(items) => items,
        }
    }
}

impl<T: Copy + std::fmt::Debug> std::fmt::Debug for Few<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: Copy + PartialEq> PartialEq for Few<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: Copy + Eq> Eq for Few<T> {
}

impl<T: Copy + structeq::StructEq<Cx>, Cx: ?Sized> structeq::StructEq<Cx> for Few<T> {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        self.len() == other.len() && std::iter::zip(self, other).all(|(a, b)| a.struct_eq(b, cx))
    }
}

impl<T: Copy> From<Vec<T>> for Few<T> {
    fn from(items: Vec<T>) -> Self {
        match items[..] {
            [item] => Few::one(item),
            _ => Few(Repr::Many(items)),
        }
    }
}

impl<T: Copy> From<Few<T>> for Vec<T> {
    fn from(items: Few<T>) -> Self {
        items.into_vec()
    }
}

impl<T: Copy> FromIterator<T> for Few<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let mut items = items.into_iter();
        let Some(first) = items.next() else {
            return Few::new();
        };
        let Some(second) = items.next() else {
            return Few::one(first);
        };
        let mut all = Vec::with_capacity(2 + items.size_hint().0);

        all.push(first);
        all.push(second);
        all.extend(items);
        Few(Repr::Many(all))
    }
}

impl<T: Copy> Extend<T> for Few<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.push(item);
        }
    }
}

impl<T: Copy> IntoIterator for Few<T> {
    type IntoIter = IntoIter<T>;
    type Item = T;

    fn into_iter(self) -> IntoIter<T> {
        IntoIter(match self.0 {
            Repr::One(item) => IterRepr::One(Some(item)),
            Repr::Many(items) => IterRepr::Many(items.into_iter()),
        })
    }
}

impl<'a, T: Copy> IntoIterator for &'a Few<T> {
    type IntoIter = std::slice::Iter<'a, T>;
    type Item = &'a T;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The items of a [`Few`], by value.
pub struct IntoIter<T: Copy>(IterRepr<T>);

enum IterRepr<T: Copy> {
    One(Option<T>),
    Many(std::vec::IntoIter<T>),
}

impl<T: Copy> Iterator for IntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        match &mut self.0 {
            IterRepr::One(item) => item.take(),
            IterRepr::Many(items) => items.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.0 {
            IterRepr::One(item) => (
                usize::from(item.is_some()),
                Some(usize::from(item.is_some())),
            ),
            IterRepr::Many(items) => items.size_hint(),
        }
    }
}

impl<T: Copy> DoubleEndedIterator for IntoIter<T> {
    fn next_back(&mut self) -> Option<T> {
        match &mut self.0 {
            IterRepr::One(item) => item.take(),
            IterRepr::Many(items) => items.next_back(),
        }
    }
}

impl<T: Copy> ExactSizeIterator for IntoIter<T> {
}

#[cfg(test)]
mod tests {
    use super::Few;

    #[test]
    fn one_item_stays_inline_and_reads_as_a_slice() {
        let mut few = Few::new();

        assert!(few.is_empty());
        few.push(1);
        assert_eq!(&few[..], &[1]);
        few.push(2);
        few.push(3);
        assert_eq!(&few[..], &[1, 2, 3]);
        few.retain(|&n| n != 2);
        assert_eq!(few.clone().into_vec(), vec![1, 3]);
        assert_eq!(few.into_iter().rev().collect::<Vec<_>>(), vec![3, 1]);
    }

    #[test]
    fn collects_and_converts() {
        let few: Few<u32> = (0..1).collect();

        assert_eq!(few, Few::one(0));
        assert_eq!(Few::from(vec![4, 5]).len(), 2);
        assert!(Few::<u8>::from(Vec::new()).is_empty());

        let mut one = Few::one(7);

        one.retain(|_| false);
        assert!(one.is_empty());
    }
}
