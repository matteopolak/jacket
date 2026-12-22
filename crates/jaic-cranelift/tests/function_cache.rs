//! Ours: a function compiled by an earlier build is put in the object as it was, so an object made
//! with the functions kept is the object made without them, and an edit makes the build compile
//! again only the functions whose key it changed.
use std::sync::Arc;

use jaic::sema::unit_cache::UnitCache;
use jaic::sema::unit_cache::disk::DiskStore;
use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use jaic_native::CodeStore;
use test_support::TempDir;

/// A build that keeps its compiled functions in the folder `root`, as a process of its own.
struct Process {
    cache: Arc<UnitCache>,
    store: CodeStore,
}

impl Process {
    fn open(root: &std::path::Path) -> Process {
        let cache = Arc::new(UnitCache::default());

        cache.attach_disk(DiskStore::open(root, 1, "test", 1, 1 << 28).unwrap(), 1);

        Process {
            store: CodeStore::new(cache.clone()),
            cache,
        }
    }

    /// The functions found and not found so far.
    fn counts(&self) -> (u64, u64) {
        self.store.counts()
    }

    /// Writes what this process compiled, as the build does when it ends.
    fn finish(&self) {
        self.cache.flush_disk(&[]);
    }
}

/// The object `source` is compiled to for `target`.
fn object(source: &str, target: &str, debug_info: bool, store: Option<&CodeStore>) -> Vec<u8> {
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
    let dir = TempDir::new("cranelift-function-cache");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some(target.parse().unwrap()),
        debug_info,
        code_store: store.cloned(),
        object_cache: None,
        ..Default::default()
    };

    jaic_cranelift::emit_objects(&mut c.out.program, &options, &path).unwrap();
    std::fs::read(&path).unwrap()
}

const PROGRAM: &str = "
Point :: struct { x: s64; y: s64; }
add :: (a: Point, b: Point) -> Point { return .{a.x + b.x, a.y + b.y}; }
scale :: (p: Point, k: s64) -> Point { return .{p.x * k, p.y * k}; }
name :: () -> string { return \"a name kept in the constants\"; }
describe :: (p: Point) -> s64 {
    n := name();
    return p.x + p.y + n.count;
}
main :: () {
    p := add(.{1, 2}, scale(.{3, 4}, 5));
    q := describe(p);
    r := p.x + q;
}
";

const TARGETS: [&str; 4] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
];

#[test]
fn an_object_made_from_kept_functions_is_the_object_made_without_them() {
    for target in TARGETS {
        for debug_info in [false, true] {
            let dir = TempDir::new("cranelift-function-cache-folder");
            let plain = object(PROGRAM, target, debug_info, None);
            let cold = Process::open(&dir);
            let first = object(PROGRAM, target, debug_info, Some(&cold.store));

            cold.finish();

            let (found, missed) = cold.counts();

            assert_eq!(found, 0, "{target} debug {debug_info}");
            assert!(missed > 3, "{target}: {missed} functions compiled");
            assert!(first == plain, "{target} debug {debug_info}: a cold build");

            // Another process, which has only what the first one wrote.
            let warm = Process::open(&dir);
            let second = object(PROGRAM, target, debug_info, Some(&warm.store));

            assert_eq!(warm.counts(), (missed, 0), "{target} debug {debug_info}");
            assert!(second == plain, "{target} debug {debug_info}: a warm build");
        }
    }
}

#[test]
fn an_edit_compiles_again_only_the_functions_whose_key_changed() {
    let target = "x86_64-unknown-linux-gnu";
    let dir = TempDir::new("cranelift-function-cache-edit");
    let first = Process::open(&dir);

    object(PROGRAM, target, true, Some(&first.store));
    first.finish();

    // A body: `scale` computes something else; nothing that calls it changes.
    let body = PROGRAM.replace("p.x * k, p.y * k", "p.x * k + 1, p.y * k");
    let second = Process::open(&dir);
    let edited = object(&body, target, true, Some(&second.store));

    assert_eq!(second.counts().1, 1, "one function was edited");
    assert!(edited == object(&body, target, true, None));
    second.finish();

    // A signature: a caller lowers its calls by it, and the callee's own code changes too.
    let signature = PROGRAM
        .replace("k: s64) -> Point", "k: s32) -> Point")
        .replace("p.x * k, p.y * k", "p.x * cast(s64) k, p.y * cast(s64) k")
        .replace("scale(.{3, 4}, 5)", "scale(.{3, 4}, cast(s32) 5)");
    let third = Process::open(&dir);
    let changed = object(&signature, target, true, Some(&third.store));

    // `scale` and `main`, which calls it; `add`, `describe` and `name` are as they were.
    assert_eq!(third.counts().1, 2, "{:?}", third.counts());
    assert!(changed == object(&signature, target, true, None));
}

#[test]
fn a_new_constant_before_a_function_does_not_make_it_compile_again() {
    let target = "aarch64-apple-darwin";
    let dir = TempDir::new("cranelift-function-cache-constants");
    let first = Process::open(&dir);

    object(PROGRAM, target, false, Some(&first.store));
    first.finish();

    // `main` reads another constant before it reads the ones it reads through `describe`, so
    // they are further into the shared object than they were. Nothing moves in the source:
    // `early` is after everything, and the call is on `main`'s own line.
    let with_constant = format!(
        "{}\nearly :: () -> string {{ return \"a constant that was not there before\"; }}\n",
        PROGRAM.replace("main :: () {\n", "main :: () { e := early();\n")
    );
    let second = Process::open(&dir);
    let moved = object(&with_constant, target, false, Some(&second.store));

    // `main`, which now calls `early`, and `early`, which is new.
    assert_eq!(second.counts().1, 2, "{:?}", second.counts());
    assert!(moved == object(&with_constant, target, false, None));
}

#[test]
fn a_changed_constant_makes_only_the_function_that_reads_it_compile_again() {
    let target = "x86_64-unknown-linux-gnu";
    let dir = TempDir::new("cranelift-function-cache-changed-constant");
    let first = Process::open(&dir);

    object(PROGRAM, target, true, Some(&first.store));
    first.finish();

    // The same length: nothing after it moves.
    let edited = PROGRAM.replace("a name kept in", "a name held in");
    let second = Process::open(&dir);
    let object_edited = object(&edited, target, true, Some(&second.store));

    assert_eq!(second.counts().1, 1, "{:?}", second.counts());
    assert!(object_edited == object(&edited, target, true, None));
}
