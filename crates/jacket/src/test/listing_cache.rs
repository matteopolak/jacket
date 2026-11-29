//! The cache of a root's test listing: the tests the Discovery plugin found, kept between runs.
//!
//! Listing a root compiles it in the interpreter, which costs most of a `--check-only` or
//! `--list` run, and nothing in the listing depends on the target OS or the part of a split:
//! `jacket test --check-only --os windows` after `--os linux` would find the same tests.
//!
//! An entry is a JSON file next to the program's dependency list ([`super::deps_store`]), named
//! like it with the extension `listing`, so it is named by the same inputs: the compiler, the
//! standard library, the flags, the root's flags and the program's text (which names its test
//! files). It holds the records the listing needs and the hash of every source file the compile
//! read. It is used only while the dependency list still exists and every one of those files
//! hashes the same. A file changed, added to the test files or removed is a miss, as is a
//! compiler that changed (it is part of the name).
//!
//! A file that changed while the compile ran, or not long before, is not trusted: the entry is
//! not written, so the next run lists again.
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::deps_store;
use crate::upgrade::checksum;

/// A file whose modification time is within this much of the start of the compile may have been
/// read before or after a change that left the same time (file systems keep whole seconds).
const SETTLE: Duration = Duration::from_secs(2);

/// The records a listing is made of: what the cache keeps of the plugin's output.
const KEPT: [&str; 3] = ["manifest", "case", "discovered"];

#[derive(Serialize, Deserialize)]
struct Entry {
    /// Each file the compile read and the SHA-256 of its text.
    files: Vec<(String, String)>,
    records: Vec<Vec<String>>,
}

/// Where the listing for the dependency list `deps` is kept.
fn path_of(deps: &Path) -> std::path::PathBuf {
    deps.with_extension(EXTENSION)
}

/// The extension of a listing entry.
pub(super) const EXTENSION: &str = "listing";

/// The records of the listing kept for the program whose dependency list is `deps`, when
/// nothing it read has changed since. `root` is the generated file that loads the tests: its
/// text is part of the name, and its folder is gone by the next run.
pub(super) fn load(deps: &Path, root: &Path) -> Option<Vec<Vec<String>>> {
    let path = path_of(deps);
    let entry: Entry = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    let listed = deps_store::read(deps).ok()??;
    let root = absolute(root);

    // The files the compile read are the ones fingerprinted: a list that differs is another
    // compile's.
    let expected: Vec<&String> = listed.iter().filter(|file| **file != root).collect();
    let kept: Vec<&String> = entry.files.iter().map(|(file, _)| file).collect();

    if expected != kept {
        return None;
    }

    for (file, hash) in &entry.files {
        if checksum::sha256_file(Path::new(file)).ok().as_deref() != Some(hash) {
            return None;
        }
    }

    // Reading counts as use, so pruning keeps the entries a run still asks for.
    if let Ok(file) = std::fs::File::options().write(true).open(&path) {
        let _ = file.set_modified(SystemTime::now());
    }

    Some(entry.records)
}

/// Keeps `records`, the listing a compile that started at `started` made, for the program whose
/// dependency list `deps` it wrote. Nothing is kept when a file could have changed during the
/// compile or a file cannot be read; a cache that cannot be written is only a missing cache.
pub(super) fn store(deps: &Path, root: &Path, records: &[Vec<String>], started: SystemTime) {
    let path = path_of(deps);
    let _ = std::fs::remove_file(&path);
    let Ok(Some(listed)) = deps_store::read(deps) else {
        return;
    };
    let root = absolute(root);
    let mut files = Vec::new();

    for file in listed.into_iter().filter(|file| *file != root) {
        let Ok(modified) = std::fs::metadata(&file).and_then(|meta| meta.modified()) else {
            return;
        };

        if modified + SETTLE > started {
            return;
        }

        let Ok(hash) = checksum::sha256_file(Path::new(&file)) else {
            return;
        };

        files.push((file, hash));
    }

    let entry = Entry {
        files,
        records: records
            .iter()
            .filter(|fields| KEPT.contains(&fields[0].as_str()))
            .cloned()
            .collect(),
    };
    let Ok(text) = serde_json::to_vec(&entry) else {
        return;
    };
    // Through a rename, so a reader never sees half an entry.
    let mut temporary = path.as_os_str().to_owned();

    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = std::path::PathBuf::from(temporary);

    if std::fs::write(&temporary, text).is_err() || std::fs::rename(&temporary, &path).is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
}

/// `path` as the compiler writes it in a dependency list.
fn absolute(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        dir: test_support::TempDir,
        deps: std::path::PathBuf,
        root: std::path::PathBuf,
        source: std::path::PathBuf,
    }

    /// A dependency list naming the generated `root` and one `source`, as a compile writes it,
    /// with the source modified long ago.
    fn setup(name: &str) -> Setup {
        let dir = test_support::TempDir::new(name);

        std::fs::create_dir_all(&dir).unwrap();
        let (root, source, deps) = (
            dir.join("tests.jai"),
            dir.join("a.jai"),
            dir.join("one.deps"),
        );

        std::fs::write(&root, "#load \"a.jai\";").unwrap();
        std::fs::write(&source, "a :: 1;").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_hours(1))
            .unwrap();
        std::fs::write(
            &deps,
            format!("{}\n{}\n", absolute(&source), absolute(&root)),
        )
        .unwrap();
        Setup {
            dir,
            deps,
            root,
            source,
        }
    }

    fn records() -> Vec<Vec<String>> {
        let record = |fields: &[&str]| fields.iter().map(ToString::to_string).collect();

        vec![
            record(&["manifest", "test", "a", "/p/a.jai", "3"]),
            record(&["source", "generated code"]),
            record(&["discovered"]),
        ]
    }

    #[test]
    fn a_listing_is_found_again_until_a_file_it_read_changes() {
        let s = setup("listing-cache-hit");

        store(&s.deps, &s.root, &records(), SystemTime::now());
        let found = load(&s.deps, &s.root).expect("a hit");

        assert_eq!(found.len(), 2, "only the records a listing uses: {found:?}");
        assert_eq!(found[0][2], "a");
        std::fs::write(&s.source, "a :: 2;").unwrap();
        assert!(load(&s.deps, &s.root).is_none(), "the file changed");
        drop(s.dir);
    }

    #[test]
    fn a_listing_needs_its_dependency_list() {
        let s = setup("listing-cache-deps");

        store(&s.deps, &s.root, &records(), SystemTime::now());
        std::fs::remove_file(&s.deps).unwrap();
        assert!(load(&s.deps, &s.root).is_none());
    }

    #[test]
    fn a_dependency_list_of_another_compile_is_a_miss() {
        let s = setup("listing-cache-list");

        store(&s.deps, &s.root, &records(), SystemTime::now());
        let other = s.dir.join("b.jai");

        std::fs::write(&other, "b :: 1;").unwrap();
        std::fs::write(
            &s.deps,
            format!(
                "{}\n{}\n{}\n",
                absolute(&s.source),
                absolute(&other),
                absolute(&s.root)
            ),
        )
        .unwrap();
        assert!(
            load(&s.deps, &s.root).is_none(),
            "a file the compile read now"
        );
    }

    #[test]
    fn a_file_changed_during_the_compile_keeps_nothing() {
        let s = setup("listing-cache-race");
        let started = SystemTime::now() - Duration::from_hours(2);

        store(&s.deps, &s.root, &records(), started);
        assert!(load(&s.deps, &s.root).is_none(), "modified after the start");
    }

    #[test]
    fn a_failed_compile_leaves_no_listing_behind() {
        let s = setup("listing-cache-stale");

        store(&s.deps, &s.root, &records(), SystemTime::now());
        std::fs::remove_file(&s.deps).unwrap();
        store(&s.deps, &s.root, &records(), SystemTime::now());
        assert!(!path_of(&s.deps).exists());
    }
}
