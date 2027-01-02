//! Where tests are. A test root is a folder with a `tests/` directory or a `module.jai`:
//!
//! - a `.jai` file anywhere below `tests/` that ends with expected output (`//= stdout`, `//=
//!   stderr`, `//= exit CODE`) is a golden-output test, a program built and run alone; with
//!   `// test: compile_fail` on top it must instead fail to compile, with the diagnostics in its
//!   `//= stderr` section;
//! - `tests/compile_fail/*.jai` must fail to compile, with the diagnostics in its `//= stderr`
//!   section;
//! - every other `tests/*.jai` goes into one build, whose `@Test` procedures are the unit tests;
//! - the rest of the files below `tests/` are what those files `#load` or `#import`;
//! - a `.jai` file elsewhere in the root that has a `@Test` or `@Bench` procedure is a test file
//!   too. One inside a library (the nearest folder above it with a `module.jai`) is tested in that
//!   module, which the test program imports by name; any other is loaded by the test program
//!   like the files of `tests/`. Folders that hold their own `jacket.toml`, hidden folders, the
//!   files `git` ignores and the `[format] ignore` and `[lint] exclude` paths are left out.
//!
//! The roots are `[test] paths` in jacket.toml, expanded by [`expand`] (only those the current
//! directory is in, when it is in some), else the project's folder. Run from a folder below the
//! project that has its own `tests/` (or `module.jai`), `jacket test` tests that folder.
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use jacket_config::test_roots::{ignored, names_root};
use jacket_config::{PathPattern, relative_text};

#[derive(Debug)]
pub(super) struct Root {
    pub dir: PathBuf,
    /// The name tests of this root are prefixed with when several roots run (`Bit_Array`).
    pub label: String,
    /// A library (`module.jai`): its parent folder is an import folder, so the tests can
    /// `#import` it by name.
    pub library: bool,
    pub unit: Vec<PathBuf>,
    /// Libraries (a folder with a `module.jai`) whose own files hold `@Test` or `@Bench`
    /// procedures: the test program imports each by name.
    pub modules: Vec<Module>,
    pub golden: Vec<PathBuf>,
    pub compile_fail: Vec<PathBuf>,
    /// What `jacket bench` builds: `benches/*.jai`, and the `tests/*.jai` that hold a `@Bench`.
    pub bench: Vec<PathBuf>,
    /// The name a program imports the library by: its path in the standard library
    /// (`Extensions/Testing`), else its folder's name, found through `-import_dir`.
    pub module: String,
    /// A library's doc tests.
    pub docs: Vec<super::doctest::Block>,
    /// Unit test files taken out of `unit` because a setup they need failed under
    /// `--allow-missing-prerequisites`, each with the reason they are skipped.
    pub unavailable: Vec<(PathBuf, String)>,
}

/// What the search for tests beside the code leaves out: paths of the project that its config
/// ignores.
pub(super) struct Scan<'a> {
    pub project: &'a Path,
    /// Patterns relative to `project`.
    pub ignore: &'a [PathPattern],
}

/// A library whose files hold tests beside its code.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Module {
    /// The name a program imports it by.
    pub name: String,
    /// The folder that holds the library, for `-import_dir`; none inside the standard library.
    pub import_dir: Option<PathBuf>,
    /// The files of the library with a `@Test` or `@Bench`, sorted.
    pub files: Vec<PathBuf>,
    /// Whether one of them has a `@Bench`.
    pub bench: bool,
}

/// Whether `text` has a `@Test` (first) or a `@Bench` (second) note, not counting comments and
/// strings. Text that names neither anywhere is answered without scanning.
///
/// ```ignore
/// assert_eq!(notes_in("t :: () @Test {}\n// @Bench"), (true, false));
/// ```
pub(super) fn notes_in(text: &str) -> (bool, bool) {
    if !jaic::test_notes::mentions_test_notes(text) {
        return (false, false);
    }

    let bytes = text.as_bytes();
    let (mut test, mut bench) = (false, false);
    let mut i = 0;
    let word = |at: usize| {
        bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count()
    };

    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += bytes[i..]
                    .iter()
                    .position(|b| *b == b'\n')
                    .unwrap_or(bytes.len() - i);
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let mut depth = 1;

                i += 2;

                while i < bytes.len() && depth > 0 {
                    if bytes[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if bytes[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'"' => {
                i += 1;

                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' {
                        2
                    } else {
                        1
                    };
                }

                i += 1;
            }
            b'#' if bytes[i..].starts_with(b"#string") => {
                // `#string TAG`, up to the line that is TAG.
                let mut at = i + 7;

                while bytes.get(at) == Some(&b' ') {
                    at += 1;
                }

                let tag = &text[at..at + word(at)];

                at += tag.len();
                let end = if tag.is_empty() {
                    None
                } else {
                    text[at..].find(&format!("\n{tag}"))
                };

                i = end.map_or(bytes.len(), |e| at + e + 1 + tag.len());
            }
            b'@' => {
                let name = &text[i + 1..i + 1 + word(i + 1)];

                match jaic::test_notes::test_or_bench(name) {
                    Some(false) => test = true,
                    Some(true) => bench = true,
                    None => {}
                }

                i += 1 + name.len();
            }
            _ => i += 1,
        }
    }

    (test, bench)
}

/// The folders among jaic `flags` that `-import_dir` and `-I` name, as they are on disk. What
/// counts as an option is the compiler's: see `jaic_cli_args::arguments::import_dirs`.
pub(crate) fn import_folders(flags: &[String]) -> Vec<PathBuf> {
    jaic_cli_args::arguments::import_dirs(flags)
        .iter()
        .map(|dir| super::watch::canonical(dir))
        .filter(|folder| folder.is_dir())
        .collect()
}

/// The `.jai` files below `dir` at any depth (`tests/` helper folders included), sorted.
fn jai_files_below(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];

    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();

            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "jai") {
                files.push(path);
            }
        }
    }

    files.sort();
    files
}

/// Whether the file's top comment block holds `// test: compile_fail` (or `compile_fail(text)`).
fn marked_compile_fail(source: &Path) -> bool {
    let text = std::fs::read_to_string(source).unwrap_or_default();

    super::options::header_notes(&text)
        .iter()
        .any(|n| n == "compile_fail" || n.starts_with("compile_fail("))
}

fn jai_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "jai"))
        .collect();

    files.sort();
    files
}

/// `dir`'s path below `stdlib`, with `/` separators, when it is there.
fn module_name(dir: &Path, stdlib: &Path) -> Option<String> {
    let dir = jaic::canonicalize(dir).ok()?;
    let below = dir.strip_prefix(jaic::canonicalize(stdlib).ok()?).ok()?;
    let parts: Vec<String> = below
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();

    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Whether the module is one of the standard library's private ones (`internal/hash`): a program
/// cannot import it, so its examples run through the public module that loads it.
fn is_private(module: &str) -> bool {
    module.split('/').next() == Some("internal")
}

/// Whether the file has a procedure with a `@Bench` note.
fn holds_bench(source: &Path) -> bool {
    std::fs::read(source).is_ok_and(|bytes| notes_in(&String::from_utf8_lossy(&bytes)).1)
}

/// The files below `dir` that hold a `@Test` or `@Bench` outside `tests/` and `benches/`, each
/// with whether it has a `@Bench`: every `.jai` file that git does not ignore (all of them
/// outside a git work tree) except those of hidden folders, folders with a `jacket.toml` of their
/// own, and the paths `ignore` matches (relative to `project`).
fn files_with_notes(dir: &Path, project: &Path, ignore: &[PathPattern]) -> Vec<(PathBuf, bool)> {
    let mut prune = |path: &Path| {
        let name = path.file_name().and_then(|n| n.to_str());
        let relative = relative_text(path, project);

        (path.is_dir() && path != dir && path.join("jacket.toml").is_file())
            || (path.parent() == Some(dir) && matches!(name, Some("tests" | "benches")))
            || ignore.iter().any(|i| i.is_match(&relative))
            || ignored(ignore, &relative)
    };
    let files = match jaic::paths::jai_files_in_git(dir, &mut prune) {
        Ok(Some(files)) => files,
        _ => jaic::paths::jai_files_under(dir, &mut prune),
    };

    files
        .into_iter()
        .filter_map(|file| {
            // A file that cannot be read is kept: building it says why.
            let (test, bench) = match std::fs::read(&file) {
                Ok(bytes) => notes_in(&String::from_utf8_lossy(&bytes)),
                Err(_) => (true, false),
            };

            (test || bench).then_some((file, bench))
        })
        .collect()
}

/// The library `file` is part of, if any: its nearest folder, up to `root`, with a `module.jai`.
fn owning_library(file: &Path, root: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("module.jai").is_file())
        .map(Path::to_path_buf)
}

/// Whether the file is a golden test (see [`jaic::test_notes::is_golden`]).
pub(super) fn is_golden(source: &Path) -> bool {
    jaic::test_notes::is_golden(&std::fs::read_to_string(source).unwrap_or_default())
}

/// Gives every doc test of the library in `dir` the notes of the `// test:` lines that open its
/// `module.jai`, so a library with no wasm target needs `skip_on(.WASM)` once, not on each example.
fn apply_module_notes(dir: &Path, docs: &mut [super::doctest::Block]) {
    let source = std::fs::read_to_string(dir.join("module.jai")).unwrap_or_default();

    for note in super::options::header_notes(&source) {
        for block in docs.iter_mut() {
            if let Err(problem) = block.options.apply(&note) {
                block
                    .problems
                    .push(problem.replace("note `@", "module note `"));
            }
        }
    }
}

impl Root {
    /// The folder as `jacket test --list` shows it from `cwd`, with `(library)` for a library.
    pub(super) fn shown(&self, cwd: &Path) -> String {
        let dir = jaic::display_path_from(cwd, &self.dir);

        if self.library {
            format!("{dir} (library)")
        } else {
            dir
        }
    }

    /// `seen` holds the files earlier roots read doc tests from; a file is read for one root.
    pub(super) fn read(
        dir: PathBuf,
        stdlib: &Path,
        jaic: &Path,
        flags: &[String],
        seen: &mut BTreeSet<PathBuf>,
        doc_tests: bool,
        scan: &Scan<'_>,
    ) -> Result<Root, String> {
        let tests = dir.join("tests");
        let compile_dir = tests.join(jaic::test_notes::COMPILE_FAIL_DIR);
        let (mut unit, mut golden) = (Vec::new(), Vec::new());
        let mut compile_fail = jai_files(&compile_dir);

        for file in jai_files_below(&tests) {
            if file.starts_with(&compile_dir) {
                continue;
            }

            if !is_golden(&file) {
                if file.parent() == Some(tests.as_path()) {
                    unit.push(file);
                }
            } else if marked_compile_fail(&file) {
                compile_fail.push(file);
            } else {
                golden.push(file);
            }
        }

        let label = dir
            .file_name()
            .map_or_else(|| "tests".into(), |n| n.to_string_lossy().into_owned());
        let library = dir.join("module.jai").is_file();
        let module = module_name(&dir, stdlib).unwrap_or_else(|| label.clone());
        let mut docs = if library && doc_tests && !is_private(&module) {
            super::doctest::blocks(&dir, &module, (jaic, stdlib), flags, seen)?
        } else {
            Vec::new()
        };

        apply_module_notes(&dir, &mut docs);
        let mut bench = jai_files(&dir.join("benches"));

        bench.extend(unit.iter().filter(|file| holds_bench(file)).cloned());

        let mut modules: Vec<Module> = Vec::new();

        for (file, has_bench) in files_with_notes(&dir, scan.project, scan.ignore) {
            let Some(library) = owning_library(&file, &dir) else {
                unit.push(file.clone());

                if has_bench {
                    bench.push(file);
                }

                continue;
            };
            let in_stdlib = module_name(&library, stdlib);
            let name = if library == dir {
                module.clone()
            } else {
                in_stdlib.clone().unwrap_or_else(|| {
                    library
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                })
            };

            let import_dir = if library == dir || in_stdlib.is_some() {
                None
            } else {
                library.parent().map(Path::to_path_buf)
            };

            // Libraries with one folder name in different places are each their own.
            match modules
                .iter_mut()
                .find(|m| m.name == name && m.import_dir == import_dir)
            {
                Some(found) => {
                    found.bench |= has_bench;
                    found.files.push(file);
                }
                None => modules.push(Module {
                    import_dir,
                    name,
                    bench: has_bench,
                    files: vec![file],
                }),
            }
        }

        Ok(Root {
            modules,
            dir,
            label,
            library,
            unit,
            golden,
            compile_fail,
            bench,
            module,
            docs,
            unavailable: Vec::new(),
        })
    }

    /// Forgets the unit and benchmark files whose header notes (`only`, `skip_on`, `needs`)
    /// exclude `target`, so nothing builds a file that cannot compile there. Golden and
    /// compile-fail tests are not built until they run, and are skipped by their own notes.
    pub(super) fn drop_excluded(&mut self, target: &super::options::Target, have: &[String]) {
        let runs = |file: &PathBuf| {
            let source = std::fs::read_to_string(file).unwrap_or_default();
            let notes = super::options::header_notes(&source);
            let (options, _) = super::options::TestOptions::default().with_notes(&notes);

            // `needs` asks what the machine has, which only a run knows.
            jaic::test_notes::file_skip_reason(&source, target).is_none()
                && options.needs.iter().all(|need| have.contains(need))
        };

        self.unit.retain(&runs);
        self.bench.retain(&runs);

        for module in &mut self.modules {
            module.files.retain(&runs);
        }

        self.modules.retain(|module| !module.files.is_empty());
    }

    pub(super) fn is_empty(&self) -> bool {
        self.unit.is_empty()
            && self.modules.is_empty()
            && self.golden.is_empty()
            && self.compile_fail.is_empty()
            && self.docs.is_empty()
            && self.bench.is_empty()
    }
}

/// Whether `dir` holds tests: a `tests/` folder, or a library's `module.jai`.
fn is_test_root(dir: &Path) -> bool {
    dir.join("tests").is_dir() || dir.join("module.jai").is_file()
}

/// The folders `[test] paths` names, as absolute paths under `project`, sorted.
///
/// A path that leads out of the project is an error. A plain path is that folder. A pattern is every test root it matches exactly, found below
/// its plain leading folders. The walk skips hidden entries, `tests/` folders, and folders
/// `ignore` matches (paths relative to `project`).
pub(super) fn expand(
    patterns: &[String],
    project: &Path,
    ignore: &[PathPattern],
) -> Result<Vec<PathBuf>, String> {
    let mut found = BTreeSet::new();

    for text in patterns {
        let pattern = PathPattern::new(text).map_err(|e| e.to_string())?;

        if !stays_inside(project, pattern.literal_prefix()) {
            return Err(format!(
                "`{text}` is outside the project\nhelp: name folders of the project at {}",
                project.display()
            ));
        }

        if pattern.is_literal() {
            found.insert(project.join(text));
            continue;
        }

        let base = project.join(pattern.literal_prefix());
        let mut pending = vec![base];

        while let Some(dir) = pending.pop() {
            if is_test_root(&dir) && names_root(&pattern, project, &dir) {
                found.insert(dir.clone());
            }

            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let path = entry.path();

                if name.starts_with('.')
                    || name == "tests"
                    || !entry.file_type().is_ok_and(|t| t.is_dir())
                    || ignored(ignore, &relative_text(&path, project))
                {
                    continue;
                }

                pending.push(path);
            }
        }
    }

    Ok(found.into_iter().collect())
}

/// Whether `path`, taken from the folder `project`, names something in it: `.` and `..` are
/// followed as written, not through links.
fn stays_inside(project: &Path, path: &str) -> bool {
    let mut at = PathBuf::new();

    for part in project.join(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                at.pop();
            }
            part => at.push(part),
        }
    }

    at.starts_with(project)
}

/// The nearest folder from `cwd` up to, but not including, `project` that holds tests of its own
/// (a `tests/` folder or a `module.jai`), so `jacket test` in an example folder tests that folder.
fn enclosing_root(cwd: &Path, project: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .take_while(|dir| *dir != project && dir.starts_with(project))
        .find(|dir| is_test_root(dir))
        .map(Path::to_path_buf)
}

/// The roots to test: `explicit` folders if any, else `[test] paths` (narrowed to those `cwd` is
/// in, when it is in some), else the folder below `project` that `cwd` is in and that has tests
/// of its own, else all of `[test] paths`, else `project`.
pub(super) fn roots(
    explicit: &[PathBuf],
    configured: &[PathBuf],
    project: &Path,
    cwd: &Path,
) -> Vec<PathBuf> {
    if !explicit.is_empty() {
        return explicit.iter().map(|p| cwd.join(p)).collect();
    }

    let inside: Vec<PathBuf> = configured
        .iter()
        .filter(|root| cwd.starts_with(root))
        .cloned()
        .collect();

    if inside.is_empty() {
        if let Some(own) = enclosing_root(cwd, project) {
            return vec![own];
        }

        if configured.is_empty() {
            return vec![project.to_path_buf()];
        }

        return configured.to_vec();
    }

    // The innermost: inside `A/B` of roots `A` and `A/B`, only `A/B` runs.
    inside
        .iter()
        .filter(|root| {
            !inside
                .iter()
                .any(|other| other != *root && other.starts_with(root))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_not_utf8_still_has_its_tests_found() {
        let dir = test_support::TempDir::new("discover-latin1");

        std::fs::write(dir.join("a.jai"), b"// caf\xe9\nf :: () {} @test\n").unwrap();
        let found = files_with_notes(dir.path(), dir.path(), &[]);

        assert_eq!(found, [(dir.join("a.jai"), false)]);
    }

    #[test]
    fn a_path_that_leaves_the_project_is_refused() {
        let project = std::env::temp_dir().join("jacket-outside/project");

        for path in ["..", "../other", "lib/../../other", "../*", "/elsewhere"] {
            let error = expand(&[path.to_string()], &project, &[]).unwrap_err();

            assert!(error.contains("outside the project"), "{path}: {error}");
        }

        for path in [".", "lib", "lib/../src", "../project/lib"] {
            assert!(expand(&[path.to_string()], &project, &[]).is_ok(), "{path}");
        }
    }

    #[test]
    fn notes_count_only_in_code() {
        assert_eq!(
            notes_in("t :: () {} @test\nb :: () {} @bench"),
            (true, true)
        );
        assert_eq!(
            notes_in("// @test\n/* a /* @bench */ @test */\n"),
            (false, false)
        );
        assert_eq!(notes_in("s :: \"a @test \\\" @bench\";"), (false, false));
        assert_eq!(
            notes_in("#string END\n@test\nEND\nt :: () {} @test"),
            (true, false)
        );
        assert_eq!(notes_in("t :: () {} @tested @benchmark"), (false, false));
        assert_eq!(
            notes_in("t :: () {} @Test\nb :: () {} @Bench"),
            (true, true)
        );
        assert_eq!(notes_in("no notes"), (false, false));
    }

    #[test]
    fn module_notes_reach_every_doc_test_of_the_library() {
        let dir = std::env::temp_dir().join(format!("jacket-module-notes-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("module.jai"),
            "// Docs.\n\n// test: skip_on(.WASM) bogus_note\n\nf :: () {}\n",
        )
        .unwrap();
        let block = |name: &str| super::super::doctest::Block {
            name: name.into(),
            file: dir.join("module.jai"),
            line: 1,
            code: String::new(),
            mode: super::super::doctest::Mode::Run,
            options: super::super::options::TestOptions::default(),
            problems: Vec::new(),
        };
        let mut docs = vec![block("M#1"), block("M.f#1")];

        apply_module_notes(&dir, &mut docs);
        std::fs::remove_dir_all(&dir).ok();

        for doc in &docs {
            assert_eq!(doc.options.target.skip_on.len(), 1, "{}", doc.name);
            assert_eq!(doc.problems.len(), 1, "{:?}", doc.problems);
        }
    }

    #[test]
    fn import_folders_are_the_existing_ones_flags_name() {
        let here = std::env::temp_dir();
        let flags: Vec<String> = [
            "-O1".to_string(),
            "-import_dir".into(),
            here.to_string_lossy().into_owned(),
            "-I".into(),
            "/no/such/folder".into(),
            format!("-I={}", here.display()),
            "-import_dir".into(),
        ]
        .into();
        let folders = import_folders(&flags);

        assert_eq!(folders.len(), 2, "{folders:?}");
        assert!(folders.iter().all(|f| f.is_dir()));
    }

    #[test]
    fn plugin_and_program_values_are_not_import_folders() {
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        let flags: Vec<String> = ["-add", "-I", here.as_str(), "+Plugin", "-I", here.as_str()]
            .map(String::from)
            .into();

        assert!(import_folders(&flags).is_empty());
    }

    #[test]
    fn the_current_directory_narrows_the_configured_roots() {
        let configured = [PathBuf::from("/r/stdlib/A"), PathBuf::from("/r/stdlib/B")];
        let project = Path::new("/r");

        assert_eq!(
            roots(&[], &configured, project, Path::new("/r")),
            configured
        );
        assert_eq!(
            roots(&[], &configured, project, Path::new("/r/stdlib/B/tests")),
            [PathBuf::from("/r/stdlib/B")]
        );
        // Of nested roots, the innermost one the directory is in.
        let nested = [PathBuf::from("/r/A"), PathBuf::from("/r/A/B")];

        assert_eq!(
            roots(&[], &nested, project, Path::new("/r/A/B")),
            [PathBuf::from("/r/A/B")]
        );
        assert_eq!(
            roots(&[], &nested, project, Path::new("/r/A/tests")),
            [PathBuf::from("/r/A")]
        );
        assert_eq!(
            roots(&[], &[], project, Path::new("/r/x")),
            [PathBuf::from("/r")]
        );
        assert_eq!(
            roots(
                &[PathBuf::from("lib")],
                &configured,
                project,
                Path::new("/w")
            ),
            [PathBuf::from("/w/lib")]
        );
    }

    #[test]
    fn a_folder_with_its_own_tests_below_the_project_is_the_root() {
        let dir = std::env::temp_dir().join(format!("jacket-enclosing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("ex/app/tests/sub")).unwrap();
        std::fs::create_dir_all(dir.join("ex/other")).unwrap();
        let app = dir.join("ex/app");

        // Nothing configured: the folder, from itself or from inside its tests.
        assert_eq!(roots(&[], &[], &dir, &app), vec![app.clone()]);
        assert_eq!(
            roots(&[], &[], &dir, &app.join("tests/sub")),
            vec![app.clone()]
        );
        // Configured roots elsewhere do not hide it.
        let configured = [dir.join("ex/other")];

        assert_eq!(roots(&[], &configured, &dir, &app), vec![app.clone()]);
        // A folder with no tests of its own, and the project itself, are unchanged.
        assert_eq!(
            roots(&[], &[], &dir, &dir.join("ex/other")),
            vec![dir.clone()]
        );
        assert_eq!(roots(&[], &configured, &dir, &dir), configured);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn patterns_expand_to_the_test_roots_they_match() {
        let dir = std::env::temp_dir().join(format!("jacket-expand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        for folder in [
            "lib/A/tests/inner",
            "lib/A/B",
            "lib/C/sub/tests",
            "lib/D",
            "lib/E/tests",
            "lib/.hidden/tests",
            "lib/skip/tests",
            "other/F/tests",
        ] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }

        std::fs::write(dir.join("lib/A/B/module.jai"), "").unwrap();
        std::fs::write(dir.join("lib/D/notes.txt"), "").unwrap();
        // `lib/A/tests/inner` is under a tests folder: never a root.
        std::fs::create_dir_all(dir.join("lib/A/tests/inner/tests")).unwrap();
        let ignore = [PathPattern::new("lib/skip/**").unwrap()];
        let found = |patterns: &[&str]| -> Vec<String> {
            let patterns: Vec<String> = patterns.iter().map(ToString::to_string).collect();

            expand(&patterns, &dir, &ignore)
                .unwrap()
                .iter()
                .map(|p| relative_text(p, &dir))
                .collect()
        };

        assert_eq!(
            found(&["lib/**"]),
            ["lib/A", "lib/A/B", "lib/C/sub", "lib/E"]
        );
        assert_eq!(found(&["lib/*"]), ["lib/A", "lib/E"]);
        assert_eq!(found(&["lib/{A,E}"]), ["lib/A", "lib/E"]);
        assert_eq!(found(&["lib/A"]), ["lib/A"]);
        // A plain path is taken as written, root or not.
        assert_eq!(found(&["lib/D"]), ["lib/D"]);
        assert_eq!(found(&["lib/**", "lib/A"]), found(&["lib/**"]));
        assert!(expand(&["a[".into()], &dir, &[]).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn files_are_sorted_into_kinds() {
        let dir = std::env::temp_dir().join(format!("jacket-discover-{}", std::process::id()));
        let tests = dir.join("tests");

        std::fs::create_dir_all(tests.join("compile_fail")).unwrap();
        std::fs::create_dir_all(tests.join("helpers")).unwrap();
        std::fs::create_dir_all(tests.join("faults")).unwrap();
        std::fs::create_dir_all(tests.join("negative")).unwrap();

        for (file, text) in [
            ("unit.jai", ""),
            ("hello.jai", "main :: () {}\n\n//= stdout\n//| hi\n"),
            ("compile_fail/bad.jai", "\n//= stderr\n"),
            ("helpers/h.jai", "// a helper\n"),
            ("faults/f.jai", "main :: () {}\n\n//= exit 3\n"),
            ("negative/n.jai", "// test: compile_fail\n\n//= stderr\n"),
        ] {
            std::fs::write(tests.join(file), text).unwrap();
        }

        std::fs::write(dir.join("module.jai"), "").unwrap();
        let root = Root::read(
            dir.clone(),
            Path::new("/nowhere"),
            Path::new("jaic"),
            &[],
            &mut BTreeSet::new(),
            false,
            &Scan {
                project: &dir,
                ignore: &[],
            },
        )
        .unwrap();

        assert_eq!(root.module, root.label);
        assert!(root.library);
        assert_eq!(root.unit, [tests.join("unit.jai")]);
        assert_eq!(
            root.golden,
            [tests.join("faults/f.jai"), tests.join("hello.jai")]
        );
        assert_eq!(
            root.compile_fail,
            [
                tests.join("compile_fail/bad.jai"),
                tests.join("negative/n.jai")
            ]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
