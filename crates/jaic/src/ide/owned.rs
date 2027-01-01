//! Editor facts that know whose they are. A fact is recorded by the unit of checking that was
//! running: a procedure body, a declaration being resolved, a struct being laid out. Each unit
//! can then take its facts back (`retract`) and check again, and readers see the facts of all
//! units together, as they would had nothing been tagged.
use std::collections::hash_map::Entry;
use std::hash::Hash;
use std::ops::{Deref, Range};
use std::sync::{Arc, Mutex, PoisonError};

use super::position_index::PositionIndex;
use crate::fxhash::{HashMap, HashSet};
use crate::sema::scope::{EntityId, ScopeId};
use crate::sema::value::{PolyStructId, ProcId};
use crate::source::{FileId, Span};
use crate::types::StructId;

/// The unit of checking a fact was recorded under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Owner {
    /// No unit is running: the audits that walk every declaration, and anything recorded outside
    /// a frame.
    #[default]
    Top,
    /// The body of a procedure (each instance of a polymorphic one is its own procedure).
    Body(ProcId),
    /// A declaration being resolved: a constant's initializer, a variable's type.
    Entity(EntityId),
    /// A struct being laid out: member types and field defaults.
    Layout(StructId),
    /// A procedure's signature, or the header of a new instance: its parameter and result types.
    /// Kept apart from the body, which can be checked again without the signature being.
    Signature(ProcId),
    /// The creation of the instances of a polymorphic struct: what binding their parameters
    /// records. An instance outlives the body that first asked for it.
    PolyStruct(PolyStructId),
    /// The sketch of a polymorphic procedure no call instantiated.
    Sketch(ProcId),
    /// The audit that checks what the program does not reach (`ide_check_all`).
    Audit,
    /// The dead code after a call that never returns, which is worked out from every body and
    /// so again after each edit (`Compiler::ide_note_never_returns`).
    Exits,
    /// The calls of a procedure whose body no check has run, which the editor asked about (to
    /// colour their callees): what resolving the callees recorded. A declaration they looked up
    /// that changes takes it back; they are asked about again when something needs them.
    Callees(ProcId),
    /// As `Callees`, for calls in no body or header (inside `#code` of a top-level directive):
    /// no one declaration owns them, so every edit of declarations takes them back.
    LooseCallees,
    /// What asking whether a procedure's parameters take code recorded (a call asks of each
    /// parameter of each candidate). The answer is kept, so it is recorded for the first
    /// asker; it stays while any body that asked is there (`IdeFacts::note_probe`).
    Probe(ProcId),
    /// A check the compile makes once, as the program loads, that belongs to no declaration or
    /// body: a static `#if`, a `using`, a top-level `#run` or `#assert`. What it read is not
    /// checked again by an edit, so an edit to a name it looked up is checked as a program.
    Directive(Directive),
}

/// One check of a top-level directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Directive {
    /// A conditional, `#insert` or `using` of a scope, by its place among the scope's items.
    Item(ScopeId, u32),
    /// An unnamed import of a scope, by its place among the scope's imports: its arguments and
    /// its `using` filter. A named import is the entity that holds it.
    Import(ScopeId, u32),
    /// The top-level `#run` at this place among the runs.
    Run(u32),
    /// The top-level `#assert` at this place among the asserts.
    Assert(u32),
}

/// Where a fact of an `OwnedLog` is in the source, for `OwnedLog::within`: `None` for one that
/// has no single place.
pub trait Located {
    fn location(&self) -> Option<Span>;
}

impl Located for Span {
    fn location(&self) -> Option<Span> {
        Some(*self)
    }
}

impl<T> Located for (Span, T) {
    fn location(&self) -> Option<Span> {
        Some(self.0)
    }
}

impl Located for crate::diagnostics::Diagnostic {
    fn location(&self) -> Option<Span> {
        Some(self.span)
    }
}

impl Located for super::facts::IdeRef {
    fn location(&self) -> Option<Span> {
        Some(self.span)
    }
}

impl Located for super::meta::IdeCall {
    fn location(&self) -> Option<Span> {
        Some(self.span)
    }
}

impl Located for super::meta::IdeInterpolation {
    fn location(&self) -> Option<Span> {
        Some(self.string)
    }
}

/// A reader is at an offset of a text, which may be no file of the compile.
impl Located for super::note_readers::NoteReader {
    fn location(&self) -> Option<Span> {
        None
    }
}

/// An ordered list of facts, each recorded by an owner. Derefs to the facts in the order they
/// were recorded, so readers need not know about owners; `retract` removes an owner's.
#[derive(Debug)]
pub struct OwnedLog<T> {
    items: Vec<T>,
    /// The stretches of `items` by one owner in one file; consecutive facts of one owner in one
    /// file are one stretch, so the cost is a stretch per change of owner or file, not a word
    /// per fact.
    runs: Vec<Run>,
    /// The facts of the files `within` was asked about, by position (see `INDEXED_FROM`). Made
    /// when asked, and dropped when a fact is taken out or moved: facts recorded after it was
    /// made are read from the log itself.
    places: Mutex<HashMap<FileId, Arc<PositionIndex>>>,
}

/// Logs with fewer facts are read by stretch; a longer one finds the facts of a file by position.
const INDEXED_FROM: usize = 256;

/// A stretch of an `OwnedLog`'s facts, from `start` to the next stretch's.
#[derive(Clone, Copy, Debug)]
struct Run {
    owner: Owner,
    start: usize,
    /// The file of the stretch's facts and the bytes they cover between them, `None` when they
    /// have no place: what `within` skips the stretch by. It can be wider than the facts left.
    place: Option<Place>,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    file: FileId,
    start: u32,
    end: u32,
}

impl Run {
    /// Whether a fact of `owner` at `at` goes on in this stretch.
    fn takes(&self, owner: Owner, at: Option<Span>) -> bool {
        self.owner == owner
            && match (self.place, at) {
                (None, None) => true,
                (Some(place), Some(at)) => place.file == at.file,
                _ => false,
            }
    }

    /// Covers `other`'s place too (of the same file, as `takes` checked).
    fn widen(&mut self, other: Option<Place>) {
        if let (Some(place), Some(other)) = (&mut self.place, other) {
            place.start = place.start.min(other.start);
            place.end = place.end.max(other.end);
        }
    }
}

fn place(at: Option<Span>) -> Option<Place> {
    at.map(|at| Place {
        file: at.file,
        start: at.start,
        end: at.end,
    })
}

impl<T> Default for OwnedLog<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            runs: Vec::new(),
            places: Mutex::default(),
        }
    }
}

impl<T> Deref for OwnedLog<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.items
    }
}

impl<'a, T> IntoIterator for &'a OwnedLog<T> {
    type IntoIter = std::slice::Iter<'a, T>;
    type Item = &'a T;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<T: Located> OwnedLog<T> {
    /// Records `item` for `owner`, after everything recorded so far.
    pub fn push(&mut self, owner: Owner, item: T) {
        self.extend(owner, item.location(), self.items.len());
        self.items.push(item);
    }

    /// Puts `item` in the place of the fact at index `at`, for the owner that recorded it. Both lie
    /// at the same place of the source.
    pub(crate) fn replace(&mut self, at: usize, item: T) {
        debug_assert_eq!(item.location(), self.items[at].location());

        self.items[at] = item;
    }

    /// Adds the fact at index `at` of `items`, of `owner` at `place`, to the last stretch or a
    /// new one.
    fn extend(&mut self, owner: Owner, at: Option<Span>, index: usize) {
        match self.runs.last_mut() {
            Some(run) if run.takes(owner, at) => run.widen(place(at)),
            _ => self.runs.push(Run {
                owner,
                start: index,
                place: place(at),
            }),
        }
    }

    /// Rewrites the facts of the stretches whose file `take` takes (`None`: a stretch with no
    /// place) with `rewrite`; the other stretches' facts are not read. The owners stay; a
    /// rewritten stretch's facts may move together to another place, in one file.
    pub(crate) fn rewrite<C: ?Sized>(
        &mut self,
        cx: &mut C,
        take: impl Fn(&C, Option<FileId>) -> bool,
        mut rewrite: impl FnMut(&mut C, &mut T),
    ) {
        self.forget_places();

        for i in 0..self.runs.len() {
            if !take(cx, self.runs[i].place.map(|p| p.file)) {
                continue;
            }

            let end = self
                .runs
                .get(i + 1)
                .map_or(self.items.len(), |next| next.start);
            let mut moved: Option<Run> = None;

            for at in self.runs[i].start..end {
                rewrite(cx, &mut self.items[at]);

                let at = self.items[at].location();

                match &mut moved {
                    Some(run) => {
                        debug_assert!(run.takes(run.owner, at), "a stretch split by a rewrite");
                        run.widen(place(at));
                    }
                    None => {
                        moved = Some(Run {
                            place: place(at),
                            ..self.runs[i]
                        });
                    }
                }
            }

            if let Some(run) = moved {
                self.runs[i] = run;
            }
        }
    }

    /// The facts that may touch `within` (byte offsets) in `file`, in the order they were
    /// recorded. A short log gives those of every stretch in `file` whose facts cover bytes that
    /// touch it, so the facts of other files and other stretches are not read; a long one gives
    /// the facts that touch it. The caller checks each one's own place.
    pub fn within(&self, file: FileId, within: Range<u32>) -> impl Iterator<Item = &T> {
        let mut visited = 0;

        if let Some(found) = self.touching(file, &within, &mut visited) {
            return Box::new(found.into_iter().map(|at| &self.items[at]))
                as Box<dyn Iterator<Item = &T>>;
        }

        Box::new(
            self.runs
                .iter()
                .enumerate()
                .filter(move |(_, run)| {
                    run.place.is_some_and(|place| {
                        place.file == file && place.start <= within.end && within.start <= place.end
                    })
                })
                .flat_map(move |(i, run)| {
                    let end = self
                        .runs
                        .get(i + 1)
                        .map_or(self.items.len(), |next| next.start);

                    self.items[run.start..end].iter()
                }),
        )
    }

    /// The indices of the facts in `file` that touch `within`, in recording order, found by
    /// position; `None` for a log too short for that. `visited` counts the entries looked at.
    fn touching(&self, file: FileId, within: &Range<u32>, visited: &mut u64) -> Option<Vec<usize>> {
        if self.items.len() < INDEXED_FROM {
            return None;
        }

        let index = self.places_of(file);
        let mut found = index.touching(within.start, within.end, visited);

        found.sort_unstable();

        // The facts recorded since the index was made.
        for (at, item) in self.items.iter().enumerate().skip(index.covered) {
            *visited += 1;

            if item.location().is_some_and(|place| {
                place.file == file && place.start <= within.end && within.start <= place.end
            }) {
                found.push(at);
            }
        }

        Some(found)
    }

    /// The position index of `file`'s facts, made again when many facts were recorded since.
    fn places_of(&self, file: FileId) -> Arc<PositionIndex> {
        let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);

        if let Some(index) = places.get(&file)
            && index.covered <= self.items.len()
            && self.items.len() - index.covered <= index.covered / 4 + INDEXED_FROM
        {
            return index.clone();
        }

        let covered = self.items.len();
        let in_file = self
            .runs
            .iter()
            .enumerate()
            .filter(|(_, run)| run.place.is_some_and(|place| place.file == file))
            .flat_map(|(i, run)| {
                let end = self.runs.get(i + 1).map_or(covered, |next| next.start);

                (run.start..end).filter_map(|at| {
                    self.items[at]
                        .location()
                        .filter(|place| place.file == file)
                        .map(|place| (at, place.start, place.end))
                })
            });
        let index = Arc::new(PositionIndex::new(in_file, covered));

        places.insert(file, index.clone());
        index
    }

    /// The facts placed in a file `wanted` takes, with their indices, in the order they were
    /// recorded: the facts of other files are not read.
    pub fn in_files(&self, wanted: impl Fn(FileId) -> bool) -> impl Iterator<Item = (usize, &T)> {
        self.runs
            .iter()
            .enumerate()
            .filter(move |(_, run)| run.place.is_some_and(|place| wanted(place.file)))
            .flat_map(|(i, run)| {
                let end = self
                    .runs
                    .get(i + 1)
                    .map_or(self.items.len(), |next| next.start);

                (run.start..end).zip(&self.items[run.start..end])
            })
    }
}

impl<T> OwnedLog<T> {
    /// Drops what `within` found by position: the facts it was made from changed.
    fn forget_places(&mut self) {
        self.places
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Removes the fact at `at`; the others keep their owners and order.
    pub fn remove(&mut self, at: usize) -> T {
        self.forget_places();

        let item = self.items.remove(at);
        let run = self.runs.partition_point(|run| run.start <= at) - 1;

        for run in &mut self.runs[run + 1..] {
            run.start -= 1;
        }

        if self
            .runs
            .get(run + 1)
            .map_or(self.items.len(), |next| next.start)
            == self.runs[run].start
        {
            self.runs.remove(run);
        }

        item
    }

    /// Takes every fact out with the owner that recorded it, leaving the log empty.
    pub fn take_all(&mut self) -> Vec<(Owner, T)> {
        self.forget_places();

        let runs = std::mem::take(&mut self.runs);
        let mut items = std::mem::take(&mut self.items).into_iter();
        let mut out = Vec::with_capacity(items.len());

        for (i, run) in runs.iter().enumerate() {
            let count = runs
                .get(i + 1)
                .map_or(usize::MAX, |next| next.start - run.start);

            out.extend(items.by_ref().take(count).map(|item| (run.owner, item)));
        }

        out
    }

    /// Keeps the first `len` facts (a sketch's are dropped this way).
    pub fn truncate(&mut self, len: usize) {
        if len < self.items.len() {
            self.forget_places();
        }

        self.items.truncate(len);

        while self.runs.last().is_some_and(|run| run.start >= len) {
            self.runs.pop();
        }
    }

    /// Removes the facts `owner` recorded and returns them; the others keep their order. The
    /// facts before the owner's first stretch stay where they are, so taking back what was
    /// recorded last (a body checked again, then edited again) costs only its own facts.
    pub fn retract(&mut self, owner: Owner) -> Vec<T> {
        self.retract_all(|by| by == owner)
    }

    /// `retract` for every owner `gone` takes, in one pass over the facts.
    pub(crate) fn retract_all(&mut self, gone: impl Fn(Owner) -> bool) -> Vec<T> {
        let Some(first) = self.runs.iter().position(|run| gone(run.owner)) else {
            return Vec::new();
        };

        self.forget_places();
        let len = self.items.len();
        let tail = self.runs.split_off(first);
        let (mut run, mut at) = (0, tail[0].start);
        let mut goes = true;

        crate::stats::FACTS_PASSED.add((len - at) as u64);

        let removed = self
            .items
            .extract_if(tail[0].start.., |_| {
                while let Some(next) = tail.get(run + 1).filter(|next| next.start <= at) {
                    run += 1;
                    goes = gone(next.owner);
                }

                at += 1;
                goes
            })
            .collect();
        let mut taken = 0;

        for (i, run) in tail.iter().enumerate() {
            if gone(run.owner) {
                taken += tail.get(i + 1).map_or(len, |next| next.start) - run.start;
                continue;
            }

            // The stretches on either side of an owner's join when they are one owner's in one
            // file.
            match self.runs.last_mut() {
                Some(last)
                    if last.owner == run.owner
                        && last.place.map(|p| p.file) == run.place.map(|p| p.file) =>
                {
                    last.widen(run.place);
                }
                _ => self.runs.push(Run {
                    start: run.start - taken,
                    ..*run
                }),
            }
        }

        removed
    }

    /// Where the facts of the owners `of` takes are, as `(start, length)` stretches, the last
    /// first: the order in which taking them out leaves the earlier positions standing.
    pub(crate) fn stretches_of(
        &self,
        of: impl Fn(Owner) -> bool,
    ) -> impl Iterator<Item = (usize, usize)> {
        self.runs
            .iter()
            .enumerate()
            .rev()
            .filter(move |(_, run)| of(run.owner))
            .map(|(i, run)| {
                let end = self
                    .runs
                    .get(i + 1)
                    .map_or(self.items.len(), |next| next.start);

                (run.start, end - run.start)
            })
    }

    /// How many of the first `at` facts the owners `of` takes recorded.
    pub(crate) fn count_before(&self, of: impl Fn(Owner) -> bool, at: usize) -> usize {
        self.runs
            .iter()
            .enumerate()
            .take_while(|(_, run)| run.start < at)
            .filter(|(_, run)| of(run.owner))
            .map(|(i, run)| {
                let end = self
                    .runs
                    .get(i + 1)
                    .map_or(self.items.len(), |next| next.start);

                end.min(at) - run.start
            })
            .sum()
    }

    /// Whether `owner` recorded anything.
    pub fn has(&self, owner: Owner) -> bool {
        self.runs.iter().any(|run| run.owner == owner)
    }

    /// Every fact with the owner that recorded it, in order.
    pub fn iter_owned(&self) -> impl Iterator<Item = (Owner, &T)> {
        self.runs.iter().enumerate().flat_map(move |(i, run)| {
            let end = self
                .runs
                .get(i + 1)
                .map_or(self.items.len(), |next| next.start);

            self.items[run.start..end]
                .iter()
                .map(move |item| (run.owner, item))
        })
    }

    /// The facts `owner` recorded, in order.
    pub fn of(&self, owner: Owner) -> impl Iterator<Item = &T> {
        self.runs
            .iter()
            .enumerate()
            .filter(move |(_, run)| run.owner == owner)
            .flat_map(move |(i, run)| {
                let end = self
                    .runs
                    .get(i + 1)
                    .map_or(self.items.len(), |next| next.start);

                self.items[run.start..end].iter()
            })
    }
}

/// A key of facts, and the file it is in: each file's facts are kept apart, so what reads or
/// moves one file's (`Compiler::ide_rebase_file`) does not read the others'.
pub trait Keyed: Hash + Eq + Copy {
    /// `None` for a key in no file.
    fn file(&self) -> Option<FileId>;

    /// Another file the key holds a span of, where its facts are found from too.
    fn also(&self) -> Option<FileId> {
        None
    }
}

impl Keyed for Span {
    fn file(&self) -> Option<FileId> {
        Some(self.file)
    }
}

impl Keyed for (Span, super::meta::IdeExpansionKind) {
    fn file(&self) -> Option<FileId> {
        Some(self.0.file)
    }
}

/// A use and what it names, which can be in another file.
impl Keyed for (Span, Span) {
    fn file(&self) -> Option<FileId> {
        Some(self.0.file)
    }

    fn also(&self) -> Option<FileId> {
        (self.1.file != self.0.file).then_some(self.1.file)
    }
}

macro_rules! in_no_file {
    ($($t:ty),* $(,)?) => {
        $(impl Keyed for $t {
            fn file(&self) -> Option<FileId> {
                None
            }
        })*
    };
}

in_no_file!(
    u32,
    EntityId,
    ProcId,
    crate::types::TypeId,
    (crate::types::TypeId, crate::intern::Sym),
    (crate::sema::scope::ScopeId, usize),
    (crate::sema::scope::ScopeId, crate::intern::Sym),
);

/// The keys of one file, each with its contributions.
type Keys<K, V> = HashMap<K, Owners<V>>;

/// One fact per key and owner, merged by the caller as the owner records the key again. A key
/// recorded by several owners (a polymorphic body checked once per instance) has one
/// contribution from each; `contributions` yields them in the order the owners first recorded
/// the key, which is the order the facts arrived in.
#[derive(Debug)]
pub struct Contributions<K, V> {
    /// By the file of the key (see `Keyed`).
    by_file: HashMap<Option<FileId>, Keys<K, V>>,
    /// How many keys there are in `by_file`.
    len: usize,
    /// The keys that hold a span of another file too (`Keyed::also`), by that file.
    also: HashMap<FileId, HashSet<K>>,
    /// The keys each owner has a contribution to, to take them back. `None` until something is
    /// taken back, in a compile that is not expected to (`IdeFacts::index_owners_when_asked`):
    /// it is then read out of `by_file`, and kept from there on.
    by_owner: Option<HashMap<Owner, Vec<K>>>,
}

impl<K, V> Default for Contributions<K, V> {
    fn default() -> Self {
        Self {
            by_file: HashMap::default(),
            len: 0,
            also: HashMap::default(),
            by_owner: Some(HashMap::default()),
        }
    }
}

impl<K: Keyed, V> Contributions<K, V> {
    /// `owner` records `new` for `key`: its first contribution to it, or `merge(old, new)` of
    /// the one it made before.
    pub fn record(&mut self, owner: Owner, key: K, new: V, merge: impl FnOnce(&mut V, V)) {
        match self.by_file.entry(key.file()).or_default().entry(key) {
            Entry::Vacant(at) => {
                at.insert(Owners::One((owner, new)));
                self.len += 1;

                if let Some(file) = key.also() {
                    self.also.entry(file).or_default().insert(key);
                }
            }
            Entry::Occupied(mut at) => {
                let list = at.get_mut();

                if let Some(i) = list.position(owner) {
                    merge(&mut list.as_mut_slice()[i].1, new);
                    return;
                }

                list.push((owner, new));
            }
        }

        if let Some(by_owner) = &mut self.by_owner {
            by_owner.entry(owner).or_default().push(key);
        }
    }

    /// Stops keeping each owner's keys until something is taken back.
    pub(crate) fn index_owners_when_asked(&mut self) {
        self.by_owner = None;
    }

    /// `by_owner`, read out of the contributions.
    fn owners_index(by_file: &HashMap<Option<FileId>, Keys<K, V>>) -> HashMap<Owner, Vec<K>> {
        let mut index: HashMap<Owner, Vec<K>> = HashMap::default();

        for (&key, list) in by_file.values().flatten() {
            for &(owner, _) in list.as_slice() {
                index.entry(owner).or_default().push(key);
            }
        }

        index
    }

    /// The keys `owner` has a contribution to.
    fn keys_of(&self, owner: Owner) -> Vec<K> {
        match &self.by_owner {
            Some(by_owner) => by_owner.get(&owner).cloned().unwrap_or_default(),
            None => Self::owners_index(&self.by_file)
                .remove(&owner)
                .unwrap_or_default(),
        }
    }

    /// What each owner that recorded `key` contributed, in the order they began to.
    pub fn contributions<'a>(&'a self, key: &K) -> impl Iterator<Item = &'a V> + use<'a, K, V> {
        self.by_file
            .get(&key.file())
            .and_then(|keys| keys.get(key))
            .into_iter()
            .flat_map(|list| list.as_slice().iter().map(|(_, v)| v))
    }

    /// Every contribution, for a change that applies to all of them.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.by_file
            .values_mut()
            .flat_map(HashMap::values_mut)
            .flat_map(|list| list.as_mut_slice().iter_mut().map(|(_, v)| v))
    }

    /// Every key with a contribution.
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.by_file.values().flat_map(HashMap::keys)
    }

    /// The keys with a contribution in `file`, without reading the other files'.
    pub fn keys_in(&self, file: FileId) -> impl Iterator<Item = &K> {
        self.by_file
            .get(&Some(file))
            .into_iter()
            .flat_map(HashMap::keys)
    }

    /// How many keys have a contribution.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Removes the contributions `owner` made.
    pub fn retract(&mut self, owner: Owner) {
        let by_owner = self
            .by_owner
            .get_or_insert_with(|| Self::owners_index(&self.by_file));

        for key in by_owner.remove(&owner).unwrap_or_default() {
            let Some(keys) = self.by_file.get_mut(&key.file()) else {
                continue;
            };
            let gone = keys.get_mut(&key).is_some_and(|list| list.remove(owner));

            if gone {
                keys.remove(&key);
                self.len -= 1;

                if keys.is_empty() {
                    self.by_file.remove(&key.file());
                }

                self.forget_also(key);
            }
        }
    }

    /// Whether `owner` has a contribution to any key.
    pub fn has(&self, owner: Owner) -> bool {
        match &self.by_owner {
            Some(by_owner) => by_owner.contains_key(&owner),
            None => !self.keys_of(owner).is_empty(),
        }
    }

    /// Takes `key` out of `also`.
    fn forget_also(&mut self, key: K) {
        if let Some(file) = key.also()
            && let Some(keys) = self.also.get_mut(&file)
        {
            keys.remove(&key);

            if keys.is_empty() {
                self.also.remove(&file);
            }
        }
    }

    /// Rewrite the keys that hold a span of a file `take` takes (in it, or in `also`), and
    /// their contributions with `value`; the other files' are not read. `key` returns whether
    /// it changed the key, `None` to drop the key with every owner's contribution; all three
    /// get `cx`. The owners and their order stay. Two keys must not become one.
    pub(crate) fn respan<C: ?Sized>(
        &mut self,
        cx: &mut C,
        take: impl Fn(&C, Option<FileId>) -> bool,
        key: impl Fn(&mut C, &mut K) -> Option<bool>,
        value: impl Fn(&mut C, &mut V),
    ) {
        // Each key that changed: where it goes, `None` when it is dropped.
        let mut moved: HashMap<K, Option<K>> = HashMap::default();
        let mut each = |cx: &mut C, old: &K, list: &mut Owners<V>| {
            let mut new = *old;
            let changed = key(cx, &mut new);

            if changed != Some(false) {
                moved.insert(*old, changed.map(|_| new));
            }

            if changed.is_some() {
                for (_, v) in list.as_mut_slice() {
                    value(cx, v);
                }
            }
        };
        // The keys of files not taken that hold a span of one that is.
        let also: Vec<K> = self
            .also
            .iter()
            .filter(|(file, _)| take(cx, Some(**file)))
            .flat_map(|(_, keys)| keys)
            .filter(|k| !take(cx, k.file()))
            .copied()
            .collect();

        for (&file, keys) in &mut self.by_file {
            if take(cx, file) {
                for (old, list) in keys {
                    each(cx, old, list);
                }
            }
        }

        for old in also {
            let list = self
                .by_file
                .get_mut(&old.file())
                .and_then(|keys| keys.get_mut(&old))
                .expect("invariant: `also` holds keys that are recorded");

            each(cx, &old, list);
        }

        let mut owners: HashSet<Owner> = HashSet::default();
        let mut lists = Vec::new();

        for (old, new) in &moved {
            let keys = self
                .by_file
                .get_mut(&old.file())
                .expect("invariant: read above");
            let list = keys.remove(old).expect("invariant: read above");

            if keys.is_empty() {
                self.by_file.remove(&old.file());
            }

            self.forget_also(*old);
            owners.extend(list.as_slice().iter().map(|(o, _)| *o));

            match new {
                Some(new) => lists.push((*new, list)),
                None => self.len -= 1,
            }
        }

        for (new, list) in lists {
            let clash = self
                .by_file
                .entry(new.file())
                .or_default()
                .insert(new, list);

            debug_assert!(clash.is_none(), "two keys became one");

            if let Some(file) = new.also() {
                self.also.entry(file).or_default().insert(new);
            }
        }

        let Some(by_owner) = &mut self.by_owner else {
            return;
        };

        for owner in owners {
            let Some(keys) = by_owner.get_mut(&owner) else {
                continue;
            };

            keys.retain_mut(|k| match moved.get(k) {
                None => true,
                Some(None) => false,
                Some(Some(new)) => {
                    *k = *new;
                    true
                }
            });

            if keys.is_empty() {
                by_owner.remove(&owner);
            }
        }
    }
}

/// The contributions to one key, one of each owner, in the order the owners began to. Nearly
/// always there is one owner's, kept in place rather than in a list of its own, which would cost
/// an allocation for each key.
#[derive(Debug)]
enum Owners<V> {
    One((Owner, V)),
    Few(Vec<(Owner, V)>),
    /// A key that more than `LISTED` owners recorded, as a popular declaration's is by the
    /// bodies that name it. Every record looks for its owner, so reading the list for it would
    /// cost the square of their number.
    Many(Box<Indexed<V>>),
}

/// The most owners a key finds by reading them.
const LISTED: usize = 16;

#[derive(Debug)]
struct Indexed<V> {
    list: Vec<(Owner, V)>,
    /// Each owner's place in `list`.
    at: HashMap<Owner, usize>,
}

impl<V> Owners<V> {
    fn as_slice(&self) -> &[(Owner, V)] {
        match self {
            Self::One(one) => std::slice::from_ref(one),
            Self::Few(list) => list,
            Self::Many(many) => &many.list,
        }
    }

    /// The contributions, to change what was contributed: not by whom.
    fn as_mut_slice(&mut self) -> &mut [(Owner, V)] {
        match self {
            Self::One(one) => std::slice::from_mut(one),
            Self::Few(list) => list,
            Self::Many(many) => &mut many.list,
        }
    }

    /// Where `owner`'s contribution is in `as_slice`.
    fn position(&self, owner: Owner) -> Option<usize> {
        match self {
            Self::Many(many) => many.at.get(&owner).copied(),
            _ => self.as_slice().iter().position(|(o, _)| *o == owner),
        }
    }

    /// Adds the contribution of an owner that has none.
    fn push(&mut self, item: (Owner, V)) {
        match self {
            Self::Many(many) => {
                many.at.insert(item.0, many.list.len());
                many.list.push(item);
            }
            Self::Few(list) => {
                list.push(item);

                if list.len() > LISTED {
                    let list = std::mem::take(list);
                    let at = list.iter().enumerate().map(|(i, (o, _))| (*o, i)).collect();

                    *self = Self::Many(Box::new(Indexed {
                        list,
                        at,
                    }));
                }
            }
            Self::One(_) => {
                let Self::One(first) = std::mem::replace(self, Self::Few(Vec::new())) else {
                    unreachable!("matched above")
                };

                *self = Self::Few(vec![first, item]);
            }
        }
    }

    /// Takes `owner`'s contribution out; whether none is left.
    fn remove(&mut self, owner: Owner) -> bool {
        match self {
            Self::One((o, _)) => *o == owner,
            Self::Few(list) => {
                list.retain(|(o, _)| *o != owner);
                list.is_empty()
            }
            Self::Many(many) => {
                if let Some(gone) = many.at.remove(&owner) {
                    many.list.remove(gone);

                    for at in many.at.values_mut().filter(|at| **at > gone) {
                        *at -= 1;
                    }
                }

                many.list.is_empty()
            }
        }
    }
}

/// A set of things some owner noted: a member is in the set while any owner has noted it.
#[derive(Debug)]
pub struct OwnedSet<T> {
    notes: Contributions<T, ()>,
}

impl<T> Default for OwnedSet<T> {
    fn default() -> Self {
        Self {
            notes: Contributions::default(),
        }
    }
}

impl<T: Keyed> OwnedSet<T> {
    /// `owner` notes `item`.
    pub fn insert(&mut self, owner: Owner, item: T) {
        self.notes.record(owner, item, (), |(), ()| {});
    }

    /// See `Contributions::index_owners_when_asked`.
    pub(crate) fn index_owners_when_asked(&mut self) {
        self.notes.index_owners_when_asked();
    }

    /// `owner` notes `item`; true when no owner had noted it before. For work that is done once
    /// however many owners reach it: an owner that was not first holds the note too, but the
    /// work stays with the first.
    pub fn insert_first(&mut self, owner: Owner, item: T) -> bool {
        let first = !self.contains(&item);

        self.insert(owner, item);
        first
    }

    /// What `owner` noted.
    pub fn of(&self, owner: Owner) -> Vec<T> {
        self.notes.keys_of(owner)
    }

    /// Whether any owner noted `item`.
    pub fn contains(&self, item: &T) -> bool {
        self.notes.contributions(item).next().is_some()
    }

    /// Every item some owner noted.
    pub fn keys(&self) -> impl Iterator<Item = &T> {
        self.notes.keys()
    }

    /// The owners that noted `item`.
    pub fn owners_of<'a>(&'a self, item: &T) -> impl Iterator<Item = Owner> + use<'a, T> {
        self.notes
            .by_file
            .get(&item.file())
            .and_then(|keys| keys.get(item))
            .into_iter()
            .flat_map(|list| list.as_slice().iter().map(|(o, ())| *o))
    }

    /// Whether `owner` noted `item`.
    pub fn noted_by(&self, owner: Owner, item: &T) -> bool {
        self.notes
            .by_file
            .get(&item.file())
            .and_then(|keys| keys.get(item))
            .is_some_and(|list| list.position(owner).is_some())
    }

    /// How many distinct things are noted.
    pub fn len(&self) -> usize {
        self.notes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// The distinct things noted, in no order.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.notes.keys()
    }

    /// Takes back what `owner` noted; what another owner noted too stays.
    pub fn retract(&mut self, owner: Owner) {
        self.notes.retract(owner);
    }

    /// The members in `file`, without reading the other files'.
    pub fn iter_in(&self, file: FileId) -> impl Iterator<Item = &T> {
        self.notes.keys_in(file)
    }

    /// Rewrite the members of the files `take` takes (see `Contributions::respan`).
    pub(crate) fn respan<C: ?Sized>(
        &mut self,
        cx: &mut C,
        take: impl Fn(&C, Option<FileId>) -> bool,
        item: impl Fn(&mut C, &mut T) -> Option<bool>,
    ) {
        self.notes.respan(cx, take, item, |_, ()| {});
    }

    /// Whether `owner` noted anything.
    pub fn has(&self, owner: Owner) -> bool {
        self.notes.has(owner)
    }
}

#[cfg(test)]
mod tests;
