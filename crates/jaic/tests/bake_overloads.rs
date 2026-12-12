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

#[test]
fn constants_baked_into_one_procedure_twice_make_two_overloads() {
    let result = outcome(
        "A :: struct { v: s32; }
        B :: struct { v: s32; w: s32; }
        first_of :: inline (item: $T) -> $R { return item.v; }
        pick :: #bake_constants first_of(T = A, R = s32);
        pick :: #bake_constants first_of(T = B, R = s32);
        a := A.{ 3 };
        b := B.{ 4, 5 };
        total :: #run pick(a) + pick(b);
        #assert(total == 7);",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn arguments_baked_into_different_procedures_make_overloads_of_one_name() {
    let result = outcome(
        "add_to :: (value: s32, mode: s32) -> s32 { return value + mode; }
        join_with :: (text: string, extra: s32) -> s32 { return cast(s32) text.count + extra; }
        save :: #bake_arguments add_to(mode = 10);
        save :: #bake_arguments join_with(extra = 100);
        save :: (flag: bool) -> s32 { if flag return 1; return 0; }
        total :: #run save(3) + save(\"four\") + save(true);
        #assert(total == 13 + 104 + 1);",
    );

    assert_eq!(result, Ok(()));
}
