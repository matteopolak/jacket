//! What compile-time code reports without stopping has its own code for each kind of report.
//!
//! Ours: Jacket's own tooling and the compiler/library contract
use std::sync::Arc;

use jaic::build::{BuildEnv, Workspaces};
use jaic::diagnostics::Code;
use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// The diagnostics other than errors of an editor's check of `source`.
fn checked(source: &str) -> Vec<(Code, String)> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let fs = Arc::new(NativeFs);
    let workspaces = Workspaces::new(BuildEnv {
        fs: fs.clone(),
        options: options.clone(),
        backend: None,
        unwritten_output_hint: None,
        command_line: Vec::new(),
        make_host: Box::new(|_, _| Box::new(jaic::interp::SandboxHost::default())),
        report: Box::new(|_, _| {}),
        observer: None,
    });
    let mut compiler = Compiler::new(options, fs);

    compiler
        .ct
        .interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));
    compiler.ed.record(IdeFacts::new(vec![IdeRoot::Virtual]));
    compiler.attach_workspaces(&workspaces);
    compiler
        .compile_sources(&[ProgramSource::String(source.into())])
        .unwrap_or_else(|error| panic!("{}", error.render(&compiler.src.sources)));

    compiler
        .diag
        .warnings
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect()
}

#[test]
fn a_warning_and_a_note_have_their_own_codes() {
    let found = checked(
        r#"
        #import "Compiler";
        #run {
            compiler_report("slow", .{}, .WARNING);
            compiler_report("built", .{}, .INFO);
        }
        main :: () {}
        "#,
    );

    assert_eq!(
        found,
        [
            (
                Code::MetaprogramWarning,
                "compile-time code reported a warning: slow".to_owned()
            ),
            (
                Code::MetaprogramNote,
                "compile-time code reported a note: built".to_owned()
            ),
        ]
    );
}
