//! Process-wide string interner. Symbols are cheap copyable handles compared by number.
//!
//! Every thread interns into the same table, so a `Sym` means the same spelling wherever it goes:
//! parse workers, the checker, and the threads a compile-time run starts.
//!
//! - Spellings live in an append-only table of fixed segments that never move. `as_str` is two
//!   loads, with no lock and no thread-local.
//! - New spellings go through one of `SHARDS` maps, picked by hash, under its mutex. The number is
//!   taken from `NEXT`, so numbers are unique but their order follows thread timing.
//! - Each thread keeps a cache of the symbols it has seen (`LOCAL`), so after warm-up an intern is
//!   one hash lookup in a thread-local table, as it was when the interner was per thread.
//! - A spelling is hashed once. The shards and the caches are the same open-addressing `Table`,
//!   which stores 32 bits of each hash beside the symbol, so neither a miss in the cache nor a
//!   hit in a shard hashes again, and growing a table moves entries without touching the
//!   spellings. An entry is 8 bytes: its spelling is read through the symbol.
//!
//! **Publication.** A slot is written before its shard unlocks, and a thread gets a `Sym` only
//! from that shard (under the lock), from its own cache (filled from the shard), or from another
//! thread through something that synchronises (a lock, a join, a channel). Each of those orders
//! the slot's writes before any `as_str`, so the slot fields can be relaxed atomics.
use std::cell::RefCell;
use std::fmt;
use std::hash::{BuildHasher, BuildHasherDefault};
use std::mem::MaybeUninit;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::fxhash::FxHasher;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
/// A handle to an interned spelling. Two symbols are equal exactly when their text is, and copying
/// or comparing one is a `u32` operation.
pub struct Sym(u32);

/// Slots per segment, and the most segments: room for 16M distinct spellings.
const SEGMENT: usize = 4096;

const SEGMENTS: usize = 4096;
const SHARDS: usize = 64;

/// A thread's cache is dropped when it grows past this (it refills from the shards).
const LOCAL_LIMIT: usize = 1 << 20;

struct Slot {
    ptr: AtomicPtr<u8>,
    len: AtomicU32,
}

type Segment = [Slot; SEGMENT];

/// A shard of the global table, with the memory its new spellings are copied into.
struct Shard {
    table: Table,
    spellings: Spellings,
}

impl Shard {
    const fn new() -> Shard {
        Shard {
            table: Table::new(),
            spellings: Spellings {
                free: &mut [],
            },
        }
    }
}

/// Spellings live as long as the process, so they are copied into blocks that are never freed
/// rather than allocated one by one.
struct Spellings {
    /// The unused end of the current block, never written.
    free: &'static mut [MaybeUninit<u8>],
}

impl Spellings {
    /// The size of a block; a spelling of a quarter of that or more gets a block of its own.
    const BLOCK: usize = 4096;

    /// A copy of `text` that lives for the rest of the process.
    fn keep(&mut self, text: &str) -> &'static str {
        if text.len() >= Self::BLOCK / 4 {
            return Box::leak(text.into());
        }

        if text.len() > self.free.len() {
            self.free = Box::leak(Box::new_uninit_slice(Self::BLOCK));
        }

        let (copy, rest) = std::mem::take(&mut self.free).split_at_mut(text.len());
        let copy = copy.write_copy_of_slice(text.as_bytes());

        self.free = rest;

        // SAFETY: `copy` holds the bytes of `text`, which is UTF-8.
        #[allow(unsafe_code)]
        unsafe {
            std::str::from_utf8_unchecked(copy)
        }
    }
}

/// A symbol's number marking a free place in a `Table` (never a real one: there are at most
/// `SEGMENT * SEGMENTS` of those).
const FREE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Entry {
    /// The spelling's hash folded to 32 bits, enough to place it and to skip most mismatches.
    tag: u32,
    sym: Sym,
}

impl Entry {
    const FREE: Entry = Entry {
        tag: 0,
        sym: Sym(FREE),
    };
}

/// `hash` folded to an entry's tag.
fn tag(hash: u64) -> u32 {
    (hash ^ (hash >> 32)) as u32
}

/// Spellings to symbols: open addressing with linear probing, at most half full.
struct Table {
    entries: Vec<Entry>,
    len: usize,
}

impl Table {
    const fn new() -> Table {
        Table {
            entries: Vec::new(),
            len: 0,
        }
    }

    #[inline]
    fn find(&self, tag: u32, text: &str) -> Option<Entry> {
        let mask = self.entries.len().checked_sub(1)?;
        let mut at = self.home(tag);

        loop {
            let entry = &self.entries[at];

            if entry.sym.0 == FREE {
                return None;
            }

            if entry.tag == tag && entry.sym.as_str() == text {
                return Some(*entry);
            }

            at = (at + 1) & mask;
        }
    }

    /// Where probing for `tag` starts. The multiply spreads the whole tag into the top bits,
    /// which the index takes: low bits alone cluster badly under linear probing.
    fn home(&self, tag: u32) -> usize {
        (u64::from(tag).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            >> (64 - self.entries.len().trailing_zeros())) as usize
    }

    /// Adds an entry whose spelling is not in the table.
    fn insert(&mut self, entry: Entry) {
        if (self.len + 1) * 2 > self.entries.len() {
            self.grow();
        }

        self.place(entry);
        self.len += 1;
    }

    fn place(&mut self, entry: Entry) {
        let mask = self.entries.len() - 1;
        let mut at = self.home(entry.tag);

        while self.entries[at].sym.0 != FREE {
            at = (at + 1) & mask;
        }

        self.entries[at] = entry;
    }

    fn grow(&mut self) {
        let capacity = (self.entries.len() * 2).max(64);
        let old = std::mem::replace(
            &mut self.entries,
            crate::placement::long_lived(|| vec![Entry::FREE; capacity]),
        );

        for entry in old.into_iter().filter(|entry| entry.sym.0 != FREE) {
            self.place(entry);
        }
    }

    fn clear(&mut self) {
        *self = Table::new();
    }
}

static TABLE: [AtomicPtr<Segment>; SEGMENTS] = [const { AtomicPtr::new(null_mut()) }; SEGMENTS];

static SHARD: [Mutex<Shard>; SHARDS] = [const { Mutex::new(Shard::new()) }; SHARDS];

static NEXT: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static LOCAL: RefCell<Table> = const { RefCell::new(Table::new()) };
}

/// The calling thread's cache of symbols, borrowed once for many [`Local::intern`] calls: a
/// caller that interns thousands of spellings in a row (the lexer) pays for the thread-local
/// lookup once instead of per spelling. While one is alive no other [`Sym::intern`] may run on
/// the thread.
pub struct Local<'a>(&'a mut Table);

/// Runs `f` with the calling thread's [`Local`].
pub fn with_local<R>(f: impl FnOnce(&mut Local<'_>) -> R) -> R {
    LOCAL.with_borrow_mut(|table| f(&mut Local(table)))
}

impl Local<'_> {
    /// [`Sym::intern`].
    #[inline]
    pub fn intern(&mut self, text: &str) -> Sym {
        let hash = BuildHasherDefault::<FxHasher>::new().hash_one(text);
        let local = &mut *self.0;

        if let Some(entry) = local.find(tag(hash), text) {
            return entry.sym;
        }

        let entry = global(hash, text);

        if local.len >= LOCAL_LIMIT {
            local.clear();
        }

        local.insert(entry);
        entry.sym
    }
}

impl Sym {
    /// The symbol for `text`, adding the spelling to the table the first time it is seen. A new
    /// spelling is copied into memory that lives for the rest of the process.
    pub fn intern(text: &str) -> Sym {
        with_local(|local| local.intern(text))
    }

    /// The spelling. Takes no lock.
    pub fn as_str(self) -> &'static str {
        let i = self.0 as usize;
        let segment = TABLE[i / SEGMENT].load(Ordering::Acquire);

        debug_assert!(!segment.is_null());
        // SAFETY: a `Sym` exists only once its slot is written and published (module docs), and
        // segments are never freed.
        #[allow(unsafe_code)]
        unsafe {
            let slot = &(*segment)[i % SEGMENT];
            let (ptr, len) = (
                slot.ptr.load(Ordering::Relaxed),
                slot.len.load(Ordering::Relaxed),
            );

            std::str::from_utf8_unchecked(std::slice::from_raw_parts(ptr, len as usize))
        }
    }

    /// The symbol's number. Numbers are unique but their order depends on thread timing, so nothing
    /// may rely on it.
    pub fn index(self) -> u32 {
        self.0
    }
}

/// The entry for `text` from its shard, numbering it (and keeping a copy of the spelling) the
/// first time.
fn global(hash: u64, text: &str) -> Entry {
    static SETTLED: std::sync::Once = std::sync::Once::new();

    // Where a mutex boxes itself on its first lock, the boxes are made once, where long-lived
    // data is, and not in the blocks of whichever compile first takes each shard.
    SETTLED.call_once(|| {
        crate::placement::long_lived(|| {
            for shard in &SHARD {
                drop(shard.lock());
            }
        });
    });
    let mut shard = SHARD[(hash >> 58) as usize % SHARDS]
        .lock()
        .unwrap_or_else(PoisonError::into_inner);

    if let Some(entry) = shard.table.find(tag(hash), text) {
        return entry;
    }

    // The table lives as long as the process: a spelling is never made among a compile's own
    // blocks (see `placement`).
    crate::placement::long_lived(|| new_spelling(&mut shard, hash, text))
}

/// Adds `text`, which the shard does not know, to the table.
fn new_spelling(shard: &mut Shard, hash: u64, text: &str) -> Entry {
    let spelling = shard.spellings.keep(text);
    let mut gap = 0;

    if let Some(seed) = crate::knobs::sym_scramble() {
        gap = crate::knobs::scramble_gap(seed, hash, 4);
    }

    let index = NEXT.fetch_add(1 + gap, Ordering::Relaxed) + gap;
    let slot = slot(index as usize);

    slot.ptr
        .store(spelling.as_ptr().cast_mut(), Ordering::Relaxed);
    slot.len.store(spelling.len() as u32, Ordering::Relaxed);
    let entry = Entry {
        tag: tag(hash),
        sym: Sym(index),
    };

    shard.table.insert(entry);
    entry
}

/// The slot for symbol number `index`, installing its segment if this is the first.
fn slot(index: usize) -> &'static Slot {
    let Some(entry) = TABLE.get(index / SEGMENT) else {
        panic!("more than {} distinct identifiers", SEGMENT * SEGMENTS);
    };
    let mut segment = entry.load(Ordering::Acquire);

    if segment.is_null() {
        let slots: Box<[Slot]> = (0..SEGMENT)
            .map(|_| Slot {
                ptr: AtomicPtr::new(null_mut()),
                len: AtomicU32::new(0),
            })
            .collect();
        let fresh =
            Box::into_raw(Box::<Segment>::try_from(slots).unwrap_or_else(|_| unreachable!()));

        segment =
            match entry.compare_exchange(null_mut(), fresh, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => fresh,
                Err(installed) => {
                    // SAFETY: `fresh` was never published.
                    #[allow(unsafe_code)]
                    drop(unsafe { Box::from_raw(fresh) });
                    installed
                }
            };
    }

    // SAFETY: installed segments live for the rest of the process.
    #[allow(unsafe_code)]
    unsafe {
        &(*segment)[index % SEGMENT]
    }
}

impl<Cx: ?Sized> structeq::StructEq<Cx> for Sym {
    fn struct_eq(&self, other: &Self, _: &Cx) -> bool {
        self == other
    }
}

impl fmt::Debug for Sym {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`", self.as_str())
    }
}

impl fmt::Display for Sym {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Convenience: `sym!("name")` interns a literal.
#[macro_export]
macro_rules! sym {
    ($s:expr) => {
        $crate::intern::Sym::intern($s)
    };
}

#[cfg(test)]
mod tests {
    use super::Sym;

    /// Threads interning overlapping and distinct spellings agree on every symbol, and every
    /// symbol reads back its spelling on every thread.
    #[test]
    fn threads_share_one_table() {
        let threads: Vec<_> = (0..8)
            .map(|t| {
                std::thread::spawn(move || {
                    (0..20_000)
                        .map(|i| {
                            let text = if i % 2 == 0 {
                                format!("shared_{i}")
                            } else {
                                format!("thread_{t}_{i}")
                            };
                            let sym = Sym::intern(&text);

                            assert_eq!(sym.as_str(), text);
                            (text, sym)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();

        for result in &results {
            for (text, sym) in result {
                assert_eq!(Sym::intern(text), *sym);
                assert_eq!(sym.as_str(), text);
            }
        }
    }

    /// Spellings of every length read back whole, across the ends of the shared blocks and for
    /// spellings too long to share one.
    #[test]
    fn spellings_of_every_length_read_back() {
        let texts: Vec<String> = (0..3000)
            .map(|i| format!("{}{i}", "s".repeat(i % 1500)))
            .collect();
        let syms: Vec<Sym> = texts.iter().map(|text| Sym::intern(text)).collect();

        for (text, sym) in texts.iter().zip(&syms) {
            assert_eq!(sym.as_str(), text);
            assert_eq!(Sym::intern(text), *sym);
        }
    }
}
