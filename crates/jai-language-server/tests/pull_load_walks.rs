//! What a pull does for the other open files does not grow with each of them: collecting what
//! they `#load` once per open file made a project of 150 files take minutes to open.
use jai_language_server::{JsonSession, Limits};
use serde_json::json;
use test_support::lsp::send;
use test_support::lsp::{environment, project, uri_of};

/// How many times the loads were collected for one pull of every file of a program of `parts`
/// loaded files, all open.
fn walks_per_pull(parts: usize) -> usize {
    let names: Vec<String> = (0..parts).map(|i| format!("part{i}.jai")).collect();
    let main: String = names.iter().map(|n| format!("#load \"{n}\";\n")).collect();
    let main = format!("{main}\nmain :: () {{}}\n");
    let mut files = vec![("main.jai".to_string(), main)];

    for (i, name) in names.into_iter().enumerate() {
        files.push((name, format!("part{i} :: () {{}}\n")));
    }

    let written: Vec<(&str, &str)> = files.iter().map(|(n, t)| (&**n, &**t)).collect();
    let dir = project("pull-load-walks", &written);
    let mut json = JsonSession::new(Limits::default(), environment());

    send(
        &mut json,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "capabilities": {"textDocument": {"diagnostic": {"relatedDocumentSupport": true}}},
            "workspaceFolders": [{"uri": uri_of(dir.path()).as_str(), "name": "w"}]}}),
    );
    send(
        &mut json,
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
    );

    let uris: Vec<String> = files
        .iter()
        .map(|(name, text)| {
            let uri = uri_of(&dir.path().join(name)).as_str().to_string();

            send(
                &mut json,
                json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                    "textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}}),
            );

            uri
        })
        .collect();
    let mut pull = |id: usize, uri: &str| {
        send(
            &mut json,
            json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/diagnostic", "params": {
                "textDocument": {"uri": uri}}}),
        );
        json.session().load_walks()
    };

    // The first round compiles; the second only answers.
    let mut before = 0;

    for (i, uri) in uris.iter().enumerate() {
        before = pull(2 + i, uri);
    }

    let mut after = before;

    for (i, uri) in uris.iter().enumerate() {
        after = pull(1000 + i, uri);
    }

    (after - before).div_ceil(uris.len())
}

#[test]
fn a_pull_collects_the_loads_no_more_often_with_more_files_open() {
    let (few, many) = (walks_per_pull(3), walks_per_pull(12));

    // The count moves, so that an equal one says something.
    assert!(few > 0, "no pull collected the loads");
    assert_eq!(few, many);
}
