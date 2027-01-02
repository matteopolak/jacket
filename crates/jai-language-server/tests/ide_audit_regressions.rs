//! Independent qualified/reexport/context cases with exact UTF16 definition locations.
use jai_language_server::{Environment, Limits, Position, Session};
use test_support::lsp::server::{Change, Diagnostic, Doc, Expect, Expect::*, Server, Setup};
use test_support::lsp::{at, file_uri, position, repo_path, virtual_environment};

const VALUES: &str = "amount :: 23;\nstate: int;\nNumber :: int;\n#scope_file\nsecret :: 99;\n";
const FACADE: &str = "using,only(amount,state,Number) Values :: #import \"Values\";\n";
const MAIN: &str = "Facade :: #import \"Facade\";\nAlias :: Facade;\n#add_context marker: int;\nmain :: () {\n    note := \"🦊\"; first := Alias.amount;\n    Alias.state = first;\n    number: Alias.Number;\n    context.marker = number;\n    number = context.marker;\n}\n";

const MAIN_PATH: &str = "/ide-audit/main.jai";

fn audit_environment() -> Environment {
    virtual_environment(
        &[
            ("/ide-audit/modules/Values/module.jai", VALUES),
            ("/ide-audit/modules/Facade/module.jai", FACADE),
            (
                "/ide-audit/modules/Overloads/module.jai",
                "choose :: (x:int)->int {return x;}\nchoose :: (x:float)->float {return x;}\n",
            ),
            ("/ide-audit/prelude/module.jai", ""),
            (
                "/ide-audit/modules/Configured/module.jai",
                "#module_parameters (LIMIT: s64 = 5);\nvalue :: LIMIT;\n",
            ),
        ],
        &["/ide-audit/modules"],
        Some("/ide-audit/prelude/module.jai"),
    )
}

/// A server over the audit's modules with `text` open as its main file.
fn audit(text: &str) -> (Server, Doc) {
    let mut server = Setup::environment(audit_environment()).start();
    let main = server.open(MAIN_PATH, text);

    (server, main)
}

/// A server against the stdlib with `text` open as its main file.
fn stdlib(text: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().start();
    let main = server.open(MAIN_PATH, text);

    (server, main)
}

fn errors(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|d| d.severity == 1)
        .collect()
}

/// A hover that describes what the compiler knows, not what the source says.
fn semantic() -> [Expect<'static>; 1] {
    [Lacks("Source syntax declaration")]
}

fn check(server: &mut Server, doc: &Doc) {
    for (usage, definition) in [
        ("amount;", "amount ::"),
        ("state =", "state:"),
        ("Number;", "Number ::"),
    ] {
        server.hover(doc, usage).check(&semantic());
        let targets = server.definition(doc, usage);

        assert_eq!(targets.len(), 1, "{usage}: {targets:?}");
        assert_eq!(
            targets[0].uri,
            "file:///ide-audit/modules/Values/module.jai"
        );
        assert_eq!(targets[0].range.start, at(VALUES, definition));
    }

    for usage in ["marker =", "marker;"] {
        let targets = server.definition(doc, usage);

        assert_eq!(targets.len(), 1, "{usage}: {targets:?}");
        assert_eq!(targets[0].uri, doc.uri());
        assert_eq!(targets[0].range.start, doc.position("marker: int"));
        server.hover(doc, usage).check(&semantic());
    }
}

#[test]
fn qualified_reexports_and_context_keep_exact_locations_after_utf16_edits() {
    let (mut server, mut main) = audit(MAIN);

    assert_eq!(errors(server.diagnostics(&main)), []);
    check(&mut server, &main);
    server.change(
        &mut main,
        &[Change {
            marked: "|first :=",
            new: "extra := \"🎯\"; ",
        }],
    );
    assert_eq!(
        main.text(),
        MAIN.replace("first :=", "extra := \"🎯\"; first :=")
    );
    check(&mut server, &main);
    server.replace(&mut main, MAIN);
    check(&mut server, &main);
}

#[test]
fn nested_initializer_targets_and_contextual_enums_keep_exact_field_definitions() {
    const SOURCE: &str = "Record :: struct { kind: enum { FIRST; SECOND; } detail: struct { count:int; } }\nmain :: () { value:=Record.{kind=.SECOND, detail.count=13}; observed:=value.detail.count; }\n";
    let (mut server, main) = audit(SOURCE);

    assert_eq!(errors(server.diagnostics(&main)), []);

    for (usage, declaration) in [
        ("SECOND,", "SECOND;"),
        ("detail.count=", "detail: struct"),
        ("count=13", "count:int"),
    ] {
        server.hover(&main, usage).check(&semantic());
        let definitions = server.definition(&main, usage);

        assert_eq!(definitions.len(), 1, "{usage}: {definitions:?}");
        assert_eq!(definitions[0].uri, main.uri());
        assert_eq!(
            definitions[0].range.start,
            main.position(declaration),
            "{usage}"
        );
    }
}

#[test]
fn builtin_type_uses_hover_without_fabricated_source_definitions() {
    let (mut server, main) = audit("value: int;\nmain :: () { other: s32; }\n");

    for name in ["int;", "s32;"] {
        server.hover(&main, name).check(&semantic());
        assert_eq!(server.definition(&main, name), [], "{name}");
    }
}

#[test]
fn static_reexport_filter_names_navigate_to_visible_original_declarations() {
    let (mut server, _) = audit(MAIN);
    let facade = server.open("/ide-audit/modules/Facade/module.jai", FACADE);

    for (usage, declaration) in [
        ("amount,state", "amount ::"),
        ("state,Number", "state:"),
        ("Number)", "Number ::"),
    ] {
        server.hover(&facade, usage).check(&semantic());
        let targets = server.definition(&facade, usage);

        assert_eq!(targets.len(), 1, "{usage}: {targets:?}");
        assert_eq!(
            targets[0].uri,
            "file:///ide-audit/modules/Values/module.jai"
        );
        assert_eq!(targets[0].range.start, at(VALUES, declaration));
    }
}

#[test]
fn selector_metadata_retains_overloads_and_does_not_expose_private_or_absent_names() {
    let text = "using,only(choose) M :: #import \"Overloads\";\nmain :: () {value:=choose(1);}\n";
    let (mut server, mut main) = audit(text);

    server.hover(&main, "choose)");
    let targets = server.definition(&main, "choose)");

    assert_eq!(targets.len(), 2, "{targets:?}");
    assert!(targets.iter().all(
        |t| t.uri == "file:///ide-audit/modules/Overloads/module.jai"
            && t.range.start.character == 0
    ));
    assert_eq!(
        targets
            .iter()
            .map(|t| t.range.start.line)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    server.replace(
        &mut main,
        "using,only(secret,absent) M :: #import \"Values\";\nmain :: () {}\n",
    );

    // A name the module does not export is an error, and leads nowhere.
    let errors = errors(server.diagnostics(&main));

    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].message.contains("`secret`"), "{errors:?}");

    for name in ["secret,", "absent)"] {
        assert_eq!(server.definition(&main, name), [], "{name}");
    }
}

#[test]
fn static_aggregate_filters_use_actual_field_identity() {
    let text = "R :: struct {field:int;}\nmain :: () {r:R; using,only(field) r; field=3;}\n";
    let (mut server, main) = audit(text);
    let targets = server.definition(&main, "field)");

    assert_eq!(targets.len(), 1, "{targets:?}");
    assert_eq!(targets[0].uri, main.uri());
    assert_eq!(targets[0].range.start, main.position("field:int"));
    server.hover(&main, "field)");
}

#[test]
fn aggregate_using_targets_keep_the_original_local_and_global_type_and_identity() {
    let text = "R :: struct {field:int;}\nglobal:R;\nmain :: () {local:R; using,only(field) local; using,except(absent) global;}\n";
    let (mut server, main) = audit(text);

    for (usage, decl) in [("local;", "local:R"), ("global;", "global:R")] {
        server
            .hover(&main, usage)
            .check(&[Lacks("Source syntax declaration"), Has("R")]);
        let targets = server.definition(&main, usage);

        assert_eq!(targets.len(), 1, "{usage}: {targets:?}");
        assert_eq!(targets[0].uri, main.uri());
        assert_eq!(targets[0].range.start, main.position(decl));
    }
}

#[test]
fn named_module_arguments_navigate_to_real_parameter_declarations_on_cached_instances() {
    let text = "First :: #import \"Configured\"(LIMIT=12);\nAgain :: #import \"Configured\"(LIMIT=12);\nOther :: #import \"Configured\"(LIMIT=9);\nmain :: () {}\n";
    let (mut server, main) = audit(text);

    assert_eq!(errors(server.diagnostics(&main)), []);

    for line in 0..3 {
        let source_line = text.lines().nth(line as usize).unwrap();
        let p = Position {
            line,
            character: source_line.find("LIMIT=").unwrap() as u32,
        };

        server.hover(&main, p).check(&[Has("s64")]);
        let targets = server.definition(&main, p);

        assert_eq!(targets.len(), 1, "{targets:?}");
        assert_eq!(
            targets[0].uri,
            "file:///ide-audit/modules/Configured/module.jai"
        );
        assert_eq!(
            targets[0].range.start,
            at("#module_parameters (LIMIT: s64 = 5);", "LIMIT:")
        );
    }
}

#[test]
fn invalid_module_argument_labels_keep_failed_context_without_fabricated_targets() {
    let uri = file_uri("/ide-audit/main.jai");
    let text = "Bad :: #import \"Configured\"(ABSENT=12);\nmain :: () {value:=Bad.value;}\n";
    let mut s = Session::new(Limits::default(), audit_environment());

    s.open(uri.clone(), 1, text.into()).unwrap();
    // The binding diagnostic may be attached to the module parameter header,
    // rather than this caller file. Empty local diagnostics cannot imply success.
    let coverage = s
        .semantic_coverage(&uri)
        .unwrap()
        .expect("analysis context");

    assert!(
        coverage.program_errors > 0 && !coverage.program_complete,
        "{coverage:?}"
    );
    assert_eq!(
        s.definition(&uri, at(text, "ABSENT=")).unwrap(),
        [] as [jai_language_server::Location; 0]
    );
}

#[test]
fn malformed_c_variadic_call_diagnoses_and_valid_edit_restores_navigation() {
    let bad = "broken :: (items: ..int, tail:int) #c_call {}\nmain :: () {broken(1,tail=2);}\n";
    let (mut server, mut main) = audit(bad);
    let diagnostics = server.diagnostics(&main);

    assert!(
        diagnostics.iter().any(|d| d.severity == 1
            && d.message.contains("variadic")
            && d.message.contains("last")),
        "{diagnostics:?}"
    );
    // Querying either a valid binding or the failed call must never panic.
    let _ = server.try_hover(&main, "broken(1");
    let _ = server.definition(&main, "broken(1");
    let good = "sum :: (items: ..int, tail:int=4) -> int {value:=tail; for items value+=it; return value;}\nmain :: () {value:=sum(1,tail=2);}\n";

    server.replace(&mut main, good);
    assert_eq!(errors(server.diagnostics(&main)), []);
    let targets = server.definition(&main, "sum(1");

    assert_eq!(targets.len(), 1, "{targets:?}");
    assert_eq!(targets[0].range.start, main.position("sum ::"));
    server.hover(&main, "sum(1");
}

#[test]
fn configured_bootstrap_type_uses_keep_semantic_hovers() {
    let (mut server, main) = stdlib("value: int;\nmain :: () { other: s32; }\n");

    assert_eq!(errors(server.diagnostics(&main)), []);

    for name in ["int;", "s32;"] {
        server.hover(&main, name).check(&semantic());
    }
}

#[test]
fn production_basic_temp_and_exit_remain_typed_and_navigate() {
    let text = "using #import \"Basic\";\nBasic :: #import \"Basic\";\nmain :: () { allocator := Basic.temp; exit(1); }\n";
    let (mut server, main) = stdlib(text);

    assert_eq!(errors(server.diagnostics(&main)), []);

    for (name, expected) in [("temp;", "Allocator"), ("exit(1)", "s32")] {
        server.hover(&main, name).check(&[Has(expected)]);
        let targets = server.definition(&main, name);

        assert!(!targets.is_empty(), "{name}");
        assert!(
            targets
                .iter()
                .all(|t| t.uri.starts_with("file://") && t.uri.contains("/stdlib/")),
            "{name}: {targets:?}"
        );
    }
}

#[test]
fn open_project_modules_do_not_erase_root_type_facts() {
    let root = repo_path("tests/lsp/audit/values");
    let (mut server, main) = Setup::stdlib().workspace_at(&root).open_disk("main.jai");
    let text = main.text().to_owned();

    server.open_disk("modules/Probe/module.jai");
    assert_eq!(errors(server.diagnostics(&main)), []);

    for token in jaic::lexer::lex(jaic::source::FileId(0), &text).unwrap() {
        if matches!(
            token.tok,
            jaic::lexer::Tok::Ident(_) | jaic::lexer::Tok::Directive(_)
        ) {
            let p = position(&text, token.span.start as usize);
            let hover = server.try_hover(&main, p);

            if matches!(token.tok,jaic::lexer::Tok::Ident(name) if name.as_str()=="int") {
                assert!(
                    hover.is_some_and(|h| !h.text.contains("Source syntax declaration")),
                    "first request at {p:?}"
                );
            }

            let _ = server.definition(&main, p);
        }
    }

    for name in ["int;", "context.audit_marker ="] {
        server.hover(&main, name).check(&semantic());
    }
}

#[test]
fn an_open_unloaded_source_file_has_semantic_facts_in_its_own_file_context() {
    let root = repo_path("tests/lsp/audit/orphans");
    let mut server = Setup::stdlib().workspace_at(&root).start();

    server.open_disk("main.jai");
    let extras = server.open_disk("extras.jai");

    assert_eq!(errors(server.diagnostics(&extras)), []);

    for (name, decl) in [
        ("Value.{", "Value ::"),
        ("number +", "number:"),
        ("hidden;", "hidden ::"),
    ] {
        server.hover(&extras, name).check(&semantic());
        let targets = server.definition(&extras, name);

        assert_eq!(targets.len(), 1, "{name}: {targets:?}");
        assert_eq!(targets[0].range.start, extras.position(decl));
        assert_eq!(targets[0].uri, extras.uri());
    }
}
