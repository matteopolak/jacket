//! A wild pointer in compile-time code is an error in the editor, and the server keeps working.
#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use test_support::lsp::server::{Diagnostic, Setup};

fn errors(source: &str) -> Vec<Diagnostic> {
    let (mut server, main) = Setup::stdlib().open(source);

    server
        .diagnostics(&main)
        .into_iter()
        .filter(|d| d.severity == 1)
        .collect()
}

#[test]
fn a_wild_read_is_reported_at_the_run_and_the_session_survives() {
    // Reserved address space faults at its own address under every memory layout, a sanitizer's too.
    let wild = test_support::no_access::NoAccess::new();
    let address = format!("{:#x}", wild.address());
    let source =
        format!("#run {{\n    p := cast(*int) {address};\n    x := p.*;\n}};\nmain :: () {{}}\n");
    let found = errors(&source);

    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert!(
        found[0].message.contains(&format!(
            "invalid memory access: read from address {address} faulted"
        )),
        "{source}\n{}",
        found[0].message
    );
    // The process lives on: a fresh server checks fixed code.
    assert_eq!(errors("#run 1 + 2;\nmain :: () {}\n"), []);
}
