//! Names resolve the same wherever they are looked up from, and a lookup that is repeated sees
//! what was declared in between.

use test_support::compiler::compile_virtual_rendered;

fn compile(files: &[(&str, &str)]) -> Result<(), String> {
    compile_virtual_rendered(files, "/main.jai", |options| {
        options.import_paths = vec!["/modules".into()];
    })
}

#[test]
fn a_local_shadows_a_global_only_inside_its_block() {
    compile(&[(
        "/main.jai",
        "x : int = 1;
        main :: () {
            { x : string = \"a\"; s : string = x; }
            n : int = x;
            { x : float = 2.0; f : float = x; }
            m : int = x;
            x += 2;
        }",
    )])
    .unwrap();
}

#[test]
fn a_local_of_the_wrong_type_is_not_replaced_by_an_outer_name() {
    let error = compile(&[(
        "/main.jai",
        "x : int = 1;
        main :: () { { x : string = \"a\"; n : int = x; } }",
    )])
    .expect_err("the inner string is the one named");

    assert!(error.contains("string"), "{error}");
}

#[test]
fn overloads_from_two_imports_merge_in_every_body() {
    compile(&[
        (
            "/modules/First/module.jai",
            "pick :: (a: int) -> int { return a; }",
        ),
        (
            "/modules/Second/module.jai",
            "pick :: (a: string) -> string { return a; }",
        ),
        (
            "/main.jai",
            "#import \"First\"; #import \"Second\";
            one :: () -> int { return pick(1); }
            two :: () -> string { return pick(\"two\"); }
            main :: () { a := one(); b := two(); c := pick(3); d := pick(\"four\"); }",
        ),
    ])
    .unwrap();
}

#[test]
fn a_declaration_generated_after_a_lookup_is_found_by_the_next() {
    compile(&[(
        "/main.jai",
        "early :: () -> int { return 1; }
        #insert \"later :: () -> int { return early(); }\";
        use_it :: () -> int { return later() + early(); }
        main :: () { a := use_it(); b := later(); }",
    )])
    .unwrap();
}

#[test]
fn a_module_name_hides_the_same_name_from_an_import() {
    compile(&[
        ("/modules/Lib/module.jai", "shared : string = \"lib\";"),
        (
            "/main.jai",
            "#import \"Lib\";
            shared : int = 4;
            main :: () { n : int = shared; n2 : int = shared; }",
        ),
    ])
    .unwrap();
}

#[test]
fn an_unknown_name_stays_unknown_after_other_lookups_cached_its_neighbours() {
    let error = compile(&[
        (
            "/modules/Lib/module.jai",
            "known :: () -> int { return 1; }",
        ),
        (
            "/main.jai",
            "#import \"Lib\";
            main :: () { a := known(); b := known(); c := unknown(); }",
        ),
    ])
    .expect_err("`unknown` is declared nowhere");

    assert!(error.contains("unknown"), "{error}");
}

#[test]
fn compound_assignment_to_a_local_still_finds_an_operator_for_its_type() {
    compile(&[(
        "/main.jai",
        "V :: struct { n: int; }
        operator += :: (a: *V, b: V) { a.n += b.n; }
        main :: () { v: V; w: V; v += w; i := 1; i += 2; }",
    )])
    .unwrap();

    compile(&[(
        "/main.jai",
        "V :: struct { n: int; }
        operator += :: (a: *V, b: V) { a.n += b.n; }
        total: int;
        shared: V;
        main :: () { w: V; shared += w; total += 2; }",
    )])
    .unwrap();

    compile(&[(
        "/main.jai",
        "V :: struct { n: int; }
        main :: () { v: V; w: V; v += w; }",
    )])
    .expect_err("a struct has no `+=` without an operator");
}
