//! Cases the typing-session checker found (`tools/lsp/compare.py`), reduced by hand: answers
//! while someone types must not depend on which requests came before, on a half-typed neighbour,
//! or on a lexical edit that has since been completed.

use jai_language_server::{Position, Range, SemanticTokenKind};
use test_support::lsp::position;
use test_support::lsp::server::{
    Change, Doc, Edit, Expect::*, Server, Setup, Token, edited_like_fresh,
};

#[allow(
    dead_code,
    reason = "each includer uses only some helpers of the shared file"
)]
use crate::typing_files;

fn setup() -> Setup {
    let stdlib = test_support::repo::stdlib().canonicalize().unwrap();

    Setup::environment(typing_files::native_environment(stdlib))
}

fn open(text: &str) -> (Server, Doc) {
    setup().open(text)
}

/// A place by line and column, for what a document holds more than once.
fn at(line: u32, character: u32) -> Position {
    Position {
        line,
        character,
    }
}

/// Insert `typed` at byte `at` of the document as an editor would: one character per change.
fn type_in(server: &mut Server, doc: &mut Doc, at: usize, typed: &str) {
    for (offset, c) in typed.char_indices() {
        let start = position(doc.text(), at + offset);

        server.apply(
            doc,
            &[Edit {
                range: Range {
                    start,
                    end: start,
                },
                text: c.to_string(),
            }],
        );
        // Requests between keystrokes, as an editor makes them.
        let _ = server.diagnostics(doc);
        let _ = server.semantic_tokens(doc);
    }
}

fn token_at(server: &mut Server, doc: &Doc, line: u32, character: u32) -> Option<Token> {
    server
        .semantic_tokens(doc)
        .into_iter()
        .find(|t| t.position == at(line, character))
}

fn kind_at(server: &mut Server, doc: &Doc, line: u32, character: u32) -> Option<SemanticTokenKind> {
    token_at(server, doc, line, character).map(|t| t.kind)
}

fn messages(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .map(|d| format!("{:?} {}", d.range, d.message))
        .collect()
}

/// [`messages`] of a server that opened `text`.
fn fresh_messages(text: &str) -> Vec<String> {
    let (mut server, doc) = open(text);

    messages(&mut server, &doc)
}

fn on_big_stack(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(1 << 29)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_string_closed_after_typing_leaves_no_lexical_damage() {
    on_big_stack(|| {
        let text = "main :: () {\n    \n}\n";
        let (mut server, mut main) = open(text);
        let at = text.find("    \n").unwrap() + 4;

        type_in(&mut server, &mut main, at, "x := \"abc");
        let close = at + "x := \"abc".len();

        type_in(&mut server, &mut main, close, "\";");

        let found = messages(&mut server, &main);

        assert_eq!(found, fresh_messages(main.text()), "{}", main.text());
        assert!(
            !found.iter().any(|m| m.contains("Incomplete lexical edit")),
            "{found:?}"
        );
    });
}

#[test]
fn an_unfinished_cast_at_the_end_is_reported_once() {
    on_big_stack(|| {
        let all = fresh_messages("x := cast(\n {\n __t");
        let mut unique = all.clone();

        unique.sort();
        unique.dedup();
        assert!(!all.is_empty(), "the cast is unfinished");
        assert_eq!(all.len(), unique.len(), "{all:#?}");
    });
}

#[test]
fn a_callee_has_the_same_color_whether_or_not_completion_ran() {
    on_big_stack(|| {
        let text = "#import \"Basic\";\nmain :: () {\n    print(\"hi\\n\");\n}\n";
        let call = position(text, text.find("print").unwrap());
        let (mut plain, main) = open(text);
        let before = kind_at(&mut plain, &main, call.line, call.character);
        let (mut asked, main) = open(text);
        let _ = asked.signature_help(&main, "print(|");
        let _ = asked.completion(&main, "print(|");

        assert_eq!(
            kind_at(&mut asked, &main, call.line, call.character),
            before,
            "{text}"
        );
        assert!(before.is_some(), "{text}");
    });
}

#[test]
fn a_module_alias_is_a_namespace_before_and_after_it_is_hovered() {
    on_big_stack(|| {
        let text = "B :: #import \"Basic\";\nmain :: () {\n    B.print(\"hi\\n\");\n}\n\n#run {\n    B.print(\"run\\n\");\n}\n";
        let (mut server, main) = open(text);

        for (line, character) in [(2, 4), (6, 4)] {
            let first = kind_at(&mut server, &main, line, character);
            let _ = server.try_hover(&main, at(line, character));
            let again = kind_at(&mut server, &main, line, character);

            assert_eq!(first, again, "line {line}");
            assert_eq!(first, Some(SemanticTokenKind::Namespace), "line {line}");
        }

        // Reading the tokens twice gives the same answer too.
        assert_eq!(
            server.semantic_tokens(&main),
            server.semantic_tokens(&main),
            "{text}"
        );
    });
}

#[test]
fn a_statement_at_file_scope_does_not_hide_the_directives_after_it() {
    on_big_stack(|| {
        let text = "P :: #import \"Preload\";\n#assert P.Allocator == Allocator;\n\nfor 0..3 {}\n";
        let (mut server, main) = open(text);

        assert_eq!(
            kind_at(&mut server, &main, 1, 8),
            Some(SemanticTokenKind::Namespace),
            "the alias in the assertion"
        );
        assert_eq!(
            kind_at(&mut server, &main, 1, 10),
            Some(SemanticTokenKind::Type),
            "{text}"
        );

        let found = messages(&mut server, &main);

        assert!(
            found
                .iter()
                .any(|m| m.contains("not allowed at file scope")),
            "{found:?}"
        );
    });
}

#[test]
fn an_unfinished_call_of_a_type_has_the_same_color_whether_or_not_signature_help_ran() {
    on_big_stack(|| {
        let text = "Shared :: enum u32 {\n    IMPORTED :: 3;\n}\n\nShared(1, \n    x := 1";
        let (mut plain, main) = open(text);
        let before = kind_at(&mut plain, &main, 4, 0);
        let (mut asked, main) = open(text);
        let _ = asked.signature_help(&main, at(4, 7));

        assert_eq!(kind_at(&mut asked, &main, 4, 0), before, "{text}");
        assert_eq!(before, Some(SemanticTokenKind::Type), "{text}");
    });
}

#[test]
fn a_called_name_in_a_body_that_cannot_be_checked_is_answered_without_a_token_request_first() {
    // `broken` has a parameter of an unknown type, so its body is never checked; the callee
    // `helper` is resolved on demand, by whichever request first needs it. Hover and definition
    // must not depend on the semantic-token request having been the one.
    let source = "helper :: (x: s64) -> s64 { return x; }\nbroken :: (a: Missing) { helper(1); }\nmain :: () { broken(0); }\n";
    let cursor = "{ hel|per(1)";
    let (mut server, main) = open(source);

    server
        .hover(&main, cursor)
        .check(&[Lacks("Source syntax declaration"), Has("helper")]);

    let (mut server, main) = open(source);
    let definition = server.definition(&main, cursor);

    assert_eq!(definition.len(), 1, "{source}");
    assert_eq!(definition[0].range.start.line, 0, "{source}");
}

#[test]
fn a_struct_parameter_is_a_type_whether_or_not_the_struct_is_instantiated() {
    // Removing the only `Node(int)` must not turn the `T`s of the struct into variables, drop
    // their definition or degrade the field hovers.
    let declaration = "Node :: struct(T: Type) {\n    next: *Node(T);\n    value: T = 19;\n}\n\n";
    let used = format!(
        "{declaration}main :: () -> int {{\n    node: Node(int);\n    return node.value;\n}}\n"
    );
    let unused = format!("{declaration}main :: () -> int {{\n    return 1;\n}}\n");

    for source in [used, unused] {
        let (mut server, main) = open(&source);

        for (line, character) in [(0, 15), (1, 16), (2, 11)] {
            assert_eq!(
                kind_at(&mut server, &main, line, character),
                Some(SemanticTokenKind::Type),
                "{line}:{character} in {source}"
            );
        }

        for (line, character) in [(1, 16), (2, 11)] {
            let definition = server.definition(&main, at(line, character));

            assert_eq!(definition.len(), 1, "{line}:{character} in {source}");
            assert_eq!(
                definition[0].range.start,
                at(0, 15),
                "{line}:{character} in {source}"
            );
            let _ = server.hover(&main, at(line, character));
        }

        server
            .hover(&main, at(2, 4))
            .check(&[Lacks("Source syntax declaration")]);
    }
}

#[test]
fn a_loader_follows_the_recovered_view_of_a_loaded_file_that_says_so() {
    // Deleting the end of a block comment would make it swallow the rest of the loaded file,
    // and a fresh session opened on that text sees `Q` gone. While the comment is being edited
    // the session leaves it out instead, so what the loader uses of the file stays known, and
    // the loaded file reports the omission, since the loader has no diagnostic that could.
    let lib = "/* note */\nQ :: struct { value: int; }\n";
    let main = "#load \"lib.jai\";\nmain :: () { q: Q; q.value = 1; }\n";
    let mut server = Setup::virtual_modules(&[("main.jai", main), ("lib.jai", lib)]).start();
    let main_doc = server.open("main.jai", main);
    let mut lib_doc = server.open("lib.jai", lib);

    // The end of the comment goes.
    server.change(
        &mut lib_doc,
        &[Change {
            marked: "/* note| */|",
            new: "",
        }],
    );

    let omitted = server.diagnostics(&lib_doc);

    assert!(
        omitted
            .iter()
            .any(|d| d.message.starts_with("Incomplete lexical edit")),
        "{}\n{omitted:?}",
        lib_doc.text()
    );

    let loader = server.diagnostics(&main_doc);

    assert!(loader.is_empty(), "{loader:?}");
}

#[test]
fn a_struct_argument_that_is_not_a_type_is_reported_at_the_use() {
    // `Node(1)` was reported on the parameter `T: Type` of the struct, far from what was typed,
    // so the struct's own line gained an error while a call was being written.
    let source =
        "Node :: struct(T: Type) {\n    value: T;\n}\n\nmain :: () {\n    node: Node(1);\n}\n";
    let (mut server, main) = open(source);
    let reported: Vec<_> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.message.contains("expected a type"))
        .collect();

    assert!(!reported.is_empty(), "{source}");
    assert!(
        reported.iter().all(|d| d.range.start.line == 5),
        "{reported:?}"
    );
}

#[test]
fn a_field_default_has_the_same_color_whether_or_not_the_struct_is_used() {
    let declaration = "Explicit :: struct {\n    descriptor: Type = void;\n}\n";

    for main in [
        "main :: () {\n    e: Explicit;\n}\n",
        "main :: () {\n    x :\n    e: Explicit;\n}\n",
    ] {
        let source = format!("{declaration}{main}");

        let (mut server, doc) = open(&source);

        assert_eq!(
            kind_at(&mut server, &doc, 1, 23),
            Some(SemanticTokenKind::Type),
            "{source}"
        );
    }

    // As in compilation, a wrong default is reported even when nothing uses the struct.
    let unused = "Bad :: struct {\n    descriptor: Type = 3;\n}\nmain :: () {\n}\n";

    assert_eq!(
        fresh_messages(unused),
        [
            "Range { start: Position { line: 1, character: 23 }, end: Position { line: 1, character: 24 } } type mismatch: expected `Type`, found `s64`"
        ]
    );
}

#[test]
fn a_constant_whose_run_fails_is_still_a_constant_where_it_is_used() {
    on_big_stack(|| {
        for body in ["return 1;", "assert(false); return 1;"] {
            let source = format!(
                "#import \"Basic\";\nf :: () -> int {{ {body} }}\nregistered :: #run f();\nalias :: registered;\nmain :: () {{ print(\"%\", alias); }}\n"
            );
            let (mut server, main) = open(&source);
            let token = token_at(&mut server, &main, 3, 9).expect("a token for `registered`");

            assert_eq!(
                (token.kind, token.readonly()),
                (SemanticTokenKind::Variable, true),
                "{source}"
            );
            let definition = server.definition(&main, at(3, 9));

            assert_eq!(
                definition
                    .iter()
                    .map(|l| l.range.start.line)
                    .collect::<Vec<_>>(),
                [2],
                "{source}"
            );
        }
    });
}

#[test]
fn a_member_of_a_constant_whose_run_fails_is_still_a_field() {
    on_big_stack(|| {
        let source = "#import \"Basic\";\nPair :: struct { data: int; }\nf :: () -> Pair { assert(false); return .{}; }\nregistered :: #run f();\nalias :: registered;\nmain :: () { print(\"%\", alias.data); }\n";
        let (mut server, main) = open(source);
        let token = token_at(&mut server, &main, 5, 30).expect("a token for `data`");

        assert_eq!(token.kind, SemanticTokenKind::Property, "{source}");

        for line in [3, 4] {
            server.hover(&main, at(line, 0)).check(&[Has(" : Pair : ")]);
        }
    });
}

#[test]
fn the_branches_of_an_if_whose_condition_fails_keep_their_tokens() {
    on_big_stack(|| {
        let source = "Pair :: struct { tag: int; }\nmain :: () {\n    p: Pair;\n    if missing == 1 {\n        p.tag = 2;\n    } else {\n        p.tag = 3;\n    }\n}\n";
        let (mut server, main) = open(source);
        let tokens = server.semantic_tokens(&main);

        for line in [4, 6] {
            let token = tokens
                .iter()
                .find(|t| t.position == at(line, 10))
                .expect("a token for `tag`");

            assert_eq!(token.kind, SemanticTokenKind::Property, "line {line}");
        }
    });
}

#[test]
fn an_instance_nothing_else_uses_hovers_with_its_fields_the_first_time() {
    on_big_stack(|| {
        let source = "Box :: struct (T: Type) { item: T; extra: int; }\n#assert Box(u8) != Box(s8);\nmain :: () {}\n";
        let (mut server, main) = open(source);
        let first = server.hover(&main, at(1, 9));
        let second = server.hover(&main, at(1, 9));

        first.check(&[Has("item: u8;")]);
        assert_eq!(first.text, second.text, "{source}");
    });
}

#[test]
fn a_binder_keeps_its_layout_while_its_instance_body_is_half_typed() {
    on_big_stack(|| {
        let source = "Set :: struct { count: u32; items: [4] u64; }\nadd :: (fd: u64, set: *$T) {\n    x := 1;\n    _\n}\nmain :: () { s: Set; add(1, *s); }\n";
        let (mut server, main) = open(source);

        server
            .hover(&main, at(1, 25))
            .check(&[Has("size 40, align 8")]);
    });
}

#[test]
fn a_field_of_a_constant_whose_run_fails_keeps_its_layout_and_members() {
    on_big_stack(|| {
        let source = "Point :: struct { n: int; tags: [] string; }\nf :: () -> Point { assert(false); return .{}; }\nbaked :: #run f();\nmain :: () { x := baked.tags.count; }\n";
        let (mut server, main) = open(source);

        assert_eq!(
            kind_at(&mut server, &main, 3, 29),
            Some(SemanticTokenKind::Property),
            "{source}"
        );
        server
            .hover(&main, at(3, 24))
            .check(&[Has("offset 8, size 16")]);
    });
}

#[test]
fn a_polymorph_parameter_hovers_with_every_instance_type_in_a_fixed_order() {
    on_big_stack(|| {
        for calls in ["f(cast(s8) 1); f(null);", "f(null); f(cast(s8) 1);"] {
            let source = format!("f :: (value: $T) {{ x := value; }}\nmain :: () {{ {calls} }}\n");
            let (mut server, main) = open(&source);

            server
                .hover(&main, at(0, 7))
                .check(&[Is("value: *void\nvalue: s8")]);
        }
    });
}

#[test]
fn a_member_in_an_uncalled_polymorph_with_a_baked_polymorphic_parameter_is_a_field() {
    on_big_stack(|| {
        let source = "App :: struct { marker: int; }\npost :: (app: *App, $handler: $H) {\n    handler();\n    app.marker = 1;\n}\nmain :: () {}\n";
        let (mut server, main) = open(source);

        eprintln!("TOK {:?}", server.semantic_tokens(&main));
        eprintln!("HOV {:?}", server.try_hover(&main, at(3, 9)));
        assert_eq!(
            kind_at(&mut server, &main, 3, 8),
            Some(SemanticTokenKind::Property),
            "{source}"
        );
    });
}

#[test]
fn an_operand_after_a_failed_one_has_the_same_color_whether_or_not_a_declaration_failed() {
    on_big_stack(|| {
        let line = "    assert(s.eof == MISSING && !s.eof);\n";
        let source =
            format!("Pipe :: struct {{ eof: bool; }}\nmain :: () {{\n    s: Pipe;\n{line}}}\n");
        let (mut server, main) = open(&source);

        assert_eq!(
            kind_at(&mut server, &main, 3, 34),
            Some(SemanticTokenKind::Property),
            "{source}"
        );
        let source = format!(
            "Pipe :: struct {{ eof: bool; }}\nmain :: () {{\n    s: Pipe;\n{line}    x := missing;\n}}\n"
        );
        let (mut server, main) = open(&source);

        assert_eq!(
            kind_at(&mut server, &main, 3, 34),
            Some(SemanticTokenKind::Property),
            "{source}"
        );
    });
}

#[test]
fn a_type_in_a_rejected_overload_header_hovers_with_its_layout_whether_or_not_it_is_called() {
    on_big_stack(|| {
        let head = "#scope_export Client :: struct { marker: int; }\nApp :: struct { marker: int; }\npost :: (client: *Client, payload: $V) {\n    #assert V == int \"rejected\";\n    client.marker = payload;\n}\npost :: (app: *App, $handler: $H) {\n    handler();\n    app.marker = 1;\n}\nhandler :: () {}\n";

        for call in ["    post(*app, handler);\n", ""] {
            let source = format!("{head}main :: () {{\n    app: App;\n{call}}}\n");
            let (mut server, main) = open(&source);

            server.hover(&main, at(2, 19)).check(&[Is(
                "#scope_export Client :: struct { marker: s64; }\nsize 8, align 8",
            )]);
        }
    });
}

#[test]
fn code_the_target_skips_is_described_by_the_same_other_target_whatever_was_asked_before() {
    on_big_stack(|| {
        // The other targets in the order they are asked, and the type each gives `T`.
        let own = if cfg!(target_os = "macos") {
            "MACOS"
        } else if cfg!(windows) {
            "WINDOWS"
        } else {
            "LINUX"
        };
        let others: Vec<(&str, &str)> = [("LINUX", "u8"), ("WINDOWS", "u16"), ("MACOS", "u32")]
            .into_iter()
            .filter(|(os, _)| *os != own)
            .collect();
        let (first, second) = (others[0], others[1]);
        let source = format!(
            "#if OS == .LINUX {{ T :: u8; }} else #if OS == .WINDOWS {{ T :: u16; }} else {{ T :: u32; }}\nmain :: () {{\n    x: T;\n    #if OS == .{own} {{ }} else {{ a := x; }}\n    #if OS == .{} {{ b := x; }}\n}}\n",
            second.0
        );
        let (mut server, main) = open(&source);
        let mut hover = |name: &str| {
            let at = position(&source, source.find(name).unwrap() + name.len() - 1);

            server.try_hover(&main, at).map(|h| h.text)
        };
        let shared = hover("a := x");

        assert_eq!(shared, Some(format!("x: {}", first.1)));
        assert_eq!(hover("b := x"), Some(format!("x: {}", second.1)));
        assert_eq!(hover("a := x"), shared);
    });
}

#[test]
fn a_blank_line_typed_after_a_modify_procedure_keeps_the_colors_of_its_body() {
    on_big_stack(|| {
        let before =
            include_str!("../../../tests/corpus/positive/modify-poly-struct-type-info.jai");
        let at = before.rfind('}').unwrap();
        let mut after = before.to_string();

        after.insert_str(at, "   \n");
        let _ = edited_like_fresh(setup, before, &after, Server::semantic_tokens);
    });
}

#[test]
fn a_body_edit_takes_back_the_library_error_the_old_body_caused() {
    on_big_stack(|| {
        // Two cases of a `Variant` with one type: the library's compile-time code reports it,
        // in its own file, because of the declaration in `main`.
        let before = "#import \"Basic\";\n#import \"Extensions/Variant\";\n\nmain :: () {\n    v: Variant(s64, string, s64);\n}\n";
        let after =
            "#import \"Basic\";\n#import \"Extensions/Variant\";\n\nmain :: () {\n    \n}\n";
        let found = edited_like_fresh(setup, before, after, messages);

        // Neither import is used: with the error gone, the compile is complete and says so.
        assert_eq!(found.len(), 2, "{after}\n{found:?}");
    });
}

#[test]
fn signature_help_in_a_call_being_typed_leaves_its_import_unused_once_the_call_is_gone() {
    on_big_stack(|| {
        let head = "#import \"Basic\";\n#import \"Extensions/Variant\";\n\nmain :: () {\n";
        let typing = format!("{head}    v: Variant(s6\n}}\n");
        let gone = format!("{head}    \n}}\n");
        let (mut edited, mut main) = open(&typing);

        // Looking up the callee is the editor's question: the program makes no use of the import.
        let _ = edited.signature_help(&main, at(4, 16));

        edited.replace(&mut main, &gone);

        let fresh = fresh_messages(&gone);

        assert_eq!(messages(&mut edited, &main), fresh, "{gone}");
        assert_eq!(fresh.len(), 2, "{fresh:?}");
    });
}

/// An editor asks about the cursor at each step of typing a call and then backs out of it.
/// What those requests leave behind must not change how the types after it are colored.
#[test]
fn a_type_after_a_call_cut_short_while_typing_is_still_a_type() {
    on_big_stack(|| {
        let head = "Config :: struct { value: u8; extra: int = 6; }\nread :: ($config: Config) -> int { return cast(int) config.value + config.extra; }\nprogram_result :: () -> int {\n    return read(.{value=7}) + read(Config.{extra=6, value=7});\n    print(\"%\\n\", ";
        let tail = "\n}\nmain :: () { exit(cast(s32) program_result()); }\n#import \"Basic\";\n";
        let steps = [
            (
                format!("{head}1){tail}"),
                Position {
                    line: 4,
                    character: 6,
                },
            ),
            (
                format!("{head}1{tail}"),
                Position {
                    line: 4,
                    character: 14,
                },
            ),
            (
                format!("{head}{tail}"),
                Position {
                    line: 3,
                    character: 3,
                },
            ),
        ];
        let (mut server, mut main) = open(&format!("{head}1){tail}"));
        let _ = server.diagnostics(&main);
        let _ = server.semantic_tokens(&main);

        for (next, cursor) in &steps {
            let text = main.text().to_owned();

            if *next != text {
                let end = text.len().min(next.len());
                let start = (0..end)
                    .find(|&i| text.as_bytes()[i] != next.as_bytes()[i])
                    .unwrap_or(end);
                let removed = text.len() - next.len();

                server.apply(
                    &mut main,
                    &[Edit {
                        range: Range {
                            start: position(&text, start),
                            end: position(&text, start + removed),
                        },
                        text: String::new(),
                    }],
                );
                assert_eq!(main.text(), next);
            }

            let _ = server.diagnostics(&main);
            let _ = server.try_hover(&main, *cursor);
            let _ = server.definition(&main, *cursor);
            let _ = server.completion(&main, *cursor);
            let _ = server.signature_help(&main, *cursor);
        }

        let text = main.text();
        let (mut fresh, fresh_main) = open(text);
        let s32 = position(text, text.find("s32").unwrap());
        let expected = kind_at(&mut fresh, &fresh_main, s32.line, s32.character);

        assert_eq!(expected, Some(SemanticTokenKind::Type), "{text}");
        assert_eq!(
            kind_at(&mut server, &main, s32.line, s32.character),
            expected,
            "{text}"
        );
    });
}

/// A module that is not found is reported where the import is, whichever body asked for a name
/// first: editing that body keeps the report.
#[test]
fn a_body_edit_keeps_the_error_of_a_missing_import_the_old_body_found() {
    on_big_stack(|| {
        let before = "#import \"Basic\";\n#import \"Using_Alias_Outer\";\nUA :: #import \"Using_Alias_Outer\";\n#import \"Using_Global\";\nUG :: #import \"Using_Global\";\n\nmain :: () {\n    load_procs();\n    assert(answer() == 42);\n    assert(UG.answer() == 42);\n    assert(UA.inner_value() == 21);\n    print(\"ok\\n\");\n}\n";
        let after = before.replace("assert(UG.answer()", "sert(UG.answer()");
        let found = edited_like_fresh(setup, before, &after, messages);

        assert!(found.len() > 3, "{after}\n{found:?}");
    });
}

/// A call that is unclosed and closed again makes the instance of the polymorphic procedure it
/// calls anew: its body is colored as a fresh session colors it.
#[test]
fn an_instance_made_by_an_edited_body_is_colored_like_a_fresh_one() {
    on_big_stack(|| {
        let text = "Config :: struct { value: u8; extra: int = 6; }\nread :: ($config: Config) -> int { return cast(int) config.value + config.extra; }\nprogram_result :: () -> int {\n    return read(.{value=7}) + read(Config.{extra=6, value=7})\n}\nmain :: () { exit(cast(s32) program_result()); }\n#import \"Basic\";\n";
        let close = position(text, text.find("})\n").unwrap() + 1);
        let after_close = Position {
            character: close.character + 1,
            ..close
        };
        let (mut server, mut main) = open(text);

        let _ = server.diagnostics(&main);

        for (start, end, new) in [(close, after_close, ""), (close, close, ")")] {
            server.apply(
                &mut main,
                &[Edit {
                    range: Range {
                        start,
                        end,
                    },
                    text: new.into(),
                }],
            );
            let _ = server.diagnostics(&main);
        }

        assert_eq!(main.text(), text);

        let (mut fresh, fresh_main) = open(text);
        let int = position(text, text.find("cast(int)").unwrap() + 5);

        assert_eq!(
            kind_at(&mut fresh, &fresh_main, int.line, int.character),
            Some(SemanticTokenKind::Type),
            "{text}"
        );
        assert_eq!(
            server.semantic_tokens(&main),
            fresh.semantic_tokens(&fresh_main),
            "{text}"
        );
    });
}

/// An `#import` whose only use was in a body that stopped parsing and then lost the use is
/// reported as unused, as in a session that opened the text
/// (`fuzz/regressions/lsp_typing/crash-9738f5fb`).
#[test]
fn an_import_whose_only_use_was_typed_away_is_reported_unused() {
    on_big_stack(|| {
        let used =
            "#import \"Extensions/Linear\";\n\nmain :: () {\n    m: Mat(4, float32, true);\n}\n";
        let broken =
            "#import \"Extensions/Linear\";\n\nmain :: () {\n    m: Mat(4, float32, true)\n}\n";
        let gone = "#import \"Extensions/Linear\";\n\nmain :: () {\n \n}\n";
        let (mut edited, mut main) = open(used);

        let _ = edited.diagnostics(&main);

        edited.replace(&mut main, broken);
        let _ = edited.diagnostics(&main);

        edited.replace(&mut main, gone);
        let now = edited.diagnostics(&main);
        let (mut fresh, fresh_main) = open(gone);
        let fresh = fresh.diagnostics(&fresh_main);

        assert_eq!(now, fresh, "{gone}");
        assert!(!fresh.is_empty(), "the import is unused");
    });
}

/// A struct typed into a body, after its last statement, colors its member types as types, as a
/// session that opened the text does (`fuzz/regressions/lsp_typing/crash-5f04ea27`).
#[test]
fn a_struct_typed_into_a_body_has_colored_member_types() {
    on_big_stack(|| {
        let before = "f :: () -> int {\n    return 0;\n}\n\nmain :: () {\n    f();\n}\n";
        let after = "f :: () -> int {\n    return 0;\n    __ty1 :: struct { a: int; b: float; }\n}\n\nmain :: () {\n    f();\n}\n";
        let _ = edited_like_fresh(setup, before, after, |server, doc| {
            let _ = server.diagnostics(doc);

            server.semantic_tokens(doc)
        });
    });
}

/// Two declarations swapped by replacing the whole file leave no declaration twice, as in a
/// session that opened the new text (found by the incremental-equals-fresh checker).
#[test]
fn moving_a_declaration_by_replacing_the_file_declares_it_once() {
    on_big_stack(|| {
        let before =
            std::fs::read_to_string(test_support::repo::path("tests/lsp/partial/lists.jai"))
                .unwrap();
        let after = "Pair :: struct {\n    first: int;\n    second: int;\n}\n\nText_Pair :: struct {\n    name: string;\n    value: int;\n}\n\nentries :: Pair.[\n    .{ 1, 2 },\n    .{ 3, 4 },\n    .{ 5, 6 },\n];\n\nnamed_entries :: Text_Pair.[\n    .{ name = \"first\", value = 1 },\n    .{ name = \"second\", value = 2 },\n    .{ name = \"third\", value = 3 },\n];\n\nafter :: () -> int {\n    healthy := 42;\n    result := healthy + 1;\n    if result <= healthy return healthy;\n    return result;\n}\n";
        let _ = edited_like_fresh(setup, &before, after, Server::diagnostics);
    });
}

/// The error of a body that was typed away comes back when the body is typed again: the error
/// is reported where the call is, not where the replaced text was
/// (`fuzz/regressions/lsp_typing/crash-9738f5fb`, check c).
#[test]
fn an_error_typed_away_and_back_is_reported_where_it_is() {
    on_big_stack(|| {
        let used =
            "#import \"Extensions/Linear\";\n\nmain :: () {\n    m: Mat(4, float32, true);\n}\n";
        let broken =
            "#import \"Extensions/Linear\";\n\nmain :: () {\n    m: Mat(4, float32, true)\n}\n";
        let gone = "#import \"Extensions/Linear\";\n\nmain :: () {\n \n}\n";
        let (mut edited, mut main) = open(used);

        let _ = edited.diagnostics(&main);

        edited.replace(&mut main, broken);
        let _ = edited.diagnostics(&main);

        edited.replace(&mut main, gone);
        let _ = edited.diagnostics(&main);

        edited.replace(&mut main, used);

        let (mut fresh, fresh_main) = open(used);

        assert_eq!(
            edited.diagnostics(&main),
            fresh.diagnostics(&fresh_main),
            "{used}"
        );
    });
}

/// An unknown name in a constant typed into a body whose statement is not finished yet is
/// reported after each keystroke, as in a session that opened the text.
#[test]
fn an_unknown_name_in_an_unfinished_constant_is_reported_at_every_keystroke() {
    for before in ["    return 1;\n", "    x := 1;\n"] {
        let head = format!("value :: () -> int {{\n{before}");
        let tail = "\n    return 2;\n}\nmain :: () {\n    value();\n}\n";
        let typed = "    __ty1 :: st";
        let (mut server, mut main) = open(&format!("{head}{tail}"));
        let _ = messages(&mut server, &main);

        for end in 1..=typed.len() {
            let text = format!("{head}{}{tail}", &typed[..end]);

            server.replace(&mut main, &text);
            assert_eq!(
                messages(&mut server, &main),
                fresh_messages(&text),
                "{text}"
            );
        }

        let shown = messages(&mut server, &main);

        assert!(
            shown.iter().any(|m| m.contains("unknown identifier `st`")),
            "{before}: {shown:#?}"
        );
    }
}

/// A constant in a procedure body that names nothing is reported whether or not anything calls the
/// procedure, and after an edit takes away what the constant named.
#[test]
fn an_unused_constant_in_a_body_is_resolved_with_or_without_a_caller() {
    let text = "helper :: 1;\nlone :: () {\n    a :: helper;\n    b :: missing;\n}\nmain :: () {\n    c :: helper;\n}\n";
    let (mut server, mut main) = open(text);
    let found = messages(&mut server, &main);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("unknown identifier `missing`"),
        "{found:?}"
    );

    let renamed = text.replace("helper :: 1", "other :: 1");

    server.replace(&mut main, &renamed);

    let found = messages(&mut server, &main);

    assert_eq!(found, fresh_messages(&renamed), "{renamed}");
    assert_eq!(found.len(), 3, "{found:?}");
}

/// A struct in a procedure body is laid out again when the type of its field goes, whether or not
/// the body uses the struct.
#[test]
fn a_struct_in_a_body_follows_the_type_its_field_names() {
    for used in ["", "    s: Local;\n"] {
        let text = format!(
            "Thing :: struct {{\n    x: int;\n}}\nmain :: () {{\n    Local :: struct {{\n        thing: Thing;\n    }}\n{used}}}\n"
        );
        let (mut server, mut main) = open(&text);

        let _ = messages(&mut server, &main);
        let renamed = text.replace("Thing :: struct", "Other :: struct");

        server.replace(&mut main, &renamed);

        let found = messages(&mut server, &main);

        assert_eq!(found, fresh_messages(&renamed), "{renamed}");
        assert!(found.iter().any(|m| m.contains("`Thing`")), "{found:?}");
    }
}

/// A procedure inside a struct's method is known once the struct and then the method are checked:
/// changing its header leaves the names in it colored, and the errors of its body reported, as in
/// a session that opened the text.
#[test]
fn a_procedure_inside_a_method_is_checked_after_its_header_changes() {
    on_big_stack(|| {
        let text = |inner: &str| {
            format!(
                "S :: struct {{\n    method :: (i: int) -> int {{\n        inner :: {inner}\n        return 1;\n    }}\n}}\n\nmain :: () {{}}\n"
            )
        };
        let after = text("(text: string) -> int { return missing; }");
        let before = text("(i: int) -> string { return \"\"; }");
        let (_, found) = edited_like_fresh(setup, &before, &after, |server, doc| {
            (server.semantic_tokens(doc), messages(server, doc))
        });

        assert!(
            found.iter().any(|m| m.contains("`missing`")),
            "{after}\n{found:?}"
        );
    });
}

#[test]
fn hover_on_a_foreign_library_name_keeps_its_scope_directive_after_typing() {
    on_big_stack(|| {
        let text = "release :: (p: *void) #foreign lib \"release\";\n\nmain :: () {\n    release(null);\n}\n\nlib :: #library \"c\";\n";
        let (mut server, mut main) = open(text);
        let at = position(text, text.find("lib \"").unwrap());
        let hover = |server: &mut Server, doc: &Doc| server.try_hover(doc, at).map(|h| h.text);
        let before = hover(&mut server, &main);

        type_in(&mut server, &mut main, text.len(), "// a comm");

        let (mut fresh, fresh_main) = open(main.text());
        let typed = hover(&mut server, &main);

        assert_eq!(before.as_deref(), Some("#scope_export lib :: #library"));
        assert_eq!(typed, hover(&mut fresh, &fresh_main), "{}", main.text());
        assert_eq!(typed, before, "{}", main.text());
    });
}

/// Every import of a module that is not there has its own error, used or not. An import a body no
/// longer uses keeps it, as in a session that opened the text.
#[test]
fn every_missing_module_is_reported() {
    on_big_stack(|| {
        let text = |body: &str| {
            format!(
                "#import \"Gone_1\";\n#import \"Gone_2\";\nA :: #import \"Gone_3\";\nB :: #import \"Gone_4\";\nmain :: () {{ {body} }}\n"
            )
        };
        let (mut edited, mut main) = open(&text("B.f();"));

        let _ = messages(&mut edited, &main);

        edited.replace(&mut main, &text(""));

        for (state, messages) in [
            ("edited", messages(&mut edited, &main)),
            ("opened without the call", fresh_messages(&text(""))),
            ("opened with the call", fresh_messages(&text("B.f();"))),
        ] {
            for n in 1..=4 {
                let name = format!("module `Gone_{n}` not found");

                assert_eq!(
                    messages.iter().filter(|m| m.contains(&name)).count(),
                    1,
                    "{state}, {name}: {messages:#?}"
                );
            }
        }
    });
}

/// A syntax error in a procedure written inside another keeps the outer body from being checked too:
/// completing the statement checks both again.
#[test]
fn completing_a_statement_in_a_nested_procedure_checks_the_outer_body() {
    on_big_stack(|| {
        let text = "#import \"Basic\";\n\nmain :: () {\n    double := (x: int) -> int {\n        return x * 2;\n        print(\"%\\n\", 1)\n    };\n    unused := 1;\n}\n";
        let (mut server, mut main) = open(text);
        let _ = server.diagnostics(&main);
        let at = text.find("1)").unwrap() + 2;

        type_in(&mut server, &mut main, at, ";");

        let (mut fresh, fresh_main) = open(main.text());
        let found = messages(&mut server, &main);

        assert_eq!(found, messages(&mut fresh, &fresh_main), "{}", main.text());
        assert_eq!(
            server.semantic_tokens(&main),
            fresh.semantic_tokens(&fresh_main),
            "{}",
            main.text()
        );
        assert!(
            !found.iter().any(|m| m.contains("expected `;`")),
            "{found:#?}"
        );
    });
}
