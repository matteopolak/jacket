//! A session edited into a text answers hover and definition exactly like a fresh session opened
//! on that text, wherever the edit only moved the layout.
use jai_language_server::{Position, Range, Session, Stage, TextChange};
use test_support::lsp::{open, position, uri};

/// The byte offsets of the lines that get a blank line before them: every line that has code
/// and does not follow a comment.
fn blank_line_offsets(text: &str) -> Vec<usize> {
    let mut at = Vec::new();
    let mut offset = 0;
    let mut previous = "";
    let mut candidates = 0;

    for line in text.split_inclusive('\n') {
        if offset > 0 && !line.trim().is_empty() && !previous.contains("//") {
            candidates += 1;

            // Every third, as a layout change that leaves most lines alone.
            if candidates % 3 == 1 {
                at.push(offset);
            }
        }

        if !line.trim().is_empty() {
            previous = line;
        }

        offset += line.len();
    }

    at
}

fn word_starts(text: &str) -> Vec<usize> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();

    (0..bytes.len())
        .filter(|&i| {
            word(bytes[i]) && (i == 0 || !word(bytes[i - 1])) && !bytes[i].is_ascii_digit()
        })
        .collect()
}

fn answers(s: &Session, text: &str) -> Vec<String> {
    word_starts(text)
        .into_iter()
        .map(|i| {
            let at = position(text, i);
            let hover = s.hover(&uri(), at).unwrap().map(|h| h.contents.value);
            let mut defs: Vec<_> = s
                .definition(&uri(), at)
                .unwrap()
                .into_iter()
                .map(|l| format!("{}:{}", l.range.start.line, l.range.start.character))
                .collect();

            defs.sort();
            let end = text[i..]
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .map_or(text.len(), |n| i + n);

            format!("{} at {:?}: {hover:?} {defs:?}", &text[i..end], at)
        })
        .collect()
}

/// Asks about `source`, edits it into a copy with blank lines in four requests (a request for
/// something else after each), and returns the answers of the edited session and of a fresh one.
fn edited_and_fresh(source: &str) -> (Vec<String>, Vec<String>) {
    let mut edited = open(source);
    let _ = answers(&edited, source);
    let at = blank_line_offsets(source);
    let mut current = source.to_owned();
    let per = at.len().div_ceil(4).max(1);
    let mut chunks: Vec<&[usize]> = at.chunks(per).collect();
    let mut version = 1;

    // Later lines first, so earlier offsets stay valid.
    chunks.reverse();

    for chunk in chunks {
        let mut changes = Vec::new();

        for &i in chunk.iter().rev() {
            let place = position(&current, i);

            current.insert(i, '\n');
            changes.push(TextChange {
                range: Some(Range {
                    start: place,
                    end: place,
                }),
                range_length: None,
                text: "\n".into(),
            });
        }

        version += 1;
        edited.change(&uri(), version, &changes).unwrap();
        let _ = edited.diagnostics(&uri());
        let _ = edited.hover(&uri(), position(&current, current.len() / 2));
    }

    let fresh = open(&current);

    (answers(&edited, &current), answers(&fresh, &current))
}

/// The diagnostics of `s`, as messages with their places.
fn diagnostics_of(s: &Session) -> Vec<String> {
    let mut all: Vec<String> = s
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .map(|d| {
            format!(
                "{}:{} {}",
                d.range.start.line, d.range.start.character, d.message
            )
        })
        .collect();

    all.sort();
    all
}

/// Every hover and definition of the edited session is the fresh session's.
fn assert_same(source: &str) {
    let (edited, fresh) = edited_and_fresh(source);
    let differing: Vec<String> = edited
        .iter()
        .zip(&fresh)
        .filter(|(e, f)| e != f)
        .map(|(e, f)| format!("edited {e}\n  fresh {f}"))
        .collect();

    assert_eq!(edited.len(), fresh.len());
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

/// A foreign procedure made again by an edit beside it has its parameters and library
/// recorded as a check of the whole program records them.
#[test]
fn foreign_procedures_keep_their_parameters_and_library_after_blank_lines() {
    assert_same(
        "libc :: #system_library \"libc\";
qsort :: (base: *void, count: u64, compare: (*void, *void) -> s32 #c_call) #foreign libc;

by_value :: (a: *void, b: *void) -> s32 #c_call {
    return 0;
}

main :: () {
    xs := s32.[5, 3, 9];
    qsort(xs.data, xs.count, by_value);
}
",
    );
}

/// A procedure that names a library does not keep pointing at the library's old declaration
/// when only that declaration is edited.
#[test]
fn a_library_declaration_edited_alone_is_found_by_the_foreign_procedures_naming_it() {
    assert_same(
        "#import \"Basic\";

libc :: #system_library \"libc\";
qsort :: (base: *void, count: u64) #foreign libc;

main :: () {
    xs := s32.[5, 3, 9, 1, 7];
    qsort(xs.data, xs.count);
}
",
    );
}

/// What a sketch of a polymorphic procedure recorded stays apart from what the program's own
/// check records afterwards: the instances' parameters are not taken for a sketch's.
#[test]
fn the_instances_of_a_polymorphic_procedure_are_not_sketches_after_an_edit() {
    assert_same(
        "count_of :: (tags: [$N] string) -> int {
    return N;
}

main :: () {
    a := count_of(.[\"a\", \"b\"]);
    b := count_of(.[\"a\", \"b\", \"c\"]);
}
",
    );
}

/// A parameter baked into an instance is declared in no file: editing a declaration the
/// instance reads does not try to make it again from its text.
#[test]
fn editing_beside_a_baked_instance_does_not_remake_its_parameter() {
    let (edited, fresh) = edited_and_fresh(
        "
stub :: ($$x: int) -> bool {
    return is_constant(x);
}
sum :: ($$n: int, k: int) -> int {
    assert(!stub(v));
    assert(sum(3, 4) == 7);
    p5 :: #procedure_of_call stub(v + 1);
    assert(p1 == p4);
    assert(p1 != p2);
    assert(p3 == p5);
    print(\"ok\n\");
}
",
    );

    assert_eq!(edited.len(), fresh.len());
}

/// The instances of a polymorphic procedure an edit made again leave one set of facts at the
/// span of `$T`, not those of two generations of instances.
#[test]
fn a_polymorph_parameter_has_the_facts_of_its_latest_instances_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/auto-bake-omitted-default.jai"
    ));
}

/// A constant written in a body (`p :: #procedure_of_call f(x)`) is declared again when the body
/// is checked again: what the old one recorded does not stay beside the new one's.
#[test]
fn a_constant_of_a_body_has_the_facts_of_its_latest_check_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/auto-bake-params.jai"
    ));
}

/// The lambdas a body wrote are made again with it: the old ones, and the instances only they
/// used, take their facts with them.
#[test]
fn the_lambdas_of_a_replaced_body_are_made_again_after_blank_lines() {
    assert_same(
        "#import \"Basic\";

main :: () {
    f := (x: int) => x + 1;
    a := f(1);
    b := f(2);
    print(\"%\\n\", a + b);
}
",
    );
    assert_same(include_str!(
        "../../../tests/compiler/regressions/lambda-in-lambda-return-type.jai"
    ));
}

/// Of the names recorded at one place, the one an answer takes does not depend on the order the
/// checks recorded them in, which an edit changes.
#[test]
fn the_name_at_a_place_does_not_depend_on_the_order_it_was_recorded_in() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/poly-default-lambda-instance.jai"
    ));
    assert_same(include_str!(
        "../../../tests/compiler/regressions/dollar-on-declared-type-bakes.jai"
    ));
}

/// The tags of a tagged union (`u16,, a: s8;`) are recorded when the descriptor of its type is
/// made, for whichever body asked first: replacing that body does not take them back.
#[test]
fn the_tags_of_a_union_stay_when_the_body_that_read_its_type_info_is_replaced() {
    let source = include_str!("../../../tests/compiler/regressions/tagged-union-constant-tags.jai");
    let mut edited = open(source);
    let _ = answers(&edited, source);
    let at = source.find("    assert(s.kind == 4").unwrap();
    let place = position(source, at);
    let mut current = source.to_owned();

    current.insert(at, '\n');
    edited
        .change(
            &uri(),
            2,
            &[TextChange {
                range: Some(Range {
                    start: place,
                    end: place,
                }),
                range_length: None,
                text: "\n".into(),
            }],
        )
        .unwrap();
    let _ = edited.diagnostics(&uri());

    assert_eq!(
        answers(&edited, &current),
        answers(&open(&current), &current)
    );
}

/// The entry point the library calls is `main`, whatever its parameters: that is for the lints to
/// find, not for the edit that adds a declaration beside it.
#[test]
fn a_main_with_parameters_has_the_same_diagnostics_after_a_declaration_is_added() {
    let before = "#import \"Basic\";

main :: () {
    heading(\"a\");
}

heading :: (title: string) {
    print(\"%\\n\", title);
}
";
    let mut edited = open(before);
    let _ = diagnostics_of(&edited);
    let at = |line: u32| Position {
        line,
        character: 0,
    };

    // `main` is written over with a procedure that takes a parameter.
    edited
        .change(
            &uri(),
            2,
            &[TextChange {
                range: Some(Range {
                    start: at(2),
                    end: Position {
                        line: 4,
                        character: 1,
                    },
                }),
                range_length: None,
                text: "main :: (title: string) {\n    print(\"%\\n\", title);\n}".into(),
            }],
        )
        .unwrap();
    let _ = diagnostics_of(&edited);

    // A copy of it is added above.
    let copy = "copy :: (title: string) {\n    print(\"%\\n\", title);\n}\n";

    edited
        .change(
            &uri(),
            3,
            &[TextChange {
                range: Some(Range {
                    start: at(2),
                    end: at(2),
                }),
                range_length: None,
                text: copy.into(),
            }],
        )
        .unwrap();

    let text = format!(
        "#import \"Basic\";\n\n{copy}main :: (title: string) {{\n    print(\"%\\n\", title);\n}}\n\nheading :: (title: string) {{\n    print(\"%\\n\", title);\n}}\n"
    );

    assert_eq!(diagnostics_of(&edited), diagnostics_of(&open(&text)));
}

/// What a request answers does not wait on the lints: a field of an instance of a polymorphic
/// struct is described the same before and after the library bodies the lints lower are checked.
#[test]
fn a_hover_does_not_change_when_the_lints_have_run() {
    let source = "Buffer :: struct($N: int)
#modify {
    if N > 4 then return false, \"too large\";
    return true;
} {
    values: [N] int;
}

#add_context buffer: *Buffer(9);

main :: () {}
";
    let s = open(source);
    let at = position(source, source.find("values").unwrap() + 1);
    let _ = s.diagnostics_at(&uri(), Stage::Compile).unwrap();
    let before = s.hover(&uri(), at).unwrap().map(|h| h.contents.value);
    let _ = s.diagnostics_at(&uri(), Stage::Full).unwrap();
    let after = s.hover(&uri(), at).unwrap().map(|h| h.contents.value);

    assert_eq!(before, after);
}

/// A struct made again by an edit beside the structs it holds is found by the edits of those:
/// a name another declaration binds to the struct (`T` in `New(Derived)`) is not taken for the
/// declaration of it.
#[test]
fn a_struct_holding_another_is_made_again_when_that_one_is_edited() {
    assert_same(
        "#import \"Basic\";

Kind :: enum {
    A;
    B;
    C;
}

Base :: struct {
    kind: Kind;
    extra: int = 7;
}

Derived :: struct {
    #as using base: Base;
    kind = .B;
    value: int;
}

main :: () {
    d: Derived;
    n := New(Derived);

    assert(d.kind == .B);
    assert(n.kind == .B);
    assert(d.extra == 7);
}
",
    );
}

/// The structs a body declares are made again when the body is checked again; what the ones
/// before recorded of their fields is not left beside what the new ones record.
#[test]
fn a_struct_declared_in_a_body_has_the_fields_of_the_check_after_an_edit() {
    assert_same(
        "#import \"Basic\";

Top :: struct {
    a: int;
}

main :: () {
    Scoped :: struct {
        a: int;
    }
    flags :: (t: Type) -> Struct_Status_Flags {
        return (cast(*Type_Info_Struct) t).status_flags;
    }

    assert((flags(Scoped) & .LOCAL) != 0);
    assert((flags(Top) & .LOCAL) == 0);
    print(\"ok\\n\");
}
",
    );
}

/// The anonymous union a tagged union lays its members out in is part of the declaration
/// around it: its fields keep their layout and the enum its tag is of is the one now written.
#[test]
fn a_tagged_union_follows_the_enum_of_its_tag_and_keeps_its_field_layout() {
    assert_same(
        "#import \"Basic\";

Kind :: enum u8 {
    NUMBER;
    TEXT;
    LIST;
}

Typed :: union kind: Kind = .TEXT {
    .NUMBER,, number: s64;
    .TEXT,, text: string;
}

Holder :: struct {
    name: string;
    union tag := Kind.NUMBER {
        .NUMBER,, n: s64;
        .TEXT,, t: string;
    };
}

main :: () {
    a: Typed;

    assert(a.kind == .TEXT);

    h: Holder;

    assert(h.tag == .NUMBER);
}
",
    );
}

/// A file whose `#add_context` member is a field of the program's `Context` can be moved to
/// the text it has now: the field's span is one of the file's though the struct is not.
#[test]
fn a_context_member_is_moved_with_its_file_after_an_edit() {
    let (edited, fresh) = edited_and_fresh(
        "Backend_State :: struct {
    frames: int;
}

#add_context backend_state: *Backend_State;
",
    );

    assert_eq!(edited.len(), fresh.len());
}

/// An `#if` that compares an enum with an inferred member is checked once, before the module
/// parameters it picks: the member it names is the enum's declaration after an edit too.
#[test]
fn a_static_if_on_an_enum_names_the_enum_after_blank_lines() {
    assert_same(
        "#import \"Math\";

Build :: enum u8 {
    DEBUG;
    SHIPPING;
}

BUILD :: Build.DEBUG;

#if BUILD == .SHIPPING {
    #import \"Basic\"()(MEMORY_DEBUGGER = false);
} else {
    #import \"Basic\"()(MEMORY_DEBUGGER = true);
}

main :: () {
    assert(sin(0.0) == 0);
    print(\"ok\\n\");
}
",
    );
}

/// A `using` of a global is checked once, when its file loads: the members it brings in are the
/// ones of the struct now declared after an edit.
#[test]
fn a_using_global_names_the_members_of_the_struct_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/using-global-of-own-struct.jai"
    ));
    assert_same(include_str!(
        "../../../tests/compiler/regressions/using-global-of-struct-laid-out-after-its-field.jai"
    ));
    assert_same(include_str!(
        "../../../tests/compiler/regressions/howto-using-literal-and-this-in-macro.jai"
    ));
}

/// A `#run` at the top of a file is checked once: what it names is the declaration now there
/// after an edit.
#[test]
fn a_top_level_run_names_the_declarations_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/no-reset-globals-baked.jai"
    ));
}

/// The arguments of an `#import` are checked once: a type they name is the declaration now
/// there after an edit.
#[test]
fn the_arguments_of_an_import_name_the_declarations_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/semantics/pending-basic-program-interface.jai"
    ));
    assert_same(include_str!(
        "../../../tests/compiler/regressions/enum-condition-after-nested-static-if.jai"
    ));
}

/// The diagnostics of the edited session are the fresh session's.
fn assert_same_diagnostics(source: &str) {
    let mut edited = open(source);
    let _ = diagnostics_of(&edited);
    let at = blank_line_offsets(source);
    let mut current = source.to_owned();
    let per = at.len().div_ceil(4).max(1);
    let mut chunks: Vec<&[usize]> = at.chunks(per).collect();
    let mut version = 1;

    chunks.reverse();

    for chunk in chunks {
        let mut changes = Vec::new();

        for &i in chunk.iter().rev() {
            let place = position(&current, i);

            current.insert(i, '\n');
            changes.push(TextChange {
                range: Some(Range {
                    start: place,
                    end: place,
                }),
                range_length: None,
                text: "\n".into(),
            });
        }

        version += 1;
        edited.change(&uri(), version, &changes).unwrap();
        let _ = edited.diagnostics(&uri());
    }

    assert_eq!(diagnostics_of(&edited), diagnostics_of(&open(&current)));
}

/// A procedure of a call (`#procedure_of_call`) with a baked argument has the diagnostics of a
/// check of the whole program after an edit beside it.
#[test]
fn procedures_of_calls_with_baked_arguments_have_no_diagnostics_after_blank_lines() {
    assert_same_diagnostics(include_str!(
        "../../../tests/compiler/regressions/auto-bake-params.jai"
    ));
}

/// An operator made from a procedure of a call has the diagnostics of a check of the whole
/// program after an edit beside it.
#[test]
fn an_operator_made_of_a_procedure_of_a_call_has_the_same_diagnostics_after_blank_lines() {
    assert_same_diagnostics(include_str!(
        "../../../tests/compiler/regressions/operator-procedure-of-call.jai"
    ));
}

/// A struct a `#add_context` member points to is made again by an edit: the `Context` the
/// program has is not left holding the one that went, whose spans no longer have a place in
/// the text.
#[test]
fn a_context_member_names_the_struct_after_blank_lines() {
    let source =
        include_str!("../../../tests/compiler/regressions/add-context-pointer-to-global.jai");

    assert_same(source);
    assert_same_diagnostics(source);
}

/// A failed default leaves no initializer behind: once an edit fixes it, the edited session has
/// the diagnostics of a fresh one.
#[test]
fn a_fixed_default_of_a_struct_that_holds_its_own_type_leaves_no_diagnostic() {
    let broken = "D :: struct { kind: Type = D; n: int = missing; }\nmain :: () { d: D; e: D; }\n";
    let fixed = broken.replace("missing", "3333333");
    let mut edited = open(broken);

    assert!(!diagnostics_of(&edited).is_empty());
    edited
        .change(
            &uri(),
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: fixed.clone(),
            }],
        )
        .unwrap();

    assert_eq!(diagnostics_of(&edited), diagnostics_of(&open(&fixed)));
    // Only the hints about the unused variables are left.
    assert!(
        !diagnostics_of(&edited)
            .iter()
            .any(|d| d.contains("missing"))
    );
}

/// Programs in which one body is the first to ask for something computed once and cached for
/// every body (type information, a constant, a polymorphic instance, an overload, text a
/// `#insert` makes, a macro's expansion), so editing that body must leave the facts of the
/// thing computed.
const FIRST_ASKER_PROGRAMS: &[&str] = &[
    // Type information of a struct with notes, read by two bodies.
    "#import \"Basic\";

Point :: struct {
    x: s32; @Tracked
    y: s32;
}

first :: () {
    info := type_info(Point);
    print(\"%\\n\", info.members.count);
}

second :: () {
    info := type_info(Point);
    print(\"%\\n\", info.members[0].name);
}

main :: () {
    first();
    second();
}
",
    // A constant evaluated at compile time and used by two bodies.
    "SIZE :: #run compute(4);

compute :: (n: int) -> int {
    return n * 2;
}

first :: () -> int {
    return SIZE + 1;
}

second :: () -> int {
    return SIZE + 2;
}

main :: () {
    a := first();
    b := second();
}
",
    // A polymorphic procedure instantiated by two bodies with one type, and an overload set.
    "twice :: (v: $T) -> T {
    return v + v;
}

pick :: (a: s32) -> s32 { return a; }
pick :: (a: float32) -> float32 { return a; }

first :: () -> s32 {
    return twice(2) + pick(1);
}

second :: () -> s32 {
    return twice(3) + pick(2);
}

main :: () {
    a := first();
    b := second();
}
",
    // Text a `#insert` makes, and a macro expanded in two bodies.
    "Fields :: \"count: s32;\";

Box :: struct {
    #insert Fields;
}

bump :: (box: *Box) #expand {
    box.count += 1;
}

first :: () {
    b: Box;
    bump(*b);
}

second :: () {
    b: Box;
    bump(*b);
    bump(*b);
}

main :: () {
    first();
    second();
}
",
    // A generic struct instantiated by two bodies with one argument.
    "Pair :: struct ($T: Type) {
    a: T;
    b: T;
}

first :: () -> s32 {
    p: Pair(s32);
    return p.a;
}

second :: () -> s32 {
    p: Pair(s32);
    return p.b;
}

main :: () {
    a := first();
    b := second();
}
",
];

#[test]
fn what_one_body_computes_for_every_body_stays_when_that_body_is_edited() {
    for source in FIRST_ASKER_PROGRAMS {
        assert_same(source);
        assert_same_diagnostics(source);
    }
}

/// A struct made again by an edit takes the instances of polymorphic structs made for it: what
/// binding their parameters recorded does not stay beside what the new ones record.
#[test]
fn a_polymorphic_struct_parameter_has_the_facts_of_the_instances_left_by_an_edit() {
    let source =
        include_str!("../../../tests/compiler/regressions/procedure-of-call-overload-aliases.jai");
    let mut edited = open(source);
    let _ = answers(&edited, source);
    let at = source.find("    y: float;").unwrap();
    let place = position(source, at);
    let mut current = source.to_owned();

    current.insert(at, '\n');
    edited
        .change(
            &uri(),
            2,
            &[TextChange {
                range: Some(Range {
                    start: place,
                    end: place,
                }),
                range_length: None,
                text: "\n".into(),
            }],
        )
        .unwrap();
    let _ = edited.diagnostics(&uri());

    assert_eq!(
        answers(&edited, &current),
        answers(&open(&current), &current)
    );
}

/// A struct literal inside `type_of` keeps its own type's answers after an edit beside it.
#[test]
fn a_literal_in_type_of_has_the_same_answers_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/lsp-struct-literal-in-type-of.jai"
    ));
}

/// An operator made from a procedure of a call is answered after an edit as a fresh session
/// answers it.
#[test]
fn an_operator_made_of_a_procedure_of_a_call_has_the_same_answers_after_blank_lines() {
    assert_same(include_str!(
        "../../../tests/compiler/regressions/operator-procedure-of-call.jai"
    ));
}

/// A call inside `#code` is in no body: what colouring it looked up is asked again when the
/// declaration it names is renamed.
#[test]
fn a_call_in_code_is_coloured_as_fresh_after_its_procedure_is_renamed() {
    let source = "plain :: () {}\n\n#run {\n    code := #code {\n        plain();\n    };\n}\n\nmain :: () {}\n";
    let renamed = source.replacen("plain", "other", 1);
    let mut edited = open(source);
    let _ = edited.semantic_tokens(&uri()).unwrap();

    edited
        .change(
            &uri(),
            2,
            &[TextChange {
                range: Some(Range {
                    start: position(source, 0),
                    end: position(source, "plain".len()),
                }),
                range_length: None,
                text: "other".into(),
            }],
        )
        .unwrap();

    assert_eq!(
        format!("{:?}", edited.semantic_tokens(&uri()).unwrap()),
        format!("{:?}", open(&renamed).semantic_tokens(&uri()).unwrap())
    );
}

/// Asking which type a variable declared from an operator takes lays a struct out, or resolves a
/// signature, for good: an edit that has it made again there leaves its facts.
#[test]
fn what_the_type_of_a_declaration_is_asked_from_keeps_its_facts_after_blank_lines() {
    let laid_out = "Big :: struct {\n    x: int;\n}\n\nbase := 1;\n\nmain :: () {\n    r := base + Big.{ x = base }.x;\n}\n";
    let resolved = "narrow :: () -> u8, float32 {\n    return 3, 0.5;\n}\n\nmain :: () {\n    n := 1 + narrow();\n}\n";

    for source in [laid_out, resolved] {
        assert_same(source);
        // The first declaration alone, which makes the others that name it again.
        assert_same_after(source, &source.replacen("\n    ", "\n\n    ", 1));
    }
}

/// A session opened on `source` and edited into `text` answers like one opened on it.
fn assert_same_after(source: &str, text: &str) {
    let mut edited = open(source);
    let _ = answers(&edited, source);

    edited
        .change(
            &uri(),
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: text.into(),
            }],
        )
        .unwrap();

    let _ = edited.diagnostics(&uri());

    assert_eq!(answers(&edited, text), answers(&open(text), text));
}

/// Completing the members of a struct that opens an enum it declares does not make the enum a
/// second time.
#[test]
fn a_hover_on_an_opened_enum_member_does_not_change_when_members_were_completed() {
    let text = "Lamp :: struct {\n    using State :: enum {\n        OFF;\n        ON;\n    }\n}\n\nmain :: () {\n    lamp: Lamp;\n    on := Lamp.ON;\n}\n";
    let s = open(text);
    let at = position(text, text.find("OFF").unwrap());
    let hover = || s.hover(&uri(), at).unwrap().map(|h| h.contents.value);
    let before = hover();
    let members = s
        .completion(&uri(), position(text, text.find(".ON").unwrap() + 1))
        .unwrap();

    assert!(members.items.iter().any(|item| item.label == "OFF"));
    assert_eq!(before.as_deref(), Some("OFF : State : 0"));
    assert_eq!(hover(), before);
}
