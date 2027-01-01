//! Copies between the compiler and program memory that never fault.
//!
//! Interpreted code loads and stores through real pointers, so a program that makes a pointer
//! from an integer and follows it crashes like a native program would. The compiler itself must
//! not: when it reads a `#run` result, a string a metaprogram handed to `add_build_string`, or
//! writes an out-parameter of a `compiler_*` call, the address comes from the program and may
//! be anything. Mapping queries bound allocations, but are never proof that a later access
//! is safe: another native thread can change protections at any time. Actual transfers use
//! fault-safe kernel copies, which report an unmapped/protected address as an error:
//!
//! - macOS: `mach_vm_read_overwrite` and `mach_vm_write` transfer actual bytes.
//! - Other Unix: actual bytes go through a per-thread pipe, returning `EFAULT` on bad pointers.
//!   A forked child makes its own.
//! - Windows: `ReadProcessMemory` transfers actual bytes, both ways.
//! - wasm32: program memory is the linear memory, so the address only has to lie inside it.
//!
//! Asking costs system calls, and a metaprogram's messages are read a field at a time, so what
//! was found accessible is remembered, as pages and as the larger ranges the system described,
//! until memory may have been released: every foreign call (`free`, `munmap`, or C code that
//! frees) and every interpreter block freed calls `invalidate`.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::program_memory::HostAddr;

#[cfg(target_os = "linux")]
#[path = "probe_maps.rs"]
mod maps;

/// The granularity accesses are checked at: the smallest page size of the hosts.
const PAGE: u64 = 4096;

/// Pages remembered per thread and kind of access: a direct-mapped table, so a lookup is one
/// index and one comparison.
const REMEMBERED: usize = 256;

/// Ranges the system described, remembered per thread and kind of access, oldest replaced first.
const REGIONS: usize = 8;

/// Bumped whenever memory may have been unmapped; remembered pages are good only while it
/// keeps the value they were checked under.
static EPOCH: AtomicU64 = AtomicU64::new(0);

/// A page found accessible: `(page + 1, epoch)`. An empty entry is `(0, 0)`, which no page
/// matches (pages below 4 KiB are refused, so `page + 1` is at least 2).
type Entry = Cell<(u64, u64)>;

/// A range found accessible: `(start, end, epoch)`. An empty one has `end == 0`.
type Region = Cell<(u64, u64, u64)>;

/// Whether `sys::copy` itself refuses every address the program cannot read or write, so
/// `read` and `write` need not ask about the pages first. On Linux it goes through a pipe, which
/// reports EFAULT, while asking means reading all of `/proc/self/maps` after each `invalidate`:
/// for a program with many mappings (fiber stacks) that was most of its run time. Elsewhere the
/// check stays: on Windows a copy that touches a guard page takes the guard off it.
const CHECKED_COPY: bool = cfg!(target_os = "linux");

/// `read_vec` still asks before allocating for more than this, so a garbage length is refused
/// without reserving it.
const CHECKED_VEC_LIMIT: usize = 1 << 20;

/// Forget every page found accessible: memory may have been released.
pub(super) fn invalidate() {
    EPOCH.fetch_add(1, Ordering::Relaxed);
}

/// What one interpreter has found accessible. Interpreters on different threads each have
/// their own, and all forget at `invalidate`.
pub(super) struct Probe {
    /// Pages found accessible, for reads and for writes.
    known: [[Entry; REMEMBERED]; 2],
    /// The ranges found accessible for reads and for writes.
    regions: [[Region; REGIONS]; 2],
    /// Which range is replaced next.
    next: Cell<usize>,
}

impl Default for Probe {
    fn default() -> Self {
        Probe {
            known: std::array::from_fn(|_| std::array::from_fn(|_| Cell::new((0, 0)))),
            regions: std::array::from_fn(|_| std::array::from_fn(|_| Cell::new((0, 0, 0)))),
            next: Cell::new(0),
        }
    }
}

impl Probe {
    /// The `len` bytes of program memory at `addr`, or `None` when any of them cannot be
    /// read. Nothing is allocated for a range that is not there (a garbage length).
    pub(super) fn read_vec(&self, at: HostAddr, len: usize) -> Option<Vec<u8>> {
        if (!CHECKED_COPY || len > CHECKED_VEC_LIMIT) && !self.accessible(at, len, false) {
            return None;
        }

        let mut out = Vec::new();

        out.try_reserve_exact(len).ok()?;
        out.resize(len, 0);
        self.read(at, &mut out).then_some(out)
    }

    /// Copy `out.len()` bytes of program memory at `addr` into `out`. False when any of them
    /// cannot be read.
    pub(super) fn read(&self, at: HostAddr, out: &mut [u8]) -> bool {
        let addr = at.0;

        if !CHECKED_COPY && !self.accessible(at, out.len(), false) {
            return false;
        }

        crate::stats::PROBE_COPIES.bump();
        out.is_empty() || sys::copy(addr, out.as_mut_ptr() as u64, out.len(), false)
    }

    /// Copy `bytes` into program memory at `addr`. False when any of it cannot be written.
    pub(super) fn write(&self, at: HostAddr, bytes: &[u8]) -> bool {
        let addr = at.0;

        if !CHECKED_COPY && !self.accessible(at, bytes.len(), true) {
            return false;
        }

        crate::stats::PROBE_COPIES.bump();
        bytes.is_empty() || sys::copy(bytes.as_ptr() as u64, addr, bytes.len(), true)
    }

    /// Were all pages of `addr..addr + len` found accessible since memory was last released?
    /// Never asks the system.
    #[inline(always)]
    pub(super) fn remembered(&self, at: HostAddr, len: usize, write: bool) -> bool {
        let addr = at.0;
        let Some(last) = addr.checked_add(len.saturating_sub(1) as u64) else {
            return false;
        };
        let epoch = EPOCH.load(Ordering::Relaxed);
        let known = &self.known[usize::from(write)];

        (addr / PAGE..=last / PAGE)
            .all(|page| known[page as usize % REMEMBERED].get() == (page + 1, epoch))
    }

    /// Remember the pages of `addr..addr + len`, which a copy just proved accessible.
    pub(super) fn remember(&self, at: HostAddr, len: usize, write: bool) {
        let addr = at.0;
        let epoch = EPOCH.load(Ordering::Relaxed);
        let last = addr + len.saturating_sub(1) as u64;

        for page in addr / PAGE..=last / PAGE {
            self.known[usize::from(write)][page as usize % REMEMBERED].set((page + 1, epoch));
        }
    }

    /// Can every page of `addr..addr + len` be read (or written)? Asks the system about the
    /// pages not known already.
    #[inline(always)]
    pub(super) fn accessible(&self, at: HostAddr, len: usize, write: bool) -> bool {
        let addr = at.0;

        // The usual access is one more field of a record just read: inside one known page.
        // Addresses below 4 KiB are never mapped (and are how null dereferences show).
        if addr >= PAGE && len != 0 && (len as u64) <= PAGE - addr % PAGE {
            let page = addr / PAGE;
            let known = &self.known[usize::from(write)][page as usize % REMEMBERED];

            if known.get() == (page + 1, EPOCH.load(Ordering::Relaxed)) {
                return true;
            }
        }

        self.check(addr, len, write)
    }

    #[inline(never)]
    fn check(&self, addr: u64, len: usize, write: bool) -> bool {
        if len == 0 {
            return true;
        }

        // A range may not wrap.
        let Some(end) = addr.checked_add(len as u64) else {
            return false;
        };

        if addr < PAGE || end > usize::MAX as u64 {
            return false;
        }

        let epoch = EPOCH.load(Ordering::Relaxed);
        let known = &self.known[usize::from(write)];
        let mut page = addr / PAGE;

        while page * PAGE < end {
            let slot = &known[page as usize % REMEMBERED];

            if slot.get() != (page + 1, epoch)
                && !self.mapped(page, (page * PAGE).max(addr), write, epoch)
            {
                return false;
            }

            slot.set((page + 1, epoch));
            page += 1;
        }

        true
    }

    /// Is `page` inside a range found accessible, or can the system say so? `at`, a byte of
    /// the page inside the range being checked, stands for the page.
    #[cold]
    fn mapped(&self, page: u64, at: u64, write: bool, epoch: u64) -> bool {
        let regions = &self.regions[usize::from(write)];
        let (start, end) = (page * PAGE, page * PAGE + PAGE);

        if regions.iter().any(|r| {
            let (s, e, ep) = r.get();
            ep == epoch && s <= start && end <= e
        }) {
            return true;
        }

        let Some((s, e)) = sys::region(at, write) else {
            return false;
        };

        regions[self.next.get() % REGIONS].set((s, e, epoch));
        self.next.set(self.next.get() + 1);
        true
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    use std::cell::RefCell;
    #[cfg(target_os = "linux")]
    use std::ffi::c_long;
    use std::ffi::{c_int, c_void};
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::sync::LazyLock;
    use std::sync::atomic::{AtomicU64, Ordering};

    use rustix::pipe::{PipeFlags, pipe_with};

    // Raw `read` and `write`, since the program's address may not be mapped: the kernel checks
    // it, where a Rust slice over it would already be undefined behaviour.
    unsafe extern "C" {
        #[cfg(not(target_os = "linux"))]
        #[link_name = "read"]
        fn libc_read(fd: c_int, buf: *mut c_void, len: usize) -> isize;

        #[cfg(not(target_os = "linux"))]
        #[link_name = "write"]
        fn libc_write(fd: c_int, buf: *const c_void, len: usize) -> isize;

        #[cfg(target_os = "linux")]
        fn syscall(number: c_long, ...) -> c_long;
    }

    /// The system call numbers of `read` and `write`.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    const SYS_READ_WRITE: (c_long, c_long) = (0, 1);

    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "aarch64",
            target_arch = "riscv64",
            target_arch = "loongarch64"
        )
    ))]
    const SYS_READ_WRITE: (c_long, c_long) = (63, 64);

    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "x86",
            target_arch = "arm",
            target_arch = "powerpc",
            target_arch = "powerpc64",
            target_arch = "s390x"
        )
    ))]
    const SYS_READ_WRITE: (c_long, c_long) = (3, 4);

    /// `read(2)`. On Linux it is the system call itself: a sanitizer intercepts libc's `read` and
    /// checks the buffer in its shadow memory first, and a wild program address has no shadow, so
    /// the check would fault instead of the kernel answering `EFAULT`.
    ///
    /// # Safety
    /// `buf` is an address the kernel may refuse, or valid for writes of `len` bytes.
    unsafe fn sys_read(fd: c_int, buf: *mut c_void, len: usize) -> isize {
        #[cfg(target_os = "linux")]
        // SAFETY: the caller's contract; the call takes a descriptor, a buffer and a length.
        unsafe {
            syscall(SYS_READ_WRITE.0, c_long::from(fd), buf, len) as isize
        }
        #[cfg(not(target_os = "linux"))]
        // SAFETY: the caller's contract.
        unsafe {
            libc_read(fd, buf, len)
        }
    }

    /// `write(2)`, as `sys_read` is `read(2)`.
    ///
    /// # Safety
    /// `buf` is an address the kernel may refuse, or valid for reads of `len` bytes.
    unsafe fn sys_write(fd: c_int, buf: *const c_void, len: usize) -> isize {
        #[cfg(target_os = "linux")]
        // SAFETY: the caller's contract; the call takes a descriptor, a buffer and a length.
        unsafe {
            syscall(SYS_READ_WRITE.1, c_long::from(fd), buf, len) as isize
        }
        #[cfg(not(target_os = "linux"))]
        // SAFETY: the caller's contract.
        unsafe {
            libc_write(fd, buf, len)
        }
    }

    /// One kernel-copy channel: a pipe's read and write end.
    struct Pipe {
        read: OwnedFd,
        write: OwnedFd,
        /// The value of `FORKS` when it was made.
        forks: u64,
    }

    thread_local! {
        /// One channel per probing thread, closed when the thread exits; `None` when the host
        /// would not make one.
        static PIPE: RefCell<Option<Pipe>> = const { RefCell::new(None) };
    }

    /// How many forks lie between this process and the one that started. A forked child has its
    /// parent's pipes, where each would take the other's bytes, so it makes its own. A static
    /// because `forked` is called with no state.
    static FORKS: AtomicU64 = AtomicU64::new(0);

    /// Called in the child of a `fork` (or a `forkpty`, which calls it).
    extern "C" fn forked() {
        FORKS.fetch_add(1, Ordering::Relaxed);
    }

    /// A pipe of this process, for one thread.
    fn new_pipe() -> Option<Pipe> {
        unsafe extern "C" {
            fn pthread_atfork(
                prepare: Option<extern "C" fn()>,
                parent: Option<extern "C" fn()>,
                child: Option<extern "C" fn()>,
            ) -> c_int;
        }

        static WATCHED: LazyLock<bool> = LazyLock::new(|| {
            // SAFETY: the handler only changes an atomic, which a forked child may do.
            unsafe { pthread_atfork(None, None, Some(forked)) == 0 }
        });

        if !*WATCHED {
            return None;
        }

        let (read, write) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK).ok()?;

        Some(Pipe {
            read,
            write,
            forks: FORKS.load(Ordering::Relaxed),
        })
    }

    /// This thread's pipe as (read end, write end).
    fn pipe_fds() -> Option<(c_int, c_int)> {
        PIPE.with_borrow_mut(|pipe| {
            if pipe
                .as_ref()
                .is_none_or(|pipe| pipe.forks != FORKS.load(Ordering::Relaxed))
            {
                *pipe = new_pipe();
            }

            pipe.as_ref()
                .map(|pipe| (pipe.read.as_raw_fd(), pipe.write.as_raw_fd()))
        })
    }

    /// Puts `byte` in this thread's pipe, as the first half of a copy does.
    #[cfg(test)]
    pub(super) fn leave_a_byte_in_the_pipe(byte: u8) -> bool {
        // SAFETY: the kernel reads a local byte.
        pipe_fds().is_some_and(|(_, to)| unsafe { sys_write(to, (&raw const byte).cast(), 1) } == 1)
    }

    /// Copy one byte from `src` to `dst` through the pipe: the kernel makes the accesses that
    /// could fault, and fails with EFAULT instead.
    #[cfg(not(target_os = "linux"))]
    fn copy_byte(src: u64, dst: u64) -> bool {
        let Some((from, to)) = pipe_fds() else {
            return false;
        };

        // SAFETY: the kernel reads `src`.
        if unsafe { sys_write(to, src as *const c_void, 1) } != 1 {
            return false;
        }

        // SAFETY: the kernel writes `dst`.
        if unsafe { sys_read(from, dst as *mut c_void, 1) } == 1 {
            return true;
        }

        // Take the byte back out, so the pipe is empty for the next check.
        let mut scratch = 0u8;

        // SAFETY: reads into a local byte.
        unsafe { sys_read(from, (&raw mut scratch).cast(), 1) };
        false
    }

    /// Transfer through kernel buffers; a protection change yields EFAULT, never
    /// an unchecked userspace dereference. Chunks fit the minimum pipe capacity.
    pub(super) fn copy(mut src: u64, mut dst: u64, mut len: usize, _write: bool) -> bool {
        let Some((from, to)) = pipe_fds() else {
            return false;
        };

        while len != 0 {
            let count = len.min(512);
            // SAFETY: the kernel validates both user ranges while copying.
            let written = unsafe { sys_write(to, src as *const c_void, count) };

            if written <= 0 {
                return false;
            }

            // SAFETY: likewise, invalid destinations are reported by read.
            let read = unsafe { sys_read(from, dst as *mut c_void, written as usize) };

            if read != written {
                let mut scratch = [0u8; 512];
                let remaining = written - read.max(0);

                // SAFETY: drain the outstanding bytes into a local buffer.
                unsafe { sys_read(from, scratch.as_mut_ptr().cast(), remaining as usize) };

                return false;
            }

            src += written as u64;
            dst += written as u64;
            len -= written as usize;
        }

        true
    }

    /// Query our mapping permissions without reading or writing the allocation.
    /// A write-back permission probe can corrupt a concurrent atomic update.
    #[cfg(target_os = "linux")]
    pub(super) fn region(at: u64, write: bool) -> Option<(u64, u64)> {
        let maps = std::fs::read("/proc/self/maps").ok()?;
        super::maps::region(&maps, at, write)
    }

    /// The page of `at`, if its byte can be read (and, if asked, written).
    #[cfg(not(target_os = "linux"))]
    pub(super) fn region(at: u64, write: bool) -> Option<(u64, u64)> {
        let mut byte = 0u8;
        let local = (&raw mut byte) as u64;

        // A write check stores back the byte just read, so only the access is tested.
        if !(copy_byte(at, local) && (!write || copy_byte(local, at))) {
            return None;
        }

        let page = at & !(super::PAGE - 1);
        Some((page, page + super::PAGE))
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use std::ffi::c_int;

    pub(super) fn copy(src: u64, dst: u64, len: usize, write: bool) -> bool {
        unsafe extern "C" {
            static mach_task_self_: u32;

            fn mach_vm_read_overwrite(
                task: u32,
                address: u64,
                size: u64,
                data: u64,
                out: *mut u64,
            ) -> c_int;

            fn mach_vm_write(task: u32, address: u64, data: usize, count: u32) -> c_int;
        }

        if !write {
            let mut copied = 0;

            // SAFETY: Mach validates the source and destination mappings in-kernel.
            return unsafe {
                mach_vm_read_overwrite(mach_task_self_, src, len as u64, dst, &raw mut copied)
            } == 0
                && copied == len as u64;
        }

        let mut offset = 0;

        while offset < len {
            let count = (len - offset).min(u32::MAX as usize);

            // SAFETY: Mach validates the target mapping; source is our owned slice.
            if unsafe {
                mach_vm_write(
                    mach_task_self_,
                    dst + offset as u64,
                    src as usize + offset,
                    count as u32,
                )
            } != 0
            {
                return false;
            }

            offset += count;
        }

        true
    }

    /// The mapping `at` lies in, if it allows reading (and, if asked, writing).
    pub(super) fn region(at: u64, write: bool) -> Option<(u64, u64)> {
        unsafe extern "C" {
            static mach_task_self_: u32;

            fn mach_vm_region(
                task: u32,
                address: *mut u64,
                size: *mut u64,
                flavor: c_int,
                info: *mut c_int,
                count: *mut u32,
                object: *mut u32,
            ) -> c_int;
        }

        const VM_REGION_BASIC_INFO_64: c_int = 9;
        const READ: c_int = 1;
        const WRITE: c_int = 2;
        let (mut start, mut size) = (at, 0u64);
        // `vm_region_basic_info_64`: nine words, the first being the current protection.
        let mut info = [0 as c_int; 9];
        let (mut count, mut object) = (info.len() as u32, 0u32);
        // SAFETY: the buffers are as big as the flavor says; the address is only described.
        let status = unsafe {
            mach_vm_region(
                mach_task_self_,
                &raw mut start,
                &raw mut size,
                VM_REGION_BASIC_INFO_64,
                info.as_mut_ptr(),
                &raw mut count,
                &raw mut object,
            )
        };

        // The call describes the next mapping at or after `at`: one that starts later means
        // `at` is in a gap.
        if status != 0 || start > at || info[0] & READ == 0 || (write && info[0] & WRITE == 0) {
            return None;
        }

        Some((start, start + size))
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
        PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// Protections that allow writing: read-write, write-copy and their executable forms.
    const WRITABLE: u32 =
        PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;

    /// Copies with `ReadProcessMemory` in both directions: the kernel reads `src` and writes `dst`,
    /// and reports a fault at either as failure. `WriteProcessMemory` first asks for the state of
    /// every page from `dst` to the end of its range, hundreds of megabytes in the compiler's
    /// heap, and writes to executable pages the program cannot write.
    pub(super) fn copy(src: u64, dst: u64, len: usize, _write: bool) -> bool {
        let mut copied = 0;
        // SAFETY: `GetCurrentProcess` has no preconditions and returns a constant. One of the
        // two ranges is the caller's buffer of `len` bytes; the other is program memory, which
        // the kernel checks.
        let status = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                src as *const c_void,
                dst as *mut c_void,
                len,
                &raw mut copied,
            )
        };

        status != 0 && copied == len
    }

    /// Whether `protection` allows reading and (if asked) writing.
    fn allows(protection: u32, write: bool) -> bool {
        protection & (PAGE_NOACCESS | PAGE_GUARD) == 0 && (!write || protection & WRITABLE != 0)
    }

    /// The protection of the page of `at` when the page is in physical memory, where a page in
    /// use nearly always is.
    fn resident_protection(at: u64) -> Option<u32> {
        // SAFETY: an all-zero struct of plain fields is valid.
        let mut page: PSAPI_WORKING_SET_EX_INFORMATION = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<PSAPI_WORKING_SET_EX_INFORMATION>() as u32;

        page.VirtualAddress = at as *mut c_void;

        // SAFETY: the call reads the address from `page`, whose size is given, and writes the
        // page's attributes to it. It accepts any address.
        if unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), (&raw mut page).cast(), size) } == 0 {
            return None;
        }

        // SAFETY: every bit pattern of the union is a valid integer.
        let flags = unsafe { page.VirtualAttributes.Flags } as u32;

        // Bit 0 is `Valid`, bits 4 to 14 are `Win32Protection`.
        (flags & 1 != 0).then_some(flags >> 4 & 0x7ff)
    }

    /// The pages around `at` that are committed, readable and (if asked) writable like it is.
    /// `VirtualQuery` reads the state of every page from `at` to the end of its range to say how
    /// long that is, and the compiler's heap is one range of hundreds of megabytes, so the page
    /// alone is asked about first.
    pub(super) fn region(at: u64, write: bool) -> Option<(u64, u64)> {
        if resident_protection(at).is_some_and(|protection| allows(protection, write)) {
            let page = at & !(super::PAGE - 1);

            return Some((page, page + super::PAGE));
        }

        // SAFETY: an all-zero struct of plain fields is valid; VirtualQuery fills it.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<MEMORY_BASIC_INFORMATION>();

        // SAFETY: VirtualQuery accepts any address and writes at most `size` bytes.
        if unsafe { VirtualQuery(at as *const c_void, &raw mut info, size) } != size {
            return None;
        }

        let allowed = info.State == MEM_COMMIT && allows(info.Protect, write);
        let start = info.BaseAddress as u64;

        allowed.then_some((start, start + info.RegionSize as u64))
    }
}

#[cfg(target_arch = "wasm32")]
mod sys {
    pub(super) fn copy(src: u64, dst: u64, len: usize, _write: bool) -> bool {
        let end = core::arch::wasm32::memory_size(0) as u64 * 65536;

        if src.checked_add(len as u64).is_none_or(|x| x > end)
            || dst.checked_add(len as u64).is_none_or(|x| x > end)
        {
            return false;
        }

        // SAFETY: memory cannot shrink; both ranges are inside linear memory.
        unsafe { std::ptr::copy(src as *const u8, dst as *mut u8, len) };
        true
    }

    /// The linear memory, if `at` is inside it.
    pub(super) fn region(at: u64, _write: bool) -> Option<(u64, u64)> {
        let end = core::arch::wasm32::memory_size(0) as u64 * 65536;
        (at < end).then_some((0, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program_memory::HostAddr;

    fn read(addr: u64, out: &mut [u8]) -> bool {
        PROBE.with(|p| p.read(HostAddr(addr), out))
    }

    fn write(addr: u64, bytes: &[u8]) -> bool {
        PROBE.with(|p| p.write(HostAddr(addr), bytes))
    }

    thread_local! {
        static PROBE: Probe = Probe::default();
    }

    #[test]
    fn copies_readable_memory_and_refuses_the_rest() {
        let data: Vec<u8> = (0..2000u32).map(|i| i as u8).collect();
        let mut out = vec![0u8; data.len()];

        assert!(read(data.as_ptr() as u64, &mut out));
        assert_eq!(out, data);
        // The fuzz input's address: an integer constant cast to a pointer.
        assert!(!read(80_000_000, &mut [0u8; 16]));
        assert!(!read(0x40, &mut [0u8; 8]));
        assert!(!read(u64::MAX - 4, &mut [0u8; 8]));
        // A range of many pages, more than are remembered.
        let big: Vec<u8> = (0..(3 << 20) + 7u32).map(|i| (i * 31) as u8).collect();
        let mut copy = vec![0u8; big.len()];

        assert!(read(big.as_ptr() as u64, &mut copy));
        assert!(copy == big);
        // The pipe is empty again after a failure.
        assert!(read(data.as_ptr() as u64, &mut out[..10]));
        assert_eq!(out[..10], data[..10]);
    }

    /// Measuring the whole of a large block for each question took seconds of a build.
    #[cfg(windows)]
    #[test]
    fn a_page_in_use_is_asked_about_alone() {
        use crate::interp::host_pages::{self, Access};

        let len = 64 << 20;
        let base = host_pages::reserve(len).unwrap();
        let at = base as u64 + PAGE;

        assert!(host_pages::commit(base, len, Access::ReadWrite));
        assert_eq!(sys::region(at, true), Some((at, base as u64 + len as u64)));
        assert!(write(at, b"used"));
        assert_eq!(sys::region(at + 8, true), Some((at, at + PAGE)));
        assert_eq!(sys::region(at + 8, false), Some((at, at + PAGE)));
        host_pages::protect(base, len, Access::Read);
        assert!(sys::region(at + 8, false).is_some());
        assert_eq!(sys::region(at + 8, true), None);
        host_pages::protect(base, len, Access::None);
        assert_eq!(sys::region(at + 8, false), None);
        host_pages::release(base, len);
    }

    /// `WriteProcessMemory` unprotects an executable page to write to it.
    #[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
    #[test]
    fn a_copy_does_not_write_to_an_executable_page() {
        use crate::interp::host_pages::{self, Access};

        let len = host_pages::granularity();
        let base = host_pages::reserve(len).unwrap();
        let at = base as u64;
        let bytes = *b"used";

        assert!(host_pages::commit(base, len, Access::ReadWrite));
        assert!(sys::copy(bytes.as_ptr() as u64, at, bytes.len(), true));
        assert!(host_pages::make_executable(base, len));
        assert!(!sys::copy([0u8; 4].as_ptr() as u64, at, bytes.len(), true));

        let mut now = [0u8; 4];

        assert!(read(at, &mut now));
        assert_eq!(now, bytes);
        host_pages::release(base, len);
    }

    /// A child that copied through its parent's pipe would take the parent's bytes, and the
    /// parent the child's.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_forked_child_does_not_read_what_its_parent_copies() {
        unsafe extern "C" {
            fn fork() -> i32;

            fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;

            fn _exit(code: i32) -> !;
        }

        let mut out = [0];

        assert!(read((&raw const *b"a").cast::<u8>() as u64, &mut out));
        // A copy of the parent's that is half done while the child makes one.
        assert!(sys::leave_a_byte_in_the_pipe(b'p'));

        // SAFETY: the child only makes system calls and ends with `_exit`.
        let child = unsafe { fork() };

        if child == 0 {
            let copied = read((&raw const *b"c").cast::<u8>() as u64, &mut out);

            // SAFETY: ends the child without running this test process's exit code.
            unsafe { _exit(i32::from(!(copied && out == *b"c"))) };
        }

        assert!(child > 0);
        let mut status = -1;

        // SAFETY: waits for the child just made.
        assert_eq!(unsafe { waitpid(child, &raw mut status, 0) }, child);
        assert_eq!(status, 0, "the child read its parent's byte");
    }

    #[test]
    fn read_vec_copies_readable_memory_and_refuses_garbage_lengths() {
        let data: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
        let got = PROBE.with(|p| p.read_vec(HostAddr(data.as_ptr() as u64), data.len()));

        assert_eq!(got.as_deref(), Some(&data[..]));
        // A garbage length reads nothing and allocates nothing.
        assert!(
            PROBE
                .with(|p| p.read_vec(HostAddr(data.as_ptr() as u64), usize::MAX >> 4))
                .is_none()
        );
        assert!(
            PROBE
                .with(|p| p.read_vec(HostAddr(80_000_000), 16))
                .is_none()
        );
        assert!(
            PROBE
                .with(|p| p.read_vec(HostAddr(0x40), usize::MAX / 2))
                .is_none()
        );
    }

    #[test]
    fn writes_writable_memory_and_refuses_the_rest() {
        let mut target = vec![0u8; 1500];
        let bytes: Vec<u8> = (0..1500u32).map(|i| (i * 7) as u8).collect();

        assert!(write(target.as_mut_ptr() as u64, &bytes));
        assert_eq!(target, bytes);
        assert!(!write(80_000_000, &[1, 2, 3]));
        // Read-only memory: a string literal. Readable, not writable.
        let literal: &'static str = "read-only data";

        assert!(!write(literal.as_ptr() as u64, b"x"));
        assert!(read(literal.as_ptr() as u64, &mut [0u8; 4]));
    }

    #[test]
    fn released_memory_is_checked_again() {
        let block = vec![7u8; 64];
        let addr = block.as_ptr() as u64;

        assert!(read(addr, &mut [0u8; 8]));
        invalidate();
        // Still mapped (the allocator keeps it), so still readable: checked afresh.
        assert!(read(addr, &mut [0u8; 8]));
        drop(block);
    }

    #[test]
    fn memory_intrinsics_preserve_overlap_and_empty_ranges() {
        use crate::target::{Target, TargetCpu, TargetOs};

        // 8-byte pointers: program memory is host memory, which `actual` is in, on any compiler.
        let layout = Target::new(TargetOs::Linux, TargetCpu::X64).data_layout();
        let mut interp = super::super::Interp::native(layout);
        let original: Vec<u8> = (0..15000).map(|i| (i % 251) as u8).collect();

        for (source, destination) in [(0, 3), (3, 0), (0, 7500)] {
            let mut actual = original.clone();
            let mut expected = original.clone();

            expected.copy_within(source..source + 7000, destination);
            let base = actual.as_mut_ptr() as u64;

            interp
                .intrinsic(
                    crate::ir::Intrinsic::Memcpy,
                    &[base + destination as u64, base + source as u64, 7000],
                    None,
                )
                .unwrap();
            assert_eq!(actual, expected);
            assert_eq!(
                interp
                    .intrinsic(
                        crate::ir::Intrinsic::Memcmp,
                        &[base, expected.as_ptr() as u64, actual.len() as u64],
                        None
                    )
                    .unwrap()
                    .into_vec(),
                [0]
            );
        }

        let mut filled = vec![0u8; 10000];

        interp
            .intrinsic(
                crate::ir::Intrinsic::Memset,
                &[filled.as_mut_ptr() as u64, 0xa5, filled.len() as u64],
                None,
            )
            .unwrap();
        assert!(filled.iter().all(|&byte| byte == 0xa5));

        for operation in [
            crate::ir::Intrinsic::Memcpy,
            crate::ir::Intrinsic::Memset,
            crate::ir::Intrinsic::Memcmp,
        ] {
            assert!(interp.intrinsic(operation, &[0, 0, 0], None).is_ok());
        }
    }

    /// Runs the guarded transfers in a child process: they change a mapping's protection under
    /// the cache, which must not take the test harness down with a failure.
    #[cfg(unix)]
    #[test]
    fn stale_mapping_cache_cannot_fault_compiler_memory_transfers() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "interp::probe::tests::stale_mapping_child",
                "--nocapture",
            ])
            .status()
            .unwrap();

        assert!(
            status.success(),
            "guarded memory transfer child failed: {status}"
        );
    }

    /// The body of the test above; `--ignored` keeps it out of a normal run.
    #[cfg(unix)]
    #[test]
    #[ignore = "run by stale_mapping_cache_cannot_fault_compiler_memory_transfers"]
    fn stale_mapping_child() {
        use std::ffi::c_void;

        use rustix::mm::{MapFlags, MprotectFlags, ProtFlags, mmap_anonymous, mprotect, munmap};

        const SIZE: usize = 64 << 10;
        // SAFETY: owned anonymous mapping, released after all probe operations.
        let base = unsafe {
            mmap_anonymous(
                std::ptr::null_mut(),
                SIZE,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE,
            )
        }
        .unwrap();
        let addr = base as u64;
        let probe = Probe::default();
        let mut bytes = [0u8; 8];

        assert!(probe.read(HostAddr(addr), &mut bytes));
        assert!(probe.write(HostAddr(addr), &bytes));
        std::thread::spawn(move || {
            // SAFETY: native thread changes the owned mapping while no transfer is active.
            unsafe { mprotect(addr as *mut c_void, SIZE, MprotectFlags::empty()) }.unwrap();
        })
        .join()
        .unwrap();
        // No epoch invalidation: real native protection changes bypass compiler hooks.
        assert!(!probe.read(HostAddr(addr), &mut bytes));
        assert!(!probe.write(HostAddr(addr), &bytes));
        assert!(probe.read_vec(HostAddr(addr), 8).is_none());
        // SAFETY: the mapping is no longer accessed by any native thread.
        unsafe { munmap(base, SIZE) }.unwrap();
        assert!(!probe.read(HostAddr(addr), &mut bytes));
    }

    #[cfg(unix)]
    #[test]
    fn a_protected_page_in_the_middle_of_a_known_mapping_is_found() {
        use rustix::mm::{MapFlags, MprotectFlags, ProtFlags, mmap_anonymous, mprotect, munmap};

        // Three of the largest pages any host has, so the middle one is a page of its own.
        const SIZE: usize = 64 << 10;
        // SAFETY: an anonymous private mapping at a kernel-chosen address touches no existing
        // memory; it is unmapped below.
        let base = unsafe {
            mmap_anonymous(
                std::ptr::null_mut(),
                3 * SIZE,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE,
            )
        }
        .unwrap();
        let start = base as u64;
        let mut byte = [0u8; 8];

        // The whole mapping is known readable and writable first.
        assert!(read(start, &mut byte) && write(start + 2 * SIZE as u64, &byte));
        // SAFETY: the middle third of the mapping.
        unsafe { mprotect(base.wrapping_byte_add(SIZE), SIZE, MprotectFlags::empty()) }.unwrap();
        // A native thread can change page protections without calling the compiler.
        // Deliberately keep any cached mapping information from the earlier reads.
        assert!(read(start, &mut byte));
        assert!(!read(start + SIZE as u64 + 8, &mut byte));
        assert!(!write(start + SIZE as u64, &byte));
        assert!(
            PROBE
                .with(|p| p.read_vec(HostAddr(start + SIZE as u64), byte.len()))
                .is_none()
        );
        assert!(
            !read(start + SIZE as u64 - 4, &mut byte),
            "a range that runs into it"
        );
        assert!(read(start + 2 * SIZE as u64, &mut byte));
        // SAFETY: the mapping made above.
        unsafe { munmap(base, 3 * SIZE) }.unwrap();
        invalidate();
        assert!(!read(start, &mut byte));
    }
}
