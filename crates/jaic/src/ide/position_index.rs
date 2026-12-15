//! Finding the facts of one file that touch a stretch of bytes without reading the others.
//!
//! The facts' places go in a list sorted by where they start, read as a balanced search tree
//! (the middle entry is the root of each half) whose nodes also hold the furthest end under
//! them: a node whose subtree ends before the stretch begins is skipped whole.

/// Where one fact of a log is: the bytes it covers, and its index among the log's facts.
#[derive(Clone, Copy, Debug)]
struct Entry {
    start: u32,
    end: u32,
    fact: u32,
}

/// The facts of one file by position.
#[derive(Debug)]
pub(super) struct PositionIndex {
    entries: Vec<Entry>,
    /// For each entry, the furthest end among it and the entries of its two halves.
    reach: Vec<u32>,
    /// How many facts of the log the index was made from: those after it are not in it.
    pub(super) covered: usize,
}

impl PositionIndex {
    /// An index of the facts `(fact index, start, end)`, made from the log's first `covered`.
    pub(super) fn new(places: impl Iterator<Item = (usize, u32, u32)>, covered: usize) -> Self {
        let mut entries: Vec<Entry> = places
            .map(|(fact, start, end)| Entry {
                start,
                end,
                fact: fact as u32,
            })
            .collect();

        entries.sort_unstable_by_key(|e| (e.start, e.fact));

        let mut reach = vec![0; entries.len()];

        Self::furthest(&entries, &mut reach, 0, entries.len());
        Self {
            entries,
            reach,
            covered,
        }
    }

    fn furthest(entries: &[Entry], reach: &mut [u32], lo: usize, hi: usize) -> u32 {
        if lo >= hi {
            return 0;
        }

        let mid = lo + (hi - lo) / 2;
        let furthest = entries[mid]
            .end
            .max(Self::furthest(entries, reach, lo, mid))
            .max(Self::furthest(entries, reach, mid + 1, hi));

        reach[mid] = furthest;
        furthest
    }

    /// The indices of the facts whose places touch `start..=end`, in no order. `visited` counts
    /// the entries looked at.
    pub(super) fn touching(&self, start: u32, end: u32, visited: &mut u64) -> Vec<usize> {
        let mut found = Vec::new();

        self.collect(0, self.entries.len(), (start, end), &mut found, visited);
        found
    }

    fn collect(
        &self,
        lo: usize,
        hi: usize,
        (start, end): (u32, u32),
        found: &mut Vec<usize>,
        visited: &mut u64,
    ) {
        if lo >= hi {
            return;
        }

        let mid = lo + (hi - lo) / 2;

        *visited += 1;

        // Nothing under this entry reaches the stretch.
        if self.reach[mid] < start {
            return;
        }

        self.collect(lo, mid, (start, end), found, visited);

        let entry = self.entries[mid];

        // Everything to the right starts where this entry does or later.
        if entry.start > end {
            return;
        }

        if entry.end >= start {
            found.push(entry.fact as usize);
        }

        self.collect(mid + 1, hi, (start, end), found, visited);
    }
}
