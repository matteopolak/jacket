//! `using` a module inside a struct body makes the module's names visible there.
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn using_a_module_in_a_struct_exposes_its_names_to_the_struct() {
    let result = outcome(
        "seven :: () -> int { return 7; }
        This_Module :: #this;
        Wrapper :: struct {
            Module :: This_Module;
            using,only(seven) Module;
            run :: () -> int { return seven(); }
        }
        #assert Wrapper.run() == 7;",
    );

    assert_eq!(result, Ok(()));
}
