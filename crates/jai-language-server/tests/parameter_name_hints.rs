//! Parameter names are hinted before every kind of literal argument, but only where the
//! parameter shares its type with another one: `clamp(x, lo, hi)` needs them, `print(format,
//! args)` does not.
use test_support::lsp::server::Setup;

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
    let mut server = Setup::lean().start();
    let doc = server.open("/hints/parameters.jai", SOURCE);

    server
        .inlay_hints(&doc)
        .into_iter()
        .filter(|(position, label)| label.ends_with(':') && position.line >= 6)
        .map(|(position, label)| (position.line, label))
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
