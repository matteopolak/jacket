//! A library unit kept in memory is declared from when the library is unchanged.
//! Ours: when jaic reuses a stored unit and when it declares the library again.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use jaic::sema::FileSystem;
use jaic::sema::unit_cache::{UnitCache, UnitUses, export_unit_with, loaded_units};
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

const PROGRAM: &str = "#import \"Basic\";\n\
    main :: () { print(\"hi\\n\"); x: s64 = \"not a number\"; }\n";

struct Run {
    uses: UnitUses,
    answer: String,
}

/// Compiles the program, then fills the cache from what it declared from source.
fn run(fs: &Arc<Epoch>, cache: &Arc<UnitCache>, dir: &Path) -> Run {
    let entry = dir.join("program.jai");
    let stdlib = test_support::repo::root().join("stdlib");
    let mut options = Options::host();

    std::fs::write(&entry, PROGRAM).unwrap();
    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    options.unit_cache = Some(cache.clone());

    let mut compiler = Compiler::new(options, fs.clone());
    let answer = compiler
        .begin_sources(&[ProgramSource::File(entry)])
        .and_then(|()| compiler.finish_program())
        .err()
        .map(|e| e.message.clone())
        .unwrap_or_default();

    compiler.fill_unit_cache();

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

#[test]
fn a_procedure_with_a_plain_header_and_a_body_is_kept_as_a_stub() {
    use jaic::sema::unit_cache::records::StatementKind;

    let dir = test_support::TempDir::new("unit-memory-stubs");
    let fs = Arc::new(Epoch(AtomicU64::new(1)));
    let cache = Arc::new(UnitCache::default());

    run(&fs, &cache, &dir);

    let (mut stubs, mut read) = (0, 0);

    for (_, records) in cache.kept() {
        for file in &records.files {
            for statement in &file.statements {
                match (&statement.stub, statement.kind) {
                    (Some(_), _) => stubs += 1,
                    (None, StatementKind::Declaration) => read += 1,
                    _ => {}
                }
            }
        }
    }

    // What is read again from its range costs a parse each time the library is declared from
    // memory: only what has to be (notes, polymorphic and foreign procedures, variables).
    assert!(stubs > 1000, "{stubs} stubs");
    assert!(read < 300, "{read} declarations read again, {stubs} stubs");
}
