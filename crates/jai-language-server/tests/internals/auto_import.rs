//! What the first completion of auto imports reads.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jai_language_server::{Limits, Session};
use jaic::shared::Lock;
use test_support::lsp::{end_of, environment_at, project, uri_of};

/// Every stdlib file is read once for the first completion, also the ones the program loads.
#[test]
fn first_completion_scans_each_stdlib_file_once() {
    use std::collections::BTreeMap;

    use jaic::sema::{FileSystem, NativeFs};

    #[derive(Default)]
    struct Counting(Lock<BTreeMap<PathBuf, usize>>);

    impl FileSystem for Counting {
        fn read(&self, path: &Path) -> Option<Vec<u8>> {
            *self.0.borrow_mut().entry(path.to_path_buf()).or_default() += 1;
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

        fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
            NativeFs.list_dir(path)
        }

        fn stamp(&self, path: &Path) -> Option<u64> {
            NativeFs.stamp(path)
        }

        // The library's index for suggestions is built beside the compile from files that
        // are not counted as read.
        fn untracked(&self) -> Option<Arc<dyn FileSystem + Send + Sync>> {
            Some(Arc::new(NativeFs))
        }
    }

    let dir = project(
        "scan-once",
        &[
            ("main.jai", "#import \"Used\";\nmain :: () { alp }"),
            ("stdlib/Used/module.jai", "#load \"more.jai\";"),
            ("stdlib/Used/more.jai", "used_symbol :: 1;"),
            ("stdlib/Other/module.jai", "alpha_symbol :: 2;"),
        ],
    );
    let fs = Arc::new(Counting::default());
    let mut environment = environment_at(dir.join("stdlib"), None);

    environment.fs = fs.clone();
    let mut s = Session::new(Limits::default(), environment);
    let text = "#import \"Used\";\nmain :: () { alp }";
    let uri = uri_of(&dir.join("main.jai"));

    s.open(uri.clone(), 1, text.into()).unwrap();
    let list = s.completion(&uri, end_of(text, "alp")).unwrap();

    assert!(
        list.items
            .iter()
            .any(|i| i.label == "alpha_symbol" && !i.additional_edits.is_empty())
    );
    let reads = fs.0.borrow();

    for (path, count) in reads.iter() {
        if path.starts_with(dir.join("stdlib")) && path.extension().is_some_and(|e| e == "jai") {
            assert_eq!(*count, 1, "{} read {count} times", path.display());
        }
    }

    assert!(
        reads.keys().any(|p| p.ends_with("Used/more.jai")),
        "{reads:?}"
    );
}
