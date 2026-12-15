//! A body whose compile-time code fails is checked again only once something it could be
//! waiting for happened. A build that watches the messages of the program it compiles must not
//! check that body again at every message: each check made new procedures, which made new
//! messages, and the build never ended.
use std::time::Instant;

use jai_language_server::{DiagnosticSeverity, DocumentUri, Session};
use test_support::lsp::{open_file, project};

const FIRST: &str = r#"#import "Basic";
#import "Compiler";
#run build();
build :: () {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("app");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
}
"#;

const MAIN: &str = r#"#import "Basic";
absent_library :: #library "libabsent_library";
missing_lib :: (x: s32) -> s32 #foreign absent_library "absent_function";
first :: () {
    inner :: () {}
    inner();
    value := #run missing_lib(1);
    print("%\n", value);
}
second :: () {
    inner :: () {}
    inner();
    value := #run missing_lib(2);
    print("%\n", value);
}
main :: () {
    first();
    second();
}
"#;

fn errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_body_that_fails_at_compile_time_does_not_keep_a_build_going() {
    let dir = project(
        "failed-body-build",
        &[
            ("first.jai", FIRST),
            ("main.jai", MAIN),
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
        ],
    );
    let started = Instant::now();
    let (s, uri, _) = open_file(&dir, "main.jai");
    let found = errors(&s, &uri);

    // Checking `first` and `second` again at every message kept the build going for minutes.
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
    assert!(
        found.iter().all(|m| m.contains("absent_function")),
        "{found:#?}"
    );
}
