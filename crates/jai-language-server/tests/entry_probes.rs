//! Working out the entry programs of a workspace reads a folder once, not once per file in it:
//! the expected-output files a test program may have beside it are looked up in the folder's
//! listing. These are call counts, not timings.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use jai_language_server::{JsonSession, Limits};
use jaic::sema::{FileSystem, NativeFs};
use serde_json::json;
use test_support::lsp::{environment, project, uri_of};

/// Counts the lookups of expected-output files.
#[derive(Default)]
struct Counting(RefCell<usize>);

impl FileSystem for Counting {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        if path
            .extension()
            .is_some_and(|e| e == "stdout" || e == "stderr" || e == "exit")
        {
            *self.0.borrow_mut() += 1;
        }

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

#[test]
fn test_programs_are_found_from_folder_listings() {
    const PROGRAMS: usize = 40;
    let mut files = vec![
        ("main.jai".to_string(), "main :: () {}\n".to_string()),
        (
            "tests/golden/with_output.jai".to_string(),
            "main :: () {}\n".to_string(),
        ),
        ("tests/golden/with_output.stdout".to_string(), String::new()),
    ];

    for n in 0..PROGRAMS {
        files.push((
            format!("tests/plain/helper_{n}.jai"),
            "helper :: () {}\n".to_string(),
        ));
    }

    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let dir = project("entry-probes", &files);
    let fs = Rc::new(Counting::default());
    let mut env = environment();

    env.fs = fs.clone();
    let mut json = JsonSession::with_environment(Limits::default(), env);

    json.handle_json(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {}, "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}})
        .to_string(),
    )
    .unwrap();
    json.handle_json(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}).to_string())
        .unwrap();

    for _ in 0..200 {
        if !json.has_background_work() {
            break;
        }

        json.background_work().unwrap();
    }

    let lookups = *fs.0.borrow();

    assert!(
        lookups < PROGRAMS,
        "{lookups} lookups of expected-output files for {PROGRAMS} files in one folder"
    );
}
