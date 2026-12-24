//! Bounded byte buffers for the shared language server: a request is written into one
//! reserved buffer and the response read from another, each in one copy.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use jai_language_server::{Environment, JsonSession, Limits};

use crate::play::{STDLIB_ROOT, program_options, virtual_fs};

const INPUT_LIMIT: usize = 1024 * 1024;
const OUTPUT_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct Bridge {
    /// Files beside the program that it can import, as `play` takes them: workspace paths and
    /// their contents.
    library: BTreeMap<String, Vec<u8>>,
    /// Made by the first message, once every library file is known.
    session: Option<JsonSession>,
    input: Vec<u8>,
    output: Vec<u8>,
    diagnostic: Vec<u8>,
}

impl Bridge {
    fn fail(&mut self, message: impl ToString) -> u32 {
        self.input.clear();
        self.output.clear();
        self.diagnostic = message.to_string().into_bytes();
        1
    }

    /// Makes room for a request of `len` bytes and says where the host writes it (0: over the
    /// limit). A new request drops the last answer.
    fn reserve(&mut self, len: usize) -> usize {
        self.output.clear();
        self.diagnostic.clear();
        self.input.clear();

        if len > INPUT_LIMIT {
            self.fail("language message byte limit exceeded");
            return 0;
        }

        self.input.resize(len, 0);
        self.input.as_ptr() as usize
    }

    /// Adds the library file held in the input: its path, a NUL and its contents.
    fn add_file(&mut self) -> u32 {
        if self.session.is_some() {
            return self.fail("library files come before the first language message");
        }

        let mut path = std::mem::take(&mut self.input);
        let Some(end) = path.iter().position(|byte| *byte == 0) else {
            return self.fail("a library file needs a path and a NUL before its contents");
        };
        let contents = path.split_off(end + 1);

        path.pop();

        let Ok(path) = String::from_utf8(path) else {
            return self.fail("a library file's path must be UTF-8");
        };

        self.library.insert(path, contents);
        0
    }

    fn dispatch(&mut self) -> u32 {
        let bytes = std::mem::take(&mut self.input);
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return self.fail("language request must be UTF-8");
        };
        let session = self.session.get_or_insert_with(|| {
            JsonSession::new(Limits::browser(), lsp_environment(&self.library))
        });
        let messages = match session.handle_json(text) {
            Ok(messages) => messages,
            Err(error) => return self.fail(error),
        };
        let Some(length) = messages
            .iter()
            .try_fold(2usize, |length, message| {
                length.checked_add(message.len())?.checked_add(1)
            })
            .filter(|length| *length <= OUTPUT_LIMIT)
        else {
            return self.fail("language response byte limit exceeded");
        };
        let mut output = Vec::with_capacity(length);

        output.push(b'[');

        for (index, message) in messages.iter().enumerate() {
            if index != 0 {
                output.push(b',');
            }

            output.extend_from_slice(message.as_bytes());
        }

        output.push(b']');
        self.output = output;
        self.diagnostic.clear();
        0
    }
}

/// Hover and completion type-check against the bundled stdlib and the `library` files, as the
/// playground compiles.
pub fn lsp_environment(library: &BTreeMap<String, Vec<u8>>) -> Environment {
    let fs = Arc::new(virtual_fs(library));
    let option_fs = fs.clone();

    Environment {
        services: None,
        fs,
        options: Arc::new(move |main| program_options(&*option_fs, main, Path::new(STDLIB_ROOT))),
    }
}

thread_local! {
    static STATE: RefCell<Bridge> = RefCell::new(Bridge::default());
}

/// Run `f` on the bridge; 1 if it is already in use (a re-entrant call).
fn with<T>(fallback: T, f: impl FnOnce(&mut Bridge) -> T) -> T {
    STATE.with(|state| match state.try_borrow_mut() {
        Ok(mut bridge) => f(&mut bridge),
        Err(_) => fallback,
    })
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_reset() -> u32 {
    with(1, |bridge| {
        *bridge = Bridge::default();
        0
    })
}

/// Reserves `len` bytes for the next request and returns their address (0 when `len` is over
/// the limit, with the reason in the diagnostic). The host writes the UTF-8 request there, then
/// calls `jai_lsp_dispatch`; the address holds until the next call into this module.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_input(len: u32) -> usize {
    with(0, |bridge| bridge.reserve(len as usize))
}

/// Takes the bytes written by `jai_lsp_input` as a file programs can import: its workspace path
/// (`modules/Shapes/module.jai`), a NUL and its contents. Every file comes before the first
/// message.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_add_file() -> u32 {
    with(1, Bridge::add_file)
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_dispatch() -> u32 {
    with(1, Bridge::dispatch)
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_output_len() -> u32 {
    with(0, |bridge| bridge.output.len() as u32)
}

/// Where the response (`jai_lsp_output_len` bytes) is, until the next call into this module.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_output_ptr() -> usize {
    with(0, |bridge| bridge.output.as_ptr() as usize)
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_diagnostic_len() -> u32 {
    with(0, |bridge| bridge.diagnostic.len() as u32)
}

/// Where the reason of the last failure (`jai_lsp_diagnostic_len` bytes) is, as for the output.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn jai_lsp_diagnostic_ptr() -> usize {
    with(0, |bridge| bridge.diagnostic.as_ptr() as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_json_core_and_pointer_free_limits_are_paired() {
        let mut bridge = Bridge::default();
        let request =
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;

        put(&mut bridge, request.as_bytes());
        assert_eq!(bridge.dispatch(), 0);
        let output = std::str::from_utf8(&bridge.output).unwrap();

        assert!(output.contains("capabilities"));
        assert!(output.contains("\"id\":1"));
        assert_eq!(bridge.reserve(INPUT_LIMIT + 1), 0);
        assert!(bridge.input.is_empty());
        assert!(
            std::str::from_utf8(&bridge.diagnostic)
                .unwrap()
                .contains("limit")
        );
        assert_ne!(bridge.reserve(INPUT_LIMIT), 0);
        put(&mut bridge, &[0xff]);
        assert_eq!(bridge.dispatch(), 1);
        assert!(
            std::str::from_utf8(&bridge.diagnostic)
                .unwrap()
                .contains("UTF-8")
        );
    }

    /// What the host does: reserve the request's bytes and write them where it is told.
    fn put(bridge: &mut Bridge, message: &[u8]) {
        let at = bridge.reserve(message.len());

        assert_ne!(at, 0);
        assert_eq!(at, bridge.input.as_ptr() as usize);
        bridge.input.copy_from_slice(message);
    }

    #[test]
    fn a_request_crosses_in_one_reservation_and_the_response_is_read_in_place() {
        let mut bridge = Bridge::default();
        let request =
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;

        put(&mut bridge, request.as_bytes());
        assert_eq!(bridge.input.len(), request.len());
        assert_eq!(bridge.dispatch(), 0);
        assert!(!bridge.output.is_empty());
        // The next request drops the answer.
        let _ = bridge.reserve(1);

        assert!(bridge.output.is_empty());
    }

    fn send(bridge: &mut Bridge, message: &str) -> String {
        put(bridge, message.as_bytes());
        assert_eq!(bridge.dispatch(), 0);
        String::from_utf8(bridge.output.clone()).unwrap()
    }

    #[test]
    fn a_program_imports_the_library_files_it_was_given() {
        let open = |text: &str| {
            serde_json::json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {"textDocument": {
                    "uri": "file:///workspace/main.jai",
                    "languageId": "jai",
                    "version": 1,
                    "text": text,
                }},
            })
            .to_string()
        };
        let start =
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
        let text = "#import \"Shapes\";\nmain :: () { a: s64 = area(2, 3); }\n";
        let mut alone = Bridge::default();

        send(&mut alone, start);
        let published = send(&mut alone, &open(text));

        assert!(published.contains("Shapes"), "{published}");

        let mut bridge = Bridge::default();

        put(
            &mut bridge,
            b"modules/Shapes/module.jai\0area :: (w: s64, h: s64) -> s64 { return w * h; }\n",
        );
        assert_eq!(bridge.add_file(), 0);
        send(&mut bridge, start);
        let published = send(&mut bridge, &open(text));

        assert!(!published.contains(r#""severity":1"#), "{published}");
        // The program is already being checked against the files it has.
        put(&mut bridge, b"modules/Late/module.jai\0");
        assert_eq!(bridge.add_file(), 1);
    }

    #[test]
    fn hover_and_completion_use_the_bundled_stdlib() {
        let mut bridge = Bridge::default();

        send(
            &mut bridge,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
        );
        send(
            &mut bridge,
            r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
        );
        let text = concat!(
            "#import \"Basic\";\n",
            "main :: () {\n",
            "    count := 3;\n",
            "    print(\"%\", count);\n",
            "    \n",
            "}\n",
            "Pair :: struct { a: u8; b: s32; }\n",
        );
        let open = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {"textDocument": {
                "uri": "file:///jai-script/main.jai",
                "languageId": "jai",
                "version": 1,
                "text": text,
            }},
        })
        .to_string();

        send(&mut bridge, &open);
        let hover = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":3,"character":18}}}"#,
            ),
        );

        assert!(hover.contains("count: s64"), "{hover}");
        let layout = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":6,"character":1}}}"#,
            ),
        );

        assert!(
            layout.contains("size 8, align 4 (3 bytes of padding)"),
            "{layout}"
        );
        let completion = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":4,"character":4}}}"#,
            ),
        );

        assert!(completion.contains("\"label\":\"count\""), "{completion}");
        // An empty prefix lists the nearest names first and stops at the completion limit, so
        // the standard library's are asked for by a prefix, as a reader types one.
        send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai","version":2},"#,
                r#""contentChanges":[{"range":{"start":{"line":4,"character":4},"#,
                r#""end":{"line":4,"character":4}},"text":"pri"}]}}"#,
            ),
        );
        let completion = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/completion","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":4,"character":7}}}"#,
            ),
        );

        assert!(completion.contains("\"label\":\"print\""), "{completion}");
    }

    #[test]
    fn expansions_inlay_hints_and_format_strings_work_in_the_bridge() {
        let mut bridge = Bridge::default();

        send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"#,
                r#""textDocument":{"hover":{"contentFormat":["markdown","plaintext"]}}}}}"#,
            ),
        );
        let text = concat!(
            "#import \"Basic\";\n",
            "LIMIT :: #run 6 * 7;\n",
            "main :: () {\n",
            "    count := 3;\n",
            "    #insert \"twice := count * 2;\";\n",
            "    print(\"% %\\n\", count, twice);\n",
            "}\n",
        );
        let open = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {"textDocument": {
                "uri": "file:///jai-script/main.jai",
                "languageId": "jai",
                "version": 1,
                "text": text,
            }},
        })
        .to_string();

        send(&mut bridge, &open);
        // A format string with too few arguments is the compiler's warning.
        let bad = r##"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///jai-script/bad.jai","languageId":"jai","version":1,"text":"#import \"Basic\";\nmain :: () { print(\"% %\\n\", 1); }\n"}}}"##;
        let published = send(&mut bridge, bad);

        assert!(
            published.contains("incorrect number of arguments"),
            "{published}"
        );
        let hints = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/inlayHint","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""range":{"start":{"line":0,"character":0},"end":{"line":7,"character":0}}}}"#,
            ),
        );

        assert!(hints.contains("\"label\":\": s64\""), "{hints}");
        let expansion = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":3,"method":"jai/expansion","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":4,"character":6}}}"#,
            ),
        );

        assert!(expansion.contains("twice := count * 2;"), "{expansion}");
        let hover = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":5,"character":12}}}"#,
            ),
        );

        // The client asked for Markdown: the argument and its type are a code span.
        assert!(hover.contains(r#""kind":"markdown""#), "{hover}");
        assert!(hover.contains("`count: s64`"), "{hover}");
        assert!(hover.contains("`twice: s64`"), "{hover}");
        // `#import "Basic"` goes to the bundled stdlib, readable through `jai/source`.
        let definition = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/definition","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":0,"character":10}}}"#,
            ),
        );

        assert!(
            definition.contains(r#""uri":"file:///stdlib/Basic/module.jai""#),
            "{definition}"
        );
        let links = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/documentLink","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"}}}"#,
            ),
        );

        assert!(
            links.contains(r#""target":"file:///stdlib/Basic/module.jai""#),
            "{links}"
        );
        let source = send(
            &mut bridge,
            r#"{"jsonrpc":"2.0","id":7,"method":"jai/source","params":{"uri":"file:///stdlib/Basic/module.jai"}}"#,
        );
        let messages: Vec<serde_json::Value> = serde_json::from_str(&source).unwrap();
        let response = messages.iter().find(|message| message["id"] == 7).unwrap();

        assert_eq!(
            response["result"].as_str().unwrap(),
            include_str!("../../../stdlib/Basic/module.jai"),
            "jai/source must return the complete canonical public facade"
        );
    }

    #[test]
    fn asm_blocks_get_instruction_completion_and_hover_in_the_bridge() {
        let mut bridge = Bridge::default();

        send(
            &mut bridge,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
        );
        // An unterminated block, as it is while being typed.
        let open = concat!(
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"#,
            r#""uri":"file:///jai-script/main.jai","languageId":"jai","version":1,"#,
            r#""text":"main :: () {\n    total := 1;\n    #asm AVX2 {\n        vpaddd v:, v, v;\n        vpad\n}\n"}}}"#,
        );

        send(&mut bridge, open);
        let completion = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":4,"character":12}}}"#,
            ),
        );

        assert!(
            completion.contains(r#""label":"vpaddd""#)
                && completion.contains("vpaddd dst: vec, a: vec, b: vec/mem (AVX2)")
                && completion.contains("Add packed dwords"),
            "{completion}"
        );
        let hover = send(
            &mut bridge,
            concat!(
                r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"#,
                r#""textDocument":{"uri":"file:///jai-script/main.jai"},"#,
                r#""position":{"line":3,"character":10}}}"#,
            ),
        );

        assert!(
            hover.contains("Requires AVX2") && hover.contains(r#""id":3"#),
            "{hover}"
        );
    }
}
