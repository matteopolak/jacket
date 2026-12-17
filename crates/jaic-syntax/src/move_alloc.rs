//! An allocator that moves a block on every `realloc`, for finding code that keeps a pointer
//! into a buffer across the buffer growing.
//!
//! A real allocator grows a block in place when the new size fits the room it has, so a pointer
//! kept across a push into a `Vec` or `String` keeps working by luck. With [`MoveOnRealloc`]
//! enabled it moves at every `realloc` and fills the block it left with `0xDD`, so such a pointer
//! reads garbage at once. `jaic` turns it on with `JAIC_MOVE_REALLOC=1`.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static ENABLED: AtomicBool = AtomicBool::new(false);

/// How many `realloc`s come before the first one that moves.
static FROM: AtomicUsize = AtomicUsize::new(0);

/// The `realloc`s so far, while enabled.
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// Starts moving blocks at every `realloc` (from here on, in the whole process).
pub fn enable() {
    enable_after(0);
}

/// Starts moving blocks at every `realloc` after the first `skipped`, to find the one a stale
/// pointer needs: the largest `skipped` that breaks the program names it.
pub fn enable_after(skipped: usize) {
    FROM.store(skipped, Relaxed);
    ENABLED.store(true, Relaxed);
}

/// `A`, with a `realloc` that moves the block and poisons the old one once [`enable`]d.
pub struct MoveOnRealloc<A>(pub A);

// SAFETY: every method forwards to `A`; `realloc` does by hand what the contract asks (a block
// of the new size with the old contents, the old block freed).
unsafe impl<A: GlobalAlloc> GlobalAlloc for MoveOnRealloc<A> {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract.
        unsafe { self.0.alloc(layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as above.
        unsafe { self.0.alloc_zeroed(layout) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: as above.
        unsafe { self.0.dealloc(ptr, layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if !ENABLED.load(Relaxed) || COUNT.fetch_add(1, Relaxed) < FROM.load(Relaxed) {
            // SAFETY: the caller upholds `GlobalAlloc::realloc`'s contract.
            return unsafe { self.0.realloc(ptr, layout, new_size) };
        }

        // SAFETY: the caller promises `new_size` is valid for `layout`'s alignment.
        let new = unsafe {
            self.0
                .alloc(Layout::from_size_align_unchecked(new_size, layout.align()))
        };

        if !new.is_null() {
            // SAFETY: both blocks are live, at least this long, and do not overlap.
            unsafe {
                std::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                std::ptr::write_bytes(ptr, 0xDD, layout.size());
                self.0.dealloc(ptr, layout);
            }
        }

        new
    }
}
