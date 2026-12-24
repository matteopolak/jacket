//! Items that need what another module's `#insert` has not declared yet.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};

fn compiler(files: &[(&str, &str)]) -> Compiler {
    let mut fs = VirtualFs::default();

    for &(path, source) in files {
        fs.insert(path, source.as_bytes());
    }

    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/lib".into()];
    Compiler::new(options, Arc::new(fs))
}

fn program(files: &[(&str, &str)]) {
    let mut c = compiler(files);

    if let Err(error) = c.compile_program(Path::new("/app/main.jai")) {
        panic!("{}", error.render(&c.src.sources));
    }
}

/// Compiling fails with a message that names `name`.
fn rejects(files: &[(&str, &str)], name: &str) {
    let mut c = compiler(files);
    let error = c
        .compile_program(Path::new("/app/main.jai"))
        .expect_err("the program must be rejected");

    assert!(
        error.message.contains(name),
        "{}",
        error.render(&c.src.sources)
    );
}

/// `Made`, whose exported `use_it` needs what its `#insert` declares, and which is the first to
/// want `Context`: the pass that lays it out expands the other scopes from inside the insert.
/// `runs` counts the `#run` in `use_it`.
fn made(scope: &str) -> String {
    format!(
        "use_it :: () -> bool {{ yes := #run agree(); return yes && made(); }}\n\
         #no_reset runs: int;\n\
         {scope}\n\
         #insert #run generate();\n\
         agree :: () -> bool {{ runs += 1; return true; }}\n\
         generate :: () -> string {{ return \"made :: () -> bool {{ return true; }}\"; }}\n"
    )
}

/// An `#if` that lowers `call`, and so what `call` needs.
fn conditional(import: &str, name: &str, call: &str) -> String {
    format!(
        "#import \"{import}\";\n#if false || {call} {{ {name} :: 1; }} else {{ {name} :: 2; }}\n"
    )
}

#[test]
fn a_name_a_pending_insert_declares_is_waited_for() {
    // Left for later, so nothing runs only to fail and run again.
    let user = conditional("Made", "ANSWER", "use_it()");

    for scope in ["#scope_module", "#scope_file"] {
        program(&[
            ("/lib/Made/module.jai", &made(scope)),
            ("/lib/User/module.jai", &user),
            (
                "/app/main.jai",
                "#import \"Made\"; #import \"User\";\n\
                 #assert ANSWER == 1; #assert (#run runs) == 1; main :: () {}",
            ),
        ]);
    }
}

#[test]
fn a_name_a_pending_insert_declares_is_waited_for_through_two_imports() {
    program(&[
        ("/lib/Made/module.jai", &made("#scope_module")),
        (
            "/lib/Between/module.jai",
            "B :: #import \"Made\";\nbetween :: () -> bool { return B.use_it(); }\n",
        ),
        (
            "/lib/User/module.jai",
            &conditional("Between", "ANSWER", "between()"),
        ),
        (
            "/app/main.jai",
            "M :: #import \"Made\"; #import \"User\";\n\
             #assert ANSWER == 1; main :: () {}",
        ),
    ]);
}

#[test]
fn an_item_left_for_later_is_expanded_though_nothing_names_what_it_declares() {
    // `Silent` is imported before `Made` is expanded and nothing looks anything up in it.
    let silent = "#import \"Made\";\n#if use_it() { #assert false; }\n";
    let files = [
        ("/lib/Made/module.jai", &made("#scope_module")[..]),
        ("/lib/Silent/module.jai", silent),
        (
            "/app/main.jai",
            "#import \"Made\"; #import \"Silent\"; main :: () {}",
        ),
    ];

    rejects(&files, "#assert");
}

#[test]
fn modules_that_import_each_other_are_both_expanded() {
    program(&[
        (
            "/lib/Made/module.jai",
            "use_it :: () -> bool { return made(); }\n\
             #scope_module\n\
             #insert #run generate();\n\
             generate :: () -> string { return \"made :: () -> bool { return true; }\"; }\n\
             #import \"Back\";\n#assert BACK == 1;\n",
        ),
        (
            "/lib/Back/module.jai",
            &conditional("Made", "BACK", "use_it()"),
        ),
        ("/app/main.jai", "#import \"Made\"; main :: () {}"),
    ]);
}

#[test]
fn a_cycle_between_an_insert_and_a_condition_is_reported() {
    let files = [
        (
            "/lib/Made/module.jai",
            "#import \"Back\";\n\
             #insert #run generate(BACK);\n\
             generate :: (x: int) -> string { return \"MADE :: 1;\"; }\n",
        ),
        (
            "/lib/Back/module.jai",
            "#import \"Made\";\n#if MADE == 1 { BACK :: 1; }\n",
        ),
        ("/app/main.jai", "#import \"Made\"; main :: () {}"),
    ];

    rejects(&files, "BACK");
}
