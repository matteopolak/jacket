//! Ours: a function compiled by an earlier build is put in the object as it was, so an object made
//! with the functions kept is the object made without them, and a change to anything a function's
//! code depends on makes the build lower it again.
use std::sync::Arc;

use jaic::ir::{Builder, Callee, Conv, Foreign, ForeignId, Intrinsic, Program, Sig, Ty};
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
        self.cache.flush_disk();
    }
}

/// What to build: a program of one file, and for what.
#[derive(Clone, Copy)]
struct Build<'a> {
    source: &'a str,
    path: &'a str,
    target: &'a str,
    debug: bool,
}

impl<'a> Build<'a> {
    fn new(source: &'a str) -> Build<'a> {
        Build {
            source,
            path: "/app/main.jai",
            target: "x86_64-unknown-linux-gnu",
            debug: true,
        }
    }

    /// The object, made with the functions `store` keeps.
    fn object(self, store: Option<&CodeStore>) -> Vec<u8> {
        let mut options = Options::host();

        options.cpu = TargetCpu::X64;
        options.runtime_support = false;
        options.debug_info = self.debug;
        let mut fs = VirtualFs::default();

        fs.insert(self.path, self.source.as_bytes());
        let mut c = Compiler::new(options, Arc::new(fs));

        if let Err(e) = c.compile_sources(&[ProgramSource::File(self.path.into())]) {
            panic!("{}", e.render(&c.src.sources));
        }

        c.collect_debug_types();
        let dir = TempDir::new("direct-function-cache");
        let path = dir.join("main.o");
        let options = jaic_native::Options {
            target: Some(self.target.parse().unwrap()),
            debug_info: self.debug,
            code_store: store.cloned(),
            object_cache: None,
            ..Default::default()
        };

        jaic_direct::emit_objects(&mut c.out.program, &options, &path).unwrap();
        std::fs::read(&path).unwrap()
    }
}

/// Builds `first` into a new store, then `second` from another process, and returns how many
/// functions the second found and did not. Its object is checked against an uncached one.
fn rebuild(first: Build<'_>, second: Build<'_>) -> (u64, u64) {
    let dir = TempDir::new("direct-function-cache-rebuild");
    let one = Process::open(&dir);

    first.object(Some(&one.store));
    one.finish();

    let two = Process::open(&dir);
    let object = second.object(Some(&two.store));

    assert!(
        object == second.object(None),
        "a partly cached object differs from an uncached one"
    );
    two.counts()
}

const PROGRAM: &str = "
libc :: #library,system \"libc\";
puts :: (s: *u8) -> s32 #foreign libc;
Point :: struct { x: s64; y: s64; }
counter: s64;
add :: (a: Point, b: Point) -> Point { return .{a.x + b.x, a.y + b.y}; }
scale :: (p: Point, k: s64) -> Point { return .{p.x * k, p.y * k}; }
name :: () -> string { return \"a name kept in the constants\"; }
describe :: (p: Point) -> s64 {
    n := name();
    puts(n.data);
    counter += 1;
    return p.x + p.y + n.count + counter;
}
main :: () {
    p := add(.{1, 2}, scale(.{3, 4}, 5));
    q := describe(p);
    r := p.x + q;
}
";

const TARGETS: [&str; 6] = [
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-unknown-linux-gnu",
    "aarch64-pc-windows-msvc",
    "aarch64-apple-darwin",
];

#[test]
fn an_object_made_from_kept_functions_is_the_object_made_without_them() {
    for target in TARGETS {
        for debug in [false, true] {
            let build = Build {
                target,
                debug,
                ..Build::new(PROGRAM)
            };
            let dir = TempDir::new("direct-function-cache-folder");
            let plain = build.object(None);
            let cold = Process::open(&dir);
            let first = build.object(Some(&cold.store));

            cold.finish();

            let (found, missed) = cold.counts();

            assert_eq!(found, 0, "{target} debug {debug}");
            assert!(missed > 3, "{target}: {missed} functions compiled");
            assert!(first == plain, "{target} debug {debug}: a cold build");

            // Another process, which has only what the first one wrote.
            let warm = Process::open(&dir);
            let second = build.object(Some(&warm.store));

            assert_eq!(warm.counts(), (missed, 0), "{target} debug {debug}");
            assert!(second == plain, "{target} debug {debug}: a warm build");
        }
    }
}

/// The misses of a rebuild of `PROGRAM` with `from` replaced by `to`.
fn missed_after(from: &str, to: &str) -> u64 {
    let edited = PROGRAM.replace(from, to);

    assert_ne!(edited, PROGRAM, "{from} is in the program");
    rebuild(Build::new(PROGRAM), Build::new(&edited)).1
}

#[test]
fn an_edited_body_is_the_only_function_lowered_again() {
    assert_eq!(missed_after("p.x * k, p.y * k", "p.x * k + 1, p.y * k"), 1);
}

#[test]
fn a_changed_signature_lowers_the_procedure_and_its_callers() {
    let edited = PROGRAM
        .replace("k: s64) -> Point", "k: s32) -> Point")
        .replace("p.x * k, p.y * k", "p.x * cast(s64) k, p.y * cast(s64) k")
        .replace("scale(.{3, 4}, 5)", "scale(.{3, 4}, cast(s32) 5)");

    // `scale` and `main`, which calls it.
    assert_eq!(rebuild(Build::new(PROGRAM), Build::new(&edited)).1, 2);
}

#[test]
fn a_changed_constant_lowers_the_function_that_reads_it() {
    // The same length: nothing after it moves.
    assert_eq!(missed_after("a name kept in", "a name held in"), 1);
}

#[test]
fn a_renamed_variable_is_lowered_again_for_the_debugger() {
    assert_eq!(
        missed_after(
            "q := describe(p);\n    r := p.x + q;",
            "s := describe(p);\n    r := p.x + s;"
        ),
        1
    );
}

#[test]
fn a_changed_foreign_symbol_lowers_its_caller() {
    assert_eq!(
        missed_after(
            "puts :: (s: *u8) -> s32 #foreign libc;",
            "puts :: (s: *u8) -> s32 #foreign libc \"perror\";"
        ),
        1
    );
}

#[test]
fn a_changed_foreign_signature_lowers_its_caller() {
    assert_eq!(
        missed_after("(s: *u8) -> s32 #foreign", "(s: *u8) -> s64 #foreign"),
        1
    );
}

#[test]
fn an_exported_name_lowers_the_procedure_and_its_callers() {
    // `scale` is now a symbol of another name, so `main`'s call of it is too.
    let missed = missed_after(
        "scale :: (p: Point, k: s64) -> Point {",
        "#program_export \"scale_points\" scale :: (p: Point, k: s64) -> Point {",
    );

    assert!(missed >= 1, "{missed}");
}

#[test]
fn a_new_constant_before_a_function_does_not_lower_it_again() {
    // `early` is after everything, and the call is on `main`'s own line.
    let edited = format!(
        "{}\nearly :: () -> string {{ return \"a constant that was not there before\"; }}\n",
        PROGRAM.replace("main :: () {\n", "main :: () { e := early();\n")
    );
    let missed = rebuild(Build::new(PROGRAM), Build::new(&edited)).1;

    // `main`, which now calls `early`, and `early`, which is new.
    assert_eq!(missed, 2);
}

#[test]
fn a_renamed_file_lowers_every_function_again() {
    let second = Build {
        path: "/app/other.jai",
        ..Build::new(PROGRAM)
    };
    let (found, missed) = rebuild(Build::new(PROGRAM), second);

    assert_eq!(found, 0, "{missed}");
}

#[test]
fn another_target_or_debug_setting_lowers_every_function_again() {
    let base = Build::new(PROGRAM);

    for other in [
        Build {
            target: "x86_64-apple-darwin",
            ..base
        },
        Build {
            target: "aarch64-unknown-linux-gnu",
            ..base
        },
        Build {
            debug: false,
            ..base
        },
    ] {
        let (found, missed) = rebuild(base, other);

        assert_eq!(found, 0, "{} debug {}: {missed}", other.target, other.debug);
    }
}

/// `main` calls `f`, and another `f` of the same signature has no body: an overload that was
/// reserved and never lowered. A kept call of `f` must find the one with the body.
fn with_a_bodiless_namesake(store: &CodeStore) -> Vec<u8> {
    let sig = Sig {
        params: vec![],
        returns: vec![Ty::I64],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let mut program = Program::default();

    program.file_paths.push("main.jai".into());

    let called = program.reserve_func_with_sig("f".into(), sig.clone(), 1);

    program.reserve_func_with_sig("f".into(), sig.clone(), 2);

    let main = program.reserve_func_with_sig("main".into(), sig.clone(), 3);
    let mut b = Builder::new("f".into(), sig.clone());
    let one = b.iconst(Ty::I64, 1);

    b.ret(vec![one]);
    program.funcs[called.0 as usize] = Some(b.finish());

    let mut b = Builder::new("main".into(), sig);
    let result = b.call(Callee::Func(called), vec![], &[Ty::I64]).get(0);

    b.ret(vec![result]);
    program.funcs[main.0 as usize] = Some(b.finish());

    let dir = TempDir::new("direct-function-cache-namesake");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
        code_store: Some(store.clone()),
        ..Default::default()
    };

    jaic_direct::emit_objects(&mut program, &options, &path).unwrap();
    std::fs::read(&path).unwrap()
}

#[test]
fn a_kept_call_is_not_resolved_to_a_namesake_without_a_body() {
    let dir = TempDir::new("direct-function-cache-namesake-folder");
    let cold = Process::open(&dir);
    let first = with_a_bodiless_namesake(&cold.store);

    cold.finish();

    let warm = Process::open(&dir);

    assert!(with_a_bodiless_namesake(&warm.store) == first);
    assert_eq!(warm.counts(), (2, 0));
}

/// A file loaded by two module instances has one path under two numbers, and a failed check in
/// the second instance names the second.
fn with_one_path_twice(store: Option<&CodeStore>) -> Vec<u8> {
    let reporter_sig = Sig {
        params: vec![Ty::I64, Ty::I64, Ty::I64, Ty::I64, Ty::I64, Ty::Ptr],
        returns: vec![],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let sig = Sig {
        params: vec![Ty::I64, Ty::I64],
        ..reporter_sig.clone()
    };
    let mut program = Program {
        file_paths: vec!["m.jai".into(), "m.jai".into()],
        ..Program::default()
    };

    let reporter = program.reserve_func_with_sig("report".into(), reporter_sig.clone(), 1);
    let checked: Vec<_> = (0..2)
        .map(|i| program.reserve_func_with_sig("f".into(), sig.clone(), 2 + i))
        .collect();
    let mut b = Builder::new("report".into(), reporter_sig);

    b.ret(vec![]);
    program.funcs[reporter.0 as usize] = Some(b.finish());
    program.check_failed = Some(reporter);

    for (file, id) in checked.into_iter().enumerate() {
        let mut b = Builder::new("f".into(), sig.clone());

        b.loc(file as u32, 3, 1, 0);

        let (index, count) = (b.param(0), b.param(1));

        b.intrinsic(Intrinsic::BoundsCheck, vec![index, count], &[]);
        b.ret(vec![]);

        let mut func = b.finish();

        func.source_file = file as u32;
        program.funcs[id.0 as usize] = Some(func);
    }

    let dir = TempDir::new("direct-function-cache-paths");
    let path = dir.join("main.o");
    let options = jaic_native::Options {
        target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
        code_store: store.cloned(),
        ..Default::default()
    };

    jaic_direct::emit_objects(&mut program, &options, &path).unwrap();
    std::fs::read(&path).unwrap()
}

#[test]
fn a_kept_check_names_the_file_of_its_own_instance() {
    let dir = TempDir::new("direct-function-cache-paths-folder");
    let cold = Process::open(&dir);
    let plain = with_one_path_twice(None);

    assert!(with_one_path_twice(Some(&cold.store)) == plain);
    cold.finish();

    let warm = Process::open(&dir);

    assert!(with_one_path_twice(Some(&warm.store)) == plain);
    assert_eq!(warm.counts(), (3, 0));
}

#[test]
fn wasm_functions_are_not_kept() {
    let dir = TempDir::new("direct-function-cache-wasm");
    let process = Process::open(&dir);
    let build = Build {
        target: "wasm64-wasip1",
        debug: false,
        ..Build::new("add :: (a: s64) -> s64 { return a + 1; }\nmain :: () { add(1); }\n")
    };

    build.object(Some(&process.store));
    assert_eq!(process.counts(), (0, 0));
}

/// A build that takes modules from a cache numbers the foreign symbols differently, and writes the
/// same object.
#[test]
fn the_order_of_the_foreigns_does_not_reach_the_object() {
    let build = |symbols: [&str; 2], target: &str| {
        let mut program = Program::default();
        let sig = Sig {
            params: vec![Ty::I64],
            returns: vec![Ty::I64],
            conv: Conv::C,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        };

        for symbol in symbols {
            program.foreigns.push(Foreign {
                symbol: symbol.into(),
                library: None,
                sig: sig.clone(),
                is_data: false,
            });
        }

        let entry = Sig {
            params: vec![],
            returns: vec![],
            conv: Conv::C,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        };
        let main = program.reserve_func_with_sig("main".into(), entry.clone(), 1);
        let mut b = Builder::new("main".into(), entry);

        // `labs` then `llabs`, whichever number each has.
        for name in ["labs", "llabs"] {
            let id = ForeignId(symbols.iter().position(|s| *s == name).unwrap() as u32);
            let one = b.iconst(Ty::I64, 1);

            b.call(Callee::Foreign(id), vec![one], &sig.returns);
        }

        b.ret(vec![]);
        program.funcs[main.0 as usize] = Some(b.finish());

        let dir = TempDir::new("direct-foreign-order");
        let path = dir.join("main.o");
        let options = jaic_native::Options {
            target: Some(target.parse().unwrap()),
            ..Default::default()
        };

        jaic_direct::emit_objects(&mut program, &options, &path).unwrap();
        std::fs::read(&path).unwrap()
    };

    for target in TARGETS {
        assert!(
            build(["labs", "llabs"], target) == build(["llabs", "labs"], target),
            "{target}"
        );
    }
}
