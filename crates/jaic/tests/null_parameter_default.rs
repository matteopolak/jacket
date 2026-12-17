//! A parameter declared `p := null` takes a pointer to anything, like the local `p := null;`.
//!
//! Cites: [@jblow-2015-03-10-arguments-return-values, 0:02:39]
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn a_null_default_declares_a_void_pointer_parameter() {
    let result = outcome(
        "take :: (x: s64, user := null) -> s64 { return ifx user then x else 0; }
        value: s64;
        pointer: *void;
        given :: #run take(5, *value);
        absent :: #run take(5);
        #assert(given == 5 && absent == 0);
        #assert(type_of(pointer) == *void);",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn a_procedure_type_null_default_takes_a_void_pointer_too() {
    let result = outcome(
        "Take :: #type (x: s64, user := null);
        main :: () { v: s64; t: Take = (x: s64, user := null) {}; t(1, *v); }",
    );

    assert_eq!(result, Ok(()));
}
