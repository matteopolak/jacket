//! Each procedure's summary, kept as a shared table and the entries set since it was taken, so
//! that a copy, and an update that solves a few procedures again, cost those entries alone.
use std::borrow::Borrow;
use std::sync::Arc;

use super::{HashMap, ProcId, Summary};

/// Each procedure's summary, shared: a pass that leaves one as it was, and an update that keeps
/// it, copy the pointer.
#[derive(Clone, Default)]
pub(in crate::rules) struct Procs {
    base: Arc<HashMap<ProcId, Arc<Summary>>>,
    /// Set since `base` was taken; over it.
    top: HashMap<ProcId, Arc<Summary>>,
}

impl Procs {
    pub(in crate::rules) fn get(&self, id: impl Borrow<ProcId>) -> Option<&Arc<Summary>> {
        let id = *id.borrow();

        self.top.get(&id).or_else(|| self.base.get(&id))
    }

    pub(in crate::rules) fn contains_key(&self, id: impl Borrow<ProcId>) -> bool {
        self.get(id).is_some()
    }

    pub(in crate::rules) fn insert(&mut self, id: ProcId, summary: Arc<Summary>) {
        self.top.insert(id, summary);
    }

    pub(in crate::rules) fn get_mut(
        &mut self,
        id: impl Borrow<ProcId>,
    ) -> Option<&mut Arc<Summary>> {
        let id = *id.borrow();

        if !self.top.contains_key(&id) {
            self.top.insert(id, self.base.get(&id)?.clone());
        }

        self.top.get_mut(&id)
    }

    /// The summary of `id`, a default one set if it has none.
    pub(in crate::rules) fn or_default(&mut self, id: ProcId) -> &mut Arc<Summary> {
        if !self.contains_key(id) {
            self.insert(id, Arc::default());
        }

        self.get_mut(id).unwrap()
    }

    pub(in crate::rules) fn iter(&self) -> impl Iterator<Item = (&ProcId, &Arc<Summary>)> {
        self.base
            .iter()
            .filter(|(id, _)| !self.top.contains_key(id))
            .chain(&self.top)
    }

    pub(in crate::rules) fn values(&self) -> impl Iterator<Item = &Arc<Summary>> {
        self.iter().map(|(_, summary)| summary)
    }

    pub(in crate::rules) fn len(&self) -> usize {
        self.base.len()
            + self
                .top
                .keys()
                .filter(|id| !self.base.contains_key(id))
                .count()
    }

    /// `self` with the summaries of `ids` taken from `from` (left out where it has none).
    pub(super) fn with(&self, from: &Self, ids: impl IntoIterator<Item = ProcId>) -> Self {
        let mut out = self.clone();

        for id in ids {
            match from.get(id) {
                Some(summary) => out.insert(id, summary.clone()),
                None => out.remove(id),
            }
        }

        out
    }

    fn remove(&mut self, id: ProcId) {
        self.top.remove(&id);

        if self.base.contains_key(&id) {
            Arc::make_mut(&mut self.base).remove(&id);
        }
    }

    /// Fold the entries set into the shared table once they are many, so that copies stay
    /// cheap: the table is copied when another holds it too.
    pub(super) fn settle(&mut self) {
        if self.top.len() * 4 > self.base.len() {
            let top = std::mem::take(&mut self.top);

            Arc::make_mut(&mut self.base).extend(top);
        }
    }
}

impl std::ops::Index<&ProcId> for Procs {
    type Output = Arc<Summary>;

    fn index(&self, id: &ProcId) -> &Arc<Summary> {
        self.get(id).expect("a procedure with no summary")
    }
}

impl PartialEq for Procs {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(&id, s)| other.get(id) == Some(s))
    }
}

impl std::fmt::Debug for Procs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl FromIterator<(ProcId, Arc<Summary>)> for Procs {
    fn from_iter<I: IntoIterator<Item = (ProcId, Arc<Summary>)>>(entries: I) -> Self {
        Self {
            base: Arc::new(entries.into_iter().collect()),
            top: HashMap::default(),
        }
    }
}
