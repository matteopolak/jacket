//! The messages of checker errors, in full: headline, snippet, note and help. Each test names
//! the code it pins down. After an intended wording change, rewrite the snapshots with
//! `INSTA_UPDATE=always cargo test -p jaic --test integration diagnostic_messages_sema::` and
//! read the diff.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use std::path::Path;
use std::sync::Arc;

use jaic::diagnostics::Code;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource, VirtualFs};
use jaic::target::TargetOs;
use test_support::assert_snapshot;
use test_support::compiler::{compile_source, compile_virtual, compile_with_stdlib, slash_paths};

/// The rendered error of a compile, which must have failed with `code`.
fn rendered(code: Code, (compiler, result): (Compiler, jaic::sema::Result<()>)) -> String {
    let error = result.expect_err("the program must be rejected");

    assert_eq!(error.code, code, "{}", compiler.render(&error));
    // Paths are spelled with `/` on every host.
    slash_paths(&compiler.render(&error))
}

/// `source` as one string program, without the runtime support module.
fn rejected(code: Code, source: &str) -> String {
    rendered(code, compile_source(source))
}

/// `source` as one string program against the repository's standard library.
fn rejected_with_stdlib(code: Code, source: &str) -> String {
    rendered(code, compile_with_stdlib(source))
}

/// `main` (`/main.jai`) against the modules `files` (path, text), importable from `/modules`.
fn rejected_with_modules(code: Code, main: &str, files: &[(&str, &str)]) -> String {
    let mut all = vec![("/main.jai", main)];

    all.extend_from_slice(files);
    rendered(
        code,
        compile_virtual(&all, "/main.jai", |options| {
            options.import_paths = vec!["/modules".into()];
        }),
    )
}

#[test]
fn backtick_names_outside_a_macro() {
    assert_snapshot!(
        "backtick-names",
        rejected(Code::BacktickNames, "main :: () { x := `y; }")
    );
}

#[test]
fn a_block_used_as_a_value_without_a_last_expression() {
    assert_snapshot!(
        "block-used-value",
        rejected(
            Code::BlockUsedValue,
            "main :: () { c := true; y := ifx c then { } else 1; }"
        )
    );
}

#[test]
fn ifx_branches_of_different_types() {
    assert_snapshot!(
        "branches-ifx-different",
        rejected(
            Code::BranchesIfxDifferent,
            "main :: () { c := true; x := ifx c then 1 else \"a\"; }"
        )
    );
}

#[test]
fn a_builtin_procedure_used_as_a_value() {
    assert_snapshot!(
        "builtin-procedure",
        rejected(Code::BuiltinProcedure, "main :: () { x := size_of; }")
    );
}

#[test]
fn compound_assignment_with_several_values() {
    assert_snapshot!(
        "compound-assignment",
        rejected(
            Code::CompoundAssignment,
            "main :: () { a: int; b: int; a, b += 1, 2, 3; }"
        )
    );
}

#[test]
fn an_uninitialized_declaration_without_a_type() {
    assert_snapshot!(
        "declaration-needs-type",
        rejected(Code::DeclarationNeedsType, "main :: () { x := ---; }")
    );
}

#[test]
fn an_unknown_directive_in_an_expression() {
    assert_snapshot!(
        "directive-not-supported",
        rejected(Code::DirectiveNotSupported, "main :: () { x := #bogus; }")
    );
}

#[test]
fn an_alignment_that_is_not_a_number() {
    assert_snapshot!(
        "expected-constant-integer",
        rejected(
            Code::ExpectedConstantInteger,
            "x : int = 4 #align \"a\";\nmain :: () {}"
        )
    );
}

#[test]
fn a_multiple_assignment_from_a_single_value() {
    assert_snapshot!(
        "expected-values",
        rejected(
            Code::ExpectedValues,
            "main :: () { a: int; b: int; a, b = main; }"
        )
    );
}

#[test]
fn a_call_without_a_value_used_as_a_condition() {
    assert_snapshot!(
        "expression-no-value",
        rejected(
            Code::ExpressionNoValue,
            "f :: () {}\nmain :: () { if f() { } }"
        )
    );
}

#[test]
fn a_jaic_type_without_a_name() {
    assert_snapshot!(
        "jaic-type-expects",
        rejected(Code::JaicTypeExpects, "main :: () { x : #jaic_type; }")
    );
}

#[test]
fn a_lambda_with_the_wrong_number_of_parameters() {
    assert_snapshot!(
        "lambda-signature-mismatch",
        rejected(
            Code::LambdaSignatureMismatch,
            "main :: () { x: (int) -> int = (a, b) => a; }"
        )
    );
}

#[test]
fn a_library_without_a_name() {
    assert_snapshot!(
        "library-directive",
        rejected(Code::LibraryDirective, "lib :: #library;\nmain :: () {}")
    );
}

#[test]
fn a_library_named_by_something_other_than_a_string() {
    assert_snapshot!(
        "library-name",
        rejected(
            Code::LibraryName,
            "#library,link_always foo;\nmain :: () {}"
        )
    );
}

#[test]
fn a_library_used_as_a_value() {
    assert_snapshot!(
        "library-not-value",
        rejected(
            Code::LibraryNotValue,
            "lib :: #library \"c\";\nmain :: () { x := lib; }"
        )
    );
}

#[test]
fn a_module_used_as_a_value() {
    assert_snapshot!(
        "module-not-value",
        rejected_with_stdlib(
            Code::ModuleNotValue,
            "Basic :: #import \"Basic\";\nmain :: () { x := Basic; }"
        )
    );
}

#[test]
fn module_parameters_inside_a_procedure() {
    assert_snapshot!(
        "module-parameters-only-allowed",
        rejected(
            Code::ModuleParametersOnlyAllowed,
            "main :: () { #module_parameters(A:int); }"
        )
    );
}

#[test]
fn more_names_than_values_in_an_assignment() {
    assert_snapshot!(
        "names-but-values",
        rejected(
            Code::NamesButValues,
            "main :: () { a: int; b: int; a, b = 1, 2, 3; }"
        )
    );
}

#[test]
fn named_return_values_outside_a_procedure() {
    assert_snapshot!(
        "named-return-values",
        rejected(
            Code::NamedReturnValues,
            "#run { return a = 1; };\nmain :: () {}"
        )
    );
}

#[test]
fn a_return_value_that_is_not_named_by_the_procedure() {
    assert_snapshot!(
        "no-return-value",
        rejected(
            Code::NoReturnValue,
            "f :: () -> (a: int, b: int) { return a = 1, c = 2; }\nmain :: () { f(); }"
        )
    );
}

#[test]
fn a_for_loop_over_a_type_with_no_expansion() {
    assert_snapshot!(
        "no-visible-iterating",
        rejected(
            Code::NoVisibleIterating,
            "S :: struct { v: int; }\nmain :: () { s: S; for s { } }"
        )
    );
}

#[test]
fn an_uninitialized_value_outside_a_declaration() {
    assert_snapshot!(
        "only-allowed-declaration",
        rejected(
            Code::OnlyAllowedDeclaration,
            "f :: (a: int) {}\nmain :: () { f(---); }"
        )
    );
}

#[test]
fn an_index_operator_that_returns_a_value() {
    assert_snapshot!(
        "operator-must-return",
        rejected(
            Code::OperatorMustReturn,
            "S :: struct { v: int; }\noperator *[] :: (s: *S, i: int) -> int { return 0; }\nmain :: () { s: S; x := *s[0]; }"
        )
    );
}

#[test]
fn a_placeholder_that_no_code_defines() {
    assert_snapshot!(
        "placeholder-never-defined",
        rejected(
            Code::PlaceholderNeverDefined,
            "#placeholder WIDTH;\nDOUBLE :: #run WIDTH * 2;\nmain :: () {}"
        )
    );
}

#[test]
fn a_polymorphic_type_pattern_used_as_a_value() {
    assert_snapshot!(
        "polymorphic-type-pattern",
        rejected(
            Code::PolymorphicTypePattern,
            "Pat :: #type (value: *$T);\nmain :: () { y := Pat; }"
        )
    );
}

/// A variable has one type, so a type with variables in it is refused the same way wherever the
/// variable is declared and however the type is written.
#[test]
fn a_variable_of_a_polymorphic_type() {
    for source in [
        "main :: () { f: (x: $T) -> T; }",
        "f: (x: $T) -> T;\nmain :: () { f = null; }",
        "S :: struct { f: (x: $T) -> T; }\nmain :: () { s: S; }",
        "main :: () { f: #type (x: $T) -> T; }",
        "Shape :: #type (x: $T) -> T;\nmain :: () { f: Shape; }",
        "Shape :: #type (x: $T) -> T;\nf: Shape;\nmain :: () { f = null; }",
        "Shape :: #type (x: $T) -> T;\nS :: struct { f: Shape; }\nmain :: () { s: S; }",
        "main :: () { f: [2] (x: $T) -> T; }",
        "main :: () { f: *(x: $T) -> T; }",
    ] {
        let message = rejected(Code::PolymorphicTypePattern, source);

        assert!(
            message.contains("the polymorphic type `($) -> $` is a pattern"),
            "{source}: {message}"
        );
    }
}

#[test]
fn push_context_of_something_that_is_not_a_context() {
    assert_snapshot!(
        "push-context",
        rejected(Code::PushContext, "main :: () { push_context 5 { } }")
    );
}

#[test]
fn a_return_value_given_twice() {
    assert_snapshot!(
        "return-value",
        rejected(
            Code::ReturnValue,
            "f :: () -> (int, b: int) { return 1, b = 2, b = 3; }\nmain :: () { f(); }"
        )
    );
}

#[test]
fn types_compared_with_an_ordering_operator() {
    assert_snapshot!(
        "types-only-compared",
        rejected(Code::TypesOnlyCompared, "main :: () { x := int < float; }")
    );
}

#[test]
fn an_extension_type_jaic_does_not_have() {
    assert_snapshot!(
        "unknown-jaic-extension",
        rejected(
            Code::UnknownJaicExtension,
            "main :: () { x : #jaic_type foo; }"
        )
    );
}

#[test]
fn a_run_that_needs_itself() {
    assert_snapshot!(
        "cyclic-compile-time",
        rejected(
            Code::CyclicCompileTime,
            "S :: struct ($N: int) { }\nmain :: () { s: S(#run main()); }"
        )
    );
}

#[test]
fn a_run_that_never_ends() {
    let mut options = Options::host();

    options.runtime_support = false;
    options.eval_step_limit = Some(1000);
    let mut fs = VirtualFs::default();

    fs.insert(
        "/main.jai",
        "spin :: () { while true {} }\nouter :: () { spin(); }\n#run outer();\nmain :: () {}"
            .as_bytes(),
    );
    let mut compiler = Compiler::new(options, Arc::new(fs));
    let result = compiler.compile_program(Path::new("/main.jai"));

    assert_snapshot!(
        "execution-budget-exhausted",
        rendered(Code::ExecutionBudgetExhausted, (compiler, result))
    );
}

// -- modules --------------------------------------------------------------------

#[test]
fn a_load_of_a_directory() {
    assert_snapshot!(
        "module-directory-not-file",
        rejected_with_modules(
            Code::ModuleDirectoryNotFile,
            "#load \"/modules\";\nmain :: () {}",
            &[("/modules/Empty/module.jai", "")]
        )
    );
}

#[test]
fn a_module_parameter_with_no_argument() {
    assert_snapshot!(
        "module-missing-argument-parameter",
        rejected_with_modules(
            Code::ModuleMissingArgumentParameter,
            "M :: #import \"M\"(A=1);\nmain :: () {}",
            &[(
                "/modules/M/module.jai",
                "#module_parameters(A: int, B: int);"
            )]
        )
    );
}

#[test]
fn a_module_parameter_default_that_is_not_a_constant() {
    assert_snapshot!(
        "module-parameter-must-bind",
        rejected_with_modules(
            Code::ModuleParameterMustBind,
            "M :: #import \"M\";\nmain :: () {}",
            &[(
                "/modules/M/module.jai",
                "Bas :: struct($N: int) {}\n#module_parameters(A: $T = Bas);"
            )]
        )
    );
}

#[test]
fn poke_name_without_a_module() {
    assert_snapshot!(
        "module-poke-name",
        rejected(Code::ModulePokeName, "#poke_name Basic;\nmain :: () {}")
    );
}

#[test]
fn poke_name_of_something_that_is_not_a_module() {
    assert_snapshot!(
        "module-poke-name-2",
        rejected(Code::ModulePokeName2, "#poke_name 5 foo;\nmain :: () {}")
    );
}

#[test]
fn a_standard_library_internal_file_loaded_from_a_program() {
    let mut fs = VirtualFs::default();

    fs.insert("/stdlib/prelude/module.jai", "".as_bytes());
    fs.insert(
        "/stdlib/internal/basic-context/print-types.jai",
        "".as_bytes(),
    );
    fs.insert(
        "/main.jai",
        "#load \"/stdlib/internal/basic-context/print-types.jai\";\nmain :: () {}".as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/stdlib".into()];
    options.set_stdlib(&fs, Path::new("/stdlib"));
    let mut compiler = Compiler::new(options, Arc::new(fs));
    let result = compiler.compile_program(Path::new("/main.jai"));

    assert_snapshot!(
        "module-standard-library-internal",
        rendered(Code::ModuleStandardLibraryInternal, (compiler, result))
    );
}

/// Compiles `source` as one program source against a library with an internal module.
fn compile_importing_internal(
    source: impl FnOnce(String) -> ProgramSource,
) -> Result<(), jaic::diagnostics::Code> {
    let mut fs = VirtualFs::default();

    fs.insert("/stdlib/prelude/module.jai", "".as_bytes());
    fs.insert(
        "/stdlib/internal/inner/module.jai",
        "inner_value :: 7;".as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/stdlib".into()];
    options.set_stdlib(&fs, Path::new("/stdlib"));
    let mut compiler = Compiler::new(options, Arc::new(fs));
    let text = "#import \"internal/inner\";\nmain :: () {}".to_string();

    compiler
        .compile_sources(&[source(text)])
        .map_err(|error| error.code)
}

#[test]
fn code_a_user_adds_cannot_import_standard_library_internals() {
    assert_eq!(
        compile_importing_internal(ProgramSource::String),
        Err(Code::ModuleStandardLibraryInternal)
    );
}

#[test]
fn source_jaic_generates_may_import_standard_library_internals() {
    assert_eq!(compile_importing_internal(ProgramSource::Generated), Ok(()));
}

#[test]
fn more_module_arguments_than_parameters() {
    assert_snapshot!(
        "module-too-many-parameters",
        rejected_with_modules(
            Code::ModuleTooManyParameters,
            "M :: #import \"M\"(A=1, B=2);\nmain :: () {}",
            &[("/modules/M/module.jai", "#module_parameters(A: int);")]
        )
    );
}

#[test]
fn a_module_argument_given_twice_is_reported_at_the_import() {
    assert_snapshot!(
        "module-parameter-supplied-twice",
        rejected_with_modules(
            Code::ModuleParameterInvalid,
            "M :: #import \"M\"(A=1, A=2);\nmain :: () {}",
            &[(
                "/modules/M/module.jai",
                "#module_parameters(A: int, B := 0);"
            )]
        )
    );
}

#[test]
fn a_module_argument_of_the_wrong_kind_notes_the_import() {
    assert_snapshot!(
        "module-parameter-wrong-kind",
        rejected_with_modules(
            Code::ModuleParameterInvalid,
            "M :: #import \"M\"(A=\"x\");\nmain :: () {}",
            &[("/modules/M/module.jai", "#module_parameters(A: int);")]
        )
    );
}

// -- interpolated strings -------------------------------------------------------

const INTERPOLATES: &str = "#import \"Basic\";
describe :: (s: string, args: ..Any) -> int { return args.count; } @Interpolates(\"plain\")
";

#[test]
fn inline_holes_mixed_with_arguments() {
    assert_snapshot!(
        "mix-inline-holes",
        rejected_with_stdlib(
            Code::MixInlineHoles,
            &format!("{INTERPOLATES}x := 1;\n#run describe(\"a %x\", 2);\nmain :: () {{}}")
        )
    );
}

#[test]
fn an_empty_inline_hole() {
    assert_snapshot!(
        "inline-hole-empty",
        rejected_with_stdlib(
            Code::InlineHoleEmpty,
            &format!("{INTERPOLATES}#run describe(\"a %( ) b\");\nmain :: () {{}}")
        )
    );
}

#[test]
fn an_inline_hole_that_is_not_text() {
    assert_snapshot!(
        "inline-hole",
        rejected_with_stdlib(
            Code::InlineHole,
            &format!("{INTERPOLATES}#run describe(\"a %(\\xff) b\");\nmain :: () {{}}")
        )
    );
}

// -- cross compiles -------------------------------------------------------------

/// `source` compiled for an operating system other than the host's, so `#run,host` code runs in an
/// isolated compiler on every host.
fn cross_compiled(source: &str) -> (Compiler, jaic::sema::Result<()>) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let other_os = if cfg!(target_os = "linux") {
        TargetOs::MacOS
    } else {
        TargetOs::Linux
    };

    jaic::target::select_os_cpu(&mut options, Some(other_os), None);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    let result = compiler.compile_sources(&[ProgramSource::String(source.into())]);

    (compiler, result)
}

/// The runs stand at one place each of its own inserted text.
#[test]
fn host_runs_of_two_inserted_texts_are_two_runs() {
    let (c, result) = cross_compiled(
        "twice :: (x: int) -> int { return x * 2; }\n\
         #insert \"A :: #run,host twice(1);\";\n\
         #insert \"B :: #run,host twice(5);\";\n\
         #assert A == 2;\n#assert B == 10;\nmain :: () {}\n",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn a_host_run_that_names_a_local_of_its_procedure() {
    assert_snapshot!(
        "run-host-unsupported",
        rendered(
            Code::RunHostUnsupported,
            cross_compiled(
                "x :: 5;\nf :: () { x :: 6; y :: #run,host x; #assert y == 6; }\nmain :: () { f(); }"
            )
        )
    );
}

#[test]
fn a_run_result_of_a_distinct_type_in_a_cross_build() {
    assert_snapshot!(
        "host-import-unsupported",
        rendered(
            Code::HostImportUnsupported,
            cross_compiled(
                "Money :: #type,distinct int;\nx : Money : #run,host cast(Money) 5;\nmain :: () {}"
            )
        )
    );
}

// -- compiler operations --------------------------------------------------------

#[test]
fn a_compiler_operation_with_the_wrong_signature() {
    assert_snapshot!(
        "api-incompatible-signature-compiler",
        rejected_with_stdlib(
            Code::ApiIncompatibleSignatureCompiler,
            "compiler_wait_for_message :: () #compiler;\n#run { value := compiler_wait_for_message; }\nmain :: () {}"
        )
    );
}

#[test]
fn a_compiler_operation_with_a_record_that_lacks_a_field() {
    assert_snapshot!(
        "api-incompatible-records-compiler",
        rejected_with_stdlib(
            Code::ApiIncompatibleRecordsCompiler,
            "Version :: struct { major: s64; minor: s64; }\nversion :: (result: *Version) -> string #compiler \"compiler_get_version_info\";\n#run { value := version; }\nmain :: () {}"
        )
    );
}

#[test]
fn a_compiler_operation_whose_record_is_declared_twice() {
    assert_snapshot!(
        "api-compiler-operation-finds",
        rejected_with_stdlib(
            Code::ApiCompilerOperationFinds,
            "C :: #import \"Compiler\";\nCode_Node :: struct { kind: s64; }\nget_nodes :: (code: Code) -> *C.Code_Node, [] *Code_Node #compiler \"compiler_get_nodes\";\n#run { value := get_nodes; }\nmain :: () {}"
        )
    );
}

#[test]
fn two_constants_that_need_each_other() {
    assert_snapshot!(
        "circular-dependency",
        rejected(
            Code::CircularDependency,
            "x :: #run y;\ny :: #run x;\nmain :: () {}"
        )
    );
}

#[test]
fn an_assert_condition_that_gives_no_value() {
    assert_snapshot!(
        "condition-must-compile",
        rejected(Code::ConditionMustCompile, "#assert main();\nmain :: () {}")
    );
}

#[test]
fn an_inserted_statement_block_in_an_expression() {
    assert_snapshot!(
        "insert-statement-block",
        rejected(
            Code::InsertStatementBlock,
            "main :: () { x := #insert #code { y := 1; z := 2; }; }"
        )
    );
}

#[test]
fn an_inserted_statement_in_an_expression() {
    assert_snapshot!(
        "insert-statement-expression",
        rejected(
            Code::InsertStatementExpression,
            "main :: () { x := #insert #code y := 1; }"
        )
    );
}

#[test]
fn a_target_constant_without_the_preload_module() {
    assert_snapshot!(
        "preload-missing-declaration",
        rejected(Code::PreloadMissingDeclaration, "main :: () { x := OS; }")
    );
}

#[test]
fn a_negative_temporary_storage_size() {
    let mut options = Options::host();

    options.runtime_support = false;
    options.temporary_storage_size = -1;
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));
    let result = compiler
        .compile_sources(&[ProgramSource::String("main :: () {}".into())])
        .and_then(|()| compiler.finalize_runtime_configuration());

    assert_snapshot!(
        "runtime-configuration-invalid",
        rendered(Code::RuntimeConfigurationInvalid, (compiler, result))
    );
}

#[test]
fn a_string_added_to_a_file_the_workspace_does_not_have() {
    let mut compiler = Compiler::new(
        Options {
            runtime_support: false,
            ..Options::host()
        },
        Arc::new(VirtualFs::default()),
    );
    let result = compiler.compile_sources(&[ProgramSource::FileString(
        "x :: 1;".into(),
        jaic_syntax::source::FileId(9999),
    )]);

    assert_snapshot!(
        "build-string-scope-invalid-file",
        rendered(Code::BuildStringScopeInvalid, (compiler, result))
    );
}

#[test]
fn a_string_added_to_a_code_value_the_workspace_does_not_have() {
    let mut compiler = Compiler::new(
        Options {
            runtime_support: false,
            ..Options::host()
        },
        Arc::new(VirtualFs::default()),
    );
    let result = compiler.compile_sources(&[ProgramSource::CodeString(
        "x :: 1;".into(),
        jaic::sema::value::CodeId(9999),
    )]);

    assert_snapshot!(
        "build-string-scope-invalid-code",
        rendered(Code::BuildStringScopeInvalid, (compiler, result))
    );
}

#[test]
fn a_procedure_body_that_is_not_the_workspaces() {
    let (mut compiler, result) = compile_source("main :: () {}");

    result.unwrap();
    let error = compiler
        .modify_procedure(jaic::sema::Modification {
            body: 999_999,
            stmts: Vec::new(),
            source: "".into(),
        })
        .expect_err("a body record the workspace never exported");

    assert_snapshot!(
        "code-export-modify-procedure-invalid",
        rendered(
            Code::CodeExportModifyProcedureInvalid,
            (compiler, Err(error))
        )
    );
}

#[test]
fn a_run_without_a_value_cannot_initialize_a_global() {
    let (compiler, result) =
        test_support::compiler::compile_with_stdlib("f :: () {}\nx := #run f();\nmain :: () {}");
    let error = result.unwrap_err().render(&compiler.src.sources);

    assert!(error.contains("expression-no-value"), "{error}");
}

#[test]
fn location_of_a_code_parameter_is_where_the_code_was_written() {
    let (compiler, result) = test_support::compiler::compile_with_stdlib(
        "line_of :: (c: Code) -> s64 #expand { return #location(c).line_number; }\n\
         main :: () {\n    x := 1;\n\n    #assert line_of(x + 1) == 5;\n}",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&compiler.src.sources));
    }
}

#[test]
fn a_name_under_a_failed_static_if_names_the_failure() {
    let (compiler, result) = test_support::compiler::compile_with_stdlib(
        "C :: undefined_thing;\n#if C > 1 { I :: 1; }\n#run { x := I; }\nmain :: () {}",
    );
    let error = result.unwrap_err().render(&compiler.src.sources);

    assert!(
        error.contains("unknown identifier `undefined_thing`"),
        "{error}"
    );
}

#[test]
fn flags_given_to_a_bool_parameter() {
    assert_snapshot!(
        "flags-to-bool",
        rejected_with_stdlib(
            Code::CallMismatch,
            "F :: enum_flags { A; B; }\ng :: (b: bool) {}\nmain :: () { f: F = .A; g(f & .B); }",
        )
    );
}

#[test]
fn a_for_expansion_without_expand_is_rejected() {
    let (compiler, result) = test_support::compiler::compile_with_stdlib(
        "S :: struct {}\n\
         for_expansion :: (s: S, body: Code, flags: For_Flags) {}\n\
         main :: () { s: S; for s {} }",
    );
    let error = result.unwrap_err().render(&compiler.src.sources);

    assert!(error.contains("has to be a macro"), "{error}");
}
