//! A small Debug Adapter Protocol client, to drive the debug adapters in tests.
use std::io::{BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long a test waits for the debugger to say something before it fails.
const PATIENCE: Duration = Duration::from_secs(60);

/// A client over any pair of streams: a socket, or a child's pipes.
pub struct Client {
    reader: Box<dyn BufRead + Send>,
    writer: Box<dyn Write + Send>,
    seq: i64,
    /// Events that arrived while a test waited for something else, oldest first.
    pub events: Vec<Value>,
}

impl Client {
    pub fn new(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static) -> Self {
        Self {
            reader: Box::new(BufReader::new(reader)),
            writer: Box::new(writer),
            seq: 1,
            events: Vec::new(),
        }
    }

    /// Connect to `127.0.0.1:port`.
    ///
    /// # Panics
    /// When nothing listens there.
    pub fn connect(port: u16) -> Self {
        let stream = std::net::TcpStream::connect(("127.0.0.1", port))
            .unwrap_or_else(|e| panic!("cannot reach the debugger on port {port}: {e}"));
        let writer = stream.try_clone().expect("a second handle");

        Self::new(stream, writer)
    }

    fn read(&mut self) -> Option<Value> {
        let mut length = None;

        loop {
            let mut line = String::new();

            if self.reader.read_line(&mut line).ok()? == 0 {
                return None;
            }

            let line = line.trim_end();

            if line.is_empty() && length.is_some() {
                break;
            }

            if let Some(rest) = line.strip_prefix("Content-Length:") {
                length = rest.trim().parse::<usize>().ok();
            }
        }

        let mut body = vec![0; length?];

        self.reader.read_exact(&mut body).ok()?;
        serde_json::from_slice(&body).ok()
    }

    /// Send `command` and return its sequence number.
    pub fn send(&mut self, command: &str, arguments: Value) -> i64 {
        let seq = self.seq;
        let body = serde_json::to_vec(
            &json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
        )
        .expect("JSON");

        self.seq += 1;
        write!(self.writer, "Content-Length: {}\r\n\r\n", body.len()).expect("write");
        self.writer.write_all(&body).expect("write");
        self.writer.flush().expect("flush");

        seq
    }

    /// Send `command` and wait for its response, keeping the events that come first.
    ///
    /// # Panics
    /// When the stream ends or nothing arrives in time.
    pub fn request(&mut self, command: &str, arguments: Value) -> Value {
        let seq = self.send(command, arguments);

        self.response(seq)
    }

    /// Wait for the response to the request [`Client::send`] numbered `seq`, keeping the events
    /// that come first and dropping other responses.
    ///
    /// # Panics
    /// When the stream ends or nothing arrives in time.
    pub fn response(&mut self, seq: i64) -> Value {
        let started = Instant::now();

        loop {
            let message = self
                .read()
                .unwrap_or_else(|| panic!("the debugger closed the stream before answering {seq}"));

            assert!(started.elapsed() < PATIENCE, "request {seq} timed out");

            if message["type"] == "event" {
                self.events.push(message);
            } else if message["request_seq"] == seq {
                return message;
            }
        }
    }

    /// Like [`Client::request`], and the response must have succeeded; returns its body.
    pub fn ok(&mut self, command: &str, arguments: Value) -> Value {
        let response = self.request(command, arguments);

        assert_eq!(response["success"], true, "`{command}` failed: {response}");

        response["body"].clone()
    }

    /// The next event named `name`, from those already received or from the stream.
    ///
    /// # Panics
    /// When the stream ends first.
    pub fn event(&mut self, name: &str) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["event"] == name) {
            return self.events.remove(i);
        }

        loop {
            let message = self
                .read()
                .unwrap_or_else(|| panic!("the stream ended before a `{name}` event"));

            if message["type"] != "event" {
                continue;
            }

            if message["event"] == name {
                return message;
            }

            self.events.push(message);
        }
    }

    /// The event named `name` that the request [`Client::send`] numbered `seq` leads to.
    ///
    /// # Panics
    /// When the request is refused instead, or the stream ends first.
    pub fn event_of_request(&mut self, name: &str, seq: i64) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["event"] == name) {
            return self.events.remove(i);
        }

        loop {
            let message = self
                .read()
                .unwrap_or_else(|| panic!("the stream ended before a `{name}` event"));

            if message["type"] != "event" {
                assert!(
                    message["request_seq"] != seq || message["success"] == true,
                    "the request was refused: {message}"
                );
                continue;
            }

            if message["event"] == name {
                return message;
            }

            self.events.push(message);
        }
    }

    /// The next event named any of `names`; events of other names stay in `events`.
    ///
    /// # Panics
    /// When the stream ends first.
    pub fn event_of(&mut self, names: &[&str]) -> Value {
        if let Some(i) = self
            .events
            .iter()
            .position(|e| names.iter().any(|n| e["event"] == *n))
        {
            return self.events.remove(i);
        }

        loop {
            let message = self
                .read()
                .unwrap_or_else(|| panic!("the stream ended before any of {names:?}"));

            if message["type"] != "event" {
                continue;
            }

            if names.iter().any(|n| message["event"] == *n) {
                return message;
            }

            self.events.push(message);
        }
    }

    /// Every event up to and including the first named `name`.
    pub fn events_until(&mut self, name: &str) -> Vec<Value> {
        let last = self.event(name);
        let mut all = std::mem::take(&mut self.events);

        all.push(last);
        all
    }

    /// Read until the stream ends, keeping events; used after `terminated`.
    pub fn drain(&mut self) {
        while let Some(message) = self.read() {
            if message["type"] == "event" {
                self.events.push(message);
            }
        }
    }

    /// The text of every `output` event so far, per category.
    pub fn output(&self, category: &str) -> String {
        self.events
            .iter()
            .filter(|e| e["event"] == "output" && e["body"]["category"] == category)
            .filter_map(|e| e["body"]["output"].as_str())
            .collect()
    }
}
