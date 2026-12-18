//! Once the object holds the code and the data, the program's function bodies and its globals are
//! freed: they are not held while the object is finished and the debug sections
//! are written, which is where a large build peaks.
//!
//! Its own test binary: the global allocator counts the live bytes.
#![allow(unsafe_code)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::TempDir;

struct Tracking;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grow(by: usize) {
    let now = LIVE.fetch_add(by, Relaxed) + by;

    PEAK.fetch_max(now, Relaxed);
}

// SAFETY: every call goes to `System` unchanged; only the sizes are counted.
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
        // SAFETY: the caller's contract is `System`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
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
            grow(new_size - layout.size());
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

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The counters cover the whole process, so the tests of this file run one at a time: a test
/// run beside another would count the other's allocations as its own.
fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn live() -> usize {
    LIVE.load(Relaxed)
}

#[test]
fn bodies_and_globals_are_freed_once_the_object_has_them() {
    let _alone = alone();

    // 32 strings of 64 KiB, and 200 procedures with a body each.
    let mut source =
        String::from("libc :: #system_library \"libc\";\nputs :: (s: *u8) -> s32 #foreign libc;\n");
    let mut uses = String::new();

    for i in 0..32 {
        let text = format!("{i:02}").repeat(32 * 1024);

        source += &format!("S{i} :: \"{text}\";\n");
        uses += &format!("kept[{i}] = S{i}.data; ");
    }

    for i in 0..200 {
        source += &format!(
            "f{i} :: (x: s64) -> s64 {{ y := x * {i}; if y > 9 {{ y += 1; }} return y + x; }}\n"
        );
        uses += &format!("total += f{i}({i}); ");
    }

    source += &format!("kept: [32] *u8;\ntotal: s64;\nmain :: () {{ puts(\"hi\".data); {uses}}}\n");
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

    let dir = TempDir::new("cranelift-released");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
        ..Default::default()
    };
    let libraries = jaic_native::used_libraries(&c.out.program).len();
    let init: usize = c.out.program.globals.iter().map(|g| g.init.len()).sum();
    let before = live();

    assert!(init > 2 * MIB, "the globals hold {init} bytes");
    assert!(libraries > 0, "the program uses a library");
    jaic_cranelift::emit_objects(&mut c.out.program, &options, &path).unwrap();

    let freed = before.saturating_sub(live());

    assert!(
        freed >= init,
        "the program held {before} bytes and {} after; its globals alone held {init}",
        live()
    );
    assert!(
        c.out
            .program
            .funcs
            .iter()
            .flatten()
            .all(|f| f.blocks.is_empty()),
        "a function kept its blocks"
    );
    assert!(c.out.program.globals.is_empty(), "the globals are kept");
    // What the linker reads is still known.
    assert_eq!(jaic_native::used_libraries(&c.out.program).len(), libraries);
}

/// A program of `count` procedures called from `main`, with a length that cycles from one step to 24:
/// the order of the calls is the order of the numbers.
fn many_procedures(count: usize) -> Compiler {
    let mut source = String::new();
    let mut calls = String::new();

    for i in 0..count {
        let steps = "y = y * 3 + x; ".repeat(i % 24 + 1);

        source += &format!("f{i} :: (x: s64) -> s64 {{ y := x * {i}; {steps}return y + x; }}\n");
        calls += &format!("total += f{i}({i}); ");
    }

    source += &format!("total: s64;\nmain :: () {{ {calls}}}\n");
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
    c
}

/// Each function is put in the object as it is compiled, so what a function holds while it is
/// compiled and defined does not pile up: the whole emission of a few thousand small procedures
/// stays within a few KiB each, and the code is laid out largest function first, in the same
/// order whatever the threads finish in.
#[test]
fn functions_go_into_the_object_one_at_a_time_in_a_fixed_order() {
    let _alone = alone();

    const COUNT: usize = 3000;

    jaic::pool::configure(4);
    let mut c = many_procedures(COUNT);
    let dir = TempDir::new("cranelift-streamed");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
        ..Default::default()
    };
    let before = live();

    PEAK.store(before, Relaxed);
    jaic_cranelift::emit_objects(&mut c.out.program, &options, &path).unwrap();

    let peak = PEAK.load(Relaxed) - before;

    assert!(
        peak < COUNT * 8 * 1024,
        "emitting {COUNT} procedures held {peak} bytes at once"
    );

    use object::{Object, ObjectSymbol};

    let bytes = std::fs::read(&path).unwrap();
    let file = object::File::parse(&*bytes).unwrap();
    let mut placed: Vec<(u64, u64)> = file
        .symbols()
        .filter(|s| s.kind() == object::SymbolKind::Text && s.size() > 0)
        .map(|s| (s.address(), s.size()))
        .collect();

    placed.sort_unstable();

    // The first task holds the longest functions: sizes never grow by more than the
    // longest-to-shortest spread from one task to the next.
    let first: u64 = placed.iter().take(10).map(|&(_, size)| size).sum();
    let last: u64 = placed.iter().rev().take(10).map(|&(_, size)| size).sum();

    assert!(
        first > last,
        "the largest functions come first: {first} bytes in the first ten, {last} in the last"
    );
}

/// An internal function's symbol name is held once, in the object: the module that declares it
/// keeps none, where it kept two copies of it.
#[test]
fn a_function_name_is_held_once_while_the_object_is_built() {
    let _alone = alone();

    const COUNT: usize = 400;
    const LONG: usize = 4000;

    jaic::pool::configure(1);
    let pad = "n".repeat(LONG);
    let mut source = String::new();
    let mut calls = String::new();

    for i in 0..COUNT {
        source += &format!("f{i}_{pad} :: (x: s64) -> s64 {{ return x * {i} + 1; }}\n");
        calls += &format!("total += f{i}_{pad}({i}); ");
    }

    source += &format!("total: s64;\nmain :: () {{ {calls}}}\n");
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
    drop(calls);

    let dir = TempDir::new("cranelift-names");
    let options = jaic_native::Options {
        target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
        ..Default::default()
    };
    let before = live();

    PEAK.store(before, Relaxed);
    jaic_cranelift::emit_objects(&mut c.out.program, &options, &dir.join("main.o")).unwrap();

    let peak = PEAK.load(Relaxed) - before;

    // A name is about 4,000 bytes here. The rest of a function takes about 5,000; held three
    // times, the names alone would make 25,000 a function.
    assert!(
        peak < COUNT * 18_000,
        "emitting {COUNT} functions with {LONG} byte names held {peak} bytes at once"
    );
}
