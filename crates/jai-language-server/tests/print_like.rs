//! Format strings are found through the callee's `@PrintLike` note, not its name: the `%`
//! directives of the literal are format specifiers, hovering one names its argument, and a
//! count that does not match the arguments is a warning.
use jai_language_server::{Position, SemanticTokenKind};
use test_support::lsp::server::{Doc, Expect::*, Server, Setup};

/// `shout` is marked, `plain` has the same signature but no note. Neither forwards its
/// parameters, so only the note tells them apart.
const SOURCE: &str = "#import \"Basic\";\n\
    shout :: (what: string, parts: ..Any) -> int { return parts.count; } @PrintLike\n\
    plain :: (what: string, parts: ..Any) -> int { return parts.count; }\n\
    main :: () {\n\
    \x20   a := shout(\"x % y %\", 1, 2);\n\
    \x20   b := shout(\"only %\", 1, 2);\n\
    \x20   c := plain(\"p % q %\", 1);\n\
    \x20   print(\"lib %\\n\", a + b + c);\n\
    \x20   print(\"two %%\\n\", 1);\n\
    }\n";

fn specifiers(server: &mut Server, doc: &Doc) -> Vec<(Position, u32)> {
    server
        .semantic_tokens(doc)
        .into_iter()
        .filter(|t| t.kind == SemanticTokenKind::FormatSpecifier)
        .map(|t| (t.position, t.length))
        .collect()
}

#[test]
fn directives_follow_the_print_like_note_not_the_name() {
    let (mut server, main) = Setup::stdlib().open(SOURCE);
    let found = specifiers(&mut server, &main);

    for (cursor, marked) in [
        // The two `%` of the noted `shout` and the one of the library's `print` (itself noted).
        ("shout(\"x |% y %\"", true),
        ("shout(\"x % y |%\"", true),
        ("print(\"lib |%", true),
        // `plain` has no note: its literal is just a string.
        ("plain(\"p |% q %\"", false),
        // `%%` is two directives in a row, as `Basic` reads it.
        ("print(\"two |%%", true),
        ("print(\"two %|%", true),
    ] {
        assert_eq!(
            found.contains(&(main.position(cursor), 1)),
            marked,
            "{cursor}: {found:?}"
        );
    }
}

#[test]
fn count_mismatches_warn_only_for_print_like_callees() {
    let (mut server, main) = Setup::stdlib().open(SOURCE);
    let warnings: Vec<_> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.code == "check" && d.severity == 2)
        .collect();
    let lines: Vec<u32> = warnings.iter().map(|d| d.range.start.line).collect();

    // `shout("x % y %", 1, 2)` is right; `shout("only %", 1, 2)` and the library's
    // `print("two %%", 1)` are not; `plain` is not a formatter.
    assert!(lines.contains(&5), "{warnings:?}");
    assert!(lines.contains(&8), "{warnings:?}");
    assert!(!lines.contains(&4), "{warnings:?}");
    assert!(!lines.contains(&6), "{warnings:?}");
    assert!(
        warnings
            .iter()
            .any(|d| d.range.start.line == 5 && d.message.contains("`shout`")),
        "{warnings:?}"
    );
}

#[test]
fn hovering_a_directive_names_its_argument() {
    let (mut server, main) = Setup::stdlib().open(SOURCE);

    server
        .hover(&main, "shout(\"x % y |%\"")
        .check(&[Is("\"x % y %\"\n  % → 1: s64\n▸ % → 2: s64")]);
    // And a directive of an unmarked callee has no format hover.
    let hover = server.try_hover(&main, "plain(\"p |% q %\"");

    assert!(
        hover.is_none(),
        "plain callee must not get a format hover: {hover:?}"
    );
    // The line itself is answered: the callee has its hover.
    server.hover(&main, "c := |plain").check(&[Is(
        "#scope_export plain :: (what: string, parts: ..Any) -> int",
    )]);
}

#[test]
fn without_a_compile_the_documents_own_declarations_decide() {
    let text = "shout :: (what: string, parts: ..Any) { } @PrintLike\n\
        plain :: (what: string, parts: ..Any) { }\n\
        main :: () {\n    shout(\"a % b\", 1);\n    plain(\"a % b\", 1);\n}\n";
    let (mut server, main) = Setup::lean().open(text);
    let found = specifiers(&mut server, &main);

    assert_eq!(found.len(), 1, "{text}\n{found:?}");
    assert_eq!(found[0].0.line, 3, "{text}\n{found:?}");
}
