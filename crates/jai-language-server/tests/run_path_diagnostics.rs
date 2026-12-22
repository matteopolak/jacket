//! `unportable_run` in the editor: the warning on the `#run`, and an Information diagnostic on
//! each call on the way to the one some machine cannot make, linked to it.
use jai_language_server::{Diagnostic, DiagnosticCode, DiagnosticSeverity};
use test_support::lsp::{open_file, open_from_disk, project};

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
        .filter(|d| matches!(d.code, DiagnosticCode::Rule(rule) if rule.name == "unportable_run"))
        .collect()
}

#[test]
fn the_calls_on_the_way_from_a_run_are_marked_and_linked_to_its_warning() {
    let dir = project(
        "run-path",
        &[
            ("jacket.toml", "[lint.rules]\nunportable_run = \"warn\"\n"),
            ("main.jai", MAIN),
            ("helper.jai", HELPER),
        ],
    );
    let (mut session, main, _) = open_file(&dir, "main.jai");
    let (helper, _) = open_from_disk(&mut session, &dir, "helper.jai");

    let warnings = unportable(session.diagnostics(&main).unwrap());

    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].severity, DiagnosticSeverity::Warning);
    assert_eq!(warnings[0].range.start.line, 2);

    let marks = unportable(session.diagnostics(&helper).unwrap());

    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(marks[0].severity, DiagnosticSeverity::Information);
    assert_eq!(marks[0].range.start.line, 5);
    assert_eq!(marks[0].related.len(), 1);
    assert_eq!(marks[0].related[0].uri, main.as_str());
}
