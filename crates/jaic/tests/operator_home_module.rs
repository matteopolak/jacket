//! An operator finds the overloads in scope and those declared beside an operand's struct type,
//! so `a + b` behind a namespaced import (`V :: #import "Vec"`) and in a module that never imports
//! the type's module both work. An operator nothing reaches names the import or alias that has it.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::diagnostics::Diagnostic;
use jaic::sema::{Compiler, Options, VirtualFs};
use jaic::source::Applicability;

const VEC: &str = "
Vec2 :: struct { x: int; y: int; }
operator + :: (a: Vec2, b: Vec2) -> Vec2 { return .{a.x + b.x, a.y + b.y}; }
operator - :: (a: Vec2) -> Vec2 { return .{-a.x, -a.y}; }
operator == :: (a: Vec2, b: Vec2) -> bool { return a.x == b.x && a.y == b.y; }
operator [] :: (a: Vec2, i: int) -> int { return ifx i == 0 then a.x else a.y; }

Scale :: struct { k: int; }
operator * :: (a: Vec2, s: int) -> Vec2 { return .{a.x * s, a.y * s}; }
operator * :: (a: Vec2, s: Scale) -> Vec2 { return .{a.x * s.k, a.y * s.k}; }

Grid :: struct { cells: [4] int; }
operator *[] :: (g: *Grid, i: int) -> *int { return *g.cells[i]; }
";

/// A `Thing` whose module has no operators, and a module with the operator for it.
const OTHER: &str = "Thing :: struct { n: int; }";

const OPS: &str = "O :: #import \"Other\";
operator + :: (a: O.Thing, b: O.Thing) -> O.Thing { return .{a.n + b.n}; }";

/// A polymorphic struct with a generic `operator +`.
const GENERIC_OPS: &str = "Box :: struct (T: Type) { v: T; }
operator + :: (a: $T, b: T) -> T { return a; }";

/// A module that adds two vectors without the operator in scope.
const CALC: &str = "V :: #import \"Vec\";
add :: (a: V.Vec2, b: V.Vec2) -> V.Vec2 { return a + b; }
sum :: (a: $T, b: T) -> T { return a + b; }";

/// A generic `operator +` whose `#modify` turns mixed element types down.
const PICKY: &str = "Pair :: struct (T: Type) { v: T; }
operator + :: (a: $A/Pair, b: $B/Pair) -> A #modify { return A == B, \"mixed element types\"; } { return a; }";

/// Generic copies through a pointer, in a module that never imports `Vec`.
const COPY: &str = "put :: (data: *$T, i: int, value: T) { data[i] = value; }
get :: (data: *$T, i: int) -> T { return data[i]; }";

/// A type whose operator its module keeps to itself.
const HIDDEN: &str = "Secret :: struct { n: int; }
#scope_module
operator + :: (a: Secret, b: Secret) -> Secret { return .{a.n + b.n}; }";

fn compile(main: &str) -> (Result<(), Box<Diagnostic>>, Vec<Diagnostic>, Compiler) {
    let mut fs = VirtualFs::default();

    fs.insert("/modules/Vec/module.jai", VEC.as_bytes());
    fs.insert("/modules/Other/module.jai", OTHER.as_bytes());
    fs.insert("/modules/Ops/module.jai", OPS.as_bytes());
    fs.insert("/modules/Calc/module.jai", CALC.as_bytes());
    fs.insert("/modules/Generic_Ops/module.jai", GENERIC_OPS.as_bytes());
    fs.insert("/modules/Hidden/module.jai", HIDDEN.as_bytes());
    fs.insert("/modules/Picky/module.jai", PICKY.as_bytes());
    fs.insert("/modules/Copy/module.jai", COPY.as_bytes());
    fs.insert("/main.jai", main.as_bytes());
    // The reflection types a `#modify` reads.
    fs.insert(
        "/prelude/module.jai",
        test_support::compiler::bootstrap::BOOTSTRAP.as_bytes(),
    );
    let mut options = Options::host();

    options.preload = Some("/prelude/module.jai".into());

    options.runtime_support = false;
    options.import_paths = vec![PathBuf::from("/modules")];
    // The modules above are also the standard library that imports are suggested from.
    options.preload_stdlib = Some(PathBuf::from("/modules"));
    let mut compiler = Compiler::new(options, Arc::new(fs));
    let result = compiler.compile_program(Path::new("/main.jai"));
    let warnings = compiler.diag.warnings.clone();

    (result, warnings, compiler)
}

/// Compile `main`, which must succeed without a warning.
fn compiles_cleanly(main: &str) {
    let (result, warnings, compiler) = compile(main);

    if let Err(error) = result {
        panic!("{}", compiler.render(&error));
    }

    assert!(warnings.is_empty(), "{warnings:?}");
}

fn replacement(d: &Diagnostic) -> (&str, Applicability) {
    let s = &d.suggestions()[0];
    let text = s.replacements().next().expect("a replacement").1;

    (text, s.applicability)
}

#[test]
fn a_namespaced_import_finds_the_operators_of_the_operand_type() {
    compiles_cleanly(
        "V :: #import \"Vec\";
        main :: () {
            a, b: V.Vec2;
            c := a + b;
            c += b;
            d := -a;
            e := a[1];
            f := a != b;
        }",
    );
}

#[test]
fn imports_that_bring_the_operator_into_scope_find_it_once() {
    for header in [
        "#import \"Vec\"; V :: Vec2;",
        "V :: #import \"Vec\"; using V;",
        "using V :: #import \"Vec\";",
    ] {
        compiles_cleanly(&format!(
            "{header}
            main :: () {{ a, b: Vec2; c := a + b; d := -a; e := a[0]; f := a == b; }}"
        ));
    }
}

#[test]
fn a_module_that_does_not_import_the_type_module_applies_its_operators() {
    compiles_cleanly(
        "C :: #import \"Calc\"; V :: #import \"Vec\";
        main :: () { a, b: V.Vec2; c := C.add(a, b); }",
    );
}

#[test]
fn a_generic_procedure_applies_the_local_operator_of_a_local_type() {
    compiles_cleanly(
        "C :: #import \"Calc\";
        main :: () {
            P :: struct { n: int; }
            operator + :: (a: P, b: P) -> P { return .{a.n + b.n}; }
            a, b: P;
            c := C.sum(a, b);
        }",
    );
}

#[test]
fn an_operator_its_module_keeps_private_is_not_found_beside_the_type() {
    let (result, _, compiler) = compile(
        "C :: #import \"Calc\"; H :: #import \"Hidden\";
        main :: () { a, b: H.Secret; c := C.sum(a, b); }",
    );
    let error = result.expect_err("the overload is private to its module");
    let text = compiler.render(&error);

    assert!(text.contains("no `operator +` for `Secret`"), "{text}");
}

/// As for any overload set, an overload of the caller's own module wins a tie.
#[test]
fn the_callers_own_overload_wins_a_tie_with_one_beside_the_type() {
    compiles_cleanly(
        "V :: #import \"Vec\";
        operator + :: (a: V.Vec2, b: V.Vec2) -> V.Vec2 { return a; }
        main :: () { a, b: V.Vec2; c := a + b; }",
    );
}

#[test]
fn a_more_specific_overload_in_scope_beats_a_generic_one_beside_the_type() {
    compiles_cleanly(
        "G :: #import \"Generic_Ops\";
        operator + :: (a: G.Box(int), b: G.Box(int)) -> G.Box(int) { return .{a.v + b.v}; }
        main :: () { a, b: G.Box(int); c := a + b; }",
    );
}

#[test]
fn a_namespaced_alias_that_has_the_operator_is_suggested_when_the_type_module_lacks_it() {
    let (result, _, compiler) = compile(
        "T :: #import \"Other\"; P :: #import \"Ops\";
        main :: () { a, b: T.Thing; c := a + b; }",
    );
    let error = result.expect_err("the operator is in Ops, not with the type");
    let text = error.render(&compiler.src.sources);

    assert!(
        text.contains("`P` declares `operator +`: call `P.operator +(a, b)` or add `using P;`"),
        "{text}"
    );
    assert_eq!(
        text.matches("declares `operator +`").count(),
        1,
        "the call and the `using` alternative share one line: {text}"
    );
    assert_eq!(
        replacement(&error),
        ("P.operator +(a, b)", Applicability::MaybeIncorrect)
    );
}

#[test]
fn an_alias_whose_overloads_take_other_types_is_not_suggested() {
    let (result, _, compiler) = compile(
        "V :: #import \"Vec\";
        Plain :: struct { x: int; }
        main :: () { a, b: Plain; c := a + b; }",
    );
    let error = result.expect_err("`Vec`'s overloads take only its own types");
    let text = error.render(&compiler.src.sources);

    assert!(!text.contains("declares `operator +`"), "{text}");
}

#[test]
fn an_operator_no_import_has_still_fails_without_a_guess() {
    let (result, _, compiler) = compile(
        "T :: #import \"Other\";
        main :: () { a, b: T.Thing; c := a + b; }",
    );
    let error = result.expect_err("no overload anywhere in reach");
    let text = error.render(&compiler.src.sources);

    assert!(
        text.contains("no `operator +` for `Thing` and `Thing`"),
        "{text}"
    );
    assert!(!text.contains("declares `operator +`"), "{text}");
}

#[test]
fn a_unary_operator_nothing_reaches_still_fails() {
    let (result, _, compiler) = compile(
        "T :: #import \"Other\";
        main :: () { a: T.Thing; c := -a; }",
    );
    let text = result
        .expect_err("no overload")
        .render(&compiler.src.sources);

    assert!(text.contains("cannot negate Thing"), "{text}");
}

#[test]
fn a_mismatch_names_the_operands_and_the_overload_count() {
    let (result, _, compiler) = compile(
        "V :: #import \"Vec\";
        using V;
        T :: #import \"Other\";
        main :: () { a: V.Vec2; b: T.Thing; c := a + b; }",
    );
    let text = result
        .expect_err("no overload takes both")
        .render(&compiler.src.sources);

    assert!(
        text.contains("no `operator +` for `Vec2` and `Thing`"),
        "{text}"
    );
    assert!(!text.contains("in call to"), "{text}");
    assert!(text.contains("among"), "{text}");
}

#[test]
fn many_overloads_are_counted_and_unrelated_ones_get_no_note() {
    let overloads: String = (0..6)
        .map(|i| format!("S{i} :: struct {{ n: int; }} operator + :: (a: S{i}, b: S{i}) -> S{i} {{ return a; }}\n"))
        .collect();
    let (result, _, compiler) = compile(&format!(
        "{overloads}
        Other :: struct {{ n: int; }}
        main :: () {{ a: S0; b: Other; c := a + b; }}"
    ));
    let text = result
        .expect_err("no overload takes both")
        .render(&compiler.src.sources);

    assert!(
        text.contains("no `operator +` for `S0` and `Other` among 6 overloads"),
        "{text}"
    );
    assert!(!text.contains("is declared here"), "{text}");
}

/// The error of `main`, which has one, with the help it is shown with.
fn shown_error(result: Result<(), Box<Diagnostic>>, compiler: &Compiler) -> Diagnostic {
    let error = result.expect_err("no overload takes the operands");

    compiler
        .with_name_suggestion(&error)
        .expect("an operator's help is worked out when the error is shown")
}

fn import_suggestions(d: &Diagnostic) -> Vec<String> {
    d.suggestions()
        .iter()
        .flat_map(jaic::source::Suggestion::imports)
        .map(|i| i.module.clone())
        .collect()
}

#[test]
fn an_unrelated_struct_gets_no_import_suggestion() {
    // `Vec` and `Ops` declare `operator +`, for other types.
    let (result, _, compiler) = compile(
        "Mine :: struct { n: int; }
        main :: () { a, b: Mine; c := a + b; }",
    );
    let error = shown_error(result, &compiler);

    assert!(import_suggestions(&error).is_empty(), "{error:?}");
    let text = error.render(&compiler.src.sources);

    assert!(!text.contains("is declared in the"), "{text}");
}

#[test]
fn a_module_with_an_overload_for_the_operands_is_suggested() {
    let (result, _, compiler) = compile(
        "T :: #import \"Other\";
        main :: () { a, b: T.Thing; c := a + b; }",
    );
    let error = shown_error(result, &compiler);

    // `Ops` takes `Thing`; `Vec` declares `operator +` for another type.
    assert_eq!(import_suggestions(&error), ["Ops"]);
    let text = error.render(&compiler.src.sources);

    assert!(
        text.contains("`operator +` is declared in the `Ops` module"),
        "{text}"
    );
}

#[test]
fn a_unary_operator_no_module_overloads_gets_no_import_suggestion() {
    let (result, _, compiler) = compile(
        "T :: #import \"Other\";
        main :: () { a: T.Thing; c := -a; }",
    );
    let error = shown_error(result, &compiler);

    assert!(import_suggestions(&error).is_empty(), "{error:?}");
}

#[test]
fn a_literal_operand_takes_its_type_from_the_overload_beside_the_type() {
    compiles_cleanly(
        "V :: #import \"Vec\";
        main :: () {
            a: V.Vec2;
            b := a * 2;
            c := a * .{3};
            d := a * V.Scale.{4};
        }",
    );
}

#[test]
fn the_pointer_index_operator_is_found_beside_the_type() {
    compiles_cleanly(
        "V :: #import \"Vec\";
        main :: () {
            g: V.Grid;
            g[1] = 5;
            x := g[1];
            p := *g[2];
            q := *g;
            q[3] += 1;
        }",
    );
}

#[test]
fn a_modify_that_rejects_every_overload_does_not_ask_for_the_import_it_has() {
    let (result, _, compiler) = compile(
        "P :: #import \"Picky\";
        main :: () { a: P.Pair(int); b: P.Pair(float); c := a + b; }",
    );
    let error = shown_error(result, &compiler);
    let text = error.render(&compiler.src.sources);

    assert!(text.contains("mixed element types"), "{text}");
    assert!(import_suggestions(&error).is_empty(), "{text}");
    assert!(!text.contains("is declared in the"), "{text}");
    assert!(!text.contains("declares `operator +`"), "{text}");
}

#[test]
fn a_modify_that_rejects_a_plain_import_does_not_ask_for_it_again() {
    let (result, _, compiler) = compile(
        "#import \"Picky\";
        main :: () { a: Pair(int); b: Pair(float); c := a + b; }",
    );
    let error = shown_error(result, &compiler);
    let text = error.render(&compiler.src.sources);

    assert!(import_suggestions(&error).is_empty(), "{text}");
    assert!(!text.contains("is declared in the"), "{text}");
}

#[test]
fn a_pointer_indexed_in_a_module_that_does_not_import_the_type_module_is_a_pointer() {
    // `Copy` indexes a `*T` and never imports `Vec`, so `Grid`'s `operator *[]` is not what its
    // `data[i]` means there: the pointer steps to the next `Grid`.
    compiles_cleanly(
        "#import \"Copy\"; V :: #import \"Vec\";
        verify :: () -> bool {
            grids: [3] V.Grid;
            g: V.Grid;
            g.cells[1] = 7;
            put(grids.data, 2, g);
            h := get(grids.data, 2);
            return grids[2].cells[1] == 7 && h.cells[1] == 7 && grids[0].cells[1] == 0;
        }
        #assert verify();
        main :: () {}",
    );
}
