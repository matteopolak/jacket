//! The real server as a child process, spoken to over stdio as an editor does.
//!
//! The server's requests are answered with `null`. Every failure shows what was awaited and
//! the last messages the server sent.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use jai_language_server::framing::{FrameDecoder, encode};
use serde_json::{Value, json};

/// How many of the server's last messages a failure shows, and how much of each.
const SHOWN: usize = 20;
const SHOWN_CHARS: usize = 200;

/// A running server, killed on drop.
pub struct Server {
    child: Child,
    input: Arc<Mutex<ChildStdin>>,
    received: Receiver<Value>,
    /// Read while an answer was awaited, and not looked at by a wait yet.
    unread: RefCell<VecDeque<Value>>,
    recent: RefCell<VecDeque<String>>,
    unanswered: Arc<Mutex<Vec<&'static str>>>,
    next_id: Cell<i64>,
}

impl Server {
    /// Starts `binary`, the `jailsp` under test.
    #[must_use]
    pub fn start(binary: &str) -> Server {
        Server::start_with_env(binary, &[])
    }

    /// [`Server::start`] with `env` added to the server's environment.
    #[must_use]
    pub fn start_with_env(binary: &str, env: &[(&str, &OsStr)]) -> Server {
        let mut child = Command::new(binary)
            // No lookup for a newer release, which would reach the network.
            .env("JACKET_NO_UPDATE_CHECK", "1")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let mut stdout = child.stdout.take().unwrap();
        let (sender, received) = channel();
        let unanswered = Arc::new(Mutex::new(Vec::<&str>::new()));
        let (answers, held) = (Arc::clone(&input), Arc::clone(&unanswered));

        std::thread::spawn(move || {
            let mut decoder = FrameDecoder::new(16 * 1024 * 1024);
            let mut chunk = [0u8; 8192];

            loop {
                let count = stdout.read(&mut chunk).unwrap_or(0);

                if count == 0 {
                    return;
                }

                for text in decoder.push(&chunk[..count]).unwrap() {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    let asks = message["method"]
                        .as_str()
                        .filter(|_| !message["id"].is_null());
                    let held = held.lock().unwrap_or_else(PoisonError::into_inner);

                    if asks.is_some_and(|method| !held.contains(&method)) {
                        // A server that is gone shows as the end of its output.
                        let _ = write(
                            &answers,
                            &json!({"jsonrpc": "2.0", "id": message["id"], "result": null}),
                        );
                    }

                    drop(held);

                    if sender.send(message).is_err() {
                        return;
                    }
                }
            }
        });

        Server {
            child,
            input,
            received,
            unread: RefCell::default(),
            recent: RefCell::default(),
            unanswered,
            next_id: Cell::new(0),
        }
    }

    /// Leaves the server's `method` requests without an answer from now on.
    pub fn leave_unanswered(&self, method: &'static str) {
        self.unanswered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(method);
    }

    /// Sends the notification `method`.
    pub fn notify(&self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// Sends the request `method` and returns its id without waiting.
    pub fn send_request(&self, method: &str, params: Value) -> i64 {
        let id = self.next_id.get() + 1;

        self.next_id.set(id);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// Asks `method` and returns the result, however long it takes.
    pub fn request(&self, method: &str, params: Value) -> Value {
        let id = self.send_request(method, params);

        self.answer_by(None, id, method)
            .unwrap_or_else(|| self.fail(method, "no answer"))
    }

    /// [`Server::request`], failing after `limit`.
    pub fn request_within(&self, limit: Duration, method: &str, params: Value) -> Value {
        let id = self.send_request(method, params);

        self.answer_by(Some(Instant::now() + limit), id, method)
            .unwrap_or_else(|| self.fail(method, "no answer in time"))
    }

    /// The result of request `id` if it arrives within `limit`, for a client that asks again
    /// otherwise.
    pub fn try_answer_within(&self, limit: Duration, id: i64) -> Option<Value> {
        self.answer_by(Some(Instant::now() + limit), id, "an answer")
    }

    /// Initializes the server with `params` and tells it the client is ready.
    pub fn initialize(&self, params: Value) {
        self.request("initialize", params);
        self.notify("initialized", json!({}));
    }

    /// [`Server::initialize`], failing if the server takes more than `limit` to answer.
    pub fn initialize_within(&self, limit: Duration, params: Value) {
        self.request_within(limit, "initialize", params);
        self.notify("initialized", json!({}));
    }

    /// Opens `uri` with `text`, at version 1.
    pub fn open(&self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "jai", "version": 1, "text": text}}),
        );
    }

    /// The first message `done` accepts, however long the server takes: for a test of what the
    /// server does rather than when, on a machine whose other work goes first (indexing runs
    /// at a lower priority). The messages before it are dropped.
    pub fn wait_for(&self, what: &str, done: impl FnMut(&Value) -> bool) -> Value {
        self.wait_by(None, what, done)
            .unwrap_or_else(|| self.fail(what, "nothing"))
    }

    /// [`Server::wait_for`], failing after `limit`.
    pub fn wait_within(
        &self,
        limit: Duration,
        what: &str,
        done: impl FnMut(&Value) -> bool,
    ) -> Value {
        self.wait_by(Some(Instant::now() + limit), what, done)
            .unwrap_or_else(|| self.fail(what, "nothing in time"))
    }

    /// [`Server::wait_within`] for a message that need not come: `None` after `limit`.
    pub fn try_wait_within(
        &self,
        limit: Duration,
        what: &str,
        done: impl FnMut(&Value) -> bool,
    ) -> Option<Value> {
        self.wait_by(Some(Instant::now() + limit), what, done)
    }

    /// Drops what the server sent so far, so that a later wait sees only what comes after.
    pub fn discard_received(&self) {
        self.unread.borrow_mut().clear();

        while let Ok(message) = self.received.try_recv() {
            self.note(&message);
        }
    }

    fn send(&self, message: &Value) {
        if let Err(error) = write(&self.input, message) {
            self.fail(&format!("writing {message}"), &error.to_string());
        }
    }

    /// The next message off the wire, `None` at `deadline`. The server exiting fails the test.
    fn receive(&self, deadline: Option<Instant>, what: &str) -> Option<Value> {
        let message = match deadline {
            None => self
                .received
                .recv()
                .map_err(|_| RecvTimeoutError::Disconnected),
            Some(deadline) => self
                .received
                .recv_timeout(deadline.saturating_duration_since(Instant::now())),
        };

        match message {
            Ok(message) => {
                self.note(&message);
                Some(message)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => self.fail(what, "the server exited"),
        }
    }

    fn wait_by(
        &self,
        deadline: Option<Instant>,
        what: &str,
        mut done: impl FnMut(&Value) -> bool,
    ) -> Option<Value> {
        loop {
            let unread = self.unread.borrow_mut().pop_front();
            let message = match unread {
                Some(message) => message,
                None => self.receive(deadline, what)?,
            };

            if done(&message) {
                return Some(message);
            }
        }
    }

    /// The result of request `id`; what else arrives stays unread.
    fn answer_by(&self, deadline: Option<Instant>, id: i64, what: &str) -> Option<Value> {
        let answers = |m: &Value| m["id"] == id && m.get("method").is_none();
        let at = self.unread.borrow().iter().position(answers);

        if let Some(message) = at.and_then(|at| self.unread.borrow_mut().remove(at)) {
            return Some(result(message));
        }

        loop {
            let message = self.receive(deadline, what)?;

            if answers(&message) {
                return Some(result(message));
            }

            self.unread.borrow_mut().push_back(message);
        }
    }

    fn note(&self, message: &Value) {
        let mut recent = self.recent.borrow_mut();

        if recent.len() == SHOWN {
            recent.pop_front();
        }

        recent.push_back(message.to_string().chars().take(SHOWN_CHARS).collect());
    }

    fn fail(&self, what: &str, why: &str) -> ! {
        let recent: Vec<String> = self.recent.borrow().iter().cloned().collect();

        panic!(
            "awaiting {what}: {why}; the server's last messages:\n{}",
            recent.join("\n")
        )
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The result of `answer`; an error answer fails the test.
#[must_use]
#[track_caller]
pub fn result(mut answer: Value) -> Value {
    assert!(
        answer.get("error").is_none(),
        "the server refused: {answer}"
    );
    answer["result"].take()
}

fn write(input: &Mutex<ChildStdin>, message: &Value) -> std::io::Result<()> {
    let mut input = input.lock().unwrap_or_else(PoisonError::into_inner);

    input.write_all(&encode(&message.to_string()))?;
    input.flush()
}
