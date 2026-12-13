//! The body of a procedure with a `$T/interface I` or `$T/I` parameter is written against `I`:
//! hover shows the declared type, completion offers the members of `I` and then the members the
//! instances add, and go to definition of a member lands on the member of `I`, however the value
//! of type `T` was reached.
use test_support::lsp::{at, at_offset, cursor, file_uri, lean_session, open, uri};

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

fn labels(source: &str) -> Vec<String> {
    let (text, at) = cursor(source);
    let mut session = lean_session();
    let uri = file_uri("/interface_receivers/main.jai");

    session.open(uri.clone(), 1, text).unwrap();
    let list = session.completion(&uri, at).unwrap();
    list.items.into_iter().map(|i| i.label).collect()
}

const RESTRICTIONS: [&str; 2] = ["interface Has_Position", "Has_Position"];

#[test]
fn hover_shows_the_declared_type() {
    for r in RESTRICTIONS {
        let p = program(r, "return thing.x;");
        let s = open(&p);
        let hover = s
            .hover(&uri(), at_offset(&p, "thing.x", 0))
            .unwrap()
            .expect("hover");
        let text = &hover.contents.value;

        assert!(
            text.contains(&format!("$T/{r}")) || text.contains("Has_Position"),
            "{r}: {text}"
        );
        assert!(!text.starts_with("thing: Ship"), "{r}: {text}");
    }
}

#[test]
fn completion_offers_the_interface_members_and_the_instances_own() {
    let l = labels(&program("interface Has_Position", "return thing.|x;"));

    for name in ["x", "y", "name", "mass"] {
        assert!(l.contains(&name.to_string()), "{name}: {l:?}");
    }

    // `$T/Has_Position` is no interface: `T` is a `Has_Position`, nothing more is known of it.
    let l = labels(&program("Has_Position", "return thing.|x;"));

    assert!(
        l.contains(&"x".to_string()) && l.contains(&"y".to_string()),
        "{l:?}"
    );
    assert!(!l.contains(&"name".to_string()), "{l:?}");
}

/// A marker interface declares none of the fields its body uses; they are the instances'.
#[test]
fn a_marker_interface_still_completes_the_fields_the_body_uses() {
    let l = labels(
        "Marker :: struct { IsShape :: true; }
Ship :: struct { IsShape :: true; name: string; }
Rock :: struct { IsShape :: true; mass: float; }
reach :: (thing: $T/interface Marker) { v := thing.|mass; }
main :: () { reach(Ship.{}); reach(Rock.{}); }
",
    );

    assert!(
        l.contains(&"IsShape".to_string())
            && l.contains(&"name".to_string())
            && l.contains(&"mass".to_string()),
        "{l:?}"
    );
}

#[test]
fn completion_follows_copies_and_pointers() {
    for r in RESTRICTIONS {
        let l = labels(&program(r, "t := thing; return t.|x;"));

        // Only an `interface` leaves the body free to use what the instances add.
        assert!(
            l.contains(&"y".to_string())
                && l.contains(&"name".to_string()) == r.starts_with("interface"),
            "{r}: {l:?}"
        );
    }

    let l = labels(&format!(
        "{SHAPES}reach :: (thing: *$T/interface Has_Position) -> float {{ return thing.|x; }}\n\
         main :: () {{ s: Ship; reach(*s); }}\n"
    ));

    assert!(
        l.contains(&"y".to_string()) && l.contains(&"name".to_string()),
        "{l:?}"
    );
}

#[test]
fn definition_goes_to_the_interface_member() {
    for r in RESTRICTIONS {
        let p = program(r, "return thing.x;");
        let s = open(&p);
        let defs = s.definition(&uri(), at_offset(&p, "x;\n}", 0)).unwrap();

        assert_eq!(defs.len(), 1, "{r}: {defs:?}");
        assert_eq!(defs[0].range.start, at(&p, "x, y: float"), "{r}: {defs:?}");
    }
}

/// Without a constraint the body is checked once per instance and offers all of them.
#[test]
fn an_unconstrained_parameter_still_offers_every_instance() {
    let l = labels(&format!(
        "{SHAPES}reach :: (thing: $T) {{ v := thing.|x; }}\n\
         main :: () {{ reach(Ship.{{}}); reach(Rock.{{}}); }}\n"
    ));

    assert!(
        l.contains(&"name".to_string()) && l.contains(&"mass".to_string()),
        "{l:?}"
    );
}
