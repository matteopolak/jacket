//! Each rejected construct is an error with a code of its own,
//! in the program and in an imported module alike.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::diagnostics::Code;
use jaic::diagnostics::Diagnostic;
use jaic::sema::Compiler;
use test_support::compiler::compile_virtual;

/// The types the compiler wants from the preload file: a dynamic array carries an `Allocator`
/// and `#caller_location` has a `Source_Code_Location`.
const PRELUDE: &str = "Allocator :: struct { proc: *void; data: *void; }
Source_Code_Location :: struct { fully_pathed_filename: string; line_number: s64; character_number: s64; }";

/// A compile of `main` (`/main.jai`) with `modules` (name, source) importable.
fn compile(main: &str, modules: &[(&str, &str)]) -> (Result<(), Box<Diagnostic>>, Compiler) {
    let paths: Vec<String> = modules
        .iter()
        .map(|(name, _)| format!("/modules/{name}/module.jai"))
        .collect();
    let mut files: Vec<(&str, &str)> = paths
        .iter()
        .zip(modules)
        .map(|(path, (_, source))| (path.as_str(), *source))
        .collect();

    files.push(("/prelude.jai", PRELUDE));
    files.push(("/main.jai", main));
    let (compiler, result) = compile_virtual(&files, "/main.jai", |options| {
        options.preload = Some("/prelude.jai".into());
        options.import_paths = vec!["/modules".into()];
        options.preload_stdlib = Some("/modules".into());
    });

    (result, compiler)
}

/// The diagnostics with `code`'s code of a program that may fail only with that code: the
/// error that stopped it and the other rejections it recorded.
fn rejections(main: &str, modules: &[(&str, &str)], code: Code) -> Vec<Diagnostic> {
    let (result, compiler) = compile(main, modules);
    let mut found = Vec::new();

    if let Err(error) = result {
        assert!(
            !(error.code != code),
            "{}",
            error.render(&compiler.src.sources)
        );

        found.push(*error);
    }

    found.extend(
        compiler
            .diag
            .warnings
            .iter()
            .filter(|w| w.code == code)
            .cloned(),
    );
    found
}

/// The one rejection with `code`, rendered; a program rejected for anything else fails the test.
fn the_error(main: &str, modules: &[(&str, &str)], code: Code) -> String {
    let (result, compiler) = compile(main, modules);
    let error = result.expect_err("the program must be rejected");

    assert_eq!(error.code, code, "{}", error.render(&compiler.src.sources));
    compiler.render(&error)
}

const COLL: &str = "Coll :: struct { x: int; }
For_Flags :: u32;
for_expansion :: (c: *Coll, body: Code, flags: For_Flags) #expand {
    `it := 1;
    `it_index := 0;
    #insert body;
}";

#[test]
fn for_over_a_type_reached_through_a_namespace_is_rejected() {
    let text = the_error(
        "M :: #import \"Coll\";
        main :: () { c: M.Coll; for c {} }",
        &[("Coll", COLL)],
        Code::NamespacedForExpansion,
    );

    assert!(
        text.contains("`for_expansion` is not in scope here: using the one declared with `Coll`"),
        "{text}"
    );
    assert!(text.contains("add `using M;` to this scope"), "{text}");
}

/// A visible `for_expansion` for some other type (Testing's for `*Bench`) does not hide the one
/// declared with the collection's type.
#[test]
fn for_over_a_namespaced_type_skips_a_visible_expansion_for_another_type() {
    let other = "Other :: struct { y: int; }
For_Flags :: u32;
for_expansion :: (o: *Other, body: Code, flags: For_Flags) #expand { #insert body; }";
    let text = the_error(
        "#import \"Other\"; M :: #import \"Coll\";
        main :: () { c: M.Coll; for c {} }",
        &[("Coll", COLL), ("Other", other)],
        Code::NamespacedForExpansion,
    );

    assert!(text.contains("add `using M;` to this scope"), "{text}");
}

#[test]
fn for_with_the_module_imported_by_name_is_accepted() {
    for header in ["#import \"Coll\";", "M :: #import \"Coll\"; using M;"] {
        let found = rejections(
            &format!("{header} main :: () {{ c: Coll; for c {{}} }}"),
            &[("Coll", COLL)],
            Code::NamespacedForExpansion,
        );

        assert!(found.is_empty(), "{header}: {found:?}");
    }
}

#[test]
fn for_through_a_pointer_with_the_module_imported_is_accepted() {
    let found = rejections(
        "#import \"Coll\"; main :: () { v: Coll; c := *v; for c {} }",
        &[("Coll", COLL)],
        Code::NamespacedForExpansion,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn for_inside_an_imported_module_is_rejected() {
    let user = "M :: #import \"Coll\";
        go :: () { c: M.Coll; for c {} }";
    let found = rejections(
        "#import \"User\"; main :: () { go(); }",
        &[("Coll", COLL), ("User", user)],
        Code::NamespacedForExpansion,
    );

    assert!(!found.is_empty(), "accepted in a module");
}

/// A program of `main` that must be rejected with `code`, rendered; and the same text as the
/// module `User` imported by a program of its own, which must be rejected too.
fn rejected_in_the_program_and_in_a_module(code: Code, main: &str, in_module: &str) -> String {
    let text = the_error(main, &[], code);
    let found = rejections(
        "#import \"User\"; main :: () { go(); }",
        &[("User", in_module)],
        code,
    );

    assert!(!found.is_empty(), "{code:?} in a module is accepted");
    text
}

/// `#place` still lays out the members after it; the program's own uses warn with the current
/// spelling, a module's do not.
#[test]
fn place_warns_in_the_program_only_and_names_overlay() {
    let (result, compiler) = compile(
        "#import \"Older\";
        Ts :: struct { a: u16; #place a; b: float64; }
        main :: () { t: Ts; t.b = 1; go(); }",
        &[(
            "Older",
            "Tm :: struct { a: u16; #place a; b: float64; }
            go :: () { t: Tm; t.b = 1; }",
        )],
    );

    result.expect("a warning does not stop the compile");
    let found: Vec<&Diagnostic> = compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::PlaceDirective)
        .collect();

    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].message, "`#place` is a deprecated directive");
    // `#place a;` is `#overlay(a)`: the suggestion replaces the whole directive.
    let [suggestion] = found[0].suggestions() else {
        panic!("{:?}", found[0].suggestions());
    };

    assert_eq!(suggestion.title, "write `#overlay(a)`");
    let [
        jaic::source::Edit::Replace {
            span,
            text,
        },
    ] = suggestion.edits.as_slice()
    else {
        panic!("{:?}", suggestion.edits);
    };

    assert_eq!(text, "#overlay(a)");
    assert_eq!(compiler.src.sources.snippet(*span), "#place a;");
}

/// `#foreign_library` and `#foreign_system_library` still declare a library; the program's own
/// uses warn with the current spelling, a module's do not.
#[test]
fn foreign_library_spellings_warn_in_the_program_only() {
    let (result, compiler) = compile(
        "#import \"Lib\";
        m :: #foreign_library \"libm\";
        c :: #foreign_system_library \"libc\";
        main :: () { }",
        &[("Lib", "z :: #foreign_library \"libz\";")],
    );

    assert!(result.is_ok(), "the program must compile");
    let found: Vec<String> = compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::ForeignLibrary)
        .map(|w| compiler.render(w))
        .collect();

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].contains("`#foreign_library` is deprecated"),
        "{}",
        found[0]
    );
    assert!(found[0].contains("write `#library`"), "{}", found[0]);
    assert!(found[1].contains("write `#system_library`"), "{}", found[1]);
}

#[test]
fn an_unnamed_library_statement_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::UnnamedLibrary,
        "#library,link_always \"libm\";
        main :: () { }",
        "#library,link_always \"libm\";
        go :: () { }",
    );

    assert!(text.contains("`#library` needs a name here"), "{text}");
}

#[test]
fn an_unnamed_library_statement_in_a_static_if_is_accepted() {
    for main in [
        "#if true { #library,link_always \"libm\"; } main :: () { }",
        "#if false { #library,system,link_always \"ws2_32\"; } else { #library,link_always \"libm\"; } main :: () { }",
        "MODE :: 1; #if MODE == { case 1; #library,link_always \"libm\"; case 2; #library,system,link_always \"Foundation\"; } main :: () { }",
    ] {
        let found = rejections(main, &[], Code::UnnamedLibrary);

        assert!(found.is_empty(), "{main}: {found:?}");
    }
}

#[test]
fn the_portable_spellings_are_accepted() {
    for leniency in [
        Code::PlaceDirective,
        Code::ForeignLibrary,
        Code::UnnamedLibrary,
    ] {
        let found = rejections(
            "T :: struct { a: int; b: int; #overlay(a) c: u8; }
            m :: #library \"libm\";
            n :: #system_library \"libm\";
            f :: () -> int { return 1; }
            main :: () { p := *(T.{1, 2}); q := #ifx true then 1 else 2; r := f(); }",
            &[],
            leniency,
        );

        assert!(found.is_empty(), "{leniency:?}: {found:?}");
    }
}

const SYS: &str = "errno :: () -> s32 { return 0; }
grab :: (size: s64, flags: s32) -> s32 { return 0; }
Shared :: struct { n: int; }";

/// Compiles `main` with `modules` and fails with the compiler's message when it is rejected.
fn compiles(main: &str, modules: &[(&str, &str)]) {
    let (result, compiler) = compile(main, modules);

    if let Err(error) = result {
        panic!("{}", error.render(&compiler.src.sources));
    }
}

/// A program may declare a procedure its import also exports, such as its own `#foreign` copy of a
/// C function a generated module now binds; its calls use the program's own.
#[test]
fn a_procedure_with_the_parameters_of_an_imported_one_is_the_one_called() {
    compiles(
        "#import \"Sys\";
        grab :: (size: s64, flags: s32) -> *void, s64 { return null, 0; }
        main :: () { a, b := grab(1, 2); }",
        &[("Sys", SYS)],
    );
}

/// A name the program declares wins over the same name an import exports, whatever the
/// declaration is.
#[test]
fn a_name_the_program_declares_wins_over_an_imported_one() {
    for declaration in ["errno: s32;", "Shared :: struct { m: int; }"] {
        compiles(
            &format!("#import \"Sys\"; {declaration} main :: () {{ }}"),
            &[("Sys", SYS)],
        );
    }
}

/// The program's own constant is the one a use finds, not the imported constant of the same name.
#[test]
fn a_constant_the_program_declares_is_the_one_used() {
    let values = "PVALUE :: 7;";

    compiles(
        "#import \"Values\";
        PVALUE :: 100;
        #assert PVALUE == 100;
        main :: () { x: [PVALUE] u8; #assert size_of(type_of(x)) == 100; }",
        &[("Values", values)],
    );
}

#[test]
fn overloads_that_differ_and_namespaced_imports_are_accepted() {
    for main in [
        "#import \"Sys\"; grab :: (size: s64) { } main :: () { }",
        "S :: #import \"Sys\"; grab :: (size: s64, flags: s32) { } errno: s32; main :: () { }",
        "#import \"Sys\"; main :: () { errno: s32; }",
    ] {
        compiles(main, &[("Sys", SYS)]);
    }
}

/// A name confined to its file does not clash with an import either.
#[test]
fn a_file_scope_declaration_may_share_a_name_with_an_import() {
    compiles(
        "#import \"Sys\";
        #scope_file
        errno: s32;
        Shared :: struct { m: int; }
        grab :: (size: s64, flags: s32) -> *void, s64 { return null, 0; }
        #scope_export
        main :: () { }",
        &[("Sys", SYS)],
    );
}

/// `#poke_name Ops operator==;` adds the program's own overload to the module's scope.
#[test]
fn a_poked_name_is_accepted_beside_the_import() {
    let ops = "Cell :: struct { v: int; }
operator == :: (a: Cell, b: Cell) -> bool { return a.v == b.v; }";

    compiles(
        "using Ops :: #import \"Ops\";
        Parcel :: struct { value: int; }
        operator == :: (a: Parcel, b: Parcel) -> bool { return a.value % 10 == b.value % 10; }
        #poke_name Ops operator==;
        main :: () { }",
        &[("Ops", ops)],
    );
}

#[test]
fn a_declaration_of_an_imported_module_is_silent() {
    let user = "#import \"Sys\";
        errno: s32;
        grab :: (size: s64, flags: s32) -> *void, s64 { return null, 0; }
        go :: () { errno = 1; a, b := grab(1, 2); }";

    compiles(
        "#import \"User\"; main :: () { go(); }",
        &[("Sys", SYS), ("User", user)],
    );
}

#[test]
fn a_float_exponent_without_a_fraction_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::FloatExponent,
        "main :: () { x := 1e20; }",
        "go :: () { x := 1e20; }",
    );

    assert!(
        text.contains("`1e20` has an exponent and no fraction"),
        "{text}"
    );
    assert!(text.contains("write `1.0e20`"), "{text}");
    let found = rejections(
        "main :: () { x := 1.0e20; y := 1.5e3; z := 0h7FEFFFFF_FFFFFFFF; w := 0x1e; }",
        &[],
        Code::FloatExponent,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn align_on_a_whole_struct_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::StructAlign,
        "S :: struct #align 64 { v: s64; }
        main :: () { s: S; }",
        "S :: struct #align 64 { v: s64; }
        go :: () { s: S; }",
    );

    assert!(
        text.contains("`#align` is not a directive of a struct as a whole"),
        "{text}"
    );
    assert!(text.contains("member: T #align N;"), "{text}");
    let found = rejections(
        "S :: struct { v: s64 #align 64; }
        T :: struct { u: union { a: [8] u8; b: u32; } #align 1; w: u32; }
        main :: () { s: S; t: T; }",
        &[],
        Code::StructAlign,
    );

    assert!(found.is_empty(), "{found:?}");
    // A constant has no storage to align.
    let text = the_error(
        "S :: struct { v: s64; } #align 64;
        main :: () { s: S; }",
        &[],
        Code::StructAlign,
    );

    assert!(text.contains("`#align` is not a directive"), "{text}");
}

#[test]
fn for_over_an_array_literal_without_a_type_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::ForOverArrayLiteral,
        "main :: () { for x: .[1, 2, 3] {} }",
        "go :: () { for x: .[1, 2, 3] {} }",
    );

    assert!(
        text.contains("`for` over an array literal needs its element type"),
        "{text}"
    );
    assert!(text.contains("for x: T.[..]"), "{text}");
    let found = rejections(
        "main :: () { for x: s64.[1, 2, 3] {} }",
        &[],
        Code::ForOverArrayLiteral,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_struct_literal_for_a_dynamic_array_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::ArrayFromStructLiteral,
        "main :: () { a: [..] s64; a = .{}; }",
        "go :: () { a: [..] s64; a = .{}; }",
    );

    assert!(
        text.contains("an untyped `.{..}` literal is not a dynamic array"),
        "{text}"
    );
    assert!(text.contains("name the type"), "{text}");
    let found = rejections(
        "main :: () { a: [..] s64; a = type_of(a).{}; }",
        &[],
        Code::ArrayFromStructLiteral,
    );

    assert!(found.is_empty(), "{found:?}");
}

/// `#target_features` is an extension the standard library's own dispatch relies on: a warning in
/// the program's files, silent in libraries, imported or loaded.
#[test]
fn target_features_warns_in_the_program_only() {
    let source = "f :: () -> s64 #target_features \"avx2\" { return 1; }";
    let (result, compiler) = compile(&format!("{source}\nmain :: () {{ f(); }}"), &[]);

    result.expect("a warning does not stop the compile");

    let found: Vec<_> = compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::TargetFeatures)
        .collect();

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .message
            .contains("`#target_features` is not a directive of a procedure header")
    );

    let (result, compiler) = compile(
        "L :: #import \"Lib\";\nmain :: () { L.go(); }",
        &[("Lib", &format!("{source}\ngo :: () {{ f(); }}"))],
    );

    result.expect("the library compiles");
    assert!(
        compiler
            .diag
            .warnings
            .iter()
            .all(|w| w.code != Code::TargetFeatures)
    );

    // `#load` puts a library file's declarations in the program's module.
    let (result, compiler) = compile(
        "#load \"/modules/Lib/module.jai\";\nmain :: () { f(); }",
        &[("Lib", source)],
    );

    result.expect("the loaded library file compiles");
    assert!(
        compiler
            .diag
            .warnings
            .iter()
            .all(|w| w.code != Code::TargetFeatures),
        "{:?}",
        compiler.diag.warnings
    );
}

#[test]
fn push_context_without_a_block_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::PushContextStatement,
        "run :: () {}
        main :: () { c := context; push_context c run(); }",
        "run :: () {}
        go :: () { c := context; push_context c run(); }",
    );

    assert!(text.contains("`push_context` takes a block"), "{text}");
    assert!(text.contains("push_context c { statement; }"), "{text}");
    let found = rejections(
        "run :: () {}
        main :: () { c := context; push_context c { run(); } }",
        &[],
        Code::PushContextStatement,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_main_that_returns_a_value_is_rejected() {
    let text = the_error(
        "main :: () -> s64 { return 0; }",
        &[],
        Code::MainReturnsValue,
    );

    assert!(text.contains("`main` returns a value"), "{text}");
    assert!(text.contains("exit(code)"), "{text}");
    let found = rejections(
        "#import \"User\"; main :: () { go(); }",
        &[("User", "go :: () -> s64 { return 0; }")],
        Code::MainReturnsValue,
    );

    assert!(found.is_empty(), "{found:?}");
    let found = rejections(
        "f :: () -> s64 { return 0; } main :: () { f(); }",
        &[],
        Code::MainReturnsValue,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn caller_location_outside_a_default_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::CallerLocationOutsideDefault,
        "main :: () { l := #caller_location; }",
        "go :: () { l := #caller_location; }",
    );

    assert!(
        text.contains("`#caller_location` is only allowed as the default value of a parameter"),
        "{text}"
    );
    assert!(text.contains("`#location()`"), "{text}");
    let found = rejections(
        "f :: (loc := #caller_location) {}
        main :: () { f(); l := #location(); }",
        &[],
        Code::CallerLocationOutsideDefault,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn caller_location_in_a_procedure_type_default_is_accepted() {
    let found = rejections(
        "Report :: #type (message: string, loc := #caller_location) -> bool;
        Holder :: struct { report: Report; error: #type (code: s64, loc := #caller_location) -> bool; }
        main :: () { h: Holder; }",
        &[],
        Code::CallerLocationOutsideDefault,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn caller_location_default_is_filled_in_for_a_call_through_a_procedure_type() {
    let found = rejections(
        "Holder :: struct { error: #type (text: string, args: ..Any, loc := #caller_location) -> bool; }
        report :: (text: string, args: ..Any, loc := #caller_location) -> bool { return loc.line_number > 0; }
        main :: () { h: Holder; h.error = report; h.error(\"x\"); }",
        &[],
        Code::CallerLocationOutsideDefault,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn several_values_in_a_code_argument_are_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::MultiValueInCodeArgument,
        "f :: (c: Code) #expand { #insert c; }
        main :: () { f(#code { a, b := 1, 2; }); }",
        "f :: (c: Code) #expand { #insert c; }
        go :: () { f(#code { a, b := 1, 2; }); }",
    );

    assert!(
        text.contains("a comma ends a `#code` block that is a call argument"),
        "{text}"
    );
    assert!(text.contains("its own statement"), "{text}");
    let found = rejections(
        "f :: (c: Code) #expand { #insert c; }
        main :: () { f(#code { a := 1; b := 2; }); a, b := 1, 2; }",
        &[],
        Code::MultiValueInCodeArgument,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_spread_next_to_other_varargs_is_an_error_in_the_program_and_in_a_module() {
    let text = the_error(
        "f :: (xs: ..s64) {}
        main :: () { a := s64.[1, 2]; f(0, ..a); }",
        &[],
        Code::SpreadWithOtherArguments,
    );

    assert!(
        text.contains("`..` spreads into a variadic parameter by itself"),
        "{text}"
    );
    assert!(
        text.contains("collect all the values into one array"),
        "{text}"
    );
    the_error(
        "#import \"User\"; main :: () { go(); }",
        &[(
            "User",
            "f :: (xs: ..s64) {}
        go :: () { a := s64.[1, 2]; f(0, ..a); }",
        )],
        Code::SpreadWithOtherArguments,
    );
    let (result, _) = compile(
        "f :: (xs: ..s64) {}
        main :: () { a := s64.[1, 2]; f(..a); f(0, 1); }",
        &[],
    );

    result.expect("a spread by itself and plain values are accepted");
}

#[test]
fn exists_on_an_expression_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::ExistsOnExpression,
        "W :: struct (N: s64) { c :: 1; }
        main :: () { #assert #exists(W(3).c); }",
        "W :: struct (N: s64) { c :: 1; }
        go :: () { #assert #exists(W(3).c); }",
    );

    assert!(
        text.contains("`#exists` takes a name or names joined by `.`"),
        "{text}"
    );
    assert!(text.contains("there is no supported spelling"), "{text}");
    let found = rejections(
        "W :: struct { c :: 1; }
        main :: () { #assert #exists(W.c); }",
        &[],
        Code::ExistsOnExpression,
    );

    assert!(found.is_empty(), "{found:?}");
    let found = rejections(
        "once :: () #expand { #if !#exists(`seen) { `seen := 1; } }
        main :: () { once(); }",
        &[],
        Code::ExistsOnExpression,
    );

    assert!(found.is_empty(), "a backtick name is a name: {found:?}");
}

#[test]
fn a_procedure_cast_to_an_integer_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::ProcedureCastToInteger,
        "p :: () {}
        main :: () { n := cast(u64) p; }",
        "p :: () {}
        go :: () { n := cast(u64) p; }",
    );

    assert!(
        text.contains("a procedure cannot be cast to `u64` directly"),
        "{text}"
    );
    assert!(text.contains("cast(u64) cast(*void) procedure"), "{text}");
    let found = rejections(
        "p :: () {}
        main :: () { n := cast(u64) cast(*void) p; }",
        &[],
        Code::ProcedureCastToInteger,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_address_of_a_macro_constant_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::AddressOfMacroConstant,
        "m :: (x: u32) -> u8 #expand { p := cast(*u8) *x; return p.*; }
        main :: () { m(5); }",
        "m :: (x: u32) -> u8 #expand { p := cast(*u8) *x; return p.*; }
        go :: () { m(5); }",
    );

    assert!(
        text.contains("`x` is a constant here, and a constant has no address"),
        "{text}"
    );
    assert!(text.contains("copy := x;"), "{text}");
    let found = rejections(
        "m :: (x: u32) -> u8 #expand { p := cast(*u8) *x; return p.*; }
        main :: () { v: u32 = 5; m(v); }",
        &[],
        Code::AddressOfMacroConstant,
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_positional_literal_that_leaves_defaults_is_rejected() {
    let text = rejected_in_the_program_and_in_a_module(
        Code::PositionalLiteralDefaults,
        "L :: struct { a: s32; b: s32; c: u32 = 7; }
        main :: () { x: L = .{1, 2}; }",
        "L :: struct { a: s32; b: s32; c: u32 = 7; }
        go :: () { x: L = .{1, 2}; }",
    );

    assert!(
        text.contains("not enough values in this struct literal"),
        "{text}"
    );
    assert!(text.contains("name the members you set"), "{text}");

    for source in [
        "L :: struct { a: s32; b: s32; c: u32 = 7; }
        main :: () { x: L = .{1, 2, 3}; y: L = .{a = 1, b = 2}; }",
        "L :: struct { a: s32 = 1; b: s32 = 2; }
        main :: () { x: L = .{}; }",
    ] {
        let found = rejections(source, &[], Code::PositionalLiteralDefaults);

        assert!(found.is_empty(), "{found:?}");
    }
}

#[test]
fn a_positional_literal_missing_a_member_without_a_default_is_an_error() {
    let (result, _) = compile(
        "L :: struct { a: s32; b: s32; c: u32 = 7; }
        main :: () { x: L = .{1}; }",
        &[],
    );
    let error = result.expect_err("a member without a default needs a value");

    assert_eq!(error.message, "not enough values in this struct literal");
}

#[test]
fn a_bare_procedure_type_constant_is_rejected() {
    for (bare, fixed) in [
        ("(s32) -> s32", "#type (s32) -> s32"),
        (
            "(a: int, b: int) -> bool #c_call",
            "#type (a: int, b: int) -> bool #c_call",
        ),
    ] {
        let text = rejected_in_the_program_and_in_a_module(
            Code::BareProcedureType,
            &format!("F :: {bare}; main :: () {{ }}"),
            &format!("F :: {bare}; go :: () {{ f: F; }}"),
        );

        assert!(
            text.contains("a procedure type needs `#type` in a constant"),
            "{text}"
        );
        assert!(text.contains(&format!("write `{fixed}`")), "{text}");
    }
}

#[test]
fn procedure_types_with_type_or_in_other_positions_are_accepted() {
    let found = rejections(
        "Callback :: #type (s32) -> s32;
        Distinct :: #type,distinct (s32) -> s32;
        Alias :: Callback;
        S :: struct { cb: (s32) -> s32; }
        take :: (cb: (s32) -> s32) -> ((s32) -> s32) { return cb; }
        double :: (x: s32) -> s32 { return x * 2; }
        main :: () {
            f: (s32) -> s32 = double;
            g := cast((s32) -> s32) double;
            h :: (x: s32) -> s32 { return x; };
            s: S; s.cb = double; take(f); g(1); h(2);
        }",
        &[],
        Code::BareProcedureType,
    );

    assert!(found.is_empty(), "{found:?}");
}

/// The sorted messages of the `deprecated-backtick` warnings of a compile that must succeed.
fn backtick_warnings(main: &str, modules: &[(&str, &str)]) -> Vec<String> {
    let (result, compiler) = compile(main, modules);

    result.expect("a warning does not stop the compile");
    let mut found: Vec<String> = compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::DeprecatedBacktick)
        .map(|w| w.message.clone())
        .collect();

    found.sort();
    found
}

#[test]
fn backtick_forms_with_a_replacement_warn_in_the_program() {
    let found = backtick_warnings(
        "total := 0;
        bump :: () #expand { `total += 1; `defer total -= 1; }
        leave :: (ok: bool) #expand { if !ok `return; }
        quiet :: () #expand { next := context; `push_context,defer_pop next; }
        main :: () { bump(); leave(true); quiet(); }",
        &[],
    );

    assert_eq!(
        found,
        [
            "`` `defer `` is deprecated",
            "`` `push_context,defer_pop `` is deprecated",
            "`` `return `` is deprecated",
            "`` `total `` is deprecated",
        ]
    );
}

#[test]
fn backtick_declarations_and_imported_modules_do_not_warn() {
    // A declaration in the caller has no replacement; an imported module is its author's.
    let found = backtick_warnings(
        "#import \"older\";
        declare :: () #expand { `made := 3; }
        main :: () { declare(); older_leave(); }",
        &[("older", "older_leave :: () #expand { `return; }")],
    );

    assert!(found.is_empty(), "{found:?}");
}

/// Each `prefix-dereference` warning of a compile that must succeed: its message and the
/// replacement it suggests.
fn prefix_dereference_warnings(main: &str, modules: &[(&str, &str)]) -> Vec<(String, String)> {
    let (result, compiler) = compile(main, modules);

    result.expect("a warning does not stop the compile");
    let mut found: Vec<(String, String)> = compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::PrefixDereference)
        .map(|w| {
            let titles: Vec<&str> = w.suggestions().iter().map(|s| s.title.as_str()).collect();

            (w.message.clone(), titles.join("; "))
        })
        .collect();

    found.sort();
    found
}

#[test]
fn a_prefix_dereference_warns_in_the_program_and_names_the_postfix_form() {
    let found = prefix_dereference_warnings(
        "#import \"older\";
        S :: struct { n: *int; }
        main :: () {
            x := 3;
            p := *x;
            s := S.{p};
            a := <<p;
            <<s.n = 4;
            b := <<cast(*int) p;
            c := older_read(p) + 1 << 2;
        }",
        &[("older", "older_read :: (p: *int) -> int { return <<p; }")],
    );

    assert_eq!(
        found,
        [
            (
                "`<<cast(*int) p` is deprecated".to_string(),
                "write `(cast(*int) p).*`".to_string()
            ),
            ("`<<p` is deprecated".to_string(), "write `p.*`".to_string()),
            (
                "`<<s.n` is deprecated".to_string(),
                "write `s.n.*`".to_string()
            ),
        ]
    );
}

#[test]
fn a_repeated_add_context_member_is_reported_at_the_later_declaration() {
    let first = "#add_context shared: int;";
    let second = "#add_context shared: float;";
    let main = "#import \"First\"; #import \"Second\"; main :: () {}";
    let (result, compiler) = compile(main, &[("First", first), ("Second", second)]);
    let error = result.expect_err("two modules declare the member `shared`");
    let text = error.render(&compiler.src.sources);

    assert_eq!(error.code, Code::StructMemberDeclared, "{text}");
    assert!(
        text.contains("member `shared` is declared more than once"),
        "{text}"
    );
    assert!(!text.contains("in call to"), "{text}");
    assert!(text.contains("`shared` is first declared here"), "{text}");
}
