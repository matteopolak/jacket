//! `using` a module inside a struct body makes the module's names visible there.
use test_support::compiler::{compile_source, compile_with_stdlib};

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

fn outcome_with_stdlib(source: &str) -> Result<(), String> {
    let (c, result) = compile_with_stdlib(source);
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

#[test]
fn using_a_module_imported_inside_the_struct_exposes_its_names() {
    let result = outcome_with_stdlib(
        "#import \"Basic\";
        V :: struct {
            M :: #import \"Math\";
            using M;
            x: float;
            root :: (v: V) -> float { return sqrt(v.x); }
        }
        main :: () { v: V; v.x = 4; print(\"%\\n\", V.root(v)); }",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn using_only_on_a_module_imported_inside_the_struct() {
    let result = outcome_with_stdlib(
        "#import \"Basic\";
        V :: struct {
            M :: #import \"Math\";
            using,only(sqrt) M;
            x: float;
            root :: (v: V) -> float { return sqrt(v.x); }
        }
        main :: () { print(\"%\\n\", V.root(.{ 4 })); }",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn using_an_undeclared_name_in_a_struct_still_errors() {
    let result = outcome(
        "V :: struct {
            using Missing;
            x: float;
        }",
    );

    assert!(result.unwrap_err().contains("Missing"));
}

#[test]
fn using_import_declaration_in_a_struct_declares_and_uses_the_module() {
    let result = outcome_with_stdlib(
        "#import \"Basic\";
        V :: struct {
            x: float;
            using M :: #import \"Math\";
            root :: (v: V) -> float { return sqrt(v.x); }
            again :: (v: V) -> float { return M.sqrt(v.x); }
        }
        main :: () { print(\"%\\n\", V.root(.{ 4 })); }",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn unnamed_import_in_a_struct_exposes_the_module_to_the_struct() {
    let result = outcome_with_stdlib(
        "#import \"Basic\";
        V :: struct {
            x: float;
            #import \"Math\";
            root :: (v: V) -> float { return sqrt(v.x); }
        }
        main :: () { print(\"%\\n\", V.root(.{ 4 })); }",
    );

    assert_eq!(result, Ok(()));
}
