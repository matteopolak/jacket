//! The units a process keeps in memory for the compiles that follow, shared by every compile
//! that is given the same [`UnitCache`] (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//!
//! Only units of the standard library are kept, and only while the file system names one state
//! of it ([`jaic_syntax::filesystem::FileSystem::stdlib_epoch`]): an entry made in one state is
//! not served in another. What was kept is the unit's records, shared and never copied, so
//! declaring from them does not decode anything.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::bodies::Captured;
use super::disk::{DiskStore, Kind, Written};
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
    /// Functions copied to keep a body: a cache with files holds a body as its bytes and copies
    /// nothing.
    pub body_copies: u32,
    /// Searches of every module of the compile for the one a stored body names as its unit.
    pub unit_scans: u32,
    /// Compile-time runs answered from memory instead of run.
    pub run_hit: u32,
    /// Compile-time runs that were run with no answer held for them.
    pub run_miss: u32,
    /// Answers kept for the compiles that follow.
    pub run_built: u32,
    /// `#modify` blocks answered from memory instead of run.
    pub modify_hit: u32,
}

/// What every compiler of the process used of the cache. A build runs the program in a compiler
/// of its own workspace, so the counts of the one the command line made would miss it.
static TOTAL_USES: std::sync::Mutex<UnitUses> = std::sync::Mutex::new(UnitUses {
    hit: 0,
    miss: 0,
    built: 0,
    refused: 0,
    body_hit: 0,
    body_miss: 0,
    body_built: 0,
    body_copies: 0,
    unit_scans: 0,
    run_hit: 0,
    run_miss: 0,
    run_built: 0,
    modify_hit: 0,
});

impl UnitUses {
    /// What all compilers of this process used so far, a build's workspaces included.
    pub fn total() -> UnitUses {
        *TOTAL_USES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Applies `count` to these counts and to the total of the process.
    pub(in crate::sema) fn note(&mut self, count: impl Fn(&mut UnitUses)) {
        static SETTLED: std::sync::Once = std::sync::Once::new();

        // The process's lock is boxed where long-lived data is, not in the first compile's blocks.
        SETTLED.call_once(|| drop(crate::placement::lock(&TOTAL_USES)));
        count(self);
        count(
            &mut TOTAL_USES
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }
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

/// How a body is held.
enum HeldBody {
    Body(Arc<super::StoredBody>),
    /// The bytes of the body, which a cache with files writes as they are; read as a body when
    /// something asks for it.
    Bytes(Vec<u8>),
}

/// The library state a body was kept in, and the body, or `None` when it cannot be kept.
type KeptBody = (u64, Option<HeldBody>);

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
    /// The compiled functions made since the files were last written, as the entries of a
    /// segment (`Kind::Code`).
    codes: Mutex<CodeLog>,
    snapshots: Mutex<crate::fxhash::HashMap<String, Arc<super::RunSnapshot>>>,
    disk: Mutex<Option<DiskLink>>,
    limit: usize,
    hits: AtomicU64,
    misses: AtomicU64,
    stale: AtomicU64,
    built: AtomicU64,
    refused: AtomicU64,
    evicted: AtomicU64,
}

/// The compiled functions of this run that are not written yet.
#[derive(Default)]
struct CodeLog {
    /// Their keys, so one is kept once.
    seen: crate::fxhash::HashSet<u64>,
    entries: Vec<u8>,
}

/// The files an cache keeps between runs, for the library state `epoch`, and what was made
/// since they were read and is still to be written.
struct DiskLink {
    store: DiskStore,
    epoch: u64,
    dirty: Vec<(Kind, String)>,
    /// The library files read by the compiles that share the cache, which what is written is
    /// tied to, and what each was just before it was read (`disk::file_stamp`).
    library: crate::fxhash::HashMap<String, u64>,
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
            held: crate::placement::mutex(Held::default()),
            bodies: crate::placement::mutex(crate::fxhash::HashMap::default()),
            runs: crate::placement::mutex(crate::fxhash::HashMap::default()),
            modifies: crate::placement::mutex(crate::fxhash::HashMap::default()),
            codes: crate::placement::mutex(CodeLog::default()),
            snapshots: crate::placement::mutex(crate::fxhash::HashMap::default()),
            disk: crate::placement::mutex(None),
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
                drop(held);
                self.unit_from_disk(key, epoch, false)
            }
            None => {
                drop(held);
                self.unit_from_disk(key, epoch, true)
            }
        }
    }

    /// The unit `key` as an earlier run kept it, when there is a disk store for this state.
    fn unit_from_disk(&self, key: &str, epoch: u64, counted: bool) -> Lookup {
        let found = self.read_disk(Kind::Unit, key, epoch, |bytes| {
            super::codec::decode(bytes).map(|records| (Arc::new(records), bytes.len()))
        });

        match found {
            Some(Some((records, bytes))) => {
                self.insert(key, epoch, Some(records.clone()), bytes);
                self.hits.fetch_add(1, Ordering::Relaxed);
                Lookup::Records(records)
            }
            Some(None) => Lookup::Refused,
            None => {
                if counted {
                    self.misses.fetch_add(1, Ordering::Relaxed);
                }

                Lookup::Missing
            }
        }
    }

    /// Reads what an earlier run kept for `key`: `None` when there is nothing, `Some(None)` when
    /// it was noted that nothing can be kept, `Some(Some(value))` made from the bytes by `read`.
    fn read_disk<T>(
        &self,
        kind: Kind,
        key: &str,
        epoch: u64,
        read: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Option<Option<T>> {
        let link = self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let link = link.as_ref().filter(|l| l.epoch == epoch)?;

        match link.store.get(kind, key)? {
            Some(bytes) => read(bytes).map(Some),
            None => Some(None),
        }
    }

    /// The compiled function an earlier run kept under `key`, or `None`. A key is made from
    /// everything the code depends on, so what is found is used as it is: it is not tied to the
    /// library state the units are. What this run made is not answered: nothing in one run asks
    /// for the same function twice.
    pub fn code(&self, key: &str) -> Option<Vec<u8>> {
        let link = self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        link.as_ref()?
            .store
            .get(Kind::Code, key)?
            .map(<[u8]>::to_vec)
    }

    /// Keeps `bytes` as the compiled function `key`, to be written by [`Self::flush_disk`]. A
    /// cache with no files keeps nothing.
    pub fn put_code(&self, key: &str, bytes: &[u8]) {
        if self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_none()
        {
            return;
        }

        let mut codes = self
            .codes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if codes.seen.insert(super::disk::key_hash_of(key)) {
            super::disk::encode_entry(&mut codes.entries, Kind::Code, key, bytes);
        }
    }

    /// What the library file `path` is, for [`Self::note_library_file`] once it has been read.
    /// `None` when this cache is not written to files, which are what is tied to it.
    pub(crate) fn library_stamp(&self, path: &std::path::Path) -> Option<u64> {
        self.disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()?
            .store
            .stamp_of(path)
    }

    /// Notes that a compile reads the library file `path`, which was `stamp` before it was read.
    /// Every compile that shares the cache does: a build program's own, and that of each
    /// workspace it makes. The first reading counts, so a file that changes while the build runs
    /// is not what it was noted as.
    pub(in crate::sema) fn note_library_file(&self, path: &std::path::Path, stamp: u64) {
        if let Some(link) = self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
        {
            link.library
                .entry(path.to_string_lossy().into_owned())
                .or_insert(stamp);
        }
    }

    /// Notes that the entry `key` is new and is to be written by [`Self::flush_disk`].
    fn note_dirty(&self, kind: Kind, key: &str, epoch: u64) {
        if let Some(link) = self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
            .filter(|l| l.epoch == epoch)
        {
            link.dirty.push((kind, key.to_owned()));
        }
    }

    /// Keeps what this cache makes in the files of `store`, which were read for the library state
    /// `epoch`, and answers from them what it does not hold.
    pub fn attach_disk(&self, store: DiskStore, epoch: u64) {
        *self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(DiskLink {
            store,
            epoch,
            dirty: Vec::new(),
            library: crate::fxhash::HashMap::default(),
        });
    }

    /// Writes what was made since the files were read, or since the last flush, as one new file,
    /// tied to the library files that the compiles sharing the cache read. A cache with no files,
    /// or with nothing new, writes nothing; a write that fails is not an error of the compile.
    pub fn flush_disk(&self) {
        let (dirty, epoch) = {
            let mut guard = self
                .disk
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(link) = guard.as_mut() else {
                return;
            };

            (std::mem::take(&mut link.dirty), link.epoch)
        };
        let mut written: Vec<(Kind, String, Option<Vec<u8>>)> = Vec::new();

        for (kind, key) in dirty {
            let payload = match kind {
                Kind::Unit => self
                    .lock()
                    .entries
                    .get(&key)
                    .filter(|e| e.epoch == epoch)
                    .map(|e| e.records.as_ref().map(|r| super::codec::encode(r))),
                Kind::Body => self
                    .bodies
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&key)
                    .filter(|(at, _)| *at == epoch)
                    .map(|(_, b)| {
                        b.as_ref().map(|b| match b {
                            HeldBody::Body(body) => jaic_codec::to_bytes(&**body),
                            HeldBody::Bytes(bytes) => bytes.clone(),
                        })
                    }),
                Kind::Run => self
                    .runs
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&key)
                    .filter(|(at, _)| *at == epoch)
                    .map(|(_, r)| r.as_ref().map(|r| jaic_codec::to_bytes(&**r))),
                Kind::Modify => self
                    .modifies
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&key)
                    .filter(|(at, _)| *at == epoch)
                    .map(|(_, m)| m.as_ref().map(|m| jaic_codec::to_bytes(&**m))),
                // Written from the log below.
                Kind::Code => None,
            };

            if let Some(payload) = payload {
                written.push((kind, key, payload));
            }
        }

        let entries: Vec<Written<'_>> = written
            .iter()
            .map(|(kind, key, payload)| Written {
                kind: *kind,
                key,
                payload: payload.as_deref(),
            })
            .collect();

        let codes = {
            let mut log = self
                .codes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);

            log.seen.clear();
            std::mem::take(&mut log.entries)
        };

        if let Some(link) = self
            .disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            let _ = link.store.write_encoded(&entries, &codes, || {
                link.library.iter().map(|(p, s)| (p.clone(), *s)).collect()
            });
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
        self.note_dirty(Kind::Unit, key, epoch);
    }

    /// Notes that the unit `key` cannot be kept in the library state `epoch`.
    pub fn refuse(&self, key: &str, epoch: u64) {
        self.refused.fetch_add(1, Ordering::Relaxed);
        self.insert(key, epoch, None, 0);
        self.note_dirty(Kind::Unit, key, epoch);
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
        let held = {
            let mut bodies = self
                .bodies
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);

            match bodies.get_mut(key).filter(|(at, _)| *at == epoch) {
                Some((_, Some(HeldBody::Body(body)))) => Some(Some(body.clone())),
                Some((_, None)) => Some(None),
                // Kept as bytes: read, and held as the body from then on.
                Some((_, kept @ Some(HeldBody::Bytes(_)))) => {
                    let body = match kept {
                        Some(HeldBody::Bytes(bytes)) => {
                            jaic_codec::from_bytes::<super::StoredBody>(bytes).map(Arc::new)
                        }
                        _ => None,
                    };

                    if let Some(body) = &body {
                        *kept = Some(HeldBody::Body(body.clone()));
                    }

                    Some(body)
                }
                None => None,
            }
        };

        if held.is_some() {
            return held;
        }

        let found = self.read_disk(Kind::Body, key, epoch, |bytes| {
            jaic_codec::from_bytes::<super::StoredBody>(bytes).map(Arc::new)
        })?;

        self.bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned(), (epoch, found.clone().map(HeldBody::Body)));
        Some(found)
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

    /// Whether a body is better given to [`Self::put_body`] as its bytes: the cache has files to
    /// write them to, which need nothing else of it.
    pub fn holds_bodies_as_bytes(&self) -> bool {
        self.disk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
    }

    /// Keeps `body` under `key` in the library state `epoch`; `None` notes that it cannot be
    /// kept, so it is not tried again.
    pub(in crate::sema) fn put_body(&self, key: String, epoch: u64, body: Option<Captured>) {
        let held = body.map(|body| match body {
            Captured::Body(body) => HeldBody::Body(Arc::new(*body)),
            Captured::Bytes(bytes) => HeldBody::Bytes(bytes),
        });

        self.bodies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.clone(), (epoch, held));
        self.note_dirty(Kind::Body, &key, epoch);
    }

    /// What is kept for the run under `key` in the library state `epoch`: `None` when nothing is,
    /// `Some(None)` when the run cannot be answered from memory.
    pub fn run(&self, key: &str, epoch: u64) -> Option<Option<Arc<Vec<super::StoredValue>>>> {
        let held = self
            .runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .filter(|(at, _)| *at == epoch)
            .map(|(_, values)| values.clone());

        if held.is_some() {
            return held;
        }

        let found = self.read_disk(Kind::Run, key, epoch, |bytes| {
            jaic_codec::from_bytes::<Vec<super::StoredValue>>(bytes).map(Arc::new)
        })?;

        self.runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned(), (epoch, found.clone()));
        Some(found)
    }

    /// What an editor kept of the run `key`, which started programs.
    pub fn snapshot(&self, key: &str) -> Option<Arc<super::RunSnapshot>> {
        self.snapshots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    /// Keeps what an editor saw of the run `key`.
    pub fn put_snapshot(&self, key: String, snapshot: super::RunSnapshot) {
        let mut held = self
            .snapshots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if held.len() >= 512 {
            held.clear();
        }

        // What the cache keeps is for the compiles after this one: its key, the program's
        // command line and the table's growth are made apart from this compile's blocks.
        crate::placement::long_lived(|| {
            let kept = super::RunSnapshot {
                unportable: snapshot.unportable.clone(),
                ran: snapshot.ran.clone(),
                ..snapshot
            };

            held.insert(key.clone(), Arc::new(kept));
        });
    }

    /// Forgets every snapshot of a run (the editor's settings changed).
    pub fn clear_snapshots(&self) {
        self.snapshots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    /// Keeps what a run gave under `key`; `None` notes that it cannot be answered from memory.
    pub fn put_run(&self, key: String, epoch: u64, values: Option<Arc<Vec<super::StoredValue>>>) {
        self.runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.clone(), (epoch, values));
        self.note_dirty(Kind::Run, &key, epoch);
    }

    /// What is kept for the `#modify` block under `key` in the library state `epoch`.
    pub fn modify(&self, key: &str, epoch: u64) -> Option<Option<Arc<super::StoredModify>>> {
        let held = self
            .modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .filter(|(at, _)| *at == epoch)
            .map(|(_, answer)| answer.clone());

        if held.is_some() {
            return held;
        }

        let found = self.read_disk(Kind::Modify, key, epoch, |bytes| {
            jaic_codec::from_bytes::<super::StoredModify>(bytes).map(Arc::new)
        })?;

        self.modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned(), (epoch, found.clone()));
        Some(found)
    }

    /// Keeps what a `#modify` block gave under `key`; `None` notes that it cannot be kept.
    pub fn put_modify(&self, key: String, epoch: u64, answer: Option<Arc<super::StoredModify>>) {
        self.modifies
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.clone(), (epoch, answer));
        self.note_dirty(Kind::Modify, &key, epoch);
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
