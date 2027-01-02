//! Ours: a build script that calls `exit` when it has no arguments is not an error in the editor,
//! and the note a failing `#run` block carries points at the directive's first line, not at the
//! whole block.
use test_support::lsp::server::{Diagnostic, Setup};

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

/// What is published for `source` as the `build.jai` of a project.
fn build_diagnostics(source: &str) -> Vec<Diagnostic> {
    let mut server = Setup::stdlib().project(&[("build.jai", source)]).start();
    let build = server.open_disk("build.jai");

    server.diagnostics(&build)
}

#[test]
fn exit_in_a_run_block_is_not_an_error() {
    let shown: Vec<_> = build_diagnostics(USAGE)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| d.message)
        .collect();

    assert!(shown.is_empty(), "{shown:?}\n{USAGE}");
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
    let found: Vec<_> = build_diagnostics(source)
        .into_iter()
        .filter(|d| d.code == "check")
        .collect();
    let notes: Vec<_> = found
        .iter()
        .flat_map(|d| &d.related)
        .filter(|(_, message)| message.contains("compile-time code started here"))
        .collect();

    assert!(!found.is_empty() && !notes.is_empty(), "{found:?}");

    for (note, message) in notes {
        assert_eq!(
            note.range.start.line, note.range.end.line,
            "{message}: {note:?}"
        );
        assert_eq!(note.range.start.line, 2, "{message}: {note:?}");
    }
}
