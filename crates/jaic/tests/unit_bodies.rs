//! A body kept with its unit gives the code a compile from source gives.
//! Ours: the IR of a program compiled from the unit store equals the IR compiled from source.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use jaic::sema::FileSystem;
use jaic::sema::unit_cache::UnitCache;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// The real files, in a library state that the test changes by hand, as an editor's would.
struct Epoch(AtomicU64);

impl FileSystem for Epoch {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        NativeFs.is_dir(path)
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        NativeFs.canonical(path)
    }

    fn canonical_exact(&self, path: &Path) -> Option<PathBuf> {
        NativeFs.canonical_exact(path)
    }

    fn plain_files(&self, dir: &Path) -> Option<Vec<std::ffi::OsString>> {
        NativeFs.plain_files(dir)
    }

    fn is_native(&self) -> bool {
        true
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        NativeFs.list_dir(path)
    }

    fn stdlib_epoch(&self) -> Option<u64> {
        Some(self.0.load(Ordering::Relaxed))
    }
}


const HELLO: &str = "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n";

/// Replaces each `FuncId(n)` and `GlobalId(n)` in `text` by the key of what it numbers, so two
/// compiles that numbered things in another order list the same.
fn by_key(text: &str, funcs: &[u64], globals: &[u64], foreigns: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;

    while let Some(at) = rest.find("Id(") {
        let (head, tail) = rest.split_at(at + 3);
        let end = tail.find(')').unwrap_or(0);
        let number = tail[..end].parse::<usize>().ok();

        if head.ends_with("ForeignId(")
            && let Some(symbol) = number.and_then(|n| foreigns.get(n))
        {
            out.push_str(head);
            out.push_str(symbol);
            rest = &tail[end..];

            continue;
        }

        let table = if head.ends_with("FuncId(") {
            Some(funcs)
        } else if head.ends_with("GlobalId(") {
            Some(globals)
        } else {
            None
        };

        out.push_str(head);

        match (table, number) {
            (Some(table), Some(n)) if n < table.len() => {
                out.push_str(&format!("{:x}", table[n]));
                rest = &tail[end..];
            }
            _ => rest = tail,
        }
    }

    out.push_str(rest);
    out
}

/// The listing of every function, by key, one per entry, in key order.
fn listings(compiler: &Compiler) -> Vec<(u64, String)> {
    let p = &compiler.out.program;
    let foreigns: Vec<String> = p.foreigns.iter().map(|f| f.symbol.clone()).collect();
    let mut all: Vec<(u64, String)> = p
        .funcs
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let f = f.as_ref()?;

            Some((
                p.func_keys[i],
                by_key(&f.listing(), &p.func_keys, &p.global_keys, &foreigns),
            ))
        })
        .collect();

    all.sort();
    all
}

fn compile(cache: &Arc<UnitCache>, dir: &Path, program: &str) -> Vec<(u64, String)> {
    compile_with(cache, dir, program, false).0
}

fn compile_with(
    cache: &Arc<UnitCache>,
    dir: &Path,
    program: &str,
    verify: bool,
) -> (Vec<(u64, String)>, jaic::sema::unit_cache::UnitUses) {
    let entry = dir.join("program.jai");

    std::fs::write(&entry, program).unwrap();
    compile_entry(
        Some(cache),
        &entry,
        &test_support::repo::root().join("stdlib"),
        1,
        verify,
    )
}

/// Compiles the program at `entry` with the library at `stdlib`, in the library state `epoch`.
fn compile_entry(
    cache: Option<&Arc<UnitCache>>,
    entry: &Path,
    stdlib: &Path,
    epoch: u64,
    verify: bool,
) -> (Vec<(u64, String)>, jaic::sema::unit_cache::UnitUses) {
    let entry = entry.to_path_buf();
    let stdlib = stdlib.to_path_buf();
    let mut options = Options::host();

    // The library is found first, and the repository's stands behind it for what it does not hold.
    options.import_paths = vec![stdlib.clone(), test_support::repo::root().join("stdlib")];
    options.set_stdlib(&NativeFs, &stdlib);
    options.unit_cache = cache.cloned();
    options.verify_stored_bodies = verify;

    let mut compiler = Compiler::new(options, Arc::new(Epoch(AtomicU64::new(epoch))));

    compiler
        .begin_sources(&[ProgramSource::File(entry)])
        .and_then(|()| compiler.finish_program())
        .expect("the program compiles");
    // Exporting a unit resolves every constant of it, which makes code and data that the program
    // did not ask for; nothing reaches them, so what a backend is given leaves them out. It also
    // leaves out the code only compile-time code ran (the blocks of `#modify`), which a body
    // kept from an earlier compile does not make again.
    compiler.fill_unit_cache();
    compiler
        .prepare_compiled_output()
        .expect("the output is prepared");

    let listed = listings(&compiler);

    (listed, compiler.unit_uses)
}

#[test]
fn hello_from_the_unit_store_lists_the_code_hello_from_source_does() {
    let dir = test_support::TempDir::new("unit-bodies");
    let cache = Arc::new(UnitCache::default());
    let cold = compile(&cache, &dir, HELLO);
    let warm = compile(&cache, &dir, HELLO);

    assert!(cold.len() > 10, "{} functions", cold.len());
    assert_eq!(warm.len(), cold.len(), "the same functions are made");

    for (a, b) in cold.iter().zip(&warm) {
        assert_eq!(a, b, "function {:x} differs", a.0);
    }
}

#[test]
fn a_body_kept_in_memory_is_taken_and_is_the_one_checking_it_makes() {
    let dir = test_support::TempDir::new("unit-bodies-kept");
    let cache = Arc::new(UnitCache::default());
    let (cold, cold_uses) = compile_with(&cache, &dir, HELLO, false);

    assert_eq!(cold_uses.body_hit, 0);
    assert!(cold_uses.body_built > 0, "{cold_uses:?}");

    // Lowers each kept body as well and compares, so a body that is not what checking makes
    // fails there.
    let (_, uses) = compile_with(&cache, &dir, HELLO, true);

    assert!(uses.body_hit > 0, "{uses:?}");

    // Taking them instead lists the code compiling from source lists.
    let (warm, uses) = compile_with(&cache, &dir, HELLO, false);

    assert!(uses.body_hit > 0, "{uses:?}");
    assert_eq!(warm.len(), cold.len());

    for (a, b) in cold.iter().zip(&warm) {
        assert_eq!(a, b, "function {:x} differs", a.0);
    }
}

/// Compiles the program at `entry` from source, from its stored units, and with the bodies it
/// then kept (checked against lowering them, then taken), and requires each to list the code
/// the source compile listed.
fn kept_bodies_list_what_source_lists(entry: &Path) {
    let stdlib = test_support::repo::root().join("stdlib");
    let cache = Arc::new(UnitCache::default());
    // What compiling from source lists, with no cache.
    let (cold, _) = compile_entry(None, entry, &stdlib, 1, false);

    // Fills the cache, then compiles from the stored units with no body kept.
    compile_entry(Some(&cache), entry, &stdlib, 1, false);
    cache.forget_bodies();

    let (units, _) = compile_entry(Some(&cache), entry, &stdlib, 1, false);

    assert_eq!(
        units.len(),
        cold.len(),
        "{}: from the stored units",
        entry.display()
    );

    let (_, checked) = compile_entry(Some(&cache), entry, &stdlib, 1, true);
    let (warm, uses) = compile_entry(Some(&cache), entry, &stdlib, 1, false);

    assert!(checked.body_hit > 0 && uses.body_hit > 0, "{uses:?}");

    if warm.len() != cold.len() {
        let names = |l: &Vec<(u64, String)>| -> Vec<String> {
            l.iter()
                .map(|(k, t)| format!("{k:x} {}", t.lines().next().unwrap_or("")))
                .collect()
        };
        let (c, w) = (names(&cold), names(&warm));

        for line in c.iter().filter(|l| !w.contains(l)) {
            eprintln!("only from source: {line}");
        }

        for line in w.iter().filter(|l| !c.contains(l)) {
            eprintln!("only from kept: {line}");
        }
    }

    {
        let c: std::collections::BTreeSet<_> = cold
            .iter()
            .map(|(k, t)| (*k, t.lines().next().unwrap_or("").to_string()))
            .collect();
        let w: std::collections::BTreeSet<_> = warm
            .iter()
            .map(|(k, t)| (*k, t.lines().next().unwrap_or("").to_string()))
            .collect();

        for x in c.difference(&w) {
            eprintln!("ONLY COLD {x:?}");
        }

        for x in w.difference(&c) {
            eprintln!("ONLY WARM {x:?}");
        }
    }

    assert_eq!(warm.len(), cold.len(), "{}", entry.display());

    for (a, b) in cold.iter().zip(&warm) {
        assert_eq!(a, b, "{}: function {:x} differs", entry.display(), a.0);
    }
}

#[test]
fn the_examples_list_the_same_code_from_kept_bodies() {
    let root = test_support::repo::root().join("examples");

    for example in [
        "basics",
        "arrays-and-strings",
        "memory",
        "polymorphism",
        "sum",
    ] {
        kept_bodies_list_what_source_lists(&root.join(example).join("main.jai"));
    }
}

#[test]
fn a_program_using_linear_and_simd_lists_the_same_code_from_kept_bodies() {
    let dir = test_support::TempDir::new("unit-bodies-linear");
    let entry = dir.join("program.jai");

    std::fs::write(
        &entry,
        "#import \"Basic\";\n#import \"Extensions/Linear\";\n#import \"Extensions/SIMD\";\n\
         main :: () {\n    m: Mat4;\n    v := Vec4.{1, 2, 3, 1};\n    r := m * v;\n    \
         a := u32x4.{ lanes = .[1, 2, 3, 4] };\n    print(\"% %\\n\", r.x, a.lanes[0]);\n}\n",
    )
    .unwrap();
    kept_bodies_list_what_source_lists(&entry);
}

/// A library with one unit, `Mini`, whose text is `source`, next to the real prelude.
fn mini_library(root: &Path, source: &str) -> PathBuf {
    let stdlib = root.join("stdlib");
    let prelude = stdlib.join("prelude");

    std::fs::create_dir_all(&prelude).unwrap();
    std::fs::create_dir_all(stdlib.join("Mini")).unwrap();

    for file in std::fs::read_dir(test_support::repo::root().join("stdlib/prelude")).unwrap() {
        let path = file.unwrap().path();

        if path.is_file() {
            std::fs::copy(&path, prelude.join(path.file_name().unwrap())).unwrap();
        }
    }

    std::fs::write(stdlib.join("Mini/module.jai"), source).unwrap();
    stdlib
}

#[test]
fn a_body_that_changes_between_runs_is_not_taken_from_the_old_state() {
    let dir = test_support::TempDir::new("unit-bodies-changed");
    let entry = dir.join("program.jai");
    let program = "#import \"Mini\";\nmain :: () { x := caller(2); }\n";
    let before = "callee :: (a: s64) -> s64 { return a + 1; }\n\
        caller :: (a: s64) -> s64 { return callee(a) * 2; }\n";
    // An overload is added before the callee, and the callee's body changes.
    let after = "callee :: (a: float) -> float { return a; }\n\
        callee :: (a: s64) -> s64 { return a + 100; }\n\
        caller :: (a: s64) -> s64 { return callee(a) * 2; }\n";

    std::fs::write(&entry, program).unwrap();

    let cache = Arc::new(UnitCache::default());
    let stdlib = mini_library(&dir, before);
    let (first, _) = compile_entry(Some(&cache), &entry, &stdlib, 1, false);
    let (again, uses) = compile_entry(Some(&cache), &entry, &stdlib, 1, true);

    assert!(
        uses.body_hit > 0,
        "the unchanged library is taken: {uses:?}"
    );
    assert_eq!(first.len(), again.len());

    mini_library(&dir, after);

    let (changed, uses) = compile_entry(Some(&cache), &entry, &stdlib, 2, true);
    let fresh = Arc::new(UnitCache::default());
    let (expected, _) = compile_entry(Some(&fresh), &entry, &stdlib, 2, false);

    assert_eq!(
        uses.body_hit, 0,
        "nothing of the old state is taken: {uses:?}"
    );
    assert_eq!(changed.len(), expected.len());
    assert_ne!(first, changed, "the body did change");
}

#[test]
fn a_unit_loaded_with_a_type_an_enum_member_and_an_untyped_number_is_stored() {
    let dir = test_support::TempDir::new("unit-bodies-parameters");
    let entry = dir.join("program.jai");
    let library = "#module_parameters(Owner: Type, MODE: enum { A; B; } = .A, COUNT := 3)();\n\
        Holder :: struct { value: Owner; }\n\
        make :: (x: Owner) -> Holder { h: Holder; h.value = x; return h; }\n\
        pick :: () -> s64 { #if MODE == .B { return COUNT * 2; } else { return COUNT; } }\n";
    let stdlib = mini_library(&dir, library);
    let program = |owner: &str, mode: &str| {
        format!(
            "#import \"Mini\"(Owner = {owner}, MODE = {mode}, COUNT = 5);\n\
             main :: () {{ h := make(1); x := pick(); }}\n"
        )
    };
    let cache = Arc::new(UnitCache::default());

    std::fs::write(&entry, program("s32", ".B")).unwrap();

    let (first, _) = compile_entry(Some(&cache), &entry, &stdlib, 1, false);
    let stored = cache.stats();
    let (again, _) = compile_entry(Some(&cache), &entry, &stdlib, 1, true);

    // The unit was made once, and the second compile found it.
    assert_eq!(cache.stats().built, stored.built, "{:?}", cache.stats());
    assert!(cache.stats().hits > stored.hits, "{:?}", cache.stats());
    assert_eq!(first, again);

    // Other arguments are another unit: nothing of the first is taken for it.
    std::fs::write(&entry, program("u8", ".A")).unwrap();

    let (other, _) = compile_entry(Some(&cache), &entry, &stdlib, 1, true);
    let fresh = Arc::new(UnitCache::default());
    let (expected, _) = compile_entry(Some(&fresh), &entry, &stdlib, 1, false);

    assert_eq!(
        cache.stats().built,
        stored.built + 1,
        "the unit with other arguments is made again: {:?}",
        cache.stats()
    );
    assert_eq!(other, expected);
    assert_ne!(other, first);
}
