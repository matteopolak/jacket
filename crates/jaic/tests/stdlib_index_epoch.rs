//! A compile that looks the standard library up for a suggestion does not count every file of
//! it as read when the file system names an epoch for the library, and builds the index once per
//! epoch.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use jaic::sema::{Compiler, FileSystem, NativeFs, Options, ProgramSource};

/// The real file system, counting what a compile asks about, with an epoch for the library.
struct Counting {
    epoch: AtomicU64,
    asked: Arc<AtomicUsize>,
    stamps: Arc<AtomicUsize>,
}

struct Quiet;

impl FileSystem for Quiet {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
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
        Some(Arc::new(Quiet))
    }
}

fn compile_asking(epoch: u64) -> (usize, usize) {
    let asked = Arc::new(AtomicUsize::new(0));
    let stamps = Arc::new(AtomicUsize::new(0));
    let fs: jaic::sema::SharedFs = Arc::new(Counting {
        epoch: AtomicU64::new(epoch),
        asked: asked.clone(),
        stamps: stamps.clone(),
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
