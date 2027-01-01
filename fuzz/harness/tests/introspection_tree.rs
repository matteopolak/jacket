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

    /// The declaration of `name`'s value.
    fn value_of(&self, name: &str) -> i64 {
        let records = &self.export.records;
        let declaration = self
            .export
            .own("declarations")
            .into_iter()
            .find(|&id| text(records, id, "name") == name)
            .unwrap_or_else(|| panic!("no declaration of `{name}` in\n{}", self.text));
        child(records, declaration, "expression")
    }

    /// `outer` starts no later and ends no earlier than `inner`.
    fn covers(&self, outer: i64, inner: i64) {
        let records = &self.export.records;
        let range = |node| {
            let at = |field| int(records, node, field);
            ((at("l0"), at("c0")), (at("l1"), at("c1")))
        };
        let (a, b) = (range(outer), range(inner));

        assert!(
            a.0 <= b.0 && a.1 >= b.1,
            "{a:?} does not cover {b:?} (line, column) in\n{}",
            self.text
        );
    }

    /// The column after the last character of `node`, on its line.
    fn end(&self, node: i64) -> i64 {
        int(&self.export.records, node, "c1")
    }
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

    source.covers(product, child(records, product, "left"));
    source.covers(product, child(records, product, "right"));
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
fn a_parameter_inferred_from_a_float_is_float32() {
    let source = compile("f :: (p := 9.5) {}\nmain :: () { f(); }\n");
    let records = &source.export.records;
    let call = source.node(RecordTag::CodeProcedureCall, "f();");
    let passed = refs(records, call, "arguments_sorted")[0];
    let header = source.value_of("f");
    let parameter = refs(records, header, "arguments")[0];

    assert_eq!(
        [source.type_of(passed), source.type_of(parameter)],
        ["float32", "float32"],
        "(passed by the call, the parameter)\n{}",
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
fn a_name_in_a_macro_that_is_never_expanded_does_not_depend_on_order() {
    let resolved = |text| {
        let source = compile(text);
        let name = source.node(RecordTag::CodeIdent, "c; }");
        child(&source.export.records, name, "resolved_declaration") != 0
    };
    let first =
        "m :: (c: Code) #expand { #insert c; }\ng :: (x: $T) { m(#code {}); }\nmain :: () {}\n";
    let last =
        "g :: (x: $T) { m(#code {}); }\nmain :: () {}\nm :: (c: Code) #expand { #insert c; }\n";

    assert_eq!(
        resolved(first),
        resolved(last),
        "whether `c` names its declaration, with `m` written first and last\n{first}\n{last}"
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

#[test]
fn a_struct_literal_member_covers_its_name() {
    let source = compile("S :: struct { a: int; }\nmain :: () { s := S.{a = 2}; }\n");
    let records = &source.export.records;
    let literal = source.node(RecordTag::CodeLiteral, "S.{");
    let info = child(records, literal, "struct_literal_info");
    let argument = refs(records, info, "arguments")[0];

    source.covers(argument, child(records, argument, "left"));
}

#[test]
fn a_resolved_declaration_covers_its_value() {
    let source = compile("main :: () {\n    later();\n}\nlater :: () {\n}\n");
    let records = &source.export.records;
    let name = source.node(RecordTag::CodeIdent, "later();");
    let declaration = child(records, name, "resolved_declaration");

    source.covers(declaration, child(records, declaration, "expression"));
}

#[test]
fn an_ifx_branch_block_has_a_parent() {
    let source = compile("main :: () {\n    b := true;\n    x := ifx b then 1 else 2;\n}\n");
    let records = &source.export.records;
    let node = source.node(RecordTag::CodeIf, "ifx");
    let branch = child(records, node, "then_block");

    assert_ne!(child(records, branch, "parent"), 0, "{}", source.text);
}

#[test]
fn a_constant_of_a_struct_is_typed() {
    let source = compile("N :: struct { C :: 73; }\nmain :: () { x: N; }\n");
    let node = source.node(RecordTag::CodeDeclaration, "C ::");

    assert_eq!(source.type_of(node), "s64", "{}", source.text);
}

#[test]
fn the_name_of_an_array_count_is_typed() {
    let source = compile("main :: () {\n    a: [] int;\n    n := a.count;\n}\n");
    let records = &source.export.records;
    let dot = source.node(RecordTag::CodeBinaryOperator, "a.count");
    let member = child(records, dot, "right");

    assert_eq!(source.type_of(member), "s64", "{}", source.text);
}

#[test]
fn the_in_process_export_lists_declarations_after_a_compile_time_read() {
    let source = compile(
        "donor :: () {}\n\
         size :: () -> int { compiler_get_nodes(code_of(donor)); return 1; }\n\
         SIZE :: #run size();\n\
         main :: () {}\n\
         #import \"Compiler\";\n",
    );
    let records = &source.export.records;
    let listed: Vec<&str> = source
        .export
        .own("declarations")
        .into_iter()
        .map(|id| text(records, id, "name"))
        .collect();

    assert!(
        listed.contains(&"main"),
        "listed {listed:?}\n{}",
        source.text
    );
}
