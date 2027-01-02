//! A `compiler_report` in a `#run` is an error on the `#run`, with the call that made it as
//! related information and as a hint of its own.
#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use test_support::lsp::server::{Diagnostic, Setup};

/// The diagnostics published for `text`, and a way to name a piece of it as a range.
fn published(text: &str) -> (Vec<Diagnostic>, test_support::lsp::server::Doc) {
    let (mut server, main) = Setup::stdlib().open(text);
    let all = server.diagnostics(&main);

    (all, main)
}

/// `build` reports once in each mode at line 7 of the program, then once more without a place.
fn reports(mode: &str, rest: &str) -> String {
    format!(
        "#import \"Compiler\";\nbuild :: () {{\n    compiler_report(\"first\", .{{ fully_pathed_filename = #file, line_number = 7, character_number = 1 }}, .{mode});\n    compiler_report(\"second\", .{{ fully_pathed_filename = #file, line_number = 8, character_number = 1 }}, .{mode});\n}}\n#run build();\n{rest}main :: () {{}}\n"
    )
}

fn of_severity(all: &[Diagnostic], severity: u8) -> Vec<&Diagnostic> {
    all.iter().filter(|d| d.severity == severity).collect()
}

/// The lines each of `found` starts on.
fn lines(found: &[&Diagnostic]) -> Vec<u32> {
    found.iter().map(|d| d.range.start.line).collect()
}

fn messages<'a>(found: &[&'a Diagnostic]) -> Vec<&'a str> {
    found.iter().map(|d| d.message.as_str()).collect()
}

#[test]
fn an_unlocated_report_is_an_error_on_the_run_and_a_hint_on_the_call() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"something is wrong\");\n}\n#run,stallable build();\nmain :: () {}\n";
    let (all, main) = published(text);
    let errors = of_severity(&all, 1);
    let hints = of_severity(&all, 4);

    assert_eq!(errors.len(), 1, "{all:#?}");
    assert_eq!(hints.len(), 1, "{all:#?}");
    let (error, hint) = (errors[0], hints[0]);

    // The error covers the directive; the hint covers the call.
    assert_eq!(
        error.range,
        main.range("#run,stallable build()"),
        "{error:?}"
    );
    assert_eq!(
        hint.range,
        main.range("compiler_report(\"something is wrong\")"),
        "{hint:?}"
    );
    assert!(
        error
            .message
            .contains("compile-time code reported an error: something is wrong"),
        "{error:?}"
    );
    let (location, message) = &error.related[0];

    assert_eq!(message, "reported by the metaprogram here");
    assert_eq!(location.uri, main.uri());
    assert_eq!(location.range, hint.range);
    assert!(hint.message.contains("something is wrong"), "{hint:?}");
    assert_eq!(hint.related[0].0.range, error.range);
}

#[test]
fn a_report_that_names_a_place_is_an_error_there() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"named place\", .{ fully_pathed_filename = #file, line_number = 6, character_number = 1 });\n}\n#run build();\nmain :: () {}\n";
    let (all, _) = published(text);
    let errors = of_severity(&all, 1);

    assert_eq!(errors.len(), 1, "{all:#?}");
    assert_eq!(lines(&errors), [5], "{errors:?}");
    assert_eq!(errors[0].message, "named place");
}

#[test]
fn a_warning_reported_at_a_place_is_a_warning_there() {
    let (all, _) = published(&reports("WARNING", "\n"));
    let ours: Vec<_> = of_severity(&all, 2)
        .into_iter()
        .filter(|d| d.message == "first" || d.message == "second")
        .collect();

    assert_eq!(ours.len(), 2, "{all:#?}");
    assert_eq!(lines(&ours), [6, 7], "{ours:?}");
    assert!(of_severity(&all, 1).is_empty(), "{all:#?}");
}

#[test]
fn an_info_report_is_information_at_its_place() {
    let (all, _) = published(&reports("INFO", "\n"));
    let found = of_severity(&all, 3);

    assert_eq!(found.len(), 2, "{all:#?}");
    assert_eq!(found[0].range.start.line, 6);
    assert_eq!(found[0].message, "first");
    assert!(of_severity(&all, 1).is_empty(), "{all:#?}");
}

#[test]
fn a_continuable_error_is_an_error_and_the_run_goes_on() {
    let (all, _) = published(&reports("ERROR_CONTINUABLE", "\n"));
    let found = of_severity(&all, 1);

    // Both reports show: the first did not stop the code that made the second.
    assert_eq!(lines(&found), [6, 7], "{all:#?}");
    assert_eq!(messages(&found), ["first", "second"], "{all:#?}");
}

#[test]
fn a_warning_without_a_place_is_a_warning_at_the_call() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"no place\", mode = .WARNING);\n}\n#run build();\nmain :: () {}\n";
    let (all, _) = published(text);
    let found = of_severity(&all, 2);

    assert_eq!(found.len(), 1, "{all:#?}");
    // With no place named a report is where `compiler_report` was called.
    assert_eq!(found[0].range.start.line, 2, "{:?}", found[0]);
    assert_eq!(found[0].range.end.line, 2, "{:?}", found[0]);
    assert!(found[0].message.contains("no place"), "{:?}", found[0]);
}

#[test]
fn a_report_with_an_empty_place_is_on_the_run_that_made_it() {
    let text = "#import \"Compiler\";\nbuild :: () {\n    compiler_report(\"nowhere\", .{}, .WARNING);\n}\n#run build();\nmain :: () {}\n";
    let (all, main) = published(text);
    let found = of_severity(&all, 2);

    assert_eq!(found.len(), 1, "{all:#?}");
    assert_eq!(found[0].range, main.range("#run build()"), "{:?}", found[0]);
    assert!(
        found[0]
            .message
            .contains("compile-time code reported a warning: nowhere"),
        "{:?}",
        found[0]
    );
}
