//! The native stack the interpreter uses for one interpreted call, measured in debug builds,
//! where the run loop's frame is largest. A fiber's native stack holds `BYTES_PER_CALL` per call,
//! so a frame that grows past it (the run loop gains an arm) would overrun the stack before the
//! depth limit stops the recursion.
use std::cell::Cell;

thread_local! {
    /// The most native stack a call below another used on this thread, in bytes.
    static LARGEST: Cell<usize> = const { Cell::new(0) };

    /// The call depth and stack address of the last call entered on this thread.
    static LAST: Cell<(usize, usize)> = const { Cell::new((usize::MAX, 0)) };
}

/// The thread's stack pointer. A local's address would do in a plain build, but a sanitizer that
/// keeps frames on its own heap (`AddressSanitizer`'s use-after-return detection) puts locals
/// off the stack, and the distance between two of them says nothing about the stack used.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
#[allow(unsafe_code)]
fn stack_pointer() -> usize {
    let sp: usize;

    // SAFETY: reads a register.
    unsafe {
        std::arch::asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags));
    }
    sp
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
#[allow(unsafe_code)]
fn stack_pointer() -> usize {
    let sp: usize;

    // SAFETY: reads a register.
    unsafe {
        std::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags));
    }
    sp
}

/// Records the native stack one call below the previous one, when this call is one deeper.
pub(super) fn note(depth: usize) {
    let here = stack_pointer();
    let (last_depth, last_here) = LAST.get();

    if last_depth.wrapping_add(1) == depth && last_here > here {
        LARGEST.set(LARGEST.get().max(last_here - here));
    }

    LAST.set((depth, here));
}

/// The most native stack a call below another used so far on this thread, in bytes. A thread's
/// calls are its own, so a test reads what its compile used however many run beside it.
///
/// ```ignore
/// assert!(jaic::interp::native_frame::largest() < jaic::interp::native_frame::budget());
/// ```
pub fn largest() -> usize {
    LARGEST.get()
}

/// What a fiber's native stack allows for one call, in bytes.
pub fn budget() -> usize {
    super::fibers::BYTES_PER_CALL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    fn call_with_large_frame(depth: usize) -> u8 {
        let mut buffer = [0u8; 16 << 10];

        std::hint::black_box(&mut buffer);
        note(depth);

        buffer[depth]
    }

    #[test]
    fn a_call_with_a_large_frame_is_measured_at_the_stack_it_uses() {
        note(0);
        call_with_large_frame(1);

        assert!(largest() >= 16 << 10, "{}", largest());
    }
}
