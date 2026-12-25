//! A compile that looks the standard library up for a suggestion does not count every file of
//! it as read when the file system names an epoch for the library, and builds the index once per
//! epoch.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use jaic::sema::{Compiler, FileSystem, NativeFs, Options, ProgramSource};

/// The real file system, counting what a compile asks about, with an epoch for the library.
struct Counting {
    epoch: AtomicU64,
    asked: Arc<AtomicUsize>,
    stamps: Arc<AtomicUsize>,
    indexed: Arc<AtomicUsize>,
}

struct Quiet(Arc<AtomicUsize>);

impl FileSystem for Quiet {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.0.fetch_add(1, Ordering::Relaxed);
        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        NativeFs.is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        NativeFs.list_dir(path)
    }

    fn stamp(&self, path: &Path) -> Option<u64> {
        NativeFs.stamp(path)
    }
}

impl FileSystem for Counting {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        NativeFs.is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        NativeFs.list_dir(path)
    }

    fn stamp(&self, path: &Path) -> Option<u64> {
        self.stamps.fetch_add(1, Ordering::Relaxed);
        NativeFs.stamp(path)
    }

    fn stdlib_epoch(&self) -> Option<u64> {
        Some(self.epoch.load(Ordering::Relaxed))
    }

    fn untracked(&self) -> Option<Arc<dyn FileSystem + Send + Sync>> {
        Some(Arc::new(Quiet(self.indexed.clone())))
    }
}

fn compile_asking(epoch: u64) -> (usize, usize) {
    let asked = Arc::new(AtomicUsize::new(0));
    let stamps = Arc::new(AtomicUsize::new(0));
    let fs: jaic::sema::SharedFs = Arc::new(Counting {
        epoch: AtomicU64::new(epoch),
        asked: asked.clone(),
        stamps: stamps.clone(),
        indexed: Arc::default(),
    });
    let stdlib: PathBuf = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&*fs, &stdlib);
    let mut compiler = Compiler::new(options, fs);
    let program = "main :: () { x := sqrt(2.0); }\n";

    assert!(
        compiler
            .compile_sources(&[ProgramSource::String(program.into())])
            .is_err(),
        "sqrt is not imported"
    );
    (
        asked.load(Ordering::Relaxed),
        stamps.load(Ordering::Relaxed),
    )
}

#[test]
fn a_suggestion_does_not_read_the_whole_library() {
    let epoch = 1_000_000_007;
    let first = compile_asking(epoch);
    let second = compile_asking(epoch);

    // The library has hundreds of files; a compile reads the few it loads.
    assert_eq!(first.1, 0, "stamps for the first compile");
    assert_eq!(second.1, 0, "stamps for the next");
    assert!(first.0 < 150, "{} reads for the first compile", first.0);
    assert!(second.0 < 150, "{} reads for the next", second.0);
}

#[test]
fn the_library_index_can_be_built_before_a_suggestion_asks_for_it() {
    let indexed = Arc::new(AtomicUsize::new(0));
    let fs: jaic::sema::SharedFs = Arc::new(Counting {
        epoch: AtomicU64::new(2_000_000_011),
        asked: Arc::default(),
        stamps: Arc::default(),
        indexed: indexed.clone(),
    });
    // The process keeps one index per library path, and another test may have built it. A path
    // of the same folder that no other test uses starts with none, whatever ran before.
    let stdlib: PathBuf = test_support::repo::stdlib();
    let stdlib = stdlib.join("..").join(stdlib.file_name().unwrap());
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&*fs, &stdlib);
    let mut compiler = Compiler::new(options, fs);
    let program = "main :: () { x := sqrt(2.0); }\n";
    let found = compiler
        .compile_sources(&[ProgramSource::String(program.into())])
        .expect_err("sqrt is not imported");

    compiler.ide_prepare_name_suggestions();

    let prepared = indexed.load(Ordering::Relaxed);

    assert!(prepared > 0, "the index was not built");
    assert!(
        compiler.with_name_suggestion(&found).is_some(),
        "no suggestion for sqrt"
    );
    assert_eq!(indexed.load(Ordering::Relaxed), prepared);
}

/// A check reports many errors that no one is shown the help of, or that a later try drops.
#[test]
fn a_missing_operator_reads_the_library_only_when_its_help_is_asked_for() {
    let indexed = Arc::new(AtomicUsize::new(0));
    let fs: jaic::sema::SharedFs = Arc::new(Counting {
        epoch: AtomicU64::new(4_000_000_007),
        asked: Arc::default(),
        stamps: Arc::default(),
        indexed: indexed.clone(),
    });
    // A path no other test uses, as above: the index is not there yet.
    let stdlib: PathBuf = test_support::repo::stdlib();
    let name = stdlib.file_name().unwrap();
    let stdlib = stdlib.join("..").join(name).join("..").join(name);
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&*fs, &stdlib);
    let mut compiler = Compiler::new(options, fs);
    let program = "S :: struct { n: int; }\nmain :: () { a, b: S; c := a + b; }\n";
    let found = compiler
        .compile_sources(&[ProgramSource::String(program.into())])
        .expect_err("no overload takes S");

    assert_eq!(indexed.load(Ordering::Relaxed), 0, "read by the compile");

    assert!(compiler.with_name_suggestion(&found).is_some());
    assert!(indexed.load(Ordering::Relaxed) > 0, "not read for the help");
}

/// A compile over a file system with `epoch`, and how many library files the index was built from.
fn indexing_under(epoch: u64) -> usize {
    let indexed = Arc::new(AtomicUsize::new(0));
    let fs: jaic::sema::SharedFs = Arc::new(Counting {
        epoch: AtomicU64::new(epoch),
        asked: Arc::default(),
        stamps: Arc::default(),
        indexed: indexed.clone(),
    });
    let stdlib: PathBuf = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&*fs, &stdlib);
    let mut compiler = Compiler::new(options, fs);
    let found = compiler
        .compile_sources(&[ProgramSource::String(
            "main :: () { x := sqrt(2.0); }\n".into(),
        )])
        .expect_err("sqrt is not imported");

    compiler.ide_prepare_name_suggestions();
    assert!(compiler.with_name_suggestion(&found).is_some());
    indexed.load(Ordering::Relaxed)
}

#[test]
fn a_file_system_with_another_epoch_reuses_the_index_of_the_same_library() {
    indexing_under(3_000_000_019);

    assert_eq!(
        indexing_under(3_000_000_023),
        0,
        "the index was built again"
    );
}
