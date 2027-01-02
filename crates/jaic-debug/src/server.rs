//! The adapter: DAP requests in, [`Hub`] events out.
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use jaic::debugger::{
    Breakpoint, Event, FrameInfo, Granularity, HitCondition, Hub, Request, Resume, StopReason,
    Stream, VariableInfo,
};
use serde_json::{Value, json};

use crate::wire::{read_message, write_message};

/// Writes messages with increasing sequence numbers; shared by the request loop and the pump.
struct Out<W> {
    writer: Mutex<W>,
    seq: AtomicI64,
}

impl<W: Write> Out<W> {
    fn send(&self, mut message: Value) {
        message["seq"] = json!(self.seq.fetch_add(1, Ordering::Relaxed));

        let mut writer = self
            .writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        // A client that went away is noticed by the reader.
        let _ = write_message(&mut *writer, &message);
    }

    fn event(&self, name: &str, body: Value) {
        self.send(json!({"type": "event", "event": name, "body": body}));
    }

    fn respond(&self, request: &Value, result: Result<Value, String>) {
        let mut message = json!({
            "type": "response",
            "request_seq": request["seq"],
            "command": request["command"],
        });

        match result {
            Ok(body) => {
                message["success"] = json!(true);
                message["body"] = body;
            }
            Err(text) => {
                message["success"] = json!(false);
                message["message"] = json!(text);
            }
        }

        self.send(message);
    }
}

/// The id of the one thread the compiler reports until real ones are known.
const COMPILER_THREAD: i64 = 1;

/// Serves one client. `token`: what `launch` and `attach` must carry, for a socket other users
/// of the machine could reach; `None` for a client that started this process itself.
pub struct Server {
    hub: Arc<Hub>,
    token: Option<String>,
    /// Breakpoint ids handed out so far.
    next_breakpoint: AtomicI64,
}

/// A variable as DAP shows it.
fn variable_json(variable: &VariableInfo) -> Value {
    let mut json = json!({
        "name": variable.name,
        "value": variable.value,
        "type": variable.type_name,
        "variablesReference": variable.reference,
    });

    if variable.indexed > 0 {
        json["indexedVariables"] = json!(variable.indexed);
    }

    if variable.named > 0 {
        json["namedVariables"] = json!(variable.named);
    }

    json
}

/// A frame as DAP shows it.
fn frame_json(hub: &Hub, frame: &FrameInfo) -> Value {
    let mut json = json!({
        "id": frame.id,
        "name": frame.name,
        "line": frame.line,
        "column": frame.column.max(1),
    });

    if jaic::generated::parse(&frame.path).is_some() {
        // Generated text is named by its address, which is also the editor's document for it.
        json["source"] = json!({
            "name": jaic::generated::title(&frame.path),
            "path": hub.spelling_of(&frame.path),
            "presentationHint": "normal",
        });

        // The link back: the `#insert` that made the text.
        if let Some(site) = jaic::generated::parse(&frame.path) {
            let name = std::path::Path::new(site.file)
                .file_name()
                .map_or_else(|| site.file.into(), |n| n.to_string_lossy());

            json["source"]["origin"] = json!(format!(
                "made by the #insert at {name}:{}:{}",
                site.line + 1,
                site.character + 1
            ));
            json["source"]["adapterData"] = json!({
                "insertedAt": {
                    "path": site.file,
                    "line": site.line + 1,
                    "column": site.character + 1,
                },
            });
        }
    } else if let Some(reference) = hub.source_reference(&frame.path) {
        // Text the compiler made has no file: the client asks for it with `source`.
        json["source"] = json!({
            "name": frame.path,
            "sourceReference": reference,
            "presentationHint": "normal",
        });
    } else if !frame.path.is_empty() {
        json["source"] = json!({
            "name": std::path::Path::new(&frame.path)
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            "path": frame.path,
        });
    }

    if frame.subtle {
        json["presentationHint"] = json!("subtle");
    }

    json
}

/// The address of generated text with its file named as the compiler names it, or `None` when
/// `path` is no such address.
fn named_as_compiler(path: &str) -> Option<String> {
    let site = jaic::generated::parse(path)?;

    Some(
        jaic::generated::with_file(path, &canonical_name(site.file))
            .unwrap_or_else(|| path.to_string()),
    )
}

impl Server {
    /// Replace the breakpoints of one file; every one starts unverified until its code is built.
    fn set_breakpoints(&self, args: &Value) -> Value {
        let path = jaic::generated::decode(args["source"]["path"].as_str().unwrap_or_default());
        let path = path.as_str();
        // The compiler names files by their canonical path, and text with no file by its label.
        let path = match args["source"]["sourceReference"]
            .as_i64()
            .and_then(|r| self.hub.source_text(r))
        {
            Some((label, _)) => label,
            None => match named_as_compiler(path) {
                // Generated text keeps its address, with the file named as the compiler does.
                Some(named) => {
                    self.hub.remember_spelling(&named, path);
                    named
                }
                None => canonical_name(path),
            },
        };
        let wanted = args["breakpoints"].as_array().cloned().unwrap_or_default();
        let mut list = Vec::new();
        let mut shown = Vec::new();

        for request in &wanted {
            let id = self.next_breakpoint.fetch_add(1, Ordering::Relaxed);
            let line = request["line"].as_u64().unwrap_or(0) as u32;
            let column = request["column"]
                .as_u64()
                .filter(|&c| c > 0)
                .map(|c| c as u32);
            let text = |key: &str| {
                request[key]
                    .as_str()
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_string)
            };

            let mut made = json!({"id": id, "verified": false, "line": line, "column": column});

            // One that cannot be followed is not set: it would stop where it was told not to.
            match text("hitCondition")
                .map(|t| HitCondition::parse(&t))
                .transpose()
            {
                Ok(hit_count) => list.push(Breakpoint {
                    id,
                    line,
                    column,
                    condition: text("condition"),
                    hit_count,
                    log_message: text("logMessage"),
                }),
                Err(refused) => made["message"] = refused.into(),
            }

            shown.push(made);
        }

        self.hub.set_breakpoints(&path, list);

        json!({"breakpoints": shown})
    }

    /// The unit a step request asks for: `line` unless it says `statement` or `instruction`
    /// (the interpreter stops between statements only, so the two are one).
    fn granularity(args: &Value) -> Granularity {
        match args["granularity"].as_str() {
            Some("statement" | "instruction") => Granularity::Statement,
            _ => Granularity::Line,
        }
    }

    fn resume(&self, how: Resume) -> Result<(), String> {
        if !self.hub.is_stopped() {
            return Err("the compile is running, not stopped".into());
        }

        self.hub.request(Request::Resume(how));

        Ok(())
    }

    /// Ask the stopped program and wait for its answer.
    fn ask<T>(
        &self,
        make: impl FnOnce(std::sync::mpsc::Sender<T>) -> Request,
    ) -> Result<T, String> {
        if !self.hub.is_stopped() {
            return Err("the compile is running, not stopped".into());
        }

        let (reply, answer) = std::sync::mpsc::channel();

        self.hub.request(make(reply));

        answer
            .recv()
            .map_err(|_| "the compile ended before it answered".to_string())
    }

    fn scopes(&self, args: &Value) -> Result<Value, String> {
        let frame = args["frameId"].as_i64().unwrap_or(0);
        let scopes = self.ask(|reply| Request::Scopes {
            frame,
            reply,
        })?;

        Ok(json!({
            "scopes": scopes
                .iter()
                .map(|s| json!({
                    "name": s.name,
                    "variablesReference": s.reference,
                    "expensive": false,
                }))
                .collect::<Vec<_>>(),
        }))
    }

    fn variables(&self, args: &Value) -> Result<Value, String> {
        let reference = args["variablesReference"].as_i64().unwrap_or(0);
        let start = args["start"].as_u64().unwrap_or(0);
        let count = args["count"]
            .as_u64()
            .filter(|c| *c > 0)
            .unwrap_or(u64::MAX / 2);
        let variables = self.ask(|reply| Request::Variables {
            reference,
            start,
            count,
            reply,
        })?;

        Ok(json!({"variables": variables.iter().map(variable_json).collect::<Vec<_>>()}))
    }

    fn evaluate(&self, args: &Value) -> Result<Value, String> {
        let expression = args["expression"].as_str().unwrap_or_default().to_string();
        let frame = args["frameId"].as_i64();
        let shown = self.ask(|reply| Request::Evaluate {
            frame,
            expression,
            reply,
        })??;

        Ok(json!({
            "result": shown.value,
            "type": shown.type_name,
            "variablesReference": shown.reference,
            "indexedVariables": shown.indexed,
            "namedVariables": shown.named,
        }))
    }

    /// A pause takes effect at the next statement, so a program inside a native call (a sleep, a
    /// subprocess) does not stop until that returns. Say so rather than look stuck.
    fn explain_a_slow_pause(&self) {
        let hub = Arc::clone(&self.hub);

        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));

            if hub.pause_pending() {
                hub.emit(Event::Console {
                    stream: Stream::Console,
                    text: "waiting for native code to return before stopping\n".into(),
                });
            }
        });
    }

    /// Every thread of the compile-time program once it is stopped; before that, the compiler.
    fn threads(&self) -> Value {
        let (reply, threads) = std::sync::mpsc::channel();
        let listed = self
            .hub
            .is_stopped()
            .then(|| {
                self.hub.request(Request::Threads(reply));
                threads.recv().ok()
            })
            .flatten();

        match listed {
            Some(list) => json!({
                "threads": list
                    .iter()
                    .map(|t| json!({"id": t.id, "name": t.name}))
                    .collect::<Vec<_>>(),
            }),
            None => json!({"threads": [{"id": COMPILER_THREAD, "name": "compiler"}]}),
        }
    }

    fn source(&self, args: &Value) -> Result<Value, String> {
        let reference = args["sourceReference"]
            .as_i64()
            .or_else(|| args["source"]["sourceReference"].as_i64())
            .unwrap_or(0);
        let by_path = args["source"]["path"].as_str().and_then(|path| {
            let path = jaic::generated::decode(path);
            // The address as the editor spells it names the file as the editor does.
            let named = named_as_compiler(&path).unwrap_or_else(|| path.clone());

            self.hub.source_by_label(&named)
        });
        let text = by_path.or_else(|| self.hub.source_text(reference).map(|(_, text)| text));

        text.map(|text| json!({"content": text, "mimeType": "text/x-jai"}))
            .ok_or_else(|| "the compile has not produced this text".to_string())
    }

    fn stack_trace(&self, args: &Value) -> Result<Value, String> {
        let thread = args["threadId"].as_i64();

        if !self.hub.is_stopped() {
            return Err("the compile is running, not stopped".into());
        }

        let (reply, frames) = std::sync::mpsc::channel();

        self.hub.request(Request::StackTrace(thread, reply));

        let frames = frames
            .recv()
            .map_err(|_| "the compile ended before it answered".to_string())?;

        Ok(json!({
            "stackFrames": frames.iter().map(|f| frame_json(&self.hub, f)).collect::<Vec<_>>(),
            "totalFrames": frames.len(),
        }))
    }

    pub fn new(hub: Arc<Hub>, token: Option<String>) -> Self {
        Self {
            hub,
            token,
            next_breakpoint: AtomicI64::new(1),
        }
    }

    /// Run until the client disconnects or the stream ends.
    pub fn serve<R: BufRead, W: Write + Send + 'static>(&self, mut reader: R, writer: W) {
        let out = Arc::new(Out {
            writer: Mutex::new(writer),
            seq: AtomicI64::new(1),
        });

        if let Some(events) = self.hub.take_events() {
            let (out, hub) = (Arc::clone(&out), Arc::clone(&self.hub));

            std::thread::spawn(move || pump(&events, &out, &hub));
        }

        let mut started = self.token.is_none();

        while let Ok(Some(request)) = read_message(&mut reader) {
            if request["type"] != "request" {
                continue;
            }

            let command = request["command"].as_str().unwrap_or("").to_string();
            let args = &request["arguments"];

            if !started && command != "initialize" {
                if matches!(command.as_str(), "launch" | "attach")
                    && self.token.as_deref() == args["token"].as_str()
                {
                    started = true;
                } else {
                    out.respond(
                        &request,
                        Err(
                            "the debugger needs the one-time token from its announce line \
                             in the `token` field of `launch` or `attach`"
                                .into(),
                        ),
                    );

                    // A client without the token gets nothing more.
                    break;
                }
            }

            let result = match command.as_str() {
                "initialize" => Ok(json!({
                    "supportsConfigurationDoneRequest": true,
                    "supportsTerminateRequest": true,
                    "supportsConditionalBreakpoints": true,
                    "supportsHitConditionalBreakpoints": true,
                    "supportsLogPoints": true,
                    "supportsEvaluateForHovers": true,
                    "supportsSteppingGranularity": true,
                })),
                "launch" | "attach" => Ok(json!({})),
                "setBreakpoints" => Ok(self.set_breakpoints(args)),
                "continue" => self
                    .resume(Resume::Continue)
                    .map(|()| json!({"allThreadsContinued": true})),
                "next" => self
                    .resume(Resume::Next(Self::granularity(args)))
                    .map(|()| json!({})),
                "stepIn" => self
                    .resume(Resume::In(Self::granularity(args)))
                    .map(|()| json!({})),
                "stepOut" => self
                    .resume(Resume::Out(Self::granularity(args)))
                    .map(|()| json!({})),
                "pause" => {
                    self.hub.request_pause();
                    self.explain_a_slow_pause();
                    Ok(json!({}))
                }
                "stackTrace" => self.stack_trace(args),
                "source" => self.source(args),
                "scopes" => self.scopes(args),
                "variables" => self.variables(args),
                "evaluate" => self.evaluate(args),
                "setExceptionBreakpoints" => Ok(json!({})),
                "configurationDone" => {
                    self.hub.configuration_done();
                    Ok(json!({}))
                }
                "threads" => Ok(self.threads()),
                "disconnect" | "terminate" => {
                    out.respond(&request, Ok(json!({})));
                    self.hub.request(Request::Disconnect);
                    self.hub.disconnect();

                    return;
                }
                other => Err(format!("unsupported request `{other}`")),
            };

            out.respond(&request, result);

            if command == "initialize" {
                out.event("initialized", json!({}));
            }
        }

        self.hub.disconnect();
    }
}

/// Forward the compile's events to the client until it has ended.
fn pump<W: Write>(events: &std::sync::mpsc::Receiver<Event>, out: &Out<W>, hub: &Hub) {
    for event in events {
        match event {
            Event::Console {
                stream,
                text,
            } => out.event(
                "output",
                json!({
                    "category": match stream {
                        Stream::Stdout => "stdout",
                        Stream::Stderr => "stderr",
                        Stream::Console => "console",
                    },
                    "output": text,
                }),
            ),
            Event::Stopped {
                thread,
                reason,
                text,
                breakpoints,
            } => out.event(
                "stopped",
                json!({
                    "reason": match reason {
                        StopReason::Breakpoint => "breakpoint",
                        StopReason::Step => "step",
                        StopReason::Pause => "pause",
                        StopReason::Exception => "exception",
                    },
                    "threadId": thread,
                    "allThreadsStopped": true,
                    "hitBreakpointIds": breakpoints,
                    "text": text,
                }),
            ),
            Event::BreakpointVerified {
                id,
                line,
                column,
                path,
            } => out.event(
                "breakpoint",
                json!({
                    "reason": "changed",
                    "breakpoint": {
                        "id": id,
                        "verified": true,
                        "line": line,
                        "column": column,
                        "source": {"path": hub.spelling_of(&path)},
                    },
                }),
            ),
            Event::BreakpointStale {
                id,
                line,
                path,
                message,
            } => out.event(
                "breakpoint",
                json!({
                    "reason": "changed",
                    "breakpoint": {
                        "id": id,
                        "verified": false,
                        "line": line,
                        "message": message,
                        "source": {"path": path},
                    },
                }),
            ),
            Event::Terminated {
                exit_code,
            } => {
                out.event("exited", json!({"exitCode": exit_code}));
                out.event("terminated", json!({}));
                hub.mark_finished();

                return;
            }
        }
    }
}

/// A client's file path as the compiler names the file: canonical, with no Windows verbatim
/// prefix. A path that does not exist is kept as written.
///
/// A breakpoint's file and a loaded file compare equal only when both come from
/// `jaic::canonicalize`; `std::fs::canonicalize` spells Windows paths with `\\?\`.
fn canonical_name(path: &str) -> String {
    jaic::canonicalize(path).map_or_else(|_| path.to_string(), |p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::canonical_name;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("jaic-debug-{name}-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        jaic::canonicalize(&dir).unwrap()
    }

    #[test]
    fn a_path_is_named_as_the_compiler_names_the_file() {
        let dir = scratch("names");
        let file = dir.join("a.jai");

        std::fs::write(&file, "").unwrap();

        let spelled = dir.join(".").join("a.jai");
        let expected = jaic::canonicalize(&file)
            .unwrap()
            .to_string_lossy()
            .into_owned();

        assert_eq!(canonical_name(spelled.to_str().unwrap()), expected);
        assert_eq!(canonical_name("/no/such/file.jai"), "/no/such/file.jai");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_named_by_the_file_it_points_to() {
        let dir = scratch("link");
        let file = dir.join("a.jai");
        let link = dir.join("link.jai");

        std::fs::write(&file, "").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();

        assert_eq!(
            canonical_name(link.to_str().unwrap()),
            jaic::canonicalize(&file).unwrap().to_string_lossy()
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_verbatim_spelling_is_named_without_the_prefix() {
        let dir = scratch("verbatim");
        let file = dir.join("a.jai");

        std::fs::write(&file, "").unwrap();

        let plain = canonical_name(file.to_str().unwrap());
        let verbatim = format!(r"\\?\{plain}");

        assert!(!plain.starts_with(r"\\?\"));
        assert_eq!(canonical_name(&verbatim), plain);
    }
}
