//! A build program that stops with `exit` once the program it built has failed.

use jaic::target::TargetOs;
use test_support::lsp::server::Setup;
use test_support::lsp::{project, session, uri_of};

/// The whole build is a module's, so only running it says which files the program has.
const BUILDER: &str = "#import \"Basic\";
#import \"Compiler\";

build :: (root: string) {
    w := compiler_create_workspace();
    compiler_begin_intercept(w);
    add_build_file(root, w);
    while true {
        m := compiler_wait_for_message();
        if m.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
    exit(1);
}
";

const BUILD: &str = "#import \"Basic\";
#import \"Compiler\";
#import,dir \"modules/Builder\";
#run {
    set_build_options_dc(.{do_output = false});
    build(tprint(\"%main.jai\", #filepath));
}
";

#[test]
fn the_errors_of_the_program_it_built_are_reported() {
    let main = "main :: () {}\nx: int = \"a\";\n";
    let dir = project(
        "build-exits",
        &[
            ("jacket.toml", "[project]\nentry = [\"build.jai\"]\n"),
            ("build.jai", BUILD),
            ("modules/Builder/module.jai", BUILDER),
            ("main.jai", main),
        ],
    );
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, main.into()).unwrap();

    let found = s.diagnostics(&uri).unwrap();

    assert!(
        matches!(&found[..], [one] if one.message.contains("type mismatch")),
        "{found:?}"
    );
}

/// On Windows `exit` is `ExitProcess`.
#[test]
fn the_errors_are_reported_when_a_windows_build_exits() {
    let main = "main :: () {}\nx: int = \"a\";\n";
    let dir = project(
        "build-exits-windows",
        &[
            ("jacket.toml", "[project]\nentry = [\"build.jai\"]\n"),
            ("build.jai", BUILD),
            ("modules/Builder/module.jai", BUILDER),
            ("main.jai", main),
        ],
    );
    let mut server = Setup::modules(TargetOs::Windows).start();
    let doc = server.open(dir.join("main.jai").to_str().unwrap(), main);

    let found = server.diagnostics(&doc);

    assert!(
        matches!(&found[..], [one] if one.message.contains("type mismatch")),
        "{found:?}"
    );
}
