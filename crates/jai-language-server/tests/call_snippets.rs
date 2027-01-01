//! Completion that inserts call parentheses and statement skeletons as snippets.
use serde_json::{Value, json};
use test_support::lsp::cursor;
use test_support::lsp::server::{Completion, Doc, Item, Server, Setup};

fn setup(snippets: bool, mode: &str) -> Setup {
    let setup = Setup::lean().settings(mode_settings(mode));

    if snippets {
        setup.snippets()
    } else {
        setup
    }
}

fn mode_settings(mode: &str) -> Value {
    json!({ "completion": { "callSnippets": mode } })
}

/// The completion list where `|` marks the cursor.
fn completion(setup: Setup, source: &str) -> Completion {
    let (text, at) = cursor(source);
    let (mut server, main) = setup.open(&text);

    server.completion(&main, at)
}

/// The completion item `label` where `|` marks the cursor, if it is offered.
fn item(setup: Setup, source: &str, label: &str) -> Option<Item> {
    completion(setup, source).find(label).cloned()
}

/// [`item`] for a snippet client with the default setting, and what accepting it writes when
/// that isn't the label.
fn inserted(source: &str, label: &str) -> Option<String> {
    item(setup(true, "addParentheses"), source, label).and_then(|i| i.insert)
}

const PROCEDURES: &str = "add :: (a: int, b: int) -> int { return a + b; }\n\
    now :: () -> int { return 1; }\n\
    greet :: (name: string, loud := false, rest: ..Any) {}\n\
    twice :: () {}\ntwice :: (n: int) {}\n\
    none_a :: () {}\nnone_a :: (flag: bool) {}\n\
    zero :: () {}\nzero :: () -> int { return 1; }\n";

fn body(statement: &str) -> String {
    format!("{PROCEDURES}main :: () {{\n    {statement}\n}}\n")
}

#[test]
fn a_procedure_with_parameters_puts_the_cursor_inside_the_parentheses() {
    let source = body("x := ad|");
    let add = item(setup(true, "addParentheses"), &source, "add").unwrap();

    assert_eq!(add.insert.as_deref(), Some("add($0)"), "{source}");
    assert!(add.snippet, "{source}: {add:?}");
    assert!(add.asks_signature_help, "{source}: {add:?}");
}

#[test]
fn a_parameterless_procedure_gets_empty_parentheses() {
    let source = body("x := no|");
    let now = item(setup(true, "addParentheses"), &source, "now").unwrap();

    assert_eq!(now.insert.as_deref(), Some("now()$0"), "{source}");
    assert!(!now.asks_signature_help, "{source}: {now:?}");
}

#[test]
fn overloads_are_empty_only_when_every_overload_is() {
    assert_eq!(inserted(&body("zer|"), "zero").as_deref(), Some("zero()$0"));
    assert_eq!(
        inserted(&body("twic|"), "twice").as_deref(),
        Some("twice($0)")
    );
}

#[test]
fn fill_arguments_adds_a_placeholder_for_each_required_parameter() {
    for (statement, label, expected) in [
        ("x := ad|", "add", "add(${1:a}, ${2:b})$0"),
        // Parameters with a default or `..` varargs are left for the caller.
        ("gre|", "greet", "greet(${1:name})$0"),
        // Overloads cannot name their arguments.
        ("twic|", "twice", "twice($0)"),
    ] {
        let found = item(setup(true, "fillArguments"), &body(statement), label).unwrap();

        assert_eq!(found.insert.as_deref(), Some(expected), "{statement}");
    }
}

#[test]
fn the_setting_none_and_a_client_without_snippets_leave_the_name_alone() {
    let source = body("x := ad|");

    assert_eq!(
        item(setup(true, "none"), &source, "add").unwrap().insert,
        None,
        "{source}"
    );
    let add = item(setup(false, "addParentheses"), &source, "add").unwrap();

    assert_eq!((add.insert, add.snippet), (None, false), "{source}");
}

#[test]
fn no_parentheses_where_the_procedure_is_a_value() {
    let negatives = [
        // Already called.
        ("ad|(1, 2);", "add"),
        ("ad| (1, 2);", "add"),
        // Naming it, not calling it.
        ("t := type_of(ad|);", "add"),
        ("t := type_info(ad|);", "add"),
        ("f := *ad|;", "add"),
        ("g :: ad|;", "add"),
        // Being declared.
        ("ad| :: 3;", "add"),
        ("ad| := 3;", "add"),
        // A type is written here.
        ("v: ad|;", "add"),
        ("f :: () -> ad|;", "add"),
    ];

    for (statement, label) in negatives {
        let text = body(statement);

        assert_eq!(inserted(&text, label), None, "{statement}");
    }

    // A global initialiser cannot call at run time.
    let global = format!("{PROCEDURES}handler := ad|;\nmain :: () {{}}\n");

    assert_eq!(inserted(&global, "add"), None, "{global}");
    let directive = body("#procedure_of_call ad|(1, 2);");

    assert_eq!(inserted(&directive, "add"), None, "{directive}");
}

#[test]
fn multiplication_is_not_an_address_of() {
    assert_eq!(
        inserted(&body("x := 2 * no|"), "now").as_deref(),
        Some("now()$0")
    );
    assert_eq!(
        inserted(&body("return ad|"), "add").as_deref(),
        Some("add($0)")
    );
}

#[test]
fn a_local_initialiser_still_calls() {
    assert_eq!(
        inserted(&body("x := no|"), "now").as_deref(),
        Some("now()$0")
    );
    assert_eq!(inserted(&body("ad|"), "add").as_deref(), Some("add($0)"));
}

#[test]
fn builtins_that_take_arguments_get_parentheses() {
    assert_eq!(
        inserted(&body("x := size_|"), "size_of").as_deref(),
        Some("size_of($0)")
    );
    // Inside another naming call the result is a type.
    assert_eq!(inserted(&body("x := type_of(size_|)"), "size_of"), None);
}

#[test]
fn named_arguments_and_paths_are_not_calls() {
    let source = "scale :: (factor: float, offset := 0.0) -> float { return factor; }\n\
        main :: () {\n    x := scale(fac|);\n}\n";
    let named = item(setup(true, "addParentheses"), source, "factor").unwrap();

    assert_eq!(named.insert.as_deref(), Some("factor = "), "{source}");
    assert!(!named.asks_signature_help, "{source}: {named:?}");
    let import = "#import \"Bas|\";\n";
    let basic = item(setup(true, "addParentheses"), import, "Basic");

    assert!(
        basic.as_ref().is_none_or(|i| !i.snippet),
        "{import}: {basic:?}"
    );
}

#[test]
fn statement_keywords_expand_to_a_skeleton() {
    let keyword = |snippets, source: &str, label| {
        item(setup(snippets, "addParentheses"), source, label).unwrap()
    };

    for (statement, label, expected) in [
        ("fo|", "for", Some("for ${1:iterable} {\n    $0\n}")),
        ("whi|", "while", Some("while ${1:condition} {\n    $0\n}")),
        // In an expression the keyword stays a word, and so does one in front of existing code.
        ("x := i|", "if", None),
        ("i| x == 1 {}", "if", None),
    ] {
        let found = keyword(true, &body(statement), label);

        assert_eq!(found.insert.as_deref(), expected, "{statement}");
    }

    let branch = keyword(true, &body("i|"), "if");

    assert!(branch.snippet, "{branch:?}");
    // Snippets are for clients that ask for them.
    assert_eq!(keyword(false, &body("fo|"), "for").insert, None);
}

#[test]
fn case_expands_only_inside_the_braces_of_an_if_on_a_value() {
    let source = "main :: () {\n    x := 1;\n    if x == {\n        ca|\n    }\n}\n";
    let case = item(setup(true, "addParentheses"), source, "case").unwrap();

    assert_eq!(
        case.insert.as_deref(),
        Some("case ${1:value};\n$0"),
        "{source}"
    );
    let elsewhere = item(setup(true, "addParentheses"), &body("ca|"), "case").unwrap();

    assert_eq!(elsewhere.insert, None);
}

/// `add` as the server sends it at the end of `ad`.
fn wire_add(server: &mut Server, main: &Doc) -> Item {
    server.completion(main, "    ad|\n").item("add").clone()
}

#[test]
fn the_wire_item_is_a_snippet_that_asks_for_parameter_hints() {
    let text = "add :: (a: int, b: int) -> int { return a + b; }\nmain :: () {\n    ad\n}\n";
    let (mut server, main) = Setup::lean().snippets().open(text);
    let add = wire_add(&mut server, &main);

    assert_eq!(add.sent()["textEdit"]["newText"], "add($0)", "{text}");
    assert_eq!(add.sent()["insertTextFormat"], 2, "{text}");
    assert_eq!(
        add.sent()["command"]["command"],
        "editor.action.triggerParameterHints",
        "{text}"
    );
    // The setting arrives with `workspace/didChangeConfiguration`.
    server.configure(mode_settings("fillArguments"));

    assert_eq!(
        wire_add(&mut server, &main).sent()["textEdit"]["newText"],
        "add(${1:a}, ${2:b})$0",
        "{text}"
    );
    server.configure(mode_settings("none"));
    let add = wire_add(&mut server, &main);

    assert_eq!(add.sent()["textEdit"]["newText"], "add", "{text}");
    assert!(add.sent().get("command").is_none(), "{text}: {add:?}");
}

#[test]
fn a_client_without_snippet_support_gets_plain_text() {
    let text = "add :: (a: int) {}\nmain :: () {\n    ad\n}\n";
    let (mut server, main) = Setup::lean().open(text);
    let add = wire_add(&mut server, &main);

    assert_eq!(add.sent()["textEdit"]["newText"], "add", "{text}");
    assert!(
        add.sent().get("insertTextFormat").is_none(),
        "{text}: {add:?}"
    );
}

#[test]
fn an_auto_import_is_inserted_as_a_call_too() {
    let source = "main :: () {\n    prin|\n}\n";
    let print = item(Setup::stdlib().snippets(), source, "print").unwrap();

    assert!(!print.additional_edits.is_empty(), "{print:?}");
    assert_eq!(print.insert.as_deref(), Some("print($0)"), "{source}");
}

/// The labels starting with `prefix` of the items that write something other than the label.
fn labels(snippets: bool, source: &str, prefix: &str) -> Vec<String> {
    completion(setup(snippets, "addParentheses"), source)
        .items
        .into_iter()
        .filter(|i| i.label.starts_with(prefix) && i.insert.is_some())
        .map(|i| i.label)
        .collect()
}

#[test]
fn postfix_templates_replace_the_receiver_and_the_word() {
    let source = "main :: () {\n    flag := true;\n    flag.i|\n}\n";
    let item = item(setup(true, "addParentheses"), source, "if").unwrap();

    assert_eq!(
        item.insert.as_deref(),
        Some("if flag {\n    $0\n}"),
        "{source}"
    );
    assert_eq!(item.filter_text.as_deref(), Some("flag.if"), "{source}");
    let range = item.replace.unwrap();

    assert_eq!(
        (range.start.line, range.start.character, range.end.character),
        (2, 4, 10),
        "{source}"
    );
}

#[test]
fn statement_postfixes_stay_out_of_expressions() {
    let statement = "main :: () {\n    flag := true;\n    flag.|\n}\n";
    let all = labels(true, statement, "");

    for want in ["if", "while", "for", "return", "not", "ref"] {
        assert!(all.iter().any(|l| l == want), "{want} in {all:?}");
    }

    let expression = "main :: () {\n    flag := true;\n    other := flag.|\n}\n";

    assert_eq!(labels(true, expression, ""), ["not", "ref"], "{expression}");
}

#[test]
fn postfix_templates_need_a_value_receiver_and_a_snippet_client() {
    // A type's members are its constants, not something to wrap.
    let ty = "Vec :: struct { x: int; }\nmain :: () {\n    Vec.|\n}\n";
    let found = labels(true, ty, "");

    assert!(found.is_empty(), "{ty}: {found:?}");
    // A call's result is a value.
    let call = "make :: () -> bool { return true; }\nmain :: () {\n    make().|\n}\n";
    let found = labels(true, call, "");

    assert!(found.contains(&"if".to_owned()), "{call}: {found:?}");
    let source = "main :: () {\n    flag := true;\n    flag.|\n}\n";
    let found = labels(false, source, "");

    assert!(found.is_empty(), "{source}: {found:?}");
}

fn long_procedure() -> String {
    let body = "    x := 1;\n".repeat(30);
    format!("big :: () {{\n{body}}}\n\nshort :: () {{\n    y := 2;\n}}\n")
}

fn closing_labels(server: &mut Server, doc: &Doc) -> Vec<(u32, String)> {
    server
        .inlay_hints(doc)
        .into_iter()
        .filter(|(_, label)| label.starts_with("// "))
        .map(|(position, label)| (position.line, label))
        .collect()
}

fn closing_setting(lines: u32) -> Value {
    json!({ "inlayHints": { "closingBraceMinLines": lines } })
}

#[test]
fn a_long_procedure_names_its_closing_brace() {
    let text = long_procedure();
    let (mut server, main) = setup(false, "addParentheses").open(&text);

    assert_eq!(
        closing_labels(&mut server, &main),
        [(31, "// big".to_owned())],
        "{text}"
    );
    // The threshold is a setting, and 0 turns the hints off.
    server.configure(closing_setting(3));
    let labels = closing_labels(&mut server, &main);

    assert_eq!(labels.len(), 2, "{labels:?}");
    server.configure(closing_setting(0));
    let labels = closing_labels(&mut server, &main);

    assert!(labels.is_empty(), "{labels:?}");
}

#[test]
fn long_structs_and_enums_name_their_closing_brace_too() {
    let fields = "    field: int;\n".repeat(30);
    let members = "    MEMBER;\n".repeat(30);
    let text = format!(
        "Big :: struct {{\n{fields}}}\n\nKinds :: enum {{\n{members}}}\n\nSmall :: struct {{\n    x: int;\n}}\n"
    );
    let (mut server, main) = setup(false, "addParentheses").open(&text);

    assert_eq!(
        closing_labels(&mut server, &main),
        [(31, "// Big".to_owned()), (64, "// Kinds".to_owned())],
        "{text}"
    );
}

#[test]
fn the_closing_brace_setting_arrives_over_the_protocol() {
    let (mut server, main) = Setup::lean()
        .settings(closing_setting(0))
        .open(&long_procedure());
    let off = server.inlay_hints(&main);

    assert!(
        !off.iter().any(|(_, label)| label.contains("// big")),
        "{off:?}"
    );
    server.configure(closing_setting(25));
    let on = server.inlay_hints(&main);

    assert!(
        on.iter().any(|(_, label)| label.contains("// big")),
        "{on:?}"
    );
}
