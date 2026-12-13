//! A procedure made with `#bake_arguments` joins the overload set of its name.
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn a_baked_procedure_and_a_procedure_share_a_name() {
    let result = outcome(
        "combine :: (value: s32, mode: s32) -> s32 { return value + mode; }
        save :: #bake_arguments combine(mode = 10);
        save :: (name: string) -> s32 { return cast(s32) name.count; }
        baked :: #run save(3);
        plain :: #run save(\"four\");
        #assert(baked == 13 && plain == 4);",
    );

    assert_eq!(result, Ok(()));
}
