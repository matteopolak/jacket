//! The messages of lexer and parser errors, in full: headline, snippet, note and help. Each
//! test names the code it pins down. After an intended wording change, rewrite the snapshots
//! with `INSTA_UPDATE=always cargo test -p jaic --test integration diagnostic_messages_syntax::`
//! and read the diff.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::Code;
use test_support::assert_snapshot;
use test_support::compiler::compile_source;

/// The rendered error of `source`, which must be rejected with `code`.
fn rejected(code: Code, source: &str) -> String {
    let (compiler, result) = compile_source(source);
    let error = result.expect_err("the program must be rejected");

    assert_eq!(error.code, code, "{}", compiler.render(&error));
    compiler.render(&error)
}

#[test]
fn a_number_prefix_without_digits() {
    assert_snapshot!(
        "lex-expected-digits",
        rejected(Code::LexExpectedDigits, "main :: () { x := 0x; }")
    );
}

#[test]
fn a_hex_escape_without_enough_digits() {
    assert_snapshot!(
        "lex-expected-hex-digits",
        rejected(Code::LexExpectedHexDigits, r#"main :: () { x := "\x4"; }"#)
    );
}

#[test]
fn a_decimal_escape_without_three_digits() {
    assert_snapshot!(
        "lex-expected-three-decimal",
        rejected(
            Code::LexExpectedThreeDecimal,
            r#"main :: () { x := "\d12x"; }"#
        )
    );
}

#[test]
fn a_unicode_escape_that_is_not_a_character() {
    assert_snapshot!(
        "lex-invalid-unicode-escape",
        rejected(
            Code::LexInvalidUnicodeEscape,
            r#"main :: () { x := "\uD800"; }"#
        )
    );
}

#[test]
fn a_hex_float_with_the_wrong_number_of_digits() {
    assert_snapshot!(
        "lex-hex-float-bit",
        rejected(Code::LexHexFloatBit, "main :: () { x := 0h1; }")
    );
}

#[test]
fn a_character_no_token_starts_with() {
    assert_snapshot!(
        "lex-unexpected-character",
        rejected(Code::LexUnexpectedCharacter, "main :: () { x := 5 \\ 3; }")
    );
}

#[test]
fn a_block_comment_that_never_ends() {
    assert_snapshot!(
        "lex-unterminated-block-comment",
        rejected(Code::LexUnterminatedBlockComment, "main :: () { } /* abc")
    );
}

#[test]
fn a_here_string_without_a_terminator_name() {
    assert_snapshot!(
        "lex-expected-string-terminator",
        rejected(
            Code::LexExpectedStringTerminator,
            "main :: () { x := #string\n; }"
        )
    );
}

#[test]
fn a_here_string_that_never_ends() {
    assert_snapshot!(
        "lex-unterminated-string",
        rejected(
            Code::LexUnterminatedString,
            "main :: () { x := #string END\nabc\n}"
        )
    );
}

#[test]
fn a_bake_directive_without_a_call() {
    assert_snapshot!(
        "parse-expected-call",
        rejected(
            Code::ParseExpectedCall,
            "main :: () { x := #bake_arguments 5; }"
        )
    );
}

#[test]
fn add_context_without_a_declaration() {
    assert_snapshot!(
        "parse-expected-declaration",
        rejected(
            Code::ParseExpectedDeclaration,
            "#add_context 5;\nmain :: () {}"
        )
    );
}

#[test]
fn an_ifx_branch_that_declares_a_variable() {
    assert_snapshot!(
        "parse-expected-expression-assignment",
        rejected(
            Code::ParseExpectedExpressionAssignment,
            "main :: () { c := true; ifx c then x := 1 else 2; }"
        )
    );
}

#[test]
fn a_place_declared_with_a_colon() {
    assert_snapshot!(
        "parse-only-name-declared",
        rejected(
            Code::ParseOnlyNameDeclared,
            "f :: () -> (int, int) { return 1, 2; }\nmain :: () { t: struct {x: int;}; ok =, t.x := f(); }"
        )
    );
}

#[test]
fn a_procedure_type_in_a_return_type_without_parentheses() {
    assert_snapshot!(
        "parse-procedure-type-return",
        rejected(
            Code::ParseProcedureTypeReturn,
            "Thing :: struct { cb: () -> () -> int { return 1; }; }"
        )
    );
}

#[test]
fn an_asm_block_that_never_ends() {
    assert_snapshot!(
        "parse-unterminated-asm-block",
        rejected(
            Code::ParseUnterminatedAsmBlock,
            "main :: () { #asm { mov a, b; \n"
        )
    );
}

#[test]
fn a_note_without_a_name() {
    assert_snapshot!(
        "lex-note-without-a-name",
        rejected(Code::LexUnexpectedCharacter, "main :: () { x := 1; @\n}")
    );
}

#[test]
fn inline_without_a_call() {
    assert_snapshot!(
        "parse-inline-without-a-call",
        rejected(Code::ParseExpectedToken, "main :: () { inline 5; }")
    );
}

#[test]
fn a_keyword_where_a_value_is_expected() {
    assert_snapshot!(
        "parse-keyword-as-value",
        rejected(Code::UnknownIdentifier, "main :: () { x := return; }")
    );
}

#[test]
fn a_double_question_mark() {
    assert_snapshot!(
        "parse-double-question-mark",
        rejected(
            Code::ParseExpectedToken,
            "main :: () { a: *int; c := a ?? a; }"
        )
    );
}

#[test]
fn a_pointer_type_written_with_a_caret() {
    assert_snapshot!(
        "parse-caret-pointer",
        rejected(
            Code::ParseExpectedToken,
            "Thing :: struct {}\nf :: (x: ^Thing) {}"
        )
    );
}

#[test]
fn insert_replacements_after_the_code() {
    assert_snapshot!(
        "parse-insert-replacements-after-the-code",
        rejected(
            Code::ParseExpectedToken,
            "each :: (body: Code) #expand { for 0..2 { #insert body(break = break); } }"
        )
    );
}
