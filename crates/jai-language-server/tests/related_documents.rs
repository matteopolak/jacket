//! A pull of one open file carries the reports of the other open files for a client that takes
//! them (`relatedDocumentSupport`), so an edit in a file shows in the files that load it for a
//! client that pulls only the file it edited.
use serde_json::{Value, json};
use test_support::lsp::server::{Doc, Server, Setup};

const LIB: &str = "value :: () -> int {\n    return 1;\n}\n";
const CHANGED: &str = "value :: () -> string {\n    return \"a\";\n}\n";
const MAIN: &str = "#load \"lib.jai\";\n\nmain :: () {\n    n: int = value();\n}\n";

/// A server with `lib.jai` and `main.jai` open, for a client whose diagnostic capability is
/// `capability`.
struct Client {
    server: Server,
    lib: Doc,
    /// The URI of `main.jai`.
    main: String,
}

impl Client {
    fn new(capability: Value) -> Self {
        let mut server = Setup::stdlib()
            .project(&[("lib.jai", LIB), ("main.jai", MAIN)])
            .capabilities(json!({"textDocument": {"diagnostic": capability}}))
            .start();
        let lib = server.open("lib.jai", LIB);
        let main = server.open("main.jai", MAIN).uri().to_owned();

        Self {
            server,
            lib,
            main,
        }
    }

    /// The report of a pull of `lib.jai`.
    fn pull_lib(&mut self) -> Value {
        self.server.diagnostic_report(&self.lib)
    }
}

/// The report of a pull of `lib.jai` after an unsaved edit to it, and the uri of `main.jai`.
fn pull_after_edit(capability: Value) -> (Value, String) {
    let mut client = Client::new(capability);

    client.server.replace(&mut client.lib, CHANGED);

    (client.pull_lib(), client.main.clone())
}

#[test]
fn a_pull_carries_the_files_that_load_the_edited_one_for_a_client_that_takes_them() {
    let (report, main) = pull_after_edit(json!({"relatedDocumentSupport": true}));
    let related = &report["relatedDocuments"][&main];

    assert_eq!(report["kind"], "full", "{report}");
    assert_eq!(related["kind"], "full", "{report}");
    assert!(
        related["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|d| d["severity"] == 1)),
        "main.jai shows the type error the edit caused: {report}"
    );
}

#[test]
fn a_pull_from_a_client_that_does_not_take_them_carries_none() {
    let (report, _) = pull_after_edit(json!({}));

    assert!(report.get("relatedDocuments").is_none(), "{report}");
}

/// An editor that opens a program's files pulls each of them: the reports of all the others are
/// made again only when something may have changed them, not once for every pull.
#[test]
fn the_related_files_are_reported_again_only_after_a_change() {
    let mut client = Client::new(json!({"relatedDocumentSupport": true}));
    let main = client.main.clone();

    let first = client.pull_lib();

    // A pull that had to compile is not taken for the last word on the others, so the reports
    // may ride along once more.
    client.pull_lib();
    let unchanged = client.pull_lib();

    assert!(first["relatedDocuments"][&main].is_object(), "{first}");
    assert!(unchanged.get("relatedDocuments").is_none(), "{unchanged}");

    client.server.replace(&mut client.lib, CHANGED);
    let edited = client.pull_lib();

    assert!(edited["relatedDocuments"][&main].is_object(), "{edited}");
}

const ONE: &str = "#load \"shared.jai\";\nflag :: () {}\nmain :: () { use(); }\n";
const TWO: &str = "#load \"shared.jai\";\nmain :: () { use(); }\n";
const SHARED: &str = "use :: () {\n    flag();\n}\n";

/// A file of two programs has the errors of both, which a pull of it says. The report that
/// rides along with a pull of another file must say the same.
#[test]
fn a_related_report_says_what_a_pull_of_that_file_says() {
    let manifest = "[project]\nentry = [\"one.jai\", \"two.jai\"]\n";
    let files = [("one.jai", ONE), ("two.jai", TWO), ("shared.jai", SHARED)];
    let mut all = vec![("jacket.toml", manifest)];

    all.extend(files);
    let mut server = Setup::stdlib()
        .project(&all)
        .capabilities(json!({"textDocument": {"diagnostic": {"relatedDocumentSupport": true}}}))
        .start();
    let [one, _, shared] = files.map(|(name, text)| server.open(name, text));

    server.workspace_diagnostics();
    server.background();

    let related = server.diagnostic_report(&one)["relatedDocuments"][shared.uri()]["items"].clone();
    let direct = server.diagnostic_report(&shared)["items"].clone();

    assert_eq!(related, direct);
}
