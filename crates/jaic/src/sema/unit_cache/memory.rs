//! The units a process keeps in memory for the compiles that follow, shared by every compile
//! that is given the same [`UnitCache`] ([module cache](../../../../../docs/compiler/module-cache.md)).
//!
//! Only units of the standard library are kept, and only while the file system names one state
//! of it ([`jaic_syntax::filesystem::FileSystem::stdlib_epoch`]): an entry made in one state is
//! not served in another. What was kept is the unit's records, shared and never copied, so
//! declaring from them does not decode anything.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::records::UnitRecords;

/// A unit and the compile configuration its records were made under.
pub type UnitKey = String;

/// What the cache has answered and holds, as numbers to print.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Units served from memory.
    pub hits: u64,
    /// Units asked for that nothing held.
    pub misses: u64,
    /// Units asked for that were held from another state of the library: dropped.
    pub stale: u64,
    /// Units put in.
    pub built: u64,
    /// Units that cannot be kept (their export asks to run again) and were noted as such.
    pub refused: u64,
    /// Units dropped to stay under the bound.
    pub evicted: u64,
    /// Units held now.
    pub units: u64,
    /// Bytes the held units take, as encoded.
    pub bytes: u64,
}

/// What one compile used of the cache: the line a language server logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnitUses {
    /// Units declared from memory.
    pub hit: u32,
    /// Units declared from source because nothing held them.
    pub miss: u32,
    /// Units made for the cache after the compile.
    pub built: u32,
    /// Units that cannot be kept.
    pub refused: u32,
    /// Bodies taken from memory instead of checked.
    pub body_hit: u32,
    /// Bodies of units that were checked, with none held for them.
    pub body_miss: u32,
    /// Bodies kept for the compiles that follow.
    pub body_built: u32,
    /// Compile-time runs answered from memory instead of run.
    pub run_hit: u32,
    /// Compile-time runs that were run with no answer held for them.
    pub run_miss: u32,
    /// Answers kept for the compiles that follow.
    pub run_built: u32,
    /// `#modify` blocks answered from memory instead of run.
    pub modify_hit: u32,
}

impl std::fmt::Display for UnitUses {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unit cache: {} hit, {} built, {} rerun",
            self.hit, self.built, self.refused
        )
    }
}

/// The library state a body was kept in, and the body, or `None` when it cannot be kept.
type KeptBody = (u64, Option<Arc<super::StoredBody>>);

/// What a compile-time run gave, or `None` for a run that cannot be answered from memory.
/// What a `#modify` block gave, or `None` for one that cannot be answered from memory.
type KeptModify = (u64, Option<Arc<super::StoredModify>>);

type KeptRun = (u64, Option<Arc<Vec<super::StoredValue>>>);

struct Entry {
    /// The state of the library the records were made in.
    epoch: u64,
    /// `None`: the unit's export asks to run again, so there are no records to keep.
    records: Option<Arc<UnitRecords>>,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
struct Held {
    entries: BTreeMap<UnitKey, Entry>,
    bytes: usize,
    clock: u64,
}

/// Units kept in memory, bounded in bytes. Shared between threads.
pub struct UnitCache {
    held: Mutex<Held>,
    bodies: Mutex<crate::fxhash::HashMap<String, KeptBody>>,
    runs: Mutex<crate::fxhash::HashMap<String, KeptRun>>,
    modifies: Mutex<crate::fxhash::HashMap<String, KeptModify>>,
    limit: usize,
    hits: AtomicU64,
    misses: AtomicU64,
    stale: AtomicU64,
    built: AtomicU64,
    refused: AtomicU64,
    evicted: AtomicU64,
}

/// What the answer to a question about a unit is.
pub enum Lookup {
    /// The records of the unit.
    Records(Arc<UnitRecords>),
    /// The unit's export asks to run again: it is declared from source, without trying again.
    Refused,
    /// Nothing is held for the unit in this state of the library.
    Missing,
}

impl UnitCache {
    /// The bytes a cache holds by default: the standard library's units are a few megabytes.
    pub const DEFAULT_LIMIT: usize = 64 << 20;

    pub fn new(limit: usize) -> Self {
        Self {
            held: Mutex::new(Held::default()),
            bodies: Mutex::default(),
            runs: Mutex::default(),
            modifies: Mutex::default(),
            limit,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            stale: AtomicU64::new(0),
            built: AtomicU64::new(0),
            refused: AtomicU64::new(0),
            evicted: AtomicU64::new(0),
        }
    }

    /// The unit `key` in the library state `epoch`.
    pub fn get(&self, key: &str, epoch: u64) -> Lookup {
        let mut held = self.lock();
        let clock = held.clock + 1;

        held.clock = clock;

        match held.entries.get_mut(key) {
            Some(entry) if entry.epoch == epoch => {
                entry.used = clock;

                match &entry.records {
                    Some(records) => {
                        self.hits.fetch_add(1, Ordering::Relaxed);
                        Lookup::Records(records.clone())
                    }
                    None => Lookup::Refused,
                }
            }
            Some(_) => {
                let gone = held.entries.remove(key).map_or(0, |e| e.bytes);

                held.bytes -= gone;
                self.stale.fetch_add(1, Ordering::Relaxed);
                Lookup::Missing
            }
            None => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                Lookup::Missing
            }
        }
    }

    /// The records held, by key.
    pub fn kept(&self) -> Vec<(String, Arc<UnitRecords>)> {
        let mut kept: Vec<_> = self
            .lock()
            .entries
            .iter()
            .filter_map(|(k, e)| Some((k.clone(), e.records.clone()?)))
            .collect();

        kept.sort_by(|a, b| a.0.cmp(&b.0));
        kept
    }

    /// Whether something (records, or that there are none to keep) is held for `key` in `epoch`,
    /// without counting it as a question.
    pub fn knows(&self, key: &str, epoch: u64) -> bool {
        self.lock()
            .entries
            .get(key)
            .is_some_and(|e| e.epoch == epoch)
    }

    /// Keeps `records` as the unit `key` in the library state `epoch`.
    pub fn put(&self, key: &str, epoch: u64, records: Arc<UnitRecords>) {
        let bytes = super::codec::encode(&records).len();

        self.built.fetch_add(1, Ordering::Relaxed);
        self.insert(key, epoch, Some(records), bytes);
    }

    /// Notes that the unit `key` cannot be kept in the library state `epoch`.
    pub fn refuse(&self, key: &str, epoch: u64) {
        self.refused.fetch_add(1, Ordering::Relaxed);
        self.insert(key, epoch, None, 0);
    }

    fn insert(&self, key: &str, epoch: u64, records: Option<Arc<UnitRecords>>, bytes: usize) {
        let mut held = self.lock();

        held.clock += 1;

        let used = held.clock;
        let before = held.entries.remove(key).map_or(0, |e| e.bytes);

        held.bytes = held.bytes - before + bytes;
        held.entries.insert(
            key.to_owned(),
            Entry {
                epoch,
                records,
                bytes,
                used,
            },
        );

        // The least recently used go first; what was just put stays, even over the bound.
        while held.bytes > self.limit && held.entries.len() > 1 {
            let Some(oldest) = held
                .entries
                .iter()
                .filter(|(k, _)| k.as_str() != key)
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            let gone = held.entries.remove(&oldest).map_or(0, |e| e.bytes);

            held.bytes -= gone;
            self.evicted.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// What is kept under `key` in the library state `epoch`: `None` when nothing is, `Some(None)`
    /// when the body cannot be kept.
    pub fn body(&self, key: &str, epoch: u64) -> Option<Option<Arc<super::StoredBody>>> {
        let held = self
            .bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        held.get(key)
            .filter(|(at, _)| *at == epoch)
            .map(|(_, body)| body.clone())
    }

    /// The names of the procedures whose bodies were tried and cannot be kept, sorted, once each
    /// per unit (the name part of the key of `Compiler::body_key`).
    pub fn refused_bodies(&self) -> Vec<String> {
        let held = self
            .bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut names: Vec<String> = held
            .iter()
            .filter(|(_, (_, body))| body.is_none())
            .filter_map(|(key, _)| key.rsplit('\0').nth(2).map(str::to_string))
            .collect();

        names.sort();
        names.dedup();
        names
    }

    /// Keeps `body` under `key` in the library state `epoch`; `None` notes that it cannot be
    /// kept, so it is not tried again.
    pub fn put_body(&self, key: String, epoch: u64, body: Option<Arc<super::StoredBody>>) {
        self.bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, (epoch, body));
    }

    /// What is kept for the run under `key` in the library state `epoch`: `None` when nothing is,
    /// `Some(None)` when the run cannot be answered from memory.
    pub fn run(&self, key: &str, epoch: u64) -> Option<Option<Arc<Vec<super::StoredValue>>>> {
        self.runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .filter(|(at, _)| *at == epoch)
            .map(|(_, values)| values.clone())
    }

    /// Keeps what a run gave under `key`; `None` notes that it cannot be answered from memory.
    pub fn put_run(&self, key: String, epoch: u64, values: Option<Arc<Vec<super::StoredValue>>>) {
        self.runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, (epoch, values));
    }

    /// What is kept for the `#modify` block under `key` in the library state `epoch`.
    pub fn modify(&self, key: &str, epoch: u64) -> Option<Option<Arc<super::StoredModify>>> {
        self.modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .filter(|(at, _)| *at == epoch)
            .map(|(_, answer)| answer.clone())
    }

    /// Keeps what a `#modify` block gave under `key`; `None` notes that it cannot be kept.
    pub fn put_modify(&self, key: String, epoch: u64, answer: Option<Arc<super::StoredModify>>) {
        self.modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, (epoch, answer));
    }

    /// Drops the bodies held and keeps the units, to measure what the bodies save.
    pub fn forget_bodies(&self) {
        self.modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    /// Drops everything held (the library's folders may all be different).
    pub fn clear(&self) {
        self.modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        let mut held = self.lock();

        held.entries.clear();
        held.bytes = 0;
    }

    pub fn stats(&self) -> CacheStats {
        let held = self.lock();

        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            stale: self.stale.load(Ordering::Relaxed),
            built: self.built.load(Ordering::Relaxed),
            refused: self.refused.load(Ordering::Relaxed),
            evicted: self.evicted.load(Ordering::Relaxed),
            units: held
                .entries
                .values()
                .filter(|e| e.records.is_some())
                .count() as u64,
            bytes: held.bytes as u64,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Held> {
        // A panic while holding the lock leaves the maps whole: keep serving.
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Default for UnitCache {
    fn default() -> Self {
        Self::new(Self::DEFAULT_LIMIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sema::unit_cache::records::{UnitRecords, UnitRef};

    fn records(name: &str) -> Arc<UnitRecords> {
        Arc::new(UnitRecords {
            unit: UnitRef {
                path: name.to_owned(),
                params: Vec::new(),
            },
            files: Vec::new(),
            entities: Vec::new(),
            nested_types: Vec::new(),
        })
    }

    fn found(lookup: &Lookup) -> bool {
        matches!(lookup, Lookup::Records(_))
    }

    #[test]
    fn a_unit_is_served_in_the_state_it_was_made_in_and_not_in_another() {
        let cache = UnitCache::default();

        assert!(matches!(cache.get("a", 1), Lookup::Missing));
        cache.put("a", 1, records("a"));
        assert!(found(&cache.get("a", 1)));
        assert!(matches!(cache.get("a", 2), Lookup::Missing), "stale");
        assert!(
            matches!(cache.get("a", 1), Lookup::Missing),
            "a stale entry is dropped, not kept for a state that may come back"
        );

        let stats = cache.stats();

        assert_eq!(
            (stats.hits, stats.misses, stats.stale, stats.built),
            (1, 2, 1, 1)
        );
        assert_eq!((stats.units, stats.bytes), (0, 0));
    }

    #[test]
    fn a_unit_that_cannot_be_kept_is_remembered_as_that() {
        let cache = UnitCache::default();

        cache.refuse("a", 1);
        assert!(matches!(cache.get("a", 1), Lookup::Refused));
        assert!(matches!(cache.get("a", 2), Lookup::Missing));
        assert_eq!(cache.stats().refused, 1);
    }

    #[test]
    fn the_least_recently_used_unit_goes_first_when_the_bound_is_passed() {
        let one = super::super::codec::encode(&records("a")).len();
        let cache = UnitCache::new(one * 2 + one / 2);

        cache.put("a", 1, records("a"));
        cache.put("b", 1, records("b"));
        assert!(found(&cache.get("a", 1)), "a is now newer than b");
        cache.put("c", 1, records("c"));

        assert!(found(&cache.get("a", 1)));
        assert!(matches!(cache.get("b", 1), Lookup::Missing));
        assert!(found(&cache.get("c", 1)));

        let stats = cache.stats();

        assert_eq!(stats.evicted, 1);
        assert_eq!(stats.units, 2);
        assert!(stats.bytes as usize <= one * 2 + one / 2);
    }

    #[test]
    fn a_unit_bigger_than_the_bound_is_still_kept_alone() {
        let cache = UnitCache::new(1);

        cache.put("a", 1, records("a"));
        assert!(found(&cache.get("a", 1)));
        cache.put("b", 1, records("b"));
        assert!(matches!(cache.get("a", 1), Lookup::Missing));
        assert!(found(&cache.get("b", 1)));
    }
}
