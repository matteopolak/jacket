//! A rule that searches a body for a name must not do so once for every declaration in it: the
//! work of a pass grows with the length of a procedure, not with its square.
use std::fmt::Write as _;
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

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
    let small = probes(100);
    let large = probes(400);

    assert!(large <= 8 * small.max(1), "{small} then {large}");
}
