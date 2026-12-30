//! Several type-checker errors per document, and pull diagnostics.
use jai_language_server::{DiagnosticCode, JsonSession, Limits, Session};
use test_support::lsp::{at_nth, environment, session, uri};

const TWO_BODIES: &str = r#"#import "Basic";
first :: () { x: int = "hello"; }
second :: () { y: string = 5; }
fine :: () { z := 1 + 2; print("%\n", z); }
Broken :: struct { field: Nope; }
user :: (b: Broken) { b.field = 1; }
main :: () { first(); second(); fine(); }
"#;

fn checks(s: &Session) -> Vec<(u32, String)> {
    s.diagnostics(&uri())
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| (d.range.start.line, d.message))
        .collect()
}

#[test]
fn independent_errors_are_all_reported() {
    let mut s = session();

    s.open(uri(), 1, TWO_BODIES.into()).unwrap();
    let found = checks(&s);
    let mut lines: Vec<u32> = found.iter().map(|(l, _)| *l).collect();

    lines.sort_unstable();
    lines.dedup();
    assert_eq!(lines, [1, 2, 4], "{found:?}");
}

const FAILED_INITIALIZER: &str = r#"#import "Basic";
helper :: () {
    owner := Nope.make();
    size := owner.count + 1;
    print("%\n", size);
    typed : Missing = 3;
    print("%\n", typed);
}
main :: () { helper(); }
"#;

#[test]
fn a_declaration_whose_initializer_fails_still_declares_its_name() {
    let mut s = session();

    s.open(uri(), 1, FAILED_INITIALIZER.into()).unwrap();
    let found = checks(&s);

    assert!(
        found.iter().all(|(_, m)| !m.contains("`owner`")
            && !m.contains("`size`")
            && !m.contains("`typed`")),
        "{found:?}"
    );
    let mut lines: Vec<u32> = found.iter().map(|(l, _)| *l).collect();

    lines.dedup();
    assert_eq!(lines, [2, 5], "{found:?}");
}

// The first `return` writes the unnamed result and then fails on `b`.
const FAILED_RETURN: &str = r#"two :: () -> (int, b: int) {
    return 1, b = "two";
}
main :: () { x, y := two(); }
"#;

#[test]
fn a_failed_return_leaves_the_next_one_to_report_its_own_error() {
    let both = FAILED_RETURN.replace("\"two\";\n", "\"two\";\n    return b = 2;\n");
    let alone = FAILED_RETURN.replace("return 1, b = \"two\";", "return b = 2;");
    let found = |text: String| {
        let mut s = session();

        s.open(uri(), 1, text).unwrap();
        checks(&s)
    };
    let alone = found(alone);
    let together = found(both);

    let [(1, missing)] = &alone[..] else {
        panic!("{alone:?}");
    };

    assert!(
        missing.starts_with("missing return value 1 of 2"),
        "{missing}"
    );
    assert_eq!(together.len(), 2, "{together:?}");
    assert_eq!(together[1], (2, missing.clone()), "{together:?}");
}

fn messages(json: &mut JsonSession, message: serde_json::Value) -> Vec<serde_json::Value> {
    json.handle_json(&message.to_string())
        .unwrap()
        .iter()
        .map(|m| serde_json::from_str(m).unwrap())
        .collect()
}

fn initialized(capabilities: serde_json::Value) -> (JsonSession, serde_json::Value) {
    let mut json = JsonSession::new(Limits::default(), environment());
    let init = messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"capabilities": capabilities}}),
    );

    (json, init[0]["result"]["capabilities"].clone())
}

fn open(json: &mut JsonSession, text: &str) -> Vec<serde_json::Value> {
    messages(
        json,
        serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri().as_str(), "languageId": "jai", "version": 1, "text": text}}}),
    )
}

#[test]
fn pull_diagnostics_replace_pushed_ones_for_clients_that_pull() {
    let (mut json, capabilities) = initialized(serde_json::json!({
        "textDocument": {"diagnostic": {"dynamicRegistration": false}},
        "workspace": {"diagnostics": {"refreshSupport": true}}
    }));

    assert_eq!(
        capabilities["diagnosticProvider"]["workspaceDiagnostics"],
        true
    );
    // Nothing is pushed to a client that pulls.
    assert_eq!(open(&mut json, TWO_BODIES), [] as [serde_json::Value; 0]);
    let report = &messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": uri().as_str()}}}),
    )[0]["result"];

    assert_eq!(report["kind"], "full");
    let lines: std::collections::BTreeSet<u64> = report["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["range"]["start"]["line"].as_u64().unwrap())
        .collect();

    assert_eq!(lines, [1, 2, 4].into());
    // The same result id: nothing changed.
    let again = &messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": uri().as_str()}, "previousResultId": report["resultId"]}}),
    )[0]["result"];

    assert_eq!(again["kind"], "unchanged");
    // The workspace report covers the open documents.
    let workspace = &messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "workspace/diagnostic",
            "params": {"previousResultIds": []}}),
    )[0]["result"];

    assert_eq!(workspace["items"][0]["uri"], uri().as_str());
    assert_eq!(workspace["items"][0]["kind"], "full");
    assert_eq!(workspace["items"][0]["version"], 1);
    // A change to the settings asks the client to pull again; its answer is ignored.
    let refresh = messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "method": "workspace/didChangeConfiguration",
            "params": {"settings": {}}}),
    );

    assert_eq!(refresh[0]["method"], "workspace/diagnostic/refresh");
    let answer = serde_json::json!({"jsonrpc": "2.0", "id": refresh[0]["id"], "result": null});

    assert_eq!(messages(&mut json, answer), [] as [serde_json::Value; 0]);
}

#[test]
fn clients_that_do_not_pull_get_pushed_diagnostics() {
    let (mut json, capabilities) = initialized(serde_json::json!({}));

    assert!(capabilities.get("diagnosticProvider").is_none());
    let published = open(&mut json, TWO_BODIES);

    assert_eq!(published[0]["method"], "textDocument/publishDiagnostics");
    let request = messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": uri().as_str()}}}),
    );

    assert_eq!(request[0]["error"]["code"], -32601);
}

#[test]
fn a_clean_program_has_no_check_errors() {
    let mut s = session();
    let text = "#import \"Basic\";\nmain :: () { print(\"hi\\n\"); }\n";

    s.open(uri(), 1, text.into()).unwrap();
    assert_eq!(checks(&s), [] as [(u32, std::string::String); 0]);
}

/// Declarations from an inserted `#code` value or string are visible to the statements
/// after the `#insert`, so they are not reported as unresolved.
#[test]
fn inserted_declarations_resolve_in_the_inserting_scope() {
    let mut s = session();
    let text = "#import \"Basic\";\nmain :: () {\n    a :: #code b := 2;\n    #insert a;\n    #insert \"c := b + 1; d := c;\";\n    print(\"b: % %\\n\", b, d);\n}\n";

    s.open(uri(), 1, text.into()).unwrap();
    assert!(checks(&s).is_empty(), "{:?}", checks(&s));
}

/// A print whose format string and arguments disagree is a compiler warning: it shows as a
/// warning at the call, and no error.
#[test]
fn a_format_argument_count_mismatch_is_a_warning() {
    let mut s = session();
    let text = "#import \"Basic\";\nmain :: () {\n    print(\"done\\n\", 1);\n}\n";

    s.open(uri(), 1, text.into()).unwrap();
    let found: Vec<_> = s
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .collect();

    assert_eq!(found.len(), 1, "{found:?}");
    // The compiler's warning is the only report: the editor adds none of its own.
    assert_eq!(s.diagnostics(&uri()).unwrap().len(), 1);
    assert_eq!(
        found[0].severity,
        jai_language_server::DiagnosticSeverity::Warning
    );
    assert_eq!(found[0].range.start.line, 2);
    assert!(
        found[0]
            .message
            .contains("incorrect number of arguments supplied to `print`")
    );
}

#[test]
fn a_bad_char_literal_is_reported_on_the_string_and_keeps_its_declaration() {
    let mut s = session();
    let text = "#import \"Basic\";\nmain :: () {\n    letter := #char \"Af\";\n    print(\"%\\n\", letter);\n}\n";

    s.open(uri(), 1, text.into()).unwrap();
    let found: Vec<_> = s
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        .map(|d| (d.range.start.line, d.range.start.character, d.message))
        .collect();

    assert_eq!(
        found,
        [(
            2,
            20,
            "`#char` needs a string of exactly one character, found 2 bytes".to_string()
        )],
        "{found:?}"
    );
}

#[test]
fn a_literal_with_a_bad_value_keeps_its_declaration() {
    for (line, at, message) in [
        ("value := \"a\\qb\";", 15, "unknown escape sequence '\\q'"),
        (
            "value := 999999999999999999999999999999999999999999;",
            13,
            "integer literal is too big: integer literals must fit in 128 bits",
        ),
        ("value := 0x;", 13, "expected digits after `0x`"),
    ] {
        let mut s = session();
        let text = format!(
            "#import \"Basic\";\nmain :: () {{\n    {line}\n    print(\"%\\n\", value);\n}}\n"
        );

        s.open(uri(), 1, text).unwrap();
        let found: Vec<_> = s
            .diagnostics(&uri())
            .unwrap()
            .into_iter()
            .map(|d| (d.range.start.line, d.range.start.character, d.message))
            .collect();

        assert_eq!(found, [(2, at, message.to_string())], "{line}");
    }
}

/// A document of many unterminated statements: the compiler repeats none of the parser's
/// errors, and finding that out stays linear in their number (no scan of every syntax
/// error for each finding).
#[test]
fn the_compiler_does_not_repeat_the_parsers_errors_in_a_broken_document() {
    let text = format!("main :: () {{\n{}}}\n", "    x := 1\n".repeat(400));
    let mut s = session();

    s.open(uri(), 1, text).unwrap();
    let found = s.diagnostics(&uri()).unwrap();
    let syntax: jaic::fxhash::HashSet<_> = found
        .iter()
        .filter(|d| matches!(d.code, DiagnosticCode::Lexer | DiagnosticCode::Parser))
        .map(|d| (d.range.start, d.message.clone()))
        .collect();

    assert!(syntax.len() >= 400, "{} syntax errors", syntax.len());

    for d in found.iter().filter(|d| d.code == DiagnosticCode::Check) {
        assert!(
            !syntax.contains(&(d.range.start, d.message.clone())),
            "{d:?}"
        );
    }
}

const POLYMORPH_ERROR: &str = r#"#import "Basic";
find :: (table: [] $T, name: string) -> T, bool {
    for table if it.name == name return it, true;
    return .{}, false;
}
main :: () {
    print("%\n", find(int.[1, 2, 3], "two"));
}
"#;

/// The diagnostics in a message: a push, or the items of a pull's report.
fn wire_diagnostics(message: &serde_json::Value) -> Vec<serde_json::Value> {
    let items = if message["method"] == "textDocument/publishDiagnostics" {
        &message["params"]["diagnostics"]
    } else {
        &message["result"]["items"]
    };

    items.as_array().unwrap().clone()
}

/// The located note of an error is also a hint at its own place, which reads on its own and
/// points back at the error; the error keeps the note as related information.
fn assert_note_hint(diagnostics: &[serde_json::Value]) {
    let call = at_nth(POLYMORPH_ERROR, "find(int", 0, 0);
    let error = diagnostics
        .iter()
        .find(|d| d["severity"] == 1)
        .unwrap_or_else(|| panic!("{diagnostics:#?}"));
    let notes: Vec<_> = diagnostics
        .iter()
        .filter(|d| d["data"]["related"] == true)
        .collect();

    assert_eq!(error["range"]["start"]["line"], 2, "{error}");
    assert!(error.get("data").is_none(), "{error}");
    assert_eq!(
        error["relatedInformation"][0]["location"]["range"]["start"],
        serde_json::to_value(call).unwrap(),
        "{error}"
    );
    assert_eq!(notes.len(), 1, "{diagnostics:#?}");
    let note = notes[0];

    assert_eq!(note["severity"], 4);
    assert_eq!(note["code"], error["code"]);
    assert_eq!(note["source"], error["source"]);
    assert_eq!(
        note["range"],
        error["relatedInformation"][0]["location"]["range"]
    );
    let message = note["message"].as_str().unwrap();

    assert!(message.contains("instantiated here"), "{message}");
    assert!(
        message.starts_with("`find` is instantiated here"),
        "{message}"
    );
    // The whole error, its unlocated notes too.
    assert!(
        message.contains("\nerror: type `s64` has no member `name`\nnote: "),
        "{message}"
    );
    assert_eq!(
        note["relatedInformation"][0]["location"]["uri"],
        uri().as_str()
    );
    assert_eq!(
        note["relatedInformation"][0]["location"]["range"],
        error["range"]
    );
}

#[test]
fn a_located_note_is_also_a_hint_at_its_place_when_pushed() {
    let (mut json, _) = initialized(serde_json::json!({}));
    let published = open(&mut json, POLYMORPH_ERROR);
    let message = published
        .iter()
        .rfind(|m| m["params"]["uri"] == uri().as_str())
        .unwrap();

    assert_note_hint(&wire_diagnostics(message));
}

#[test]
fn a_located_note_is_also_a_hint_at_its_place_when_pulled() {
    let (mut json, _) = initialized(serde_json::json!({
        "textDocument": {"diagnostic": {"dynamicRegistration": false}}
    }));

    open(&mut json, POLYMORPH_ERROR);
    let report = messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": uri().as_str()}}}),
    );

    assert_note_hint(&wire_diagnostics(&report[0]));
}

#[test]
fn a_pull_after_an_edit_is_answered_without_the_new_lints_and_the_lints_follow_a_refresh() {
    let (mut json, _) = initialized(serde_json::json!({
        "textDocument": {"diagnostic": {"dynamicRegistration": false}},
        "workspace": {"diagnostics": {"refreshSupport": true}}
    }));
    let text = "main :: () {\n    count := 1;\n    print(\"%\\n\", count);\n}\n";
    let edited = text.replace("count := 1;", "count := 1;\n    count = count;");
    let pull = |json: &mut JsonSession, id: u64| {
        messages(
            json,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/diagnostic",
                "params": {"textDocument": {"uri": uri().as_str()}}}),
        )[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["source"] == "jailint")
            .count()
    };

    open(&mut json, text);
    assert_eq!(pull(&mut json, 2), 0);
    messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri().as_str(), "version": 2},
            "contentChanges": [{"text": edited}]}}),
    );
    // The compile's answer does not wait for the lints of the edited text.
    assert_eq!(pull(&mut json, 3), 0);
    assert!(json.lints_pending());
    let out = json.flush_lints_unless_interrupted().unwrap();

    assert!(
        out.iter()
            .any(|m| m.contains("workspace/diagnostic/refresh")),
        "{out:?}"
    );
    assert_eq!(pull(&mut json, 4), 1);
}

/// A pull client asked for the workspace's reports before the build metaprogram of the open
/// entry ran. The pull of a file the metaprogram adds runs it, and the report of the program
/// is stored then: the client is told to fetch again.
#[test]
fn a_report_stored_while_a_document_is_pulled_asks_the_client_to_fetch_again() {
    let dir = test_support::lsp::project(
        "stored-on-pull",
        &[
            (
                "build.jai",
                "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
                 set_build_options_dc(.{do_output = false});\n    \
                 w := compiler_create_workspace(\"app\");\n    \
                 options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
                 set_build_options(options, w);\n    add_build_file(tprint(\"%.jai\", \"main\"), w);\n}\n",
            ),
            (
                "main.jai",
                "#load \"other.jai\";\nmain :: () { other(); }\n",
            ),
            ("other.jai", "other :: () { x: int = \"text\"; }\n"),
            ("jacket.toml", "[project]\nentry = [\"build.jai\"]\n"),
        ],
    );
    let root = test_support::lsp::uri_of(dir.path());
    let main = test_support::lsp::uri_of(&dir.join("main.jai"));
    let mut json = JsonSession::new(Limits::default(), environment());
    let initialize = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"rootUri": root.as_str(), "capabilities": {
            "textDocument": {"diagnostic": {}},
            "workspace": {"diagnostics": {"refreshSupport": true}}}}});

    json.defer_publications(true);
    messages(&mut json, initialize);
    messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );
    messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params":
            {"textDocument": {"uri": main.as_str(), "languageId": "jai", "version": 1,
                "text": std::fs::read_to_string(dir.join("main.jai")).unwrap()}}}),
    );
    let workspace = |json: &mut JsonSession, id: u32| {
        messages(
            json,
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "workspace/diagnostic",
                "params": {"previousResultIds": []}}),
        )
    };
    let before = serde_json::to_string(&workspace(&mut json, 2)).unwrap();

    assert!(!before.contains("other.jai"), "{before}");
    let mut told = messages(
        &mut json,
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "textDocument/diagnostic",
            "params": {"textDocument": {"uri": main.as_str()}}}),
    );

    // One step of the editor's loop when input is quiet: it finds the program's report stored
    // already and nothing else to change, and ends the indexing. The client is told there, not
    // only if the lints of closed files that follow have something to tell it.
    for text in json.background_work().unwrap() {
        told.push(serde_json::from_str(&text).unwrap());
    }

    let after = serde_json::to_string(&workspace(&mut json, 4)).unwrap();

    assert!(after.contains("other.jai"), "{after}");
    assert!(
        told.iter()
            .any(|m| m["method"] == "workspace/diagnostic/refresh"),
        "{told:?}"
    );
}

#[test]
fn a_struct_that_compile_time_code_described_too_early_has_no_error() {
    // The table made for the size of `Sized` reaches `Holder` through `Plain`, before `Sized` is
    // laid out.
    let session = test_support::lsp::open(
        "#import \"Basic\";\n#import \"Compiler\";\n\ncount_types :: () -> int {\n    found := 0;\n    for get_type_table()  found += 1;\n    return found;\n}\n\nPlain :: struct {\n    later: *Holder;\n}\n\nSized :: struct {\n    data: [#run min(count_types(), 4)] u8;\n}\n\nHolder :: struct {\n    inner: Sized;\n}\n\nmain :: () {\n    plain: Plain;\n    holder: Holder;\n    print(\"% %\\n\", size_of(Holder), plain.later);\n}\n",
    );
    let found = session.diagnostics(&test_support::lsp::uri()).unwrap();

    assert!(
        found.iter().all(|d| !d.message.contains("contains itself")),
        "{found:?}"
    );
}
