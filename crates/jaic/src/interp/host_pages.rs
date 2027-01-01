//! Reserving, committing and protecting the host's own pages.
//!
//! A reservation is address space with no access; committing makes part of it usable with the
//! given access, and its pages read zero the first time. Unix commits by changing protection,
//! since its pages are made on first touch anyway; Windows commits explicitly.
#![allow(unsafe_code)]

/// What code may do with committed pages. Only the callback stubs' are ever executable
/// (`make_executable`), and no page is writable and executable at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Access {
    None,
    Read,
    ReadWrite,
}

/// Bytes of address space a stack sets aside. Only its committed part may be touched.
#[cfg(any(unix, windows))]
#[derive(Clone, Copy, Debug)]
pub(super) struct Reserved(pub usize);

/// Bytes of a stack that can be read and written.
#[derive(Clone, Copy, Debug)]
pub(super) struct Committed(pub usize);

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub(super) use sys::make_executable;
pub(super) use sys::{commit, decommit, page_size, protect, release, reserve};

/// Whether the host maps pages at all; without (wasm32), `reserve` always says no.
pub(super) const HAS_PAGES: bool = cfg!(any(unix, windows));

/// The alignment of every reservation's start.
pub(super) fn granularity() -> usize {
    if cfg!(windows) {
        64 * 1024
    } else {
        page_size()
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::c_void;

    use rustix::mm::{MapFlags, MprotectFlags, ProtFlags, mmap_anonymous, mprotect, munmap};

    use super::Access;

    /// Private, and on Linux without swap set aside for the whole reservation (macOS sets none
    /// aside anyway).
    fn flags() -> MapFlags {
        if cfg!(target_os = "linux") {
            MapFlags::PRIVATE | MapFlags::NORESERVE
        } else {
            MapFlags::PRIVATE
        }
    }

    fn prot(access: Access) -> MprotectFlags {
        match access {
            Access::None => MprotectFlags::empty(),
            Access::Read => MprotectFlags::READ,
            Access::ReadWrite => MprotectFlags::READ | MprotectFlags::WRITE,
        }
    }

    /// Make code just written to the committed pages `base..base + len` runnable and no longer
    /// writable.
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    pub(in crate::interp) fn make_executable(base: usize, len: usize) -> bool {
        flush_instructions(base, len);
        let prot = MprotectFlags::READ | MprotectFlags::EXEC;

        // SAFETY: the caller owns `base..base + len`, a page-aligned range of a reservation.
        unsafe { mprotect(base as *mut c_void, len, prot) }.is_ok()
    }

    /// Make code just written to `base..base + len` visible to instruction fetch.
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    fn flush_instructions(base: usize, len: usize) {
        // x86-64 keeps its instruction cache coherent with data writes.
        #[cfg(all(target_arch = "aarch64", target_vendor = "apple"))]
        {
            unsafe extern "C" {
                fn sys_icache_invalidate(start: *mut c_void, len: usize);
            }

            // SAFETY: the caller owns the mapped range.
            unsafe { sys_icache_invalidate(base as *mut c_void, len) };
        }
        #[cfg(all(target_arch = "aarch64", not(target_vendor = "apple")))]
        {
            unsafe extern "C" {
                fn __clear_cache(start: *mut c_void, end: *mut c_void);
            }

            // SAFETY: the caller owns the mapped range.
            unsafe { __clear_cache(base as *mut c_void, (base + len) as *mut c_void) };
        }
        #[cfg(not(target_arch = "aarch64"))]
        let _ = (base, len);
    }

    pub(in crate::interp) fn page_size() -> usize {
        rustix::param::page_size()
    }

    /// `len` bytes of fresh address space with no access, or `None` when the host has none.
    pub(in crate::interp) fn reserve(len: usize) -> Option<usize> {
        // SAFETY: an anonymous mapping of fresh address space.
        let base =
            unsafe { mmap_anonymous(std::ptr::null_mut(), len, ProtFlags::empty(), flags()) };

        base.ok().map(|base| base as usize)
    }

    /// Make `base..base + len`, page aligned and inside a reservation, usable with `access`.
    pub(in crate::interp) fn commit(base: usize, len: usize, access: Access) -> bool {
        protect(base, len, access)
    }

    /// Change the access of committed pages `base..base + len`.
    pub(in crate::interp) fn protect(base: usize, len: usize, access: Access) -> bool {
        // SAFETY: the caller owns `base..base + len`, a page-aligned range of a reservation.
        unsafe { mprotect(base as *mut c_void, len, prot(access)) }.is_ok()
    }

    /// Drop the pages of `base..base + len`, keeping the address space reserved with no access.
    pub(in crate::interp) fn decommit(base: usize, len: usize) -> bool {
        // SAFETY: the caller owns `base..base + len`, a page-aligned range of a reservation; a
        // fixed mapping over it replaces only those pages.
        let at = unsafe {
            mmap_anonymous(
                base as *mut c_void,
                len,
                ProtFlags::empty(),
                flags() | MapFlags::FIXED,
            )
        };

        crate::interp::probe::invalidate();
        at.is_ok_and(|at| at as usize == base)
    }

    /// Give back a whole reservation; `len` is its length from `reserve`.
    pub(in crate::interp) fn release(base: usize, len: usize) {
        // SAFETY: the caller owns the reservation and releases it once.
        let _ = unsafe { munmap(base as *mut c_void, len) };

        crate::interp::probe::invalidate();
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_NOACCESS,
        PAGE_PROTECTION_FLAGS, PAGE_READONLY, PAGE_READWRITE, VirtualAlloc, VirtualFree,
        VirtualProtect,
    };

    use super::Access;

    fn prot(access: Access) -> PAGE_PROTECTION_FLAGS {
        match access {
            Access::None => PAGE_NOACCESS,
            Access::Read => PAGE_READONLY,
            Access::ReadWrite => PAGE_READWRITE,
        }
    }

    /// As the Unix `make_executable`.
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    pub(in crate::interp) fn make_executable(base: usize, len: usize) -> bool {
        unsafe extern "system" {
            fn FlushInstructionCache(process: isize, base: *const c_void, len: usize) -> i32;
        }

        let mut old = 0;

        // SAFETY: -1 is the pseudo-handle of this process; the caller owns the committed range.
        unsafe {
            FlushInstructionCache(-1, base as *const c_void, len);
            VirtualProtect(base as *const c_void, len, PAGE_EXECUTE_READ, &raw mut old) != 0
        }
    }

    pub(in crate::interp) fn page_size() -> usize {
        4096
    }

    pub(in crate::interp) fn reserve(len: usize) -> Option<usize> {
        // SAFETY: fresh address space, not yet backed.
        let base = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE, prot(Access::None)) };
        (!base.is_null()).then_some(base as usize)
    }

    pub(in crate::interp) fn commit(base: usize, len: usize, access: Access) -> bool {
        // Committing pages that are committed already keeps their protection, so set it after.
        // SAFETY: a page-aligned range inside a reservation the caller owns.
        !unsafe { VirtualAlloc(base as *const c_void, len, MEM_COMMIT, prot(access)) }.is_null()
            && protect(base, len, access)
    }

    pub(in crate::interp) fn protect(base: usize, len: usize, access: Access) -> bool {
        let mut old = 0;
        // SAFETY: committed pages of a reservation the caller owns, at a page boundary.
        unsafe { VirtualProtect(base as *const c_void, len, prot(access), &raw mut old) != 0 }
    }

    pub(in crate::interp) fn decommit(base: usize, len: usize) -> bool {
        // SAFETY: a page-aligned range inside a reservation the caller owns.
        let ok = unsafe { VirtualFree(base as *mut c_void, len, MEM_DECOMMIT) } != 0;

        crate::interp::probe::invalidate();
        ok
    }

    pub(in crate::interp) fn release(base: usize, _len: usize) {
        // SAFETY: the caller owns the reservation and releases it once.
        unsafe { VirtualFree(base as *mut c_void, 0, MEM_RELEASE) };
        crate::interp::probe::invalidate();
    }
}

/// Hosts without page protection (wasm32): there is nothing to reserve.
#[cfg(not(any(unix, windows)))]
mod sys {
    use super::Access;

    pub(in crate::interp) fn page_size() -> usize {
        4096
    }

    pub(in crate::interp) fn reserve(_len: usize) -> Option<usize> {
        None
    }

    pub(in crate::interp) fn commit(_base: usize, _len: usize, _access: Access) -> bool {
        false
    }

    pub(in crate::interp) fn protect(_base: usize, _len: usize, _access: Access) -> bool {
        false
    }

    pub(in crate::interp) fn decommit(_base: usize, _len: usize) -> bool {
        false
    }

    pub(in crate::interp) fn release(_base: usize, _len: usize) {
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    pub(in crate::interp) fn make_executable(_base: usize, _len: usize) -> bool {
        false
    }
}
