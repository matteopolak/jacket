//! Which parameters take code: a parameter is code when its declared type is `Code`, whatever
//! name the type goes by where the procedure is declared.
use test_support::compiler::{compile_source, compile_virtual_rendered};

fn compile(files: &[(&str, &str)]) -> Result<(), String> {
    compile_virtual_rendered(files, "/main.jai", |options| {
        options.import_paths = vec!["/modules".into()];
    })
}

fn accepts(source: &str) {
    let (c, result) = compile_source(source);

    if let Err(error) = result {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn a_parameter_typed_with_an_alias_of_code_takes_code() {
    accepts(
        "Body :: Code;
        run :: (body: Body) #expand { #insert body; }
        main :: () { run(#code { x := 1; }); }",
    );
}

#[test]
fn a_parameter_typed_with_a_declared_type_takes_a_value() {
    accepts(
        "Point :: struct { x, y: int; }
        take :: (p: Point) -> int { return p.x + p.y; }
        main :: () { n := take(.{ x = 1, y = 2 }); }",
    );
}

#[test]
fn a_type_found_through_an_import_is_asked_where_the_procedure_is_declared() {
    compile(&[
        ("/modules/Aliases/module.jai", "Body :: Code;"),
        (
            "/main.jai",
            "#import \"Aliases\";
            run :: (body: Body, label: string) #expand { #insert body; }
            main :: () { run(#code { x := 1; }, \"a\"); }",
        ),
    ])
    .unwrap();
}

#[test]
fn a_declaration_of_the_program_hides_an_imported_alias_of_code() {
    compile(&[
        ("/modules/Aliases/module.jai", "Body :: Code;"),
        (
            "/main.jai",
            "#import \"Aliases\";
            Body :: struct { v: int; }
            take :: (b: Body) -> int { return b.v; }
            main :: () { n := take(.{ v = 3 }); }",
        ),
    ])
    .unwrap();
}

#[test]
fn overloads_differ_by_whether_a_parameter_takes_code() {
    accepts(
        "pick :: (n: int) -> int { return n; }
        pick :: (body: Code) -> int #expand { #insert body; return 1; }
        main :: () { a := pick(2); b := pick(#code { y := 1; }); }",
    );
}

#[test]
fn a_for_expansion_macro_takes_its_body_as_code() {
    accepts(
        "Bag :: struct { n: int; }
        For_Flags :: u32;
        for_expansion :: (bag: *Bag, body: Code, flags: For_Flags) #expand { #insert body; }
        main :: () { bag: Bag; p := *bag; for p { x := 1; } }",
    );
}
