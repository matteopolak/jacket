//! The two streams of a session: the editor's and `lldb-dap`'s, read into one queue.
use std::collections::VecDeque;
use std::io::{self, BufReader, Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};

use jaic::debug_table::Table;
use jaic::fxhash::HashMap;
use serde_json::{Value, json};

use super::lldb_dap;
use super::session::{CHECK_STOP, Lldb, Reply, Session};
use crate::wire::{read_message, write_message};

/// A program built for a session.
pub struct Built {
    /// The path of the executable.
    pub program: String,
    /// The types of the program, to show its values with.
    pub table: Table,
    /// Arguments of the launch request to use where the editor's has none.
    pub defaults: Value,
    /// Arguments of the launch request whatever the editor's has: what the program cannot be
    /// started without.
    pub fixed: Value,
}

/// Builds the program a `launch` request is for. What the compiler said goes into the string,
/// for the debug console; the error is the message of the failed request.
pub type Build<'a> = dyn FnMut(&Value, &mut String) -> Result<Built, String> + 'a;

/// Who sent a message; `None` is the end of their stream.
enum Incoming {
    Editor(Option<Value>),
    Lldb(Option<Value>),
    /// A stream stopped making sense: why, naming whose it is.
    Garbled(String),
}

/// The streams of a session.
struct Wire {
    incoming: Receiver<Incoming>,
    /// What arrived while a response of `lldb-dap` was awaited.
    waiting: VecDeque<Incoming>,
    to_lldb: Box<dyn Write>,
    seq: i64,
}

impl Wire {
    /// Sends `lldb-dap` a request and returns its number.
    fn send(&mut self, command: &str, arguments: &Value) -> io::Result<i64> {
        self.seq += 1;
        write_message(
            &mut self.to_lldb,
            &json!({"seq": self.seq, "type": "request", "command": command, "arguments": arguments}),
        )?;

        Ok(self.seq)
    }

    /// Sends `lldb-dap` the editor's answer to its request `seq`.
    fn answer(&mut self, seq: i64, mut response: Value) -> io::Result<()> {
        self.seq += 1;
        response["seq"] = self.seq.into();
        response["request_seq"] = seq.into();
        write_message(&mut self.to_lldb, &response)
    }

    /// What has arrived and is not yet looked at.
    fn queued(&mut self) -> &mut VecDeque<Incoming> {
        while let Ok(incoming) = self.incoming.try_recv() {
            self.waiting.push_back(incoming);
        }

        &mut self.waiting
    }

    fn next(&mut self) -> Option<Incoming> {
        self.waiting
            .pop_front()
            .or_else(|| self.incoming.recv().ok())
    }
}

/// The body of a response, or its message.
fn outcome(response: &Value) -> Result<Value, String> {
    if response["success"] == true {
        return Ok(response["body"].clone());
    }

    Err(response["body"]["error"]["format"]
        .as_str()
        .or_else(|| response["message"].as_str())
        .unwrap_or("lldb-dap refused the request")
        .to_string())
}

impl Lldb for Wire {
    fn call(&mut self, command: &str, arguments: &Value) -> Result<Value, String> {
        let gone = || "lldb-dap has ended".to_string();
        let seq = self.send(command, arguments).map_err(|_| gone())?;

        loop {
            match self.incoming.recv().map_err(|_| gone())? {
                Incoming::Lldb(Some(message))
                    if message["type"] == "response" && message["request_seq"] == seq =>
                {
                    return outcome(&message);
                }
                Incoming::Lldb(None) => {
                    self.waiting.push_back(Incoming::Lldb(None));
                    return Err(gone());
                }
                other => self.waiting.push_back(other),
            }
        }
    }
}

/// The last of the program's output, which arrives in pieces of any size.
#[derive(Default)]
struct Printed(String);

impl Printed {
    /// Far more than the longest message of a check, however much came after it.
    const KEPT: usize = 16 * 1024;

    fn add(&mut self, piece: &str) {
        self.0.push_str(piece);

        if self.0.len() > Self::KEPT {
            let from = self.0.ceil_char_boundary(self.0.len() - Self::KEPT);

            self.0.drain(..from);
        }
    }

    /// `path:line: ` and what the check at that place said, once its whole line has arrived.
    fn check_message(&self, path: &str, line: u64) -> Option<String> {
        let name = Path::new(path).file_name()?.to_str()?;
        let place = format!("{name}:{line}: ");

        self.0
            .split_inclusive('\n')
            .rev()
            .filter_map(|printed| printed.strip_suffix('\n'))
            .find_map(|printed| {
                let (_, said) = printed.split_once(&place)?;

                Some(format!("{path}:{line}: {}", said.trim_end()))
            })
    }
}

struct Server<'a, W: Write> {
    session: Session<Wire>,
    editor: W,
    seq: i64,
    /// The editor's request behind each one forwarded to `lldb-dap`.
    forwarded: HashMap<i64, (i64, String)>,
    /// `lldb-dap`'s request behind each one passed on to the editor.
    asked: HashMap<i64, i64>,
    /// The editor has been told of a stop, and the program has not run since.
    stopped: bool,
    /// The end of what the program has printed: a failed check's message is among it.
    printed: Printed,
    build: &'a mut Build<'a>,
}

impl<W: Write> Server<'_, W> {
    fn send_editor(&mut self, mut message: Value) -> io::Result<()> {
        self.seq += 1;
        message["seq"] = self.seq.into();
        write_message(&mut self.editor, &message)
    }

    fn respond(
        &mut self,
        request: i64,
        command: &str,
        result: Result<Value, String>,
    ) -> io::Result<()> {
        let mut response = json!({
            "type": "response",
            "request_seq": request,
            "command": command,
            "success": result.is_ok(),
        });

        match result {
            Ok(body) => response["body"] = body,
            // Editors show `body.error.format` to the user.
            Err(message) => {
                response["body"] = json!({"error": {"id": 1, "format": message, "showUser": true}});
                response["message"] = message.into();
            }
        }

        self.send_editor(response)
    }

    /// Builds the program and names it in the `launch` arguments.
    fn build(&mut self, arguments: &mut Value) -> Result<(), String> {
        let mut console = String::new();
        let built = (self.build)(arguments, &mut console);

        if !console.is_empty() {
            let output = json!({"type": "event", "event": "output", "body": {"category": "console", "output": console}});

            self.send_editor(output).map_err(|e| e.to_string())?;
        }

        let built = built?;

        self.session.set_table(built.table);

        for (name, value) in built.defaults.as_object().into_iter().flatten() {
            if arguments[name].is_null() {
                arguments[name] = value.clone();
            }
        }

        // Said here, as each version of `lldb-dap` words it differently.
        if let Some(folder) = arguments["cwd"].as_str()
            && !Path::new(folder).is_dir()
        {
            return Err(format!("the working directory `{folder}` is not a folder"));
        }

        for (name, value) in built.fixed.as_object().into_iter().flatten() {
            arguments[name] = value.clone();
        }

        arguments["program"] = built.program.into();

        // A failed check ends the program; stop before it does.
        let stop = format!("breakpoint set --name {CHECK_STOP}");

        match arguments["preRunCommands"].as_array_mut() {
            Some(commands) => commands.push(stop.into()),
            None => arguments["preRunCommands"] = json!([stop]),
        }

        Ok(())
    }

    fn request(&mut self, message: &Value) -> io::Result<()> {
        let request = message["seq"].as_i64().unwrap_or(0);
        let command = message["command"].as_str().unwrap_or_default().to_string();
        let mut arguments = message["arguments"].clone();

        if command == "launch"
            && let Err(e) = self.build(&mut arguments)
        {
            return self.respond(request, &command, Err(e));
        }

        // An editor may leave this out, for `path`, but some versions of `lldb-dap` refuse a request without it.
        if command == "initialize" && arguments["pathFormat"].is_null() {
            arguments["pathFormat"] = "path".into();
        }

        // The editor knows a request by its own number, `lldb-dap` by the one it went under.
        if command == "cancel"
            && let Some(cancelled) = arguments["requestId"].as_i64()
        {
            let sent = self.forwarded.iter().find(|(_, held)| held.0 == cancelled);
            let Some((&sent, _)) = sent else {
                // Answered already, or answered here: nothing is left to cancel.
                return self.respond(request, &command, Ok(json!({})));
            };

            arguments["requestId"] = sent.into();
        }

        // `lldb-dap` knows the stop of a failed check as a breakpoint.
        if command == "exceptionInfo"
            && let Some(check) = self.session.failed_check()
            && arguments["threadId"].as_i64() == Some(check.thread)
        {
            let message = self
                .check_message()
                .unwrap_or_else(|| "a runtime check failed".into());
            let info = json!({"exceptionId": "runtime check", "description": message, "breakMode": "always"});

            return self.respond(request, &command, Ok(info));
        }

        match self.session.handle(&command, &arguments) {
            Reply::Here(result) => self.respond(request, &command, result),
            Reply::Forward => match self.session.lldb().send(&command, &arguments) {
                Ok(seq) => {
                    if matches!(
                        command.as_str(),
                        "continue" | "next" | "stepIn" | "stepOut" | "restartFrame"
                    ) {
                        self.stopped = false;
                    }

                    self.forwarded.insert(seq, (request, command));
                    Ok(())
                }
                Err(e) => self.respond(request, &command, Err(format!("lldb-dap has ended: {e}"))),
            },
        }
    }

    /// The message of the failed check the program is stopped in.
    fn check_message(&self) -> Option<String> {
        let (path, line) = self.session.failed_check()?.place.as_ref()?;

        self.printed.check_message(path, *line)
    }

    /// Passes a stop on to the editor, unless it is at breakpoints whose rules let the program
    /// go on. The stop of a failed check becomes an exception that carries its message.
    fn stop(&mut self, mut event: Value) -> io::Result<()> {
        let thread = event["body"]["threadId"].as_i64();

        if event["body"]["reason"] == "breakpoint"
            && let Some(thread) = thread
        {
            let ids: Vec<i64> = event["body"]["hitBreakpointIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                // `lldb`'s own breakpoints, such as those a step goes by, count below zero.
                .filter(|&id| id > 0)
                .collect();

            if self.session.ruled(&ids) {
                let hit = self.session.hit(thread, &ids);

                for line in hit.said {
                    self.send_editor(json!({"type": "event", "event": "output",
                        "body": {"category": "console", "output": line}}))?;
                }

                if !hit.stops {
                    if self.session.step_ends(thread) {
                        event["body"]["reason"] = "step".into();
                    } else if !self.go_on(thread, &mut event)? {
                        return Ok(());
                    }
                }
            } else if self.session.stopped_in_check(thread) {
                event["body"]["reason"] = "exception".into();
                event["body"]["description"] = "a runtime check failed".into();

                // The message is in the program's output either way; `exceptionInfo` has it
                // when the end of it is still on its way.
                if let Some(message) = self.check_message() {
                    event["body"]["text"] = message.into();
                }
            }
        }

        self.stopped = true;
        self.session.stopped();
        self.send_editor(event)
    }

    /// Resumes the program past the stop `event` of `thread`, which no breakpoint wants; `true`
    /// when the editor has to be told of the stop after all.
    fn go_on(&mut self, thread: i64, event: &mut Value) -> io::Result<bool> {
        // Threads that stop together are reported one by one. The program stays stopped when
        // one of them is to stop, and the last of them resumes it otherwise.
        let another = self.session.lldb().queued().iter().any(|incoming| {
            matches!(incoming, Incoming::Lldb(Some(message)) if message["event"] == "stopped")
        });

        if self.stopped || another {
            return Ok(false);
        }

        // A pause asked for meanwhile would find the program stopped, and be lost.
        let waiting = self.session.lldb().queued();
        let pause = waiting.iter().position(|incoming| {
            matches!(incoming, Incoming::Editor(Some(message)) if message["command"] == "pause")
        });

        if let Some(Incoming::Editor(Some(request))) = pause.and_then(|at| waiting.remove(at)) {
            let seq = request["seq"].as_i64().unwrap_or(0);

            self.respond(seq, "pause", Ok(json!({})))?;
            event["body"]["reason"] = "pause".into();

            return Ok(true);
        }

        self.session.resumed();

        match self
            .session
            .lldb()
            .call("continue", &json!({"threadId": thread}))
        {
            Ok(_) => Ok(false),
            // It stays stopped, so the editor is told.
            Err(_) => Ok(true),
        }
    }

    fn relay(&mut self, mut message: Value) -> io::Result<()> {
        // `lldb-dap` would restart the program it has; without the offer the editor ends the
        // session and launches again, which builds what is on disk now.
        for capabilities in ["/body", "/body/capabilities"] {
            if let Some(found) = message
                .pointer_mut(capabilities)
                .and_then(|c| c.get_mut("supportsRestartRequest"))
            {
                *found = false.into();
            }
        }

        if message["type"] != "response" {
            if message["type"] == "request"
                && let Some(seq) = message["seq"].as_i64()
            {
                // The number [`Server::send_editor`] gives it next.
                self.asked.insert(self.seq + 1, seq);
            }

            if message["event"] == "stopped" {
                return self.stop(message);
            }

            // The program's errors come as `stdout` too: it has one terminal.
            if message["event"] == "output" && message["body"]["category"] == "stdout" {
                self.printed
                    .add(message["body"]["output"].as_str().unwrap_or_default());
            }

            if message["event"] == "continued" {
                self.stopped = false;
            }

            return self.send_editor(message);
        }

        let Some((request, command)) = message["request_seq"]
            .as_i64()
            .and_then(|seq| self.forwarded.remove(&seq))
        else {
            return Ok(());
        };

        message["request_seq"] = request.into();

        // Editors show `body.error.format` to the user; an older `lldb-dap` gives only `message`.
        if message["success"] == false && !message["body"]["error"]["format"].is_string() {
            let reason = outcome(&message).expect_err("the response failed");

            message["body"] = json!({"error": {"id": 1, "format": reason, "showUser": true}});
        }

        // What `lldb-dap` can do with its own values is not on offer for the values shown here.
        if command == "initialize" && message["success"] == true {
            if message["body"]["supportsReadMemoryRequest"] != true {
                return self.respond(
                    request,
                    &command,
                    Err(format!(
                        "this lldb-dap cannot read memory\n{}",
                        lldb_dap::INSTALL
                    )),
                );
            }

            for absent in [
                "supportsCompletionsRequest",
                "supportsDataBreakpoints",
                "supportsValueFormattingOptions",
            ] {
                message["body"][absent] = false.into();
            }

            message["body"]["supportsEvaluateForHovers"] = true.into();
            message["body"]["supportsSetVariable"] = true.into();
            // Its exception filters are those of C++ and Objective-C.
            message["body"]["exceptionBreakpointFilters"] = json!([]);
        }

        self.send_editor(message)
    }

    fn serve(&mut self) -> io::Result<()> {
        let mut launched = false;
        let served = self.exchange(&mut launched);

        // `lldb-dap` is ended once this returns: a `disconnect` still with it has to be done,
        // or the program it was to end runs on.
        self.finish_disconnect();

        // An editor that is gone without a `disconnect` leaves no program behind: ending
        // `lldb-dap` alone would let it run on.
        if launched {
            // A program that has already ended, or was disconnected, leaves nothing to end.
            let _ = self
                .session
                .lldb()
                .call("disconnect", &json!({"terminateDebuggee": true}));
        }

        match served {
            // The editor closed its end while something was still on the way to it, as it may
            // right after the response to `disconnect`.
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            other => other,
        }
    }

    fn finish_disconnect(&mut self) {
        let pending = self
            .forwarded
            .iter()
            .find(|(_, held)| held.1 == "disconnect");
        let Some((&seq, _)) = pending else {
            return;
        };

        while let Some(incoming) = self.session.lldb().next() {
            match incoming {
                Incoming::Lldb(Some(message))
                    if message["type"] == "response" && message["request_seq"] == seq =>
                {
                    return;
                }
                Incoming::Lldb(None) | Incoming::Garbled(_) => return,
                _ => {}
            }
        }
    }

    /// `lldb-dap` is of no more use: every request still with it fails, the editor is told the
    /// session is over, and the reason is the session's error.
    fn lost(&mut self, reason: String) -> io::Result<()> {
        let mut pending: Vec<(i64, String)> =
            self.forwarded.drain().map(|(_, held)| held).collect();

        pending.sort_unstable();

        for (request, command) in pending {
            self.respond(request, &command, Err(reason.clone()))?;
        }

        self.send_editor(json!({"type": "event", "event": "terminated"}))?;

        Err(io::Error::other(reason))
    }

    /// Passes messages on until either stream ends.
    fn exchange(&mut self, launched: &mut bool) -> io::Result<()> {
        // Set once the editor has asked for the end, after which `lldb-dap` may leave.
        let mut ending = false;

        while let Some(incoming) = self.session.lldb().next() {
            match incoming {
                Incoming::Editor(Some(message)) if message["type"] == "request" => {
                    *launched |= message["command"] == "launch";
                    ending |= message["command"] == "disconnect";
                    // Ended by the editor: nothing is left for the end of the session to end.
                    *launched &= message["command"] != "disconnect";
                    self.request(&message)?;
                }
                Incoming::Editor(Some(message)) => {
                    if let Some(seq) = message["request_seq"]
                        .as_i64()
                        .and_then(|seq| self.asked.remove(&seq))
                    {
                        // A failed write means `lldb-dap` is gone, which its stream reports.
                        let _ = self.session.lldb().answer(seq, message);
                    }
                }
                Incoming::Lldb(Some(message)) => self.relay(message)?,
                Incoming::Lldb(None) if !ending => {
                    return self.lost("lldb-dap ended unexpectedly".to_string());
                }
                Incoming::Garbled(reason) => return self.lost(reason),
                Incoming::Editor(None) | Incoming::Lldb(None) => break,
            }
        }

        Ok(())
    }
}

fn pump(
    reader: impl Read + Send + 'static,
    to: Sender<Incoming>,
    whose: &'static str,
    from: fn(Option<Value>) -> Incoming,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(reader);

        loop {
            let (incoming, ended) = match read_message(&mut reader) {
                Ok(message) => {
                    let ended = message.is_none();

                    (from(message), ended)
                }
                Err(e) => {
                    let reason = format!("{whose} sent a message that cannot be read: {e}");

                    (Incoming::Garbled(reason), true)
                }
            };

            if to.send(incoming).is_err() || ended {
                break;
            }
        }
    });
}

/// Answers the editor's first request with a failure that says `message`: an adapter that cannot
/// run says why where the editor shows it, instead of ending with nothing on its stream.
///
/// # Errors
/// The editor's stream cannot be read or written.
pub fn refuse(input: impl Read, mut output: impl Write, message: &str) -> io::Result<()> {
    let Some(request) = read_message(&mut BufReader::new(input))? else {
        return Ok(());
    };

    write_message(
        &mut output,
        &json!({
            "seq": 1,
            "type": "response",
            "request_seq": request["seq"],
            "command": request["command"],
            "success": false,
            "message": message,
            "body": {"error": {"id": 1, "format": message, "showUser": true}},
        }),
    )
}

/// Serves one session between an editor (`input`, `output`) and a started `lldb-dap`
/// (`from_lldb`, `to_lldb`) until either stream ends. `build` is asked for the program when the
/// editor launches, with the arguments of its request.
///
/// # Errors
/// The editor's stream cannot be written.
pub fn serve(
    input: impl Read + Send + 'static,
    output: impl Write,
    from_lldb: impl Read + Send + 'static,
    to_lldb: impl Write + 'static,
    build: &mut Build<'_>,
) -> io::Result<()> {
    let (sender, incoming) = mpsc::channel();

    pump(input, sender.clone(), "the editor", Incoming::Editor);
    pump(from_lldb, sender, "lldb-dap", Incoming::Lldb);

    let wire = Wire {
        incoming,
        waiting: VecDeque::new(),
        to_lldb: Box::new(to_lldb),
        seq: 0,
    };

    Server {
        session: Session::new(wire, Table::default()),
        editor: output,
        seq: 0,
        forwarded: HashMap::default(),
        asked: HashMap::default(),
        stopped: false,
        printed: Printed::default(),
        build,
    }
    .serve()
}

#[cfg(test)]
mod tests {
    use std::io::{PipeReader, PipeWriter};

    use super::*;

    /// An `lldb-dap` that answers `initialize`, holds the answer to `launch` until
    /// `configurationDone` as the real one may, and then reports a stop.
    fn script(requests: PipeReader, mut out: PipeWriter) {
        let mut requests = BufReader::new(requests);
        let mut launch = 0;

        while let Some(request) = read_message(&mut requests).ok().flatten() {
            let mut answer = |seq: i64, body: Value| {
                write_message(
                    &mut out,
                    &json!({"type": "response", "request_seq": seq, "success": true, "body": body}),
                )
                .unwrap();
            };
            let seq = request["seq"].as_i64().unwrap();

            match request["command"].as_str().unwrap() {
                "initialize" => {
                    assert_eq!(request["arguments"]["pathFormat"], "path");
                    answer(
                        seq,
                        json!({"supportsReadMemoryRequest": true, "supportsSetVariable": true}),
                    );
                }
                "launch" => {
                    assert_eq!(request["arguments"]["program"], "/built/program");
                    // A default fills what the editor left out and nothing else.
                    assert_eq!(request["arguments"]["args"], json!(["a"]));
                    assert_eq!(request["arguments"]["release"], true);
                    launch = seq;
                }
                "disconnect" => {
                    assert_eq!(request["arguments"]["terminateDebuggee"], true);
                    answer(seq, json!({}));

                    break;
                }
                "configurationDone" => {
                    answer(seq, json!({}));
                    answer(launch, json!({}));
                    write_message(
                        &mut out,
                        &json!({"type": "event", "event": "stopped", "body": {"threadId": 1}}),
                    )
                    .unwrap();
                }
                other => panic!("unexpected {other}"),
            }
        }
    }

    #[test]
    fn an_adapter_that_cannot_run_says_why_in_its_first_response() {
        let mut request = Vec::new();

        write_message(
            &mut request,
            &json!({"seq": 7, "type": "request", "command": "initialize"}),
        )
        .unwrap();

        let mut output = Vec::new();

        refuse(&request[..], &mut output, "install lldb").unwrap();

        let response = read_message(&mut BufReader::new(&output[..]))
            .unwrap()
            .unwrap();

        assert_eq!(response["request_seq"], 7);
        assert_eq!(response["success"], false);
        assert_eq!(response["body"]["error"]["format"], "install lldb");
    }

    #[test]
    fn requests_are_relayed_under_the_editors_numbers_and_launch_builds_first() {
        let (input, mut editor) = std::io::pipe().unwrap();
        let (mut from_server, output) = std::io::pipe().unwrap();
        let (to_lldb_reader, to_lldb) = std::io::pipe().unwrap();
        let (from_lldb, from_lldb_writer) = std::io::pipe().unwrap();
        let lldb = std::thread::spawn(move || script(to_lldb_reader, from_lldb_writer));
        let server = std::thread::spawn(move || {
            let mut build = |arguments: &Value, console: &mut String| {
                assert_eq!(arguments["release"], true);
                console.push_str("built\n");

                Ok(Built {
                    program: "/built/program".into(),
                    table: Table::default(),
                    defaults: json!({"args": ["a"], "release": false}),
                    fixed: Value::Null,
                })
            };

            serve(input, output, from_lldb, to_lldb, &mut build).unwrap();
        });
        let mut from_server = BufReader::new(&mut from_server);
        let mut request = |seq: i64, command: &str, arguments: Value| {
            write_message(
                &mut editor,
                &json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
            )
            .unwrap();
        };
        let mut next = || read_message(&mut from_server).unwrap().unwrap();

        request(10, "initialize", json!({}));

        let initialized = next();

        assert_eq!(initialized["request_seq"], 10);
        assert_eq!(initialized["body"]["supportsSetVariable"], true);

        request(11, "launch", json!({"release": true}));
        request(12, "configurationDone", json!({}));

        let output = next();

        assert_eq!(output["body"]["output"], "built\n");

        assert_eq!(next()["request_seq"], 12);
        assert_eq!(next()["request_seq"], 11);
        assert_eq!(next()["event"], "stopped");

        // A reference nothing gave out is refused here, without asking lldb-dap.
        request(13, "variables", json!({"variablesReference": 9}));

        let refused = next();

        assert_eq!(refused["success"], false);
        assert!(
            refused["body"]["error"]["format"]
                .as_str()
                .unwrap()
                .contains("is gone"),
            "{refused}"
        );

        drop(editor);
        server.join().unwrap();
        lldb.join().unwrap();
    }

    /// A session over an `lldb-dap` that the test plays: what the editor sends goes in, and
    /// both what the editor reads and what `lldb-dap` is asked come out.
    struct Played {
        editor: Option<PipeWriter>,
        from_server: BufReader<PipeReader>,
        asked: BufReader<PipeReader>,
        lldb: Option<PipeWriter>,
        server: std::thread::JoinHandle<io::Result<()>>,
    }

    impl Played {
        fn new() -> Self {
            let (input, editor) = std::io::pipe().unwrap();
            let (from_server, output) = std::io::pipe().unwrap();
            let (asked, to_lldb) = std::io::pipe().unwrap();
            let (from_lldb, lldb) = std::io::pipe().unwrap();
            let server = std::thread::spawn(move || {
                let mut build = |_: &Value, _: &mut String| Err("no build".to_string());

                serve(input, output, from_lldb, to_lldb, &mut build)
            });

            Self {
                editor: Some(editor),
                from_server: BufReader::new(from_server),
                asked: BufReader::new(asked),
                lldb: Some(lldb),
                server,
            }
        }

        fn editor(&mut self, message: Value) {
            write_message(self.editor.as_mut().unwrap(), &message).unwrap();
        }

        fn request(&mut self, seq: i64, command: &str, arguments: Value) {
            self.editor(
                json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
            );
        }

        /// The next message for the editor.
        fn told(&mut self) -> Value {
            read_message(&mut self.from_server).unwrap().unwrap()
        }

        /// The next message for `lldb-dap`.
        fn asked(&mut self) -> Value {
            read_message(&mut self.asked).unwrap().unwrap()
        }

        fn lldb(&mut self, message: Value) {
            write_message(self.lldb.as_mut().unwrap(), &message).unwrap();
        }
    }

    #[test]
    fn the_editors_answer_to_a_request_of_lldbs_reaches_it() {
        let mut played = Played::new();

        played.lldb(json!({"seq": 40, "type": "request", "command": "runInTerminal"}));

        let request = played.told();

        played.editor(
            json!({"seq": 1, "type": "response", "request_seq": request["seq"],
            "command": "runInTerminal", "success": true, "body": {"processId": 5}}),
        );

        let answer = played.asked();

        assert_eq!(answer["request_seq"], 40);
        assert_eq!(answer["body"]["processId"], 5);
    }

    /// A failed check's message is taken from the program's output, which may arrive in any
    /// pieces, and after the stop.
    #[test]
    fn a_failed_check_is_told_with_its_message_however_the_output_arrives() {
        for after_the_stop in [false, true] {
            let mut played = Played::new();
            let output = |played: &mut Played, text: &str| {
                played.lldb(json!({"type": "event", "event": "output",
                    "body": {"category": "stdout", "output": text}}));
                played.told();
            };

            output(&mut played, "abc\n/x/main.jai:5: err");

            if !after_the_stop {
                output(&mut played, "or: boom\r\n");
            }

            played.lldb(json!({"type": "event", "event": "stopped",
                "body": {"reason": "breakpoint", "threadId": 1}}));

            for frame in [
                json!({"id": 1, "name": "__jaic_check_stop"}),
                json!({"id": 3, "name": "fail", "line": 5, "source": {"path": "/main.jai"}}),
            ] {
                let request = played.asked();

                assert_eq!(request["command"], "stackTrace", "{request}");
                played.lldb(json!({"type": "response", "request_seq": request["seq"],
                    "success": true, "body": {"stackFrames": [frame]}}));
            }

            let stop = played.told();

            assert_eq!(stop["body"]["reason"], "exception", "{stop}");

            if after_the_stop {
                assert!(stop["body"]["text"].is_null(), "{stop}");
                output(&mut played, "or: boom\r\n");
            } else {
                assert_eq!(stop["body"]["text"], "/main.jai:5: error: boom", "{stop}");
            }

            played.editor(
                json!({"seq": 9, "type": "request", "command": "exceptionInfo",
                "arguments": {"threadId": 1}}),
            );

            let info = played.told();

            assert_eq!(
                info["body"]["description"], "/main.jai:5: error: boom",
                "{info}"
            );
        }
    }

    #[test]
    fn a_cancel_names_the_request_as_lldb_knows_it() {
        let mut played = Played::new();

        played.request(30, "pause", json!({}));
        let pause = played.asked();

        played.request(31, "cancel", json!({"requestId": 30}));
        assert_eq!(played.asked()["arguments"]["requestId"], pause["seq"]);
    }

    #[test]
    fn an_lldb_dap_that_ends_is_reported() {
        let mut played = Played::new();

        played.request(1, "initialize", json!({}));
        played.asked();
        played.lldb = None;

        let response = played.told();

        assert_eq!(response["request_seq"], 1);
        assert_eq!(response["success"], false);
        assert!(
            response["message"].as_str().unwrap().contains("lldb-dap"),
            "{response}"
        );
        assert_eq!(played.told()["event"], "terminated");
        assert!(played.server.join().unwrap().is_err());
    }

    #[test]
    fn a_message_that_is_no_message_fails_the_session() {
        let mut played = Played::new();

        std::io::Write::write_all(
            played.editor.as_mut().unwrap(),
            b"Content-Length: 3\r\n\r\n{{{",
        )
        .unwrap();
        assert!(played.server.join().unwrap().is_err());
    }

    #[test]
    fn an_editor_that_goes_right_after_a_disconnect_still_has_the_program_ended() {
        let mut played = Played::new();

        played.request(1, "disconnect", json!({"terminateDebuggee": true}));

        let disconnect = played.asked();

        played.editor = None;
        std::thread::sleep(std::time::Duration::from_millis(100));
        // Still waiting for `lldb-dap`, which jacket ends once the session is over.
        assert!(!played.server.is_finished());
        played.lldb(json!({"type": "response", "request_seq": disconnect["seq"], "success": true}));
        played.server.join().unwrap().unwrap();
    }
}
