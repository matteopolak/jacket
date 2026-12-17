//! A constant, procedure or type of a body can be used above the line that declares it; a
//! variable cannot (`tests/spec/constants.jai`).
//!
//! Cites: [@jblow-stream-2023-07-20-compiler-situation, 1:24:38], [@jblow-stream-2022-01-01-making-value-people, 1:52:58]

use jaic::diagnostics::Code;
use test_support::compiler::compile_with_modules as compile;

fn accepted(main: &str) {
    compile(main, &[]).expect("accepted");
}

#[test]
fn a_procedure_called_above_its_declaration_is_accepted() {
    accepted("main :: () { foo(); foo :: () { } }");
    accepted(
        "main :: () {
            even :: (n: int) -> bool { if n == 0 return true; return odd(n - 1); }
            odd :: (n: int) -> bool { if n == 0 return false; return even(n - 1); }
            x := even(4);
        }",
    );
}

#[test]
fn a_type_and_a_constant_used_above_their_declarations_are_accepted() {
    accepted("main :: () { x: T; T :: struct { a: int = 3; } y := x.a; }");
    accepted("main :: () { A :: B; B :: 1; y := A; }");
    accepted("main :: () { y := BELOW * 2; BELOW :: 3; }");
}

#[test]
fn compile_time_uses_above_the_declaration_are_accepted() {
    accepted("main :: () { v :: #run g(); g :: () -> int { return 5; } y := v; }");
    accepted("main :: () { #assert K == 3; K :: 3; y := K; }");
    accepted("main :: () { #if K == 3 { } K :: 3; y := K; }");
}

#[test]
fn a_constant_above_its_use_and_a_use_in_a_nested_procedure_are_accepted() {
    accepted("main :: () { limit :: 3; bar :: () { } foo :: () { bar(); } x := limit; foo(); }");
    accepted(
        "main :: () {
            outer :: () -> int {
                inner :: () -> int { return later(); }
                return inner();
            }
            later :: () -> int { return 7; }
            x := outer();
        }",
    );
}

#[test]
fn the_same_holds_in_an_imported_module() {
    compile(
        "#import \"Lib\";\nmain :: () { go(); }",
        &[("Lib", "go :: () { foo(); foo :: () { } }")],
    )
    .expect("accepted");
}

#[test]
fn a_variable_used_above_its_declaration_is_an_error() {
    let error = compile("main :: () { y := x; x := 3; }", &[]).unwrap_err();

    assert_eq!(error.code, Code::UnknownIdentifier, "{error:?}");
}

#[test]
fn struct_bodies_are_declarative_even_inside_ordered_procedures() {
    for parameter in ["", "(N:int)"] {
        let instance = if parameter.is_empty() {
            "Box"
        } else {
            "Box(1)"
        };

        for before in [true, false] {
            let declaration = "later :: 3; make :: ()->string {return \"value:int = 42;\";}";
            let object = format!("box:{instance};");
            let tail = if before {
                format!("{object} {declaration}")
            } else {
                format!("{declaration} {object}")
            };

            compile(&format!("main :: () {{ Box :: struct{parameter} {{ cells:[later]int; #insert #run make(); }} {tail} }}"), &[]).unwrap();
        }
    }
}

#[test]
fn generic_headers_observe_the_instantiation_site() {
    compile(
        "main :: () { Box :: struct(N:Later) { x:int; } Later :: int; box:Box(1); }",
        &[],
    )
    .unwrap();
    accepted("main :: () { Box :: struct(N:Later) { x:int; } box:Box(1); Later :: int; }");
}

#[test]
fn a_struct_member_naming_a_later_variable_is_an_error() {
    let error = compile(
        "main :: () { R :: struct { items:[n]int; } n:=3; r:R; }",
        &[],
    )
    .unwrap_err();

    assert_eq!(error.code, Code::LocalNotAccessible, "{error:?}");
}
