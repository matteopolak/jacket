//! What a metaprogram is told about a program, checked against what the program says.
//!
//! The sweep compares generated programs node by node. Each test after it is a minimal program for
//! one way the two were found to differ.

use std::collections::BTreeMap;

use jai_fuzz_harness::introspection::export::{self, Export, Files};
use jai_fuzz_harness::introspection::tree::{child, int, refs, text, type_name};
use jai_fuzz_harness::introspection::{acting, check_generated};
use jaic::records::RecordTag;

/// Bytes for the generator, the same for a given `seed`.
fn seed_bytes(seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;

    (0..600)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

#[test]
fn generated_programs_are_reported_as_written() {
    // The shortest report of each kind.
    let mut found: BTreeMap<String, String> = BTreeMap::new();

    for seed in 0..3 {
        for (kind, detail) in check_generated(&seed_bytes(seed)).found {
            let shortest = found.entry(kind).or_insert_with(|| detail.clone());

            if detail.len() < shortest.len() {
                *shortest = detail;
            }
        }
    }

    for detail in found.values() {
        eprintln!("{detail}");
    }

    assert!(
        found.is_empty(),
        "the export differs in {:?}",
        found.keys().collect::<Vec<_>>()
    );
}

/// A program and its export.
struct Source {
    text: &'static str,
    export: Export,
}

fn compile(text: &'static str) -> Source {
    let files = Files::from([("main.jai".to_string(), text.to_string())]);
    let export = export::export(&files).unwrap_or_else(|e| panic!("{e}\n{text}"));
    Source {
        text,
        export,
    }
}

impl Source {
    /// Line and column where `at` is written, which is once.
    fn place(&self, at: &str) -> (i64, i64) {
        assert_eq!(self.text.matches(at).count(), 1, "`{at}` in {}", self.text);
        let before = &self.text[..self.text.find(at).unwrap()];
        let line = before.matches('\n').count() + 1;
        let column = before.len() - before.rfind('\n').map_or(0, |n| n + 1) + 1;
        (line as i64, column as i64)
    }

    /// The node of `tag` that starts where `at` does.
    fn node(&self, tag: RecordTag, at: &str) -> i64 {
        let place = self.place(at);
        let records = &self.export.records;

        self.export
            .all_own(tag)
            .into_iter()
            .find(|&id| (int(records, id, "l0"), int(records, id, "c0")) == place)
            .unwrap_or_else(|| panic!("no {} at `{at}` in\n{}", tag.name(), self.text))
    }

    fn type_of(&self, node: i64) -> String {
        match child(&self.export.records, node, "type") {
            0 => "no type".into(),
            ty => type_name(&self.export.records, ty),
        }
    }

    /// The column after the last character of `node`, on its line.
    fn end(&self, node: i64) -> i64 {
        int(&self.export.records, node, "c1")
    }
}

#[test]
fn return_ends_before_its_semicolon() {
    let source = compile("f :: (x: int) -> int {\n    return x;\n}\nmain :: () { f(1); }\n");
    let node = source.node(RecordTag::CodeReturn, "return x");

    assert_eq!(
        source.end(node),
        5 + "return x".len() as i64,
        "{}",
        source.text
    );
}

#[test]
fn operator_covers_its_parenthesized_operands() {
    let source = compile("main :: () {\n    a := 1;\n    b := (a + 2) * (a - 3);\n}\n");
    let records = &source.export.records;
    let product = source
        .export
        .all_own(RecordTag::CodeBinaryOperator)
        .into_iter()
        .find(|&id| int(records, id, "operator_type") == i64::from(b'*'))
        .expect("the product");
    let start = 10;

    assert_eq!(
        (int(records, product, "c0"), source.end(product)),
        (start, start + "(a + 2) * (a - 3)".len() as i64),
        "{}",
        source.text
    );
}

#[test]
fn postfix_cast_says_how_it_was_written() {
    let source = compile("main :: () {\n    a := 1;\n    b := a.(u8);\n}\n");
    let node = source.node(RecordTag::CodeCast, "a.(u8)");

    // `HAS_POSTFIX_SYNTAX`.
    assert_eq!(
        int(&source.export.records, node, "cast_flags") & 0x1000,
        0x1000,
        "{}",
        source.text
    );
}

#[test]
fn struct_member_declarations_have_their_types() {
    let source = compile("S :: struct { m: int; }\nmain :: () { s: S; }\n");
    let node = source.node(RecordTag::CodeDeclaration, "m: int");

    assert_eq!(source.type_of(node), "s64", "{}", source.text);
}

#[test]
fn member_name_names_its_declaration() {
    let source = compile("S :: struct { m: int; }\nmain :: () {\n    s: S;\n    x := s.m;\n}\n");
    let access = source.node(RecordTag::CodeBinaryOperator, "s.m");
    let name = child(&source.export.records, access, "right");
    let declaration = child(&source.export.records, name, "resolved_declaration");

    assert_eq!(
        text(&source.export.records, declaration, "name"),
        "m",
        "{}",
        source.text
    );
}

#[test]
fn branch_that_never_runs_is_typed() {
    let source =
        compile("main :: () {\n    if false {\n        x := 1;\n        y := -x;\n    }\n}\n");
    let node = source.node(RecordTag::CodeUnaryOperator, "-x");

    assert_eq!(source.type_of(node), "s64", "{}", source.text);
}

#[test]
fn folded_operand_is_typed() {
    let source = compile("main :: () {\n    x := false && !true;\n}\n");
    let node = source.node(RecordTag::CodeUnaryOperator, "!true");

    assert_eq!(source.type_of(node), "bool", "{}", source.text);
}

#[test]
fn default_value_literal_has_the_parameter_type() {
    let source = compile("f :: (p := 9.5) {}\nmain :: () { f(); }\n");
    let records = &source.export.records;
    let call = source.node(RecordTag::CodeProcedureCall, "f();");
    let passed = refs(records, call, "arguments_sorted")[0];
    let procedure = source.export.own("declarations");
    let header = procedure
        .iter()
        .find(|&&id| text(records, id, "name") == "f")
        .map(|&id| child(records, id, "expression"))
        .expect("the declaration of `f`");
    let written = child(records, refs(records, header, "arguments")[0], "expression");

    assert_eq!(
        [source.type_of(passed), source.type_of(written)],
        ["float32", "float32"],
        "(passed by the call, written on the parameter)\n{}",
        source.text
    );
}

#[test]
fn each_instance_has_its_own_types() {
    let source =
        compile("f :: (x: $T) {\n    y := x;\n}\nmain :: () {\n    f(true);\n    f(\"s\");\n}\n");
    let records = &source.export.records;
    let mut seen = Vec::new();

    for body in source.export.own("procedure_bodies") {
        let header = child(records, body, "header");

        if text(records, header, "name") != "f" {
            continue;
        }

        let argument = refs(records, header, "arguments")[0];
        let local = refs(records, child(records, body, "block"), "statements")[0];
        seen.push((source.type_of(argument), source.type_of(local)));
    }

    seen.sort();
    let expected =
        [("bool", "bool"), ("string", "string")].map(|(a, b)| (a.to_string(), b.to_string()));
    assert_eq!(
        seen, expected,
        "(argument, local) of each instance\n{}",
        source.text
    );
}

#[test]
fn call_names_the_overload_that_runs() {
    let source = compile(
        "name :: () -> string { return \"\"; }\n\
         f :: (x: int) {}\n\
         f :: (x: string) {}\n\
         main :: () {\n    f(name());\n}\n",
    );
    let records = &source.export.records;
    let call = source.node(RecordTag::CodeProcedureCall, "f(name");
    let header = child(records, call, "resolved_procedure_expression");
    let argument = refs(records, header, "arguments")[0];

    assert_eq!(source.type_of(argument), "string", "{}", source.text);
}

#[test]
fn enum_covers_its_own_text() {
    let source = compile("E :: enum u8 { A; B :: 5; }\nmain :: () { e := E.A; }\n");
    let node = source.node(RecordTag::CodeDeclaration, "E ::");
    let records = &source.export.records;
    let body = child(records, node, "expression");

    assert_eq!(
        int(records, body, "c0"),
        6,
        "the column of `enum`\n{}",
        source.text
    );
}

#[test]
fn enum_member_declaration_covers_its_value() {
    let source = compile("E :: enum u8 { A; B :: 5; }\nmain :: () { e := E.A; }\n");
    let node = source.node(RecordTag::CodeDeclaration, "B ::");

    assert_eq!(
        source.end(node),
        source.place("B ::").1 + "B :: 5".len() as i64,
        "{}",
        source.text
    );
}

#[test]
fn enum_block_lists_its_members() {
    let source = compile("E :: enum u8 { A; B; }\nmain :: () { e := E.A; }\n");
    let node = source.export.own("declarations");
    let records = &source.export.records;
    let declaration = node
        .into_iter()
        .find(|&id| text(records, id, "name") == "E")
        .expect("`E`");
    let block = child(records, child(records, declaration, "expression"), "block");

    assert_eq!(
        refs(records, block, "members").len(),
        2,
        "the declarations among the statements\n{}",
        source.text
    );
}

#[test]
fn notes_are_on_the_struct_and_the_enum() {
    let source = compile(
        "S :: struct { a: int; } @s\nE :: enum { A; } @e\nmain :: () { x: S; y := E.A; }\n",
    );
    let records = &source.export.records;
    let found: Vec<usize> = ["S", "E"]
        .iter()
        .map(|name| {
            let declaration = source
                .export
                .own("declarations")
                .into_iter()
                .find(|&id| text(records, id, "name") == *name)
                .expect("the declaration");

            refs(records, child(records, declaration, "expression"), "notes").len()
        })
        .collect();

    assert_eq!(
        found,
        [1, 1],
        "notes of the struct and of the enum\n{}",
        source.text
    );
}

#[test]
fn inserting_statement_ends_before_its_semicolon() {
    let source = compile("main :: () {\n    x := 0;\n    #insert \"x = 1;\";\n}\n");
    let node = source.node(RecordTag::CodeDirectiveInsert, "#insert");

    assert_eq!(
        source.end(node),
        5 + "#insert \"x = 1;\"".len() as i64,
        "{}",
        source.text
    );
}

#[test]
fn static_if_block_starts_at_its_brace() {
    let source = compile("main :: () {\n    #if true { x := 1; }\n}\n");
    let records = &source.export.records;
    let node = source.node(RecordTag::CodeIf, "#if");
    let block = child(records, node, "then_block");

    assert_eq!(
        int(records, block, "c0"),
        source.place("{ x").1,
        "{}",
        source.text
    );
}

#[test]
fn unused_procedure_of_a_module_keeps_its_body() {
    let files = Files::from([
        (
            "modules/Lib/module.jai".to_string(),
            "unused :: () -> int { return 1; }\n".to_string(),
        ),
        (
            "main.jai".to_string(),
            "#import \"Lib\";\nmain :: () {}\n".to_string(),
        ),
    ]);
    let export = export::export(&files).unwrap();
    let records = &export.records;
    let declaration = export
        .own("declarations")
        .into_iter()
        .find(|&id| text(records, id, "name") == "unused")
        .expect("the declaration of `unused`");
    let header = child(records, declaration, "expression");

    assert_ne!(
        child(records, header, "body_or_null"),
        0,
        "the header of a procedure written with a body: {files:?}"
    );
}

#[test]
fn type_info_has_the_notes_of_a_struct() {
    let program = "#import \"Basic\";\nS :: struct { a: int; } @s\nmain :: () {\n    \
                   for type_info(S).notes print(\"%\", it);\n}\n";
    let files = Files::from([("main.jai".to_string(), program.to_string())]);
    let ran = export::run(&files);

    assert!(ran.ok(), "{}", ran.errors);
    assert_eq!(ran.stdout, "s", "{program}");
}

#[test]
fn metaprograms_that_act_get_what_they_asked_for() {
    for seed in 0..4 {
        let differences = acting::check(&seed_bytes(seed));

        assert!(differences.found.is_empty(), "{:?}", differences.found);
    }
}

#[test]
fn a_name_in_a_macro_that_is_never_expanded_names_its_declaration() {
    let source = compile("m :: (code: Code) #expand {\n    #insert code;\n}\nmain :: () {}\n");
    let records = &source.export.records;
    let name = source.node(RecordTag::CodeIdent, "code;");

    assert_ne!(
        child(records, name, "resolved_declaration"),
        0,
        "{}",
        source.text
    );
}

#[test]
fn using_statement_ends_before_its_semicolon() {
    let source = compile("S :: struct { a: int; }\nmain :: () {\n    s: S;\n    using s;\n}\n");
    let node = source.node(RecordTag::CodeUsing, "using");

    assert_eq!(
        source.end(node),
        5 + "using s".len() as i64,
        "{}",
        source.text
    );
}

#[test]
fn it_in_a_loop_body_names_its_declaration() {
    let source = compile("main :: () {\n    for 0..2 { x := it; }\n}\n");
    let records = &source.export.records;
    let name = source.node(RecordTag::CodeIdent, "it;");

    assert_ne!(
        child(records, name, "resolved_declaration"),
        0,
        "{}",
        source.text
    );
}

#[test]
fn name_after_a_dot_says_so() {
    let source = compile("S :: struct { a: int; }\nmain :: () {\n    s: S;\n    x := s.a;\n}\n");
    let records = &source.export.records;
    let dot = source.node(RecordTag::CodeBinaryOperator, "s.a");
    let member = child(records, dot, "right");

    assert_eq!(int(records, member, "flags") & 0x2, 0x2, "{}", source.text);
}
