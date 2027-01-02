//! "Add missing cases" and "Add missing fields" with tab stops: a snippet edit for a client that
//! advertises `workspace.workspaceEdit.snippetEditSupport`, and plain text otherwise.
use serde_json::{Value, json};
use test_support::lsp::server::{Action, Doc, Server, Setup};
use test_support::lsp::text_in_range;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Client {
    Snippets,
    Plain,
}

fn start(client: Client, text: &str) -> (Server, Doc) {
    let setup = Setup::stdlib();

    match client {
        Client::Snippets => setup
            .capabilities(json!({"workspace": {"workspaceEdit": {"snippetEditSupport": true}}})),
        Client::Plain => setup,
    }
    .open(text)
}

/// The action titled `title` for the cursor.
fn action(server: &mut Server, doc: &Doc, cursor: &str, title: &str) -> Action {
    let mut actions = server.code_actions(doc, cursor);
    let found = actions.iter().position(|a| a.title.starts_with(title));
    let found = found.unwrap_or_else(|| panic!("no {title:?} at {cursor:?} in {actions:#?}"));

    actions.swap_remove(found)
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
fn applied(client: Client, doc: &Doc, action: &Action) -> (String, Vec<usize>) {
    let text = doc.text();
    let sent = &action.sent;

    assert!(sent["command"].is_null(), "{sent}");

    let (a, b, new_text, stops) = match client {
        Client::Snippets => {
            let edit = &sent["edit"]["documentChanges"][0]["edits"][0];

            assert_eq!(edit["snippet"]["kind"], "snippet", "{sent}");
            let (t, stops) = expand(edit["snippet"]["value"].as_str().unwrap());
            let range = &edit["range"];

            (
                byte(text, &range["start"]),
                byte(text, &range["end"]),
                t,
                stops,
            )
        }
        Client::Plain => {
            let edit = &action.edits[doc.uri()][0];
            let end_of = |end| {
                let start = jai_language_server::Position {
                    line: 0,
                    character: 0,
                };

                text_in_range(
                    text,
                    jai_language_server::Range {
                        start,
                        end,
                    },
                )
                .len()
            };

            (
                end_of(edit.range.start),
                end_of(edit.range.end),
                edit.text.clone(),
                Vec::new(),
            )
        }
    };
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
        let (mut server, main) = start(client, &text);
        let a = action(&mut server, &main, "i|f k", "Add missing cases");
        let (out, stops) = applied(client, &main, &a);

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
        let (mut server, main) = start(client, &text);
        let a = action(&mut server, &main, "i|f ", "Add missing cases");
        let (out, stops) = applied(client, &main, &a);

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
    let (mut server, main) = start(Client::Snippets, &text);
    let a = action(&mut server, &main, "i|f k", "Add missing cases");
    let (out, stops) = applied(Client::Snippets, &main, &a);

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
        let (mut server, main) = start(client, text);
        let a = action(&mut server, &main, "P|oint.{x", "Add missing fields");
        let (out, stops) = applied(client, &main, &a);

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
    let (mut server, main) = start(Client::Snippets, text);
    let a = action(&mut server, &main, "P|oint.{}", "Add missing fields");
    let value = a.sent["edit"]["documentChanges"][0]["edits"][0]["snippet"]["value"]
        .as_str()
        .unwrap();

    assert_eq!(value, " s = ${1:\"\"} ");
}
