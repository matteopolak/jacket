//! Ordinary variadic header/call diagnostics; no native execution.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use test_support::compiler::bare_compiler as compiler;
use test_support::compiler::bootstrap;


#[test]
fn c_variadic_before_fixed_parameter_is_a_diagnostic_not_a_lowering_panic() {
    for declaration in [
        "broken :: (items: ..int, tail:int) #c_call {}",
        "broken :: (items: ..int, tail:int) #foreign;",
        "broken :: (items: ..$T, tail:int) #c_call {}",
    ] {
        let source = format!("{declaration}\nmain :: () {{ broken(1, tail=2); }}");
        let mut c = compiler();
        let error = c
            .compile_sources(&[ProgramSource::String(source)])
            .expect_err("invalid C variadic header must diagnose");

        assert!(
            error.message.contains("variadic") && error.message.contains("last"),
            "{}",
            error.render(&c.src.sources)
        );
    }
}

#[test]
fn a_c_procedure_has_one_variadic_parameter_at_most() {
    let mut c = compiler();
    let error = c
        .compile_sources(&[ProgramSource::String(
            "broken :: (items: ..int, more: ..int) #c_call {}\nmain :: () { broken(1); }".into(),
        )])
        .expect_err("a second variadic parameter must diagnose");

    assert!(
        error.message.contains("one variadic parameter at most"),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn c_procedure_types_reject_nonfinal_variadics() {
    let mut c = compiler();
    let error = c
        .compile_sources(&[ProgramSource::String(
            "Bad :: #type (items: ..int, tail:int) #c_call; value:Bad; main :: () {}".into(),
        )])
        .expect_err("invalid C procedure type must diagnose");

    assert!(
        error.message.contains("variadic") && error.message.contains("last"),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn module_type_arguments_do_not_bypass_c_variadic_header_validation() {
    let mut fs = VirtualFs::default();

    fs.insert(
        "/call-tests/modules/Calls/module.jai",
        "#module_parameters(Item:Type); broken :: (items: ..Item, tail:int) #c_call {}".as_bytes(),
    );
    fs.insert(
        "/call-tests/main.jai",
        "M :: #import \"Calls\"(Item=int); main :: () {M.broken(1,tail=2);}".as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/call-tests/modules".into()];
    let mut c = Compiler::new(options, Arc::new(fs));
    let error = c
        .compile_program(std::path::Path::new("/call-tests/main.jai"))
        .expect_err("invalid imported C signature must diagnose");

    assert!(
        error.message.contains("variadic") && error.message.contains("last"),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn valid_c_varargs_and_baked_type_packs_are_distinct_from_jai_runtime_packs() {
    let source = r"
    foreign_call :: (tag:int, items: ..int) #foreign;
    identity :: ($types: ..Type, value:int) -> int #c_call {return value;}
    main :: () { foreign_call(1,2,3); value:=identity(int,value=4); }
    ";
    let mut fs = VirtualFs::default();

    fs.insert(
        "/call-tests/prelude/module.jai",
        bootstrap::BOOTSTRAP.as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some("/call-tests/prelude/module.jai".into());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn ordinary_variadic_with_named_tail_and_valid_overloads_still_typechecks() {
    let source = r"
    sum :: (items: ..int, tail:int=4) -> int {
        result:=tail; for items result+=it; return result;
    }
    pick :: (value:int) -> int {return value+1;}
    pick :: (value:float) -> float {return value+0.5;}
    #assert(sum(1,2,tail=3)==6);
    #assert(sum(1,2)==7);
    #assert(pick(2)==3);
    #assert(pick(2.0)==2.5);
    main :: () {}
    ";
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn a_multi_value_call_result_is_not_spread_over_several_parameters() {
    let source = "two :: () -> int, int { return 1, 2; }\n\
                  add :: (a: int, b: int) -> int { return a + b; }\n\
                  one :: (a: int) -> int { return a; }\n\
                  main :: () { x := one(two()); y := add(two()); }";
    let mut c = compiler();
    let error = c
        .compile_sources(&[ProgramSource::String(source.into())])
        .expect_err("`add(two())` passes one argument");

    assert!(
        error.message.contains("argument"),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn an_operator_error_gives_the_reason_a_modify_rejected_the_operands() {
    let source = "Box :: struct(T: Type) { v: T; }\n\
                  operator + :: (a: $A/Box, b: $B/Box) -> A #modify { return A == B, \"mixed element types\"; } { return a; }\n\
                  main :: () { a: Box(int); b: Box(float); c := a + b; }";
    let (c, result) = test_support::compiler::compile_with_stdlib(source);
    let error = result.expect_err("operands of two element types have no `operator +`");
    let text = error.render(&c.src.sources);

    assert!(text.contains("mixed element types"), "{text}");
}

#[test]
fn an_error_in_the_body_of_the_chosen_operator_is_reported_as_itself() {
    let source = "Box :: struct(T: Type) { v: T; }\n\
                  operator + :: (a: $A/Box, b: A) -> A { return not_declared_anywhere(a); }\n\
                  main :: () { a: Box(int); c := a + a; }";
    let mut c = compiler();
    let error = c
        .compile_sources(&[ProgramSource::String(source.into())])
        .expect_err("the overload's body does not compile");
    let text = error.render(&c.src.sources);

    assert!(text.contains("not_declared_anywhere"), "{text}");
}

#[test]
fn a_call_that_two_imported_modules_both_declare_is_ambiguous_in_either_order() {
    let a = "twice :: (x: s64) -> s64 { return x * 2; }";
    let b = "twice :: (x: s64) -> s64 { return x * 3; }";

    for imports in [
        "#import \"A\"; #import \"B\";",
        "#import \"B\"; #import \"A\";",
    ] {
        let main = format!("{imports} main :: () {{ y := twice(1); }}");
        let error = test_support::compiler::compile_with_modules(&main, &[("A", a), ("B", b)])
            .expect_err("both modules declare `twice(s64)`");

        assert!(error.message.contains("`twice` is ambiguous"), "{error:?}");
    }
}

#[test]
fn a_procedure_both_a_module_and_its_reexport_provide_is_not_ambiguous() {
    let a = "twice :: (x: s64) -> s64 { return x * 2; }";
    let b = "#import \"A\";";
    let main = "#import \"A\"; #import \"B\"; main :: () { y := twice(1); }";

    test_support::compiler::compile_with_modules(main, &[("A", a), ("B", b)])
        .expect("one procedure reached twice is one candidate");
}
