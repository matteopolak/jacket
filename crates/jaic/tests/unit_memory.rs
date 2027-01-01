//! A library unit kept in memory is declared from when the library is unchanged.
//! Ours: when jaic reuses a stored unit and when it declares the library again.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use jaic::sema::FileSystem;
use jaic::sema::unit_cache::{UnitCache, UnitUses, export_unit_with, loaded_units};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::target::TargetOs;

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

const PROGRAM: &str = "#import \"Basic\";\n\
    main :: () { print(\"hi\\n\"); x: s64 = \"not a number\"; }\n";

struct Run {
    uses: UnitUses,
    answer: String,
}

/// Compiles the program, then fills the cache from what it declared from source.
fn run(fs: &Arc<Epoch>, cache: &Arc<UnitCache>, dir: &Path) -> Run {
    let stdlib = test_support::repo::root().join("stdlib");

    run_in(fs, cache, dir, &stdlib, PROGRAM, None)
}

/// [`run`] for `program` and the library found at `stdlib`, checked for `os` or this machine's.
fn run_in(
    fs: &Arc<Epoch>,
    cache: &Arc<UnitCache>,
    dir: &Path,
    stdlib: &Path,
    program: &str,
    os: Option<TargetOs>,
) -> Run {
    let entry = dir.join("program.jai");
    let stdlib = stdlib.to_path_buf();
    let mut options = Options::host();

    jaic::target::select_os_cpu(&mut options, os, None);
    std::fs::write(&entry, program).unwrap();
    // The library is found first, and the repository's stands behind it for what it does not hold.
    options.import_paths = vec![stdlib.clone(), test_support::repo::root().join("stdlib")];
    options.set_stdlib(&NativeFs, &stdlib);
    options.unit_cache = Some(cache.clone());

    let mut compiler = Compiler::new(options, fs.clone());
    let answer = compiler
        .begin_sources(&[ProgramSource::File(entry)])
        .and_then(|()| compiler.finish_program())
        .err()
        .map_or_default(|e| e.message.clone());

    compiler.fill_unit_cache(&[]);

    Run {
        uses: compiler.unit_uses,
        answer,
    }
}

#[test]
fn a_unit_kept_in_memory_is_declared_from_it_until_the_library_changes() {
    let dir = test_support::TempDir::new("unit-memory");
    let fs = Arc::new(Epoch(AtomicU64::new(1)));
    let cache = Arc::new(UnitCache::default());

    let cold = run(&fs, &cache, &dir);

    assert_eq!(cold.uses.hit, 0);
    assert!(cold.uses.built > 0, "{:?}", cold.uses);
    assert!(
        cold.answer.contains("s64"),
        "the error the program has is reported: {}",
        cold.answer
    );

    let warm = run(&fs, &cache, &dir);

    assert!(warm.uses.hit > 0, "{:?}", warm.uses);
    assert_eq!(warm.uses.hit, cold.uses.built);
    assert_eq!(
        warm.uses.miss, cold.uses.refused,
        "only what cannot be kept is read from source"
    );
    assert_eq!(
        warm.answer, cold.answer,
        "from memory it answers as from source"
    );
    assert_eq!(warm.uses.built, 0, "nothing new to keep");

    fs.0.store(2, Ordering::Relaxed);

    let after = run(&fs, &cache, &dir);

    assert_eq!(
        after.uses.hit, 0,
        "another state of the library is not served"
    );
    assert_eq!(
        after.uses.built,
        cold.uses.built,
        "{:?} {:?}",
        after.uses,
        cache.stats()
    );
    assert_eq!(after.answer, cold.answer);
    assert!(cache.stats().stale > 0);
}

#[test]
fn units_made_from_the_compile_that_declared_them_are_those_a_compile_of_each_makes() {
    let dir = test_support::TempDir::new("unit-memory-here");
    let fs = Arc::new(Epoch(AtomicU64::new(1)));
    let cache = Arc::new(UnitCache::default());
    let made = run(&fs, &cache, &dir);
    let stdlib = test_support::repo::root().join("stdlib");
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

    let units = loaded_units(options.clone(), fs.clone(), &dir.join("program.jai")).unwrap();
    let kept = cache.kept();
    let mut compared = 0;

    assert!(made.uses.built > 0, "{:?}", made.uses);

    for (entry, params) in units {
        // Alone, the unit is exported by a compile that has nothing else of the program.
        let Ok(alone) = export_unit_with(options.clone(), fs.clone(), &entry, params) else {
            continue;
        };
        let Some((_, here)) = kept.iter().find(|(_, r)| r.unit == alone.unit) else {
            continue;
        };

        assert!(**here == alone, "the records of {:?} differ", alone.unit);
        compared += 1;
    }

    assert!(compared > 5, "{compared} units compared");
}

/// [`PROGRAM`] with this target's platform module too, whose declarations are thousands.
const PLATFORM_PROGRAM: &str = "#import \"Basic\";\n\
    #if OS == .WINDOWS { #import \"Windows\"; } else #if OS == .MACOS { #import \"macOS\"; } else { #import \"Linux\"; }\n\
    main :: () { print(\"hi\\n\"); x: s64 = \"not a number\"; }\n";

/// How many declarations of the library units a compile for `os` kept have a stub, and the files
/// of those that have none.
fn declarations_kept(os: Option<TargetOs>) -> (usize, Vec<String>) {
    use jaic::sema::unit_cache::records::StatementKind;

    let dir = test_support::TempDir::new("unit-memory-stubs");
    let fs = Arc::new(Epoch(AtomicU64::new(1)));
    let cache = Arc::new(UnitCache::default());
    let stdlib = test_support::repo::root().join("stdlib");

    run_in(&fs, &cache, &dir, &stdlib, PLATFORM_PROGRAM, os);

    let (mut stubs, mut read) = (0, Vec::new());

    for (_, records) in cache.kept() {
        for file in &records.files {
            for statement in &file.statements {
                match (&statement.stub, statement.kind) {
                    (Some(_), _) => stubs += 1,
                    (None, StatementKind::Declaration) => {
                        read.push(format!("{}/{}", records.unit.path, file.path));
                    }
                    _ => {}
                }
            }
        }
    }

    (stubs, read)
}

/// What is read again from its range costs a parse each time the library is declared from
/// memory: only what has to be (notes, polymorphic and foreign procedures, variables). The
/// generated Windows API files are held to the same budget, whatever machine this runs on.
#[test]
fn most_declarations_are_kept_as_stubs() {
    for os in [None, Some(TargetOs::Windows)] {
        let (stubs, read) = declarations_kept(os);
        let generated = read
            .iter()
            .filter(|path| path.ends_with("declarations/windows.jai"))
            .count();
        let read = read.len();

        // The generated Windows files alone hold thousands: fewer means they were not loaded.
        let least = if os.is_some() {
            5000
        } else {
            1000
        };

        assert!(stubs > least, "{os:?}: {stubs} stubs");
        assert!(
            read < 300,
            "{os:?}: {read} declarations read again ({generated} of the generated Windows API \
             files), {stubs} stubs"
        );
    }
}

/// A library of its own: the prelude and one module, `Branchy`, whose platform `#if`s are nested
/// and hold the declarations the test counts, so the test does not depend on how the standard
/// library lays out its own.
fn library_with_nested_platform_ifs(root: &Path) -> PathBuf {
    let stdlib = root.join("stdlib");
    let prelude = stdlib.join("prelude");
    let module = stdlib.join("Branchy");

    std::fs::create_dir_all(&prelude).unwrap();
    std::fs::create_dir_all(&module).unwrap();

    let real = test_support::repo::root().join("stdlib/prelude");

    for file in std::fs::read_dir(real).unwrap() {
        let path = file.unwrap().path();

        if path.is_file() {
            std::fs::copy(&path, prelude.join(path.file_name().unwrap())).unwrap();
        }
    }

    let mut source = String::from("#if OS != .NONE {\n#if CPU != .KRAMPU {\n");

    for i in 0..30 {
        source += &format!("    add_{i} :: (a: s64, b: s64) -> s64 {{ return a + b + {i}; }}\n");
    }

    source += "#if ARCHITECTURE != .AVR {\n";

    for i in 0..30 {
        source += &format!("    twice_{i} :: (a: s64) -> s64 {{ return a * 2 + {i}; }}\n");
    }

    source += "    Limit :: 64;\n}\n}\n}\n";
    source += "#if CPU == .X64 {\n    Width :: 64;\n} else {\n    Width :: 32;\n}\n";
    source += "#if !(CPU == .X64) {\n    Narrow :: true;\n} else {\n    Narrow :: false;\n}\n";
    source += "#if ARCHITECTURE == .X64 || ARCHITECTURE == .ARM64 {\n    Native :: 1;\n}\n";
    source += "#if ARCHITECTURE != .X64 {\n    Other :: 1;\n}\n";
    std::fs::write(module.join("module.jai"), source).unwrap();

    stdlib
}

#[test]
fn a_platform_if_is_kept_as_the_declarations_of_the_branch_it_took() {
    use jaic::sema::unit_cache::records::StatementKind;

    let dir = test_support::TempDir::new("unit-memory-branches");
    let fs = Arc::new(Epoch(AtomicU64::new(1)));
    let cache = Arc::new(UnitCache::default());
    let stdlib = library_with_nested_platform_ifs(&dir);
    let program = "#import \"Branchy\";\n\
        main :: () { x := add_0(1, 2) + twice_0(3) + Limit + Width; }\n";

    run_in(&fs, &cache, &dir, &stdlib, program, None);

    let (mut nested_stubs, mut nested_read, mut platform_ifs) = (0, 0, Vec::new());
    let mut seen = 0;

    for (_, records) in cache.kept() {
        if !records.unit.path.starts_with("Branchy") {
            continue;
        }

        seen += 1;

        let entry = stdlib.join(&records.unit.path);

        for file in &records.files {
            let text = std::fs::read_to_string(entry.parent().unwrap().join(&file.path)).unwrap();

            for statement in &file.statements {
                let range = statement.range.start as usize..statement.range.end as usize;
                let source = text[range].trim_start();

                match (statement.kind, statement.nested, &statement.stub) {
                    (StatementKind::Declaration, 1.., Some(_)) => nested_stubs += 1,
                    (StatementKind::Declaration, 1.., None) => nested_read += 1,
                    (StatementKind::Directive, ..) if is_platform_if(source) => {
                        platform_ifs.push(source.lines().next().unwrap_or("").to_owned());
                    }
                    _ => {}
                }
            }
        }
    }

    assert_eq!(seen, 1, "the unit of the module is kept");

    // The branch a platform test took is read as the statements it holds, each told how deep it
    // was: a procedure in it keeps a stub, and what the other branch holds is not read again.
    assert!(nested_stubs > 50, "{nested_stubs} stubs inside a branch");
    assert!(
        nested_read < nested_stubs,
        "{nested_read} read again, {nested_stubs} stubs"
    );
    assert!(
        platform_ifs
            .iter()
            .all(|line| !line.starts_with("#if CPU") && !line.starts_with("#if ARCHITECTURE")),
        "{platform_ifs:?}"
    );
}

/// Whether `source` is a `#if` whose condition names only `OS`, `CPU` or `ARCHITECTURE`.
fn is_platform_if(source: &str) -> bool {
    let Some(rest) = source.strip_prefix("#if ") else {
        return false;
    };
    let condition = rest.split('{').next().unwrap_or("");

    ["OS", "CPU", "ARCHITECTURE"]
        .iter()
        .any(|name| condition.contains(name))
}
