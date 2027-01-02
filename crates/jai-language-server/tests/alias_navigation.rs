//! A constant bound to another declaration (`half :: half_fast;`) is its own name: go to
//! definition, references, rename, highlights and call hierarchy land on the `half ::` line,
//! and signature help, hover and inlay hints still read the procedure behind it.
use jai_language_server::Range;
use test_support::lsp::server::{Location, Setup};

const PROGRAM: &str = "half_fast :: (value: float) -> float {
    return value * 0.5;
}

half :: half_fast;

Vec :: struct {
    x: float;
}

Point :: Vec;

main :: () {
    a := half(1.0);
    b := half_fast(2.0);
    p: Point;
    q: Vec;
}
";

#[test]
fn definition_of_a_call_through_an_alias_is_the_alias() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let found = server.definition(&main, "half(1.0)");

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, main.position("half ::").line);
}

#[test]
fn definition_of_the_target_named_on_the_alias_line_is_the_target() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let found = server.definition(&main, "half_fast;");

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, 0);
}

#[test]
fn definition_of_a_type_alias_is_the_alias() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let found = server.definition(&main, "Point;");

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, main.position("Point ::").line);
    let found = server.definition(&main, ":: |Vec;");

    assert_eq!(found[0].range.start.line, main.position("Vec ::").line);
}

#[test]
fn references_and_highlights_of_an_alias_leave_out_its_target() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let lines = |ranges: Vec<Range>| -> Vec<u32> { ranges.iter().map(|r| r.start.line).collect() };
    let line = |marker: &str| main.position(marker).line;
    let highlights = server.document_highlights(&main, "half(1.0)");

    assert_eq!(lines(highlights), [line("half ::"), line("half(1.0)")]);
    let uses = server.uses(&main, "half ::");

    let call = Location {
        uri: main.uri().to_owned(),
        range: main.range("|half|(1.0)"),
    };

    assert_eq!(uses, [call]);
    let target = server.document_highlights(&main, "half_fast ::");

    assert_eq!(
        lines(target),
        [0, line("half_fast;"), line("half_fast(2.0)")]
    );
}

#[test]
fn renaming_an_alias_leaves_its_target() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let mut changes = server.rename(&main, "half(1.0)", "halve");
    let edits = changes.remove(main.uri()).expect("rename");

    assert!(changes.is_empty(), "{changes:?}");
    assert_eq!(edits.len(), 2, "{edits:?}");
    assert!(edits.iter().all(|e| e.range.start.line != 0), "{edits:?}");
}

#[test]
fn signature_help_reads_the_procedure_behind_an_alias() {
    let text = PROGRAM.replace("half(1.0)", "half()");
    let (mut server, main) = Setup::stdlib().open(&text);
    let help = server
        .signature_help(&main, "half(|)")
        .expect("signature help");

    assert!(
        help.signatures[0].label.contains("value: float"),
        "{help:?}"
    );
}

#[test]
fn call_hierarchy_of_an_alias_is_the_procedure() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let items = server.call_hierarchy_names(&main, "half(1.0)");

    assert_eq!(items, ["half_fast"]);
}

/// A constant naming a polymorphic struct's instance (`Tree :: Box(Leaf, Branch)`) declares no
/// struct of its own: its uses go to the constant, in a body, a struct and a procedure header.
#[test]
fn definition_of_a_named_instance_is_the_constant() {
    let text = "Leaf :: struct { x: int; }
Box :: struct(types: ..Type) {
    first: types[0];
}
Tree :: Box(Leaf, Branch);
Branch :: struct {
    children: [..] *Tree;
}
Pair :: Box(int);
first_of :: (pair: Pair, $F: Type) -> int { return pair.first; }
main :: () {
    t: Tree;
    n := first_of(Pair.{ 1 }, int);
}
";
    let (mut server, main) = Setup::stdlib().open(text);

    for (marker, declared) in [
        ("Tree;\n}", "Tree ::"),
        ("Tree;\n    n", "Tree ::"),
        ("Pair, $F", "Pair ::"),
    ] {
        let found = server.definition(&main, marker);

        assert_eq!(found.len(), 1, "{marker}: {found:?}");
        assert_eq!(found[0].range.start, main.position(declared), "{marker}");
    }
}

#[test]
fn highlights_are_the_references_in_the_document_and_leave_out_other_files() {
    let mut server = Setup::stdlib()
        .project(&[
            (
                "lib.jai",
                "helper :: () -> int { return 1; }\nother :: () { x := helper(); y := helper(); }\n",
            ),
            (
                "main.jai",
                "#load \"lib.jai\";\nmain :: () { a := helper(); b := helper(); }\n",
            ),
        ])
        .start();
    let main = server.open_disk("main.jai");
    let cursor = "a := |helper();";
    let highlights = server.document_highlights(&main, cursor);
    let own: Vec<Range> = server
        .references(&main, cursor)
        .into_iter()
        .filter(|l| l.uri == main.uri())
        .map(|l| l.range)
        .collect();

    assert_eq!(highlights.len(), 2, "{highlights:?}");
    assert_eq!(highlights, own);
    assert!(
        server
            .references(&main, cursor)
            .iter()
            .any(|l| l.uri != main.uri()),
        "the references reach the other file"
    );
}
