//! The errors, notes and colors of a session edited one place at a time are those of a session
//! opened on the text.
use jai_language_server::{Range, Session, TextChange};
use test_support::lsp::{open, position, uri};

/// What an editor shows for the document: each diagnostic with its place and its notes, and each
/// colored name.
fn shown(session: &Session) -> Vec<String> {
    let mut out: Vec<String> = session
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .map(|d| {
            let notes: Vec<String> = d
                .related
                .iter()
                .map(|note| format!("{:?} {}", note.range.start, note.message))
                .collect();

            format!("{:?} {} {notes:?}", d.range.start, d.message)
        })
        .collect();

    out.extend(
        session
            .semantic_tokens(&uri())
            .unwrap()
            .into_iter()
            .map(|token| format!("{:?} {:?}", token.position, token.kind)),
    );
    out
}

/// Replaces the first `old` by `new` for each of `edits`, in turn, in a session opened on `source`,
/// and compares it with a fresh session after each. Returns what the last text shows.
fn assert_edits(source: &str, edits: &[(&str, &str)]) -> Vec<String> {
    let mut text = source.to_owned();
    let mut session = open(source);
    let mut last = shown(&session);

    for (version, (old, new)) in edits.iter().enumerate() {
        let at = text.find(old).expect("the text to replace");
        let range = Range {
            start: position(&text, at),
            end: position(&text, at + old.len()),
        };

        text.replace_range(at..at + old.len(), new);
        session
            .change(
                &uri(),
                version as i32 + 2,
                &[TextChange {
                    range: Some(range),
                    range_length: None,
                    text: (*new).into(),
                }],
            )
            .unwrap();
        last = shown(&session);
        assert_eq!(last, shown(&open(&text)), "after `{old}` became `{new}`");
    }

    last
}

fn has(shown: &[String], message: &str) -> bool {
    shown.iter().any(|line| line.contains(message))
}

/// The error of an instance names the call that made it, where that call is now.
#[test]
fn an_error_in_an_instance_names_its_call_after_the_calls_moved() {
    let shown = assert_edits(
        "label :: ($T: Type) {\n    missing(T);\n}\n\nmain :: () {\n    label(s32);\n    label(bool);\n}\n",
        &[
            ("    label(bool)", "   \n    label(bool)"),
            ("label(s32);", ""),
        ],
    );

    assert!(has(&shown, "is instantiated here"), "{shown:#?}");
}

#[test]
fn a_main_returning_a_value_is_reported_after_a_declaration_is_begun() {
    let shown = assert_edits(
        "main :: (x: int) -> string { return \"a\"; }\n",
        &[("\"a\"; }\n", "\"a\"; }\n\n    p :")],
    );

    assert!(has(&shown, "`main` returns a value"), "{shown:#?}");
}

/// The body is made again, not the header the warning is in.
#[test]
fn a_warning_in_a_header_stays_when_the_body_is_edited() {
    let shown = assert_edits(
        "B :: #import \"Bindings_Generator\";\n\npeek :: (cursor: B.CXCursor) -> int {\n    return 1;\n}\n\nmain :: () {\n    peek(.{});\n}\n",
        &[("return 1;", "ret")],
    );

    assert!(has(&shown, "is private to the module"), "{shown:#?}");
}

/// The `#modify` that rejects the call runs at compile time, which an edited compile is past.
#[test]
fn a_rejected_call_is_reported_when_its_statement_is_complete_again() {
    let shown = assert_edits(
        "#import \"Extensions/Linear\";\n\nmain :: () {\n    v := normalize(IVec3.{ 1, 2, 3 });\n}\n",
        &[("3 });", "3"), ("2, 3", "2, 3 }"), ("3 }", "3 });")],
    );

    assert!(has(&shown, "needs float elements"), "{shown:#?}");
}

#[test]
fn a_missing_module_is_reported_beside_a_syntax_error_in_the_same_body() {
    let shown = assert_edits(
        "grabbed :: () -> s64 {\n    Imported :: #import \"No_Such_Module\";\n    using Imported;\n    return 1;\n}\n\nmain :: () {\n    grabbed();\n}\n",
        &[("using Imported", "u Imported")],
    );

    assert!(has(&shown, "`No_Such_Module` not found"), "{shown:#?}");
}

/// A macro nothing expands is checked with stand-ins, which its parameters' colors come from.
#[test]
fn a_macro_whose_last_use_went_keeps_the_colors_of_its_parameters() {
    let shown = assert_edits(
        "look :: (where := #scope_caller) -> int #expand {\n    return where.absent;\n}\n\nmain :: () {\n    x := look();\n}\n",
        &[("x := look();", "")],
    );

    assert!(
        shown.iter().any(|line| line.ends_with(" Parameter")),
        "{shown:#?}"
    );
}

/// The baked copy is made from the body that was replaced.
#[test]
fn a_procedure_baked_with_a_context_field_can_be_edited() {
    assert_edits(
        "#import \"Basic\";\n\nmarked :: Allocator.{ null, null };\n\nbonus :: (n: int, extra: int) -> int {\n    if n > 3 return n + extra;\n    return n;\n}\n\nbonus_marked :: #bake_arguments bonus(extra = 10,, allocator = marked);\n\nmain :: () {\n    print(\"%\", bonus_marked(1));\n}\n",
        &[("return n;", "return n;\n"), ("return n;\n", "return 2;\n")],
    );
}

/// The header of the instance the call makes reads the call's arguments.
#[test]
fn a_call_with_an_error_in_its_instance_can_be_edited() {
    assert_edits(
        "#import \"Basic\";\nMap :: #import \"Extensions/Hash_Map\";\n\nPadded :: struct {\n    small: u8;\n    large: s64;\n}\n\nsame :: (a: Padded, b: Padded) -> bool {\n    return a.large == b.large;\n}\n\nmain :: () {\n    map: Map.Map(Padded, int, equal = same);\n\n    Map.insert(*map, .{ 1, 2 }, 3)\n}\n",
        &[("3)\n", "3);\n"), ("3);\n", "3);\n\n"), ("3);", "4);")],
    );
}

/// A string left open runs to the next quote, in a later body.
#[test]
fn a_body_after_an_open_string_is_closed_again() {
    assert_edits(
        "#import \"Basic\";\n\nhelper :: () {}\n\ncheck :: () {\n    helper();\n} @test\nspeed :: () {\n    helper();\n} @bench\n\nmain :: () {\n    c := 1;\n    c += 1;\n    print(\"%\\n\", c);\n}\n",
        &[
            ("c := 1;", "c := 1"),
            ("c := 1\n", "c := 1;\n"),
            ("    helper();\n} @test", "    helper();\"\n} @test"),
            ("\"\n} @test", "\"\n \n} @test"),
            (", c);", ", c)\";"),
            (", c)\";", ", c);"),
            ("\"\n \n", "\"\n\n"),
            ("\"\n\n", "\"\n"),
            ("\"\n} @test", "\n} @test"),
        ],
    );
}

#[test]
fn the_offer_of_the_word_struct_goes_once_the_procedure_is_called() {
    // Whether `Pool` reads as a struct depends on the uses in other bodies, which the edits
    // change without touching its own error.
    let source = "Bytes :: struct (count: s64) { data: [count] u8; }\n\
                  Pool :: (count: s64) {\n    bytes: Bytes(count);\n}\n\
                  main :: () {\n    x := 1;\n}\n";
    let offer = "if `Pool` is meant to be a struct";
    let called = ("x := 1;", "Pool(1);");

    assert!(has(&shown(&open(source)), offer));
    assert!(!has(&assert_edits(source, &[called]), offer));
    assert!(has(
        &assert_edits(source, &[called, ("Pool(1);", "x := 2;")]),
        offer
    ));
    // The body itself, which is then held apart from the header.
    assert!(!has(
        &assert_edits(
            source,
            &[("(count);\n", "(count);\n    bytes.data[0] = 1;\n")]
        ),
        offer
    ));
    assert!(has(
        &assert_edits(source, &[("    bytes:", "    more: int;\n    bytes:")]),
        offer
    ));
}

#[test]
fn errors_after_a_body_whose_brace_was_missing_keep_their_place_through_its_next_edits() {
    let shown = assert_edits(
        "fill :: () {\n    {x := 1;\n}\n\nsum :: () {\n    #import total\n",
        &[("{x := 1", "x := 100"), ("    x", "   x"), ("100", "2")],
    );

    assert!(has(&shown, "expected string literal"), "{shown:?}");
}

#[test]
fn the_enum_named_for_a_bare_member_is_the_same_after_the_layout_changed() {
    // Nothing else uses the enum, so only the help looks at it.
    let shown = assert_edits(
        "sum :: () -> int {\n    total := 0;\n    for FLAGS total += it;\n    return total;\n}\n",
        &[("sum", "\nsum"), ("total :=", "\n    total :=")],
    );

    assert!(
        has(&shown, "`FLAGS` is a member of enum `Enum_Type_Flags`"),
        "{shown:?}"
    );
}

/// What procedures that call each other read through a parameter is the same whichever of them
/// the rest of the program calls first.
#[test]
fn what_mutually_calling_procedures_read_does_not_depend_on_which_is_called_first() {
    assert_edits(
        "main :: () {\n    p: Pair;\n    first(*p, 3);\n}\n\nPair :: struct { a: int; b: int; }\n\nfirst :: (p: *Pair, n: int) {\n    if p.a > n second(p, n - 1);\n}\n\nsecond :: (p: *Pair, n: int) {\n    copy := p.*;\n    if copy.b > n first(p, n - 1);\n}\n",
        &[("    first(*p, 3)", "    second(*p, 3)")],
    );
}

#[test]
fn the_defaults_of_a_struct_are_checked_when_its_declaration_is_made_again() {
    let shown = assert_edits(
        "P :: struct {\n    y = 2;\n}\n\nmain :: () {}\n",
        &[
            ("P :: struct", "Q :: struct"),
            ("Q :: struct", "x \"\"\nQ :: struct"),
            (
                "x \"\"\nQ :: struct {\n    y = 2;\n}",
                "Q :: struct {\n    y = 2;\n}\nx \"\"",
            ),
        ],
    );

    assert!(has(&shown, "`y` is not a member of `Q`"), "{shown:?}");
}

#[test]
fn the_defaults_of_every_struct_are_checked() {
    let shown = shown(&open(
        "P :: struct {\n    y = 2;\n}\n\nQ :: struct {\n    z = 2;\n}\n\nmain :: () {}\n",
    ));

    assert!(has(&shown, "`y` is not a member of `P`"), "{shown:?}");
    assert!(has(&shown, "`z` is not a member of `Q`"), "{shown:?}");
}

/// A missing import is the file's error, whichever body's check ran into it first.
#[test]
fn a_missing_import_stays_after_the_body_that_met_it_is_checked_again() {
    let shown = assert_edits(
        "// ab\n#import \"Basic\";\n#import \"Nope\";\n\nmain :: () {\n    assert(t.number == 8);\n    assert(tprint(\"%\", 3) == \"3\");\n}\n",
        &[("ab", "cd"), ("assert(t", "sert(t")],
    );

    assert!(has(&shown, "module `Nope` not found"), "{shown:#?}");
}
