//! Mapping memory, for a program built for another POSIX OS than the host's: the flags and
//! advice of `mmap`, `msync` and `madvise` are each library's own numbers
//! (`stdlib/internal/bindings/posix/memory`). The pages mapped are the host's.
// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_void};
use std::io;

use super::native::NativePosix;
use super::{Libraries, PosixAbi};
use crate::interp::errno::HostErrno;
use crate::interp::mapping::{Mappings, Request};

/// `MAP_SHARED`, `MAP_PRIVATE` and `MAP_FIXED`, the same everywhere.
const SHARED_FLAGS: u64 = 0x1 | 0x2 | 0x10;

/// A `MAP_*` flag that differs: Linux's (and bionic's) number for it, then Darwin's.
const MAP_FLAGS: &[(u64, u64)] = &[
    // MAP_ANONYMOUS
    (0x20, 0x1000),
    // MAP_NORESERVE
    (0x4000, 0x40),
];

/// Linux's `MAP_DENYWRITE`, `MAP_EXECUTABLE`, `MAP_POPULATE`, `MAP_NONBLOCK` and `MAP_STACK`:
/// hints a mapping works the same without.
const LINUX_HINTS: u64 = 0x800 | 0x1000 | 0x8000 | 0x10000 | 0x20000;

/// `PROT_READ`, `PROT_WRITE` and `PROT_EXEC`, the same everywhere.
const PROTECTIONS: u64 = 0x7;

/// The `mmap` flags `flags` of `from` in the numbers of `to`, or `None` when one of them has
/// no counterpart.
pub(super) fn map_flags(from: PosixAbi, to: PosixAbi, flags: u64) -> Option<u64> {
    let mut rest = flags & !SHARED_FLAGS;
    let mut translated = flags & SHARED_FLAGS;

    for &(linux, darwin) in MAP_FLAGS {
        let (theirs, ours) = if from.darwin() {
            (darwin, linux)
        } else {
            (linux, darwin)
        };

        if rest & theirs != 0 {
            rest &= !theirs;
            translated |= if to.darwin() == from.darwin() {
                theirs
            } else {
                ours
            };
        }
    }

    if !from.darwin() {
        rest &= !LINUX_HINTS;
    }

    (rest == 0).then_some(translated)
}

/// The `msync` flags: `MS_ASYNC` 1 and `MS_INVALIDATE` 2 everywhere, `MS_SYNC` 4 on Linux and
/// 16 on Darwin.
pub(super) fn sync_flags(from: PosixAbi, to: PosixAbi, flags: u64) -> Option<u64> {
    let sync = |abi: PosixAbi| {
        if abi.darwin() {
            0x10
        } else {
            4
        }
    };
    let synchronous = flags & sync(from) != 0;
    let rest = flags & !sync(from);

    (rest & !3 == 0).then_some(
        rest | if synchronous {
            sync(to)
        } else {
            0
        },
    )
}

/// The `madvise` advice: `NORMAL` 0 to `WILLNEED` 3 everywhere, `MADV_FREE` 8 on Linux and 5
/// on Darwin. `MADV_DONTNEED` (4) zeroes the pages on Linux and keeps them on Darwin, so it is
/// answered only between libraries that agree.
pub(super) fn advice(from: PosixAbi, to: PosixAbi, advice: u64) -> Option<u64> {
    let free = |abi: PosixAbi| {
        if abi.darwin() {
            5
        } else {
            8
        }
    };

    match advice {
        0..=3 => Some(advice),
        4 if from.darwin() == to.darwin() => Some(advice),
        _ if advice == free(from) => Some(free(to)),
        _ => None,
    }
}

/// The host's mappings, for one call of a program built for `libraries.target`.
pub(super) struct HostMappings<'a> {
    pub native: &'a mut NativePosix,
    pub libraries: Libraries,
}

unsafe extern "C" {
    #[link_name = "mmap"]
    fn host_mmap(
        address: *mut c_void,
        length: usize,
        protection: c_int,
        flags: c_int,
        file: c_int,
        offset: i64,
    ) -> *mut c_void;

    #[link_name = "munmap"]
    fn host_munmap(address: *mut c_void, length: usize) -> c_int;

    #[link_name = "mprotect"]
    fn host_mprotect(address: *mut c_void, length: usize, protection: c_int) -> c_int;

    #[link_name = "msync"]
    fn host_msync(address: *mut c_void, length: usize, flags: c_int) -> c_int;

    #[link_name = "madvise"]
    fn host_madvise(address: *mut c_void, length: usize, advice: c_int) -> c_int;

    #[link_name = "posix_madvise"]
    fn host_posix_madvise(address: *mut c_void, length: usize, advice: c_int) -> c_int;

    #[link_name = "mlock"]
    fn host_mlock(address: *const c_void, length: usize) -> c_int;

    #[link_name = "munlock"]
    fn host_munlock(address: *const c_void, length: usize) -> c_int;
}

fn protection(value: u64) -> Option<c_int> {
    let value = value & u64::from(u32::MAX);

    (value & !PROTECTIONS == 0).then_some(value as c_int)
}

/// A host call's result that is 0 or -1.
fn done(result: c_int) -> Result<(), HostErrno> {
    if result == -1 {
        Err(last_error())
    } else {
        Ok(())
    }
}

fn last_error() -> HostErrno {
    HostErrno(io::Error::last_os_error().raw_os_error().unwrap_or(5) as u32)
}

/// Each call takes the address range the program names, as its own call would; a range that is
/// not mapped makes the host answer with an error. `None` is a flag, protection or advice the
/// host has no counterpart of.
impl Mappings for HostMappings<'_> {
    type Error = HostErrno;

    fn number(&self, error: HostErrno) -> u64 {
        u64::from(self.libraries.to_target(error).0)
    }

    fn fail(&mut self, error: HostErrno) -> u64 {
        self.native.fail(self.libraries, error)
    }

    fn map(&mut self, request: Request) -> Option<Result<u64, HostErrno>> {
        let Libraries {
            target,
            host,
        } = self.libraries;
        let flags = map_flags(target, host, request.flags & u64::from(u32::MAX))?;
        let protection = protection(request.protection)?;
        // SAFETY: the program's own `mmap`, with its flags in the host's numbers.
        let mapped = unsafe {
            host_mmap(
                request.address as usize as *mut c_void,
                request.length as usize,
                protection,
                flags as c_int,
                request.descriptor as c_int,
                request.offset as i64,
            )
        } as isize;

        Some(if mapped == -1 {
            Err(last_error())
        } else {
            Ok(mapped as u64)
        })
    }

    fn unmap(&mut self, address: u64, length: u64) -> Option<Result<(), HostErrno>> {
        // SAFETY: see the implementation's contract.
        Some(done(unsafe {
            host_munmap(address as usize as *mut c_void, length as usize)
        }))
    }

    fn protect(&mut self, address: u64, length: u64, wanted: u64) -> Option<Result<(), HostErrno>> {
        let wanted = protection(wanted)?;

        // SAFETY: see the implementation's contract.
        Some(done(unsafe {
            host_mprotect(address as usize as *mut c_void, length as usize, wanted)
        }))
    }

    fn sync(&mut self, address: u64, length: u64, flags: u64) -> Option<Result<(), HostErrno>> {
        let flags = sync_flags(self.libraries.target, self.libraries.host, flags)?;

        // SAFETY: see the implementation's contract.
        Some(done(unsafe {
            host_msync(
                address as usize as *mut c_void,
                length as usize,
                flags as c_int,
            )
        }))
    }

    fn advise(
        &mut self,
        address: u64,
        length: u64,
        value: u64,
        posix: bool,
    ) -> Option<Result<(), HostErrno>> {
        let address = address as usize as *mut c_void;

        if posix {
            // `POSIX_MADV_*` 0 to 4 are the same everywhere, and the call returns the error.
            let value = c_int::try_from(value)
                .ok()
                .filter(|a| (0..=4).contains(a))?;
            // SAFETY: see the implementation's contract.
            let code = unsafe { host_posix_madvise(address, length as usize, value) };

            return Some(if code == 0 {
                Ok(())
            } else {
                Err(HostErrno(code as u32))
            });
        }

        let value = advice(self.libraries.target, self.libraries.host, value)?;

        // SAFETY: see the implementation's contract.
        Some(done(unsafe {
            host_madvise(address, length as usize, value as c_int)
        }))
    }

    fn lock(&mut self, address: u64, length: u64, lock: bool) -> Option<Result<(), HostErrno>> {
        let address = address as usize as *const c_void;
        // SAFETY: see the implementation's contract.
        let result = unsafe {
            if lock {
                host_mlock(address, length as usize)
            } else {
                host_munlock(address, length as usize)
            }
        };

        Some(done(result))
    }
}
