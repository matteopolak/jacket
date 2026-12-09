//! More large programs on screen than the compile cache keeps: their semantic tokens and type
//! hints stay those of their last compile, instead of falling back to the syntax's every time
//! another file's compile pushes theirs out. Each refresh used to ask for a compile that
//! pushed the next file's out, and the editor redrew every file back and forth (issue 98).
use jai_language_server::{DocumentUri, Position, Range, SemanticTokenKind, Session};
use test_support::lsp::{file_uri, lean_session};

/// Past the size under which a compile counts as small and is kept besides the others.
const PADDING: usize = 1 << 21;

fn program(name: &str) -> String {
    format!(
        "// {}\nhelper_{name} :: () -> int {{ return 1; }}\nmain :: () {{\n    x := helper_{name}();\n}}\n",
        "x".repeat(PADDING)
    )
}

/// The kind of the token at the call of the document's helper.
fn call_kind(s: &Session, uri: &DocumentUri) -> SemanticTokenKind {
    let call = Position {
        line: 3,
        character: 9,
    };

    s.semantic_tokens(uri)
        .unwrap()
        .into_iter()
        .find(|t| t.position == call)
        .expect("a token at the call")
        .kind
}

/// What an editor does on a refresh: fetch the tokens and hints of every visible file, then
/// the server makes the compiles those requests lacked once input is quiet.
fn refresh(s: &Session, uris: &[DocumentUri]) -> (Vec<SemanticTokenKind>, usize) {
    let lines = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: 6,
            character: 0,
        },
    };
    let kinds = uris
        .iter()
        .map(|uri| {
            s.inlay_hints(uri, lines).unwrap();
            call_kind(s, uri)
        })
        .collect();
    let mut compiles = 0;

    while s.compile_pending() {
        s.warm_pending();
        compiles += 1;
    }

    (kinds, compiles)
}

#[test]
fn files_of_more_programs_than_are_kept_stay_classified() {
    let mut s = lean_session();

    s.defer_compiles(true);
    s.set_auto_import(false);
    let uris: Vec<DocumentUri> = ["a", "b", "c"]
        .iter()
        .map(|name| {
            let uri = file_uri(&format!("/kept-decorations/{name}/main.jai"));

            s.open(uri.clone(), 1, program(name)).unwrap();
            uri
        })
        .collect();

    // Until each program has been compiled once, a file's tokens may come from the syntax.
    for _ in 0..uris.len() {
        refresh(&s, &uris);
    }

    // From then on every file keeps its compiled colors, and no refresh asks for a compile.
    for round in 0..4 {
        let (kinds, compiles) = refresh(&s, &uris);

        assert!(
            kinds.iter().all(|k| *k == SemanticTokenKind::Function),
            "round {round}: {kinds:?}"
        );
        assert_eq!(compiles, 0, "round {round}");
    }

    assert!(
        s.compile_counts().1 < uris.len(),
        "the cache keeps fewer than the programs"
    );
}
