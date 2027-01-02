//! Compile-time code that calls a foreign procedure the editor's sandbox does not provide
//! (a build runs it for real): its result is unknown, not wrong, so no error is shown and the
//! code after it keeps its facts.
use jaic::target::TargetOs;
use test_support::lsp::project;
use test_support::lsp::server::Setup;

const SOURCE: &str = "#import \"Basic\";\n\
    #import \"POSIX\";\n\
    make_dir :: () -> string {\n    path := copy_string(\"/tmp/jacket-fifo\");\n    \
    if mkfifo(path.data, 420) != 0 return \"\";\n    return path;\n}\n\
    #run {\n    dir := make_dir();\n    print(\"%\\n\", dir);\n}\n\
    TEMP_DIR :: #run make_dir();\n\
    main :: () {\n    copy := TEMP_DIR;\n    print(\"%\\n\", copy);\n}\n\
    broken :: () {\n    wrong: s64 = \"text\";\n}\n";

/// The same with a call of `kernel32` that the sandbox does not provide.
const WINDOWS_SOURCE: &str = "#import \"Basic\";\n\
    #import \"Windows\";\n\
    computer_name :: () -> string {\n    name: [64] u8;\n    size: u32 = name.count;\n    \
    if GetComputerNameA(name.data, *size) == 0 return \"\";\n    \
    return copy_string(to_string(name.data));\n}\n\
    #run {\n    name := computer_name();\n    print(\"%\\n\", name);\n}\n\
    NAME :: #run computer_name();\n\
    main :: () {\n    copy := NAME;\n    print(\"%\\n\", copy);\n}\n\
    broken :: () {\n    wrong: s64 = \"text\";\n}\n";

/// The type errors of `source`, checked as a program for `os` on any machine.
fn errors(os: TargetOs, name: &str, source: &str) -> Vec<String> {
    let dir = project(name, &[("main.jai", source)]);
    let mut server = Setup::modules(os).start();
    let doc = server.open(dir.join("main.jai").to_str().unwrap(), source);

    server
        .diagnostics(&doc)
        .into_iter()
        .filter(|d| d.code == "check" && d.severity == 1)
        .map(|d| d.message)
        .collect()
}

#[test]
fn sandbox_unavailable_calls_are_unknown_not_errors() {
    // `mkfifo` is not declared for Windows.
    assert_eq!(
        errors(TargetOs::Linux, "sandbox-unavailable", SOURCE),
        ["type mismatch: expected `s64`, found `string`"]
    );
}

#[test]
fn sandbox_unavailable_windows_calls_are_unknown_not_errors() {
    assert_eq!(
        errors(
            TargetOs::Windows,
            "sandbox-unavailable-windows",
            WINDOWS_SOURCE
        ),
        ["type mismatch: expected `s64`, found `string`"]
    );
}

/// The reported scenario: `build_cpp_dynamic_lib` run at compile time creates its scratch
/// directory with `mkdtemp`, then starts the C compiler, which the editor sandbox refuses.
const BUILD_CPP: &str = "#import \"Basic\";\n\
    #import \"BuildCpp\";\n\
    #import \"Compiler\";\n\
    gen :: () -> bool {\n    extra: [..] string;\n    array_add(*extra, \"-fPIC\");\n    \
    return build_cpp_dynamic_lib(\"test_lib\", \"test_lib.cpp\", debug = true, extra = extra);\n}\n\
    #run {\n    set_build_options_dc(.{ do_output = false });\n    if !gen() compiler_set_workspace_status(.FAILED);\n}\n\
    main :: () {\n    success := build_cpp_dynamic_lib(\"test_lib\", \"test_lib.cpp\", debug = true);\n    print(\"%\\n\", success);\n}\n\
    broken :: () {\n    wrong: s64 = \"text\";\n}\n";

#[test]
fn build_cpp_at_compile_time_is_not_an_error() {
    let dir = project("sandbox-build-cpp", &[("main.jai", BUILD_CPP)]);
    let mut server = Setup::stdlib().workspace_at(&dir).start();
    let main = server.open_disk("main.jai");
    let all = server.diagnostics(&main);
    let messages: Vec<String> = all.into_iter().map(|d| d.message).collect();

    assert!(
        !messages
            .iter()
            .any(|m| m.contains("not available here") || m.contains("compile-time execution")),
        "{messages:?}"
    );
    // The check still runs past the unavailable call.
    assert!(
        messages
            .iter()
            .any(|m| m == "type mismatch: expected `s64`, found `string`"),
        "{messages:?}"
    );
}
