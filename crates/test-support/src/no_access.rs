//! Address space that faults on every access, for tests of wild pointers.
//!
//! A made-up address such as `0xdead0000` may be unmapped under one memory layout and a
//! sanitizer's own memory under another, so the access lands somewhere else. Space this process
//! reserved with no access faults, or is refused by the kernel, at that very address under every
//! layout.

#![allow(unsafe_code)]

use std::ffi::c_void;

#[cfg(unix)]
mod sys {
    use std::ffi::c_void;

    unsafe extern "C" {
        fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut c_void;

        fn munmap(addr: *mut c_void, len: usize) -> i32;
    }

    const PRIVATE: i32 = 0x0002;
    #[cfg(target_os = "macos")]
    const ANONYMOUS: i32 = 0x1000;
    #[cfg(not(target_os = "macos"))]
    const ANONYMOUS: i32 = 0x0020;

    pub(super) fn reserve(len: usize) -> *mut c_void {
        // SAFETY: an anonymous mapping of fresh address space; nothing else refers to it.
        let base = unsafe { mmap(std::ptr::null_mut(), len, 0, PRIVATE | ANONYMOUS, -1, 0) };

        if base as isize == -1 {
            std::ptr::null_mut()
        } else {
            base
        }
    }

    pub(super) fn release(base: *mut c_void, len: usize) {
        // SAFETY: the caller owns the mapping and releases it once.
        unsafe { munmap(base, len) };
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    use windows_sys::Win32::System::Memory::{
        MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc, VirtualFree,
    };

    pub(super) fn reserve(len: usize) -> *mut c_void {
        // SAFETY: reserves fresh address space; nothing else refers to it.
        unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE, PAGE_NOACCESS) }
    }

    pub(super) fn release(base: *mut c_void, _len: usize) {
        // SAFETY: the caller owns the reservation and releases it once.
        unsafe { VirtualFree(base, 0, MEM_RELEASE) };
    }
}

const LEN: usize = 1 << 16;

/// A 64 KiB range of address space with no access, released when dropped.
///
/// ```
/// let wild = test_support::no_access::NoAccess::new();
/// assert_ne!(wild.address(), 0);
/// ```
#[derive(Debug)]
pub struct NoAccess {
    base: *mut c_void,
}

// SAFETY: the range is never read or written through `base`; it is only an address.
unsafe impl Send for NoAccess {
}

// SAFETY: as above.
unsafe impl Sync for NoAccess {
}

impl NoAccess {
    /// Reserves the range. Panics when the host has no address space left.
    #[must_use]
    pub fn new() -> Self {
        let base = sys::reserve(LEN);

        assert!(!base.is_null(), "reserve address space");
        Self {
            base,
        }
    }

    /// The first address of the range; every address up to `address() + 0xffff` faults too.
    #[must_use]
    pub fn address(&self) -> usize {
        self.base as usize
    }
}

impl Default for NoAccess {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NoAccess {
    fn drop(&mut self) {
        sys::release(self.base, LEN);
    }
}
