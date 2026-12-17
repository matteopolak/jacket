//! A macro declares `_condition` in its caller's scope with a backtick `#insert`, and a second
//! `#insert,scope(call)` of the same macro reads it. Checked as an editor checks, with a call of
//! the macro in the code another call of it takes, the name is still known.
//!
//! Ours: editor (IDE) facts and lookups of jaic
use std::sync::Arc;

use jaic::build::{BuildEnv, Workspaces};
use jaic::ide::{IdeFacts, IdeRoot};
use jaic::interp::{SandboxHost, SharedHost};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::shared::Shared;

const SOURCE: &str = "\
#import \"Compiler\";

twice :: (code: Code, call := #caller_code) #expand {
    `_condition := #insert,scope(call) -> Code {
        if_root :*Code_If = xx compiler_get_nodes(code);
        return compiler_get_code(if_root.condition);
    };

    #insert,scope(call) -> Code {
        if_root :*Code_If = xx compiler_get_nodes(code);
        kind := type_of(_condition);
        return compiler_get_code(if_root);
    }
}

main :: () {
    a := 1;
    b := 2;

    twice(#code if a == { case 1; twice(#code if b == { case 2; x := 1; }); });
}
";

#[test]
fn a_name_declared_by_a_backtick_insert_is_known_to_the_macros_second_insert() {
    let stdlib = test_support::repo::root().join("stdlib");
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let fs = Arc::new(NativeFs);
    let mut compiler = Compiler::new(options.clone(), fs.clone());
    let host = Shared::new(SandboxHost::default());

    compiler
        .ct
        .interp
        .set_host(Box::new(SharedHost(host.clone())));
    let workspaces = Workspaces::new(BuildEnv {
        unwritten_output_hint: None,
        fs,
        options,
        backend: None,
        command_line: Vec::new(),
        make_host: Box::new(move |_, _| Box::new(SharedHost(host.clone()))),
        report: Box::new(|_, _| {}),
        observer: None,
    });

    compiler.attach_workspaces(&workspaces);
    let mut ide = IdeFacts::new(vec![IdeRoot::Virtual]);

    ide.lint = true;
    compiler.ed.record(ide);
    let result = compiler
        .begin_sources(&[ProgramSource::String(SOURCE.to_owned())])
        .and_then(|()| compiler.finish_program());

    if let Err(error) = result {
        panic!("{}", error.render(&compiler.src.sources));
    }
}
