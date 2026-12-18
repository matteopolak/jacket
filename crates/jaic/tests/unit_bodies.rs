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
    let (listed, uses, _) = compile_facts(cache, entry, stdlib, epoch, verify);

    (listed, uses)
}

/// What a compile made besides its functions: the libraries it links, sorted, and how many
/// globals hold the bytes `1, 2, 3`, which the library of the test takes the address of.
#[derive(Debug, PartialEq, Eq)]
struct Made {
    libraries: Vec<String>,
    address_copies: usize,
}

fn compile_facts(
    cache: Option<&Arc<UnitCache>>,
    entry: &Path,
    stdlib: &Path,
    epoch: u64,
    verify: bool,
) -> (Vec<(u64, String)>, jaic::sema::unit_cache::UnitUses, Made) {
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
    let p = &compiler.out.program;
    let mut libraries: Vec<String> = p.libraries.iter().map(|l| l.name.clone()).collect();
    let copies = p
        .globals
        .iter()
        .filter(|g| g.name == "const" && g.init == [1, 2, 3])
        .count();

    libraries.sort();

    (
        listed,
        compiler.unit_uses,
        Made {
            libraries,
            address_copies: copies,
        },
    )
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

const OWN_TYPE: &str = "#import \"Basic\";\nItem :: struct { x: int; }\nmain :: () {\n    items: [..] Item;\n    array_add(*items, .{x = 1});\n    print(\"%\\n\", items.count);\n}\n";

#[test]
fn a_library_generic_over_the_programs_own_type_is_kept_and_taken_back() {
    let dir = test_support::TempDir::new("unit-bodies-own-type");
    let cache = Arc::new(UnitCache::default());
    let (cold, _) = compile_with(&cache, &dir, OWN_TYPE, false);
    let (_, checked) = compile_with(&cache, &dir, OWN_TYPE, true);

    assert!(checked.body_hit > 0, "{checked:?}");

    let (warm, uses) = compile_with(&cache, &dir, OWN_TYPE, false);

    assert!(uses.body_hit > 0, "{uses:?}");
    assert_eq!(warm, cold);

    // Another program has other types under the same names: nothing of the first is taken.
    let other = OWN_TYPE.replace("x: int;", "x: int; y: float;");
    let (_, uses) = compile_with(&cache, &dir, &other, true);

    assert!(uses.body_built > 0, "{uses:?}");
}

/// Compiles `program` against a library of one unit with `source` from source, then twice from
/// the store (kept bodies checked, then taken), and requires the same code and the same
/// libraries and storage each time; returns what the first compile stored and what the last took.
fn kept_mini_bodies_make_what_source_makes(
    source: &str,
    program: &str,
    stored: &[&str],
) -> (
    jaic::sema::unit_cache::UnitUses,
    jaic::sema::unit_cache::UnitUses,
    usize,
) {
    let dir = test_support::TempDir::new("unit-bodies-effects");
    let entry = dir.join("program.jai");
    let stdlib = mini_library(&dir, source);

    std::fs::write(&entry, program).unwrap();

    let cache = Arc::new(UnitCache::default());
    let (cold, cold_uses, cold_made) = compile_facts(Some(&cache), &entry, &stdlib, 1, false);
    // Checking a kept body lowers it as well, so it makes its storage twice: only the code is
    // compared there.
    let (checked, ..) = compile_facts(Some(&cache), &entry, &stdlib, 1, true);
    let (warm, warm_uses, warm_made) = compile_facts(Some(&cache), &entry, &stdlib, 1, false);

    let refused = cache.refused_bodies();

    for name in stored {
        assert!(!refused.iter().any(|r| r == name), "{name} is refused");
    }

    assert_eq!(cold, checked);
    assert_eq!(cold, warm);
    assert_eq!(cold_made, warm_made);

    (cold_uses, warm_uses, cold_made.address_copies)
}

#[test]
fn bodies_taking_a_constants_address_and_running_code_and_naming_a_library_are_kept() {
    let library = "TABLE :: u8.[1, 2, 3];\n\
        first :: () -> *u8 { return *TABLE[0]; }\n\
        second :: () -> *u8 { return *TABLE[0]; }\n\
        seven :: () -> s64 { return 7; }\n\
        scaled :: (x: s64) -> s64 { return x * #run seven(); }\n\
        libm :: #system_library \"libm\";\n\
        cos_of :: (x: float64) -> float64 #foreign libm \"cos\";\n\
        wave :: (x: float64) -> float64 { return cos_of(x); }\n";
    let program = "#import \"Mini\";\n\
        main :: () { a := first(); b := second(); c := scaled(2); d := wave(1.0); }\n";
    let (cold, warm, copies) = kept_mini_bodies_make_what_source_makes(
        library,
        program,
        &["first", "second", "scaled", "wave"],
    );

    assert_eq!(copies, 1, "both bodies share the storage of the table");

    // The five bodies of the unit are all stored, and all are taken.
    assert!(cold.body_built >= 5, "{cold:?}");
    assert!(warm.body_hit >= 5, "{warm:?}");
}

#[test]
fn the_bodies_of_a_foreign_library_a_constants_address_and_a_run_of_the_library_are_stored() {
    let dir = test_support::TempDir::new("unit-bodies-refused");
    let entry = dir.join("program.jai");

    std::fs::write(
        &entry,
        "#import \"Basic\";\n#import \"File\";\n#import \"Extensions/Digest\";\n\
         main :: () {\n    f, ok := file_open(\"x\");\n    if ok file_close(*f);\n    \
         s := digest(.MD5, \"abc\");\n    print(\"% %\\n\", 1.5, s.bytes[0]);\n}\n",
    )
    .unwrap();

    let cache = Arc::new(UnitCache::default());
    let stdlib = test_support::repo::root().join("stdlib");
    let (_, uses, _) = compile_facts(Some(&cache), &entry, &stdlib, 1, false);
    let refused = cache.refused_bodies();

    assert!(uses.body_built > 20, "{uses:?}");

    // `file_close` and `free_runtime_context` name a foreign library, `md5_block` and
    // `scaled_round` take the address of a table, and `leading_digits` runs code of the library
    // while it is checked.
    for name in [
        "file_close",
        "free_runtime_context",
        "md5_block",
        "scaled_round",
        "leading_digits",
    ] {
        assert!(!refused.iter().any(|r| r == name), "{name} is refused");
    }
}

#[test]
fn a_body_that_needs_another_lowered_inside_it_is_kept_with_the_inner_one() {
    // `outer` runs `twice` while it is checked, which lowers `twice` and `inner` inside it; `inner`
    // takes the address of a table, and the three are stored with their own logs.
    let library = "TABLE :: u8.[1, 2, 3];\n\
        inner :: (x: s64) -> s64 { p := *TABLE[0]; return x + cast(s64) <<p; }\n\
        twice :: (x: s64) -> s64 { return inner(x) * 2; }\n\
        outer :: () -> s64 { return #run twice(3); }\n\
        user :: (x: s64) -> s64 { return twice(x) + outer(); }\n";
    let program = "#import \"Mini\";\nmain :: () { a := user(1); }\n";
    let (cold, warm, _) = kept_mini_bodies_make_what_source_makes(
        library,
        program,
        &["inner", "twice", "outer", "user"],
    );

    assert!(cold.body_built >= 4, "{cold:?}");
    assert!(warm.body_hit >= 4, "{warm:?}");
}

#[test]
fn bodies_naming_a_type_descriptor_or_a_default_image_are_kept_and_make_them_again() {
    let library = "Point :: struct { x: s64 = 3; y: s64 = 4; }\n\
        make :: () -> Point { p: Point; return p; }\n\
        describe :: () -> *Type_Info { return type_info(Point); }\n";
    let program = "#import \"Mini\";\nmain :: () { a := make(); b := describe(); }\n";
    let (cold, warm, _) =
        kept_mini_bodies_make_what_source_makes(library, program, &["make", "describe"]);

    assert!(cold.body_built >= 2, "{cold:?}");
    assert!(warm.body_hit >= 2, "{warm:?}");
}

#[test]
fn a_run_of_generated_code_is_kept_and_answered_like_a_short_one() {
    let dir = test_support::TempDir::new("unit-bodies-big-run");
    let entry = dir.join("program.jai");
    let steps = "    x += 1;\n".repeat(3000);
    let big = format!("#import \"Basic\";\n#run {{\n    x := 0;\n{steps}}}\nmain :: () {{}}\n");
    let stdlib = test_support::repo::root().join("stdlib");

    std::fs::write(&entry, big).unwrap();

    let cache = Arc::new(UnitCache::default());
    let (_, first, _) = compile_facts(Some(&cache), &entry, &stdlib, 1, false);
    let (_, second, _) = compile_facts(Some(&cache), &entry, &stdlib, 1, false);

    assert!(first.run_built > 0, "{first:?}");
    assert!(second.run_hit > first.run_hit, "{second:?}");
}

#[test]
fn a_body_written_in_inserted_text_is_kept_by_the_text() {
    let library = "#insert \"made :: (x: s64) -> s64 { return x + 3; }\";\n\
        user :: (x: s64) -> s64 { return made(x) * 2; }\n";
    let program = "#import \"Mini\";\nmain :: () { a := user(1); }\n";
    let (cold, warm, _) =
        kept_mini_bodies_make_what_source_makes(library, program, &["made", "user"]);

    assert!(cold.body_built >= 2, "{cold:?}");
    assert!(warm.body_hit >= 2, "{warm:?}");
}

#[test]
fn a_second_process_reads_what_the_first_one_kept() {
    use jaic::sema::unit_cache::disk::DiskStore;

    let dir = test_support::TempDir::new("unit-bodies-disk");
    let entry = dir.join("program.jai");
    let root = dir.join("cache");
    let stdlib = test_support::repo::root().join("stdlib");
    let open = || {
        let cache = Arc::new(UnitCache::default());

        cache.attach_disk(DiskStore::open(&root, 1, "test", 1, 1 << 28).unwrap(), 1);
        cache
    };

    std::fs::write(&entry, HELLO).unwrap();

    let first = open();
    let (cold, cold_uses, _) = compile_facts(Some(&first), &entry, &stdlib, 1, false);

    first.flush_disk(&[]);
    assert_eq!(cold_uses.hit, 0);

    // A cache with nothing in memory, as another process has.
    let second = open();
    let (warm, uses, _) = compile_facts(Some(&second), &entry, &stdlib, 1, false);

    assert!(uses.hit > 0 && uses.miss == 0, "{uses:?}");
    assert!(uses.body_hit > 0, "{uses:?}");
    assert_eq!(cold.len(), warm.len());

    for (a, b) in cold.iter().zip(&warm) {
        assert_eq!(a, b, "function {:x} differs", a.0);
    }
}

#[test]
fn units_kept_as_far_as_a_compile_resolved_them_list_the_code_source_lists() {
    let dir = test_support::TempDir::new("unit-bodies-resolved");
    let entry = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");
    let run = |cache: Option<&Arc<UnitCache>>| {
        let mut options = Options::host();

        options.import_paths = vec![stdlib.clone()];
        options.set_stdlib(&NativeFs, &stdlib);
        options.unit_cache = cache.cloned();

        let mut compiler = Compiler::new(options, Arc::new(Epoch(AtomicU64::new(1))));

        compiler
            .begin_sources(&[ProgramSource::File(entry.clone())])
            .and_then(|()| compiler.finish_program())
            .expect("the program compiles");

        if cache.is_some() {
            // Every unit of the compile, as far as the compile went.
            compiler.fill_unit_cache_as_resolved(1);
        }

        compiler
            .prepare_compiled_output()
            .expect("the output is prepared");

        let uses = compiler.unit_uses;

        (listings(&compiler), uses)
    };

    std::fs::write(&entry, HELLO).unwrap();

    let (cold, _) = run(None);
    let cache = Arc::new(UnitCache::default());

    run(Some(&cache));

    let (warm, uses) = run(Some(&cache));

    assert!(uses.hit > 0, "{uses:?}");
    assert_eq!(cold.len(), warm.len());

    for (a, b) in cold.iter().zip(&warm) {
        assert_eq!(a, b, "function {:x} differs", a.0);
    }
}

#[test]
fn the_programs_own_bodies_are_kept_for_a_compile_of_the_same_program() {
    let dir = test_support::TempDir::new("unit-bodies-own");
    let entry = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");
    let program = |extra: &str| {
        format!(
            "#import \"Basic\";\n{extra}main :: () {{ x := add(1, 2); print(\"%\\n\", twice(x)); }}\n"
        )
    };
    let helpers = "add :: (a: s64, b: s64) -> s64 { return a + b; }\n\
                   twice :: (a: s64) -> s64 { return a * 2; }\n";
    let hits = |source: &str| {
        std::fs::write(&entry, source).unwrap();

        let cache = Arc::new(UnitCache::default());

        compile_facts(Some(&cache), &entry, &stdlib, 1, false);

        let (_, uses, _) = compile_facts(Some(&cache), &entry, &stdlib, 1, false);

        uses.body_hit
    };

    // Two procedures of the program's own are kept besides what hello keeps of the library.
    let with = hits(&program(helpers));
    let none = hits("#import \"Basic\";\nmain :: () { print(\"%\\n\", 3); }\n");

    assert!(
        with >= none + 2,
        "{with} hits with two procedures of its own, {none} without"
    );
}
