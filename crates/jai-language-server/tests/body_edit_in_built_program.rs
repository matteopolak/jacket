//! Typing in a body of a program a metaprogram built replaces that body in the kept compile
//! instead of compiling the whole program again.


pub(crate) const BUILT_UTIL: &str =
    "clamp_it :: (x: int) -> int {\n    if x > LIMIT return LIMIT;\n    return x;\n}\n";


/// The metaprogram adds both files to the program it builds, and nothing loads the second: only
/// the built program has it.
const ADDED_FIRST: &str = "#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    w := compiler_create_workspace(\"app\");\n    add_build_file(\"src/main.jai\", w);\n    \
    add_build_file(\"src/util.jai\", w);\n    add_build_string(\"LIMIT :: 3;\", w);\n}\n";

const ADDED_MAIN: &str = "main :: () { x := clamp_it(9); }\n";

mod on_workers {
    //! The same edit through the server's own loop: the compile and its lints run on workers, and
    //! a request is answered once they land.
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    use jai_language_server::{JsonSession, Limits};
    use serde_json::{Value, json};
    use test_support::lsp::{modules_environment, project, uri_of};

    fn parse(messages: Vec<String>) -> Vec<Value> {
        messages
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    }

    fn send(json: &mut JsonSession, message: &Value) -> Vec<Value> {
        parse(json.handle_json(&message.to_string()).unwrap())
    }

    /// Ask for the diagnostics of `uri` and drive the server until they are answered.
    fn pull(json: &mut JsonSession, landed: &Receiver<()>, id: u64, uri: &str) -> Vec<Value> {
        let mut seen = send(
            json,
            &json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/diagnostic",
                "params": {"textDocument": {"uri": uri}}}),
        );

        seen.extend(parse(json.warm_pending().unwrap()));

        for _ in 0..40 {
            if seen.iter().any(|m| m["id"] == id) {
                break;
            }

            landed
                .recv_timeout(Duration::from_secs(120))
                .expect("a compile or the lints land");
            seen.extend(parse(json.compiles_landed().unwrap()));
            seen.extend(parse(json.warm_pending().unwrap()));
        }

        seen.into_iter().filter(|m| m["id"] == id).collect()
    }

    #[test]
    fn an_edit_in_a_file_only_the_built_program_has_replaces_a_body_and_compiles_nothing() {
        let dir = project(
            "body-edit-built-workers",
            &[
                ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
                ("first.jai", super::ADDED_FIRST),
                ("src/main.jai", super::ADDED_MAIN),
                ("src/util.jai", super::BUILT_UTIL),
            ],
        );
        let mut json = JsonSession::new(Limits::default(), modules_environment(None));
        let (wake, landed): (_, Receiver<()>) = channel();

        json.compile_on_workers(std::sync::Arc::new(move || {
            let _ = wake.send(());
        }));
        json.defer_compiles(true);
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "capabilities": {"textDocument": {"diagnostic": {}}},
                "workspaceFolders": [{"uri": uri_of(&dir).as_str(), "name": "w"}]}}),
        );
        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        );
        let uri = uri_of(&dir.join("src/util.jai")).as_str().to_string();

        send(
            &mut json,
            &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {"uri": uri, "languageId": "jai", "version": 1,
                    "text": super::BUILT_UTIL}}}),
        );
        pull(&mut json, &landed, 2, &uri);

        // The first edit may settle which program answers; the next ones are the measure.
        let edit = |json: &mut JsonSession, version: u64, text: String| {
            send(
                json,
                &json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                    "textDocument": {"uri": uri, "version": version},
                    "contentChanges": [{"text": text}]}}),
            );
        };

        edit(
            &mut json,
            2,
            super::BUILT_UTIL.replace("return x;", "return x + 0;"),
        );
        pull(&mut json, &landed, 3, &uri);
        let (compiled, replaced) = (
            json.session().compile_counts().0,
            json.session().compile_work().bodies,
        );

        for version in 3..6u64 {
            edit(
                &mut json,
                version,
                super::BUILT_UTIL.replace("return x;", &format!("return x + {version};")),
            );
            pull(&mut json, &landed, 10 + version, &uri);
        }

        assert_eq!(
            json.session().compile_counts().0,
            compiled,
            "compiled again"
        );
        assert_eq!(json.session().compile_work().bodies, replaced + 3);
    }
}
