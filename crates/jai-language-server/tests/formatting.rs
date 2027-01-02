//! `textDocument/formatting` and `textDocument/rangeFormatting`, answered by running `jaifmt`.
//! The tests that format use the built `jaifmt` (`<target dir>/jaifmt`, as `dev.py` and CI
//! build it); the rest drive the server with a stand-in script.
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

use jai_language_server::Position;
use serde_json::json;
use test_support::TempDir;
use test_support::lsp::server::{Doc, Edit, Server, Setup, applied};
use test_support::toolchain;

/// A server with `jaifmt` at `formatter` (none: the server looks for it), with `main` written
/// to `main.jai` under `dir` and open.
#[track_caller]
fn open(dir: &Path, formatter: Option<&Path>, main: &str) -> (Server, Doc) {
    std::fs::write(dir.join("jacket.toml"), "").unwrap();
    std::fs::write(dir.join("main.jai"), main).unwrap();
    let options = formatter.map_or(json!({}), |p| json!({ "formatter": { "path": p } }));
    let mut server = Setup::lean().settings(options).start();
    let capabilities = server.server_capabilities();

    assert_eq!(capabilities["documentFormattingProvider"], true);
    assert_eq!(capabilities["documentRangeFormattingProvider"], true);
    assert_eq!(
        capabilities["documentOnTypeFormattingProvider"],
        json!({"firstTriggerCharacter": "}", "moreTriggerCharacter": [";"]})
    );
    let doc = server.open(dir.join("main.jai").to_str().unwrap(), main);

    // Only what the requests log is looked at.
    server.take_logs();
    (server, doc)
}

fn position(line: u32, character: u32) -> Position {
    Position {
        line,
        character,
    }
}

fn range(start: (u32, u32), end: (u32, u32)) -> Option<jai_language_server::Range> {
    Some(jai_language_server::Range {
        start: position(start.0, start.1),
        end: position(end.0, end.1),
    })
}

const MESSY: &str =
    "first :: () {\nx:=1;\n}\n\nsecond :: () {\ny   :=   2;\n}\n\nthird :: () {\nz:=3;\n}\n";

#[test]
fn a_document_is_formatted_with_edits_for_the_changed_lines_only() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-format-all");
    let (mut server, main) = open(&dir, Some(&jaifmt), MESSY);
    let edits = server.formatting(&main, None);
    let logs = server.take_logs();

    assert!(logs.is_empty(), "{logs:?}");
    let formatted = applied(MESSY, &edits);

    assert_eq!(
        formatted,
        "first :: () {\n    x := 1;\n}\n\nsecond :: () {\n    y := 2;\n}\n\nthird :: () {\n    z := 3;\n}\n"
    );
    // The unchanged `}` lines between the changed ones are not in any edit's range, and the
    // first and last lines never are.
    assert_eq!(edits[0].range.start.line, 1, "{edits:?}");
    assert!(edits[0].range.end.line <= 10, "{edits:?}");
}

const LISTS: &str = "main :: () {\n    add(1, 2,\n        3,);\n    add(1,\n        2);\n}\n";

#[test]
fn a_trailing_comma_picks_the_layout_of_a_list() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-format-lists");
    let (mut server, main) = open(&dir, Some(&jaifmt), LISTS);
    let edits = server.formatting(&main, None);
    let logs = server.take_logs();

    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(
        applied(LISTS, &edits),
        "main :: () {\n    add(\n        1,\n        2,\n        3,\n    );\n    add(1, 2);\n}\n"
    );
}

#[test]
fn formatted_text_has_no_edits() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-format-clean");
    let clean = "main :: () {\n    x := 1;\n}\n";
    let (mut server, main) = open(&dir, Some(&jaifmt), clean);

    assert_eq!(server.formatting(&main, None), [] as [Edit; 0]);
}

#[test]
fn a_range_in_the_middle_of_a_statement_formats_only_that_statement() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-format-range");
    let (mut server, main) = open(&dir, Some(&jaifmt), MESSY);
    // Inside `y   :=   2;` of `second`, in the middle of the statement.
    let edits = server.formatting(&main, range((5, 3), (5, 6)));
    let logs = server.take_logs();

    assert!(logs.is_empty(), "{logs:?}");
    let formatted = applied(MESSY, &edits);

    assert_eq!(
        formatted,
        "first :: () {\nx:=1;\n}\n\nsecond :: () {\n    y := 2;\n}\n\nthird :: () {\nz:=3;\n}\n"
    );

    for edit in &edits {
        let (a, b) = (edit.range.start.line, edit.range.end.line);

        assert!((4..=6).contains(&a) && (4..=7).contains(&b), "{edit:?}");
    }
}

/// A stand-in `jaifmt` that records its arguments in `args` next to it, then runs `body`.
#[cfg(unix)]
fn stand_in(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("fake-jaifmt");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"--is-ignored\" ]; then exit 1; fi\necho \"$@\" > \"{}\"\n{body}\n",
        dir.join("args").display()
    );

    test_support::program::write(&path, script);
    path
}

#[cfg(unix)]
#[test]
fn a_range_is_sent_to_jaifmt_as_byte_offsets_of_its_utf16_positions() {
    let dir = TempDir::new("jailsp-format-utf16");
    let formatter = stand_in(&dir, "cat");
    // Line 0 holds a 4-byte (2 UTF-16 units) character and a 2-byte (1 unit) one before `x`.
    let text = "// \u{1F600}\u{e9}\nx := 1;\ny := \"\u{e9}\u{e9}\" + 2;\n";
    let (mut server, main) = open(&dir, Some(&formatter), text);
    let start_of_y = text.find('y').unwrap();

    // Line 2 is `y := "éé" + 2;`; columns count UTF-16 units, so columns 5..9 hold `"éé"`,
    // which is 1 + 2 + 2 + 1 bytes.
    server.formatting(&main, range((2, 5), (2, 9)));
    let args = std::fs::read_to_string(dir.join("args")).unwrap();

    assert_eq!(
        args.trim(),
        format!("--stdin --range {}:{}", start_of_y + 5, start_of_y + 11)
    );
    // The same on the first line, where the character before the range is outside the BMP.
    server.formatting(&main, range((0, 5), (0, 5)));
    let args = std::fs::read_to_string(dir.join("args")).unwrap();

    assert_eq!(args.trim(), "--stdin --range 7:7");
}

#[test]
fn a_missing_formatter_gives_no_edits_and_a_log_line() {
    let dir = TempDir::new("jailsp-format-missing");
    let nowhere = dir.path().join("no-such-jaifmt");
    let (mut server, main) = open(&dir, Some(&nowhere), MESSY);

    assert_eq!(server.formatting(&main, None), [] as [Edit; 0]);
    let logs = server.take_logs();

    assert_eq!(logs.len(), 1, "{logs:?}");
    assert!(logs[0].contains("does not exist"), "{logs:?}");
}

#[cfg(unix)]
#[test]
fn a_failing_formatter_gives_no_edits_and_a_log_line() {
    let dir = TempDir::new("jailsp-format-failure");
    let formatter = stand_in(
        &dir,
        "echo '<stdin>:1:1: unbalanced bracket' >&2\ncat > /dev/null\nexit 2",
    );
    let (mut server, main) = open(&dir, Some(&formatter), "main :: () {\n");

    for _ in 0..2 {
        assert_eq!(server.formatting(&main, None), [] as [Edit; 0]);
        let logs = server.take_logs();

        assert_eq!(logs.len(), 1, "every failure is logged: {logs:?}");
        assert!(logs[0].contains("unbalanced bracket"), "{logs:?}");
    }
}

#[cfg(unix)]
#[test]
fn output_larger_than_the_pipe_buffers_is_read_in_full() {
    let dir = TempDir::new("jailsp-format-large");
    let formatter = stand_in(&dir, "cat\nyes 'a := 1;' | head -c 400000");
    let (mut server, main) = open(&dir, Some(&formatter), "x := 1;\n");
    let edits = server.formatting(&main, None);

    assert!(applied("x := 1;\n", &edits).len() > 400_000);
}

const TYPED: &str =
    "first :: () {\nx:=1;\n}\n\nsecond :: () {\ny   :=   2;\nz:=3;\n}\n\nthird :: () {\nw:=4;\n}\n";

#[test]
fn closing_a_block_formats_that_block_only() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-ontype-brace");
    let (mut server, main) = open(&dir, Some(&jaifmt), TYPED);
    // The cursor is after the `}` that closes `second`.
    let edits = server.on_type_formatting(&main, position(7, 1), "}");
    let logs = server.take_logs();

    assert!(logs.is_empty(), "{logs:?}");
    assert_eq!(
        applied(TYPED, &edits),
        "first :: () {\nx:=1;\n}\n\nsecond :: () {\n    y := 2;\n    z := 3;\n}\n\nthird :: () {\nw:=4;\n}\n"
    );
}

#[test]
fn ending_a_statement_formats_the_declaration_it_is_in() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-ontype-semicolon");
    let (mut server, main) = open(&dir, Some(&jaifmt), TYPED);
    // After the `;` of `y   :=   2;`.
    let edits = server.on_type_formatting(&main, position(5, 11), ";");

    assert_eq!(
        applied(TYPED, &edits),
        "first :: () {\nx:=1;\n}\n\nsecond :: () {\n    y := 2;\n    z := 3;\n}\n\nthird :: () {\nw:=4;\n}\n"
    );
}

#[test]
fn typing_in_formatted_text_changes_nothing() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-ontype-clean");
    let clean = "main :: () {\n    x := 1;\n}\n";
    let (mut server, main) = open(&dir, Some(&jaifmt), clean);

    for (line, character, ch) in [(2, 1, "}"), (1, 11, ";")] {
        let edits = server.on_type_formatting(&main, position(line, character), ch);

        assert_eq!(edits, [] as [Edit; 0], "{ch:?}");
    }
}

#[test]
fn typing_in_a_file_that_does_not_parse_changes_nothing() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-ontype-broken");
    let broken = "main :: () {\nx:=(1;\n}\n";
    let (mut server, main) = open(&dir, Some(&jaifmt), broken);

    for (line, character, ch) in [(2, 1, "}"), (1, 6, ";")] {
        let edits = server.on_type_formatting(&main, position(line, character), ch);

        assert_eq!(edits, [] as [Edit; 0], "{ch:?}");
    }
}

#[test]
fn other_characters_and_unmatched_braces_change_nothing() {
    let jaifmt = toolchain::built_jaifmt();
    let dir = TempDir::new("jailsp-ontype-other");
    let text = "}\nx:=1;\n";
    let (mut server, main) = open(&dir, Some(&jaifmt), text);

    for (line, character, ch) in [(1, 3, "="), (0, 1, "}")] {
        let edits = server.on_type_formatting(&main, position(line, character), ch);

        assert_eq!(edits, [] as [Edit; 0], "{ch:?}");
    }
}
