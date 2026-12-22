//! A compile a request waits for is not dropped for one that nobody waits for.
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use super::{Environment, Limits, Session};
use crate::DocumentUri;

const TEXT: &str = "main :: () { x := 1; }\n";

#[test]
fn a_compile_for_later_does_not_drop_the_one_a_request_waits_for() {
    let mut s = Session::new(
        Limits::default(),
        Environment {
            services: None,
            fs: Arc::new(jaic::sema::NativeFs),
            options: Arc::new(|_| jaic::sema::Options::host()),
        },
    );
    let (wake, landed) = channel();

    s.compile_on_workers(Arc::new(move || {
        let _ = wake.send(());
    }));
    let uri = DocumentUri::parse("file:///awaited/main.jai").unwrap();

    s.open(uri.clone(), 1, TEXT.into()).unwrap();

    while s.parsing() {
        let _ = landed.recv_timeout(Duration::from_millis(100));

        s.land_parses(false);
    }

    let asks = |s: &Session| s.with_semantic(&uri, TEXT, |_, _: &Path| Some(()));
    // A request: the compile it waits for goes to a worker.
    let answering = s.set_answering(true);

    assert!(asks(&s).is_none());
    s.set_answering(answering);
    // What a completion leaves for later is of another text of the same program.
    s.want_compile(&uri, "main :: () { x := 12; }\n");
    assert!(s.warm_pending().is_none());
    assert_eq!(
        s.compile_counts().0,
        1,
        "no compile is started in its place"
    );

    while s.compiles_waiting() {
        let _ = landed.recv_timeout(Duration::from_millis(100));

        s.collect_compiles();
    }

    assert!(
        s.with_cached_semantic(&uri, TEXT, |_, _| Some(()))
            .is_some(),
        "the compile the request waits for was made"
    );
    assert!(s.compile_pending(), "the other is still to be made");
}
