//! `#this` outside a struct and a procedure is the module it is written in.
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn this_at_file_scope_names_the_module() {
    let result = outcome(
        "answer :: 42;
        This_Module :: #this;
        Wrapper :: struct { Module :: This_Module; }
        #assert This_Module.answer == 42;
        #assert Wrapper.Module.answer == 42;",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn this_in_a_file_level_macro_names_the_procedure_it_expands_into() {
    let result = outcome(
        "seen: *void;
        Remember :: () #expand { seen = cast(*void) #this; }
        remembering :: () { Remember(); }
        main :: () { remembering(); }",
    );

    assert_eq!(result, Ok(()));
}
