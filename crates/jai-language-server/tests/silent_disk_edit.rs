//! A file changed on disk without any notification (a client without a watcher, a tool that
//! rewrites in place) must not leave answers that mix cached offsets with the new text.
use jai_language_server::Position;
use test_support::lsp::project;
use test_support::lsp::server::{Server, Setup};

/// Where each workspace symbol matching `wanted_name` starts.
fn found(server: &mut Server) -> Vec<Position> {
    server
        .workspace_symbols("wanted_name")
        .into_iter()
        .map(|(_, location)| location.range.start)
        .collect()
}

#[test]
fn workspace_symbols_of_a_closed_file_survive_a_silent_edit() {
    let dir = project(
        "silent-edit",
        &[
            ("main.jai", "main :: () {}\n"),
            ("util.jai", "wanted_name :: () {}\n"),
        ],
    );
    let mut server = Setup::stdlib().workspace_at(&dir).start();

    server.open("main.jai", "main :: () {}\n");

    let before = found(&mut server);

    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!(before[0].line, 0);
    // Rewritten behind the server's back: the declaration moves down three lines.
    std::fs::write(
        dir.join("util.jai"),
        "// one\n// two\n// three\nwanted_name :: () {}\n",
    )
    .unwrap();
    let after = found(&mut server);

    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(after[0].line, 3, "{after:?}");
    assert_eq!(after[0].character, 0);
}

/// A closed file rewritten so that it now declares the name asked for: the stale scan had no
/// such name, and the new one is found anyway.
#[test]
fn workspace_symbols_find_a_name_a_silent_edit_added() {
    let dir = project(
        "silent-rename",
        &[
            ("main.jai", "main :: () {}\n"),
            ("util.jai", "other_name :: () {}\n"),
        ],
    );
    let mut server = Setup::stdlib().workspace_at(&dir).start();

    server.open("main.jai", "main :: () {}\n");
    assert_eq!(found(&mut server), []);
    std::fs::write(dir.join("util.jai"), "\n\nwanted_name :: () {}\n").unwrap();
    let after = found(&mut server);

    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(after[0].line, 2);
}

/// An open document the parser gives up on (nested past its budget) lists the declarations of
/// its last text that parsed, at the place they are in the text now.
#[test]
fn workspace_symbols_of_an_open_file_that_does_not_parse_are_where_they_are_now() {
    // The server parses on a thread with a 1 GiB stack; a test thread's 2 MiB is too little for
    // a debug build to parse even a few hundred nested brackets.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let dir = project("unparsed-open", &[("main.jai", "main :: () {}\n")]);
            let mut server = Setup::stdlib().workspace_at(&dir).start();
            let text = "main :: () {}\nwanted_name :: () {}\n";
            let mut main = server.open("main.jai", text);
            // Three lines added above, the last of them too deeply nested to parse.
            let edited = format!("// one\n// two\ndeep :: {};\n{text}", "(".repeat(1100));

            server.replace(&mut main, &edited);

            let found = found(&mut server);

            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(found[0].line, 4, "{found:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
