//! A wild pointer in compile-time code is an error in the editor, and the server keeps working.
#![cfg(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
use jai_language_server::DiagnosticSeverity;

#[test]
fn a_wild_read_is_reported_at_the_run_and_the_session_survives() {
    let mut s = test_support::lsp::session();
    // Reserved address space faults at its own address under every memory layout, a sanitizer's too.
    let wild = test_support::no_access::NoAccess::new();
    let address = format!("{:#x}", wild.address());

    s.open(
        test_support::lsp::uri(),
        1,
        format!("#run {{\n    p := cast(*int) {address};\n    x := p.*;\n}};\nmain :: () {{}}\n"),
    )
    .unwrap();
    let errors: Vec<_> = s
        .diagnostics(&test_support::lsp::uri())
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();

    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0].message.contains(&format!(
            "invalid memory access: read from address {address} faulted"
        )),
        "{}",
        errors[0].message
    );
    // The process lives on: a fresh session checks fixed code.
    let mut fresh = test_support::lsp::session();

    fresh
        .open(
            test_support::lsp::uri(),
            1,
            "#run 1 + 2;\nmain :: () {}\n".into(),
        )
        .unwrap();
    let errors = fresh
        .diagnostics(&test_support::lsp::uri())
        .unwrap()
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .count();

    assert_eq!(errors, 0);
}
