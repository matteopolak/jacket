//! The framing and document URI functions.

use serde_json::Value;

#[test]
fn an_oversized_request_gets_an_error_response() {
    use jai_language_server::framing::{FrameDecoder, encode};
    let padding = "x".repeat(300);
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":41,"method":"textDocument/hover","params":{{"pad":"{padding}"}}}}"#
    );
    let mut decoder = FrameDecoder::new(128);

    assert!(decoder.push(&encode(&body)).unwrap().is_empty());
    let skipped = decoder.take_oversized();
    let replies: Vec<Value> = jai_language_server::oversized_replies(&skipped[0], 128)
        .iter()
        .map(|reply| serde_json::from_str(reply).unwrap())
        .collect();

    assert_eq!(replies[0]["id"], 41);
    assert!(replies[0]["error"]["code"].is_i64(), "{replies:?}");
    assert_eq!(replies[1]["method"], "window/showMessage");
}

#[test]
fn framing_accepts_blank_lines_and_a_quoted_charset() {
    use jai_language_server::framing::FrameDecoder;
    let wire = b"\r\n\r\nContent-Length: 2\r\nContent-Type: application/vscode-jsonrpc; charset=\"utf-8\"\r\n\r\n{}\r\nContent-Length: 2\r\n\r\n{}";
    let mut decoder = FrameDecoder::new(128);

    assert_eq!(decoder.push(wire).unwrap(), ["{}", "{}"]);
    decoder.finish().unwrap();
}

#[test]
fn local_file_uris_have_one_spelling() {
    use jai_language_server::DocumentUri;
    let plain = DocumentUri::parse("file:///work/a.jai").unwrap();

    for spelling in [
        "file://localhost/work/a.jai",
        "file:/work/a.jai",
        "FILE:///work/a.jai",
    ] {
        assert_eq!(DocumentUri::parse(spelling).unwrap(), plain, "{spelling}");
    }

    assert!(DocumentUri::parse("file://other/work/a.jai").is_err());
}
