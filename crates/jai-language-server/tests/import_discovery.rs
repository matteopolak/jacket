//! Original failed-discovery reducers; no corpus or stdlib implementation inputs.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use jai_language_server::{Environment, Position};
use jaic::sema::{FileSystem, Options, VirtualFs};
use jaic::shared::Lock;
use test_support::lsp::server::{Change, Diagnostic, Doc, FileChange, Server, Setup};

#[derive(Default)]
pub(crate) struct CountingFs {
    pub(crate) fs: Lock<VirtualFs>,
    pub(crate) listings: AtomicUsize,
}

impl CountingFs {
    pub(crate) fn insert(&self, path: &str, text: &str) {
        self.fs.borrow_mut().insert(path, text.as_bytes());
    }
}

impl FileSystem for CountingFs {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.fs.borrow().read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.fs.borrow().is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.fs.borrow().is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        self.listings.fetch_add(1, Relaxed);
        self.fs.borrow().list_dir(path)
    }
}


/// A server over `fs`, with `/lsp-test/modules` as the module search path.
fn server(fs: Arc<CountingFs>) -> Server {
    Setup::environment(Environment {
        services: None,
        fs,
        options: Arc::new(|_| {
            let mut options = Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            options.import_paths = vec!["/lsp-test/modules".into()];
            options
        }),
    })
    .start()
}

/// Whether the diagnostics of `doc` have an error about `Unavailable`.
fn reports_unavailable(server: &mut Server, doc: &Doc) -> (bool, Vec<Diagnostic>) {
    let found = server.diagnostics(doc);
    let reported = found
        .iter()
        .any(|e| e.severity == 1 && e.message.contains("Unavailable"));

    (reported, found)
}

#[test]
fn incremental_and_fresh_sessions_keep_imported_navigation_and_retry_discovery() {
    let fs = Arc::new(CountingFs::default());
    let text = "// 🧭\n#import \"Unavailable\";\n#import \"Available\";\nmain :: () { value := published; }\n";

    fs.insert("/lsp-test/main.jai", text);
    fs.insert("/lsp-test/modules/Available/module.jai", "published :: 42;");
    let pos = Position {
        line: 3,
        character: text.lines().nth(3).unwrap().find("published").unwrap() as u32,
    };
    let mut session = server(fs.clone());
    let mut main = session.open("main.jai", text);
    let (reported, errors) = reports_unavailable(&mut session, &main);

    assert!(reported, "{text}: {errors:?}");
    assert!(session.try_hover(&main, pos).is_some(), "{text}");
    let definitions = session.definition(&main, pos);

    assert_eq!(definitions.len(), 1, "{definitions:?}");
    assert!(
        definitions[0].uri.ends_with("/Available/module.jai"),
        "{definitions:?}"
    );
    let items = session.completion(&main, pos);

    items.check(&["published"], &[]);

    fs.insert("/lsp-test/modules/Unavailable/module.jai", "other :: 7;");
    session.file_changed("modules/Unavailable/module.jai", FileChange::Created);
    // Inserts a space at the UTF-16 boundary after the emoji.
    session.change(
        &mut main,
        &[Change {
            marked: "// 🧭|",
            new: " ",
        }],
    );
    let (reported, errors) = reports_unavailable(&mut session, &main);

    assert!(!reported, "{}: {errors:?}", main.text());
    assert_eq!(session.definition(&main, pos), definitions);
    let mut fresh = server(fs.clone());
    let main = fresh.open("main.jai", &text.replacen("🧭", "🧭 ", 1));
    let (reported, errors) = reports_unavailable(&mut fresh, &main);

    assert!(!reported, "{}: {errors:?}", main.text());
    assert_eq!(fresh.definition(&main, pos), definitions);
}
