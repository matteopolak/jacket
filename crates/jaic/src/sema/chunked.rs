//! A table that grows by whole chunks. Elements keep their place, so growing never copies them
//! (a `Vec` that doubles holds the old and the new buffer at once while it copies, and keeps up
//! to half of the new one unused); what is held is the elements and at most one chunk's room.
use std::ops::{Index, IndexMut};

/// How many elements a chunk holds. A power of two, so an index splits into chunk and place.
const CHUNK: usize = 1024;

/// An append-only table of `T` in chunks of [`CHUNK`] elements, indexed by `usize`.
#[derive(Debug)]
pub struct Chunked<T> {
    chunks: Vec<Vec<T>>,
    len: usize,
}

impl<T> Default for Chunked<T> {
    fn default() -> Self {
        Self {
            chunks: Vec::new(),
            len: 0,
        }
    }
}

impl<T> Chunked<T> {
    /// How many elements the table holds.
    #[must_use]
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Appends `value`, in the room of the last chunk or a new one.
    pub fn push(&mut self, value: T) {
        match self.chunks.last_mut() {
            Some(chunk) if chunk.len() < CHUNK => chunk.push(value),
            _ => {
                let mut chunk = Vec::with_capacity(CHUNK);

                chunk.push(value);
                self.chunks.push(chunk);
            }
        }

        self.len += 1;
    }

    /// The element at `at`, if the table is that long.
    #[must_use]
    #[inline(always)]
    pub fn get(&self, at: usize) -> Option<&T> {
        self.chunks.get(at / CHUNK)?.get(at % CHUNK)
    }

    /// The element at `at` for change.
    #[inline(always)]
    pub fn get_mut(&mut self, at: usize) -> Option<&mut T> {
        self.chunks.get_mut(at / CHUNK)?.get_mut(at % CHUNK)
    }

    /// The last element.
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.chunks.last()?.last()
    }

    /// The last element for change.
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.chunks.last_mut()?.last_mut()
    }

    /// The elements in order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator {
        let len = self.len;

        ExactLen {
            inner: self.chunks.iter().flatten(),
            len,
        }
    }

    /// The elements from `at` on, in order.
    pub fn iter_from(&self, at: usize) -> impl Iterator<Item = &T> {
        let first = at / CHUNK;

        self.chunks
            .iter()
            .enumerate()
            .skip(first)
            .flat_map(move |(n, chunk)| {
                chunk.iter().skip(if n == first {
                    at % CHUNK
                } else {
                    0
                })
            })
    }

    /// The elements in order, for change.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> + ExactSizeIterator {
        let len = self.len;

        ExactLen {
            inner: self.chunks.iter_mut().flatten(),
            len,
        }
    }

    /// Takes the elements from `at` on.
    pub fn split_off(&mut self, at: usize) -> Vec<T> {
        assert!(at <= self.len, "split_off at {at} of {}", self.len);
        let mut tail = Vec::with_capacity(self.len - at);
        let first = at / CHUNK;

        if first < self.chunks.len() {
            tail.extend(self.chunks[first].split_off(at % CHUNK));

            for chunk in self.chunks.drain(first + 1..) {
                tail.extend(chunk);
            }

            if self.chunks[first].is_empty() {
                self.chunks.pop();
            }
        }

        self.len = at;
        tail
    }

    /// Cuts the table to `len` elements.
    pub fn truncate(&mut self, len: usize) {
        if len < self.len {
            drop(self.split_off(len));
        }
    }

    /// The bytes the table holds: the elements' room, whole chunks, and the list of chunks.
    #[must_use]
    pub fn bytes_held(&self) -> usize {
        self.chunks.iter().map(Vec::capacity).sum::<usize>() * size_of::<T>()
            + self.chunks.capacity() * size_of::<Vec<T>>()
    }
}

impl<T> Extend<T> for Chunked<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.push(item);
        }
    }
}

impl<T> Index<usize> for Chunked<T> {
    type Output = T;

    #[inline(always)]
    fn index(&self, at: usize) -> &T {
        &self.chunks[at / CHUNK][at % CHUNK]
    }
}

impl<T> IndexMut<usize> for Chunked<T> {
    #[inline(always)]
    fn index_mut(&mut self, at: usize) -> &mut T {
        &mut self.chunks[at / CHUNK][at % CHUNK]
    }
}

impl<'a, T> IntoIterator for &'a Chunked<T> {
    type IntoIter = std::iter::Flatten<std::slice::Iter<'a, Vec<T>>>;
    type Item = &'a T;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.iter().flatten()
    }
}

impl<'a, T> IntoIterator for &'a mut Chunked<T> {
    type IntoIter = std::iter::Flatten<std::slice::IterMut<'a, Vec<T>>>;
    type Item = &'a mut T;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.iter_mut().flatten()
    }
}

/// An iterator that knows how many elements remain.
struct ExactLen<I> {
    inner: I,
    len: usize,
}

impl<I: Iterator> Iterator for ExactLen<I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<I::Item> {
        let next = self.inner.next();

        self.len -= usize::from(next.is_some());
        next
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}

impl<I: DoubleEndedIterator> DoubleEndedIterator for ExactLen<I> {
    fn next_back(&mut self) -> Option<I::Item> {
        let next = self.inner.next_back();

        self.len -= usize::from(next.is_some());
        next
    }
}

impl<I: Iterator> ExactSizeIterator for ExactLen<I> {
}

#[cfg(test)]
mod tests {
    use super::{CHUNK, Chunked};

    /// Growing moves nothing: an element is where it was after any number of pushes.
    #[test]
    fn elements_keep_their_place_as_the_table_grows() {
        let mut table = Chunked::default();

        table.push(7u64);
        let first: *const u64 = &raw const table[0];

        for i in 1..(5 * CHUNK as u64 + 3) {
            table.push(i);
        }

        assert!(std::ptr::eq(first, &raw const table[0]));
        assert_eq!(table.len(), 5 * CHUNK + 3);
        assert_eq!(table[3 * CHUNK + 1], 3 * CHUNK as u64 + 1);
        assert_eq!(table.iter().len(), table.len());
        assert_eq!(table.iter().next_back(), table.last());
    }

    /// What is held is the elements and less than one chunk of room, whatever the length: a
    /// doubling `Vec` holds up to twice the elements (and both buffers while it grows).
    #[test]
    fn at_most_one_chunk_of_room_is_unused() {
        for len in [1, CHUNK - 1, CHUNK, CHUNK + 1, 100_000, 300_001] {
            let mut table: Chunked<[u64; 8]> = Chunked::default();

            for i in 0..len {
                table.push([i as u64; 8]);
            }

            let used = len * size_of::<[u64; 8]>();
            let unused = table.bytes_held() - used;
            let list = table.len().div_ceil(CHUNK) * 2 * size_of::<Vec<[u64; 8]>>();

            assert!(
                unused < CHUNK * size_of::<[u64; 8]>() + list.max(1024),
                "{len} elements: {unused} bytes unused"
            );
        }
    }

    #[test]
    fn splitting_off_and_truncating_cut_across_chunks() {
        let mut table = Chunked::default();

        table.extend(0..(3 * CHUNK + 10));
        let tail = table.split_off(CHUNK + 5);

        assert_eq!(table.len(), CHUNK + 5);
        assert_eq!(tail.len(), 2 * CHUNK + 5);
        assert_eq!(tail[0], CHUNK + 5);
        assert_eq!(table.last(), Some(&(CHUNK + 4)));

        table.extend(tail);
        table.truncate(CHUNK);
        assert_eq!(table.len(), CHUNK);
        assert_eq!(table.last(), Some(&(CHUNK - 1)));
        table.push(9);
        assert_eq!(table[CHUNK], 9);
        table.truncate(0);
        assert!(table.is_empty());
        assert_eq!(table.last(), None);
    }
}
