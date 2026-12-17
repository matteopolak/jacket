//! A program asking for more memory than the host has gets an error, not an allocation request
//! the size of its ask: `alloc_zeroed` of 2^48 bytes only returns null where the allocator says so,
//! and the address sanitizer's allocator (at most 1 TiB a block) aborts the compiler instead.
//!
//! Its own test binary: the global allocator records the largest request.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
#![allow(unsafe_code)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use jaic::target::TargetCpu;

struct Recording;

static LARGEST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes to `System` unchanged; only the size is recorded.
unsafe impl GlobalAlloc for Recording {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller's contract is `System`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LARGEST.fetch_max(new_size, Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Recording = Recording;

#[test]
fn a_global_larger_than_the_address_space_is_refused_without_asking_the_allocator() {
    let source = "X: [1 << 48] u8;\nset :: () -> u8 { X[5] = 1; return X[5]; }\n#run set();\nmain :: () {}\n";
    let (c, result) = test_support::compiler::compile_for_cpu(TargetCpu::X64, source);

    assert!(result.is_err(), "a 256 TiB global cannot be made");
    drop(c);
    let largest = LARGEST.load(Ordering::Relaxed);

    assert!(
        (largest as u64) < 1 << 40,
        "asked the allocator for {largest} bytes"
    );
}
