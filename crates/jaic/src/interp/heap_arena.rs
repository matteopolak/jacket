//! The heap a sandboxed compile-time program allocates from, owned by the interpreter.
//!
//! The sandbox's `malloc` hands out blocks carved from one reserved region of host memory. A
//! freed block goes back to the arena's free list and stays mapped, so a pointer the program
//! still holds can only ever read the arena's own memory, never memory the host's allocator
//! released. Two bits per 16 bytes record which memory the program may not touch: [`FREED`]
//! for a free block and [`REDZONE`] for the 16 bytes after every block, so an access that runs
//! off the end of one block never lands in the next. [`HeapView::poison`] answers for an
//! address in a few instructions, and the interpreter turns an access to poisoned memory into
//! a trap that names the use after free or the overrun.
#![allow(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use backing::{Access, SPAN, host_pages};

use crate::program_memory::HostAddr;

/// Where the arena's memory comes from: the host's pages.
#[cfg(not(miri))]
mod backing {
    pub(super) use super::super::host_pages::{self, Access};

    /// Bytes of address space the arena reserves.
    pub(super) const SPAN: usize = 64 << 30;
}

/// Miri maps no reservation that is committed later, so under it each arena is one zeroed
/// allocation, small enough to interpret, with everything committed from the start.
#[cfg(miri)]
mod backing {
    /// Bytes of one arena, which its tests stay far below.
    pub(super) const SPAN: usize = 32 << 20;

    #[derive(Clone, Copy)]
    pub(super) enum Access {
        Read,
        ReadWrite,
    }

    pub(super) mod host_pages {
        use std::alloc::Layout;
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicPtr, Ordering};

        use super::Access;

        /// Every reservation not yet released. The arena holds its addresses as numbers, and
        /// Miri counts the arena of the whole process as leaked unless a static points to it.
        static HELD: Mutex<Vec<AtomicPtr<u8>>> = Mutex::new(Vec::new());

        pub(crate) const HAS_PAGES: bool = true;

        fn layout(len: usize) -> Layout {
            Layout::from_size_align(len, granularity()).expect("an arena's size")
        }

        pub(crate) fn granularity() -> usize {
            4096
        }

        pub(crate) fn reserve(len: usize) -> Option<usize> {
            // SAFETY: the arena and its shadow are never empty.
            let memory = unsafe { std::alloc::alloc_zeroed(layout(len)) };

            (!memory.is_null()).then(|| {
                HELD.lock().unwrap().push(AtomicPtr::new(memory));
                memory.expose_provenance()
            })
        }

        pub(crate) fn commit(_at: usize, _len: usize, _access: Access) -> bool {
            true
        }

        pub(crate) fn release(at: usize, len: usize) {
            let mut held = HELD.lock().unwrap();
            let index = held
                .iter()
                .position(|memory| memory.load(Ordering::Relaxed).addr() == at)
                .expect("a reservation");
            let memory = held.swap_remove(index).into_inner();

            // SAFETY: `memory` and `len` are a whole `reserve`, given back once.
            unsafe { std::alloc::dealloc(memory, layout(len)) }
        }
    }

    /// An arena a test made for itself is freed with it, as Miri reports what is left over.
    impl Drop for super::Arena {
        fn drop(&mut self) {
            host_pages::release(self.base, SPAN);
            host_pages::release(self.shadow, SPAN / (super::GRANULE * 4));
        }
    }
}

/// Memory is committed in steps of this many bytes.
const STEP: usize = 1 << 20;

/// Bytes one block's size is a multiple of, and the granule a shadow bit stands for.
const GRANULE: usize = 16;

/// Shadow state of a granule: inside a block the program freed.
pub(crate) const FREED: u8 = 1;

/// Shadow state of a granule: the guard after a block, which no access may touch.
pub(crate) const REDZONE: u8 = 2;

/// The arena of one process.
pub(crate) struct Arena {
    base: usize,
    /// Host address of the shadow map: granule `n` has two bits, [`FREED`] and [`REDZONE`].
    shadow: usize,
    state: Mutex<State>,
}

struct State {
    /// Offset where the next fresh block starts.
    bump: usize,
    /// Offset up to which the heap is committed.
    committed: usize,
    /// Bytes of the shadow bitmap that are committed.
    shadow_committed: usize,
    /// Free blocks: offset to length.
    free: BTreeMap<usize, usize>,
}

/// What the interpreter needs to ask whether a host address is in a free block.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeapView {
    base: u64,
    len: u64,
    shadow: u64,
}

impl HeapView {
    /// No arena: nothing is ever free.
    pub(crate) const NONE: HeapView = HeapView {
        base: 0,
        len: 0,
        shadow: 0,
    };

    /// The shadow bits of the granule holding `host`: `0` for memory the program may use.
    #[inline(always)]
    pub(crate) fn poison(self, host: HostAddr) -> u8 {
        let host = host.0;
        let offset = host.wrapping_sub(self.base);

        if offset >= self.len {
            return 0;
        }

        self.bits(offset)
    }

    /// The shadow bits of the first granule in `host..host + len` that has any, else `0`. It stops
    /// there, so a length that runs far past a block costs no more than the block.
    #[inline(always)]
    pub(crate) fn poison_in(self, host: HostAddr, len: usize) -> u8 {
        let host = host.0;
        let first = host.wrapping_sub(self.base);

        if len == 0 || first >= self.len {
            return 0;
        }

        let last = first.saturating_add(len as u64 - 1).min(self.len - 1);

        (first >> 4..=last >> 4)
            .map(|granule| self.bits(granule << 4))
            .find(|&bits| bits != 0)
            .unwrap_or(0)
    }

    #[inline(always)]
    fn bits(self, offset: u64) -> u8 {
        // SAFETY: `offset` is inside the arena, whose shadow bytes are committed as far as the
        // heap is, and a byte of it is only ever touched through `AtomicU8`.
        let byte = unsafe { &*((self.shadow + (offset >> 6)) as *const AtomicU8) };

        (byte.load(Ordering::Relaxed) >> (((offset >> 4) & 3) << 1)) & (FREED | REDZONE)
    }
}

/// Whether this host has the arena. Without it (a 32-bit host has no address space to reserve) a sandboxed
/// program's blocks are plain host memory, and an access past a block or after a free is not caught.
pub fn has_heap_arena() -> bool {
    Arena::shared().is_some()
}

impl Arena {
    /// The arena every sandbox of this process allocates from; `None` where the host maps no
    /// pages or has no room for it.
    pub(crate) fn shared() -> Option<Arc<Arena>> {
        static SHARED: std::sync::OnceLock<Option<Arc<Arena>>> = std::sync::OnceLock::new();

        SHARED
            .get_or_init(|| crate::placement::long_lived(Arena::new))
            .clone()
    }

    fn new() -> Option<Arc<Arena>> {
        if !host_pages::HAS_PAGES || usize::BITS < 64 {
            return None;
        }

        let base = host_pages::reserve(SPAN)?;
        let Some(shadow) = host_pages::reserve(SPAN / (GRANULE * 4)) else {
            host_pages::release(base, SPAN);
            return None;
        };

        // An access past the committed heap reads its shadow first. Where that reads as zero the
        // access itself faults, so the error names the program's address. Windows charges for
        // committed pages, touched or not, so there the shadow is committed with the heap.
        #[cfg(unix)]
        if !host_pages::commit(shadow, SPAN / (GRANULE * 4), Access::Read) {
            host_pages::release(base, SPAN);
            host_pages::release(shadow, SPAN / (GRANULE * 4));

            return None;
        }

        Some(Arc::new(Arena {
            base,
            shadow,
            state: crate::placement::mutex(State {
                bump: 0,
                committed: 0,
                shadow_committed: 0,
                free: BTreeMap::new(),
            }),
        }))
    }

    /// What the interpreter checks accesses against.
    pub(crate) fn view(&self) -> HeapView {
        HeapView {
            base: self.base as u64,
            len: SPAN as u64,
            shadow: self.shadow as u64,
        }
    }

    /// `size` zeroed bytes aligned to `align` (at most a page): the block's host address, or
    /// `None` when the arena is full or the host cannot back it. A guard granule follows the
    /// block.
    pub(crate) fn alloc(&self, size: usize, align: usize) -> Option<usize> {
        let block = size.max(1).checked_next_multiple_of(GRANULE)?;
        // A size within the arena keeps the offsets below from overflowing.
        let size = block.checked_add(GRANULE).filter(|&size| size <= SPAN)?;
        let align = align.max(GRANULE);
        let mut state = self.state.lock().unwrap();
        let reused = state.free.iter().find_map(|(&at, &len)| {
            let start = at.next_multiple_of(align);

            (start + size <= at + len).then_some((at, len, start))
        });

        if let Some((at, len, start)) = reused {
            // The arena outlives every compile: its free list grows among long-lived blocks.
            crate::placement::long_lived(|| {
                state.free.remove(&at);

                if start > at {
                    state.free.insert(at, start - at);
                }

                if start + size < at + len {
                    state.free.insert(start + size, at + len - start - size);
                }
            });

            // SAFETY: `start..start + size` is committed arena memory that nothing owns.
            unsafe { std::ptr::write_bytes((self.base + start) as *mut u8, 0, block) };
            self.mark_body(start, block, false);
            self.mark(start + block, GRANULE, FREED, false);
            self.mark(start + block, GRANULE, REDZONE, true);

            return Some(self.base + start);
        }

        let start = state.bump.next_multiple_of(align);
        let end = start.checked_add(size)?;

        if end > SPAN {
            return None;
        }

        if end > state.committed {
            let to = end.next_multiple_of(STEP).min(SPAN);
            let shadow_to = (to / (GRANULE * 4)).next_multiple_of(host_pages::granularity());

            let grown = to - state.committed;

            // Committed memory stays committed, so it counts against the memory limit for good.
            crate::memory_limit::charge_mapping(grown);

            if !host_pages::commit(self.base + state.committed, grown, Access::ReadWrite) {
                crate::memory_limit::refund_mapping(grown);
                return None;
            }

            if shadow_to > state.shadow_committed
                && !host_pages::commit(
                    self.shadow + state.shadow_committed,
                    shadow_to - state.shadow_committed,
                    Access::ReadWrite,
                )
            {
                return None;
            }

            state.committed = to;
            state.shadow_committed = state.shadow_committed.max(shadow_to);
        }

        state.bump = end;
        self.mark(start + block, GRANULE, REDZONE, true);
        Some(self.base + start)
    }

    /// Give back the block at host address `addr` that `alloc` made for `size` bytes.
    pub(crate) fn free(&self, addr: usize, size: usize) {
        let size = size.max(1).next_multiple_of(GRANULE) + GRANULE;
        let mut state = self.state.lock().unwrap();
        let mut at = addr - self.base;
        let mut len = size;

        self.mark_body(at, size - GRANULE, true);
        self.mark(at + size - GRANULE, GRANULE, FREED, true);

        // The arena outlives every compile: its free list grows among long-lived blocks.
        crate::placement::long_lived(|| {
            if let Some((&before, &before_len)) = state.free.range(..at).next_back()
                && before + before_len == at
            {
                state.free.remove(&before);
                at = before;
                len += before_len;
            }

            if let Some(after_len) = state.free.remove(&(at + len)) {
                len += after_len;
            }

            state.free.insert(at, len);
        });
    }

    /// Set or clear `bits` in the shadow of the granules in `offset..offset + size`, one atomic
    /// operation per shadow byte it touches. For a few granules, such as a guard.
    fn mark(&self, offset: usize, size: usize, bits: u8, set: bool) {
        for granule in offset / GRANULE..(offset + size) / GRANULE {
            let mask = bits << ((granule % 4) * 2);

            if set {
                self.shadow_byte(granule / 4)
                    .fetch_or(mask, Ordering::Relaxed);
            } else {
                self.shadow_byte(granule / 4)
                    .fetch_and(!mask, Ordering::Relaxed);
            }
        }
    }

    /// Make the granules of a block's body, `offset..offset + size`, free (`freed`) or usable.
    ///
    /// The partial shadow bytes at either end are changed bit by bit and every whole byte between
    /// them is stored in one go, so freeing a gigabyte takes a few million stores. A plain store
    /// replaces both bits of its four granules, which is right because nothing in the body
    /// keeps a bit that must survive: the body of a live block has no [`REDZONE`] (the guard is the
    /// granule after it) and no [`FREED`], and clearing wants both bits gone, including the
    /// guards of blocks that were freed and joined into the region being reused.
    fn mark_body(&self, offset: usize, size: usize, freed: bool) {
        let first = offset / GRANULE;
        let last = (offset + size) / GRANULE;
        let aligned = first.next_multiple_of(4).min(last);
        let end = (last - last % 4).max(aligned);
        let whole = if freed {
            FREED * 0x55
        } else {
            0
        };

        for (from, to) in [(first, aligned), (end, last)] {
            let bits = if freed {
                FREED
            } else {
                FREED | REDZONE
            };

            self.mark(from * GRANULE, (to - from) * GRANULE, bits, freed);
        }

        for index in aligned / 4..end / 4 {
            self.shadow_byte(index).store(whole, Ordering::Relaxed);
        }
    }

    fn shadow_byte(&self, index: usize) -> &AtomicU8 {
        // SAFETY: the granule is inside committed heap, so its shadow byte is committed, and a
        // byte of it is only ever touched through `AtomicU8`.
        unsafe { &*((self.shadow + index) as *const AtomicU8) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program_memory::HostAddr;

    #[test]
    fn a_freed_block_is_marked_until_it_is_handed_out_again() {
        let Some(arena) = Arena::shared() else {
            return;
        };
        let view = arena.view();
        let block = arena.alloc(64, 16).unwrap();

        assert_eq!(view.poison(HostAddr(block as u64)), 0);
        arena.free(block, 64);
        assert_eq!(view.poison(HostAddr(block as u64)), FREED);
        assert_eq!(view.poison(HostAddr(block as u64 + 63)), FREED);
        assert_eq!(view.poison(HostAddr(0x1000)), 0);
    }

    #[test]
    fn a_large_block_is_marked_free_and_taken_back_to_the_granule() {
        // An arena of its own, so blocks other tests free cannot be what the allocation reuses.
        let Some(arena) = Arena::new() else {
            return;
        };
        let view = arena.view();
        let size = 5 << 20;
        let block = arena.alloc(size, 16).unwrap();
        let neighbour = arena.alloc(48, 16).unwrap();
        let freed = |at: u64| view.poison(HostAddr(at)) & FREED != 0;

        arena.free(block, size);

        for at in [0, 15, 16, 127, 128, 129, size / 2, size - 16, size - 1] {
            assert!(freed(block as u64 + at as u64), "{at}");
        }

        assert!(!freed(neighbour as u64));
        assert!(!freed(neighbour as u64 + 47));

        let half = size / 2 + 40;
        let again = arena.alloc(half, 16).unwrap();

        assert_eq!(again, block);

        for at in [0, 15, 127, 128, size / 4, half - 1] {
            assert!(!freed(again as u64 + at as u64), "{at}");
        }

        let guard = half.next_multiple_of(GRANULE) as u64;

        assert_eq!(view.poison(HostAddr(again as u64 + guard)), REDZONE);
        assert!(freed(again as u64 + guard + GRANULE as u64 + 8));
        assert!(freed(block as u64 + size as u64 - 1));
    }

    #[test]
    fn a_freed_block_stays_readable() {
        let Some(arena) = Arena::shared() else {
            return;
        };
        let block = arena.alloc(32, 16).unwrap();

        // SAFETY: the block is 32 committed bytes of the arena.
        unsafe { (block as *mut u8).write(7) };
        arena.free(block, 32);

        // SAFETY: freed blocks stay mapped, which is what this checks.
        assert_eq!(unsafe { (block as *const u8).read() }, 7);
    }

    #[test]
    fn a_block_no_arena_can_hold_is_refused_while_blocks_are_free() {
        let Some(arena) = Arena::new() else {
            return;
        };
        let _first = arena.alloc(64, 16).unwrap();
        let freed = arena.alloc(64, 16).unwrap();

        arena.free(freed, 64);

        for size in [usize::MAX - 47, usize::MAX / 2, SPAN] {
            assert_eq!(arena.alloc(size, 16), None, "{size}");
        }

        assert_eq!(arena.alloc(64, 16), Some(freed));
    }

    #[test]
    fn a_guard_follows_every_block() {
        // An arena of its own: blocks other tests freed would otherwise decide where these land.
        let Some(arena) = Arena::new() else {
            return;
        };
        let view = arena.view();
        let first = arena.alloc(32, 16).unwrap();
        let second = arena.alloc(32, 16).unwrap();

        assert_eq!(view.poison(HostAddr(first as u64 + 31)), 0);
        assert_eq!(view.poison(HostAddr(first as u64 + 32)), REDZONE);
        assert_eq!(view.poison_in(HostAddr(first as u64), 32), 0);
        assert_eq!(view.poison_in(HostAddr(first as u64), 33), REDZONE);
        assert_eq!(view.poison_in(HostAddr(first as u64 + 16), 64), REDZONE);
        assert!(second >= first + 48);
        assert_eq!(view.poison(HostAddr(second as u64)), 0);

        // A block made from freed memory has no guard inside it.
        arena.free(first, 32);
        arena.free(second, 32);

        let again = arena.alloc(80, 16).unwrap();

        assert_eq!(view.poison_in(HostAddr(again as u64), 80), 0);
        assert_eq!(view.poison(HostAddr(again as u64 + 80)), REDZONE);
    }

    #[test]
    fn a_block_made_from_joined_free_blocks_has_no_guard_left_inside() {
        // An arena of its own; a 32-bit host has none.
        let Some(arena) = Arena::new() else {
            return;
        };
        let view = arena.view();
        // Blocks of one granule and a guard each, so a guard falls inside the partial shadow byte at either end.
        let blocks: Vec<usize> = (0..16).map(|_| arena.alloc(16, 16).unwrap()).collect();

        for &block in &blocks {
            arena.free(block, 16);
        }

        for size in [100, 150, 200, 250, 300] {
            let joined = arena.alloc(size, 16).unwrap();

            assert_eq!(view.poison_in(HostAddr(joined as u64), size), 0, "{size}");
            assert_eq!(
                view.poison(HostAddr(joined as u64 + size.next_multiple_of(16) as u64)),
                REDZONE
            );
            arena.free(joined, size);
        }
    }
}
