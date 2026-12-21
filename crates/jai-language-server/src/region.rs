//! Memory for the data of one compile, kept apart from everything that outlives it.
//!
//! A compile makes millions of small blocks (scopes, expressions, syntax trees, the lifetime
//! solver's tables) and most of them die together when the compile is retired. From the system
//! allocator they were scattered among the blocks that live on (the index, the open documents,
//! the diagnostics already sent), so a retired compile left holes the process could not hand
//! back: after indexing a large project it held three times what was live.
//!
//! [`enter`] opens a *region* on the calling thread: until the returned [`Scope`] drops, small
//! blocks come from chunks reserved for that region, and [`Scope`]'s drop seals it. Nothing else
//! changes for the code that allocates: it is a `Vec` or a `Box` as before, and it frees through
//! the same global allocator, which finds the region from the block's address. When the last
//! block of a chunk of a sealed region is freed, which is when the compile that held them is
//! dropped, the chunk goes back to the operating system whole.
//!
//! A block that is still alive after its compile is dropped (something copied out of the compile
//! without cloning) keeps its chunk until it is freed: nothing dangles, a chunk of 256 KiB is
//! only held longer. [`outside`] runs code with no region open, so what it allocates is made
//! for the long term. [`stats`] counts what regions hold.
//!
//! Only blocks of up to [`LARGEST`] bytes and alignments up to 16 are region blocks; larger ones
//! are the inner allocator's (and `large_alloc` hands those back on free).
#![allow(unsafe_code)]

#[cfg(unix)]
pub use self::imp::{RegionAlloc, Scope, enter, outside, stats};
#[cfg(not(unix))]
pub use self::none::{Scope, enter, outside, stats};

/// Tells the compiler where what outlives a compile is allocated (`jaic::placement`): outside
/// the region. Idempotent.
pub fn register_home() {
    jaic::placement::set_long_lived(|make| outside(make));
}

/// What the regions hold now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Regions with a block alive (sealed or not).
    pub regions: usize,
    /// Region blocks alive.
    pub blocks: usize,
    /// Bytes of those blocks (each rounded up to its size class).
    pub block_bytes: usize,
    /// Bytes of the chunks the regions hold: what they cost the process.
    pub chunk_bytes: usize,
    /// Region blocks made so far.
    pub allocations: u64,
}

/// The size of the largest block a region serves.
pub const LARGEST: usize = 32 * 1024;

#[cfg(not(unix))]
mod none {
    use super::Stats;

    /// No region: this host allocates from the system allocator alone.
    pub struct Scope;

    pub fn enter() -> Scope {
        Scope
    }

    pub fn outside<R>(f: impl FnOnce() -> R) -> R {
        f()
    }

    pub fn stats() -> Stats {
        Stats::default()
    }
}

#[cfg(unix)]
mod imp {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::marker::PhantomData;
    use std::ptr::null_mut;
    use std::sync::atomic::{
        AtomicBool, AtomicPtr, AtomicU32, AtomicUsize,
        Ordering::{AcqRel, Acquire, Relaxed, Release},
    };

    use rustix::mm::{MapFlags, MprotectFlags, ProtFlags, mmap_anonymous, mprotect};

    use super::{LARGEST, Stats};

    /// The bytes of a chunk: regions grow by this much at a time.
    const CHUNK: usize = 256 << 10;
    /// The chunks that can exist at once (64 GiB of address space, reserved, not committed).
    const SLOTS: usize = 1 << 18;
    const SPAN: usize = SLOTS * CHUNK;
    const NONE: u32 = u32::MAX;
    /// Size classes: 16-byte steps up to 256 bytes, then eight steps to each doubling.
    const CLASSES: usize = 72;
    /// A chunk's `LIVE` once it was given back.
    const CLAIMED: u32 = u32::MAX;

    /// The class of a block of `size` bytes (1..=`LARGEST`): its index and the bytes it takes.
    fn class_of(size: usize) -> (usize, usize) {
        if size <= 256 {
            let at = size.max(1).div_ceil(16) - 1;

            return (at, (at + 1) * 16);
        }

        let top = (usize::BITS - 1 - (size - 1).leading_zeros()) as usize;
        let step = 1usize << (top - 3);
        let k = (size - (1 << top)).div_ceil(step);

        (16 + (top - 8) * 8 + (k - 1), (1 << top) + k * step)
    }

    /// The bytes a block of class `at` takes (`class_of`'s second answer).
    fn class_bytes(at: usize) -> usize {
        if at < 16 {
            return (at + 1) * 16;
        }

        let top = 8 + (at - 16) / 8;
        let k = (at - 16) % 8 + 1;

        (1 << top) + k * (1 << (top - 3))
    }

    /// A free block: the first word of its bytes links the free list.
    struct Free(*mut Free);

    struct Region {
        /// Set once the scope is over: blocks are not reused any more and chunks go as they empty.
        sealed: AtomicBool,
        /// Set once the seal has gone through the chunks (they are not given back before: it
        /// follows the chain, which a chunk given back would rejoin to another region).
        scanned: AtomicBool,
        /// Chunks not given back yet, and one for the open scope: at zero the region is freed.
        pending: AtomicUsize,
        /// Guards the fields below: blocks are freed from any thread.
        lock: AtomicUsize,
        free: [*mut Free; CLASSES],
        /// Bit `c` is set while `free[c]` has a block.
        nonempty: u128,
        cursor: usize,
        end: usize,
        /// The newest chunk's slot; the others chain through `CHAIN`.
        head: u32,
    }

    /// Start of the reserved range (0 until reserved; `FAILED` when the system refused).
    static BASE: AtomicUsize = AtomicUsize::new(0);
    const FAILED: usize = 1;
    /// The region each chunk belongs to, the next chunk of that region, and the blocks of the
    /// chunk alive.
    static OWNER: [AtomicPtr<Region>; SLOTS] = [const { AtomicPtr::new(null_mut()) }; SLOTS];
    static CHAIN: [AtomicU32; SLOTS] = [const { AtomicU32::new(NONE) }; SLOTS];
    static LIVE: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
    /// The pool of chunks given back (linked through `POOLED`), the first never-used one, and
    /// the pool's lock.
    static POOLED: [AtomicU32; SLOTS] = [const { AtomicU32::new(NONE) }; SLOTS];
    static POOL: AtomicU32 = AtomicU32::new(NONE);
    static FRESH: AtomicUsize = AtomicUsize::new(0);
    static POOL_LOCK: AtomicUsize = AtomicUsize::new(0);

    static REGIONS: AtomicUsize = AtomicUsize::new(0);
    static BLOCKS: AtomicUsize = AtomicUsize::new(0);
    static BLOCK_BYTES: AtomicUsize = AtomicUsize::new(0);
    static CHUNKS: AtomicUsize = AtomicUsize::new(0);
    static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

    thread_local! {
        static CURRENT: Cell<*mut Region> = const { Cell::new(null_mut()) };
    }

    fn lock(word: &AtomicUsize) {
        while word.compare_exchange_weak(0, 1, Acquire, Relaxed).is_err() {
            std::hint::spin_loop();
        }
    }

    fn unlock(word: &AtomicUsize) {
        word.store(0, Release);
    }

    /// The reserved range's start, reserving it on first use; `None` if the system refused.
    fn base() -> Option<usize> {
        match BASE.load(Acquire) {
            0 => {}
            FAILED => return None,
            at => return Some(at),
        }

        #[cfg(target_os = "linux")]
        let flags = MapFlags::PRIVATE | MapFlags::NORESERVE;
        #[cfg(not(target_os = "linux"))]
        let flags = MapFlags::PRIVATE;
        // SAFETY: an anonymous private mapping at a kernel-chosen address touches no existing
        // memory; with no access rights it holds nothing until a chunk is made readable.
        let at = unsafe { mmap_anonymous(null_mut(), SPAN, ProtFlags::empty(), flags) }
            .map_or(FAILED, |at| at as usize);

        match BASE.compare_exchange(0, at, AcqRel, Acquire) {
            Ok(_) => (at != FAILED).then_some(at),
            Err(other) => {
                if at != FAILED {
                    // SAFETY: the mapping was just made here and nothing points into it.
                    let _ = unsafe { rustix::mm::munmap(at as *mut _, SPAN) };
                }

                (other != FAILED).then_some(other)
            }
        }
    }

    /// A chunk for a region: a pooled one, else the next never-used one, made readable.
    fn take_chunk(base: usize) -> Option<u32> {
        lock(&POOL_LOCK);

        let pooled = POOL.load(Relaxed);
        let slot = if pooled == NONE {
            let fresh = FRESH.load(Relaxed);

            (fresh < SLOTS).then(|| {
                FRESH.store(fresh + 1, Relaxed);
                fresh as u32
            })
        } else {
            POOL.store(POOLED[pooled as usize].load(Relaxed), Relaxed);
            Some(pooled)
        };

        unlock(&POOL_LOCK);
        let slot = slot?;
        let at = base + slot as usize * CHUNK;

        // SAFETY: the chunk lies inside the reservation and no block of it is alive.
        if unsafe {
            mprotect(
                at as *mut _,
                CHUNK,
                MprotectFlags::READ | MprotectFlags::WRITE,
            )
        }
        .is_err()
        {
            return None;
        }

        LIVE[slot as usize].store(0, Relaxed);
        CHUNKS.fetch_add(1, Relaxed);
        Some(slot)
    }

    /// Frees a region nothing refers to any more.
    fn free_region(region: *mut Region) {
        REGIONS.fetch_sub(1, Relaxed);
        // SAFETY: made by `enter` with `System` and the same layout; no chunk or scope is left.
        unsafe { System.dealloc(region.cast(), Layout::new::<Region>()) };
    }

    /// Gives an emptied chunk of a sealed region back to the system, once.
    fn release_chunk(slot: usize) {
        if LIVE[slot]
            .compare_exchange(0, CLAIMED, AcqRel, Relaxed)
            .is_err()
        {
            return;
        }

        let region = OWNER[slot].swap(null_mut(), Acquire);
        let at = BASE.load(Acquire) + slot * CHUNK;

        // SAFETY: nothing in the chunk is alive; mapping it again with no rights replaces its
        // pages (which frees them) and keeps the address range reserved.
        let _ = unsafe {
            mmap_anonymous(
                at as *mut _,
                CHUNK,
                ProtFlags::empty(),
                MapFlags::PRIVATE | MapFlags::FIXED,
            )
        };

        lock(&POOL_LOCK);
        POOLED[slot].store(POOL.load(Relaxed), Relaxed);
        POOL.store(slot as u32, Relaxed);
        unlock(&POOL_LOCK);
        CHUNKS.fetch_sub(1, Relaxed);

        // SAFETY: the region lives while it has a chunk that is not given back, and this was one.
        if unsafe { (*region).pending.fetch_sub(1, AcqRel) } == 1 {
            free_region(region);
        }
    }

    /// A block of `class` from an open region, or null when no chunk can be had.
    ///
    /// # Safety
    /// `region` is the open region of this thread's scope.
    unsafe fn take(region: *mut Region, class: usize, bytes: usize) -> *mut u8 {
        // SAFETY: the scope keeps the region alive; its fields are read under its lock.
        unsafe {
            lock(&(*region).lock);
            let block = pop(region, class);

            if !block.is_null() {
                unlock(&(*region).lock);
                LIVE[(block as usize - BASE.load(Relaxed)) / CHUNK].fetch_add(1, Relaxed);

                return block.cast();
            }

            // A larger free block is split rather than a new one cut from the chunk: what a
            // compile freed while it grew its tables is used again.
            let above = (*region).nonempty & !((2u128 << class) - 1);

            if above != 0 {
                let larger = above.trailing_zeros() as usize;
                let block = pop(region, larger);

                carve(
                    region,
                    block as usize + bytes,
                    block as usize + class_bytes(larger),
                );
                unlock(&(*region).lock);
                LIVE[(block as usize - BASE.load(Relaxed)) / CHUNK].fetch_add(1, Relaxed);

                return block.cast();
            }

            if (*region).end - (*region).cursor < bytes {
                // What is left of the chunk is not wasted: it serves smaller blocks.
                carve(region, (*region).cursor, (*region).end);

                let slot = base().and_then(take_chunk);

                let (Some(base), Some(slot)) = (base(), slot) else {
                    unlock(&(*region).lock);
                    return null_mut();
                };

                OWNER[slot as usize].store(region, Release);
                CHAIN[slot as usize].store((*region).head, Relaxed);
                (*region).head = slot;
                (*region).pending.fetch_add(1, Relaxed);
                (*region).cursor = base + slot as usize * CHUNK;
                (*region).end = (*region).cursor + CHUNK;
            }

            let block = (*region).cursor as *mut u8;

            (*region).cursor += bytes;
            unlock(&(*region).lock);
            LIVE[(block as usize - BASE.load(Relaxed)) / CHUNK].fetch_add(1, Relaxed);
            block
        }
    }

    /// Takes the first block off the free list of `class`, or null.
    ///
    /// # Safety
    /// The caller holds the region's lock.
    unsafe fn pop(region: *mut Region, class: usize) -> *mut Free {
        // SAFETY: free blocks hold the next link in their first word.
        unsafe {
            let block = (*region).free[class];

            if !block.is_null() {
                (*region).free[class] = (*block).0;

                if (*region).free[class].is_null() {
                    (*region).nonempty &= !(1u128 << class);
                }
            }

            block
        }
    }

    /// Puts `block` on the free list of `class`.
    ///
    /// # Safety
    /// The caller holds the region's lock and `block` is a free block of that class.
    unsafe fn push(region: *mut Region, class: usize, block: *mut Free) {
        // SAFETY: the block is free, so its first word is the link.
        unsafe {
            (*block).0 = (*region).free[class];
            (*region).free[class] = block;
            (*region).nonempty |= 1u128 << class;
        }
    }

    /// Puts the unused bytes from `from` to `to` (a multiple of 16 apart) on the free lists, in
    /// the largest classes that fit; with `to` the end of the bump chunk, the bump is used up.
    ///
    /// # Safety
    /// The caller holds the region's lock and the bytes belong to a chunk of the region.
    unsafe fn carve(region: *mut Region, mut from: usize, to: usize) {
        // SAFETY: the bytes are free and 16-aligned.
        unsafe {
            while to - from >= 16 {
                let class = (0..CLASSES).rev().find(|&c| class_bytes(c) <= to - from);
                let Some(class) = class else {
                    break;
                };

                push(region, class, from as *mut Free);
                from += class_bytes(class);
            }

            if to == (*region).end {
                (*region).cursor = (*region).end;
            }
        }
    }

    /// The scope of one region: while it lives, small blocks made on this thread are the
    /// region's.
    pub struct Scope {
        region: *mut Region,
        outer: *mut Region,
        /// A scope belongs to the thread that opened it.
        _thread: PhantomData<*const ()>,
    }

    /// Opens a region for what this thread allocates until the scope drops. Inside a scope that
    /// is already open it opens nothing: the outer region holds it.
    pub fn enter() -> Scope {
        static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

        let outer = CURRENT.with(Cell::get);
        // `JAILSP_REGIONS=off` allocates compiles from the system allocator, to compare the
        // two (`tools/lsp/index_sandbox.py`).
        let off = *OFF.get_or_init(|| {
            jacket_config::env::REGIONS
                .get()
                .is_some_and(|v| v == "off")
        });

        if off || !outer.is_null() || base().is_none() {
            return Scope {
                region: null_mut(),
                outer,
                _thread: PhantomData,
            };
        }

        // SAFETY: a fresh block of `Region`'s layout from `System`, filled before it is shared.
        let region = unsafe {
            // The layout is `Region`'s own, so the block is aligned for it.
            #[allow(clippy::cast_ptr_alignment)]
            let at = System.alloc(Layout::new::<Region>()).cast::<Region>();

            if at.is_null() {
                std::alloc::handle_alloc_error(Layout::new::<Region>());
            }

            at.write(Region {
                sealed: AtomicBool::new(false),
                scanned: AtomicBool::new(false),
                pending: AtomicUsize::new(1),
                lock: AtomicUsize::new(0),
                free: [null_mut(); CLASSES],
                nonempty: 0,
                cursor: 0,
                end: 0,
                head: NONE,
            });
            at
        };

        REGIONS.fetch_add(1, Relaxed);
        CURRENT.with(|c| c.set(region));
        Scope {
            region,
            outer,
            _thread: PhantomData,
        }
    }

    impl Drop for Scope {
        fn drop(&mut self) {
            let region = self.region;

            if region.is_null() {
                return;
            }

            CURRENT.with(|c| c.set(self.outer));
            // SAFETY: the scope holds the region's last `pending` count until the end of this.
            unsafe {
                (*region).sealed.store(true, Release);
                let mut slot = (*region).head;

                while slot != NONE {
                    // Read before the chunk can be given back (the chain is not reused).
                    let next = CHAIN[slot as usize].load(Relaxed);

                    release_chunk(slot as usize);
                    slot = next;
                }

                (*region).scanned.store(true, Release);

                if (*region).pending.fetch_sub(1, AcqRel) == 1 {
                    free_region(region);
                }
            }
        }
    }

    /// Runs `f` with no region open: what it allocates is for the long term.
    pub fn outside<R>(f: impl FnOnce() -> R) -> R {
        struct Restore(*mut Region);

        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.with(|c| c.set(self.0));
            }
        }

        let _restore = Restore(CURRENT.with(|c| c.replace(null_mut())));

        f()
    }

    /// What the regions hold now.
    pub fn stats() -> Stats {
        Stats {
            regions: REGIONS.load(Relaxed),
            blocks: BLOCKS.load(Relaxed),
            block_bytes: BLOCK_BYTES.load(Relaxed),
            chunk_bytes: CHUNKS.load(Relaxed) * CHUNK,
            allocations: ALLOCATIONS.load(Relaxed) as u64,
        }
    }

    /// The global allocator that serves region blocks and passes the rest to `A`.
    pub struct RegionAlloc<A>(pub A);

    impl<A> RegionAlloc<A> {
        /// The chunk of a block that lies in the reserved range.
        #[inline]
        fn chunk(ptr: *mut u8) -> Option<usize> {
            let base = BASE.load(Relaxed);

            if base <= FAILED || (ptr as usize).wrapping_sub(base) >= SPAN {
                return None;
            }

            Some((ptr as usize - base) / CHUNK)
        }

        #[inline]
        fn serves(layout: Layout) -> bool {
            layout.size() != 0 && layout.size() <= LARGEST && layout.align() <= 16
        }

        /// A region block for `layout`, or null when no region is open or none can serve it.
        #[inline]
        fn from_region(layout: Layout) -> *mut u8 {
            if !Self::serves(layout) {
                return null_mut();
            }

            let Ok(region) = CURRENT.try_with(Cell::get) else {
                return null_mut();
            };

            if region.is_null() {
                return null_mut();
            }

            let (class, bytes) = class_of(layout.size());
            // SAFETY: the current region belongs to this thread's open scope.
            let block = unsafe { take(region, class, bytes) };

            if !block.is_null() {
                BLOCK_BYTES.fetch_add(bytes, Relaxed);
                BLOCKS.fetch_add(1, Relaxed);
                ALLOCATIONS.fetch_add(1, Relaxed);
            }

            block
        }

        /// Frees a block of chunk `slot`.
        #[inline]
        fn release(slot: usize, ptr: *mut u8, layout: Layout) {
            let region = OWNER[slot].load(Acquire);

            // SAFETY: the block is alive, so its chunk is, and so is the chunk's region.
            unsafe {
                if !(*region).sealed.load(Acquire) {
                    // Blocks of an open region are reused; a sealed region's wait for the chunk
                    // to empty.
                    let (class, _) = class_of(layout.size());

                    lock(&(*region).lock);
                    push(region, class, ptr.cast());
                    unlock(&(*region).lock);
                }
            }

            BLOCKS.fetch_sub(1, Relaxed);
            BLOCK_BYTES.fetch_sub(class_of(layout.size()).1, Relaxed);

            if LIVE[slot].fetch_sub(1, AcqRel) == 1 {
                // SAFETY: as above, the region is alive until a chunk of it is given back.
                unsafe {
                    if (*region).sealed.load(Acquire) {
                        while !(*region).scanned.load(Acquire) {
                            std::hint::spin_loop();
                        }

                        release_chunk(slot);
                    }
                }
            }
        }
    }

    // SAFETY: a block is a region's when its address is in the reserved range and the inner
    // allocator's otherwise, and the range holds nothing else, so `dealloc` and `realloc` give
    // each block back to the allocator it came from. Region blocks are 16-aligned and at least
    // as large as asked.
    unsafe impl<A: GlobalAlloc> GlobalAlloc for RegionAlloc<A> {
        #[inline]
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let block = Self::from_region(layout);

            if !block.is_null() {
                return block;
            }

            // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
            unsafe { self.0.alloc(layout) }
        }

        #[inline]
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let block = Self::from_region(layout);

            if !block.is_null() {
                // SAFETY: the block is at least `layout.size()` bytes.
                unsafe { block.write_bytes(0, layout.size()) };
                return block;
            }

            // SAFETY: the caller upholds `GlobalAlloc::alloc_zeroed`'s contract.
            unsafe { self.0.alloc_zeroed(layout) }
        }

        #[inline]
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            match Self::chunk(ptr) {
                Some(slot) => Self::release(slot, ptr, layout),
                // SAFETY: not a region block, so the inner allocator made it for `layout`.
                None => unsafe { self.0.dealloc(ptr, layout) },
            }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let Some(slot) = Self::chunk(ptr) else {
                // SAFETY: the inner allocator's block, resized by it.
                return unsafe { self.0.realloc(ptr, layout, new_size) };
            };

            // SAFETY: `new_size` is non-zero and fits `layout.align()` as the caller promises.
            let new = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };

            if Self::serves(new) && class_of(new_size).0 == class_of(layout.size()).0 {
                return ptr;
            }

            // SAFETY: `new` is a valid layout; the old block is read for its own size and freed.
            unsafe {
                let moved = self.alloc(new);

                if !moved.is_null() {
                    std::ptr::copy_nonoverlapping(ptr, moved, layout.size().min(new_size));
                    Self::release(slot, ptr, layout);
                }

                moved
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{class_bytes, class_of};

        #[test]
        fn classes_are_ordered_and_cover_every_size() {
            let mut last = (0, 16);

            for size in 1..=super::LARGEST {
                let (class, bytes) = class_of(size);

                assert_eq!(class_bytes(class), bytes, "{size}");

                assert!(bytes >= size && bytes % 16 == 0, "{size} -> {bytes}");
                assert!(class < super::CLASSES, "{size} -> class {class}");
                assert!(class >= last.0 && bytes >= last.1, "{size} out of order");

                if class == last.0 {
                    assert_eq!(bytes, last.1, "{size}: one class, one size");
                }

                last = (class, bytes);
            }
        }
    }
}
