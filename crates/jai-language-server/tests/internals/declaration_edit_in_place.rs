//! Changing a top-level declaration (a procedure's header, say) replaces that declaration in the
//! kept compile and checks again only what looked its name up, instead of compiling the whole
//! program again.
use jai_language_server::{DiagnosticCode, DocumentUri, Session, Stage, TextChange};
use test_support::lsp::{open_file, project};

const MAIN: &str = "#import \"Basic\";\n\
    twice :: (a: s64) -> s64 { return a * 2; }\n\
    other :: () -> s64 { return 7; }\n\
    main :: () {\n    print(\"%\\n\", twice(21) + other());\n}\n";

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

fn check_errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics_at(uri, Stage::Compile)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect()
}

/// What a session opened on `text` says, to compare an edited one with.
fn fresh_errors(name: &str, text: &str) -> Vec<String> {
    let dir = project(name, &[("main.jai", text)]);
    let (s, uri, _) = open_file(&dir, "main.jai");

    check_errors(&s, &uri)
}

#[test]
fn a_changed_declaration_is_replaced_in_the_kept_compile() {
    let dir = project("declaration-edit", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let narrowed = mended.replace("(a: s64) -> s64", "(a: s32) -> s64");

    // A header the caller still matches: the declaration is replaced and the caller checked again,
    // with no new compile.
    replace(&mut s, &uri, 3, &narrowed);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the declaration was replaced in place"
    );

    // A header the caller does not match any more: the program is checked as a whole, and says so.
    let broken = mended.replace("(a: s64) -> s64", "(a: [] u8) -> s64");

    replace(&mut s, &uri, 4, &broken);
    assert!(
        !check_errors(&s, &uri).is_empty(),
        "main calls twice with a number"
    );

    // Back to what it was: the error goes.
    replace(&mut s, &uri, 5, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
}

#[test]
fn declarations_pasted_between_declarations_are_added_to_the_kept_compile() {
    let dir = project("declaration-paste", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    // The first edit may still compile the program the file belongs to.
    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let line = "twice :: (a: s64) -> s64 { return a * 3; }\n";
    let pasted = mended.replace(
        line,
        &format!(
            "{line}thrice :: (a: s64) -> s64 {{ return a * 3; }}\n\
             quad :: (a: s64) -> s64 {{ return twice(twice(a)); }}\n"
        ),
    );

    replace(&mut s, &uri, 3, &pasted);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the pasted declarations were added in place"
    );

    // The new names are in the compile: a body that calls one is checked against it.
    let used = pasted.replace("twice(21)", "quad(21)");

    replace(&mut s, &uri, 4, &used);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);

    // A pasted declaration with an error is reported, and the error goes with the declaration.
    let wrong = used.replace(
        "quad :: ",
        "wrong :: () -> s64 { return \"text\"; }\nquad :: ",
    );

    replace(&mut s, &uri, 5, &wrong);
    assert!(!check_errors(&s, &uri).is_empty(), "the pasted error");
    // Taking it away again drops it from the kept compile, and its error with it.
    replace(&mut s, &uri, 6, &used);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);
}

#[test]
fn an_edit_across_several_declarations_replaces_them_in_the_kept_compile() {
    let dir = project("declaration-across", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    // Two declarations renamed and the call that uses them, in one change.
    let renamed = mended.replace("twice", "double").replace("other", "seven");

    replace(&mut s, &uri, 3, &renamed);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the declarations were replaced in place: {:?}",
        s.compile_work().fallbacks
    );

    // Two declarations deleted with the call to them: no name is left to look up.
    let removed = "#import \"Basic\";\nmain :: () {\n    print(\"%\\n\", 1);\n}\n";

    replace(&mut s, &uri, 4, removed);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(s.compile_counts().0, compiled);
}

const SHAPES: &str = "#import \"Basic\";\n\
    Point :: struct { x: s64; y: s64; }\n\
    Kind :: enum { A; B; }\n\
    sum :: (p: Point) -> s64 { return p.x + p.y; }\n\
    main :: () {\n    p: Point;\n    print(\"%\\n\", sum(p));\n}\n";

#[test]
fn a_changed_struct_or_enum_is_replaced_and_what_used_it_is_checked_again() {
    let dir = project("declaration-type-edit", &[("main.jai", SHAPES)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let first = SHAPES.replace("x: s64; y: s64;", "x: s64; y: s64; z: s64;");

    replace(&mut s, &uri, 2, &first);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let gained = first.replace("z: s64;", "z: s64; w: s64;");

    replace(&mut s, &uri, 3, &gained);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "the struct was replaced in place: {:?}",
        s.compile_work().fallbacks
    );

    // A member the user reads goes: the body that reads it says so.
    let lost = gained.replace("x: s64; y: s64;", "y: s64;");

    replace(&mut s, &uri, 4, &lost);
    assert!(
        !check_errors(&s, &uri).is_empty(),
        "sum reads the member that went"
    );
    replace(&mut s, &uri, 5, &gained);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let enum_edit = gained.replace("A; B;", "A; B; C;");

    replace(&mut s, &uri, 6, &enum_edit);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
}

const RAN: &str = "#import \"Basic\";\n\
    helper :: () -> s64 { return 1; }\n\
    VALUE :: #run helper();\n\
    main :: () {\n    print(\"%\\n\", VALUE);\n}\n";

#[test]
fn a_procedure_compile_time_code_ran_is_not_replaced_in_the_kept_compile() {
    use jai_language_server::DeclarationFallback;

    let dir = project("declaration-ran", &[("main.jai", RAN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    replace(&mut s, &uri, 2, &RAN.replace("return 1;", "return 3;"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let replaced = s.compile_work().declarations;
    // The procedure the run called, with another declaration pasted beside it.
    let edited = RAN.replace(
        "helper :: () -> s64 { return 1; }\n",
        "helper :: () -> s64 { return 5; }\nextra :: () -> s64 { return 2; }\n",
    );

    replace(&mut s, &uri, 3, &edited);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert!(
        s.compile_counts().0 > compiled,
        "the program was checked again"
    );
    assert_eq!(s.compile_work().declarations, replaced);
    assert!(
        s.compile_work()
            .fallbacks
            .count(DeclarationFallback::RanAtCompileTime)
            > 0,
        "{:?}",
        s.compile_work().fallbacks
    );
}

#[test]
fn a_declaration_pasted_after_compile_time_code_failed_checks_the_program_again() {
    use jai_language_server::DeclarationFallback;

    let failing = "#import \"Basic\";\n\
        crash :: () -> s64 { assert(false, \"stop\"); return 1; }\n\
        VALUE :: #run crash();\n\
        main :: () {\n    print(\"%\\n\", VALUE);\n}\n";
    let dir = project("declaration-ran-failed", &[("main.jai", failing)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    let _ = check_errors(&s, &uri);

    replace(&mut s, &uri, 2, &failing.replace("return 1;", "return 2;"));
    let _ = check_errors(&s, &uri);

    let compiled = s.compile_counts().0;
    let pasted = format!("{failing}pasted :: () -> s64 {{ return 1; }}\n");

    replace(&mut s, &uri, 3, &pasted);
    let _ = check_errors(&s, &uri);

    assert!(s.compile_counts().0 > compiled);
    assert_eq!(s.compile_work().declarations, 0);
    assert!(
        s.compile_work()
            .fallbacks
            .count(DeclarationFallback::CompileTimeCodeFailed)
            > 0,
        "{:?}",
        s.compile_work().fallbacks
    );
}

#[test]
fn procedures_pasted_into_a_program_with_every_kind_of_declaration_are_added_in_place() {
    // Written with `\n`, as the repository holds it: the edits below are spelled that way.
    let text = include_str!("../../../../tests/lsp/declarations/main.jai").replace("\r\n", "\n");
    let text = text.as_str();
    let dir = project("declaration-kinds", &[("main.jai", text)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    replace(&mut s, &uri, 2, &text.replace("n * 2", "n * 3"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let pasted = text.replace("n * 2", "n * 3").replace(
        "twice :: (n: int) -> int {\n    return n * 3;\n}\n",
        "twice :: (n: int) -> int {\n    return n * 3;\n}\nthrice :: (n: int) -> int { return twice(n) + n; }\n",
    );

    replace(&mut s, &uri, 3, &pasted);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert!(pasted.contains("thrice"), "the declaration was pasted");
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert!(s.compile_work().declarations > 0);
}

#[test]
fn a_declaration_with_the_name_of_another_checks_the_program_again() {
    let dir = project("declaration-clash", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let line = "twice :: (a: s64) -> s64 { return a * 3; }\n";
    // A second `twice` the first cannot be told apart from: the error is at the second and
    // names the first.
    let clash = mended.replace(line, &format!("{line}{line}"));

    replace(&mut s, &uri, 3, &clash);
    assert!(
        !check_errors(&s, &uri).is_empty(),
        "two identical overloads"
    );

    // The first one takes another parameter type: the clash, reported at the second, is gone.
    let apart = clash.replacen("(a: s64) -> s64", "(a: s32) -> s64", 1);

    replace(&mut s, &uri, 4, &apart);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // Which of the two is the first is the text's order, which an edit in place does not keep:
    // the program is checked again, and the work says why.
    assert!(s.compile_counts().0 > compiled);
    assert!(
        s.compile_work()
            .fallbacks
            .count(jai_language_server::DeclarationFallback::Duplicate)
            > 0,
        "{:?}",
        s.compile_work().fallbacks
    );
}

#[test]
fn an_error_elsewhere_is_not_a_failed_compile_time_run() {
    use jai_language_server::DeclarationFallback;

    // The import is not there: the compile has errors, and no compile-time code failed.
    let text = format!("#import \"Missing_Module_For_Test\";\n{MAIN}");
    let dir = project("declaration-error-elsewhere", &[("main.jai", &text)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    let _ = check_errors(&s, &uri);
    // The first edit may still compile the program the file belongs to.
    let mended = text.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    let _ = check_errors(&s, &uri);

    let compiled = s.compile_counts().0;
    let pasted = format!("{mended}thrice :: (a: s64) -> s64 {{ return a * 3; }}\n");

    replace(&mut s, &uri, 3, &pasted);
    let _ = check_errors(&s, &uri);

    assert_eq!(
        s.compile_work()
            .fallbacks
            .count(DeclarationFallback::CompileTimeCodeFailed),
        0,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(s.compile_counts().0, compiled);
}

#[test]
fn a_pasted_declaration_taken_out_again_is_dropped_and_pasted_again_in_place() {
    let dir = project("declaration-undo", &[("main.jai", MAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let mended = MAIN.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let line = "other :: () -> s64 { return 7; }\n";
    let pasted = mended.replace(
        line,
        &format!("{line}extra :: (a: s64) -> s64 {{ return a + 1; }}\n"),
    );

    for round in 0..3 {
        replace(&mut s, &uri, 3 + 2 * round, &pasted);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
        replace(&mut s, &uri, 4 + 2 * round, &mended);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    }

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(s.compile_work().fallbacks.total(), 0);
}

#[test]
fn a_declaration_deleted_and_typed_back_is_replaced_in_place() {
    let text = include_str!("../../../../tests/lsp/declarations/main.jai")
        .replace("n * 2", "n * 3")
        .replace(
            "describe_color :: ",
            "spare :: (n: int) -> int {\n    return n + 1;\n}\n\ndescribe_color :: ",
        );
    let dir = project("declaration-undo-delete", &[("main.jai", &text)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    replace(&mut s, &uri, 2, &text.replace("n * 3", "n * 4"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    replace(&mut s, &uri, 3, &text);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let start = text.find("spare :: ").unwrap();
    let end = text.find("describe_color :: ").unwrap();
    // Nothing calls it.
    let deleted = format!("{}{}", &text[..start], &text[end..]);

    for round in 0..3 {
        replace(&mut s, &uri, 4 + 2 * round, &deleted);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
        replace(&mut s, &uri, 5 + 2 * round, &text);
        assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    }

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(s.compile_work().fallbacks.total(), 0);
}

const CHAIN: &str = "#import \"Basic\";\n\
    leaf :: () -> s64 { return 7; }\n\
    middle :: () -> s64 { return leaf() + 1; }\n\
    other :: () -> s64 { return 3; }\n\
    main :: () {\n    print(\"%\\n\", other());\n}\n";

#[test]
fn a_declaration_taken_out_with_the_only_declaration_that_used_it_is_dropped_in_place() {
    let dir = project("declaration-removed-chain", &[("main.jai", CHAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    replace(&mut s, &uri, 2, &CHAIN.replace("return 7", "return 8"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    // `middle` called `leaf`; both go.
    let without = CHAIN
        .replace("leaf :: () -> s64 { return 7; }\n", "")
        .replace("middle :: () -> s64 { return leaf() + 1; }\n", "");

    replace(&mut s, &uri, 3, &without);
    assert_eq!(
        check_errors(&s, &uri),
        fresh_errors("declaration-removed-chain-fresh", &without)
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}

#[test]
fn a_declaration_taken_out_that_a_body_uses_is_reported_where_it_is_used_as_in_a_fresh_session() {
    let dir = project("declaration-removed-reported", &[("main.jai", CHAIN)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    replace(&mut s, &uri, 2, &CHAIN.replace("return 7", "return 8"));
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    // `middle` still calls it.
    let without = CHAIN.replace("leaf :: () -> s64 { return 7; }\n", "");

    replace(&mut s, &uri, 3, &without);

    let found = check_errors(&s, &uri);

    assert_eq!(
        found,
        fresh_errors("declaration-removed-reported-fresh", &without)
    );
    assert!(found.iter().any(|m| m.contains("leaf")), "{found:?}");
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}

#[test]
fn the_help_of_an_unknown_name_follows_the_names_declared_since() {
    let typo = MAIN.replace("twice(21)", "tweice(21)");
    let dir = project("declaration-help", &[("main.jai", &typo)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert!(check_errors(&s, &uri).iter().any(|e| e.contains("tweice")));
    // The first edit may still compile the program the file belongs to.
    let mended = typo.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert!(check_errors(&s, &uri).iter().any(|e| e.contains("`twice`")));

    let compiled = s.compile_counts().0;
    // A name nearer to the typo than `twice` is.
    let pasted = format!("{mended}tweice_ :: (a: s64) -> s64 {{ return a; }}\n");

    replace(&mut s, &uri, 3, &pasted);

    let (fresh, fresh_uri, _) = {
        let other = project("declaration-help-fresh", &[("main.jai", &pasted)]);

        open_file(&other, "main.jai")
    };

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(check_errors(&s, &uri), check_errors(&fresh, &fresh_uri));
    assert!(
        check_errors(&s, &uri)
            .iter()
            .any(|e| e.contains("`tweice_`"))
    );
}

const GAME_MAIN: &str = "#import \"Basic\";\n\
    #import,dir \"../modules/Shapes\";\n\
    #load \"extras.jai\";\n\
    main :: () {\n    shape: Shape;\n    print(\"%\\n\", area(shape) + bonus() + other());\n}\n";

const SHAPE_TYPES: &str = "Shape :: struct {\n    width: float;\n    solid: bool;\n}\n\
    unit :: () -> float { return 1.0; }\n\
    other :: () -> float { return 2.0; }\n";

const SHAPE_AREA: &str = "area :: (shape: Shape) -> float {\n    return shape.width * unit();\n}\n";
const EXTRAS: &str = "bonus :: () -> float { return 1.0; }\n";

/// The files of the program of `GAME_MAIN` with the given texts for the two that are edited.
fn game(types: &str, extras: &str) -> Vec<(&'static str, String)> {
    vec![
        ("game/main.jai", GAME_MAIN.to_string()),
        ("game/extras.jai", extras.to_string()),
        (
            "modules/Shapes/module.jai",
            "#load \"types.jai\";\n#load \"area.jai\";\n".to_string(),
        ),
        ("modules/Shapes/types.jai", types.to_string()),
        ("modules/Shapes/area.jai", SHAPE_AREA.to_string()),
    ]
}

/// The errors of the main file in a session opened on `files`.
fn game_errors(name: &str, files: &[(&str, String)]) -> Vec<String> {
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let dir = project(name, &files);
    let (s, uri, _) = open_file(&dir, "game/main.jai");

    check_errors(&s, &uri)
}

/// Edits `edited` (a file of `game`) with each of `texts` in turn, the main file and that file
/// open, and checks that every answer is a fresh session's and no program was compiled again.
fn edits_to_a_file_of_the_game(name: &str, edited: &str, texts: &[String]) {
    let (types, extras) = (SHAPE_TYPES.to_string(), EXTRAS.to_string());
    let files = game(&types, &extras);
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let dir = project(name, &refs);
    let mut s = test_support::lsp::workspace_session(&dir);
    let (main_uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "game/main.jai");
    let (uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, edited);

    assert_eq!(check_errors(&s, &main_uri), Vec::<String>::new());

    // The first edit may still compile the program the files belong to.
    replace(&mut s, &uri, 2, &texts[0]);
    let _ = check_errors(&s, &main_uri);

    let compiled = s.compile_counts().0;

    for (n, text) in texts.iter().enumerate().skip(1) {
        replace(&mut s, &uri, 3 + n as i32, text);

        let (types, extras) = if edited.ends_with("types.jai") {
            (text.as_str(), EXTRAS)
        } else {
            (SHAPE_TYPES, text.as_str())
        };

        assert_eq!(
            check_errors(&s, &main_uri),
            game_errors(&format!("{name}-fresh"), &game(types, extras)),
            "edit {n}"
        );
    }

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    // The edits to a body are replaced as bodies, the others as declarations.
    assert_eq!(
        s.compile_work().bodies + s.compile_work().declarations,
        texts.len(),
        "{:?}",
        s.compile_work().fallbacks
    );
    assert!(s.compile_work().declarations > 0);
}

#[test]
fn declarations_of_a_module_file_are_replaced_in_the_kept_compile() {
    let head = SHAPE_TYPES.split("other ::").next().unwrap();
    // A header and body the users still match, then a header they match differently.
    let texts: Vec<String> = [
        ("float", "3.0"),
        ("float", "4.0"),
        ("float64", "4.0"),
        ("float", "4.0"),
    ]
    .iter()
    .map(|(returns, value)| format!("{head}other :: () -> {returns} {{ return {value}; }}\n"))
    .collect();

    edits_to_a_file_of_the_game("declaration-module", "modules/Shapes/types.jai", &texts);
}

#[test]
fn declarations_of_a_loaded_file_are_replaced_in_the_kept_compile() {
    let texts: Vec<String> = [
        "bonus :: () -> float { return 2.0; }\n",
        "bonus :: () -> float64 { return 2.0; }\n",
        "bonus :: (x: float) -> float { return x; }\n",
        "bonus :: () -> float { return 1.0; }\n",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();

    edits_to_a_file_of_the_game("declaration-loaded", "game/extras.jai", &texts);
}

/// The errors of `file` in a session opened on `files`.
fn game_errors_of(name: &str, files: &[(&str, String)], file: &str) -> Vec<String> {
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let dir = project(name, &files);
    let (s, uri, _) = open_file(&dir, file);

    check_errors(&s, &uri)
}

#[test]
fn declaration_edits_alternating_between_two_files_stay_in_the_kept_compile() {
    let main = |helper: &str, call: &str| {
        format!(
            "#import \"Basic\";\n#import,dir \"../modules/Shapes\";\n#load \"extras.jai\";\n\
             {helper}\
             main :: () {{\n    shape: Shape;\n    print(\"%\\n\", area(shape) + {call} + other());\n}}\n"
        )
    };
    let extras = |returns: &str, value: &str| {
        format!(
            "bonus :: () -> {returns} {{ return {value}; }}\nmore :: () -> float {{ return 3.0; }}\n"
        )
    };
    let twice = |by: &str| format!("twice :: (x: float) -> float {{ return x * {by}; }}\n");
    // Each step changes one file: the main file on the even steps, the loaded file on the odd.
    let steps = [
        (main("", "bonus()"), extras("float", "1.0")),
        (main("", "bonus()"), extras("float", "2.0")),
        (
            main(&twice("2.0"), "twice(bonus())"),
            extras("float", "2.0"),
        ),
        (
            main(&twice("2.0"), "twice(bonus())"),
            extras("float", "3.0"),
        ),
        (
            main(&twice("3.0"), "twice(bonus())"),
            extras("float", "3.0"),
        ),
        (
            main(&twice("3.0"), "twice(bonus())"),
            extras("float64", "3.0"),
        ),
        (
            main(&twice("3.0"), "twice(bonus()) + more()"),
            extras("float64", "3.0"),
        ),
        (
            main(&twice("3.0"), "twice(bonus()) + more()"),
            extras("float", "3.0"),
        ),
    ];
    let files = game_pair(&steps[0].0, &steps[0].1);
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let dir = project("declaration-alternate", &refs);
    let mut s = test_support::lsp::workspace_session(&dir);
    let (main_uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "game/main.jai");
    let (extras_uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "game/extras.jai");

    assert_eq!(check_errors(&s, &main_uri), Vec::<String>::new());

    // The first edit may still compile the program the files belong to.
    replace(&mut s, &extras_uri, 2, &steps[1].1);
    let _ = check_errors(&s, &main_uri);

    let compiled = s.compile_counts().0;
    let mut versions = (1, 2);

    for (n, (main_text, extras_text)) in steps.iter().enumerate().skip(2) {
        if n % 2 == 0 {
            versions.0 += 1;
            replace(&mut s, &main_uri, versions.0, main_text);
        } else {
            versions.1 += 1;
            replace(&mut s, &extras_uri, versions.1, extras_text);
        }

        let files = game_pair(main_text, extras_text);

        assert_eq!(
            check_errors(&s, &main_uri),
            game_errors_of(
                &format!("declaration-alternate-main-{n}"),
                &files,
                "game/main.jai"
            ),
            "edit {n}"
        );
        assert_eq!(
            check_errors(&s, &extras_uri),
            game_errors_of(
                &format!("declaration-alternate-extras-{n}"),
                &files,
                "game/extras.jai"
            ),
            "edit {n} in the loaded file"
        );
    }

    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(
        s.compile_work().fallbacks.total(),
        0,
        "{:?}",
        s.compile_work().fallbacks
    );
}

/// The main file of the game and its loaded file with the given texts.
fn game_pair(main: &str, extras: &str) -> Vec<(&'static str, String)> {
    let mut files = game(SHAPE_TYPES, extras);

    files[0].1 = main.to_string();
    files
}

#[test]
fn an_edit_to_a_file_the_program_no_longer_loads_leaves_the_kept_compile_alone() {
    let main = "#import \"Basic\";\n#load \"extra.jai\";\nmain :: () {\n    print(\"%\\n\", bonus());\n}\n";
    let extra = "bonus :: () -> s64 { return 1; }\n";
    let dir = project("unloaded-edit", &[("main.jai", main), ("extra.jai", extra)]);
    let mut s = test_support::lsp::workspace_session(&dir);
    let (main_uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "main.jai");
    let (extra_uri, _) = test_support::lsp::open_from_disk(&mut s, &dir, "extra.jai");

    assert_eq!(check_errors(&s, &main_uri), Vec::<String>::new());

    // The load is gone: the program no longer reads `extra.jai`.
    let broken = main.replace("#load \"extra.jai\";\n", "");

    replace(&mut s, &main_uri, 2, &broken);
    let _ = check_errors(&s, &main_uri);

    let compiled = s.compile_counts().0;
    let changed = extra.replace("return 1", "return 2");

    replace(&mut s, &extra_uri, 2, &changed);

    let fresh = game_errors_of(
        "unloaded-edit-fresh",
        &[("main.jai", broken.clone()), ("extra.jai", changed.clone())],
        "main.jai",
    );

    // The folders differ in the notes that say where a file was looked for.
    let first_lines = |errors: Vec<String>| -> Vec<String> {
        errors
            .into_iter()
            .map(|e| e.lines().next().unwrap_or_default().to_string())
            .collect()
    };

    assert_eq!(first_lines(check_errors(&s, &main_uri)), first_lines(fresh));
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}

/// A library's compile-time constants that the finished compile refused to run again (the edit
/// checked a body that reads one) are not a failed run of the program: later edits still go in
/// place.
#[test]
fn a_library_run_the_finished_compile_refused_does_not_stop_declaration_edits() {
    use jai_language_server::DeclarationFallback;

    let text = "#import \"Basic\";\n\
        #import \"Extensions/Digest\";\n\
        twice :: (a: s64) -> s64 { return a * 2; }\n\
        main :: () {\n    print(\"%\\n\", to_hex(digest(.SHA256, \"abc\")));\n    print(\"%\\n\", twice(2));\n}\n";
    let dir = project("declaration-library-run", &[("main.jai", text)]);
    let (mut s, uri, _) = open_file(&dir, "main.jai");

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    // The first edit may still compile the program the file belongs to.
    let mended = text.replace("a * 2", "a * 3");

    replace(&mut s, &uri, 2, &mended);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    let compiled = s.compile_counts().0;
    let pasted = format!("{mended}thrice :: (a: s64) -> s64 {{ return a * 3; }}\n");

    replace(&mut s, &uri, 3, &pasted);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    let again = format!("{mended}thrice :: (a: s64) -> s64 {{ return a * 4; }}\n");

    replace(&mut s, &uri, 4, &again);
    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());

    assert_eq!(
        s.compile_work()
            .fallbacks
            .count(DeclarationFallback::CompileTimeCodeFailed),
        0,
        "{:?}",
        s.compile_work().fallbacks
    );
    assert_eq!(
        s.compile_counts().0,
        compiled,
        "{:?}",
        s.compile_work().fallbacks
    );
}
