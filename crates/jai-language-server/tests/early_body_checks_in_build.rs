#![cfg(not(target_arch = "wasm32"))]
//! The real server over stdio: a build metaprogram that reads `TYPECHECKED` messages gets the
//! bodies of the program's sources checked before it adds the rest of the program. A body that
//! needs a constant or module argument it adds later fails that early check; the editor must not
//! show that failure once the name is there.
use std::time::Duration;

use serde_json::json;
use test_support::lsp::stdio::Server;
use test_support::lsp::{project, uri_of};

const FIRST: &str = r#"#import "Basic";
#import "Compiler";
#run build();
build :: () {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("app");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string("LATE :: 3; DEBUG :: false;", w);
    while true {
        message := compiler_wait_for_message();
        if message.workspace != w continue;
        if message.kind == {
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;
                for typechecked.structs {
                    s := it.expression.defined_type;
                }
            case .COMPLETE;
                break;
        }
    }
    compiler_end_intercept(w);
}
"#;

const MAIN: &str = r#"using Basic :: #import "Basic"()(MEMORY_DEBUGGER = DEBUG);
#import "Bucket_Array";
Data :: struct { info: Holder.Info; flags: Holder.Flag; }
Holder :: struct {
    using #as data: Data;
    values: [4] s32;
    Info :: struct { size: s64; }
    Flag :: enum { A; B; }
}
all: Bucket_Array(Holder, 8);
touch :: (data: Data) -> s64 { return data.info.size; }
visit :: () {
    for * holder : all {
        holder.values[0] = 1;
        assert(touch(holder.*) >= 0);
        #if DEBUG { print("%\n", it_index); }
    }
}
total :: (holder: Holder) -> s32 {
    sum: s32;
    for holder.values { sum += it + LATE; }
    assert(sum >= 0);
    return sum;
}
main :: () {
    holder: Holder;
    print("%\n", total(holder));
}
"#;


#[test]
fn a_body_that_needs_a_name_added_later_shows_no_error_once_it_is_there() {
    let dir = project(
        "early-body-checks-stdio",
        &[
            ("first.jai", FIRST),
            ("main.jai", MAIN),
            ("jacket.toml", "[project]\nentry = [\"first.jai\"]\n"),
        ],
    );
    let root = dir.to_path_buf();
    let server = Server::start(env!("CARGO_BIN_EXE_jailsp"));
    let ru = uri_of(&root).as_str().to_string();
    let limit = Duration::from_secs(120);

    server.initialize_within(limit, json!({"processId": null, "rootUri": ru, "workspaceFolders": [{"uri": ru, "name": "app"}],
        "capabilities": {"textDocument": {"diagnostic": {"dynamicRegistration": false}}, "workspace": {"diagnostics": {"refreshSupport": true}}}}));
    let mut uris = Vec::new();

    for file in ["first.jai", "main.jai"] {
        let uri = uri_of(&root.join(file)).as_str().to_string();

        server.open(&uri, &std::fs::read_to_string(root.join(file)).unwrap());
        uris.push(uri);
    }

    // The editor pulls again whenever the server says its answers moved.
    let mut errors = Vec::new();

    for _ in 0..8 {
        errors.clear();
        server.discard_received();

        for uri in &uris {
            let report = server.request_within(
                limit,
                "textDocument/diagnostic",
                json!({"textDocument": {"uri": uri}}),
            );

            for item in report["items"].as_array().cloned().unwrap_or_default() {
                if item["severity"] == 1 {
                    errors.push(item["message"].as_str().unwrap_or_default().to_string());
                }
            }
        }

        let refresh = server.try_wait_within(Duration::from_secs(20), "a refresh", |m| {
            m["method"] == "workspace/diagnostic/refresh"
        });

        if refresh.is_none() {
            break;
        }
    }

    assert_eq!(errors, Vec::<String>::new());
}
