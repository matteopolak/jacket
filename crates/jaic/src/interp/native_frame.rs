//! The native stack the interpreter uses for one interpreted call, measured in debug builds,
//! where the run loop's frame is largest. A fiber's native stack holds `BYTES_PER_CALL` per call,
//! so a frame that grows past it (the run loop gains an arm) would overrun the stack before the
//! depth limit stops the recursion.
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

static LARGEST: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The call depth and stack address of the last call entered on this thread.
    static LAST: Cell<(usize, usize)> = const { Cell::new((usize::MAX, 0)) };
}

/// Records the native stack one call below the previous one, when this call is one deeper.
pub(super) fn note(depth: usize) {
    let marker = 0u8;
    let here = std::ptr::addr_of!(marker) as usize;
    let (last_depth, last_here) = LAST.get();

    if last_depth.wrapping_add(1) == depth && last_here > here {
        LARGEST.fetch_max(last_here - here, Ordering::Relaxed);
    }

    LAST.set((depth, here));
}

/// The most native stack a call below another used so far in this process, in bytes.
///
/// ```ignore
/// assert!(jaic::interp::native_frame::largest() < jaic::interp::native_frame::budget());
/// ```
pub fn largest() -> usize {
    LARGEST.load(Ordering::Relaxed)
}

/// What a fiber's native stack allows for one call, in bytes.
pub fn budget() -> usize {
    super::fibers::BYTES_PER_CALL
}
