//! A polymorphic procedure nothing calls is hovered as in a fresh session after a declaration
//! beside it is taken out in place.
use jai_language_server::{DocumentUri, Position, SemanticTokenKind, Session, TextChange};
use test_support::lsp::server::{Doc, Server, Setup};
use test_support::lsp::{open_file, position, project};

fn replace(s: &mut Session, uri: &DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

const POLYMORPH: &str = "#import \"Basic\";\n\
    zzz :: () -> s64 { return 1; }\n\
    identity :: (x: $T, y: $U) -> T { return x; }\n\
    main :: () {\n    print(\"%\\n\", 1);\n}\n";

#[test]
fn a_polymorphic_procedure_nothing_calls_is_hovered_after_a_declaration_is_taken_out() {
    let dir = project("sketch-delete", &[("main.jai", POLYMORPH)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    // The first edit may still compile the program the file belongs to.
    replace(&mut s, &uri, 2, &POLYMORPH.replace("return 1", "return 2"));
    let _ = s.diagnostics(&uri);

    let compiled = s.compile_counts().0;
    let without = POLYMORPH.replace("zzz :: () -> s64 { return 1; }\n", "");

    replace(&mut s, &uri, 3, &without);

    let at = position(&without, without.find("identity").unwrap());
    let fresh_dir = project("sketch-delete-fresh", &[("main.jai", &without)]);
    let (fresh, fresh_uri, _) = open_file(&fresh_dir, "main.jai");

    assert_eq!(
        format!("{:?}", s.hover(&uri, at).unwrap()),
        format!("{:?}", fresh.hover(&fresh_uri, at).unwrap()),
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the declaration was taken out in place"
    );
}

const UNRESOLVED_HEADER: &str = "#import \"Basic\";\n\
    helper :: () -> s64 { return 1; }\n\
    adjacent :: (kind: NoSuchKind, name: string, count: s64) -> bool { return count > 0; }\n\
    caller :: () -> s64 {\n    adjacent(helper(), \"x\", 2);\n    return helper();\n}\n\
    main :: () {\n    print(\"%\\n\", caller());\n}\n";

/// The semantic token kinds of the line of `text` that holds `word`.
fn kinds_on_line(s: &Session, uri: &DocumentUri, text: &str, word: &str) -> Vec<String> {
    on_line(
        s.semantic_tokens(uri)
            .unwrap()
            .into_iter()
            .map(|t| (t.position, t.kind)),
        text,
        word,
    )
}

/// [`kinds_on_line`] for what the server answers a client.
fn shown_kinds_on_line(server: &mut Server, doc: &Doc, word: &str) -> Vec<String> {
    let tokens = server.semantic_tokens(doc);

    on_line(
        tokens.into_iter().map(|t| (t.position, t.kind)),
        doc.text(),
        word,
    )
}

fn on_line(
    tokens: impl Iterator<Item = (Position, SemanticTokenKind)>,
    text: &str,
    word: &str,
) -> Vec<String> {
    let line = text[..text.find(word).unwrap()].matches('\n').count() as u32;

    tokens
        .filter(|(position, _)| position.line == line)
        .map(|(position, kind)| format!("{}:{kind:?}", position.character))
        .collect()
}

/// A server with `text` on disk as the `main.jai` of its workspace, and that file open.
fn on_disk(text: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().project(&[("main.jai", text)]).start();
    let main = server.open_disk("main.jai");

    (server, main)
}

#[test]
fn the_types_of_a_header_that_did_not_resolve_keep_their_colors_when_a_body_that_calls_it_is_checked_again()
 {
    let dir = project("unresolved-header", &[("main.jai", UNRESOLVED_HEADER)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let _ = s.diagnostics(&uri);

    // The first edit may still compile the program the file belongs to.
    replace(
        &mut s,
        &uri,
        2,
        &UNRESOLVED_HEADER.replace("return 1", "return 2"),
    );
    let _ = s.diagnostics(&uri);

    let compiled = s.compile_counts().0;
    // `caller` named `helper`: it is checked again, and calls `adjacent` once more.
    let edited = UNRESOLVED_HEADER.replace(
        "helper :: () -> s64 { return 1; }",
        "helper :: () -> s64 { return 3; }\nzz :: 1;",
    );

    replace(&mut s, &uri, 3, &edited);

    let fresh_dir = project("unresolved-header-fresh", &[("main.jai", &edited)]);
    let (fresh, fresh_uri, _) = open_file(&fresh_dir, "main.jai");

    assert_eq!(
        kinds_on_line(&s, &uri, &edited, "adjacent ::"),
        kinds_on_line(&fresh, &fresh_uri, &edited, "adjacent ::")
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}

const TWO_INSTANCES: &str = "#import \"Basic\";\n\
    ident :: (x: $T) -> T {\n    return x;\n}\n\
    main :: () {\n    print(\"%\\n\", ident(2.5));\n}\n";

#[test]
fn the_types_a_polymorphic_parameter_stands_for_are_listed_in_one_order_whichever_instance_came_first()
 {
    let (mut s, mut main) = on_disk(TWO_INSTANCES);
    // The first edit may still compile the program the file belongs to.
    let first = TWO_INSTANCES.replace("return x;", "return (x);");

    s.replace(&mut main, &first);
    let _ = s.diagnostics(&main);

    // A caller written before `main` makes its instance after the one `main` made.
    let called = first.replace(
        "main :: ",
        "user :: () -> s64 {\n    return ident(5);\n}\nmain :: ",
    );

    s.replace(&mut main, &called);

    let (mut fresh, fresh_main) = on_disk(&called);
    let hovered = |s: &mut Server, doc: &Doc, cursor: &str| {
        s.try_hover(doc, cursor).map(|h| (h.text, h.kind, h.range))
    };

    for cursor in ["$|T", "x: $|T", "-> |T"] {
        assert_eq!(
            hovered(&mut s, &main, cursor),
            hovered(&mut fresh, &fresh_main, cursor),
            "{cursor}"
        );
    }
}

const ENUM_ALONE: &str = "Shared :: enum u32 {\n    IMPORTED :: 3;\n}\n";

#[test]
fn a_type_called_outside_any_body_is_colored_as_a_type_right_after_it_is_typed() {
    let called = format!("{ENUM_ALONE}\n    Shared()");
    let (mut s, mut main) = on_disk(ENUM_ALONE);
    let _ = s.diagnostics(&main);
    let _ = s.semantic_tokens(&main);

    s.replace(&mut main, &called);

    let (mut fresh, fresh_main) = on_disk(&called);
    let edited = shown_kinds_on_line(&mut s, &main, "Shared()");

    assert_eq!(
        edited,
        shown_kinds_on_line(&mut fresh, &fresh_main, "Shared()")
    );
    assert!(edited.contains(&"4:Type".to_string()), "{edited:?}");
}

/// A declaration that only names another's procedure or struct (`#procedure_of_call`,
/// `type_of`) is replaced without taking the other's facts with it.
#[test]
fn replacing_a_declaration_that_names_another_keeps_what_the_other_declared() {
    let cases = [
        (
            "procedure-of-call",
            "V :: struct { x: float; }\n\
             scale :: (a: V, s: float) -> V { return a; }\n\
             times :: #procedure_of_call scale(V.{}, 1.0);\n\
             main :: () {}\n",
            "a: V",
        ),
        (
            "operator-of-call",
            "V :: struct { x: float; }\n\
             scale :: (a: V, s: float) -> V { return a; }\n\
             operator* :: #procedure_of_call scale(V.{}, 1.0);\n\
             main :: () {}\n",
            "a: V",
        ),
        (
            "polymorph-body",
            "V :: struct { x: float; }\n\
             Range :: struct($T: Type) { min: T; max: T; }\n\
             make :: (max: $T) -> Range(T) { return Range(T).{}; }\n\
             Rect :: Range(V);\n\
             main :: () { r := make(V.{}); }\n",
            "max: $T",
        ),
        (
            "type-of-member",
            "Inner :: struct { a: s64; }\n\
             Outer :: struct { first: Inner; }\n\
             Probe :: type_of((Outer.{}).first);\n\
             main :: () {}\n",
            "a: s64",
        ),
    ];

    for (name, text, hovered) in cases {
        let dir = project(name, &[("main.jai", text)]);
        let (mut s, uri, _) = open_file(&dir, "main.jai");
        let at = position(text, text.find(hovered).unwrap());
        let fresh = format!("{:?}", s.hover(&uri, at).unwrap());
        let compiled = s.compile_counts().0;

        replace(&mut s, &uri, 2, &text.replace(".{}", ".{ missing = 0 }"));
        let _ = s.hover(&uri, at).unwrap();

        replace(&mut s, &uri, 3, &text.replace(".{}", ".{ }"));

        let at = position(text, text.find(hovered).unwrap());

        assert_eq!(format!("{:?}", s.hover(&uri, at).unwrap()), fresh, "{name}");
        assert_eq!(s.compile_counts().0, compiled, "{name}: replaced in place");
    }
}

/// Two overloads of a polymorphic procedure, each instantiated by a `#procedure_of_call`:
/// editing one makes the names again, and the other keeps what its instance told.
#[test]
fn editing_one_polymorphic_overload_keeps_what_the_other_instances_told() {
    let text = "V :: struct { x: float; }\n\
                Range :: struct($T: Type) { min: T; max: T; }\n\
                make :: (first: $T) -> Range(T) { return Range(T).{ max = first }; }\n\
                make :: (second: $T, third: T) -> Range(T) { return Range(T).{ second, third }; }\n\
                one :: #procedure_of_call make(V.{});\n\
                two :: #procedure_of_call make(V.{}, V.{});\n\
                make :: (x: float, y: float) -> Range(V) { return .{}; }\n\
                main :: () { a := make(V.{}); b := make(V.{}, V.{}); }\n";
    let dir = project("poly-overloads", &[("main.jai", text)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let at = position(text, text.find("first").unwrap());
    let fresh = format!("{:?}", s.hover(&uri, at).unwrap());
    let compiled = s.compile_counts().0;

    replace(
        &mut s,
        &uri,
        2,
        &text.replace("second, third }", "second,  third }"),
    );

    assert_eq!(format!("{:?}", s.hover(&uri, at).unwrap()), fresh);
    assert_eq!(s.compile_counts().0, compiled, "replaced in place");
}
