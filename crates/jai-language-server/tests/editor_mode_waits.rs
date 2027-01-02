//! Editor analyses wait for what a metaprogram or an `#insert` declares later, rather than
//! reporting the names as unknown, and treat a file as a module only when it declares
//! `#module_parameters`.
use std::sync::Arc;

use jai_language_server::Environment;
use test_support::lsp::server::Setup;

/// The errors of `text`, each with its code.
fn errors(setup: Setup, text: &str) -> Vec<String> {
    let (mut server, main) = setup.open(text);

    server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.severity == 1)
        .map(|d| format!("{} {}", d.message, d.code))
        .collect()
}

#[test]
fn a_body_waits_for_a_name_another_body_inserts() {
    let text = "Top :: #code();\n\
        uses :: () -> int {\n\
            g: Generated;\n\
            g.value = 5;\n\
            return g.value;\n\
        }\n\
        declares :: () {\n\
            #insert,scope(Top) \"Generated :: struct { value: int; }\";\n\
        }\n\
        main :: () {\n\
            declares();\n\
            x := uses();\n\
        }\n";
    // Inserting text runs the program's compile-time code, which needs the runtime.
    let full = Setup::environment(Environment {
        fs: Arc::new(jaic::sema::NativeFs),
        options: Arc::new(|_| jaic::sema::Options::host()),
        services: None,
    });
    let errors = errors(full, text);

    assert!(errors.is_empty(), "{text}\n{errors:?}");
}

#[test]
fn a_name_nothing_declares_is_still_unknown() {
    let text = "uses :: () -> int {\n\
            g: Missing;\n\
            return 1;\n\
        }\n\
        main :: () { x := uses(); }\n";
    let errors = errors(Setup::lean(), text);

    assert!(
        errors.iter().any(|e| e.contains("Missing")),
        "{text}\n{errors:?}"
    );
}

#[test]
fn a_comment_naming_module_parameters_does_not_make_a_module() {
    let module = "#module_parameters ()(VERBOSE := false);\n\
        Message :: struct { text: string; }\n\
        is_verbose :: () -> bool { return VERBOSE; }\n";
    let text = "// Program parameters (the second #module_parameters list) configure one instance.\n\
        Plain :: #import \"Program_Param\";\n\
        Configured :: #import \"Program_Param\"()(VERBOSE = true);\n\
        main :: () {\n\
            m: Plain.Message;\n\
            n: Configured.Message = m;\n\
            ok := Configured.is_verbose();\n\
        }\n";
    let errors = errors(
        Setup::virtual_modules(&[("modules/Program_Param/module.jai", module)]),
        text,
    );

    assert!(errors.is_empty(), "{text}\n{errors:?}");
}
