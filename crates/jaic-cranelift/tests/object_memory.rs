//! Writing an ELF object does not buffer the whole file: the bytes go to the file as the writer
//! lays them out, so the peak is the object being built, not that and a copy of it.
//!
//! Its own test binary: the global allocator tracks the peak of the live bytes.
#![allow(unsafe_code)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::TempDir;

struct Tracking;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

impl Tracking {
    fn grow(by: usize) {
        let now = LIVE.fetch_add(by, Relaxed) + by;

        PEAK.fetch_max(now, Relaxed);
    }
}

// SAFETY: every call goes to `System` unchanged; only the sizes are counted.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::grow(layout.size());
        // SAFETY: the caller's contract is `System`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::grow(layout.size());
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= layout.size() {
            Self::grow(new_size - layout.size());
        } else {
            LIVE.fetch_sub(layout.size() - new_size, Relaxed);
        }

        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Tracking = Tracking;

const MIB: usize = 1 << 20;

/// The most live bytes writing an object for `target` holds beyond what the program already
/// held, and the size of the object file. The object has 4 MiB of string data.
fn write_peak(target: &str, debug_info: bool) -> (usize, usize) {
    // 64 strings of 64 KiB: the object holds 4 MiB of data, and no single global is big enough
    // for copying it to stand out.
    let mut source = String::new();
    let mut uses = String::new();

    for i in 0..64 {
        let text = format!("{i:02}").repeat(32 * 1024);

        source += &format!("S{i} :: \"{text}\";\n");
        uses += &format!("kept[{i}] = S{i}.data; ");
    }

    source += &format!("kept: [64] *u8;\nmain :: () {{ {uses}}}\n");
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    fs.insert("/app/main.jai", source.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    drop(source);

    let dir = TempDir::new("cranelift-object-memory");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some(target.parse().unwrap()),
        debug_info,
        ..Default::default()
    };
    let before = LIVE.load(Relaxed);

    PEAK.store(before, Relaxed);
    jaic_cranelift::emit_objects(&mut c.out.program, &options, &path).unwrap();

    let peak = PEAK.load(Relaxed) - before;
    let written = std::fs::metadata(&path).unwrap().len() as usize;

    assert!(written > 4 * MIB, "the object is {written} bytes");
    (peak, written)
}

#[test]
fn an_elf_object_is_not_built_in_memory_a_second_time() {
    let (peak, written) = write_peak("x86_64-unknown-linux-gnu", false);

    // The strings are in the object's section, whose buffer has grown to twice their size. The
    // whole file in memory as well would add the object's size again.
    assert!(
        peak < written * 5 / 2,
        "writing a {written} byte object held {peak} bytes at once"
    );
}

/// A Mach-O object with debug information is written to the file like an ELF one and its debug
/// sections patched there, so the peak is again the object being built, not that and the file.
#[test]
fn a_macho_object_is_not_built_in_memory_a_second_time() {
    let (peak, written) = write_peak("x86_64-apple-darwin", true);

    assert!(
        peak < written * 5 / 2,
        "writing a {written} byte object held {peak} bytes at once"
    );
}
