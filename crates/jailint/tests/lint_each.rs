//! `lint_each` hands over each file's lints as the file finishes, so a stopped pass keeps what
//! it completed.
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

const SOURCE: &str = "\
helper :: (a: int) -> int { unused_a := 1; return a + 1; }
main :: () { unused_b := 2; helper(3); }
noop :: (p: *int) {}
deferring :: () { x: int; p := *x; defer noop(p); defer noop(p); defer noop(p); defer noop(p); defer noop(p); defer noop(p); }
";

fn compile() -> (Compiler, jaic::source::FileId) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let mut facts = IdeFacts::new(vec![IdeRoot::Virtual]);

    facts.lint = true;
    c.ed.record(facts);
    c.begin_sources(&[ProgramSource::String(SOURCE.into())])
        .unwrap();
    c.finish_program().unwrap();
    let _ = c.ide_check_all();
    let file = c
        .src
        .files
        .iter()
        .map(|f| f.id)
        .find(|&id| c.src.sources.get(id).text.as_ref() == SOURCE)
        .expect("the program's own file");

    (c, file)
}

#[test]
fn each_file_is_handed_over_when_done_and_a_stop_hands_over_nothing_partial() {
    // The process's stop would reach the other test's pass too.
    jaic::interrupt::install(Some(Arc::default()));

    let (mut c, file) = compile();
    let configs = jailint::config::Configs::new(&jailint::config::Config::default());
    let summaries = jailint::ProgramSummaries::new();
    let all = jailint::lint_files(
        &mut c,
        jailint::Pass::new(&summaries, true),
        &[file],
        &configs,
    );

    assert!(
        all.iter().any(|l| l.rule == "unused_variable"),
        "the program has findings: {all:?}"
    );

    // Everything pending: the file's lints arrive once, equal to the whole pass's.
    let mut seen = Vec::new();
    let done = jailint::lint_each(
        &mut c,
        jailint::Pass::new(&summaries, true),
        &[file],
        &configs,
        &|_| true,
        &mut |f, found| seen.push((f, found)),
    );

    assert!(done);
    assert_eq!(seen, [(file, all.clone())]);

    // Nothing pending: nothing is linted.
    let mut seen = Vec::new();
    let done = jailint::lint_each(
        &mut c,
        jailint::Pass::new(&summaries, true),
        &[file],
        &configs,
        &|_| false,
        &mut |f, found| seen.push((f, found)),
    );

    assert!(done && seen.is_empty());

    // A stop in the middle of the file reports it unfinished and hands over none of its lints,
    // and the summaries, to update after the file moved, are not solved again after it.
    for polls in 1..120 {
        let mut seen = Vec::new();

        summaries.moved(file);
        let built = jailint::summaries_built();

        jaic::interrupt::request(false);
        jaic::interrupt::arm();
        jaic::interrupt::stop_after(polls);
        let done = jailint::lint_each(
            &mut c,
            jailint::Pass::new(&summaries, true),
            &[file],
            &configs,
            &|_| true,
            &mut |f, found| seen.push((f, found)),
        );
        let interrupted = jaic::interrupt::disarm();

        jaic::interrupt::stop_after(0);
        assert_eq!(done, !interrupted, "{polls} polls");
        // One update, and in a debug build the build it is checked against; not one for each
        // `defer` a rule asks about after the stop.
        assert!(jailint::summaries_built() - built <= 2, "{polls} polls");

        if done {
            assert_eq!(seen, [(file, all.clone())], "{polls} polls");
        } else {
            assert!(seen.is_empty(), "{polls} polls: {seen:?}");
        }
    }
}

/// A file system that answers every path outside the standard library with a spelling under
/// `root/lib`.
struct Relocated {
    root: std::path::PathBuf,
    stdlib: std::path::PathBuf,
}

impl jaic::sema::FileSystem for Relocated {
    fn read(&self, path: &std::path::Path) -> Option<Vec<u8>> {
        NativeFs.read(path)
    }

    fn is_file(&self, path: &std::path::Path) -> bool {
        NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &std::path::Path) -> bool {
        NativeFs.is_dir(path)
    }

    fn canonical(&self, path: &std::path::Path) -> std::path::PathBuf {
        if path.starts_with(&self.stdlib) {
            return NativeFs.canonical(path);
        }

        self.root
            .join("lib")
            .join(path.file_name().unwrap_or_default())
    }
}

/// Settings are matched against the path the compiler's file system gives a file, so a pass
/// does not canonicalize every linted file again.
#[test]
fn a_files_settings_follow_the_compilers_canonical_path() {
    let dir = test_support::tmp::TempDir::new("lint-canonical");
    let toml = dir.write(
        "jacket.toml",
        "[[lint.overrides]]\npaths = [\"lib/**\"]\nrules = { unused_variable = \"allow\" }\n",
    );
    let config = jailint::config::Config::load(&toml).unwrap();
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let fs = Relocated {
        root: dir.path().to_path_buf(),
        stdlib: stdlib.clone(),
    };
    let mut c = Compiler::new(options, Arc::new(fs));
    let mut facts = IdeFacts::new(vec![IdeRoot::Virtual]);

    facts.lint = true;
    c.ed.record(facts);
    c.begin_sources(&[ProgramSource::String(SOURCE.into())])
        .unwrap();
    c.finish_program().unwrap();
    let _ = c.ide_check_all();
    let file = c
        .src
        .files
        .iter()
        .map(|f| f.id)
        .find(|&id| c.src.sources.get(id).text.as_ref() == SOURCE)
        .expect("the program's own file");
    let found = jailint::lint_files(
        &mut c,
        jailint::Pass::new(&jailint::ProgramSummaries::new(), true),
        &[file],
        &jailint::config::Configs::new(&config),
    );

    assert!(
        found.iter().all(|l| l.rule != "unused_variable"),
        "the override for `lib/**` applies: {found:?}"
    );
}
