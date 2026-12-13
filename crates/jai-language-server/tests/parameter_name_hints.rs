//! Parameter names are hinted before every kind of literal argument, but only where the
//! parameter shares its type with another one: `clamp(x, lo, hi)` needs them, `print(format,
//! args)` does not.
use jai_language_server::{Position, Range};
use test_support::lsp::{file_uri, lean_session};

const SOURCE: &str = "\
flags :: (enabled: bool, visible: bool) {}
names :: (first: string, second: string) {}
pointers :: (from: *int, to: *int) {}
numbers :: (width: int, height: int) {}
mixed :: (count: int, label: string, ready: bool) {}
main :: () {
    flags(true, false);
    names(\"a\", \"b\");
    pointers(null, null);
    numbers(640, 480);
    mixed(1, \"x\", true);
}
";

fn parameter_hints() -> Vec<(u32, String)> {
    let mut session = lean_session();
    let uri = file_uri("/hints/parameters.jai");
    let whole = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: SOURCE.lines().count() as u32,
            character: 0,
        },
    };

    session.open(uri.clone(), 1, SOURCE.into()).unwrap();
    session
        .inlay_hints(&uri, whole)
        .unwrap()
        .into_iter()
        .filter(|h| h.label.ends_with(':') && h.position.line >= 6)
        .map(|h| (h.position.line, h.label))
        .collect()
}

#[test]
fn every_kind_of_literal_gets_its_parameter_name_where_the_type_is_shared() {
    let hints = parameter_hints();
    let on = |line: u32| -> Vec<&str> {
        hints
            .iter()
            .filter(|(l, _)| *l == line)
            .map(|(_, label)| label.as_str())
            .collect()
    };

    assert_eq!(on(6), ["enabled:", "visible:"], "{hints:?}");
    assert_eq!(on(7), ["first:", "second:"], "{hints:?}");
    assert_eq!(on(8), ["from:", "to:"], "{hints:?}");
    assert_eq!(on(9), ["width:", "height:"], "{hints:?}");
}

#[test]
fn a_parameter_whose_type_nothing_else_has_is_not_named() {
    let hints = parameter_hints();

    assert!(hints.iter().all(|(line, _)| *line != 10), "{hints:?}");
}
