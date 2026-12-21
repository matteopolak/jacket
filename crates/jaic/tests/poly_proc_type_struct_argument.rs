//! Ours: a `#type` with `$T` as the argument of a polymorphic struct names a shape, and its instance is shared
//! A `#type` with `$T` in it, passed as the argument of a polymorphic struct, names a shape.
use test_support::compiler::compile_with_prelude;

const SOURCE: &str =
    include_str!("../../../tests/compiler/semantics/poly-proc-type-struct-argument.jai");

#[test]
fn polymorphic_procedure_type_is_a_struct_argument() {
    if let Err(error) = compile_with_prelude(&format!("{SOURCE}\n#assert(check() == 0);")) {
        panic!("{error}");
    }
}
