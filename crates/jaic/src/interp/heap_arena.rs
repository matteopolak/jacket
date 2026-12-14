//! The heap a sandboxed compile-time program allocates from, owned by the interpreter.
//!
//! The sandbox's `malloc` hands out blocks carved from one reserved region of host memory. A
//! freed block goes back to the arena's free list and stays mapped, so a pointer the program
//! still holds can only ever read the arena's own memory, never memory the host's allocator
//! released. A bit per 16 bytes records which blocks are free: [`HeapView::freed`] answers for
//! an address in a few instructions, and the interpreter turns an access to a free block into a
//! trap that names the use after free.
#![allow(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use super::host_pages::{self, Access};

/// Bytes of address space the arena reserves.
const SPAN: usize = 64 << 30;

/// Memory is committed in steps of this many bytes.
const STEP: usize = 1 << 20;

/// Bytes one block's size is a multiple of, and the granule a shadow bit stands for.
const GRANULE: usize = 16;

/// The arena of one process.
pub(crate) struct Arena {
    base: usize,
    /// Host address of the shadow bitmap: bit `n` is set while granule `n` is free.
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

    /// Whether `host` is in a block the program freed.
    #[inline(always)]
    pub(crate) fn freed(self, host: u64) -> bool {
        let offset = host.wrapping_sub(self.base);

        if offset >= self.len {
            return false;
        }

        // SAFETY: `offset` is inside the arena, whose shadow bytes are committed as far as the
        // heap is, and a byte of it is only ever touched through `AtomicU8`.
        let byte = unsafe { &*((self.shadow + (offset >> 7)) as *const AtomicU8) };

        byte.load(Ordering::Relaxed) & (1 << ((offset >> 4) & 7)) != 0
    }
}

impl Arena {
    /// The arena every sandbox of this process allocates from; `None` where the host maps no
    /// pages or has no room for it.
    pub(crate) fn shared() -> Option<Arc<Arena>> {
        static SHARED: std::sync::OnceLock<Option<Arc<Arena>>> = std::sync::OnceLock::new();

        SHARED.get_or_init(Arena::new).clone()
    }

    fn new() -> Option<Arc<Arena>> {
        if !host_pages::HAS_PAGES || usize::BITS < 64 {
            return None;
        }

        let base = host_pages::reserve(SPAN)?;
        let Some(shadow) = host_pages::reserve(SPAN / (GRANULE * 8)) else {
            host_pages::release(base, SPAN);
            return None;
        };

        Some(Arc::new(Arena {
            base,
            shadow,
            state: Mutex::new(State {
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
    /// `None` when the arena is full or the host cannot back it.
    pub(crate) fn alloc(&self, size: usize, align: usize) -> Option<usize> {
        let size = size.max(1).checked_next_multiple_of(GRANULE)?;
        let align = align.max(GRANULE);
        let mut state = self.state.lock().unwrap();
        let reused = state.free.iter().find_map(|(&at, &len)| {
            let start = at.next_multiple_of(align);

            (start + size <= at + len).then_some((at, len, start))
        });

        if let Some((at, len, start)) = reused {
            state.free.remove(&at);

            if start > at {
                state.free.insert(at, start - at);
            }

            if start + size < at + len {
                state.free.insert(start + size, at + len - start - size);
            }

            // SAFETY: `start..start + size` is committed arena memory that nothing owns.
            unsafe { std::ptr::write_bytes((self.base + start) as *mut u8, 0, size) };
            self.mark(start, size, false);

            return Some(self.base + start);
        }

        let start = state.bump.next_multiple_of(align);
        let end = start.checked_add(size)?;

        if end > SPAN {
            return None;
        }

        if end > state.committed {
            let to = end.next_multiple_of(STEP).min(SPAN);
            let shadow_to = (to / (GRANULE * 8)).next_multiple_of(host_pages::granularity());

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
        Some(self.base + start)
    }

    /// Give back the block at host address `addr` that `alloc` made for `size` bytes.
    pub(crate) fn free(&self, addr: usize, size: usize) {
        let size = size.max(1).next_multiple_of(GRANULE);
        let mut state = self.state.lock().unwrap();
        let mut at = addr - self.base;
        let mut len = size;

        self.mark(at, size, true);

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
    }

    /// Set or clear the shadow bits of the granules in `offset..offset + size`: the bits of the
    /// partial bytes at either end one at a time and every byte between them whole, so freeing a
    /// gigabyte takes a few million stores and not a read-modify-write for each 16 bytes.
    fn mark(&self, offset: usize, size: usize, freed: bool) {
        let first = offset / GRANULE;
        let last = (offset + size) / GRANULE;
        let byte = |index: usize| {
            // SAFETY: the granule is inside committed heap, so its shadow byte is committed.
            unsafe { &*((self.shadow + index) as *const AtomicU8) }
        };
        let one = |granule: usize| {
            let bit = 1u8 << (granule % 8);

            if freed {
                byte(granule / 8).fetch_or(bit, Ordering::Relaxed);
            } else {
                byte(granule / 8).fetch_and(!bit, Ordering::Relaxed);
            }
        };
        let whole = if freed {
            0xff
        } else {
            0
        };
        let aligned = first.next_multiple_of(8).min(last);
        let end = (last - last % 8).max(aligned);

        (first..aligned).for_each(one);
        (aligned / 8..end / 8).for_each(|index| byte(index).store(whole, Ordering::Relaxed));
        (end..last).for_each(one);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_freed_block_is_marked_until_it_is_handed_out_again() {
        let Some(arena) = Arena::shared() else {
            return;
        };
        let view = arena.view();
        let block = arena.alloc(64, 16).unwrap();

        assert!(!view.freed(block as u64));
        arena.free(block, 64);
        assert!(view.freed(block as u64));
        assert!(view.freed(block as u64 + 63));
        assert!(!view.freed(block as u64 + 64));
        assert!(!view.freed(0x1000));
    }

    #[test]
    fn a_large_block_is_marked_free_and_taken_back_to_the_granule() {
        let Some(arena) = Arena::shared() else {
            return;
        };
        let view = arena.view();
        let size = 5 << 20;
        let block = arena.alloc(size, 16).unwrap();
        let neighbour = arena.alloc(48, 16).unwrap();

        arena.free(block, size);

        for at in [0, 15, 16, 127, 128, 129, size / 2, size - 16, size - 1] {
            assert!(view.freed(block as u64 + at as u64), "{at}");
        }

        assert!(!view.freed(neighbour as u64));
        assert!(!view.freed(neighbour as u64 + 47));

        let half = size / 2 + 40;
        let again = arena.alloc(half, 16).unwrap();

        assert_eq!(again, block);

        for at in [0, 15, 127, 128, size / 4, half - 1] {
            assert!(!view.freed(again as u64 + at as u64), "{at}");
        }

        assert!(view.freed(again as u64 + half as u64 + 8));
        assert!(view.freed(block as u64 + size as u64 - 1));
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
}
