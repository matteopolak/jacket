//! A `#type` alias written with type variables is a pattern: using it as a value is an error at
//! compile time, not a failure when the program runs. The default of a `$` parameter is read with
//! the parameters before it.
//! Ours: two procedures of one file that bind equal values to other names or types.
use test_support::compiler::compile_source;

const ALIAS: &str = "Iter :: #type (value: *$T, n: int);\n";

fn rejection(body: &str) -> String {
    let (c, result) = compile_source(&format!("{ALIAS}{body}"));
    let error = result.expect_err("a polymorphic type alias is not a value");

    error.render(&c.src.sources)
}

#[test]
fn polymorphic_alias_as_a_value_is_rejected() {
    for body in [
        "main :: () { t: Type = Iter; }",
        "main :: () { t := Iter; }",
        "show :: (a: Any) {}\nmain :: () { show(Iter); }",
    ] {
        let message = rejection(body);

        assert!(
            message.contains("is a pattern, not a value"),
            "{body}\n{message}"
        );
    }
}

#[test]
fn a_default_sees_the_parameters_of_its_own_procedure() {
    let (c, result) = compile_source(
        "f :: ($A: int, $x := A * 2) -> int { return x; }\n\
         g :: ($B: int, $x := B * 3) -> int { return x; }\n\
         size :: ($v, $s := size_of(type_of(v))) -> int { return s; }\n\
         #assert #run f(1) == 2;\n#assert #run g(1) == 3;\n\
         #assert #run size(cast(u8) 1) == 1;\n#assert #run size(cast(s64) 1) == 8;\n\
         main :: () {}\n",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&c.src.sources));
    }
}
