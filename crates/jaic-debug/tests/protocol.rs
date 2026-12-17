//! The adapter against a scripted client and a hub nobody compiles for: framing, ordering,
//! the token and the end of the session.
use std::net::TcpListener;
use std::sync::Arc;

use jaic::debugger::{Event, Hub, Stream};
use jaic_debug::Server;
use serde_json::json;
use test_support::dap::Client;

/// A client connected to a server over loopback, serving `hub`.
fn session(hub: &Arc<Hub>, token: Option<&str>) -> Client {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (hub, token) = (Arc::clone(hub), token.map(str::to_string));

    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let writer = stream.try_clone().unwrap();

        Server::new(hub, token).serve(std::io::BufReader::new(stream), writer);
    });

    Client::connect(port)
}

#[test]
fn a_session_runs_in_order_from_initialize_to_terminated() {
    let hub = Hub::new();
    let mut client = session(&hub, None);
    let capabilities = client.ok("initialize", json!({"adapterID": "jai"}));

    assert_eq!(capabilities["supportsConfigurationDoneRequest"], true);

    client.event("initialized");
    client.ok("launch", json!({}));
    client.ok("setExceptionBreakpoints", json!({"filters": []}));

    // Nothing may start before the client says it is ready.
    let waiting = {
        let hub = Arc::clone(&hub);

        std::thread::spawn(move || hub.wait_configured())
    };

    client.ok("configurationDone", json!({}));

    assert!(waiting.join().unwrap());

    let threads = client.ok("threads", json!({}));

    assert_eq!(threads["threads"][0]["name"], "compiler");

    hub.emit(Event::Console {
        stream: Stream::Stdout,
        text: "hello\n".into(),
    });
    hub.emit(Event::Terminated {
        exit_code: 0,
    });

    let events = client.events_until("terminated");
    let names: Vec<&str> = events
        .iter()
        .map(|e| e["event"].as_str().unwrap())
        .collect();

    assert_eq!(names, ["output", "exited", "terminated"]);
    assert_eq!(events[0]["body"]["category"], "stdout");
    assert_eq!(events[0]["body"]["output"], "hello\n");
    assert_eq!(events[1]["body"]["exitCode"], 0);

    hub.wait_finished(std::time::Duration::from_secs(60));
    client.ok("disconnect", json!({}));
    assert!(hub.is_disconnected());
}

#[test]
fn an_unknown_request_fails_without_ending_the_session() {
    let hub = Hub::new();
    let mut client = session(&hub, None);
    let response = client.request("evaluateEverything", json!({}));

    assert_eq!(response["success"], false);
    assert!(
        response["message"]
            .as_str()
            .unwrap()
            .contains("unsupported")
    );
    client.ok("initialize", json!({}));
}

#[test]
fn launch_without_the_token_is_refused_and_the_connection_closed() {
    let hub = Hub::new();
    let mut client = session(&hub, Some("s3cret"));

    client.ok("initialize", json!({}));

    let refused = client.request("launch", json!({"token": "wrong"}));

    assert_eq!(refused["success"], false);
    assert!(refused["message"].as_str().unwrap().contains("token"));
    client.drain();
    assert!(hub.is_disconnected());
}

#[test]
fn only_initialize_works_before_the_token_is_given() {
    let hub = Hub::new();
    let mut client = session(&hub, Some("s3cret"));
    let refused = client.request("threads", json!({}));

    assert_eq!(refused["success"], false);
    assert!(!hub.wait_configured());
}

#[test]
fn the_right_token_opens_the_session() {
    let hub = Hub::new();
    let mut client = session(&hub, Some("s3cret"));

    client.ok("initialize", json!({}));
    client.ok("attach", json!({"token": "s3cret"}));
    client.ok("configurationDone", json!({}));
    assert!(hub.wait_configured());
}

#[test]
fn a_client_that_hangs_up_releases_a_compile_that_waits_for_it() {
    let hub = Hub::new();
    let client = session(&hub, None);

    drop(client);
    assert!(!hub.wait_configured());
}
