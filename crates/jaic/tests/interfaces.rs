//! Binding-time interface validation independent of particular library modules.
use jaic::sema::Compiler;
use test_support::compiler::compile_virtual;

const MODULE: &str = r"
#module_parameters(HOOKS: $I/interface Required = Required) {
    Required :: struct { run :: inline (value: int) {} }
}
touch :: () -> int { return 7; }
";

fn compile(body: &str) -> (Compiler, jaic::sema::Result<()>) {
    compile_virtual(
        &[
            ("/lib/Contract/module.jai", MODULE),
            ("/app/main.jai", body),
        ],
        "/app/main.jai",
        |options| options.import_paths = vec!["/lib".into()],
    )
}

#[test]
fn unused_interface_replacement_is_validated_when_module_binds() {
    for source in [
        "Broken :: struct {}",
        "Broken :: struct { run :: (value: bool) {} }",
    ] {
        let (c, result) = compile(&format!(
            "{source} M :: #import \"Contract\"(HOOKS=Broken); main :: () {{ result:=M.touch(); }}"
        ));
        let error = result.expect_err("an unused invalid interface must be rejected");

        assert!(
            error.message.contains("interface") && error.message.contains("run"),
            "{}",
            error.render(&c.src.sources)
        );
    }
}

#[test]
fn valid_replacements_and_the_declared_sentinel_bind() {
    for source in [
        "M :: #import \"Contract\";",
        "Good :: struct { run :: inline (value: int) {} run :: (value: bool) {} } M :: #import \"Contract\"(HOOKS=Good);",
    ] {
        let (c, result) = compile(&format!("{source} #assert(M.touch()==7); main :: () {{}}"));

        if let Err(e) = result {
            panic!("{}", e.render(&c.src.sources));
        }
    }
}

#[test]
fn a_macro_with_the_required_signature_satisfies_a_procedure_member() {
    let (c, result) = compile(
        "Hooks :: struct { run :: inline (value: int) #expand {} } \
         M :: #import \"Contract\"(HOOKS=Hooks); #assert(M.touch()==7); main :: () {}",
    );

    if let Err(e) = result {
        panic!("{}", e.render(&c.src.sources));
    }
}

#[test]
fn a_macro_with_another_signature_does_not_satisfy_a_member() {
    let (c, result) = compile(
        "Hooks :: struct { run :: inline (value: bool) #expand {} } \
         M :: #import \"Contract\"(HOOKS=Hooks); main :: () { result := M.touch(); }",
    );
    let error = result.expect_err("a macro of another signature must be rejected");

    assert!(
        error.message.contains("run"),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn interfaces_apply_to_procedure_and_struct_type_arguments() {
    for replacement in ["Broken", "Good"] {
        for call in [
            "accept(value)",
            "accept_type(REPLACEMENT)",
            "Holder(REPLACEMENT)",
        ] {
            let source = format!(
                r"
                Required :: struct {{ run :: inline (value:int) {{}} }}
                Good :: struct {{ run :: inline (value:int) {{}} }}
                Broken :: struct {{}}
                accept :: (value: $T/interface Required) {{}}
                accept_type :: ($value: $T/interface Required) {{}}
                Holder :: struct ($value: $T/interface Required) {{}}
                main :: () {{ value: {replacement}; {call}; }}
            ",
                call = call.replace("REPLACEMENT", replacement)
            );
            let (c, result) = compile(&source);

            if replacement == "Broken" {
                let error = result.expect_err("all generic binding paths must enforce interfaces");

                assert!(
                    error.message.contains("interface") && error.message.contains("run"),
                    "{}",
                    error.render(&c.src.sources)
                );
            } else if let Err(e) = result {
                panic!("{}", e.render(&c.src.sources));
            }
        }
    }
}

#[test]
fn later_variadic_arguments_cannot_bypass_interface_validation() {
    let (c, result) = compile(
        r"
        Required :: struct { run :: inline (value:int) {} }
        Good :: struct { run :: inline (value:int) {} }
        Broken :: struct {}
        accept :: (values: ..$T/interface Required) {}
        main :: () { accept(Good,Broken); }
    ",
    );
    let error = result.expect_err("later elements must satisfy the contract too");

    assert!(
        error.message.contains("interface") && error.message.contains("run"),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn unknown_type_values_do_not_silently_bypass_binding_time_validation() {
    let (c, result) = compile(
        r#"
        Required :: struct { run :: inline (value:int) {} }
        Good :: struct { run :: inline (value:int) {} }
        accept :: (values: ..$T/interface Required) {}
        #program_export "interface_runtime_type"
        check :: (unknown:Type) { accept(Good,unknown); }
        main :: () {}
    "#,
    );
    let error = result.expect_err("runtime type values cannot prove a binding-time interface");

    assert_eq!(
        error.code,
        jaic::diagnostics::Code::InterfaceConstraint,
        "{}",
        error.render(&c.src.sources)
    );
    assert!(error.message.contains("concrete type binding"));
}
