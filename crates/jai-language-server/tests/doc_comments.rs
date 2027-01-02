//! Doc comments: hover, completion, signature help and intra-doc links, against the
//! repository's stdlib.
use jai_language_server::SemanticTokenKind as K;
use serde_json::json;
use test_support::TempDir;
use test_support::lsp::server::{Change, Doc, Expect, Server, Setup};

/// `name` in `/lsp-test`, on the current drive on Windows: a client sends URIs that have one,
/// and the server writes the drive into its links.
fn in_folder(name: &str) -> String {
    let path = std::path::absolute(format!("/lsp-test/{name}")).unwrap();

    path.to_str().unwrap().to_owned()
}

/// A client that takes Markdown in hovers and signature help.
fn markdown_client() -> Server {
    Setup::stdlib()
        .capabilities(json!({ "textDocument": {
            "hover": { "contentFormat": ["markdown"] },
            "signatureHelp": { "signatureInformation": { "documentationFormat": ["markdown"] } },
        } }))
        .start()
}

/// [`markdown_client`] with `text` open.
fn markdown(text: &str) -> (Server, Doc) {
    let mut server = markdown_client();
    let doc = server.open(&in_folder("main.jai"), text);

    (server, doc)
}

/// A client that takes plain text only, with `text` open.
fn plain(text: &str) -> (Server, Doc) {
    let mut server = Setup::stdlib().start();
    let doc = server.open(&in_folder("main.jai"), text);

    (server, doc)
}

/// The 1-based line of the first line containing `marker`.
fn line_of(text: &str, marker: &str) -> usize {
    text.lines().position(|l| l.contains(marker)).unwrap() + 1
}

const PROGRAM: &str = r#"#import "Basic";

// A point on the screen.
//
// ```
// p: Point;
// ```
Point :: struct {
    x: int; // Horizontal position.
    // Vertical position, like [Point.x].
    y: int;
}

// The ways to move.
Mode :: enum {
    // Do nothing.
    IDLE;
    RUNNING; // Keep going.
}

/// Scales a [Point] by a factor, starting from [`Mode.IDLE`].
///
/// - p: the point to scale
/// - `factor` — how much to scale by
/// - not_a_parameter: ignored
scale :: (
    p: Point,
    factor: int,
    // Printed when set.
    verbose := false,
) -> Point {
    return .{ p.x * factor, p.y * factor };
}

// Adds integers.
add :: (a: int, b: int) -> int { return a + b; }

// Adds floats.
add :: (a: float, b: float) -> float { return a + b; }

/* Block docs
 * for the runner.
 */
run :: () {
    point: Point;
    scaled := scale(point, 2);
    sum := add(1, 2);
    mode := Mode.IDLE;
    print("%\n", scaled.x + sum);
    nothing(1);
}

nothing :: (value: int) {}
"#;

#[test]
fn hover_shows_the_docs_of_procedures_structs_fields_and_members() {
    let (mut server, main) = markdown(PROGRAM);

    server.hover(&main, "scal|e(point").check(&[
        Expect::StartsWith("```jai\n#scope_export scale :: ("),
        Expect::Has("Scales a "),
    ]);

    for (cursor, expected) in [
        ("point: Po|int", "A point on the screen."),
        ("scaled.x|", "Horizontal position."),
        ("p.y| *", "Vertical position"),
        ("Mode.IDL|E;", "Do nothing."),
        ("RUNNI|NG", "Keep going."),
        ("ru|n :: ", "Block docs\nfor the runner."),
    ] {
        server.hover(&main, cursor).check(&[Expect::Has(expected)]);
    }
}

#[test]
fn plain_text_clients_get_the_comment_as_written() {
    let (mut server, main) = plain(PROGRAM);

    server.hover(&main, "point: Po|int").check(&[
        Expect::Has("A point on the screen."),
        Expect::Has("```\np: Point;\n```"),
    ]);
}

#[test]
fn untagged_fences_are_jai() {
    let (mut server, main) = markdown(PROGRAM);

    server
        .hover(&main, "point: Po|int")
        .check(&[Expect::Has("```jai\np: Point;\n```")]);
}

#[test]
fn each_overload_shows_its_own_docs() {
    let (mut server, main) = markdown(PROGRAM);
    let hover = server.hover(&main, "ad|d(1").text;
    let ints = hover.find("Adds integers.").expect(&hover);
    let floats = hover.find("Adds floats.").expect(&hover);

    assert!(hover.find("add :: (a: int").unwrap() < ints, "{hover}");
    assert!(ints < hover.find("add :: (a: float").unwrap(), "{hover}");
    assert!(hover.find("add :: (a: float").unwrap() < floats, "{hover}");
}

#[test]
fn parameters_have_docs_from_the_list_or_their_own_comments() {
    let (mut server, main) = markdown(PROGRAM);

    for (cursor, expected) in [
        ("p.x * fact|or", "how much to scale by"),
        ("    |p: Point", "the point to scale"),
        ("verbos|e := false", "Printed when set."),
    ] {
        server.hover(&main, cursor).check(&[Expect::Has(expected)]);
    }
}

#[test]
fn signature_help_documents_the_active_parameter() {
    let (mut server, main) = markdown(PROGRAM);
    let help = server
        .signature_help(&main, "scale(point, |")
        .expect("signature help");

    assert_eq!(help.active_parameter, 1);
    let signature = &help.signatures[help.active_signature];

    assert!(
        signature
            .documentation
            .as_deref()
            .unwrap()
            .contains("Scales a "),
        "{signature:?}"
    );
    assert_eq!(
        signature.parameter_docs[0].as_deref(),
        Some("the point to scale")
    );
    assert_eq!(
        signature.parameter_docs[help.active_parameter].as_deref(),
        Some("how much to scale by")
    );
    assert_eq!(
        signature.parameter_docs[2].as_deref(),
        Some("Printed when set.")
    );
}

#[test]
fn completion_items_carry_documentation() {
    let (mut server, main) = plain(PROGRAM);
    let list = server.completion(&main, "    nothing|");

    assert_eq!(list.item("nothing").documentation, None);
    let scaled = server.completion(&main, "scaled := sc|");
    let item = scaled.item("scale");

    // `CompletionItemKind::Function`
    assert_eq!(item.kind, 3);
    assert!(
        item.documentation.as_deref().unwrap().contains("Scales a "),
        "{item:?}"
    );
    let member = server.completion(&main, ":= Mode.|");
    let idle = member.item("IDLE");

    assert!(
        idle.documentation
            .as_deref()
            .unwrap()
            .contains("Do nothing."),
        "{idle:?}"
    );
}

#[test]
fn long_completion_lists_resolve_documentation_on_demand() {
    let (mut server, main) = plain(PROGRAM);
    let list = server.completion(&main, "    |nothing");

    assert!(list.items.len() > 24, "{:?}", list.labels());
    let item = list.item("scale");

    assert_eq!(item.documentation, None);
    let docs = server.resolve(item).documentation.expect("docs");

    assert!(docs.contains("Scales a "), "{docs}");
}

#[test]
fn stdlib_declarations_show_their_docs() {
    let (mut server, main) = markdown(PROGRAM);

    server.hover(&main, "pri|nt(\"%").check(&[
        Expect::Has("Writes the formatted text to standard output"),
        Expect::Has("```jai\nprint(\"% + % = %\\n\", 1, 2, 1 + 2);\n```"),
    ]);
    let help = server
        .signature_help(&main, "print(\"%\\n\", |")
        .expect("signature help");
    let signature = &help.signatures[help.active_signature];

    assert_eq!(
        signature.parameter_docs[help.active_parameter].as_deref(),
        Some("the values to print, in order")
    );
}

#[test]
fn imported_declarations_show_their_authored_docs() {
    // Public signatures do not prescribe library prose or private source layout.
    let mut server = markdown_client();

    server.open(&in_folder("documented.jai"), "/// Visible docs across imports.\n/// ```jai\n/// M.exposed(7);\n/// ```\n/// - value: the fixture input\nexposed :: (value: int) {}");
    let text = "M :: #import,file \"documented.jai\";\nmain :: () { M.exposed(7); }";
    let main = server.open(&in_folder("main.jai"), text);

    server.hover(&main, "M.expos|ed").check(&[
        Expect::Has("Visible docs across imports."),
        Expect::Has("```jai\nM.exposed(7);\n```"),
    ]);
    let help = server
        .signature_help(&main, "M.exposed(|")
        .expect("signature help");
    let signature = &help.signatures[help.active_signature];

    assert_eq!(
        signature.parameter_docs[help.active_parameter].as_deref(),
        Some("the fixture input")
    );
}

#[test]
fn links_in_docs_become_markdown_links() {
    let (mut server, main) = markdown(PROGRAM);
    let base = main.uri().to_owned();
    let point = line_of(PROGRAM, "Point :: struct");
    let idle = line_of(PROGRAM, "IDLE;");

    server.hover(&main, "scal|e(point").check(&[
        Expect::Has(&format!("[Point]({base}#L{point})")),
        Expect::Has(&format!("[`Mode.IDLE`]({base}#L{idle})")),
    ]);
    let x = line_of(PROGRAM, "x: int;");

    server
        .hover(&main, "p.y| *")
        .check(&[Expect::Has(&format!("#L{x})"))]);
}

#[test]
fn unresolved_links_stay_text() {
    let text = "// See [missing] and [Basic.nothing_here].\nf :: () {}\nmain :: () { f(); }\n";
    let (mut server, main) = markdown(text);

    server
        .hover(&main, "|f(")
        .check(&[Expect::Has("See [missing] and [Basic.nothing_here].")]);
}

#[test]
fn definition_hover_and_document_links_work_inside_comments() {
    let (mut server, main) = markdown(PROGRAM);
    let base = main.uri().to_owned();
    let in_comment = "[Poi|nt] by";
    let definition = server.definition(&main, in_comment);

    assert_eq!(definition.len(), 1, "{definition:?}");
    assert_eq!(
        definition[0].range.start.line as usize + 1,
        line_of(PROGRAM, "Point :: struct")
    );
    server.hover(&main, in_comment).check(&[
        Expect::Has("Point :: struct"),
        Expect::Has("A point on the screen."),
    ]);
    let qualified = server.definition(&main, "[`Mode.ID|LE`");

    assert_eq!(
        qualified[0].range.start.line as usize + 1,
        line_of(PROGRAM, "IDLE;")
    );
    let links = server.document_links(&main);
    let targets: Vec<&str> = links.iter().map(|(_, t)| t.as_str()).collect();
    let point = format!("{base}#L{}", line_of(PROGRAM, "Point :: struct"));

    assert!(targets.contains(&point.as_str()), "{targets:?}");
    assert_eq!(
        targets.iter().filter(|t| **t == point).count(),
        1,
        "{targets:?}"
    );
    assert!(
        links
            .iter()
            .any(|(r, t)| t == &point && r.start.line as usize + 1 == line_of(PROGRAM, "Scales")),
        "{links:?}"
    );
}

#[test]
fn resolved_links_are_semantic_tokens() {
    let (mut server, main) = plain(PROGRAM);
    let tokens = server.semantic_tokens(&main);
    let line = (line_of(PROGRAM, "Scales a") - 1) as u32;
    let on_line: Vec<_> = tokens.iter().filter(|t| t.position.line == line).collect();

    assert_eq!(on_line.len(), 2, "{on_line:?}");
    assert_eq!(on_line[0].kind, K::Type);
    assert_eq!(on_line[0].length, "Point".len() as u32);
    assert_eq!(on_line[1].kind, K::EnumMember);
}

const STRUCT_MEMBERS: &str = r#"#import "Basic";

Outer :: struct {
    SIDES :: 4;
    Inner :: struct {
        DEPTH :: 2;
    }
    area :: (o: Outer) -> int { return o.count * SIDES; }
    count: int;
}

// Counts [Outer.SIDES] with [Outer.area()], inside [Outer.Inner], see [`Outer.Inner.DEPTH`],
// [Outer.count] and [Outer.missing] and [Outer.Inner.nothing].
walk :: () {}

main :: () {
    walk();
    o: Outer;
    print("%\n", Outer.area(o));
}
"#;

/// The 1-based line of the one definition of what is at `cursor`.
#[track_caller]
fn line_of_definition(server: &mut Server, doc: &Doc, cursor: &str) -> usize {
    let found = server.definition(doc, cursor);

    assert_eq!(found.len(), 1, "{cursor}: {found:?}");
    found[0].range.start.line as usize + 1
}

#[test]
fn struct_constants_procedures_and_types_resolve_in_links() {
    let (mut server, main) = plain(STRUCT_MEMBERS);

    for (cursor, declaration) in [
        ("[Outer.SI|DES", "SIDES ::"),
        ("[Outer.ar|ea", "area ::"),
        ("[Outer.In|ner]", "Inner ::"),
        // A constant of a type nested in the struct, written in code quotes.
        ("Outer.Inner.DEP|TH", "DEPTH ::"),
        // Fields still work next to them.
        ("[Outer.cou|nt", "count: int"),
    ] {
        assert_eq!(
            line_of_definition(&mut server, &main, cursor),
            line_of(STRUCT_MEMBERS, declaration),
            "{cursor}"
        );
    }

    // What is not declared in the struct is not found.
    for cursor in ["[Outer.missi|ng", "Inner.nothi|ng"] {
        assert_eq!(server.definition(&main, cursor), [], "{cursor}");
    }
}

const POLY_STRUCT: &str = r"Ring :: struct(Item: Type, CAPACITY: int) {
    items: [CAPACITY] Item;
    count: int;
}

// Holds [Ring.items], at most [Ring.CAPACITY], not [Ring.missing].
fill :: () {}

main :: () { fill(); }
";

#[test]
fn polymorphic_struct_fields_and_parameters_resolve_in_links() {
    let (mut server, main) = plain(POLY_STRUCT);

    // Resolved from the source: the program never instantiates `Ring`.
    assert_eq!(
        line_of_definition(&mut server, &main, "[Ring.ite|ms"),
        line_of(POLY_STRUCT, "items:")
    );
    assert_eq!(
        line_of_definition(&mut server, &main, "[Ring.CAPACI|TY"),
        line_of(POLY_STRUCT, "Ring ::")
    );
    assert_eq!(server.definition(&main, "[Ring.missi|ng"), []);
}

#[test]
fn struct_constant_links_are_document_links_hovers_and_tokens() {
    let (mut server, main) = markdown(STRUCT_MEMBERS);
    let base = main.uri().to_owned();
    let links = server.document_links(&main);
    let walk_line = line_of(STRUCT_MEMBERS, "Counts");
    let targets: Vec<&str> = links
        .iter()
        .filter(|(r, _)| r.start.line as usize + 1 == walk_line)
        .map(|(_, t)| t.as_str())
        .collect();

    for marker in ["SIDES ::", "area ::", "Inner ::", "DEPTH ::"] {
        let want = format!("{base}#L{}", line_of(STRUCT_MEMBERS, marker));

        assert!(targets.contains(&want.as_str()), "{marker}: {targets:?}");
    }

    server
        .hover(&main, "[Outer.SI|DES")
        .check(&[Expect::Has("SIDES :: 4")]);
    let tokens = server.semantic_tokens(&main);
    let line = (walk_line - 1) as u32;
    let kinds: Vec<_> = tokens
        .iter()
        .filter(|t| t.position.line == line)
        .map(|t| t.kind)
        .collect();

    assert_eq!(
        kinds,
        [K::Variable, K::Function, K::Type, K::Variable],
        "{kinds:?}"
    );
}

#[test]
fn module_qualified_struct_constants_resolve() {
    let dir = TempDir::new("jai-doc-links");

    std::fs::create_dir_all(&dir).unwrap();
    let module = dir.join("shapes.jai");

    std::fs::write(
        &module,
        "Square :: struct {\n    SIDES :: 4;\n    side: int;\n}\nmake :: () -> Square { return .{}; }\n",
    )
    .unwrap();
    let text = format!(
        "Shapes :: #import,file \"{}\";\n\n// Uses [Shapes.Square.SIDES] and [Shapes.Square.side] and [Shapes.Square.nothing].\nf :: () {{ s := Shapes.make(); }}\n",
        // Backslashes would start escapes inside the Jai string literal.
        jacket_config::slashed(&module)
    );
    let (mut server, main) = plain(&text);
    let found = server.definition(&main, "[Shapes.Square.SID|ES");

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].range.start.line, 1);
    let field = server.definition(&main, "[Shapes.Square.si|de");

    assert_eq!(field[0].range.start.line, 2);
    assert_eq!(server.definition(&main, "Square.nothi|ng"), []);
}

#[test]
fn broken_doc_links_are_lint_diagnostics_with_a_quick_fix() {
    let text = "#import \"Basic\";\n// Prints with [prnt].\nf :: () {}\nmain :: () { f(); print(\"x\\n\"); }\n";
    let (mut server, main) = plain(text);
    let lints: Vec<_> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.code == "broken_doc_link")
        .collect();

    assert_eq!(lints.len(), 1, "{lints:?}");
    assert_eq!(lints[0].range.start, main.position("|[prnt"));
    let actions = server.code_actions(&main, "[pr|nt");
    let fix = actions
        .iter()
        .find(|a| a.rule.as_deref() == Some("broken_doc_link"))
        .expect("a quick fix");

    assert_eq!(fix.kind.as_deref(), Some("quickfix"));
    assert_eq!(fix.title, "Link to `print`");
    assert!(!fix.preferred);
    assert_eq!(fix.edits[main.uri()][0].text, "print", "{fix:?}");
}

const BELOW: &str = r#"#import "Basic";

main :: () {
    q, r := divide(47, 5);
    print("%\n", hail("x"));
    print("%\n", q);
    print("%\n", r);
    print("%\n", q + r);
    print("%\n", q - r);
    print("%\n", q * r);
    print("%\n", q / r);
}

// Whole-number division.
//
// Returns the `quotient` and the `remainder`.
divide :: (a: int, b: int) -> quotient: int, remainder: int {
    return a / b, a % b;
}

// Greets `who`; see [divide].
hail :: (who: string, times := 1) -> string {
    return who;
}
"#;

/// `BELOW` compiled, then edited (as an editor does) to `text`.
fn edited(text: &str) -> (Server, Doc) {
    let (mut server, mut main) = markdown(BELOW);

    server.replace(&mut main, text);
    (server, main)
}

#[test]
fn completion_docs_of_declarations_below_an_edit_are_whole() {
    // The compile completion answers from predates the new line, so `divide` sits a line
    // further down in the document than the compile says.
    let text = BELOW.replace("    q, r :=", "    x := divi\n    q, r :=");
    let (mut server, main) = edited(&text);
    let list = server.completion(&main, "x := divi|");
    let docs = list.item("divide").documentation.as_deref().unwrap();

    assert!(docs.starts_with("Whole-number division."), "{docs}");
    assert!(
        docs.ends_with("Returns the `quotient` and the `remainder`."),
        "{docs}"
    );
}

#[test]
fn signature_help_of_an_open_call_has_docs_and_links() {
    // Unclosed, the call swallows the rest of the file: the parse error is at its end.
    let text = BELOW.replace("hail(\"x\"));", "hail(\"x\", ");
    let (mut server, main) = edited(&text);
    let base = main.uri().to_owned();
    let help = server
        .signature_help(&main, "hail(\"x\", |")
        .expect("signature help");

    assert_eq!(help.active_parameter, 1);
    let docs = help.signatures[0].documentation.as_deref().unwrap();
    let line = line_of(&text, "divide ::");

    assert!(
        docs.contains(&format!("[divide]({base}#L{line})")),
        "{docs}"
    );
}

#[test]
fn code_in_comment_fences_is_highlighted_as_jai() {
    let text = "// Greets `who`:\n//\n// ```\n// s := hail(\"Ford\", 2); // \"Hey Hey Ford\"\n// ```\nhail :: (who: string, times := 1) -> string { return who; }\n";
    let (mut server, main) = plain(text);
    let tokens = server.semantic_tokens(&main);
    let kinds: Vec<(u32, K)> = tokens
        .iter()
        .filter(|t| t.position.line == 3)
        .map(|t| (t.position.character, t.kind))
        .collect();
    let at = |word: &str| text.lines().nth(3).unwrap().find(word).unwrap() as u32;

    assert_eq!(kinds[0], (at("s :="), K::Variable), "{kinds:?}");
    assert!(kinds.contains(&(at("hail"), K::Function)), "{kinds:?}");
    assert!(kinds.contains(&(at("\"Ford\""), K::String)), "{kinds:?}");
    assert!(kinds.contains(&(at("2)"), K::Number)), "{kinds:?}");
    // The comment inside the code stays a comment.
    assert!(kinds.iter().all(|&(c, _)| c < at("// \"Hey")), "{kinds:?}");
    // Prose lines are not code.
    assert!(tokens.iter().all(|t| t.position.line != 0), "{tokens:?}");
}

#[test]
fn completion_docs_carry_links_eagerly_and_when_resolved() {
    let text = BELOW.replace("    q, r :=", "    w := hai\n    q, r :=");
    let (mut server, main) = edited(&text);
    let base = main.uri().to_owned();
    let list = server.completion(&main, "w := hai|");
    let item = list.item("hail");
    let link = format!("[divide]({base}#L{})", line_of(&text, "divide ::"));
    let eager = item.documentation.as_deref().unwrap();

    assert!(eager.contains(&link), "{eager}");
    let resolved = server.resolve(&item.undocumented()).documentation.unwrap();

    assert!(resolved.contains(&link), "{resolved}");
}

const ALIAS_IMPL: &str = "\
// Greets the world.
//
// - name: who to greet
hello :: (name: string) {}

// Counts things.
count :: () -> int { return 0; }

// A pair of numbers.
Pair :: struct { a: int; b: int; }

// Documented in the target.
BOTH :: 3;
";

const ALIASES: &str = "\
Impl :: #import,file \"alias_impl.jai\";

hello :: Impl.hello;

// The alias's own words.
count :: Impl.count;

Pair :: Impl.Pair;
BOTH :: Impl.BOTH;
Twice :: Pair;

main :: () {
    hello(\"a\");
    n := count();
    p: Pair;
    q: Twice;
    b := BOTH;
}
";

fn aliases() -> (Server, Doc) {
    let mut server = markdown_client();

    server.open(&in_folder("alias_impl.jai"), ALIAS_IMPL);
    let main = server.open(&in_folder("main.jai"), ALIASES);

    (server, main)
}

#[test]
fn hover_on_an_alias_shows_the_docs_of_its_target() {
    let (mut server, main) = aliases();

    for (cursor, expected) in [
        ("    hell|o", "Greets the world."),
        ("\nhell|o", "Greets the world."),
        ("p: Pai|r", "A pair of numbers."),
        ("\nPai|r", "A pair of numbers."),
        ("b := BOT|H", "Documented in the target."),
        ("q: Twic|e", "A pair of numbers."),
    ] {
        server.hover(&main, cursor).check(&[Expect::Has(expected)]);
    }
}

#[test]
fn the_docs_of_an_alias_win_over_its_targets() {
    let (mut server, main) = aliases();

    server.hover(&main, "\ncoun|t").check(&[
        Expect::Has("The alias's own words."),
        Expect::Lacks("Counts things."),
    ]);
}

#[test]
fn completion_on_an_alias_carries_the_docs_of_its_target() {
    let (mut server, main) = aliases();
    let list = server.completion(&main, "    n := co|");
    let docs = |label: &str| list.find(label).and_then(|i| i.documentation.clone());

    assert_eq!(docs("count").as_deref(), Some("The alias's own words."));
    let list = server.completion(&main, "    hel|");
    let item = list.item("hello");
    let docs = item.documentation.as_deref().expect("docs");

    assert!(docs.contains("Greets the world."), "{docs}");
    let long = server.completion(&main, "    b := BOTH|");
    let item = long.item("BOTH");
    let docs = item
        .documentation
        .clone()
        .or_else(|| server.resolve(item).documentation)
        .expect("docs");

    assert!(docs.contains("Documented in the target."), "{docs}");
}

/// The summary of a module named by an alias, in a branch the compile leaves out, after an edit.
#[test]
fn a_module_alias_in_a_skipped_branch_keeps_its_summary_after_an_edit() {
    let text = "A :: #import \"Android/Toolchain\";\nmain :: () {\n    #if #exists(no_such_name) {\n        A.__no_gradle_build_be_verbose = true;\n    }\n}\n";
    let (mut server, mut main) = plain(text);
    let summary = "Builds and signs Android apps";

    server.hover(&main, "|A.__").check(&[Expect::Has(summary)]);
    server.change(
        &mut main,
        &[Change {
            marked: "{\n|        A",
            new: "\n",
        }],
    );
    server.diagnostics(&main);
    server.hover(&main, "|A.__").check(&[Expect::Has(summary)]);
}
