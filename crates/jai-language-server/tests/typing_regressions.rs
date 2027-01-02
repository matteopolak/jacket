//! Cases the typing-session checker found (`tools/lsp/compare.py`), reduced by hand: answers
//! while someone types must not depend on which requests came before, on a half-typed neighbour,
//! or on a lexical edit that has since been completed.

use jai_language_server::{Limits, Position, Range, SemanticTokenKind, Session, TextChange};
use test_support::lsp::{position, uri};

#[allow(
    dead_code,
    reason = "each includer uses only some helpers of the shared file"
)]
use crate::typing_files;

fn session() -> Session {
    let stdlib = test_support::repo::stdlib().canonicalize().unwrap();
    Session::new(Limits::default(), typing_files::native_environment(stdlib))
}

fn open(text: &str) -> Session {
    let mut session = session();

    session.open(uri(), 1, text.into()).unwrap();
    session
}

/// Insert `typed` at byte `at` of the document as an editor would: one character per change.
fn type_in(session: &mut Session, text: &mut String, at: usize, typed: &str, version: &mut i32) {
    for (offset, c) in typed.char_indices() {
        let p = position(text, at + offset);

        *version += 1;
        session
            .change(
                &uri(),
                *version,
                &[TextChange {
                    range: Some(Range {
                        start: p,
                        end: p,
                    }),
                    range_length: None,
                    text: c.to_string(),
                }],
            )
            .unwrap();
        text.insert(at + offset, c);
        // Requests between keystrokes, as an editor makes them.
        let _ = session.diagnostics(&uri());
        let _ = session.semantic_tokens(&uri());
    }
}

fn kind_at(session: &Session, line: u32, character: u32) -> Option<SemanticTokenKind> {
    session
        .semantic_tokens(&uri())
        .unwrap()
        .into_iter()
        .find(|t| t.position.line == line && t.position.character == character)
        .map(|t| t.kind)
}

fn messages(session: &Session) -> Vec<String> {
    session
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .map(|d| format!("{:?} {}", d.range, d.message))
        .collect()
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
        let mut text = "main :: () {\n    \n}\n".to_string();
        let mut session = open(&text);
        let mut version = 1;
        let at = text.find("    \n").unwrap() + 4;

        type_in(&mut session, &mut text, at, "x := \"abc", &mut version);
        let close = at + "x := \"abc".len();

        type_in(&mut session, &mut text, close, "\";", &mut version);
        let fresh = open(&text);

        assert_eq!(messages(&session), messages(&fresh), "{text}");
        assert!(
            !messages(&session)
                .iter()
                .any(|m| m.contains("Incomplete lexical edit")),
            "{:?}",
            messages(&session)
        );
    });
}

#[test]
fn an_unfinished_cast_at_the_end_is_reported_once() {
    on_big_stack(|| {
        let session = open("x := cast(\n {\n __t");
        let all = messages(&session);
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
        let open_paren = position(text, text.find("print(").unwrap() + "print(".len());
        let plain = open(text);
        let before = kind_at(&plain, call.line, call.character);
        let asked = open(text);
        let _ = asked.signature_help(&uri(), open_paren);
        let _ = asked.completion(&uri(), open_paren);

        assert_eq!(kind_at(&asked, call.line, call.character), before);
        assert!(before.is_some());
    });
}

#[test]
fn a_module_alias_is_a_namespace_before_and_after_it_is_hovered() {
    on_big_stack(|| {
        let text = "B :: #import \"Basic\";\nmain :: () {\n    B.print(\"hi\\n\");\n}\n\n#run {\n    B.print(\"run\\n\");\n}\n";
        let session = open(text);

        for (line, character) in [(2, 4), (6, 4)] {
            let first = kind_at(&session, line, character);
            let _ = session.hover(
                &uri(),
                Position {
                    line,
                    character,
                },
            );
            let again = kind_at(&session, line, character);

            assert_eq!(first, again, "line {line}");
            assert_eq!(first, Some(SemanticTokenKind::Namespace), "line {line}");
        }

        // Reading the tokens twice gives the same answer too.
        assert_eq!(
            session.semantic_tokens(&uri()).unwrap(),
            session.semantic_tokens(&uri()).unwrap()
        );
    });
}

#[test]
fn a_statement_at_file_scope_does_not_hide_the_directives_after_it() {
    on_big_stack(|| {
        let text = "P :: #import \"Preload\";\n#assert P.Allocator == Allocator;\n\nfor 0..3 {}\n";
        let session = open(text);

        assert_eq!(
            kind_at(&session, 1, 8),
            Some(SemanticTokenKind::Namespace),
            "the alias in the assertion"
        );
        assert_eq!(kind_at(&session, 1, 10), Some(SemanticTokenKind::Type));
        assert!(
            messages(&session)
                .iter()
                .any(|m| m.contains("not allowed at file scope")),
            "{:?}",
            messages(&session)
        );
    });
}

#[test]
fn an_unfinished_call_of_a_type_has_the_same_color_whether_or_not_signature_help_ran() {
    on_big_stack(|| {
        let text = "Shared :: enum u32 {\n    IMPORTED :: 3;\n}\n\nShared(1, \n    x := 1";
        let at = Position {
            line: 4,
            character: 0,
        };
        let plain = open(text);
        let before = kind_at(&plain, at.line, at.character);
        let asked = open(text);
        let _ = asked.signature_help(
            &uri(),
            Position {
                line: 4,
                character: 7,
            },
        );

        assert_eq!(kind_at(&asked, at.line, at.character), before);
        assert_eq!(before, Some(SemanticTokenKind::Type));
    });
}

#[test]
fn a_called_name_in_a_body_that_cannot_be_checked_is_answered_without_a_token_request_first() {
    // `broken` has a parameter of an unknown type, so its body is never checked; the callee
    // `helper` is resolved on demand, by whichever request first needs it. Hover and definition
    // must not depend on the semantic-token request having been the one.
    let source = "helper :: (x: s64) -> s64 { return x; }\nbroken :: (a: Missing) { helper(1); }\nmain :: () { broken(0); }\n";
    let at = Position {
        line: 1,
        character: 28,
    };
    let session = open(source);
    let hover = session.hover(&uri(), at).unwrap().expect("a hover");

    assert!(
        !hover.contents.value.contains("Source syntax declaration"),
        "{}",
        hover.contents.value
    );
    assert!(
        hover.contents.value.contains("helper"),
        "{}",
        hover.contents.value
    );
    let session = open(source);
    let definition = session.definition(&uri(), at).unwrap();

    assert_eq!(definition.len(), 1);
    assert_eq!(definition[0].range.start.line, 0);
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
        let session = open(&source);

        for (line, character) in [(0, 15), (1, 16), (2, 11)] {
            assert_eq!(
                kind_at(&session, line, character),
                Some(SemanticTokenKind::Type),
                "{line}:{character} in {source}"
            );
        }

        for (line, character) in [(1, 16), (2, 11)] {
            let at = Position {
                line,
                character,
            };
            let definition = session.definition(&uri(), at).unwrap();

            assert_eq!(definition.len(), 1, "{line}:{character} in {source}");
            assert_eq!(
                (
                    definition[0].range.start.line,
                    definition[0].range.start.character
                ),
                (0, 15),
                "{line}:{character} in {source}"
            );
            assert!(session.hover(&uri(), at).unwrap().is_some());
        }

        let field = session
            .hover(
                &uri(),
                Position {
                    line: 2,
                    character: 4,
                },
            )
            .unwrap()
            .expect("a hover");

        assert!(
            !field.contents.value.contains("Source syntax declaration"),
            "{}",
            field.contents.value
        );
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
    let mut session = test_support::lsp::virtual_session(
        &[("/p/main.jai", main), ("/p/lib.jai", lib)],
        &[],
        None,
    );
    let (main_uri, lib_uri) = (
        test_support::lsp::file_uri("/p/main.jai"),
        test_support::lsp::file_uri("/p/lib.jai"),
    );

    session.open(main_uri.clone(), 1, main.into()).unwrap();
    session.open(lib_uri.clone(), 1, lib.into()).unwrap();
    let start = Position {
        line: 0,
        character: 7,
    };
    let end = Position {
        line: 0,
        character: 10,
    };

    session
        .change(
            &lib_uri,
            2,
            &[TextChange {
                range: Some(Range {
                    start,
                    end,
                }),
                range_length: None,
                text: String::new(),
            }],
        )
        .unwrap();
    let omitted: Vec<_> = session
        .diagnostics(&lib_uri)
        .unwrap()
        .into_iter()
        .map(|d| d.message)
        .collect();

    assert!(
        omitted
            .iter()
            .any(|m| m.starts_with("Incomplete lexical edit")),
        "{omitted:?}"
    );
    let loader: Vec<_> = session
        .diagnostics(&main_uri)
        .unwrap()
        .into_iter()
        .map(|d| d.message)
        .collect();

    assert!(loader.is_empty(), "{loader:?}");
}

#[test]
fn a_struct_argument_that_is_not_a_type_is_reported_at_the_use() {
    // `Node(1)` was reported on the parameter `T: Type` of the struct, far from what was typed,
    // so the struct's own line gained an error while a call was being written.
    let source =
        "Node :: struct(T: Type) {\n    value: T;\n}\n\nmain :: () {\n    node: Node(1);\n}\n";
    let session = open(source);
    let reported: Vec<_> = session
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .filter(|d| d.message.contains("expected a type"))
        .collect();

    assert!(!reported.is_empty());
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

        assert_eq!(
            kind_at(&open(&source), 1, 23),
            Some(SemanticTokenKind::Type),
            "{source}"
        );
    }

    // As in compilation, a wrong default is reported even when nothing uses the struct.
    let unused = "Bad :: struct {\n    descriptor: Type = 3;\n}\nmain :: () {\n}\n";

    assert_eq!(
        messages(&open(unused)),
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
            let session = open(&source);
            let token = session
                .semantic_tokens(&uri())
                .unwrap()
                .into_iter()
                .find(|t| t.position.line == 3 && t.position.character == 9)
                .expect("a token for `registered`");

            assert_eq!(
                (token.kind, token.readonly),
                (SemanticTokenKind::Variable, true),
                "{source}"
            );
            let definition = session
                .definition(
                    &uri(),
                    Position {
                        line: 3,
                        character: 9,
                    },
                )
                .unwrap();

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
        let session = open(source);
        let token = session
            .semantic_tokens(&uri())
            .unwrap()
            .into_iter()
            .find(|t| t.position.line == 5 && t.position.character == 30)
            .expect("a token for `data`");

        assert_eq!(token.kind, SemanticTokenKind::Property);

        for line in [3, 4] {
            let at = Position {
                line,
                character: 0,
            };
            let hover = session.hover(&uri(), at).unwrap().expect("a hover");

            assert!(
                hover.contents.value.contains(" : Pair : "),
                "{}",
                hover.contents.value
            );
        }
    });
}

#[test]
fn the_branches_of_an_if_whose_condition_fails_keep_their_tokens() {
    on_big_stack(|| {
        let source = "Pair :: struct { tag: int; }\nmain :: () {\n    p: Pair;\n    if missing == 1 {\n        p.tag = 2;\n    } else {\n        p.tag = 3;\n    }\n}\n";
        let session = open(source);
        let tokens = session.semantic_tokens(&uri()).unwrap();

        for line in [4, 6] {
            let token = tokens
                .iter()
                .find(|t| t.position.line == line && t.position.character == 10)
                .expect("a token for `tag`");

            assert_eq!(token.kind, SemanticTokenKind::Property, "line {line}");
        }
    });
}

#[test]
fn an_instance_nothing_else_uses_hovers_with_its_fields_the_first_time() {
    on_big_stack(|| {
        let source = "Box :: struct (T: Type) { item: T; extra: int; }\n#assert Box(u8) != Box(s8);\nmain :: () {}\n";
        let session = open(source);
        let at = Position {
            line: 1,
            character: 9,
        };
        let first = session.hover(&uri(), at).unwrap().expect("a hover");
        let second = session.hover(&uri(), at).unwrap().expect("a hover");

        assert!(
            first.contents.value.contains("item: u8;"),
            "{}",
            first.contents.value
        );
        assert_eq!(first.contents.value, second.contents.value);
    });
}

#[test]
fn a_binder_keeps_its_layout_while_its_instance_body_is_half_typed() {
    on_big_stack(|| {
        let source = "Set :: struct { count: u32; items: [4] u64; }\nadd :: (fd: u64, set: *$T) {\n    x := 1;\n    _\n}\nmain :: () { s: Set; add(1, *s); }\n";
        let session = open(source);
        let at = Position {
            line: 1,
            character: 25,
        };
        let hover = session.hover(&uri(), at).unwrap().expect("a hover");

        assert!(
            hover.contents.value.contains("size 40, align 8"),
            "{}",
            hover.contents.value
        );
    });
}

#[test]
fn a_field_of_a_constant_whose_run_fails_keeps_its_layout_and_members() {
    on_big_stack(|| {
        let source = "Point :: struct { n: int; tags: [] string; }\nf :: () -> Point { assert(false); return .{}; }\nbaked :: #run f();\nmain :: () { x := baked.tags.count; }\n";
        let session = open(source);

        assert_eq!(kind_at(&session, 3, 29), Some(SemanticTokenKind::Property));
        let at = Position {
            line: 3,
            character: 24,
        };
        let hover = session.hover(&uri(), at).unwrap().expect("a hover");

        assert!(
            hover.contents.value.contains("offset 8, size 16"),
            "{}",
            hover.contents.value
        );
    });
}

#[test]
fn a_polymorph_parameter_hovers_with_every_instance_type_in_a_fixed_order() {
    on_big_stack(|| {
        for calls in ["f(cast(s8) 1); f(null);", "f(null); f(cast(s8) 1);"] {
            let source = format!("f :: (value: $T) {{ x := value; }}\nmain :: () {{ {calls} }}\n");
            let session = open(&source);
            let at = Position {
                line: 0,
                character: 7,
            };
            let hover = session.hover(&uri(), at).unwrap().expect("a hover");

            assert_eq!(hover.contents.value, "value: *void\nvalue: s8", "{source}");
        }
    });
}

#[test]
fn a_member_in_an_uncalled_polymorph_with_a_baked_polymorphic_parameter_is_a_field() {
    on_big_stack(|| {
        let source = "App :: struct { marker: int; }\npost :: (app: *App, $handler: $H) {\n    handler();\n    app.marker = 1;\n}\nmain :: () {}\n";
        let session = open(source);

        eprintln!("TOK {:?}", session.semantic_tokens(&uri()).unwrap());
        eprintln!(
            "HOV {:?}",
            session.hover(
                &uri(),
                Position {
                    line: 3,
                    character: 9
                }
            )
        );
        assert_eq!(kind_at(&session, 3, 8), Some(SemanticTokenKind::Property));
    });
}

#[test]
fn an_operand_after_a_failed_one_has_the_same_color_whether_or_not_a_declaration_failed() {
    on_big_stack(|| {
        let line = "    assert(s.eof == MISSING && !s.eof);\n";
        let source =
            format!("Pipe :: struct {{ eof: bool; }}\nmain :: () {{\n    s: Pipe;\n{line}}}\n");
        let session = open(&source);

        assert_eq!(kind_at(&session, 3, 34), Some(SemanticTokenKind::Property));
        let source = format!(
            "Pipe :: struct {{ eof: bool; }}\nmain :: () {{\n    s: Pipe;\n{line}    x := missing;\n}}\n"
        );
        let session = open(&source);

        assert_eq!(kind_at(&session, 3, 34), Some(SemanticTokenKind::Property));
    });
}

#[test]
fn a_type_in_a_rejected_overload_header_hovers_with_its_layout_whether_or_not_it_is_called() {
    on_big_stack(|| {
        let head = "#scope_export Client :: struct { marker: int; }\nApp :: struct { marker: int; }\npost :: (client: *Client, payload: $V) {\n    #assert V == int \"rejected\";\n    client.marker = payload;\n}\npost :: (app: *App, $handler: $H) {\n    handler();\n    app.marker = 1;\n}\nhandler :: () {}\n";

        for call in ["    post(*app, handler);\n", ""] {
            let source = format!("{head}main :: () {{\n    app: App;\n{call}}}\n");
            let session = open(&source);
            let at = Position {
                line: 2,
                character: 19,
            };
            let hover = session.hover(&uri(), at).unwrap().expect("a hover");

            assert_eq!(
                hover.contents.value,
                "#scope_export Client :: struct { marker: s64; }\nsize 8, align 8"
            );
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
        let session = open(&source);
        let hover = |name: &str| {
            let at = position(&source, source.find(name).unwrap() + name.len() - 1);
            session.hover(&uri(), at).unwrap().map(|h| h.contents.value)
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
        let mut edited = open(before);
        let _ = edited.semantic_tokens(&uri());

        edited
            .change(
                &uri(),
                2,
                &[TextChange {
                    range: None,
                    range_length: None,
                    text: after.clone(),
                }],
            )
            .unwrap();
        let fresh = open(&after);

        assert_eq!(
            edited.semantic_tokens(&uri()).unwrap(),
            fresh.semantic_tokens(&uri()).unwrap()
        );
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
        let mut edited = open(before);

        let _ = edited.diagnostics(&uri());

        edited
            .change(
                &uri(),
                2,
                &[TextChange {
                    range: None,
                    range_length: None,
                    text: after.into(),
                }],
            )
            .unwrap();
        let fresh = open(after);

        assert_eq!(messages(&edited), messages(&fresh));
        // Neither import is used: with the error gone, the compile is complete and says so.
        assert_eq!(messages(&fresh).len(), 2, "{:?}", messages(&fresh));
    });
}

#[test]
fn signature_help_in_a_call_being_typed_leaves_its_import_unused_once_the_call_is_gone() {
    on_big_stack(|| {
        let head = "#import \"Basic\";\n#import \"Extensions/Variant\";\n\nmain :: () {\n";
        let typing = format!("{head}    v: Variant(s6\n}}\n");
        let gone = format!("{head}    \n}}\n");
        let mut edited = open(&typing);

        // Looking up the callee is the editor's question: the program makes no use of the import.
        let _ = edited
            .signature_help(
                &uri(),
                Position {
                    line: 4,
                    character: 16,
                },
            )
            .unwrap();

        edited
            .change(
                &uri(),
                2,
                &[TextChange {
                    range: None,
                    range_length: None,
                    text: gone.clone(),
                }],
            )
            .unwrap();
        let fresh = open(&gone);

        assert_eq!(messages(&edited), messages(&fresh));
        assert_eq!(messages(&fresh).len(), 2, "{:?}", messages(&fresh));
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
        let mut text = format!("{head}1){tail}");
        let mut session = open(&text);
        let _ = session.diagnostics(&uri());
        let _ = session.semantic_tokens(&uri());

        for (version, (next, cursor)) in steps.iter().enumerate() {
            if *next != text {
                let end = text.len().min(next.len());
                let start = (0..end)
                    .find(|&i| text.as_bytes()[i] != next.as_bytes()[i])
                    .unwrap_or(end);
                let removed = text.len() - next.len();

                session
                    .change(
                        &uri(),
                        version as i32 + 2,
                        &[TextChange {
                            range: Some(Range {
                                start: position(&text, start),
                                end: position(&text, start + removed),
                            }),
                            range_length: None,
                            text: String::new(),
                        }],
                    )
                    .unwrap();
                text.clone_from(next);
            }

            let _ = session.diagnostics(&uri());
            let _ = session.hover(&uri(), *cursor);
            let _ = session.definition(&uri(), *cursor);
            let _ = session.completion(&uri(), *cursor);
            let _ = session.signature_help(&uri(), *cursor);
        }

        let fresh = open(&text);
        let s32 = position(&text, text.find("s32").unwrap());

        assert_eq!(
            kind_at(&fresh, s32.line, s32.character),
            Some(SemanticTokenKind::Type),
            "{text}"
        );
        assert_eq!(
            kind_at(&session, s32.line, s32.character),
            kind_at(&fresh, s32.line, s32.character),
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
        let mut edited = open(before);

        let _ = edited.diagnostics(&uri());

        edited
            .change(
                &uri(),
                2,
                &[TextChange {
                    range: None,
                    range_length: None,
                    text: after.clone(),
                }],
            )
            .unwrap();
        let fresh = open(&after);

        assert_eq!(messages(&edited), messages(&fresh));
        assert!(messages(&fresh).len() > 3, "{:?}", messages(&fresh));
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
        let mut session = open(text);

        let _ = session.diagnostics(&uri());

        for (version, (from, to)) in [(close, after_close), (close, close)]
            .into_iter()
            .enumerate()
        {
            session
                .change(
                    &uri(),
                    version as i32 + 2,
                    &[TextChange {
                        range: Some(Range {
                            start: from,
                            end: to,
                        }),
                        range_length: None,
                        text: if version == 0 {
                            ""
                        } else {
                            ")"
                        }
                        .into(),
                    }],
                )
                .unwrap();
            let _ = session.diagnostics(&uri());
        }

        let fresh = open(text);
        let int = position(text, text.find("cast(int)").unwrap() + 5);

        assert_eq!(
            kind_at(&fresh, int.line, int.character),
            Some(SemanticTokenKind::Type)
        );
        assert_eq!(
            session.semantic_tokens(&uri()).unwrap(),
            fresh.semantic_tokens(&uri()).unwrap()
        );
    });
}

fn replace(session: &mut Session, version: i32, text: &str) {
    session
        .change(
            &uri(),
            version,
            &[TextChange {
                range: None,
                range_length: None,
                text: text.into(),
            }],
        )
        .unwrap();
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
        let mut edited = open(used);

        let _ = edited.diagnostics(&uri());

        replace(&mut edited, 2, broken);
        let _ = edited.diagnostics(&uri());

        replace(&mut edited, 3, gone);
        let now = edited.diagnostics(&uri()).unwrap();
        let fresh = open(gone).diagnostics(&uri()).unwrap();

        assert_eq!(now, fresh);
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
        let mut edited = open(before);

        let _ = edited.diagnostics(&uri());
        let _ = edited.semantic_tokens(&uri());

        replace(&mut edited, 2, after);
        let _ = edited.diagnostics(&uri());

        assert_eq!(
            edited.semantic_tokens(&uri()).unwrap(),
            open(after).semantic_tokens(&uri()).unwrap()
        );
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
        let mut edited = open(&before);

        let _ = edited.diagnostics(&uri());

        replace(&mut edited, 2, after);

        assert_eq!(
            edited.diagnostics(&uri()).unwrap(),
            open(after).diagnostics(&uri()).unwrap()
        );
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
        let mut edited = open(used);

        let _ = edited.diagnostics(&uri());

        replace(&mut edited, 2, broken);
        let _ = edited.diagnostics(&uri());

        replace(&mut edited, 3, gone);
        let _ = edited.diagnostics(&uri());

        replace(&mut edited, 4, used);

        assert_eq!(
            edited.diagnostics(&uri()).unwrap(),
            open(used).diagnostics(&uri()).unwrap()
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
        let mut s = open(&format!("{head}{tail}"));
        let _ = messages(&s);

        for end in 1..=typed.len() {
            let text = format!("{head}{}{tail}", &typed[..end]);

            s.change(
                &uri(),
                end as i32 + 1,
                &[TextChange {
                    range: None,
                    range_length: None,
                    text: text.clone(),
                }],
            )
            .unwrap();
            assert_eq!(messages(&s), messages(&open(&text)), "{text}");
        }

        let shown = messages(&s);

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
    let mut s = open(text);
    let found = messages(&s);

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("unknown identifier `missing`"),
        "{found:?}"
    );

    let renamed = text.replace("helper :: 1", "other :: 1");

    replace(&mut s, 2, &renamed);
    assert_eq!(messages(&s), messages(&open(&renamed)));
    assert_eq!(messages(&s).len(), 3, "{:?}", messages(&s));
}

/// A struct in a procedure body is laid out again when the type of its field goes, whether or not
/// the body uses the struct.
#[test]
fn a_struct_in_a_body_follows_the_type_its_field_names() {
    for used in ["", "    s: Local;\n"] {
        let text = format!(
            "Thing :: struct {{\n    x: int;\n}}\nmain :: () {{\n    Local :: struct {{\n        thing: Thing;\n    }}\n{used}}}\n"
        );
        let mut s = open(&text);

        let _ = messages(&s);
        let renamed = text.replace("Thing :: struct", "Other :: struct");

        replace(&mut s, 2, &renamed);
        assert_eq!(messages(&s), messages(&open(&renamed)), "{renamed}");
        assert!(
            messages(&s).iter().any(|m| m.contains("`Thing`")),
            "{:?}",
            messages(&s)
        );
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
        let mut edited = open(&text("(i: int) -> string { return \"\"; }"));

        let _ = messages(&edited);

        replace(&mut edited, 2, &after);
        let fresh = open(&after);

        assert_eq!(
            edited.semantic_tokens(&uri()).unwrap(),
            fresh.semantic_tokens(&uri()).unwrap()
        );
        assert_eq!(messages(&edited), messages(&fresh));
        assert!(
            messages(&fresh).iter().any(|m| m.contains("`missing`")),
            "{:?}",
            messages(&fresh)
        );
    });
}

#[test]
fn hover_on_a_foreign_library_name_keeps_its_scope_directive_after_typing() {
    on_big_stack(|| {
        let mut text = "release :: (p: *void) #foreign lib \"release\";\n\nmain :: () {\n    release(null);\n}\n\nlib :: #library \"c\";\n"
            .to_string();
        let mut session = open(&text);
        let at = text.find("lib \"").unwrap();
        let hover = |session: &Session, text: &str| {
            session
                .hover(&uri(), position(text, at))
                .unwrap()
                .map(|h| h.contents.value)
        };
        let before = hover(&session, &text);
        let end = text.len();
        let mut version = 1;

        type_in(&mut session, &mut text, end, "// a comm", &mut version);

        assert_eq!(before.as_deref(), Some("#scope_export lib :: #library"));
        assert_eq!(hover(&session, &text), hover(&open(&text), &text));
        assert_eq!(hover(&session, &text), before);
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
        let mut edited = open(&text("B.f();"));

        let _ = messages(&edited);

        replace(&mut edited, 2, &text(""));

        for session in [&edited, &open(&text("")), &open(&text("B.f();"))] {
            let messages = messages(session);

            for n in 1..=4 {
                let name = format!("module `Gone_{n}` not found");

                assert_eq!(
                    messages.iter().filter(|m| m.contains(&name)).count(),
                    1,
                    "{name}: {messages:#?}"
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
        let mut text = "#import \"Basic\";\n\nmain :: () {\n    double := (x: int) -> int {\n        return x * 2;\n        print(\"%\\n\", 1)\n    };\n    unused := 1;\n}\n"
            .to_string();
        let mut session = open(&text);
        let _ = session.diagnostics(&uri());
        let at = text.find("1)").unwrap() + 2;
        let mut version = 1;

        type_in(&mut session, &mut text, at, ";", &mut version);

        let fresh = open(&text);

        assert_eq!(messages(&session), messages(&fresh));
        assert_eq!(
            session.semantic_tokens(&uri()).unwrap(),
            fresh.semantic_tokens(&uri()).unwrap()
        );
        assert!(
            !messages(&session)
                .iter()
                .any(|m| m.contains("expected `;`")),
            "{:#?}",
            messages(&session)
        );
    });
}
