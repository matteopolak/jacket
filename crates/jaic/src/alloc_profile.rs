//! A sampling heap profile for `-dev_alloc_stats`: which call stacks own the live bytes at the
//! process's peak.
//!
//! [`CountingAllocator`](crate::memory_limit::CountingAllocator) calls [`on_alloc`], [`on_free`]
//! and [`on_realloc`] while profiling is on. About one allocation per [`INTERVAL`] requested
//! bytes is sampled: its call stack (walked through frame pointers, so build with
//! `RUSTFLAGS=-Cforce-frame-pointers=yes`) is stored with the block until the block is freed.
//! Whenever the live total reaches a new high (by [`STEP`]) the sampled blocks are summed per
//! stack, so [`report`] can print the stacks that held the most when memory peaked.
//! `tools/dev/alloc_peak.py` resolves and groups them.
//!
//! A sampled block of `n` bytes stands for `max(n, INTERVAL)` bytes: blocks under the interval
//! are sampled with probability `n / INTERVAL`.
#![allow(unsafe_code)]

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::Relaxed};

use crate::fxhash::HashMap;

/// Requested bytes between samples.
const INTERVAL: isize = 16 << 10;

/// How far the live total must pass its previous high before the table is summed again.
const STEP: isize = 4 << 20;

/// The most frames kept per stack.
const DEPTH: usize = 40;

/// Words of the filter that tells a freed block may have been sampled without taking the lock.
const FILTER_WORDS: usize = 1 << 17;

static ON: AtomicBool = AtomicBool::new(false);
static FILTER: [AtomicU64; FILTER_WORDS] = [const { AtomicU64::new(0) }; FILTER_WORDS];
static LIVE: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static COUNTDOWN: Cell<isize> = const { Cell::new(INTERVAL) };
    /// Set while this thread is inside the profiler, whose own tables allocate.
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// This thread's stack, found when it first samples.
    static STACK: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

struct Sampled {
    size: usize,
    stack: u32,
}

#[derive(Default)]
struct State {
    blocks: HashMap<usize, Sampled>,
    stacks: Vec<Vec<usize>>,
    ids: HashMap<Vec<usize>, u32>,
    peaks: Vec<Peak>,
    phase: &'static str,
}

/// The sampled bytes per stack when the live total last reached a new high within a phase.
struct Peak {
    live: isize,
    phase: &'static str,
    rows: Vec<(u32, usize)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    let mut guard = STATE.lock().unwrap();

    guard.get_or_insert_with(State::default);
    guard
}

/// Starts sampling.
pub fn enable() {
    ON.store(true, Relaxed);
}

/// Names the phase the next peak is attributed to; the phase it replaces.
pub fn set_phase(name: &'static str) -> &'static str {
    if !ON.load(Relaxed) {
        return "";
    }

    BUSY.with(|b| b.set(true));

    let previous = std::mem::replace(&mut state().as_mut().unwrap().phase, name);

    BUSY.with(|b| b.set(false));
    previous
}

/// Bytes the allocator holds live right now.
pub fn live() -> usize {
    LIVE.load(Relaxed).max(0) as usize
}

/// The process's resident set, its peak and the anonymous and file-backed parts of the resident
/// set, in KiB (`/proc/self/status`; zeros elsewhere).
pub fn resident_kib() -> [usize; 4] {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|v| {
                v.trim_start_matches(':')
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            })
            .unwrap_or(0)
    };

    [
        field("VmRSS"),
        field("VmHWM"),
        field("RssAnon"),
        field("RssFile"),
    ]
}

/// Whether sampling is on.
#[inline]
pub fn enabled() -> bool {
    ON.load(Relaxed)
}

fn slot(ptr: usize) -> (usize, u64) {
    let h = ((ptr as u64) >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20;

    (((h / 64) as usize) % FILTER_WORDS, 1 << (h % 64))
}

#[inline(never)]
fn stack_now() -> ([usize; DEPTH], usize) {
    let mut out = [0usize; DEPTH];
    let mut n = 0;
    let mut fp = frame_pointer();
    let (low, high) = STACK.with(|s| {
        if s.get() == (0, 0) {
            s.set(stack_bounds());
        }

        s.get()
    });

    // Without frame pointers the register holds anything, so a value is read only when it lies
    // on this thread's stack, above the one before.
    while n < DEPTH && fp.is_multiple_of(8) && fp >= low && fp.saturating_add(16) <= high {
        // SAFETY: `fp` and the 16 bytes after it are on this thread's stack, which is mapped.
        let (next, ret) = unsafe { (*(fp as *const usize), *((fp + 8) as *const usize)) };

        if ret == 0 {
            break;
        }

        out[n] = ret;
        n += 1;

        if next <= fp {
            break;
        }

        fp = next;
    }

    (out, n)
}

/// The lowest and highest address of this thread's stack, or `(0, 1)` when the system does not
/// say (no frame is read then).
#[cfg(target_os = "linux")]
fn stack_bounds() -> (usize, usize) {
    use std::ffi::c_void;

    unsafe extern "C" {
        fn pthread_self() -> usize;
        fn pthread_getattr_np(thread: usize, attr: *mut c_void) -> i32;

        fn pthread_attr_getstack(
            attr: *const c_void,
            addr: *mut *mut c_void,
            size: *mut usize,
        ) -> i32;

        fn pthread_attr_destroy(attr: *mut c_void) -> i32;
    }

    // `pthread_attr_t` is 56 bytes on 64-bit Linux; the buffer leaves room.
    let mut attr = [0u64; 16];
    let (mut addr, mut size) = (std::ptr::null_mut(), 0usize);

    // SAFETY: `attr` is large enough for a `pthread_attr_t`, is initialised by
    // `pthread_getattr_np` before it is read, and is destroyed once.
    unsafe {
        let attr = attr.as_mut_ptr().cast::<c_void>();

        if pthread_getattr_np(pthread_self(), attr) != 0 {
            return (0, 1);
        }

        let found = pthread_attr_getstack(attr, &raw mut addr, &raw mut size);

        pthread_attr_destroy(attr);

        if found != 0 {
            return (0, 1);
        }
    }

    (addr as usize, addr as usize + size)
}

#[cfg(target_vendor = "apple")]
fn stack_bounds() -> (usize, usize) {
    use std::ffi::c_void;

    unsafe extern "C" {
        fn pthread_self() -> *mut c_void;
        fn pthread_get_stackaddr_np(thread: *mut c_void) -> *mut c_void;
        fn pthread_get_stacksize_np(thread: *mut c_void) -> usize;
    }

    // SAFETY: both calls only read the calling thread's own attributes.
    let (top, size) = unsafe {
        let me = pthread_self();

        (
            pthread_get_stackaddr_np(me) as usize,
            pthread_get_stacksize_np(me),
        )
    };

    (top.saturating_sub(size), top)
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
fn stack_bounds() -> (usize, usize) {
    (0, 1)
}

#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn frame_pointer() -> usize {
    let fp: usize;

    // SAFETY: reads a register.
    unsafe {
        std::arch::asm!("mov {}, rbp", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    fp
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn frame_pointer() -> usize {
    let fp: usize;

    // SAFETY: reads a register.
    unsafe {
        std::arch::asm!("mov {}, x29", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    fp
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
#[inline(always)]
fn frame_pointer() -> usize {
    0
}

/// A block of `size` bytes was allocated at `ptr`.
#[inline]
pub(crate) fn on_alloc(ptr: *mut u8, size: usize) {
    LIVE.fetch_add(size as isize, Relaxed);
    sample(ptr as usize, size, size);
}

/// The block at `ptr` of `size` bytes was freed.
#[inline]
pub(crate) fn on_free(ptr: *mut u8, size: usize) {
    LIVE.fetch_sub(size as isize, Relaxed);
    forget(ptr as usize);
}

/// The block at `old` of `old_size` bytes became `new_size` bytes at `new`.
#[inline]
pub(crate) fn on_realloc(old: *mut u8, old_size: usize, new: *mut u8, new_size: usize) {
    LIVE.fetch_add(new_size as isize - old_size as isize, Relaxed);

    match forget(old as usize) {
        Some(stack) => insert(new as usize, new_size, Some(stack)),
        None => sample(new as usize, new_size, new_size.saturating_sub(old_size)),
    }
}

fn forget(ptr: usize) -> Option<u32> {
    let (word, bit) = slot(ptr);

    if FILTER[word].load(Relaxed) & bit == 0 || BUSY.with(Cell::get) {
        return None;
    }

    BUSY.with(|b| b.set(true));

    let stack = state()
        .as_mut()
        .unwrap()
        .blocks
        .remove(&ptr)
        .map(|s| s.stack);

    BUSY.with(|b| b.set(false));
    stack
}

fn sample(ptr: usize, size: usize, counted: usize) {
    if BUSY.with(Cell::get) {
        return;
    }

    let due = COUNTDOWN.with(|c| {
        let left = c.get() - counted as isize;

        if left > 0 {
            c.set(left);
            false
        } else {
            c.set(INTERVAL);
            true
        }
    });

    if due {
        insert(ptr, size, None);
    }
}

fn insert(ptr: usize, size: usize, stack: Option<u32>) {
    BUSY.with(|b| b.set(true));

    let (frames, n) = if stack.is_some() {
        ([0; DEPTH], 0)
    } else {
        stack_now()
    };
    let mut guard = state();
    let state = guard.as_mut().unwrap();
    let stack = stack.unwrap_or_else(|| {
        let key = frames[..n].to_vec();

        if let Some(&id) = state.ids.get(&key) {
            return id;
        }

        let id = state.stacks.len() as u32;

        state.stacks.push(key.clone());
        state.ids.insert(key, id);
        id
    });

    state.blocks.insert(
        ptr,
        Sampled {
            size,
            stack,
        },
    );

    let (word, bit) = slot(ptr);

    FILTER[word].fetch_or(bit, Relaxed);

    let live = LIVE.load(Relaxed);
    let phase = state.phase;
    let at = state.peaks.iter().position(|p| p.phase == phase);

    if at.is_none_or(|at| live > state.peaks[at].live + STEP) {
        let mut per: HashMap<u32, usize> = HashMap::default();

        for b in state.blocks.values() {
            *per.entry(b.stack).or_default() += b.size.max(INTERVAL as usize);
        }

        let peak = Peak {
            live,
            phase,
            rows: per.into_iter().collect(),
        };

        match at {
            Some(at) => state.peaks[at] = peak,
            None => state.peaks.push(peak),
        }
    }

    drop(guard);
    BUSY.with(|b| b.set(false));
}

/// The peak of each phase as text: a `jaic-peak:` line (live bytes, phase, load address and path of the
/// executable) and one `jaic-peak-stack: <bytes> <return addresses, innermost first>` line per
/// stack that held sampled bytes.
pub fn report() -> String {
    use std::fmt::Write;

    BUSY.with(|b| b.set(true));

    let guard = state();
    let state = guard.as_ref().unwrap();
    let mut out = String::new();

    for peak in &state.peaks {
        let exe = std::env::current_exe().unwrap_or_default();
        let exe = exe.to_string_lossy();
        let base = std::fs::read_to_string("/proc/self/maps")
            .ok()
            .and_then(|maps| {
                maps.lines()
                    .find(|l| l.ends_with(exe.as_ref()))
                    .and_then(|l| usize::from_str_radix(l.split('-').next()?, 16).ok())
            })
            .unwrap_or(0);
        let _ = writeln!(
            out,
            "jaic-peak: {} {} {base:x} {exe}",
            peak.live, peak.phase
        );
        let mut rows = peak.rows.clone();

        rows.sort_by_key(|&(_, bytes)| std::cmp::Reverse(bytes));

        for (id, bytes) in rows {
            let _ = write!(out, "jaic-peak-stack: {bytes}");

            for ip in &state.stacks[id as usize] {
                let _ = write!(out, " {ip:x}");
            }

            out.push('\n');
        }
    }

    out
}
