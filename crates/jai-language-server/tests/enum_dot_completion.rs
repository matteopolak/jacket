//! `.` where an enum value is expected completes the enum's members, also while the text being
//! edited no longer type-checks: the expected type comes from the syntax around the dot and the
//! last good analysis.
use jai_language_server::{CompletionItem, Position, Range, Session, TextChange};
use test_support::lsp::{after, lean_session, uri};

const GOOD: &str = "\
Color :: enum { RED; GREEN; BLUE; }
Shape :: enum { ROUND; SQUARE; }
Marker :: struct { color: Color; shape: Shape; }
paint :: (shade: Color, shape: Shape) {}
pick :: (c: Color) -> Color {
    return .RED;
}
main :: () {
    d: Color;
    paint(.RED, .ROUND);
    paint(shape = .ROUND, shade = .RED);
    if d == .RED {}
    if d != .RED {}
    d = .GREEN;
    if d == {
        case .RED;
    }
    m := Marker.{ color = .RED, shape = .ROUND };
}
";

const COLORS: [&str; 3] = ["BLUE", "GREEN", "RED"];
const SHAPES: [&str; 2] = ["ROUND", "SQUARE"];

/// A session that has compiled `GOOD`.
fn compiled() -> Session {
    let mut s = lean_session();

    s.open(uri(), 1, GOOD.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    s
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

fn items(s: &Session, at: Position) -> Vec<CompletionItem> {
    s.completion(&uri(), at).unwrap().items
}

fn names(s: &Session, at: Position) -> Vec<String> {
    let mut names: Vec<String> = items(s, at).into_iter().map(|i| i.label).collect();

    names.sort();
    names
}

/// `GOOD` with `old` replaced by `new` and a second, unrelated error added, so the text does not
/// check; the position is just after `marker` in the edited text.
fn broken(old: &str, new: &str) -> String {
    assert!(GOOD.contains(old), "{old}");
    GOOD.replacen(old, new, 1).replace(
        "    d: Color;\n",
        "    d: Color;\n    broken := missing_name;\n",
    )
}

fn check(old: &str, new: &str, marker: &str, back: usize, expected: &[&str]) {
    let text = broken(old, new);
    let mut s = compiled();

    replace_text(&mut s, 2, &text);
    let at = after(&text, marker, 0, back);

    assert_eq!(names(&s, at), expected, "{new}");
}

#[test]
fn a_call_argument() {
    check("paint(.RED, .ROUND);", "paint(.);", "paint(.", 0, &COLORS);
    check(
        "paint(.RED, .ROUND);",
        "paint(.RED, .);",
        ".RED, .",
        0,
        &SHAPES,
    );
}

#[test]
fn a_named_argument() {
    check(
        "paint(shape = .ROUND, shade = .RED);",
        "paint(shape = ., shade = .RED);",
        "shape = .",
        0,
        &SHAPES,
    );
    check(
        "paint(shape = .ROUND, shade = .RED);",
        "paint(shape = .ROUND, shade = .);",
        "shade = .",
        0,
        &COLORS,
    );
}

#[test]
fn an_equality_operand() {
    check("if d == .RED {}", "if d == . {}", "d == .", 0, &COLORS);
    check("if d != .RED {}", "if d != . {}", "d != .", 0, &COLORS);
}

#[test]
fn an_assignment() {
    check("d = .GREEN;", "d = .;", "d = .", 0, &COLORS);
}

#[test]
fn a_case() {
    check("case .RED;", "case .;", "case .", 0, &COLORS);
}

#[test]
fn a_return() {
    check("return .RED;", "return .;", "return .", 0, &COLORS);
}

#[test]
fn a_struct_literal_field() {
    check(
        "color = .RED, shape = .ROUND",
        "color = ., shape = .ROUND",
        "color = .",
        0,
        &COLORS,
    );
    check(
        "color = .RED, shape = .ROUND",
        "color = .RED, shape = .",
        "shape = .",
        0,
        &SHAPES,
    );
    // The literal itself: the marker above is first in the call to `paint`.
    check(
        "color = .RED, shape = .ROUND",
        "color = .RED, shape = .",
        "color = .RED, shape = .",
        0,
        &SHAPES,
    );
}

/// Only the members that start with the typed letters are offered, none of them left from before
/// the edit.
#[test]
fn a_prefix_filters_and_nothing_is_stale() {
    check("d = .GREEN;", "d = .G;", "d = .G", 0, &["GREEN"]);
    check("d = .GREEN;", "d = .GRE;", "d = .GRE", 0, &["GREEN"]);
    check("d = .GREEN;", "d = .BL;", "d = .BL", 0, &["BLUE"]);
    check(
        "paint(.RED, .ROUND);",
        "paint(.RED, .SQ);",
        ".SQ",
        0,
        &["SQUARE"],
    );
}

/// The member's name deleted, only the dot left: the whole enum, not the deleted member alone.
#[test]
fn a_name_deleted_down_to_the_dot() {
    let mut s = compiled();
    let text = broken("d = .GREEN;", "d = .GREEN;");
    let typing = text.replace("d = .GREEN;", "d = .GREE;");
    let deleted = text.replace("d = .GREEN;", "d = .;");

    replace_text(&mut s, 2, &typing);
    assert_eq!(names(&s, after(&typing, "d = .GREE", 0, 0)), ["GREEN"]);
    replace_text(&mut s, 3, &deleted);
    assert_eq!(names(&s, after(&deleted, "d = .", 0, 0)), COLORS);
}

/// A fresh `.` typed where nothing was before, with the earlier statement deleted too.
#[test]
fn a_fresh_dot() {
    let mut s = compiled();
    let text = broken("d = .GREEN;", "d = ").replace("d = \n", "d = .\n");

    replace_text(&mut s, 2, &text);
    assert_eq!(names(&s, after(&text, "d = .", 0, 0)), COLORS);
}

/// Accepting an item replaces the whole `.`-prefixed word.
#[test]
fn the_edit_covers_the_dotted_word() {
    let text = broken("d = .GREEN;", "d = .GR;");
    let mut s = compiled();

    replace_text(&mut s, 2, &text);
    let at = after(&text, "d = .GR", 0, 0);
    let list = items(&s, at);
    let green = list.iter().find(|i| i.label == "GREEN").expect("GREEN");
    let line = at.line;
    let start = text
        .lines()
        .nth(line as usize)
        .unwrap()
        .find(".GR")
        .unwrap() as u32;
    let range = green.replace.expect("a text edit range");

    assert_eq!(
        range,
        Range {
            start: Position {
                line,
                character: start + 1,
            },
            end: at,
        }
    );
}

/// Complete after `.SOUTH`, delete `SOUTH` leaving the dot, complete again: the enum's members,
/// not what the earlier text held.
#[test]
fn a_deleted_member_is_not_offered_stale() {
    let good = "\
Dir :: enum { NORTH; SOUTH; EAST; }
face :: (d: Dir) {}
main :: () {
    face(.SOUTH);
}
";
    let mut s = lean_session();

    s.open(uri(), 1, good.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    let at = after(good, "face(.SOUTH", 0, 0);

    assert_eq!(names(&s, at), ["SOUTH"]);
    let deleted = good.replace("face(.SOUTH);", "face(.);");

    replace_text(&mut s, 2, &deleted);
    assert_eq!(
        names(&s, after(&deleted, "face(.", 0, 0)),
        ["EAST", "NORTH", "SOUTH"]
    );
    let broken = deleted.replace("face(.);", "face(.);\n    oops := missing_name;");

    replace_text(&mut s, 3, &broken);
    assert_eq!(
        names(&s, after(&broken, "face(.", 0, 0)),
        ["EAST", "NORTH", "SOUTH"]
    );
}
