//! Working out the entry programs of a workspace reads a folder once, not once per file in it:
//! the expected-output files a test program may have beside it are looked up in the folder's
//! listing. Scanning a project's files is shared out over threads; the names found are the same
//! whichever finishes first. These are call counts and results, not timings.
use std::path::Path;
use std::sync::Arc;

use jai_language_server::{JsonSession, Limits, Session};
use jaic::sema::{FileSystem, NativeFs};
use jaic::shared::Lock;
use serde_json::json;
use test_support::lsp::{environment, project, uri_of};

/// Counts the lookups of expected-output files.
#[derive(Default)]
struct Counting(Lock<usize>);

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
    let fs = Arc::new(Counting::default());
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

/// More files than one batch of the parallel scan holds, each with a name of its own.
#[test]
fn workspace_symbols_find_every_file_of_a_large_project() {
    const FILES: usize = 600;
    let files: Vec<(String, String)> = (0..FILES)
        .map(|n| {
            (
                format!("lib/part_{n}.jai"),
                format!("part_symbol_{n} :: () {{}}\n"),
            )
        })
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let dir = project("large-project", &files);
    let mut names = Vec::new();

    for _ in 0..2 {
        let mut session = Session::with_environment(Limits::default(), environment());

        session.set_workspace_folders(vec![dir.path().to_path_buf()]);
        names.push(
            session
                .workspace_symbols("part_symbol_")
                .into_iter()
                .map(|symbol| format!("{} {:?}", symbol.name, symbol.location.range))
                .collect::<Vec<_>>(),
        );
    }

    assert_eq!(names[0].len(), FILES);
    assert_eq!(names[0], names[1]);
}
