//! A set of procedures that costs nothing to hold one.
use jaic::sema::ProcId;

/// Procedures in ascending order. A target set is mostly one procedure, which lives inline; the
/// rest are listed after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::rules) struct ProcSet {
    first: Option<ProcId>,
    rest: Vec<ProcId>,
}

impl ProcSet {
    pub(in crate::rules) fn iter(&self) -> impl Iterator<Item = &ProcId> {
        self.first.iter().chain(&self.rest)
    }

    pub(in crate::rules) fn len(&self) -> usize {
        usize::from(self.first.is_some()) + self.rest.len()
    }

    pub(in crate::rules) fn contains(&self, id: ProcId) -> bool {
        self.iter().any(|p| *p == id)
    }

    pub(in crate::rules) fn is_empty(&self) -> bool {
        self.first.is_none()
    }

    /// Adds `id`; whether it was not there already.
    pub(in crate::rules) fn insert(&mut self, id: ProcId) -> bool {
        let Some(first) = self.first else {
            self.first = Some(id);
            return true;
        };

        if id == first {
            return false;
        }

        if id.0 < first.0 {
            self.first = Some(id);
            self.rest.insert(0, first);

            return true;
        }

        match self.rest.binary_search_by_key(&id.0, |p| p.0) {
            Ok(_) => false,
            Err(at) => {
                self.rest.insert(at, id);
                true
            }
        }
    }

    /// Keeps the procedures `keep` admits.
    pub(in crate::rules) fn retain(&mut self, mut keep: impl FnMut(&ProcId) -> bool) {
        let all: Vec<ProcId> = self.iter().copied().filter(|p| keep(p)).collect();

        *self = all.into_iter().collect();
    }

    /// The procedures in ascending order.
    pub(in crate::rules) fn ordered(&self) -> Vec<ProcId> {
        self.iter().copied().collect()
    }
}

impl FromIterator<ProcId> for ProcSet {
    fn from_iter<I: IntoIterator<Item = ProcId>>(ids: I) -> Self {
        let mut set = Self::default();

        set.extend(ids);
        set
    }
}

impl Extend<ProcId> for ProcSet {
    fn extend<I: IntoIterator<Item = ProcId>>(&mut self, ids: I) {
        for id in ids {
            self.insert(id);
        }
    }
}

impl<'a> Extend<&'a ProcId> for ProcSet {
    fn extend<I: IntoIterator<Item = &'a ProcId>>(&mut self, ids: I) {
        self.extend(ids.into_iter().copied());
    }
}

impl<'a> Extend<&'a ProcSet> for ProcSet {
    fn extend<I: IntoIterator<Item = &'a ProcSet>>(&mut self, sets: I) {
        for set in sets {
            self.extend(set.iter().copied());
        }
    }
}

impl IntoIterator for ProcSet {
    type IntoIter = std::iter::Chain<std::option::IntoIter<ProcId>, std::vec::IntoIter<ProcId>>;
    type Item = ProcId;

    fn into_iter(self) -> Self::IntoIter {
        self.first.into_iter().chain(self.rest)
    }
}

impl<'a> IntoIterator for &'a ProcSet {
    type IntoIter = std::iter::Chain<std::option::Iter<'a, ProcId>, std::slice::Iter<'a, ProcId>>;
    type Item = &'a ProcId;

    fn into_iter(self) -> Self::IntoIter {
        self.first.iter().chain(&self.rest)
    }
}
