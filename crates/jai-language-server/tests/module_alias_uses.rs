//! A module alias names its module wherever it is used, also in a body the checker could not
//! finish (here the Windows procedures on a host without them): the answer must not depend on
//! which statements happened to be checked, or the editor's answers change while typing.
use jai_language_server::Position;
use test_support::lsp::server::{Change, Doc, Expect::*, Server, Setup};

fn probe() {
    let root = test_support::repo::stdlib();
    let main = root.join("Input/tests/windows-device-decoding.jai");
    let module = root.join("internal/input/windows-devices/module.jai");
    let (main, module) = (main.canonicalize().unwrap(), module.canonicalize().unwrap());
    let windows = root
        .join("internal/bindings/windows-api/user/module.jai")
        .canonicalize()
        .unwrap();
    let text = std::fs::read_to_string(&module).unwrap();
    let mut server = Setup::stdlib().start();
    let config = main.parent().unwrap().join("jacket.toml");

    server.open(
        config.to_str().unwrap(),
        "[project]\nentry = [\"windows-device-decoding.jai\"]\n",
    );
    server.open(
        main.to_str().unwrap(),
        &std::fs::read_to_string(&main).unwrap(),
    );
    let mut doc = server.open(module.to_str().unwrap(), &text);

    let check = |server: &mut Server, doc: &Doc, label: &str| {
        let _ = server.diagnostics(doc);
        let text = doc.text();
        let mut uses = 0;

        for (line, content) in text.lines().enumerate() {
            for (column, _) in content.match_indices("Windows_Api.") {
                if column > 0 && content.as_bytes()[column - 1].is_ascii_alphanumeric() {
                    continue;
                }

                let position = Position {
                    line: line as u32,
                    character: column as u32,
                };
                let found = server.definition(doc, position);

                assert_eq!(
                    found.len(),
                    1,
                    "{label}: definition of `Windows_Api` at {position:?}"
                );
                assert!(
                    found[0]
                        .uri
                        .ends_with(windows.file_name().unwrap().to_str().unwrap())
                        && found[0].uri.contains("/windows-api/user/"),
                    "{label}: `Windows_Api` at {position:?} went to {}",
                    found[0].uri
                );
                server.hover(doc, position).check(&[StartsWith(
                    "Windows_Api :: #import \"internal/bindings/windows-api/user\"",
                )]);
                uses += 1;
            }
        }

        assert!(uses > 20, "{label}: only {uses} uses found");
    };

    check(&mut server, &doc, "as written");
    // A stray statement in the first procedure fails that body; the others must not change.
    // It goes in as line 10, before this one.
    assert_eq!(doc.position("    if payload.dbch_devicetype").line, 10);
    server.change(
        &mut doc,
        &[Change {
            marked: "|    if payload.dbch_devicetype",
            new: "    __\n",
        }],
    );
    check(&mut server, &doc, "after a stray statement");
}

#[test]
fn module_alias_answers_do_not_depend_on_the_checked_statements() {
    // The compiler thread of `jailsp` has a large stack; the parser's depth budget needs it.
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(probe)
        .unwrap()
        .join()
        .unwrap();
}
