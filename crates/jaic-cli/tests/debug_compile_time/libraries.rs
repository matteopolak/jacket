//! Compile-time debugging of library code: a breakpoint or a step in the standard library or in
//! a module from `-import_dir` stops in that file's source.
//! Ours: written for jaic's own debugger.
use super::*;

fn repo_file(relative: &str) -> PathBuf {
    std::fs::canonicalize(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(relative),
    )
    .unwrap()
}

/// A session of `file` with `-import_dir` set to the fixtures' `libs` folder.
fn with_libs(file: &str) -> (Child, Client) {
    let libs = fixture("libs");
    let (child, mut client) = stdio_with(file, &["-import_dir", libs.to_str().unwrap()]);

    client.ok("initialize", json!({"adapterID": "jai"}));
    client.ok("launch", json!({}));

    (child, client)
}

fn break_in(client: &mut Client, path: &std::path::Path, line: u64) {
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": path}, "breakpoints": [{"line": line}]}),
    );
}

/// The innermost frame's name, line and source path.
fn top(client: &mut Client) -> (String, u64, String) {
    let trace = client.ok("stackTrace", json!({"threadId": 1}));
    let frame = &trace["stackFrames"][0];

    (
        frame["name"].as_str().unwrap().to_string(),
        frame["line"].as_u64().unwrap(),
        frame["source"]["path"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

#[test]
fn a_breakpoint_in_a_standard_library_procedure_stops_there() {
    let scalar = repo_file("stdlib/Basic/scalar.jai");
    let (child, mut client) = session("library_std.jai");

    let source = std::fs::read_to_string(&scalar).unwrap();
    let to_upper = source.find("\nto_upper ::").unwrap() + 1;
    // The first line of its body.
    let at = source[..to_upper].lines().count() as u64 + 2;

    break_in(&mut client, &scalar, at);
    client.ok("configurationDone", json!({}));
    assert_eq!(client.event("stopped")["body"]["reason"], "breakpoint");

    let (name, line, path) = top(&mut client);

    assert_eq!((name.as_str(), line), ("to_upper", at));
    assert_eq!(std::fs::canonicalize(path).unwrap(), scalar);

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": scalar}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn a_breakpoint_in_an_import_dir_module_stops_there() {
    let module = std::fs::canonicalize(fixture("libs/Shapes/module.jai")).unwrap();
    let (child, mut client) = with_libs("library_dir.jai");

    break_in(&mut client, &module, 2);
    client.ok("configurationDone", json!({}));
    assert_eq!(client.event("stopped")["body"]["reason"], "breakpoint");

    let (name, line, path) = top(&mut client);

    assert_eq!((name.as_str(), line), ("double", 2));
    assert_eq!(std::fs::canonicalize(path).unwrap(), module);

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": module}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn stepping_in_from_the_program_enters_a_library_procedure() {
    let module = std::fs::canonicalize(fixture("libs/Shapes/module.jai")).unwrap();
    let (child, mut client) = with_libs("library_step.jai");

    break_at(&mut client, "library_step.jai", json!([{"line": 5}]));
    client.ok("configurationDone", json!({}));
    client.event("stopped");
    assert_eq!(top(&mut client).0, "run_double");

    client.ok("stepIn", json!({"threadId": 1}));
    client.event("stopped");

    let (name, line, path) = top(&mut client);

    assert_eq!((name.as_str(), line), ("double", 2));
    assert_eq!(std::fs::canonicalize(path).unwrap(), module);

    break_at(&mut client, "library_step.jai", json!([]));
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn a_breakpoint_in_a_string_procedure_stops_there() {
    let bytes = repo_file("stdlib/String/bytes.jai");
    let (child, mut client) = session("library_find.jai");

    // `for i: max(start_index, 0)..s.count - 1 if s[i] == byte return i;`
    break_in(&mut client, &bytes, 167);
    client.ok("configurationDone", json!({}));
    assert_eq!(client.event("stopped")["body"]["reason"], "breakpoint");

    let (name, line, path) = top(&mut client);

    assert_eq!((name.as_str(), line), ("find_index_from_left", 167));
    assert_eq!(std::fs::canonicalize(path).unwrap(), bytes);

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": bytes}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}

#[test]
fn a_breakpoint_in_a_library_macro_stops_there() {
    let module = std::fs::canonicalize(fixture("libs/Shapes/module.jai")).unwrap();
    let (child, mut client) = with_libs("library_macro.jai");

    break_in(&mut client, &module, 7);
    client.ok("configurationDone", json!({}));
    assert_eq!(client.event("stopped")["body"]["reason"], "breakpoint");

    let (_, line, path) = top(&mut client);

    assert_eq!(line, 7);
    assert_eq!(std::fs::canonicalize(path).unwrap(), module);

    client.ok(
        "setBreakpoints",
        json!({"source": {"path": module}, "breakpoints": []}),
    );
    client.ok("continue", json!({"threadId": 1}));
    finish(child, client);
}
