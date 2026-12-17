//! The incremental-equals-fresh checker (`crates/jai-language-server/examples/support/typing_session/incremental.rs`)
//! with the fuzzer's bytes as its choices: a document and a library it loads are opened, edited by
//! generated scenarios (edit and undo, quick fixes, declaration paste and cut, a comment or string
//! opened mid-file, typing, several ranges in one change, whole-file replacement, token splices,
//! `jacket.toml` changes), and after each state the server's answers are compared with a fresh
//! server's on the same texts. A difference panics with the shortest edit script as code.
//!
//! The input is a document, then optionally a NUL byte and the bytes that choose the scenarios;
//! without a NUL the choices come from the document itself, so every seed still drives edits.
use std::time::Duration;

use arbitrary::Unstructured;
use jai_language_server::DocumentUri;

use crate::lsp_typing::typing_session::{Config, Input, run_incremental};
use crate::lsp_typing::Bytes;

/// The second document: loaded by the first when the fuzzer's text says `#load "b.jai";`.
const LIBRARY: &str = "helper :: (a: int) -> int {\n    b := a + 1;\n    return b;\n}\n";

pub fn lsp_incremental(data: &[u8]) {
    let (document, script) = match data.iter().position(|&b| b == 0) {
        Some(at) => (&data[..at], data[at + 1..].to_vec()),
        None => (data, data.iter().rev().copied().collect()),
    };
    // One line ending: the checker edits at byte offsets, and an offset between the `\r` and the
    // `\n` of a CRLF is no position an editor can send.
    let text = String::from_utf8_lossy(document)
        .replace("\r\n", "\n")
        .replace('\r', "\n");

    // Compile-time code runs again on every edit, so a `#run` that never ends makes each version
    // cost seconds; that is the design, not a finding.
    if text.contains("#run") || text.contains("#insert") {
        return;
    }

    let failures = super::on_compiler_stack(move || {
        let main = DocumentUri::parse("file:///workspace/main.jai").expect("valid uri");
        let library = DocumentUri::parse("file:///workspace/b.jai").expect("valid uri");
        let config_uri = DocumentUri::parse("file:///workspace/jacket.toml").expect("valid uri");
        let environment = jai_wasm::lsp_environment;
        let input = Input {
            setup: vec![(config_uri, "[project]\nentry = [\"main.jai\"]\n".to_string())],
            docs: vec![(main, text), (library, LIBRARY.to_string())],
            environment: &environment,
        };
        let config = Config {
            scenarios: 3,
            full_probes: 8,
            budget: Duration::from_secs(15),
            hang: None,
            max_failures: 1,
            // Well inside the target's timeout (fuzz/targets.json).
            deadline: Some(Duration::from_secs(40)),
            ..Config::default()
        };
        let report = run_incremental(&input, config, Bytes(Unstructured::new(&script)));

        report
            .failures
            .iter()
            .map(typing_session_describe)
            .collect::<Vec<_>>()
    });

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn typing_session_describe(failure: &crate::lsp_typing::typing_session::Failure) -> String {
    failure.describe()
}
