//! `.` where an enum value is expected completes the enum's members, also while the text being
//! edited no longer type-checks: the expected type comes from the syntax around the dot and the
//! last good analysis.
use jai_language_server::Range;
use test_support::lsp::server::{Cursor, Doc, Server, Setup};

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

/// A server that has compiled `text`.
fn compiled(text: &str) -> (Server, Doc) {
    let (mut server, main) = Setup::lean().open(text);

    server.diagnostics(&main);
    (server, main)
}

fn names(server: &mut Server, doc: &Doc, cursor: impl Cursor) -> Vec<String> {
    let list = server.completion(doc, cursor);
    let mut names: Vec<String> = list.items.into_iter().map(|i| i.label).collect();

    names.sort();
    names
}

/// `GOOD` with `old` replaced by `new` and a second, unrelated error added, so the text does not
/// check.
fn broken(old: &str, new: &str) -> String {
    assert!(GOOD.contains(old), "{old}");
    GOOD.replacen(old, new, 1).replace(
        "    d: Color;\n",
        "    d: Color;\n    broken := missing_name;\n",
    )
}

/// Completion at `cursor` of `GOOD`, once edited into `broken(old, new)`.
fn check(old: &str, new: &str, cursor: &str, expected: &[&str]) {
    let (mut server, mut main) = compiled(GOOD);

    server.replace(&mut main, &broken(old, new));
    assert_eq!(names(&mut server, &main, cursor), expected, "{new}");
}

#[test]
fn a_call_argument() {
    check("paint(.RED, .ROUND);", "paint(.);", "paint(.|", &COLORS);
    check(
        "paint(.RED, .ROUND);",
        "paint(.RED, .);",
        ".RED, .|",
        &SHAPES,
    );
}

#[test]
fn a_named_argument() {
    check(
        "paint(shape = .ROUND, shade = .RED);",
        "paint(shape = ., shade = .RED);",
        "paint(shape = .|",
        &SHAPES,
    );
    check(
        "paint(shape = .ROUND, shade = .RED);",
        "paint(shape = .ROUND, shade = .);",
        "shade = .|",
        &COLORS,
    );
}

#[test]
fn an_equality_operand() {
    check("if d == .RED {}", "if d == . {}", "d == .|", &COLORS);
    check("if d != .RED {}", "if d != . {}", "d != .|", &COLORS);
}

#[test]
fn an_assignment() {
    check("d = .GREEN;", "d = .;", "d = .|", &COLORS);
}

#[test]
fn a_case() {
    check("case .RED;", "case .;", "case .|", &COLORS);
}

#[test]
fn a_return() {
    check("return .RED;", "return .;", "return .|", &COLORS);
}

#[test]
fn a_struct_literal_field() {
    check(
        "color = .RED, shape = .ROUND",
        "color = ., shape = .ROUND",
        "color = .|",
        &COLORS,
    );
    // After the dot of the call's named argument, which the edit leaves as it was.
    check(
        "color = .RED, shape = .ROUND",
        "color = .RED, shape = .",
        "paint(shape = .|",
        &SHAPES,
    );
    check(
        "color = .RED, shape = .ROUND",
        "color = .RED, shape = .",
        "color = .RED, shape = .|",
        &SHAPES,
    );
}

/// Only the members that start with the typed letters are offered, none of them left from before
/// the edit.
#[test]
fn a_prefix_filters_and_nothing_is_stale() {
    check("d = .GREEN;", "d = .G;", "d = .G|", &["GREEN"]);
    check("d = .GREEN;", "d = .GRE;", "d = .GRE|", &["GREEN"]);
    check("d = .GREEN;", "d = .BL;", "d = .BL|", &["BLUE"]);
    check(
        "paint(.RED, .ROUND);",
        "paint(.RED, .SQ);",
        ".SQ|",
        &["SQUARE"],
    );
}

/// The member's name deleted, only the dot left: the whole enum, not the deleted member alone.
#[test]
fn a_name_deleted_down_to_the_dot() {
    let (mut server, mut main) = compiled(GOOD);
    let text = broken("d = .GREEN;", "d = .GREEN;");

    server.replace(&mut main, &text.replace("d = .GREEN;", "d = .GREE;"));
    assert_eq!(names(&mut server, &main, "d = .GREE|"), ["GREEN"]);
    server.replace(&mut main, &text.replace("d = .GREEN;", "d = .;"));
    assert_eq!(names(&mut server, &main, "d = .|"), COLORS);
}

/// A fresh `.` typed where nothing was before, with the earlier statement deleted too.
#[test]
fn a_fresh_dot() {
    let (mut server, mut main) = compiled(GOOD);
    let text = broken("d = .GREEN;", "d = ").replace("d = \n", "d = .\n");

    server.replace(&mut main, &text);
    assert_eq!(names(&mut server, &main, "d = .|"), COLORS);
}

/// Accepting an item replaces the whole `.`-prefixed word.
#[test]
fn the_edit_covers_the_dotted_word() {
    let (mut server, mut main) = compiled(GOOD);

    server.replace(&mut main, &broken("d = .GREEN;", "d = .GR;"));

    let list = server.completion(&main, "d = .GR|");
    let range = list.item("GREEN").replace.expect("a text edit range");

    assert_eq!(
        range,
        Range {
            start: main.position("d = .|GR"),
            end: main.position("d = .GR|"),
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
    let (mut server, mut main) = compiled(good);

    assert_eq!(names(&mut server, &main, "face(.SOUTH|"), ["SOUTH"]);
    let deleted = good.replace("face(.SOUTH);", "face(.);");

    server.replace(&mut main, &deleted);
    assert_eq!(
        names(&mut server, &main, "face(.|"),
        ["EAST", "NORTH", "SOUTH"]
    );
    let broken = deleted.replace("face(.);", "face(.);\n    oops := missing_name;");

    server.replace(&mut main, &broken);
    assert_eq!(
        names(&mut server, &main, "face(.|"),
        ["EAST", "NORTH", "SOUTH"]
    );
}
