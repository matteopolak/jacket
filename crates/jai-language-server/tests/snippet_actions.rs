//! "Add missing cases" and "Add missing fields" with tab stops: a snippet edit for a client that
//! advertises `workspace.workspaceEdit.snippetEditSupport`, and plain text otherwise.
use jai_language_server::{JsonSession, Limits};
use serde_json::{Value, json};
use test_support::lsp::{environment, position, uri};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Client {
    Snippets,
    Plain,
}

fn start(client: Client, text: &str) -> JsonSession {
    let mut json = JsonSession::new(Limits::default(), environment());
    let params = match client {
        Client::Snippets => {
            json!({"capabilities": {"workspace": {"workspaceEdit": {"snippetEditSupport": true}}}})
        }
        Client::Plain => json!({"capabilities": {}}),
    };

    json.handle_json(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params}).to_string(),
    )
    .unwrap();
    json.handle_json(
        &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri().as_str(), "languageId": "jai", "version": 1, "text": text}}})
        .to_string(),
    )
    .unwrap();
    json
}

/// The action titled `title` for a cursor one byte into `marker`.
fn action(json: &mut JsonSession, text: &str, marker: &str, title: &str) -> Value {
    let at = position(text, text.find(marker).unwrap() + 1);
    let message = json!({"jsonrpc": "2.0", "id": 7, "method": "textDocument/codeAction", "params": {
        "textDocument": {"uri": uri().as_str()},
        "range": {"start": at, "end": at},
        "context": {"diagnostics": []}}});
    let replies = json.handle_json(&message.to_string()).unwrap();
    let reply: Value = replies
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).unwrap())
        .find(|m| m["id"] == 7)
        .unwrap();

    reply["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["title"].as_str().unwrap().starts_with(title))
        .unwrap_or_else(|| panic!("no {title:?} in {reply}"))
        .clone()
}

fn byte(text: &str, p: &Value) -> usize {
    let line = p["line"].as_u64().unwrap() as usize;
    let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();

    start + p["character"].as_u64().unwrap() as usize
}

/// A snippet read the way an editor does: the text it inserts and where its tab stops are, in
/// the order Tab visits them (`$1`, `$2`, ..., then `$0`).
fn expand(snippet: &str) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut stops: Vec<(u32, usize)> = Vec::new();
    let all: Vec<char> = snippet.chars().collect();
    let mut i = 0;

    while i < all.len() {
        match all[i] {
            '\\' => {
                out.push(all[i + 1]);
                i += 2;
            }
            '$' => {
                i += 1;
                let braced = all[i] == '{';

                if braced {
                    i += 1;
                }

                let mut n = String::new();

                while all[i].is_ascii_digit() {
                    n.push(all[i]);
                    i += 1;
                }

                stops.push((n.parse().unwrap(), out.len()));

                if braced {
                    assert_eq!(all[i], ':', "{snippet}");
                    i += 1;

                    while all[i] != '}' {
                        if all[i] == '\\' {
                            i += 1;
                        }

                        out.push(all[i]);
                        i += 1;
                    }

                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }

    // `$0` is last.
    stops.sort_by_key(|&(n, _)| {
        if n == 0 {
            u32::MAX
        } else {
            n
        }
    });
    (out, stops.into_iter().map(|(_, at)| at).collect())
}

/// The text after the action, and where the tab stops are in it.
fn applied(client: Client, text: &str, action: &Value) -> (String, Vec<usize>) {
    let (range, new_text, stops) = match client {
        Client::Snippets => {
            assert!(action["command"].is_null(), "{action}");
            let edit = &action["edit"]["documentChanges"][0]["edits"][0];

            assert_eq!(edit["snippet"]["kind"], "snippet");
            let (t, stops) = expand(edit["snippet"]["value"].as_str().unwrap());

            (edit["range"].clone(), t, stops)
        }
        Client::Plain => {
            assert!(action["command"].is_null(), "{action}");
            let edit = &action["edit"]["changes"][uri().as_str()][0];

            (
                edit["range"].clone(),
                edit["newText"].as_str().unwrap().into(),
                Vec::new(),
            )
        }
    };
    let (a, b) = (byte(text, &range["start"]), byte(text, &range["end"]));
    let mut out = text.to_string();

    out.replace_range(a..b, &new_text);
    (out, stops.into_iter().map(|s| a + s).collect())
}

const ALL: [Client; 2] = [Client::Snippets, Client::Plain];

fn switch(shape: &str) -> String {
    format!(
        "Kind :: enum {{ ONE; TWO; THREE; }}\nf :: (k: Kind) -> int {{\n    {shape}\n    return 1;\n}}\n"
    )
}

#[test]
fn missing_cases_get_body_lines_and_tab_stops_after_existing_cases() {
    let text = switch("if k == {\n        case .TWO;\n            return 2;\n    }");

    for client in ALL {
        let mut json = start(client, &text);
        let a = action(&mut json, &text, "if k", "Add missing cases");
        let (out, stops) = applied(client, &text, &a);

        if client == Client::Plain {
            assert!(
                out.contains("        case .ONE;\n        case .THREE;\n    }"),
                "{out}"
            );
            assert!(stops.is_empty());

            continue;
        }

        assert!(
            out.contains(
                "            return 2;\n        case .ONE;\n            \n        case .THREE;\n            \n    }"
            ),
            "{client:?}: {out:?}"
        );
        // The first stop is the first case's body line, the last the last case's.
        assert_eq!(stops.len(), 2);
        assert!(out[..stops[0]].ends_with("case .ONE;\n            "));
        assert!(out[..stops[1]].ends_with("case .THREE;\n            "));
    }
}

#[test]
fn missing_cases_fill_an_empty_switch_complete_or_not() {
    for shape in ["if k == { }", "if #complete k == { }", "if k == {\n    }"] {
        let text = switch(shape);

        let client = Client::Snippets;
        let mut json = start(client, &text);
        let a = action(&mut json, &text, "if ", "Add missing cases");
        let (out, stops) = applied(client, &text, &a);

        assert!(
            out.contains(
                "{\n        case .ONE;\n            \n        case .TWO;\n            \n        case .THREE;\n            \n    }"
            ),
            "{shape}: {out:?}"
        );
        assert_eq!(stops.len(), 3, "{shape}");
        assert!(out[..stops[0]].ends_with("case .ONE;\n            "));
        assert!(out[..stops[2]].ends_with("case .THREE;\n            "));
    }
}

#[test]
fn missing_cases_go_before_a_default_case_with_stops() {
    let text = switch("if k == {\n        case .TWO; return 2;\n        case; return 0;\n    }");
    let mut json = start(Client::Snippets, &text);
    let a = action(&mut json, &text, "if k", "Add missing cases");
    let (out, stops) = applied(Client::Snippets, &text, &a);

    assert!(
        out.contains(
            "case .TWO; return 2;\n        case .ONE;\n            \n            #through;\n        case .THREE;\n            \n            #through;\n        case; return 0;"
        ),
        "{out:?}"
    );
    assert_eq!(stops.len(), 2);
}

#[test]
fn missing_fields_become_placeholders() {
    let text = "Point :: struct { x: int; y: int; name: string; }\nmain :: () {\n    a := Point.{x = 1};\n}\n";

    for client in ALL {
        let mut json = start(client, text);
        let a = action(&mut json, text, "Point.{x", "Add missing fields");
        let (out, stops) = applied(client, text, &a);

        assert!(
            out.contains("a := Point.{x = 1, y = 0, name = \"\"};"),
            "{client:?}: {out}"
        );
        assert_eq!(
            stops.len(),
            if client == Client::Plain {
                0
            } else {
                2
            }
        );
    }
}

#[test]
fn the_snippet_text_is_escaped() {
    let text = "Point :: struct { s: string; }\nmain :: () {\n    a := Point.{};\n}\n";
    let mut json = start(Client::Snippets, text);
    let a = action(&mut json, text, "Point.{}", "Add missing fields");
    let value = a["edit"]["documentChanges"][0]["edits"][0]["snippet"]["value"]
        .as_str()
        .unwrap();

    assert_eq!(value, " s = ${1:\"\"} ");
}
