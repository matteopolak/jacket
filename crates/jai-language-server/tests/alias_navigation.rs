//! A constant bound to another declaration (`half :: half_fast;`) is its own name: go to
//! definition, references, rename, highlights and call hierarchy land on the `half ::` line,
//! and signature help, hover and inlay hints still read the procedure behind it.
use jai_language_server::Range;
use test_support::lsp::{at, at_nth, at_offset, open, uri};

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

fn line_of(text: &str, needle: &str) -> u32 {
    let at = text.find(needle).unwrap_or_else(|| panic!("no {needle:?}"));

    text[..at].matches('\n').count() as u32
}

#[test]
fn definition_of_a_call_through_an_alias_is_the_alias() {
    let s = open(PROGRAM);
    let found = s.definition(&uri(), at(PROGRAM, "half(1.0)")).unwrap();

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, line_of(PROGRAM, "half ::"));
}

#[test]
fn definition_of_the_target_named_on_the_alias_line_is_the_target() {
    let s = open(PROGRAM);
    let found = s.definition(&uri(), at(PROGRAM, "half_fast;")).unwrap();

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, 0);
}

#[test]
fn definition_of_a_type_alias_is_the_alias() {
    let s = open(PROGRAM);
    let found = s.definition(&uri(), at(PROGRAM, "Point;")).unwrap();

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, line_of(PROGRAM, "Point ::"));
    let found = s.definition(&uri(), at(PROGRAM, "Vec;")).unwrap();

    assert_eq!(found[0].range.start.line, line_of(PROGRAM, "Vec ::"));
}

#[test]
fn references_and_highlights_of_an_alias_leave_out_its_target() {
    let s = open(PROGRAM);
    let lines = |ranges: Vec<Range>| -> Vec<u32> { ranges.iter().map(|r| r.start.line).collect() };
    let highlights = s
        .document_highlights(&uri(), at_nth(PROGRAM, "half(1.0)", 0, 0))
        .unwrap();

    assert_eq!(
        lines(highlights),
        [line_of(PROGRAM, "half ::"), line_of(PROGRAM, "half(1.0)")]
    );
    let uses = s.references(&uri(), at(PROGRAM, "half ::"), false).unwrap();

    assert_eq!(uses.len(), 1, "{uses:?}");
    let target = s
        .document_highlights(&uri(), at(PROGRAM, "half_fast ::"))
        .unwrap();

    assert_eq!(
        lines(target),
        [
            0,
            line_of(PROGRAM, "half_fast;"),
            line_of(PROGRAM, "half_fast(2.0)")
        ]
    );
}

#[test]
fn renaming_an_alias_leaves_its_target() {
    let s = open(PROGRAM);
    let edits = s
        .rename(&uri(), at(PROGRAM, "half(1.0)"), "halve")
        .unwrap()
        .expect("rename")
        .remove(0)
        .1;

    assert_eq!(edits.len(), 2, "{edits:?}");
    assert!(edits.iter().all(|e| e.range.start.line != 0), "{edits:?}");
}

#[test]
fn signature_help_reads_the_procedure_behind_an_alias() {
    let text = PROGRAM.replace("half(1.0)", "half()");
    let s = open(&text);
    let help = s
        .signature_help(&uri(), at_offset(&text, "half()", 5))
        .unwrap()
        .expect("signature help");

    assert!(
        help.signatures[0].label.contains("value: float"),
        "{help:?}"
    );
}

#[test]
fn call_hierarchy_of_an_alias_is_the_procedure() {
    let s = open(PROGRAM);
    let items = s
        .prepare_call_hierarchy(&uri(), at(PROGRAM, "half(1.0)"))
        .unwrap();

    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].name, "half_fast");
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
    let s = open(text);

    for (marker, declared) in [
        ("Tree;\n}", "Tree ::"),
        ("Tree;\n    n", "Tree ::"),
        ("Pair, $F", "Pair ::"),
    ] {
        let found = s.definition(&uri(), at(text, marker)).unwrap();

        assert_eq!(found.len(), 1, "{marker}: {found:?}");
        assert_eq!(found[0].range.start, at(text, declared), "{marker}");
    }
}

#[test]
fn highlights_are_the_references_in_the_document_and_leave_out_other_files() {
    use test_support::lsp::{open_from_disk, project, workspace_session};

    let dir = project(
        "highlights-own-file",
        &[
            (
                "lib.jai",
                "helper :: () -> int { return 1; }\nother :: () { x := helper(); y := helper(); }\n",
            ),
            (
                "main.jai",
                "#load \"lib.jai\";\nmain :: () { a := helper(); b := helper(); }\n",
            ),
        ],
    );
    let mut s = workspace_session(dir.path());
    let (uri, text) = open_from_disk(&mut s, dir.path(), "main.jai");
    let position = at(&text, "helper();");
    let highlights = s.document_highlights(&uri, position).unwrap();
    let own: Vec<_> = s
        .references(&uri, position, true)
        .unwrap()
        .into_iter()
        .filter(|l| l.uri == uri.as_str())
        .map(|l| l.range)
        .collect();

    assert_eq!(highlights.len(), 2, "{highlights:?}");
    assert_eq!(highlights, own);
    assert!(
        s.references(&uri, position, true)
            .unwrap()
            .iter()
            .any(|l| l.uri != uri.as_str()),
        "the references reach the other file"
    );
}
