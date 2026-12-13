#![cfg(not(target_arch = "wasm32"))]
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};

#[test]
fn native_stdio_serves_the_same_core_and_shuts_down_cleanly() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jailsp"))
        // No lookup for a newer release, which would reach the network.
        .env("JACKET_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let send = |input: &mut std::process::ChildStdin, message: Value| {
        for part in encode(&message.to_string()).chunks(7) {
            input.write_all(part).unwrap();
        }

        input.flush().unwrap();
    };
    let mut decoder = FrameDecoder::new(1024 * 1024);
    let mut messages = Vec::new();

    send(
        &mut input,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    );
    send(
        &mut input,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///workspace/main.jai",
                    "version": 1,
                    "languageId": "jai",
                    "text": "answer :: 42; main :: () -> int {return answer;}",
                },
            },
        }),
    );
    send(
        &mut input,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": "file:///workspace/main.jai" } },
        }),
    );

    // The check runs on a worker and is published when it is done; nothing is published after
    // `exit`.
    let mut chunk = [0u8; 4096];

    while !messages
        .iter()
        .any(|message: &Value| message["method"] == "textDocument/publishDiagnostics")
    {
        let count = stdout.read(&mut chunk).unwrap();

        assert_ne!(count, 0, "jailsp ended before publishing: {messages:?}");
        messages.extend(
            decoder
                .push(&chunk[..count])
                .unwrap()
                .iter()
                .map(|s| serde_json::from_str::<Value>(s).unwrap()),
        );
    }

    send(
        &mut input,
        json!({ "jsonrpc": "2.0", "id": 3, "method": "shutdown" }),
    );
    send(&mut input, json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(input);
    let mut rest = Vec::new();

    stdout.read_to_end(&mut rest).unwrap();
    messages.extend(
        decoder
            .push(&rest)
            .unwrap()
            .iter()
            .map(|s| serde_json::from_str::<Value>(s).unwrap()),
    );
    decoder.finish().unwrap();
    let status = child.wait_with_output().unwrap();

    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(
        messages
            .iter()
            .any(|message| message["id"] == 2 && message["result"][0]["name"] == "answer")
    );
    assert!(messages.iter().any(|message| message["id"] == 3));
}

/// Run by hand, jailsp explains what it is instead of waiting silently or failing obscurely.
#[test]
fn command_line_mistakes_explain_what_jailsp_is() {
    let run = |args: &[&str], input: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_jailsp"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();

        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let (code, _, stderr) = run(&["main.jai"], b"");

    assert_eq!(code, Some(2));
    assert!(
        stderr.contains("help: to check `main.jai` from a terminal, use `jaic main.jai -check`"),
        "{stderr}"
    );
    let (code, _, stderr) = run(&["--bogus"], b"");

    assert_eq!(code, Some(2));
    assert!(
        stderr.starts_with("error: unknown option `--bogus`"),
        "{stderr}"
    );
    let (code, stdout, _) = run(&["--help"], b"");

    assert_eq!(code, Some(0));
    assert!(stdout.starts_with("usage: jailsp"), "{stdout}");
    let (code, _, stderr) = run(&["--stdio"], b"hello\r\n\r\n");

    assert_eq!(code, Some(1));
    assert!(stderr.contains("expected `Content-Length: N`"), "{stderr}");
}

/// Without a standard library jailsp stops before serving, with the error jaic and jailint give.
#[test]
fn a_missing_stdlib_stops_jailsp_with_the_fix() {
    let empty = std::env::temp_dir().join(format!("jailsp-no-stdlib-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_jailsp"))
        .env("JAIC_STDLIB", &empty)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(output.stdout.is_empty());
    assert!(
        stderr.starts_with("error[cli-failure]: cannot find the standard library"),
        "{stderr}"
    );
    assert!(stderr.contains("\nnote: "), "{stderr}");
    assert!(stderr.contains("JAIC_STDLIB"), "{stderr}");
}
