//! A rule that searches a body for a name must not do so once for every declaration in it: the
//! work of a pass grows with the length of a procedure, not with its square. The same goes for
//! bodies that fail and are tried again.
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// The counters are the process's, so one test reads them at a time.
static COUNTING: Mutex<()> = Mutex::new(());

/// Tokens searched for names while linting a `main` of `n` pairs of declarations.
fn probes(n: usize) -> u64 {
    let mut source = String::from("main :: () {\n");

    for i in 0..n {
        let _ = writeln!(
            source,
            "    a{i} := {i};\n    b{i} := a{i} + 1;\n    b{i} += 1;"
        );
    }

    source.push_str("}\n");
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let mut facts = IdeFacts::new(vec![IdeRoot::Virtual]);

    facts.lint = true;
    c.ed.record(facts);
    c.begin_sources(&[ProgramSource::String(source.clone())])
        .unwrap();
    c.finish_program().unwrap();
    let _ = c.ide_check_all();
    let file = c
        .src
        .files
        .iter()
        .map(|f| f.id)
        .find(|&id| c.src.sources.get(id).text.as_ref() == source)
        .expect("the program's own file");
    let summaries = jailint::ProgramSummaries::new();
    let configs = jailint::config::Configs::new(&jailint::Config::default());
    let before = jaic::stats::NAME_PROBES.get();

    jailint::lint_files(
        &mut c,
        jailint::Pass::new(&summaries, true),
        &[file],
        &configs,
    );

    jaic::stats::NAME_PROBES.get() - before
}

#[test]
fn name_searches_grow_linearly_with_a_procedure() {
    let _alone = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
    let small = probes(100);
    let large = probes(400);

    assert!(large <= 8 * small.max(1), "{small} then {large}");
}

/// Facts gone past to take back those of failed bodies while checking `n` procedures that fail,
/// and are all tried again because the last body to be checked declares a name for the file.
fn facts_passed(n: usize) -> u64 {
    let mut source = String::from(
        "anchor :: 0;\n\
         declare :: () #expand { #insert,scope(#scope_ident(anchor)) #code late :: 1; }\n\
         declares :: () { declare(); }\n",
    );

    for i in 0..n {
        let _ = writeln!(
            source,
            "f{i} :: () {{ a := {i}; b := a + a; c := a + b; d: int = \"text\"; }}"
        );
    }

    source.push_str("main :: () {");

    for i in 0..n {
        let _ = write!(source, " f{i}();");
    }

    source.push_str(" }\n");
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));
    let mut facts = IdeFacts::new(vec![IdeRoot::Virtual]);

    facts.lint = true;
    c.ed.record(facts);
    let before = jaic::stats::FACTS_PASSED.get();

    // A program that stops at an error outside its bodies leaves them all to the audit.
    c.begin_sources(&[ProgramSource::String(source)]).unwrap();
    let _ = c.ide_check_all();

    jaic::stats::FACTS_PASSED.get() - before
}

#[test]
fn taking_back_failed_bodies_grows_linearly_with_their_number() {
    let _alone = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
    let small = facts_passed(50);
    let large = facts_passed(200);

    assert!(small > 0, "no body was tried again");
    assert!(large <= 8 * small, "{small} then {large}");
}
