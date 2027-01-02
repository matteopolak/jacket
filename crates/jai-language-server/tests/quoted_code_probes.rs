//! Typing the quoted code a compile-time procedure receives is a probe that never runs code, so
//! what it cannot decide is not an error of the file.
use test_support::lsp::server::Setup;

const CALLER_CODE_MACRO: &str = "#import \"Basic\";\n\
#import \"Compiler\";\n\
\n\
build_text :: (code: Code) -> string {\n\
    assert(compiler_get_nodes(code) != null);\n\
    return \"\";\n\
}\n\
\n\
compile_here :: (loc := #caller_code) #expand {\n\
    #insert,scope(loc) #run build_text(loc);\n\
}\n\
\n\
main :: () {\n\
    compile_here();\n\
}\n";

#[test]
fn a_macro_with_a_run_insert_called_as_caller_code_has_no_probe_error() {
    let mut server = Setup::stdlib()
        .project(&[("main.jai", CALLER_CODE_MACRO)])
        .start();
    let main = server.open_disk("main.jai");
    let errors: Vec<String> = server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect();

    assert_eq!(errors, Vec::<String>::new(), "{CALLER_CODE_MACRO}");
}
