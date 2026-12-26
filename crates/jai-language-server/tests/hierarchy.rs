//! Call hierarchy and selection ranges.
use std::path::PathBuf;

use jai_language_server::{DocumentUri, JsonSession, Limits, Position, TextChange};
use serde_json::{Value, json};
use test_support::lsp::{at_offset, environment, open, text_in_range, uri};

const PROGRAM: &str = "leaf :: (n: int) -> int {
    return n + 1;
}
middle :: (n: int) -> int {
    a := leaf(n);
    b := leaf(a);
    return a + b;
}
other :: () -> int {
    return leaf(2) + middle(3);
}
main :: () {
    x := other();
    y := middle(x);
}
";

#[test]
fn prepares_the_procedure_at_a_declaration_or_a_use() {
    let s = open(PROGRAM);
    let at_decl = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "middle ::", 2))
        .unwrap();

    assert_eq!(at_decl.len(), 1);
    assert_eq!(at_decl[0].name, "middle");
    assert_eq!(at_decl[0].detail, "(n: int) -> int");
    assert_eq!(at_decl[0].selection_range.start.line, 3);
    assert_eq!(at_decl[0].range.start.line, 3);
    assert_eq!(at_decl[0].range.end.line, 7);
    let at_use = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "middle(x)", 2))
        .unwrap();

    assert_eq!(at_use, at_decl);
    // Not on a procedure.
    assert_eq!(
        s.prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "x := other", 0))
            .unwrap(),
        [] as [jai_language_server::CallHierarchyItem; 0]
    );
}

#[test]
fn lists_incoming_calls_with_their_sites() {
    let s = open(PROGRAM);
    let leaf = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "leaf ::", 1))
        .unwrap();
    let calls = s.incoming_calls(&leaf[0]).unwrap();
    let summary: Vec<(&str, usize)> = calls
        .iter()
        .map(|c| (c.item.name.as_str(), c.from_ranges.len()))
        .collect();

    assert_eq!(summary, [("middle", 2), ("other", 1)]);
    assert_eq!(calls[0].from_ranges[0].start.line, 4);
    assert_eq!(calls[0].from_ranges[1].start.line, 5);
    // `main` is called by no one.
    let main = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "main ::", 1))
        .unwrap();

    assert_eq!(
        s.incoming_calls(&main[0]).unwrap(),
        [] as [jai_language_server::CallHierarchyCall; 0]
    );
}

#[test]
fn lists_outgoing_calls_with_their_sites() {
    let s = open(PROGRAM);
    let other = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "other ::", 1))
        .unwrap();
    let calls = s.outgoing_calls(&other[0]).unwrap();
    let summary: Vec<(&str, usize)> = calls
        .iter()
        .map(|c| (c.item.name.as_str(), c.from_ranges.len()))
        .collect();

    assert_eq!(summary, [("leaf", 1), ("middle", 1)]);
    let main = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "main ::", 1))
        .unwrap();
    let names: Vec<_> = s
        .outgoing_calls(&main[0])
        .unwrap()
        .into_iter()
        .map(|c| c.item.name)
        .collect();

    assert_eq!(names, ["other", "middle"]);
    // A leaf calls nothing in this file.
    let leaf = s
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "leaf ::", 1))
        .unwrap();

    assert_eq!(
        s.outgoing_calls(&leaf[0]).unwrap(),
        [] as [jai_language_server::CallHierarchyCall; 0]
    );
}

#[test]
fn outgoing_calls_reach_into_modules() {
    let text = "#import \"Basic\";
helper :: () { print(\"hi\\n\"); }
main :: () { helper(); }
";
    let s = open(text);
    let main = s
        .prepare_call_hierarchy(&uri(), at_offset(text, "main ::", 1))
        .unwrap();
    let calls = s.outgoing_calls(&main[0]).unwrap();

    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].item.name, "helper");
    let helper = s.outgoing_calls(&calls[0].item).unwrap();

    assert_eq!(helper.len(), 1);
    assert_eq!(helper[0].item.name, "print");
    // A replaced library's private file layout is not the navigation contract.
    // Require an actual readable production-library destination and exact name range.
    let destination = DocumentUri::parse(&helper[0].item.uri).unwrap();
    let stdlib = jaic::canonicalize(test_support::repo::stdlib()).unwrap();

    assert!(
        jaic::canonicalize(destination.path())
            .unwrap()
            .starts_with(stdlib)
    );
    let source = s.source(&destination).expect("readable declaration");
    let range = helper[0].item.selection_range;

    assert_eq!(range.start.line, range.end.line);
    assert_eq!(text_in_range(&source, range), "print");
}

#[test]
fn call_hierarchy_survives_checks_of_other_open_documents() {
    let mut session = open(PROGRAM);

    session.defer_compiles(true);
    let others: Vec<_> = (0..8)
        .map(|n| DocumentUri::parse(&format!("file:///hierarchy-eviction/other{n}.jai")).unwrap())
        .collect();
    let other_text = format!("{}main :: () {{}}", "// padding\n".repeat(512));

    for other in &others {
        session.open(other.clone(), 1, other_text.clone()).unwrap();
    }

    session.diagnostics(&uri()).unwrap();

    for other in &others {
        session.diagnostics(other).unwrap();
    }

    let compiles = session.compile_counts().0;
    let leaf = session
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "leaf ::", 1))
        .unwrap();
    let incoming = session.incoming_calls(&leaf[0]).unwrap();

    assert_eq!(
        incoming
            .iter()
            .map(|call| call.item.name.as_str())
            .collect::<Vec<_>>(),
        ["middle", "other"]
    );
    let middle = session
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "middle ::", 1))
        .unwrap();
    let outgoing = session.outgoing_calls(&middle[0]).unwrap();

    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].item.name, "leaf");
    assert_eq!(outgoing[0].from_ranges.len(), 2);
    assert_eq!(session.compile_counts().0, compiles);
}

#[test]
fn resetting_caches_discards_retained_call_graphs() {
    let session = open(PROGRAM);

    session.defer_compiles(true);
    session.diagnostics(&uri()).unwrap();
    let leaf = session
        .prepare_call_hierarchy(&uri(), at_offset(PROGRAM, "leaf ::", 1))
        .unwrap();

    assert!(!session.incoming_calls(&leaf[0]).unwrap().is_empty());
    session.reset_caches();
    let compiles = session.compile_counts().0;

    assert!(session.incoming_calls(&leaf[0]).unwrap().is_empty());
    assert_eq!(session.compile_counts().0, compiles);
    session.diagnostics(&uri()).unwrap();
    assert!(!session.incoming_calls(&leaf[0]).unwrap().is_empty());
}

#[test]
fn changed_external_callees_wait_for_a_fresh_check() {
    let main = "#load \"callee.jai\";\nmain :: () { leaf(1); }\n";
    let callee = "leaf :: (n: int) -> int { return n; }\n";
    let mut session = open(main);
    let target =
        DocumentUri::from_path(&PathBuf::from(uri().path()).with_file_name("callee.jai")).unwrap();

    session.open(target.clone(), 1, callee.into()).unwrap();
    session.defer_compiles(true);
    session.diagnostics(&uri()).unwrap();
    let caller = session
        .prepare_call_hierarchy(&uri(), at_offset(main, "main ::", 1))
        .unwrap();

    assert_eq!(session.outgoing_calls(&caller[0]).unwrap().len(), 1);
    session
        .change(
            &target,
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: format!("\n{callee}"),
            }],
        )
        .unwrap();
    let compiles = session.compile_counts().0;

    assert!(session.outgoing_calls(&caller[0]).unwrap().is_empty());
    assert_eq!(session.compile_counts().0, compiles);
    session.diagnostics(&uri()).unwrap();
    let calls = session.outgoing_calls(&caller[0]).unwrap();

    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].item.name, "leaf");
    assert_eq!(calls[0].item.selection_range.start.line, 1);
}

#[test]
fn outgoing_calls_move_with_unchecked_edits_without_compiling() {
    let mut session = open(PROGRAM);

    session.publications();
    session.defer_compiles(true);
    let edited = format!("\n{PROGRAM}");

    session
        .change(
            &uri(),
            2,
            &[TextChange {
                range: None,
                range_length: None,
                text: edited.clone(),
            }],
        )
        .unwrap();
    let compiles = session.compile_counts().0;
    let middle = session
        .prepare_call_hierarchy(&uri(), at_offset(&edited, "middle ::", 1))
        .unwrap();
    let calls = session.outgoing_calls(&middle[0]).unwrap();

    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].item.name, "leaf");
    assert_eq!(calls[0].item.selection_range.start.line, 1);
    assert_eq!(calls[0].from_ranges.len(), 2);
    assert_eq!(calls[0].from_ranges[0].start.line, 5);
    assert_eq!(calls[0].from_ranges[1].start.line, 6);
    assert_eq!(session.compile_counts().0, compiles);
    assert!(session.compile_pending());
}

#[test]
fn outgoing_calls_omit_changed_calls_before_the_next_check() {
    for replacement in ["a := n;", "a := leaf(1);"] {
        let mut session = open(PROGRAM);

        session.publications();
        session.defer_compiles(true);
        let edited = PROGRAM.replace("a := leaf(n);", replacement);

        session
            .change(
                &uri(),
                2,
                &[TextChange {
                    range: None,
                    range_length: None,
                    text: edited.clone(),
                }],
            )
            .unwrap();
        let compiles = session.compile_counts().0;
        let middle = session
            .prepare_call_hierarchy(&uri(), at_offset(&edited, "middle ::", 1))
            .unwrap();
        let calls = session.outgoing_calls(&middle[0]).unwrap();

        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].item.name, "leaf");
        assert_eq!(calls[0].from_ranges.len(), 1);
        assert_eq!(calls[0].from_ranges[0].start.line, 5);
        assert_eq!(session.compile_counts().0, compiles);
        assert!(session.compile_pending());
    }
}

#[test]
fn a_check_after_an_edit_adds_and_removes_calls() {
    let mut s = open(PROGRAM);

    s.diagnostics(&uri()).unwrap();

    // One body changed, then a declaration added.
    let body = PROGRAM.replace("    y := middle(x);", "    y := leaf(x);");
    let declared = body.clone() + "late :: () { leaf(3); }\n";

    for (version, text, expected) in [
        (2, &body, vec!["middle", "other", "main"]),
        (3, &declared, vec!["middle", "other", "main", "late"]),
    ] {
        s.change(
            &uri(),
            version,
            &[TextChange {
                range: None,
                range_length: None,
                text: text.clone(),
            }],
        )
        .unwrap();
        s.diagnostics(&uri()).unwrap();

        let leaf = s
            .prepare_call_hierarchy(&uri(), at_offset(text, "leaf ::", 1))
            .unwrap();
        let callers: Vec<String> = s
            .incoming_calls(&leaf[0])
            .unwrap()
            .into_iter()
            .map(|c| c.item.name)
            .collect();

        assert_eq!(callers, expected);

        let middle = s
            .prepare_call_hierarchy(&uri(), at_offset(text, "middle ::", 1))
            .unwrap();

        assert_eq!(s.incoming_calls(&middle[0]).unwrap().len(), 1);
    }
}

#[test]
fn a_check_after_an_edit_finds_a_new_caller_in_another_open_file() {
    let main = "#load \"callee.jai\";\nmain :: () { }\n";
    let callee = "leaf :: (n: int) -> int { return n; }\n";
    let mut s = open(main);
    let target =
        DocumentUri::from_path(&PathBuf::from(uri().path()).with_file_name("callee.jai")).unwrap();

    s.open(target.clone(), 1, callee.into()).unwrap();
    s.diagnostics(&uri()).unwrap();
    s.diagnostics(&target).unwrap();
    s.change(
        &uri(),
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: main.replace("{ }", "{ leaf(1); }"),
        }],
    )
    .unwrap();
    s.diagnostics(&uri()).unwrap();

    let leaf = s
        .prepare_call_hierarchy(&target, at_offset(callee, "leaf ::", 1))
        .unwrap();
    let callers = s.incoming_calls(&leaf[0]).unwrap();

    assert_eq!(callers.len(), 1);
    assert_eq!(callers[0].item.name, "main");
}

#[test]
fn calls_of_nested_procedures_belong_to_them() {
    let text = "leaf :: () {}
outer :: () {
    inner :: () { leaf(); }
    inner();
}
";
    let s = open(text);
    let leaf = s
        .prepare_call_hierarchy(&uri(), at_offset(text, "leaf ::", 1))
        .unwrap();
    let callers: Vec<_> = s
        .incoming_calls(&leaf[0])
        .unwrap()
        .into_iter()
        .map(|c| c.item.name)
        .collect();

    assert_eq!(callers, ["inner"]);
    let outer = s
        .prepare_call_hierarchy(&uri(), at_offset(text, "outer ::", 1))
        .unwrap();
    let callees: Vec<_> = s
        .outgoing_calls(&outer[0])
        .unwrap()
        .into_iter()
        .map(|c| c.item.name)
        .collect();

    assert_eq!(callees, ["inner"]);
}

// The protocol

fn request(json: &mut JsonSession, id: u32, method: &str, params: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let out = json.handle_json(&message.to_string()).unwrap();
    // The answer to this request: the server's log lines may follow it.
    let answer = out
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).unwrap())
        .find(|m| m["id"] == id && m.get("method").is_none())
        .expect("an answer");

    answer["result"].clone()
}

#[test]
fn the_server_advertises_and_answers_the_requests() {
    let mut json = JsonSession::new(Limits::default(), environment());
    let init = request(&mut json, 1, "initialize", json!({}));

    assert_eq!(init["capabilities"]["callHierarchyProvider"], true);
    assert_eq!(init["capabilities"]["selectionRangeProvider"], true);
    let kinds = init["capabilities"]["codeActionProvider"]["codeActionKinds"]
        .as_array()
        .unwrap();

    for kind in ["refactor.extract", "refactor.inline", "refactor.rewrite"] {
        assert!(kinds.contains(&json!(kind)), "{kinds:?}");
    }

    json.handle_json(
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": uri().as_str(), "languageId": "jai", "version": 1, "text": PROGRAM}}})
        .to_string(),
    )
    .unwrap();
    let items = request(
        &mut json,
        2,
        "textDocument/prepareCallHierarchy",
        json!({"textDocument": {"uri": uri().as_str()}, "position": at_offset(PROGRAM, "leaf ::", 1)}),
    );

    assert_eq!(items[0]["name"], "leaf");
    assert_eq!(items[0]["kind"], 12);
    let incoming = request(
        &mut json,
        3,
        "callHierarchy/incomingCalls",
        json!({"item": items[0]}),
    );

    assert_eq!(incoming[0]["from"]["name"], "middle");
    assert_eq!(incoming[0]["fromRanges"].as_array().unwrap().len(), 2);
    let middle = request(
        &mut json,
        4,
        "textDocument/prepareCallHierarchy",
        json!({"textDocument": {"uri": uri().as_str()}, "position": at_offset(PROGRAM, "middle ::", 1)}),
    );
    let outgoing = request(
        &mut json,
        5,
        "callHierarchy/outgoingCalls",
        json!({"item": middle[0]}),
    );

    assert_eq!(outgoing[0]["to"]["name"], "leaf");
    let nothing = request(
        &mut json,
        6,
        "textDocument/prepareCallHierarchy",
        json!({"textDocument": {"uri": uri().as_str()}, "position": at_offset(PROGRAM, "x := other", 0)}),
    );

    assert!(nothing.is_null());
}

#[test]
fn a_diagnostics_pull_makes_a_cold_call_hierarchy_ready() {
    let mut json = JsonSession::new(Limits::default(), environment());

    json.defer_compiles(true);
    json.defer_publications(true);
    request(
        &mut json,
        1,
        "initialize",
        json!({"capabilities": {"textDocument": {"diagnostic": {}}}}),
    );
    json.handle_json(
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": uri().as_str(), "languageId": "jai", "version": 1, "text": PROGRAM}}})
        .to_string(),
    )
    .unwrap();
    let middle = request(
        &mut json,
        2,
        "textDocument/prepareCallHierarchy",
        json!({"textDocument": {"uri": uri().as_str()}, "position": at_offset(PROGRAM, "middle ::", 1)}),
    );
    let before = json.compile_counts().0;
    let cold = request(
        &mut json,
        3,
        "callHierarchy/outgoingCalls",
        json!({"item": middle[0]}),
    );

    assert_eq!(cold, json!([]));
    assert_eq!(json.compile_counts().0, before);
    let diagnostics = request(
        &mut json,
        4,
        "textDocument/diagnostic",
        json!({"textDocument": {"uri": uri().as_str()}}),
    );

    assert_eq!(diagnostics["kind"], "full");
    assert!(json.compile_counts().0 > before);
    let ready = request(
        &mut json,
        5,
        "callHierarchy/outgoingCalls",
        json!({"item": middle[0]}),
    );

    assert_eq!(ready[0]["to"]["name"], "leaf");
    assert_eq!(ready[0]["fromRanges"].as_array().unwrap().len(), 2);
}

// Selection ranges

const NESTED: &str = "compute :: (a: int, b: int) -> int {
    total := (a + b) * 2;
    if total > 10 {
        total -= scale(a, 3);
    }
    return total;
}
";

/// The text of each range from the innermost out.
fn chain(text: &str, position: Position) -> Vec<String> {
    let s = open(text);
    let mut selection = Some(s.selection_ranges(&uri(), &[position]).unwrap().remove(0));
    let mut out = Vec::new();

    while let Some(sel) = selection {
        out.push(text_in_range(text, sel.range));
        selection = sel.parent.map(|p| *p);
    }

    out
}

#[test]
fn selection_grows_from_the_token_to_the_file() {
    let chain = chain(NESTED, at_offset(NESTED, "a, 3", 0));

    assert_eq!(chain[0], "a");
    assert_eq!(chain[1], "scale(a, 3)");
    assert_eq!(chain[2], "total -= scale(a, 3);");
    // The block holds only that statement, so its text between braces is the same range.
    assert_eq!(chain[3], "{\n        total -= scale(a, 3);\n    }");
    assert!(chain[4].starts_with("if total > 10 {"), "{chain:?}");
    assert_eq!(chain.last().unwrap(), NESTED);

    // Every range holds the one before it.
    for pair in chain.windows(2) {
        assert!(pair[1].len() > pair[0].len(), "{chain:?}");
    }
}

#[test]
fn selection_steps_through_blocks_and_the_declaration() {
    let chain = chain(NESTED, at_offset(NESTED, "total > 10", 0));

    assert_eq!(chain[0], "total");
    assert_eq!(chain[1], "total > 10");
    assert!(chain.iter().any(|c| c.starts_with("if total > 10 {")));
    // The body between the braces, without them, then with them.
    let body = chain
        .iter()
        .position(|c| c.starts_with("total := (a + b) * 2;"))
        .unwrap();

    assert!(chain[body].ends_with("return total;"));
    assert!(chain[body + 1].starts_with('{') && chain[body + 1].ends_with('}'));
    assert!(
        chain[body + 2..]
            .iter()
            .any(|c| c.starts_with("compute :: ("))
    );
}

#[test]
fn selection_includes_parenthesized_operands_and_string_text() {
    let chain_a = chain(NESTED, at_offset(NESTED, "a + b", 0));

    assert_eq!(chain_a[0], "a");
    assert_eq!(chain_a[1], "a + b");
    assert!(chain_a.contains(&"(a + b) * 2".to_string()), "{chain_a:?}");
    let text = "main :: () {\n    s := \"hello world\";\n}\n";
    let c = chain(text, at_offset(text, "world", 1));

    assert!(c.contains(&"\"hello world\"".to_string()), "{c:?}");
    assert!(c.contains(&"hello world".to_string()), "{c:?}");
}

#[test]
fn selection_works_without_a_parse() {
    let text = "main :: () {\n    x := ;\n";
    let c = chain(text, at_offset(text, "x :=", 0));

    assert_eq!(c.first().unwrap(), "x");
    assert_eq!(c.last().unwrap(), text);
}

#[test]
fn selection_answers_every_position() {
    let s = open(NESTED);
    let positions = [
        at_offset(NESTED, "compute", 0),
        at_offset(NESTED, "return", 7),
    ];
    let ranges = s.selection_ranges(&uri(), &positions).unwrap();

    assert_eq!(ranges.len(), 2);
    let mut json = JsonSession::new(Limits::default(), environment());

    request(&mut json, 1, "initialize", json!({}));
    json.handle_json(
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {
            "uri": uri().as_str(), "languageId": "jai", "version": 1, "text": NESTED}}})
        .to_string(),
    )
    .unwrap();
    let wire = request(
        &mut json,
        2,
        "textDocument/selectionRange",
        json!({"textDocument": {"uri": uri().as_str()}, "positions": positions}),
    );

    assert_eq!(wire.as_array().unwrap().len(), 2);
    assert!(wire[0]["range"]["start"].is_object());
    assert!(wire[0]["parent"]["range"].is_object());
}
