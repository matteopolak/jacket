//! Declaration lookup must not request offsets from a record being laid out.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use test_support::compiler::compile_with_stdlib;

fn check(source: &str) -> Result<(), String> {
    let (compiler, result) = compile_with_stdlib(source);

    result.map_err(|error| error.render(&compiler.src.sources))
}

#[test]
fn promoted_nested_array_fields_do_not_form_storage_cycles() {
    for aggregate in ["struct", "union"] {
        for member in ["using bar: struct", "struct"] {
            for count in ["size_of(u32)", "#run size_of(u32)"] {
                let source = format!(
                    "Foo :: {aggregate} {{ {member} {{ baz: [{count}] s64; }} }}\n\
                     #assert size_of(Foo) == 32;\n\
                     #assert offset_of(Foo, \"baz\") == 0;\n\
                     main :: () {{ object: Foo; object.baz[3] = 7; }}"
                );

                check(&source).unwrap_or_else(|error| panic!("{source}\n{error}"));
            }
        }
    }
}

#[test]
fn recursive_storage_is_still_rejected() {
    let error = check("Foo :: struct { value: Foo; } main :: () {}").unwrap_err();

    assert!(error.contains("contains itself"), "{error}");
}

#[test]
fn member_defaults_that_need_their_own_struct_are_reported() {
    for source in [
        "S :: struct { a: int = S.{}.a; } main :: () {}",
        "S :: struct { a: T; } T :: struct { b: int = S.{}.a.b; } main :: () { s: S; }",
        "S :: struct { s: *S; a: int = S.{}.a + 1; } main :: () {}",
    ] {
        let error = check(source).unwrap_err();

        assert!(error.contains("cyclic-compile-time"), "{source}\n{error}");
    }
}

#[test]
fn a_member_default_may_name_a_procedure_that_uses_the_struct() {
    check(
        "S :: struct { run: () = use_it; n: int = #run seven(); }\n\
         use_it :: () { s: S; }\n\
         seven :: () -> int { return 7; }\n\
         main :: () { s: S; s.run(); }",
    )
    .unwrap();
}

#[test]
fn a_member_default_may_be_the_type_it_is_declared_in() {
    // Writing the default builds the type's info, which names its initializer.
    for main in [
        "d: D;",
        "p := initializer_of(D); d: D = ---; p(*d);",
        "info := type_info(D);",
    ] {
        let source = format!(
            "Base :: struct {{ kind: Type; }}\n\
             D :: struct {{ using base: Base; base.kind = D; n := 3; }}\n\
             main :: () {{ {main} }}"
        );

        check(&source).unwrap_or_else(|error| panic!("{source}\n{error}"));
    }
}

#[test]
fn a_description_may_name_an_initializer_that_cannot_be_built_yet() {
    // Lowering `entry_default(*Labels)` describes `Labels`, which holds an `Entry(*Labels)` whose
    // default runs `entry_default(*Labels)`.
    check(
        "entry_default :: ($T: Type) -> T { #if type_info(T).type == .ENUM { } value: T; return value; }\n\
         Entry :: struct(V: Type) { value: V = #run entry_default(V); }\n\
         Labels :: struct { nested: [..] Entry(*Labels); }\n\
         main :: () { l: Labels; e: Entry(*Labels); info := type_info(Labels); }",
    )
    .unwrap();
}

#[test]
fn a_failing_default_of_a_struct_that_holds_its_own_type_is_reported() {
    for main in ["d: D; e: D;", "info := type_info(D); d: D;"] {
        let source =
            format!("D :: struct {{ kind: Type = D; n: int = missing; }}\nmain :: () {{ {main} }}");
        let error = check(&source).unwrap_err();

        assert!(error.contains("missing"), "{source}\n{error}");
        assert!(!error.contains("never lowered"), "{source}\n{error}");
    }
}

#[test]
fn compile_time_code_may_call_an_initializer_that_was_put_off() {
    // The description of `Entry(*Labels)` is made while its default cannot be; the `#run` calls
    // the initializer it names before the program ends.
    check(
        "entry_default :: ($T: Type) -> T { #if type_info(T).type == .ENUM { } value: T; return value; }\n\
         Entry :: struct(V: Type) { value: V = #run entry_default(V); n := 7; }\n\
         Labels :: struct { nested: [..] Entry(*Labels); }\n\
         main :: () { l: Labels; e: Entry(*Labels); #assert N == 7; }\n\
         call_it :: () -> int {\n\
             info := cast(*Type_Info_Struct) type_info(Entry(*Labels));\n\
             e: Entry(*Labels) = ---; e.n = 0; info.initializer(*e); return e.n;\n\
         }\n\
         N :: #run call_it();",
    )
    .unwrap();
}
