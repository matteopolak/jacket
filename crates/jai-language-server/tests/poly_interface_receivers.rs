//! The body of a procedure with a `$T/interface I` or `$T/I` parameter is written against `I`:
//! hover shows the declared type, completion offers the members of `I` and then the members the
//! instances add, and go to definition of a member lands on the member of `I`, however the value
//! of type `T` was reached.
use test_support::lsp::cursor;
use test_support::lsp::server::Setup;

const SHAPES: &str = "Has_Position :: struct { x, y: float; }
Ship :: struct { name: string; x, y: float; }
Rock :: struct { x, y: float; mass: float; }
";

fn program(restriction: &str, body: &str) -> String {
    format!(
        "{SHAPES}reach :: (thing: $T/{restriction}) -> float {{\n    {body}\n}}\n\
         main :: () {{ a := reach(Ship.{{ x = 3, y = 4 }}); b := reach(Rock.{{ x = 1 }}); }}\n"
    )
}

/// The labels offered where `|` marks the cursor.
fn labels(source: &str) -> Vec<String> {
    let (text, at) = cursor(source);
    let (mut server, main) = Setup::lean().open(&text);
    let list = server.completion(&main, at);

    list.items.into_iter().map(|i| i.label).collect()
}

const RESTRICTIONS: [&str; 2] = ["interface Has_Position", "Has_Position"];

#[test]
fn hover_shows_the_declared_type() {
    for r in RESTRICTIONS {
        let p = program(r, "return thing.x;");
        let (mut server, main) = Setup::stdlib().open(&p);
        let text = server.hover(&main, "thing.x").text;

        assert_eq!(text, format!("thing: $T/{r}"), "{p}");
    }
}

#[test]
fn completion_offers_the_interface_members_and_the_instances_own() {
    let source = program("interface Has_Position", "return thing.|x;");
    let l = labels(&source);

    for name in ["x", "y", "name", "mass"] {
        assert!(l.contains(&name.to_string()), "{source}\n{name}: {l:?}");
    }

    // `$T/Has_Position` is no interface: `T` is a `Has_Position`, nothing more is known of it.
    let source = program("Has_Position", "return thing.|x;");
    let l = labels(&source);

    assert!(
        l.contains(&"x".to_string()) && l.contains(&"y".to_string()),
        "{source}\n{l:?}"
    );
    assert!(!l.contains(&"name".to_string()), "{source}\n{l:?}");
}

/// A marker interface declares none of the fields its body uses; they are the instances'.
#[test]
fn a_marker_interface_still_completes_the_fields_the_body_uses() {
    let source = "Marker :: struct { IsShape :: true; }
Ship :: struct { IsShape :: true; name: string; }
Rock :: struct { IsShape :: true; mass: float; }
reach :: (thing: $T/interface Marker) { v := thing.|mass; }
main :: () { reach(Ship.{}); reach(Rock.{}); }
";
    let l = labels(source);

    assert!(
        l.contains(&"IsShape".to_string())
            && l.contains(&"name".to_string())
            && l.contains(&"mass".to_string()),
        "{source}\n{l:?}"
    );
}

#[test]
fn completion_follows_copies_and_pointers() {
    for r in RESTRICTIONS {
        let source = program(r, "t := thing; return t.|x;");
        let l = labels(&source);

        // Only an `interface` leaves the body free to use what the instances add.
        assert!(
            l.contains(&"y".to_string())
                && l.contains(&"name".to_string()) == r.starts_with("interface"),
            "{source}\n{r}: {l:?}"
        );
    }

    let source = format!(
        "{SHAPES}reach :: (thing: *$T/interface Has_Position) -> float {{ return thing.|x; }}\n\
         main :: () {{ s: Ship; reach(*s); }}\n"
    );
    let l = labels(&source);

    assert!(
        l.contains(&"y".to_string()) && l.contains(&"name".to_string()),
        "{source}\n{l:?}"
    );
}

#[test]
fn definition_goes_to_the_interface_member() {
    for r in RESTRICTIONS {
        let p = program(r, "return thing.x;");
        let (mut server, main) = Setup::stdlib().open(&p);
        let defs = server.definition(&main, "x;\n}");
        // The first of these is the one in `Has_Position`.
        let declared = test_support::lsp::at(&p, "x, y: float");

        assert_eq!(defs.len(), 1, "{p}\n{r}: {defs:?}");
        assert_eq!(defs[0].range.start, declared, "{p}\n{r}: {defs:?}");
    }
}

/// Without a constraint the body is checked once per instance and offers all of them.
#[test]
fn an_unconstrained_parameter_still_offers_every_instance() {
    let source = format!(
        "{SHAPES}reach :: (thing: $T) {{ v := thing.|x; }}\n\
         main :: () {{ reach(Ship.{{}}); reach(Rock.{{}}); }}\n"
    );
    let l = labels(&source);

    assert!(
        l.contains(&"name".to_string()) && l.contains(&"mass".to_string()),
        "{source}\n{l:?}"
    );
}
