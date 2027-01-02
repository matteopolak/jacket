//! `unportable_run` in the editor: the warning on the `#run`, and an Information diagnostic on
//! each call on the way to the one some machine cannot make, linked to it.
use test_support::lsp::server::{Diagnostic, Setup};

const MAIN: &str = "#load \"helper.jai\";\n\
\n\
FOUND :: #run exists(\"version.txt\");\n\
\n\
main :: () {\n\
    #assert FOUND == FOUND;\n\
}\n";

/// A call only the compile's own kind of machine can make: the screen's size on Windows, a
/// signal set on the others. the call is on line 5 of either.
#[cfg(not(windows))]
const HELPER: &str = "libc :: #library,system \"libc\";\n\
sigemptyset :: (set: *u8) -> s32 #foreign libc;\n\
\n\
exists :: (path: string) -> bool {\n\
    set: [1024] u8;\n\
    empty := sigemptyset(set.data);\n\
    return empty == 0 && path.count > 0;\n\
}\n";

#[cfg(windows)]
const HELPER: &str = "user32 :: #library,system \"user32\";\n\
GetSystemMetrics :: (index: s32) -> s32 #foreign user32;\n\
\n\
exists :: (path: string) -> bool {\n\
    index: s32 = 0;\n\
    width := GetSystemMetrics(index);\n\
    return width >= 0 && path.count > 0;\n\
}\n";

fn unportable(found: Vec<Diagnostic>) -> Vec<Diagnostic> {
    found
        .into_iter()
        .filter(|d| d.code == "unportable_run")
        .collect()
}

#[test]
fn the_calls_on_the_way_from_a_run_are_marked_and_linked_to_its_warning() {
    let mut server = Setup::stdlib()
        .project(&[
            ("jacket.toml", "[lint.rules]\nunportable_run = \"warn\"\n"),
            ("main.jai", MAIN),
            ("helper.jai", HELPER),
        ])
        .start();
    let main = server.open_disk("main.jai");
    let helper = server.open_disk("helper.jai");

    let warnings = unportable(server.diagnostics(&main));

    assert_eq!(warnings.len(), 1, "{warnings:?}");
    // A warning on the `#run`.
    assert_eq!(warnings[0].severity, 2, "{warnings:?}");
    assert_eq!(warnings[0].range.start.line, 2, "{warnings:?}");

    let marks = unportable(server.diagnostics(&helper));

    assert_eq!(marks.len(), 1, "{marks:?}");
    // Information, on the call.
    assert_eq!(marks[0].severity, 3, "{marks:?}");
    assert_eq!(marks[0].range.start.line, 5, "{marks:?}");
    assert_eq!(marks[0].related.len(), 1, "{marks:?}");
    assert_eq!(marks[0].related[0].0.uri, main.uri());
}
