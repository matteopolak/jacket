//! A compile answers a `#modify` block from what it gave for the same names when nothing it could
//! have read has changed. Each program states what running the block for every call gives.
//!
//! Ours: jaic's own compile pipeline
use test_support::compiler::compile_with_stdlib;

fn compiles(source: &str) {
    let (compiler, result) = compile_with_stdlib(source);

    if let Err(error) = result {
        panic!("{source}\n{}", error.render(&compiler.src.sources));
    }
}

#[test]
fn a_block_that_changes_a_variable_is_run_for_each_call() {
    compiles(
        "#no_reset calls := 0;\n\
         size :: (x: $T) -> int #modify { calls += 1; T = ifx calls & 1 then u8 else u16; return true; } {\n\
             return size_of(T);\n\
         }\n\
         main :: () {\n\
             A :: #run size(1); B :: #run size(1); C :: #run size(1); D :: #run size(1);\n\
             #assert A == 1; #assert B == 2; #assert C == 1; #assert D == 2;\n\
             #assert #run calls == 4;\n\
         }",
    );
}

#[test]
fn a_block_sees_the_variables_that_runs_changed() {
    compiles(
        "#no_reset wide := false;\n\
         set :: (to: bool) -> bool { wide = to; return true; }\n\
         size :: (x: $T) -> int #modify { T = ifx wide then u16 else u8; return true; } {\n\
             return size_of(T);\n\
         }\n\
         main :: () {\n\
             A :: #run size(1); #assert A == 1;\n\
             #assert #run set(true);\n\
             B :: #run size(1); #assert B == 2;\n\
             #assert #run set(false);\n\
             C :: #run size(1); #assert C == 1;\n\
         }",
    );
}

#[test]
fn a_block_sees_the_declarations_made_since_it_last_ran() {
    compiles(
        "pick :: (n: s64) -> Type { return u16; }\n\
         size :: (x: $T) -> int #modify { n: u8 = 1; T = pick(n); return true; } {\n\
             return size_of(T);\n\
         }\n\
         more :: () -> string {\n\
             if size(1) + size(1) != 4 return \"\";\n\
             return \"pick :: (n: u8) -> Type { return u8; }\";\n\
         }\n\
         #insert #run more();\n\
         main :: () { A :: #run size(1); #assert A == 1; }",
    );
}

#[test]
fn a_block_that_refuses_calls_names_the_call_that_is_wrong() {
    let (compiler, result) = compile_with_stdlib(
        "only :: (x: $T) -> int #modify { return T == int, \"integers only\"; } { return 1; }\n\
         main :: () {\n\
             #assert !#exists(only(1.5));\n\
             #assert #exists(only(1));\n\
             x := only(2.5);\n\
         }",
    );
    let error = result.unwrap_err().render(&compiler.src.sources);

    assert!(error.contains("integers only"), "{error}");
    assert!(error.contains(":5:"), "{error}");
}

/// The constants of a struct run while its type information is written, before they are listed
/// in it.
#[test]
fn a_block_sees_type_information_that_was_not_finished_when_it_last_ran() {
    compiles(
        "Boxed :: struct(T: Type) { x: T; N :: #run listed(Boxed(T)); }\n\
         listed :: ($V: Type, $n: int = 0) -> int #modify {\n\
             n = (cast(*Type_Info_Struct) V).members.count;\n\
             return true;\n\
         } { return n; }\n\
         count :: () -> int { return (cast(*Type_Info_Struct) type_info(Boxed(u8))).members.count; }\n\
         main :: () {\n\
             #assert #run count() == 2;\n\
             AFTER :: #run listed(Boxed(u8)); #assert AFTER == 2;\n\
         }",
    );
}
