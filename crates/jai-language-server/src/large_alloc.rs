//! A global allocator for the `jailsp` executable that hands large blocks straight back to the
//! operating system when they are freed.
//!
//! The server allocates and frees blocks of megabytes all the time: the syntax tree of an open
//! file while its symbols are built, the token list for a semantic-tokens answer, the response
//! text. The system allocators keep such blocks cached after `free` (macOS keeps hundreds of MiB
//! of them; glibc keeps them until the next trim), so the resident set after a minute of editing
//! a large file was several times the live data. Blocks of `LARGE` bytes or more come from
//! `mmap` and go back with `munmap`; everything else is the system allocator's.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::mpsc::{SyncSender, sync_channel};

use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous, munmap};

/// Blocks at least this big are mapped directly.
const LARGE: usize = 128 * 1024;

/// The mapping granule used to round lengths (the real page size divides it on every target).
const GRANULE: usize = 16 * 1024;

/// The global allocator described above: blocks of 128 KiB or more are mapped and unmapped
/// directly, all others go to [`System`].
pub struct LargeBlocksToOs;

// The C allocators' own trimming calls, which no system-call crate wraps.
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
unsafe extern "C" {
    fn malloc_trim(pad: usize) -> i32;
}

/// Give the system allocator's free pages back to the operating system, on a thread of its own.
///
/// A compile frees tens of thousands of small blocks (syntax trees that were consumed,
/// metaprogram state, the compile it replaced), and the system allocator keeps their pages
/// resident for reuse: after a Focus compile the resident set was nearly twice the live data.
/// Blocks of `LARGE` bytes and up already go back on `free`; this covers the rest. It walks the
/// allocator's free lists, which took up to 190 ms after a large compile, so the editor's thread
/// only asks for it: a call while a walk is already asked for is covered by that walk.
pub fn release_free_memory() {
    static TRIMMER: OnceLock<Option<SyncSender<()>>> = OnceLock::new();

    let trimmer = TRIMMER.get_or_init(|| {
        let (ask, asked) = sync_channel(1);

        std::thread::Builder::new()
            .name("jailsp-trim".into())
            .spawn(move || {
                jaic::priority::lower();

                for () in asked {
                    trim();
                }
            })
            .ok()
            .map(|_| ask)
    });

    match trimmer {
        Some(ask) => {
            let _ = ask.try_send(());
        }
        None => trim(),
    }
}

fn trim() {
    // SAFETY: a null zone means every zone, and the call only returns free pages to the system.
    #[cfg(target_os = "macos")]
    unsafe {
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
    // SAFETY: `malloc_trim` only returns free pages to the system.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        malloc_trim(0);
    }
}

fn mapped(size: usize, align: usize) -> bool {
    size >= LARGE && align <= GRANULE
}

fn length(size: usize) -> usize {
    size.div_ceil(GRANULE) * GRANULE
}

// SAFETY: a block is either the system allocator's or a mapping of `length(size)` bytes, and
// `mapped` depends only on the size and alignment, which `dealloc` and `realloc` receive
// unchanged, so each block is returned to the allocator it came from. Mappings are page aligned,
// which covers every alignment up to `GRANULE`.
unsafe impl GlobalAlloc for LargeBlocksToOs {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !mapped(layout.size(), layout.align()) {
            // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract for `layout`.
            return unsafe { System.alloc(layout) };
        }

        // Fresh anonymous pages are zero, so this also serves `alloc_zeroed`.
        // SAFETY: an anonymous private mapping at a kernel-chosen address touches no existing
        // memory; the length is non-zero because `mapped` implies `size >= LARGE`.
        let at = unsafe {
            mmap_anonymous(
                std::ptr::null_mut(),
                length(layout.size()),
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE,
            )
        };

        at.map_or(std::ptr::null_mut(), <*mut c_void>::cast)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if mapped(layout.size(), layout.align()) {
            // SAFETY: the caller upholds `GlobalAlloc::alloc_zeroed`'s contract, which is
            // `alloc`'s, and fresh mappings are zero.
            unsafe { self.alloc(layout) }
        } else {
            // SAFETY: the caller upholds `GlobalAlloc::alloc_zeroed`'s contract for `layout`.
            unsafe { System.alloc_zeroed(layout) }
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if mapped(layout.size(), layout.align()) {
            // SAFETY: `ptr` is the start of the mapping `alloc` made for this `layout`, which
            // has the same `length`.
            let _ = unsafe { munmap(ptr.cast(), length(layout.size())) };
        } else {
            // SAFETY: `ptr` came from `System` with this `layout`, as `mapped` is false for it.
            unsafe { System.dealloc(ptr, layout) };
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let from = mapped(layout.size(), layout.align());
        let to = mapped(new_size, layout.align());

        if !from && !to {
            // SAFETY: the caller upholds `GlobalAlloc::realloc`'s contract, and `ptr` came from
            // `System` because `mapped` is false for `layout`.
            return unsafe { System.realloc(ptr, layout, new_size) };
        }

        if from && to && length(layout.size()) == length(new_size) {
            return ptr;
        }

        // SAFETY: `GlobalAlloc::realloc`'s contract makes `new_size`, rounded up to the unchanged
        // alignment, fit in `isize`, and the alignment is a power of two from `layout`.
        let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        // SAFETY: `new_layout` has the caller-validated size and alignment.
        let fresh = unsafe { self.alloc(new_layout) };

        if !fresh.is_null() {
            // SAFETY: both blocks are valid for the smaller of the two sizes and cannot overlap
            // (`fresh` is new).
            unsafe { std::ptr::copy_nonoverlapping(ptr, fresh, layout.size().min(new_size)) };
            // SAFETY: `ptr` is the caller's old block with `layout`, released once.
            unsafe { self.dealloc(ptr, layout) };
        }

        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_keep_their_contents_across_the_size_classes() {
        let a = LargeBlocksToOs;
        let sizes = [64, LARGE - 1, LARGE, 3 * LARGE + 5, 64, LARGE * 8];
        let mut layout = Layout::from_size_align(sizes[0], 8).unwrap();
        // SAFETY: the layout has a non-zero size.
        let mut at = unsafe { a.alloc(layout) };

        assert!(!at.is_null());

        for (round, &size) in sizes.iter().enumerate() {
            let fill = (round + 1) as u8;

            if round > 0 {
                // The bytes both sizes have must survive the move.
                let keep = layout.size().min(size);

                // SAFETY: `at` was allocated through `a` with `layout`; `size` is non-zero.
                at = unsafe { a.realloc(at, layout, size) };
                assert!(!at.is_null());
                layout = Layout::from_size_align(size, 8).unwrap();
                // SAFETY: the block holds `size` bytes, `keep` of them written before the move.
                let kept = unsafe { std::slice::from_raw_parts(at, keep) };

                assert!(kept.iter().all(|&b| b == round as u8));
            }

            // SAFETY: the block holds `size` writable bytes.
            unsafe { std::ptr::write_bytes(at, fill, size) };
        }

        // SAFETY: `at` was last allocated through `a` with `layout`.
        unsafe { a.dealloc(at, layout) };
        // Large blocks arrive zeroed and page aligned enough for big alignments.
        let layout = Layout::from_size_align(LARGE * 2, 4096).unwrap();
        // SAFETY: the layout has a non-zero size.
        let zeroed = unsafe { a.alloc_zeroed(layout) };

        assert_eq!(zeroed as usize % 4096, 0);
        // SAFETY: the block holds `layout.size()` initialized (zeroed) bytes.
        let bytes = unsafe { std::slice::from_raw_parts(zeroed, layout.size()) };

        assert!(bytes.iter().all(|&b| b == 0));
        // SAFETY: `zeroed` was allocated through `a` with `layout`.
        unsafe { a.dealloc(zeroed, layout) };
    }
}
