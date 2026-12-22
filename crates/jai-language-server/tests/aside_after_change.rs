//! A compile made beside the kept ones for one question (who reads a note) goes when a file it
//! read changes on disk: the question asked again is answered from the new contents.
use std::sync::mpsc::channel;
use std::time::Duration;

use jai_language_server::{DocumentUri, Session};
use test_support::TempDir;
use test_support::lsp::{at_offset, lean_session};

#[test]
fn a_disk_change_drops_the_compile_made_for_a_note() {
    let dir = TempDir::new("aside-after-change");
    let library = dir.join("library.jai");
    let main = dir.join("main.jai");
    let text = "#load \"library.jai\";\nThing :: struct { a: int; @Unread }\nmain :: () { t: Thing; helper(); }\n";

    std::fs::write(&library, "helper :: () { }\n").unwrap();
    std::fs::write(&main, text).unwrap();

    let uri = DocumentUri::from_path(&main).unwrap();
    let mut s = lean_session();
    let (wake, landed) = channel();

    s.open(uri.clone(), 1, text.into()).unwrap();
    s.compile_on_workers(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));

    let wait_for = |s: &Session, compiles: usize| {
        while s.compile_counts().1 < compiles {
            landed.recv_timeout(Duration::from_secs(60)).unwrap();
            s.collect_compiles();
        }
    };

    // The program's own compile, then the one beside it, which nobody takes.
    let _ = s.diagnostics(&uri);

    wait_for(&s, 1);
    s.definition(&uri, at_offset(text, "@Unread", 2)).unwrap();
    wait_for(&s, 2);

    std::fs::write(&library, "helper :: () { x := 1; }\n").unwrap();
    s.saved_file_changed(&library, false);

    assert_eq!(s.compile_counts().1, 0);
}
