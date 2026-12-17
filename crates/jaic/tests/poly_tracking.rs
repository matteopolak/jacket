//! Ours: how jaic's own caches and records behave
//! Uses of polymorphic procedures are recorded for the performance report only when a
//! metaprogram asked for that report.
//! Ours: jaic's own performance report.
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

const SOURCE: &str = r"
twice :: (x: $T) -> T { return x + x; }
main :: () {
    a := twice(1);
    b := twice(2);
    c := twice(1.5);
}";

fn compile(track: bool) -> Compiler {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    compiler.meta.perf.track_polys = track;
    compiler
        .compile_sources(&[ProgramSource::String(SOURCE.into())])
        .expect("the program checks");
    compiler
}

#[test]
fn nothing_is_recorded_when_no_report_was_asked_for() {
    let compiler = compile(false);

    assert!(compiler.meta.perf.polys.is_empty());
    assert!(compiler.meta.perf.poly_order.is_empty());
    // Instances are still made: only the record of the requests is skipped.
    assert!(compiler.meta.perf.solves_used >= 2);
}

#[test]
fn every_request_is_recorded_when_a_report_was_asked_for() {
    let compiler = compile(true);
    let twice = compiler
        .meta
        .perf
        .polys
        .iter()
        .find(|(source, _)| compiler.proc(**source).name.as_str() == "twice")
        .map(|(_, stat)| stat)
        .expect("twice was requested");

    assert_eq!(twice.call_sites, 3);
    // `twice(1)` and `twice(2)` share the instance made for `s64`.
    assert_eq!(twice.instances.len(), 2);
    assert_eq!(twice.by_constants, 1);
}
