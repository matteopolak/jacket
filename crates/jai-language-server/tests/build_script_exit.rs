//! Ours: a build script that calls `exit` when it has no arguments is not an error in the editor,
//! and the note a failing `#run` block carries points at the directive's first line, not at the
//! whole block.
use jai_language_server::{DiagnosticCode, DiagnosticSeverity};
use test_support::lsp::{open_file, project};

const USAGE: &str = "\
#import \"Basic\";
#import \"Compiler\";

#run {
    set_build_options_dc(.{ do_output = false });

    args := get_build_options().compile_time_command_line;

    if args.count < 1 {
        print(\"usage: build <project>\\n\");
        exit(1);
    }

    print(\"building %\\n\", args[0]);
}

main :: () {}
";

#[test]
fn exit_in_a_run_block_is_not_an_error() {
    let dir = project("exit-usage", &[("build.jai", USAGE)]);
    let (s, uri, _) = open_file(&dir, "build.jai");
    let shown: Vec<_> = s
        .diagnostics(&uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.message)
        .collect();

    assert!(shown.is_empty(), "{shown:?}");
}

#[test]
fn the_run_note_covers_the_first_line_of_the_block() {
    let source = "\
#import \"Basic\";

#run {
    x := 1;
    y := 2;
    assert(x == y, \"differ\");
}

main :: () {}
";
    let dir = project("run-note", &[("build.jai", source)]);
    let (s, uri, _) = open_file(&dir, "build.jai");
    let found: Vec<_> = s
        .diagnostics(&uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .collect();
    let notes: Vec<_> = found
        .iter()
        .flat_map(|d| &d.related)
        .filter(|n| n.message.contains("compile-time code started here"))
        .collect();

    assert!(!found.is_empty() && !notes.is_empty(), "{found:?}");

    for note in notes {
        assert_eq!(note.range.start.line, note.range.end.line, "{note:?}");
        assert_eq!(note.range.start.line, 2, "{note:?}");
    }
}
