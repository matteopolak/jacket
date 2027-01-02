//! The dependency lookups made for a `jacket.toml`.

use std::rc::Rc;

use jai_language_server::{
    DependencyRequest, DependencySource, DependencyStanding, DocumentUri, Position, Range, Session,
};

use crate::jacket_toml::{DEPENDENCIES, Fake};

fn session_hints(s: &Session, uri: &DocumentUri) -> Vec<(u32, String)> {
    let all = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: 99,
            character: 0,
        },
    };

    s.inlay_hints(uri, all)
        .unwrap()
        .into_iter()
        .map(|h| (h.position.line, h.label))
        .collect()
}

/// A [`Session`] on a project of only `jacket.toml`, for what the server's transport asks about
/// its dependency lookups and a client cannot.
fn dependency_session(config: &str) -> (test_support::TempDir, Session, DocumentUri) {
    let dir = test_support::lsp::project("jacket-toml", &[("jacket.toml", config)]);
    let mut s = test_support::lsp::workspace_session(&dir);
    let uri = test_support::lsp::uri_of(&dir.join("jacket.toml"));

    s.open(uri.clone(), 1, config.into()).unwrap();
    (dir, s, uri)
}

#[test]
fn a_dependency_shows_its_pin_a_newer_release_and_one_still_waiting() {
    let (_dir, mut s, uri) = dependency_session(DEPENDENCIES);
    let source = Rc::new(Fake::default());

    s.set_dependency_source(source.clone());
    assert!(
        session_hints(&s, &uri).is_empty(),
        "nothing is known until the lookup is back"
    );
    assert_eq!(*source.asked.borrow(), ["jaison"]);
    assert!(s.dependency_lookups_waiting());
    *source.known.borrow_mut() = Some(DependencyStanding {
        pinned: Some("v1.2.0".into()),
        newer: Some("v1.4.0".into()),
        waiting: Some(("v1.5.0".into(), "3 days".into())),
        problem: None,
    });
    assert_eq!(
        session_hints(&s, &uri),
        [
            (1, "pinned v1.2.0".to_string()),
            (1, "v1.4.0 available".to_string()),
            (1, "v1.5.0 in 3 days".to_string()),
        ]
    );
}

#[test]
fn an_arrived_lookup_asks_for_the_hints_again() {
    let (_dir, mut s, _uri) = dependency_session(DEPENDENCIES);
    let source = Rc::new(Fake::default());

    s.set_dependency_source(source.clone());
    assert!(!s.take_dependency_arrivals());
    *source.arrived.borrow_mut() = true;
    assert!(s.take_dependency_arrivals());
    assert!(!s.take_dependency_arrivals());
}

#[cfg(feature = "dependency-hints")]
#[test]
fn a_live_lookup_answers_at_once_and_announces_what_it_found() {
    use jai_language_server::manifest::live::Live;
    // A folder that is no repository: the lookup fails at its first git call, offline.
    let dir = test_support::lsp::project("live-dependencies", &[]);
    let live = Live::default();
    let request = DependencyRequest {
        dir: dir.to_path_buf(),
        name: "jaison".into(),
        entry: jacket_config::Dependency {
            git: "someone/jaison".into(),
            version: Some("^1".into()),
            ..jacket_config::Dependency::default()
        },
        resolver: jacket_config::Resolver::default(),
    };

    assert_eq!(
        live.lookup(&request),
        None,
        "the first look starts the fetch"
    );
    let started = std::time::Instant::now();

    while !live.take_arrivals() {
        assert!(
            started.elapsed().as_secs() < 30,
            "the lookup never finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    assert!(!live.waiting());
    let found = live.lookup(&request).expect("the answer is kept");

    assert!(found.problem.is_some(), "{found:?}");
    assert!(!live.take_arrivals(), "a kept answer starts no new fetch");
}
