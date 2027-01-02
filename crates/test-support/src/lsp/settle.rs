//! What a transport does while no input arrives, driven in process until no work is left.
//!
//! Nothing here limits the number of rounds: a loop that never ends is a test that times out.
//! Each entry point drives its own set of steps, and returns or hands over every message.
use std::sync::mpsc::Receiver;
use std::time::Duration;

use jai_language_server::{JsonSession, Session};
use serde_json::Value;

/// A client of a [`JsonSession`] that reads, and may answer, what the server sends while it
/// settles.
pub trait Client {
    fn json(&mut self) -> &mut JsonSession;

    /// One batch of messages, as soon as the step that made it is over.
    fn receive(&mut self, messages: Vec<String>);
}

/// A session with nobody reading.
impl Client for JsonSession {
    fn json(&mut self) -> &mut JsonSession {
        self
    }

    fn receive(&mut self, _: Vec<String>) {
    }
}

fn parsed(messages: Vec<String>) -> impl Iterator<Item = Value> {
    messages
        .into_iter()
        .map(|m| serde_json::from_str(&m).expect("JSON from the server"))
}

/// Background work alone.
pub fn background(json: &mut JsonSession) -> Vec<Value> {
    let mut out = Vec::new();

    while json.has_background_work() {
        out.extend(parsed(json.background_work().unwrap()));
    }

    out
}

/// Background work, with the program status taken around each step. `before_step` sees every
/// message so far while work is still queued.
pub fn with_status(json: &mut JsonSession, mut before_step: impl FnMut(&[Value])) -> Vec<Value> {
    let mut out = Vec::new();

    loop {
        out.extend(parsed(json.program_status().unwrap()));

        if !json.has_background_work() {
            out.extend(parsed(json.program_status().unwrap()));
            return out;
        }

        before_step(&out);
        out.extend(parsed(json.background_work().unwrap()));
    }
}

/// Background work until indexing is over and nothing is queued.
pub fn indexed(json: &mut JsonSession) {
    while !json.indexing_finished() || json.has_background_work() {
        if json.has_background_work() {
            json.background_work().unwrap();
        } else {
            std::thread::yield_now();
        }
    }
}

/// [`indexed`] for a session that compiles on workers, waiting for `landed` when the work
/// waits for one. Stops as soon as indexing is over, whatever is still queued.
pub fn indexed_on_workers(json: &mut JsonSession, landed: &Receiver<()>) {
    while !json.indexing_finished() {
        if json.has_background_work() && !json.background_waits_for_workers() {
            json.background_work().unwrap();

            // A thread (the scan, a parse) may be the one the work waits for: let it run.
            std::thread::yield_now();
        } else {
            wait(landed);
            json.compiles_landed().unwrap();
        }
    }
}

/// [`with_status`] for a session that compiles on workers: takes in what landed, and waits for
/// `landed` while a worker has work in hand.
pub fn on_workers(
    json: &mut JsonSession,
    landed: &Receiver<()>,
    mut before_step: impl FnMut(&[Value]),
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();

    loop {
        out.extend(parsed(json.program_status().unwrap()));

        while landed.try_recv().is_ok() {
            out.extend(parsed(json.compiles_landed().unwrap()));
        }

        if json.background_waits_for_workers() || json.scanning() || json.parsing() {
            wait(landed);
            out.extend(parsed(json.compiles_landed().unwrap()));

            continue;
        }

        if !json.has_background_work() {
            out.extend(parsed(json.program_status().unwrap()));

            // Busy with nothing to do here: the transport waits for a worker to be done.
            let busy = out
                .iter()
                .rev()
                .find(|m| m["method"] == "jai/programs")
                .is_some_and(|m| m["params"]["checking"] == true);

            if busy && landed.recv_timeout(Duration::from_secs(20)).is_ok() {
                out.extend(parsed(json.compiles_landed().unwrap()));
                continue;
            }

            return out;
        }

        before_step(&out);
        out.extend(parsed(json.background_work().unwrap()));
    }
}

/// Takes in what the workers make until no parse or compile is on one, without doing any
/// background work.
pub fn landed(json: &mut JsonSession, landed: &Receiver<()>) -> Vec<Value> {
    let mut out: Vec<Value> = parsed(json.compiles_landed().unwrap()).collect();

    while json.parsing() || json.compiles_waiting() {
        wait(landed);
        out.extend(parsed(json.compiles_landed().unwrap()));
    }

    out
}

fn wait(landed: &Receiver<()>) {
    landed.recv().expect("a worker wakes the loop");
}

/// The work an open document leaves: its publications, then background work, then the compile
/// a request lacked.
#[track_caller]
pub fn open_documents(client: &mut impl Client) {
    loop {
        let json = client.json();
        let messages = if json.publications_pending() {
            json.flush_publications()
        } else if json.has_background_work() {
            json.background_work()
        } else if json.compile_pending() {
            json.warm_pending()
        } else {
            return;
        };

        client.receive(messages.unwrap_or_else(|error| panic!("{error}")));
    }
}

/// The idle loop of an editor's session: progress, publications, lints and program status as
/// one batch, then a step of background work.
pub fn editor_loop(client: &mut impl Client) {
    loop {
        let json = client.json();
        let working = !json.indexing_finished();
        let (_, mut out) = json.indexing_progress().unwrap();

        out.extend(json.flush_publications_unless_interrupted().unwrap());
        out.extend(json.flush_lints_unless_interrupted().unwrap());
        out.extend(json.program_status().unwrap());
        client.receive(out);

        let json = client.json();

        if json.has_background_work() {
            let out = json.background_work().unwrap();

            client.receive(out);
        } else if !working && !json.publications_pending() && !json.lints_pending() {
            return;
        }
    }
}

/// The idle loop that holds the work back while a progress token is unanswered: progress, then
/// background work or the compile a request lacked.
pub fn ranking_loop(client: &mut impl Client) {
    loop {
        let json = client.json();
        let working = !json.indexing_finished();
        let (awaiting, out) = json.indexing_progress().unwrap();

        client.receive(out);

        if awaiting {
            continue;
        }

        let json = client.json();

        if json.has_background_work() {
            let out = json.background_work().unwrap();

            client.receive(out);
        } else if json.compile_pending() {
            let out = json.warm_pending().unwrap();

            client.receive(out);
        } else if !working {
            return;
        }
    }
}

/// Indexes the workspace of a [`Session`] until nothing is pending: the number of steps taken.
pub fn index(session: &Session) -> usize {
    let mut steps = 0;

    while session.indexing_pending() {
        session.index_workspace();
        steps += 1;
    }

    steps
}
