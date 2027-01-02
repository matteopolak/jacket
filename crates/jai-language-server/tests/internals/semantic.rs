//! Which compiles are reused and dropped.

use jai_language_server::{CompletionKind, Position, Session, TextChange};
use test_support::lsp::{after, session, uri};

fn labels(session: &Session, at: Position) -> Vec<(String, CompletionKind, String)> {
    session
        .completion(&uri(), at)
        .unwrap()
        .items
        .into_iter()
        .map(|i| (i.label, i.kind, i.detail))
        .collect()
}

fn replace_text(s: &mut Session, version: i32, text: &str) {
    s.change(
        &uri(),
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

const MEMBERS: &str =
    "Point :: struct { x: int; y: int; }\nmain :: () {\n    p: Point;\n    p.x = 1;\n}\n";

/// Typing `p.` breaks the parse; completion is answered from the last compile that checked
/// instead of compiling the broken text, and edits above the cursor compile again.
#[test]
fn completion_while_typing_reuses_the_last_good_compile() {
    let mut s = session();

    s.open(uri(), 1, MEMBERS.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    let (compiled, _) = s.compile_counts();
    let typing = MEMBERS.replace("    p.x = 1;\n", "    p.\n");

    replace_text(&mut s, 2, &typing);
    let items = labels(&s, after(&typing, "    p.", 0, 0));
    let names: Vec<&str> = items.iter().map(|(l, ..)| l.as_str()).collect();

    assert_eq!(names, ["x", "y"], "{names:?}");
    assert_eq!(s.compile_counts().0, compiled, "no compile for completion");
    // More letters of the word: still the same compile.
    let typing = MEMBERS.replace("    p.x = 1;\n", "    p.y\n");

    replace_text(&mut s, 3, &typing);
    let items = labels(&s, after(&typing, "    p.y", 0, 0));

    assert_eq!(items.len(), 1);
    assert_eq!(s.compile_counts().0, compiled);
    // An edit before the cursor changes what the old compile knew: the struct is declared again
    // in it, beside the statement that is half typed, and it still answers.
    let edited = typing.replace(
        "Point :: struct { x: int; y: int; }",
        "Point :: struct { x: int; y: int; z: int; }",
    );

    replace_text(&mut s, 4, &edited);
    let items = labels(&s, after(&edited, "    p.", 0, 0));

    assert_eq!(items.len(), 3, "{items:?}");
    assert_eq!(s.compile_counts().0, compiled);
}

/// Compiles are hundreds of MiB for a large program: only the newest that checked and the newest
/// of all stay alive, however many edits there are. Text that parses checks, and the compile of
/// it answers everything an older compile of the same program can, so that one goes at once.
#[test]
fn old_compiles_are_dropped() {
    let mut s = session();

    s.open(uri(), 1, MEMBERS.into()).unwrap();

    // Edits no compile takes in place: a polymorphic struct is never replaced in one.
    for version in 2..10 {
        let text = format!("{MEMBERS}V :: struct (n := {version}) {{}}\n");

        replace_text(&mut s, version, &text);
        s.diagnostics(&uri()).unwrap();
        s.hover(&uri(), after(&text, "p.x", 0, 0)).unwrap();
    }

    let (compiled, alive) = s.compile_counts();

    assert!(compiled >= 8, "{compiled}");
    assert_eq!(alive, 1, "an older compile of the same program stays alive");
}
