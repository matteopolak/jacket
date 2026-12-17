//! The registry of a build is dropped with its owner, whatever the compile ended with.
//!
//! Ours: Jacket's own tooling and the compiler/library contract
use std::sync::Arc;

use jaic::build::{BuildEnv, WorkspaceObserver, Workspaces};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::shared::{Shared, WeakShared};

/// An editor-style observer: keeps every compiler it is handed.
struct Keep {
    done: Shared<Vec<Compiler>>,
}

impl WorkspaceObserver for Keep {
    fn created(&mut self, _: &mut Compiler) {
    }

    fn finished(&mut self, compiler: Box<Compiler>, _: bool) {
        self.done.borrow_mut().push(*compiler);
    }
}

/// Compile `source` with an observer that keeps compilers, then let the build's owner go.
/// Returns what the observer kept and a handle to the registry.
fn build(
    source: &str,
    finish: bool,
) -> (
    Shared<Vec<Compiler>>,
    WeakShared<jaic::build::Workspaces>,
    Box<Compiler>,
) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let fs = Arc::new(NativeFs);
    let done = Shared::new(Vec::new());
    let workspaces = Workspaces::new(BuildEnv {
        fs: fs.clone(),
        options: options.clone(),
        backend: None,
        unwritten_output_hint: None,
        command_line: Vec::new(),
        make_host: Box::new(|_, _| Box::new(jaic::interp::SandboxHost::default())),
        report: Box::new(|_, _| {}),
        observer: Some(Box::new(Keep {
            done: done.clone(),
        })),
    });
    let weak = Shared::downgrade(&workspaces);
    let mut compiler = Box::new(Compiler::new(options, fs));

    compiler
        .ct
        .interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));
    compiler.attach_workspaces(&workspaces);
    compiler
        .compile_sources(&[ProgramSource::String(source.into())])
        .unwrap_or_else(|error| panic!("{}", error.render(&compiler.src.sources)));

    if finish {
        jaic::build::finish_all(&workspaces, &mut compiler.ct.interp.step_budget).unwrap();
        jaic::build::hand_over_kept(&workspaces);
    }

    (done, weak, compiler)
}

const CHILD: &str = r#"
    #import "Compiler";
    #run {
        w := compiler_create_workspace("child");
        add_build_string("main :: () {}", w);
    }
"#;

#[test]
fn a_finished_child_does_not_keep_the_registry_alive() {
    let (done, weak, compiler) = build(CHILD, true);

    assert_eq!(done.borrow().len(), 1);
    drop(compiler);
    assert!(
        weak.upgrade().is_none(),
        "the registry outlived its owner and the top compiler"
    );
}

#[test]
fn a_child_never_finished_does_not_keep_the_registry_alive() {
    let (done, weak, compiler) = build(CHILD, false);

    assert!(done.borrow().is_empty());
    drop(compiler);
    assert!(
        weak.upgrade().is_none(),
        "an unfinished child kept the registry alive"
    );
}
