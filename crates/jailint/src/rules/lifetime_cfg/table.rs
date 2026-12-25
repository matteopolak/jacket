//! The blocks filed under each key, in one list rather than one per key.

/// Filled with [`Table::add`], then [`Table::sorted`] before it is read.
pub(super) struct Table<K>(Vec<(K, usize)>);

impl<K: Ord + Copy> Table<K> {
    pub(super) fn add(&mut self, key: K, block: usize) {
        self.0.push((key, block));
    }

    pub(super) fn sorted(&mut self) {
        self.0.sort_unstable();
    }

    pub(super) fn contains(&self, key: K) -> bool {
        self.get(key).next().is_some()
    }

    /// The blocks filed under `key`, in order.
    pub(super) fn get(&self, key: K) -> impl Iterator<Item = usize> + '_ {
        let from = self.0.partition_point(|entry| entry.0 < key);

        self.0[from..]
            .iter()
            .take_while(move |entry| entry.0 == key)
            .map(|entry| entry.1)
    }
}

impl<K> Default for Table<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}
