//! An exact cap on the memory a `jaic` process allocates (`JAIC_MEMORY_LIMIT`).
//!
//! [`CountingAllocator`] is the `jaic` binary's global allocator: it forwards to an inner
//! allocator (the system one unless the CLI's `mimalloc` feature is on) and, once [`arm`]ed, keeps a running total of live bytes. The interpreter's own
//! memory (the stack, globals, the sandbox heap) comes from Rust allocations; the C `malloc`
//! family a natively linked program calls at compile time or under `jaic -interp` is resolved to the
//! counting wrappers in [`foreign_override`] instead of libc's. Crossing the limit prints one
//! line and ends the process with [`EXIT_CODE`], so callers (the corpus sweep) can tell it from
//! an ordinary failure.
//!
//! The same wrapper can also tally allocations ([`count_allocations`], [`tally`]): how many
//! blocks Rust code asked for and how many bytes, over the whole process, which `-timings_raw`
//! reports per phase to find where `String` and `Vec` churn is.
//!
//! Memory nobody here sees: allocations made by C or C++ libraries on their own (LLVM, libclang,
//! a `#foreign` library that calls `malloc` internally or maps pages itself), and child processes
//! (the linker, programs a metaprogram launches).
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering::Relaxed};

/// Exit status of a process stopped by the limit.
pub const EXIT_CODE: u8 = 120;

/// A limit and the live bytes counted against it.
struct Budget {
    /// The limit in bytes; 0 while unarmed, which makes counting a no-op.
    limit: AtomicUsize,
    /// Live bytes counted since arming. Blocks allocated before arming and freed after make it
    /// slightly low, hence signed.
    live: AtomicIsize,
}

impl Budget {
    const fn new() -> Self {
        Budget {
            limit: AtomicUsize::new(0),
            live: AtomicIsize::new(0),
        }
    }

    /// The limit, or 0 while unarmed.
    #[inline]
    fn limit(&self) -> usize {
        self.limit.load(Relaxed)
    }

    /// Starts counting against `bytes` from zero (0 turns counting off).
    fn arm(&self, bytes: usize) {
        self.live.store(0, Relaxed);
        self.limit.store(bytes, Relaxed);
    }

    /// Counts `size` new bytes; the limit when that crosses it.
    #[inline]
    fn charge(&self, size: usize) -> Option<usize> {
        let limit = self.limit();

        if limit == 0 {
            return None;
        }

        let now = self.live.fetch_add(size as isize, Relaxed) + size as isize;

        (now > limit as isize).then_some(limit)
    }

    /// Gives back `size` bytes.
    #[inline]
    fn refund(&self, size: usize) {
        if self.limit() != 0 {
            self.live.fetch_sub(size as isize, Relaxed);
        }
    }

    /// The bytes counted as live (0 while unarmed).
    fn live(&self) -> usize {
        self.live.load(Relaxed).max(0) as usize
    }
}

/// `JAIC_MEMORY_LIMIT`: every Rust allocation, page mapping and (while armed) the program's
/// `malloc` family.
static ALL: Budget = Budget::new();

/// Without `JAIC_MEMORY_LIMIT`, the cap on what the compiled program's own `malloc` family holds
/// (the machine's physical memory; 0 for none). Compile-time code that asks for more could only
/// swap, so it stops instead. Rust allocations are not counted for it.
static PROGRAM: Budget = Budget::new();

/// Set by the first allocation over the limit, so the report itself is not limited.
static TRIPPED: AtomicBool = AtomicBool::new(false);

/// Whether allocations are being tallied.
static TALLYING: AtomicBool = AtomicBool::new(false);

/// Blocks requested (allocations and growing reallocations) while tallying.
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

/// Bytes requested by those.
static ALLOCATED: AtomicU64 = AtomicU64::new(0);

/// Blocks and bytes requested while lowering procedure bodies (`note_body`).
static BODY_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static BODY_ALLOCATED: AtomicU64 = AtomicU64::new(0);

/// Blocks and bytes requested while declaring the files of modules (`track_units`).
static UNIT_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static UNIT_ALLOCATED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// How many `track_units` calls are open on this thread.
    static UNIT_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// What the allocator has been asked for since tallying started; subtract two to measure a span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub allocations: u64,
    pub bytes: u64,
}

impl Tally {
    /// What happened between `earlier` and this reading.
    #[must_use]
    pub fn since(self, earlier: Tally) -> Tally {
        Tally {
            allocations: self.allocations.saturating_sub(earlier.allocations),
            bytes: self.bytes.saturating_sub(earlier.bytes),
        }
    }
}

/// Starts (or stops) counting allocations.
pub fn count_allocations(on: bool) {
    TALLYING.store(on, Relaxed);
}

/// The allocations counted so far (zero unless [`count_allocations`] was turned on).
pub fn tally() -> Tally {
    Tally {
        allocations: ALLOCATIONS.load(Relaxed),
        bytes: ALLOCATED.load(Relaxed),
    }
}

/// Charges `spent`, the allocations of one outermost body lowering (bodies lowered inside it
/// are part of it), to the bodies' total.
pub fn note_body(spent: Tally) {
    BODY_ALLOCATIONS.fetch_add(spent.allocations, Relaxed);
    BODY_ALLOCATED.fetch_add(spent.bytes, Relaxed);
}

/// Runs `load`, a module's files being declared, and charges what it requested to the units'
/// total. A load inside another (a module importing a module) is part of the outer one.
pub fn track_units<R>(load: impl FnOnce() -> R) -> R {
    let depth = UNIT_DEPTH.with(|d| d.replace(d.get() + 1));
    let before = tally();
    let done = load();

    UNIT_DEPTH.with(|d| d.set(depth));

    if depth == 0 {
        let spent = tally().since(before);

        UNIT_ALLOCATIONS.fetch_add(spent.allocations, Relaxed);
        UNIT_ALLOCATED.fetch_add(spent.bytes, Relaxed);
    }

    done
}

/// What declaring the files of modules requested so far, as charged by [`track_units`].
pub fn units_tally() -> Tally {
    Tally {
        allocations: UNIT_ALLOCATIONS.load(Relaxed),
        bytes: UNIT_ALLOCATED.load(Relaxed),
    }
}

/// What lowering procedure bodies requested so far, as charged by [`note_body`].
pub fn body_tally() -> Tally {
    Tally {
        allocations: BODY_ALLOCATIONS.load(Relaxed),
        bytes: BODY_ALLOCATED.load(Relaxed),
    }
}

#[inline]
fn tally_request(size: usize) {
    if TALLYING.load(Relaxed) {
        ALLOCATIONS.fetch_add(1, Relaxed);
        ALLOCATED.fetch_add(size as u64, Relaxed);
    }
}

/// Starts enforcing `bytes` (0 turns enforcement off).
pub fn arm(bytes: usize) {
    ALL.arm(bytes);
}

/// Reads `JAIC_MEMORY_LIMIT` (bytes; a `K`, `M` or `G` suffix scales it) and arms the limit it
/// names; `0` turns every limit off. Unset, only the program's own `malloc` family is capped, at
/// the machine's physical memory. A malformed value is an error message for the caller to print.
pub fn arm_from_env() -> Result<(), String> {
    let Some(value) = jacket_config::env::MEMORY_LIMIT.os() else {
        PROGRAM.arm(sys::physical_memory());
        return Ok(());
    };
    let text = value.to_string_lossy();
    let bytes = parse_size(&text).ok_or_else(|| {
        format!(
            "{}={text:?} is not a byte count (e.g. 3221225472 or 3G)",
            jacket_config::env::MEMORY_LIMIT.name
        )
    })?;

    arm(bytes);
    Ok(())
}

/// `1234`, `512K`, `64M` or `3G` (binary multiples) in bytes.
pub fn parse_size(text: &str) -> Option<usize> {
    let text = text.trim();
    let (digits, shift) = match text.as_bytes().last()?.to_ascii_uppercase() {
        b'K' => (&text[..text.len() - 1], 10),
        b'M' => (&text[..text.len() - 1], 20),
        b'G' => (&text[..text.len() - 1], 30),
        _ => (text, 0),
    };
    let n: usize = digits.trim().parse().ok()?;

    n.checked_mul(1usize << shift)
}

/// The armed limit in bytes, if any.
pub fn limit() -> Option<usize> {
    match ALL.limit() {
        0 => None,
        n => Some(n),
    }
}

/// Bytes counted as live right now (0 while unarmed).
pub fn live() -> usize {
    ALL.live()
}

/// Counts `size` new bytes, stopping the process if that crosses the limit.
#[inline]
fn charge(size: usize) {
    if let Some(limit) = ALL.charge(size)
        && !TRIPPED.swap(true, Relaxed)
    {
        exceeded(limit, false);
    }
}

#[inline]
fn refund(size: usize) {
    ALL.refund(size);
}

/// Counts `size` bytes of pages mapped outside the allocator, like an allocation of that size:
/// it stops the process if that crosses the limit.
pub(crate) fn charge_mapping(size: usize) {
    tally_request(size);
    charge(size);
}

/// Gives back what `charge_mapping(size)` counted.
pub(crate) fn refund_mapping(size: usize) {
    refund(size);
}

/// A line of text formatted without allocating, at most 256 bytes (longer text is cut).
struct Line {
    bytes: [u8; 256],
    len: usize,
}

impl std::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let room = self.bytes.len() - self.len;
        let n = s.len().min(room);

        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// The report of an overrun of `limit` bytes; `physical` when the limit is the machine's memory.
/// Formatted without allocating, since the allocator is what is reporting.
fn overrun_message(limit: usize, physical: bool) -> Line {
    use std::fmt::Write;

    let mut line = Line {
        bytes: [0; 256],
        len: 0,
    };
    let _ = if limit.is_multiple_of(1 << 20) {
        writeln!(
            line,
            "error[memory-limit]: memory limit of {} MiB exceeded",
            limit >> 20
        )
    } else {
        writeln!(
            line,
            "error[memory-limit]: memory limit of {limit} bytes exceeded"
        )
    };

    if physical {
        let _ = writeln!(
            line,
            "note: the program asked for more memory than this machine has; JAIC_MEMORY_LIMIT sets another limit"
        );
    }

    line
}

/// Reports the overrun and exits. Nothing here allocates: the message is formatted into a
/// stack buffer and written straight to descriptor 2, and the exit skips `atexit` handlers,
/// which could wait on a lock another thread holds mid-allocation.
#[cold]
fn exceeded(limit: usize, physical: bool) -> ! {
    let line = overrun_message(limit, physical);

    crate::progress::release_now();
    sys::write_stderr(&line.bytes[..line.len]);
    sys::exit_now(EXIT_CODE as i32)
}

/// `A` with live-byte accounting; install it with `#[global_allocator]`.
pub struct CountingAllocator<A: GlobalAlloc = System>(pub A);

// SAFETY: every method forwards the caller's arguments to the inner allocator unchanged, after
// only updating atomic counters, so the inner allocator's guarantees carry over; none of this
// code allocates.
unsafe impl<A: GlobalAlloc> GlobalAlloc for CountingAllocator<A> {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        tally_request(layout.size());
        charge(layout.size());
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract for `layout`.
        let ptr = unsafe { self.0.alloc(layout) };

        if crate::alloc_profile::enabled() {
            crate::alloc_profile::on_alloc(ptr, layout.size());
        }

        ptr
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        tally_request(layout.size());
        charge(layout.size());
        // SAFETY: the caller upholds `GlobalAlloc::alloc_zeroed`'s contract for `layout`.
        let ptr = unsafe { self.0.alloc_zeroed(layout) };

        if crate::alloc_profile::enabled() {
            crate::alloc_profile::on_alloc(ptr, layout.size());
        }

        ptr
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        refund(layout.size());

        if crate::alloc_profile::enabled() {
            crate::alloc_profile::on_free(ptr, layout.size());
        }

        // SAFETY: the caller upholds `GlobalAlloc::dealloc`'s contract: `ptr` came from this
        // allocator with `layout`.
        unsafe { self.0.dealloc(ptr, layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            tally_request(new_size - layout.size());
            charge(new_size - layout.size());
        } else {
            refund(layout.size() - new_size);
        }

        // SAFETY: the caller upholds `GlobalAlloc::realloc`'s contract for `ptr`, `layout` and
        // `new_size`.
        let new = unsafe { self.0.realloc(ptr, layout, new_size) };

        if crate::alloc_profile::enabled() {
            crate::alloc_profile::on_realloc(ptr, layout.size(), new, new_size);
        }

        new
    }
}

/// The address of a replacement for the C allocator function `symbol`. It records each block
/// ([`heap_block`]), and while the limit is armed counts it, so that a program's `malloc` (the
/// default Jai allocator) is counted too. The replacements return real libc blocks, so C code
/// may still free them, and libc blocks they did not hand out are freed normally.
pub fn foreign_override(symbol: &str) -> Option<u64> {
    sys::foreign_override(symbol)
}

/// The start and requested size of the recorded block that holds `address`, one past its last
/// byte included. A block that C code allocated by itself is not recorded.
pub fn heap_block(address: u64) -> Option<(u64, u64)> {
    sys::heap_block(address)
}

/// The counting replacements for the C allocator functions every platform has. The platform
/// module supplies the real functions and the size of a block.
#[cfg(any(unix, windows))]
mod counted {
    use std::collections::BTreeMap;
    use std::ffi::c_void;
    use std::hash::BuildHasherDefault;
    use std::sync::atomic::Ordering::Relaxed;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use jaic_syntax::fxhash::HashMap;

    use super::sys::{block_size, calloc, free, realloc};
    use super::{ALL, PROGRAM, TRIPPED, exceeded};

    /// The blocks the replacements have handed out and not taken back, by address: the size asked
    /// for. A compile-time value's pointer into one keeps the block it points into (`sema::freeze`).
    struct Blocks {
        /// Blocks handed out since the last [`heap_block`]. Most are freed before the next one asks,
        /// and hashing costs less than keeping an order.
        new: HashMap<usize, usize>,
        /// The older blocks, in address order so that an address inside one finds it.
        ordered: BTreeMap<usize, usize>,
    }

    impl Blocks {
        fn record(&mut self, address: usize, size: usize) {
            self.new.insert(address, size);
        }

        fn forget(&mut self, address: usize) -> Option<usize> {
            self.new
                .remove(&address)
                .or_else(|| self.ordered.remove(&address))
        }

        fn holding(&mut self, address: usize) -> Option<(usize, usize)> {
            self.ordered.extend(self.new.drain());

            let (&start, &size) = self.ordered.range(..=address).next_back()?;

            (address - start <= size).then_some((start, size))
        }
    }

    static BLOCKS: Mutex<Blocks> = Mutex::new(Blocks {
        new: HashMap::with_hasher(BuildHasherDefault::new()),
        ordered: BTreeMap::new(),
    });

    fn blocks() -> MutexGuard<'static, Blocks> {
        BLOCKS.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// See [`super::heap_block`].
    pub(super) fn heap_block(address: u64) -> Option<(u64, u64)> {
        let (start, size) = blocks().holding(address as usize)?;

        Some((start as u64, size as u64))
    }

    /// Counts `size` bytes the program's `malloc` family hands out: against `JAIC_MEMORY_LIMIT` when
    /// it is set, else against [`PROGRAM`].
    #[inline]
    pub(super) fn charge(size: usize) {
        if ALL.limit() != 0 {
            return super::charge(size);
        }

        if let Some(limit) = PROGRAM.charge(size)
            && !TRIPPED.swap(true, Relaxed)
        {
            exceeded(limit, true);
        }
    }

    #[inline]
    pub(super) fn refund(size: usize) {
        if ALL.limit() != 0 {
            super::refund(size);
        } else {
            PROGRAM.refund(size);
        }
    }

    /// Whether a limit counts the blocks.
    fn armed() -> bool {
        ALL.limit() != 0 || PROGRAM.limit() != 0
    }

    pub(super) fn record(p: *mut c_void, size: usize) {
        if !p.is_null() {
            blocks().record(p as usize, size);
        }
    }

    fn forget(p: *mut c_void) -> Option<usize> {
        if p.is_null() {
            return None;
        }

        blocks().forget(p as usize)
    }

    extern "C" fn counted_malloc(size: usize) -> *mut c_void {
        charge(size);

        // Zeroed, as the bytes past what is written are too where a whole block is copied into
        // a program (`sema::freeze`): the output must not depend on what the heap held.
        // SAFETY: `calloc` accepts any size.
        let p = unsafe { calloc(1, size) };

        settle(size, p);
        record(p, size);
        p
    }

    extern "C" fn counted_calloc(count: usize, size: usize) -> *mut c_void {
        let Some(total) = count.checked_mul(size) else {
            return std::ptr::null_mut();
        };

        charge(total);

        // SAFETY: `calloc` accepts any counts; the product was checked not to overflow.
        let p = unsafe { calloc(count, size) };

        settle(total, p);
        record(p, total);
        p
    }

    extern "C" fn counted_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
        let old = if armed() {
            block_size(ptr)
        } else {
            0
        };
        // Forgotten before libc can hand the address to another thread.
        let recorded = forget(ptr);

        charge(size);

        // SAFETY: the caller of this `realloc` replacement passes null or a live libc block.
        let p = unsafe { realloc(ptr, size) };

        if p.is_null() {
            refund(size);

            // A failed resize leaves the block; `realloc(p, 0)` freed it.
            if let Some(recorded) = recorded
                && size != 0
            {
                record(ptr, recorded);
            }
        } else {
            settle(size, p);
            refund(old);

            if let Some(recorded) = recorded
                && size > recorded
            {
                // SAFETY: the block at `p` is `size` bytes, so the range past `recorded` is in it.
                unsafe { p.cast::<u8>().add(recorded).write_bytes(0, size - recorded) };
            }

            record(p, size);
        }

        p
    }

    extern "C" fn counted_free(ptr: *mut c_void) {
        if armed() {
            refund(block_size(ptr));
        }

        forget(ptr);

        // SAFETY: the caller of this `free` replacement passes null or a live libc block.
        unsafe { free(ptr) }
    }

    /// Replaces the requested size charged up front (checked before the block exists) by the
    /// size libc actually reserved, or refunds it when the allocation failed.
    pub(super) fn settle(requested: usize, p: *mut c_void) {
        if !armed() {
            return;
        }

        if p.is_null() {
            refund(requested);
            return;
        }

        let actual = block_size(p);

        if actual > requested {
            charge(actual - requested);
        } else {
            refund(requested - actual);
        }
    }

    pub(super) fn foreign_override(symbol: &str) -> Option<u64> {
        let f = match symbol {
            "malloc" => counted_malloc as *const () as usize,
            "calloc" => counted_calloc as *const () as usize,
            "realloc" => counted_realloc as *const () as usize,
            "free" => counted_free as *const () as usize,
            _ => return None,
        };
        Some(f as u64)
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::c_void;

    pub(super) use super::counted::heap_block;
    use super::counted::{charge, record, settle};

    unsafe extern "C" {
        pub(super) fn calloc(count: usize, size: usize) -> *mut c_void;
        pub(super) fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
        pub(super) fn free(ptr: *mut c_void);
        fn posix_memalign(out: *mut *mut c_void, align: usize, size: usize) -> i32;
        fn write(fd: i32, buf: *const c_void, len: usize) -> isize;
        fn _exit(status: i32) -> !;

        #[cfg(target_vendor = "apple")]
        fn malloc_size(ptr: *const c_void) -> usize;

        #[cfg(target_vendor = "apple")]
        fn sysctlbyname(
            name: *const std::ffi::c_char,
            old: *mut c_void,
            old_len: *mut usize,
            new: *mut c_void,
            new_len: usize,
        ) -> i32;

        #[cfg(target_os = "linux")]
        fn sysconf(name: i32) -> std::ffi::c_long;

        #[cfg(not(target_vendor = "apple"))]
        fn malloc_usable_size(ptr: *mut c_void) -> usize;
    }

    pub(super) fn write_stderr(bytes: &[u8]) {
        // SAFETY: `bytes` is a live buffer of `bytes.len()` readable bytes; descriptor 2 is
        // stderr (a failed write is ignored).
        unsafe { write(2, bytes.as_ptr().cast(), bytes.len()) };
    }

    /// Bytes of physical memory, or 0 when the system does not say.
    pub(super) fn physical_memory() -> usize {
        #[cfg(target_vendor = "apple")]
        {
            let mut bytes: u64 = 0;
            let mut len = size_of::<u64>();

            // SAFETY: `hw.memsize` is a NUL-terminated name; `bytes` and `len` describe a
            // writable `u64`, which is the type the kernel stores for it.
            let status = unsafe {
                sysctlbyname(
                    c"hw.memsize".as_ptr(),
                    (&raw mut bytes).cast(),
                    &raw mut len,
                    std::ptr::null_mut(),
                    0,
                )
            };

            if status == 0 {
                bytes as usize
            } else {
                0
            }
        }

        #[cfg(target_os = "linux")]
        {
            // `_SC_PHYS_PAGES` and `_SC_PAGESIZE` in glibc and musl.
            const PHYS_PAGES: i32 = 85;
            const PAGE_SIZE: i32 = 30;

            // SAFETY: `sysconf` takes any name and returns -1 for one it does not know.
            let (pages, page) = unsafe { (sysconf(PHYS_PAGES), sysconf(PAGE_SIZE)) };

            if pages > 0 && page > 0 {
                (pages as usize).saturating_mul(page as usize)
            } else {
                0
            }
        }

        // Other systems leave the program's memory uncapped.
        #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
        {
            0
        }
    }

    pub(super) fn exit_now(code: i32) -> ! {
        // SAFETY: `_exit` takes any status and does not return.
        unsafe { _exit(code) }
    }

    /// Bytes libc reserved for `ptr`: what the counting wrappers charge and refund, so both
    /// sides agree whatever rounding the allocator applies.
    pub(super) fn block_size(ptr: *mut c_void) -> usize {
        if ptr.is_null() {
            return 0;
        }

        // SAFETY: `ptr` is non-null and was returned by libc's allocator (the counted wrappers
        // and the program's own `malloc` family calls are the only sources).
        #[cfg(target_vendor = "apple")]
        unsafe {
            malloc_size(ptr)
        }
        // SAFETY: as above.
        #[cfg(not(target_vendor = "apple"))]
        unsafe {
            malloc_usable_size(ptr)
        }
    }

    extern "C" fn counted_posix_memalign(out: *mut *mut c_void, align: usize, size: usize) -> i32 {
        charge(size);

        // SAFETY: the caller passes a writable `out`; `posix_memalign` validates `align`.
        let status = unsafe { posix_memalign(out, align, size) };

        let block = if status == 0 {
            // SAFETY: on success `posix_memalign` stored the block's address through `out`.
            unsafe { *out }
        } else {
            std::ptr::null_mut()
        };

        if !block.is_null() {
            // SAFETY: the block is `size` bytes.
            unsafe { block.cast::<u8>().write_bytes(0, size) };
        }

        settle(size, block);
        record(block, size);
        status
    }

    extern "C" fn counted_aligned_alloc(align: usize, size: usize) -> *mut c_void {
        let mut p = std::ptr::null_mut();

        match counted_posix_memalign(&raw mut p, align.max(size_of::<usize>()), size) {
            0 => p,
            _ => std::ptr::null_mut(),
        }
    }

    pub(super) fn foreign_override(symbol: &str) -> Option<u64> {
        let f = match symbol {
            "posix_memalign" => counted_posix_memalign as *const () as usize,
            "aligned_alloc" => counted_aligned_alloc as *const () as usize,
            _ => return super::counted::foreign_override(symbol),
        };
        Some(f as u64)
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::io::Write;

    pub(super) use super::counted::heap_block;

    unsafe extern "C" {
        pub(super) fn calloc(count: usize, size: usize) -> *mut c_void;
        pub(super) fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
        pub(super) fn free(ptr: *mut c_void);
        fn _msize(ptr: *mut c_void) -> usize;
    }

    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub(super) fn write_stderr(bytes: &[u8]) {
        let _ = std::io::stderr().write_all(bytes);
    }

    pub(super) fn exit_now(code: i32) -> ! {
        std::process::exit(code)
    }

    /// Bytes of physical memory, or 0 when the system does not say.
    pub(super) fn physical_memory() -> usize {
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            dwMemoryLoad: 0,
            ullTotalPhys: 0,
            ullAvailPhys: 0,
            ullTotalPageFile: 0,
            ullAvailPageFile: 0,
            ullTotalVirtual: 0,
            ullAvailVirtual: 0,
            ullAvailExtendedVirtual: 0,
        };

        // SAFETY: `status` is a writable `MEMORYSTATUSEX` whose `length` is set, as the call needs.
        if unsafe { GlobalMemoryStatusEx(&raw mut status) } == 0 {
            0
        } else {
            status.ullTotalPhys as usize
        }
    }

    /// Bytes the C runtime reserved for `ptr`: what the counting wrappers charge and refund.
    pub(super) fn block_size(ptr: *mut c_void) -> usize {
        if ptr.is_null() {
            return 0;
        }

        // SAFETY: `ptr` is non-null and came from the C runtime's allocator (the counted wrappers
        // and the program's own `malloc` family calls are the only sources).
        unsafe { _msize(ptr) }
    }

    /// The program's `malloc` family is counted; other allocators (`HeapAlloc`,
    /// `_aligned_malloc`) are not.
    pub(super) fn foreign_override(symbol: &str) -> Option<u64> {
        super::counted::foreign_override(symbol)
    }
}

#[cfg(not(any(unix, windows)))]
mod sys {
    pub(super) fn write_stderr(bytes: &[u8]) {
        use std::io::Write;
        let _ = std::io::stderr().write_all(bytes);
    }

    pub(super) fn exit_now(code: i32) -> ! {
        std::process::exit(code)
    }

    /// Not needed: nothing is counted without the wrappers.
    pub(super) fn physical_memory() -> usize {
        0
    }

    /// No block is recorded without the wrappers.
    pub(super) fn heap_block(_address: u64) -> Option<(u64, u64)> {
        None
    }

    /// Nothing replaces an allocator here.
    pub(super) fn foreign_override(_symbol: &str) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Budget, overrun_message, parse_size};

    #[test]
    fn a_budget_reports_the_charge_that_crosses_its_limit() {
        let budget = Budget::new();

        assert_eq!(budget.charge(1 << 30), None, "unarmed, nothing counts");
        budget.arm(100);
        assert_eq!(budget.charge(60), None);
        assert_eq!(budget.charge(40), None, "reaching the limit is allowed");
        assert_eq!(budget.charge(1), Some(100));
        budget.refund(51);
        assert_eq!(budget.live(), 50);
        assert_eq!(budget.charge(50), None);
        budget.arm(0);
        budget.refund(1000);
        assert_eq!(budget.live(), 0, "disarmed, nothing counts");
    }

    #[test]
    fn the_overrun_message_names_the_limit() {
        let text = |limit, physical| {
            let line = overrun_message(limit, physical);

            String::from_utf8(line.bytes[..line.len].to_vec()).unwrap()
        };

        assert_eq!(
            text(64 << 20, false),
            "error[memory-limit]: memory limit of 64 MiB exceeded\n"
        );
        assert_eq!(
            text(1000, false),
            "error[memory-limit]: memory limit of 1000 bytes exceeded\n"
        );
        assert!(text(1 << 30, true).contains("\nnote: the program asked for more memory"));
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1234"), Some(1234));
        assert_eq!(parse_size("64M"), Some(64 << 20));
        assert_eq!(parse_size("3g"), Some(3 << 30));
        assert_eq!(parse_size("2 K"), Some(2048));
        assert_eq!(parse_size("lots"), None);
        assert_eq!(parse_size(""), None);
    }
}
