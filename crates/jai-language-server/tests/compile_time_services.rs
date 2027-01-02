//! Compile-time code in the editor of a trusted workspace reads the real environment. Services
//! and answers that are not in yet are in `internals/compile_time_services.rs`.

use test_support::lsp::server::Setup;


const READS_PATH: &str = r#"#import "Basic";
libc :: #system_library "libc";
c_getenv :: (name: *u8) -> *u8 #foreign libc "getenv";
SEEN :: #run c_getenv("PATH") != null;
#assert !SEEN "the environment is visible";
main :: () {}
"#;

#[test]
fn trusted_compile_time_code_reads_the_real_environment() {
    let mut server = Setup::stdlib().project(&[("main.jai", READS_PATH)]).start();
    let main = server.open_disk("main.jai");
    let found = server.diagnostics(&main);

    assert!(
        found
            .iter()
            .any(|d| d.message.contains("the environment is visible")),
        "{found:?}\n{READS_PATH}"
    );
}
