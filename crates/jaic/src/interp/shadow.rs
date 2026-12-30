//! `AddressSanitizer`'s marks on memory, which only a build under it has. Code that leaves stack
//! frames without returning from them (a recovered fault, a fiber dropped where it stopped) takes
//! their redzone marks off, or whatever uses that memory next is reported.
#![allow(unsafe_code)]

#[cfg(asan)]
pub(super) fn unpoison(low: usize, len: usize) {
    unsafe extern "C" {
        fn __asan_unpoison_memory_region(address: *const u8, size: usize);
    }

    // SAFETY: the runtime only writes its own shadow of the range.
    unsafe { __asan_unpoison_memory_region(low as *const u8, len) }
}

#[cfg(not(asan))]
pub(super) fn unpoison(_low: usize, _len: usize) {
}

/// Is any byte of `low..low + len` marked? Never, in a build without the sanitizer.
#[cfg(all(test, asan, any(target_os = "macos", target_os = "linux")))]
pub(super) fn marked(low: usize, len: usize) -> bool {
    unsafe extern "C" {
        fn __asan_region_is_poisoned(address: *const u8, size: usize) -> *const u8;
    }

    // SAFETY: the runtime only reads its own shadow of the range.
    !unsafe { __asan_region_is_poisoned(low as *const u8, len) }.is_null()
}

#[cfg(all(
    test,
    not(asan),
    any(target_os = "macos", target_os = "linux", windows)
))]
pub(super) fn marked(_low: usize, _len: usize) -> bool {
    false
}
