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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum MemoryFn {
    Map,
    Unmap,
    Protect,
    Sync,
    Advise,
    PosixAdvise,
    Lock,
    Unlock,
}

impl MemoryFn {
    pub(super) fn from_name(symbol: &str) -> Option<MemoryFn> {
        use MemoryFn as F;

        Some(match symbol {
            "mmap" | "mmap64" => F::Map,
            "munmap" => F::Unmap,
            "mprotect" => F::Protect,
            "msync" => F::Sync,
            "madvise" => F::Advise,
            "posix_madvise" => F::PosixAdvise,
            "mlock" => F::Lock,
            "munlock" => F::Unlock,
            _ => return None,
        })
    }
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

impl NativePosix {
    /// Answer `fun` with its arguments `args`. `None`: a flag, protection or advice the host
    /// has no counterpart of.
    pub(super) fn memory(
        &mut self,
        libraries: Libraries,
        fun: MemoryFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let address = arg(0) as usize as *mut c_void;
        let length = arg(1) as usize;
        let Libraries {
            target,
            host,
        } = libraries;

        let protection = |value: u64| {
            let value = value & u64::from(u32::MAX);

            (value & !PROTECTIONS == 0).then_some(value as c_int)
        };

        // SAFETY: each call takes the address range the program names, as its own call would;
        // a range that is not mapped makes the host answer with an error.
        let result = unsafe {
            match fun {
                MemoryFn::Map => {
                    let flags = map_flags(target, host, arg(3) & u64::from(u32::MAX))?;
                    let mapped = host_mmap(
                        address,
                        length,
                        protection(arg(2))?,
                        flags as c_int,
                        arg(4) as c_int,
                        arg(5) as i64,
                    );

                    mapped as isize as i64
                }
                MemoryFn::Unmap => i64::from(host_munmap(address, length)),
                MemoryFn::Protect => i64::from(host_mprotect(address, length, protection(arg(2))?)),
                MemoryFn::Sync => {
                    let flags = sync_flags(target, host, arg(2))?;
                    i64::from(host_msync(address, length, flags as c_int))
                }
                MemoryFn::Advise => {
                    let advice = advice(target, host, arg(2))?;
                    i64::from(host_madvise(address, length, advice as c_int))
                }
                // `POSIX_MADV_*` 0 to 4 are the same everywhere, and it returns the error.
                MemoryFn::PosixAdvise => {
                    let advice = c_int::try_from(arg(2))
                        .ok()
                        .filter(|a| (0..=4).contains(a))?;
                    let code = host_posix_madvise(address, length, advice);

                    return Some(if code == 0 {
                        0
                    } else {
                        u64::from(libraries.to_target(HostErrno(code as u32)).0)
                    });
                }
                MemoryFn::Lock => i64::from(host_mlock(address, length)),
                MemoryFn::Unlock => i64::from(host_munlock(address, length)),
            }
        };

        Some(if result == -1 {
            let code = io::Error::last_os_error().raw_os_error().unwrap_or(5);

            self.fail(libraries, HostErrno(code as u32))
        } else {
            result as u64
        })
    }
}
