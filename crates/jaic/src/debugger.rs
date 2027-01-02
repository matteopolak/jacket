//! The meeting point between the interpreter and a debugger attached to this `jaic`
//! (`-debug_compile_time`, docs/tools/debugging-compile-time-code.md).
//!
//! The interpreter never speaks a protocol. It owns a [`Hub`] and exchanges plain data with
//! whoever serves the other end (the `jaic-debug` crate speaks the Debug Adapter Protocol). The
//! Hub carries events out (output, stops, the end of the compile) and holds the few facts both
//! sides read without waiting for each other.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use crate::fxhash::HashMap;

/// Where a piece of output came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
    /// Said by the debugger itself, such as a log point.
    Console,
}

/// A breakpoint the client set on a line of a source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breakpoint {
    pub id: i64,
    pub line: u32,
    /// Stop only at the statement that starts at this column (from 1); `None` stops at the
    /// first statement of the line.
    pub column: Option<u32>,
    /// Stop only when this is true (`i == 3`).
    pub condition: Option<String>,
    /// Stop only on the hits this accepts, counting those where the condition held.
    pub hit_count: Option<HitCondition>,
    /// Print this instead of stopping.
    pub log_message: Option<String>,
}

/// Which hits of a breakpoint stop (`hitCondition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitCondition {
    /// `N` or `== N`
    Eq(u64),
    /// `>= N`
    AtLeast(u64),
    /// `> N`
    After(u64),
    /// `% N`: every Nth.
    Every(u64),
}

impl HitCondition {
    /// The condition a DAP `hitCondition` text means.
    ///
    /// # Errors
    /// The text is none of the accepted forms: the message for the breakpoint, which lists them.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let number = |rest: &str| rest.trim().parse::<u64>().ok();
        let read = if let Some(rest) = text.strip_prefix(">=") {
            number(rest).map(Self::AtLeast)
        } else if let Some(rest) = text.strip_prefix("==") {
            number(rest).map(Self::Eq)
        } else if let Some(rest) = text.strip_prefix('>') {
            number(rest).map(Self::After)
        } else if let Some(rest) = text.strip_prefix('%') {
            number(rest).filter(|n| *n > 0).map(Self::Every)
        } else {
            number(text).map(Self::Eq)
        };

        read.ok_or_else(|| {
            format!(
                "`{text}` is not a hit count: write `3`, `== 3`, `>= 3`, `> 3` or `% 3`, with \
                 a number above 0 after `%`"
            )
        })
    }

    /// Whether the `count`th hit stops.
    pub fn accepts(self, count: u64) -> bool {
        match self {
            Self::Eq(n) => count == n,
            Self::AtLeast(n) => count >= n,
            Self::After(n) => count > n,
            Self::Every(n) => count.is_multiple_of(n),
        }
    }
}

/// Why the program stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Breakpoint,
    Step,
    Pause,
    /// A trap (failed check, budget) with the frames still on the stack.
    Exception,
}

/// Something the interpreter side tells the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Console {
        stream: Stream,
        text: String,
    },
    /// The compile ended; `exit_code` is the process's.
    Terminated {
        exit_code: i32,
    },
    Stopped {
        thread: i64,
        reason: StopReason,
        /// For an exception, its message.
        text: Option<String>,
        /// The breakpoints that caused it.
        breakpoints: Vec<i64>,
    },
    /// A breakpoint's verification changed: its code exists now.
    BreakpointVerified {
        id: i64,
        line: u32,
        column: Option<u32>,
        path: String,
    },
    /// A breakpoint in generated text that the build no longer makes: the text at its site is
    /// different now, so it stays unverified.
    BreakpointStale {
        id: i64,
        line: u32,
        path: String,
        message: String,
    },
}

/// A thread of the compile-time program: a scheduler thread, or a fiber.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadInfo {
    pub id: i64,
    pub name: String,
}

/// One frame of a stopped call stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    /// Valid until the program resumes.
    pub id: i64,
    pub name: String,
    pub path: String,
    pub line: u32,
    pub column: u32,
    /// A frame the program did not write (`[compiler]`), shown dimmed.
    pub subtle: bool,
}

/// How a stopped program goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    Continue,
    /// Step over: the next line of this frame or a caller.
    Next(Granularity),
    /// Step in: the next line anywhere.
    In(Granularity),
    /// Step out: the next line after this frame returns.
    Out(Granularity),
}

/// The unit of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Granularity {
    /// Skip the statements that start on the line already shown.
    #[default]
    Line,
    /// Stop at every statement.
    Statement,
}

/// A scope of a frame: `Locals`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeInfo {
    pub name: String,
    pub reference: i64,
}

/// A variable, a member or an element, as shown in the Variables view.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct VariableInfo {
    pub name: String,
    pub value: String,
    pub type_name: String,
    /// Non-zero when it has children, valid until the program resumes.
    pub reference: i64,
    /// For an array or view: how many elements it has (children page by index).
    pub indexed: u64,
    /// For a struct: how many members it has.
    pub named: u64,
}

/// What the client asks of a stopped program.
pub enum Request {
    Resume(Resume),
    /// The stack of a thread (`None`: the one that stopped).
    StackTrace(Option<i64>, Sender<Vec<FrameInfo>>),
    Threads(Sender<Vec<ThreadInfo>>),
    Scopes {
        frame: i64,
        reply: Sender<Vec<ScopeInfo>>,
    },
    Variables {
        reference: i64,
        start: u64,
        count: u64,
        reply: Sender<Vec<VariableInfo>>,
    },
    /// A path expression in `frame` (`None`: the innermost).
    Evaluate {
        frame: Option<i64>,
        expression: String,
        reply: Sender<Result<VariableInfo, String>>,
    },
    /// The client left: abort the compile.
    Disconnect,
}

#[derive(Default)]
struct Gate {
    /// The client sent `configurationDone`.
    configured: bool,
    /// The client left (`disconnect`, `terminate`, or a closed connection).
    disconnected: bool,
    /// The adapter delivered `Terminated` and has nothing more to say.
    finished: bool,
}

/// The state a compile and its debugger share.
pub struct Hub {
    /// Gone once the client left, which ends the adapter's pump.
    events: Mutex<Option<Sender<Event>>>,
    receiver: Mutex<Option<Receiver<Event>>>,
    gate: Mutex<Gate>,
    changed: Condvar,
    /// Requests for a stopped program, from the adapter.
    requests: Mutex<Sender<Request>>,
    inbox: Mutex<Receiver<Request>>,
    /// The breakpoints by canonical path.
    breakpoints: Mutex<HashMap<String, Vec<Breakpoint>>>,
    /// Hits counted per breakpoint id, for hit counts.
    hits: Mutex<HashMap<i64, u64>>,
    /// Sources with no file (`#insert` text, strings a metaprogram added): label and text. A
    /// source's reference is its place here plus one.
    sources: Mutex<Vec<(String, String)>>,
    /// The stacks of interpreters waiting for another workspace's compile, outermost first.
    outer: Mutex<Vec<Vec<FrameInfo>>>,
    /// How the client spelled the address of generated text, by the address the compiler names
    /// it with (the file's canonical path): the client is answered in its own spelling.
    spellings: Mutex<HashMap<String, String>>,
    /// Bumped whenever something an interpreter should look at changed: breakpoints, a pause.
    attention: AtomicU64,
    pause: AtomicBool,
    stopped: AtomicBool,
}

impl Default for Hub {
    fn default() -> Self {
        let (tx, rx) = channel();
        let (requests, inbox) = channel();

        Self {
            events: Mutex::new(Some(tx)),
            receiver: Mutex::new(Some(rx)),
            gate: Mutex::default(),
            changed: Condvar::new(),
            requests: Mutex::new(requests),
            inbox: Mutex::new(inbox),
            breakpoints: Mutex::default(),
            hits: Mutex::default(),
            sources: Mutex::default(),
            outer: Mutex::default(),
            spellings: Mutex::default(),
            attention: AtomicU64::new(1),
            pause: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        }
    }
}

impl Hub {
    /// An interpreter is about to wait for another interpreter (a workspace it drives): its
    /// stack stays on show underneath.
    pub fn push_outer(&self, frames: Vec<FrameInfo>) {
        self.outer.lock().expect("outer lock").push(frames);
    }

    pub fn pop_outer(&self) {
        self.outer.lock().expect("outer lock").pop();
    }

    /// Stacks of the interpreters waiting, innermost first.
    pub fn outer_stacks(&self) -> Vec<Vec<FrameInfo>> {
        let outer = self.outer.lock().expect("outer lock");

        outer.iter().rev().cloned().collect()
    }

    /// Make the text of a source with no file available to the client. A label used again (two
    /// workspaces each add "added string 1") names the newest text.
    pub fn add_source(&self, label: String, text: String) {
        {
            let mut sources = self.sources.lock().expect("sources lock");

            match sources.iter_mut().find(|(l, _)| *l == label) {
                Some(known) => known.1 = text,
                None => sources.push((label.clone(), text)),
            }
        }

        self.report_stale_breakpoints(&label);
    }

    /// Breakpoints set in generated text for the site of `label` but another text stay
    /// unverified; say so, so the editor shows why.
    fn report_stale_breakpoints(&self, label: &str) {
        let Some(site) = crate::generated::parse(label) else {
            return;
        };

        let stale: Vec<(String, Breakpoint)> = self
            .breakpoints()
            .into_iter()
            .filter(|(path, _)| {
                path != label
                    && crate::generated::parse(path).is_some_and(|other| {
                        (other.file, other.line, other.character)
                            == (site.file, site.line, site.character)
                    })
            })
            .flat_map(|(path, list)| list.into_iter().map(move |bp| (path.clone(), bp)))
            .collect();

        for (path, bp) in stale {
            self.emit(Event::BreakpointStale {
                id: bp.id,
                line: bp.line,
                path,
                message: "the text generated here has changed since this breakpoint was set".into(),
            });
        }
    }

    /// Remember that the client spells the generated text `named` as `spelled`.
    pub fn remember_spelling(&self, named: &str, spelled: &str) {
        let mut spellings = self.spellings.lock().expect("spellings lock");

        if named != spelled {
            spellings.insert(named.to_string(), spelled.to_string());
        }
    }

    /// `path` as the client spells it: the address it set breakpoints in, else `path`.
    pub fn spelling_of(&self, path: &str) -> String {
        let spellings = self.spellings.lock().expect("spellings lock");

        spellings
            .get(path)
            .map_or_else(|| path.to_string(), Clone::clone)
    }

    /// The text of the source with no file named `label`.
    pub fn source_by_label(&self, label: &str) -> Option<String> {
        let sources = self.sources.lock().expect("sources lock");

        sources
            .iter()
            .find(|(l, _)| l == label)
            .map(|(_, text)| text.clone())
    }

    /// The reference of the source with no file named `label`.
    pub fn source_reference(&self, label: &str) -> Option<i64> {
        let sources = self.sources.lock().expect("sources lock");

        sources
            .iter()
            .position(|(l, _)| l == label)
            .map(|i| i as i64 + 1)
    }

    /// The label and text of source `reference`.
    pub fn source_text(&self, reference: i64) -> Option<(String, String)> {
        let sources = self.sources.lock().expect("sources lock");

        usize::try_from(reference - 1)
            .ok()
            .and_then(|i| sources.get(i).cloned())
    }

    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn gate(&self) -> std::sync::MutexGuard<'_, Gate> {
        self.gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Tell the client something. Events sent after the client left are dropped.
    pub fn emit(&self, event: Event) {
        let sender = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Some(sender) = sender.as_ref() {
            let _ = sender.send(event);
        }
    }

    /// The events, for the adapter's pump. Only the first caller gets them.
    pub fn take_events(&self) -> Option<Receiver<Event>> {
        self.receiver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// The client finished its set-up: the compile may start.
    pub fn configuration_done(&self) {
        self.gate().configured = true;
        self.changed.notify_all();
    }

    /// The client is gone.
    pub fn disconnect(&self) {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        self.gate().disconnected = true;
        self.changed.notify_all();
    }

    /// Whether the client left before or during the compile.
    pub fn is_disconnected(&self) -> bool {
        self.gate().disconnected
    }

    /// Wait for `configurationDone`. `false` when the client left first: nothing should run.
    pub fn wait_configured(&self) -> bool {
        let mut gate = self.gate();

        while !gate.configured && !gate.disconnected {
            gate = self
                .changed
                .wait(gate)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }

        gate.configured
    }

    /// The adapter has delivered `Terminated` to the client.
    pub fn mark_finished(&self) {
        self.gate().finished = true;
        self.changed.notify_all();
    }

    /// After the compile ended: wait until the adapter has told the client, or the client left, or
    /// `limit` passed.
    pub fn wait_finished(&self, limit: Duration) {
        let gate = self.gate();
        let _ = self
            .changed
            .wait_timeout_while(gate, limit, |g| !g.finished && !g.disconnected);
    }

    /// Replace the breakpoints of the source file `path` (canonical).
    pub fn set_breakpoints(&self, path: &str, breakpoints: Vec<Breakpoint>) {
        {
            let mut all = self
                .breakpoints
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);

            if breakpoints.is_empty() {
                all.remove(path);
            } else {
                all.insert(path.to_string(), breakpoints);
            }
        }

        self.attention.fetch_add(1, Ordering::Release);
    }

    /// Every breakpoint, by path.
    pub fn breakpoints(&self) -> Vec<(String, Vec<Breakpoint>)> {
        self.breakpoints
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|(path, list)| (path.clone(), list.clone()))
            .collect()
    }

    /// Count one hit of breakpoint `id`; returns how many there have been.
    pub fn hit(&self, id: i64) -> u64 {
        let mut hits = self
            .hits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = hits.entry(id).or_insert(0);

        *count += 1;
        *count
    }

    /// A number that changes whenever the breakpoints or a pause request do; an interpreter
    /// compares it with the last it saw on each statement.
    #[inline]
    pub fn attention(&self) -> u64 {
        self.attention.load(Ordering::Acquire)
    }

    /// Ask the running program to stop at its next statement.
    pub fn request_pause(&self) {
        self.pause.store(true, Ordering::Release);
        self.attention.fetch_add(1, Ordering::Release);
    }

    /// Whether a pause is still waiting for the program to reach a statement.
    pub fn pause_pending(&self) -> bool {
        self.pause.load(Ordering::Acquire) && !self.is_stopped()
    }

    /// Whether a pause was asked for; reading it clears it.
    pub fn take_pause(&self) -> bool {
        self.pause.swap(false, Ordering::AcqRel)
    }

    /// The program is stopped and serves requests.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// Interpreter side: the program stopped (or went on).
    pub fn set_stopped(&self, stopped: bool) {
        self.stopped.store(stopped, Ordering::Release);
    }

    /// Adapter side: ask the stopped program something.
    pub fn request(&self, request: Request) {
        let sender = self
            .requests
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let _ = sender.send(request);
    }

    /// Interpreter side: the next request, waiting for it. `None` when the client left.
    pub fn next_request(&self) -> Option<Request> {
        let inbox = self
            .inbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        loop {
            match inbox.recv_timeout(Duration::from_millis(100)) {
                Ok(request) => return Some(request),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !self.is_disconnected() => {}
                Err(_) => return None,
            }
        }
    }

    /// Wait until the client has left (a client reads `terminated`, then says `disconnect`), or
    /// `limit` passed.
    pub fn wait_disconnected(&self, limit: Duration) {
        let gate = self.gate();
        let _ = self
            .changed
            .wait_timeout_while(gate, limit, |g| !g.disconnected);
    }
}

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

/// Attach `hub` to this process. `false` when one was attached already.
pub fn install(hub: Arc<Hub>) -> bool {
    HUB.set(hub).is_ok()
}

/// The debugger attached to this process, if `-debug_compile_time` asked for one.
pub fn attached() -> Option<&'static Arc<Hub>> {
    HUB.get()
}

/// `message` with each `{expression}` replaced by what `value` makes of it, or by why it has no
/// value. `\{` and `\}` are braces.
pub fn interpolate(message: &str, mut value: impl FnMut(&str) -> Result<String, String>) -> String {
    let mut out = String::new();
    let mut rest = message.chars();

    while let Some(c) = rest.next() {
        match c {
            '\\' if rest.as_str().starts_with(['{', '}']) => out.extend(rest.next()),
            '{' => {
                let text = rest.as_str();
                let mut open = 1;
                let end = text.find(|c| {
                    open += i32::from(c == '{') - i32::from(c == '}');
                    open == 0
                });
                let Some(end) = end else {
                    out.push('{');
                    continue;
                };

                match value(&text[..end]) {
                    Ok(value) => out.push_str(&value),
                    Err(why) => {
                        out.push('{');
                        out.push_str(&why);
                        out.push('}');
                    }
                }

                rest = text[end + 1..].chars();
            }
            c => out.push(c),
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_message_is_text_with_expressions_in_braces() {
        let value = |text: &str| match text {
            "n" => Ok("7".to_string()),
            other => Err(format!("no `{other}`")),
        };

        for (message, said) in [
            ("at {n}, {n}", "at 7, 7"),
            ("\\{n\\} is {n}", "{n} is 7"),
            ("{m} and {", "{no `m`} and {"),
            ("a\\b", "a\\b"),
        ] {
            assert_eq!(interpolate(message, value), said, "{message}");
        }
    }

    #[test]
    fn the_compile_waits_for_configuration_and_ends_when_the_client_leaves() {
        let hub = Hub::new();
        let other = Arc::clone(&hub);
        let waiting = std::thread::spawn(move || other.wait_configured());

        hub.configuration_done();

        assert!(waiting.join().unwrap());

        let hub = Hub::new();
        let other = Arc::clone(&hub);
        let waiting = std::thread::spawn(move || other.wait_configured());

        hub.disconnect();

        assert!(!waiting.join().unwrap());
        assert!(hub.is_disconnected());
    }

    #[test]
    fn hit_conditions_read_like_the_editor_writes_them() {
        assert_eq!(HitCondition::parse("3"), Ok(HitCondition::Eq(3)));
        assert_eq!(HitCondition::parse(">= 3"), Ok(HitCondition::AtLeast(3)));
        assert_eq!(HitCondition::parse("> 3"), Ok(HitCondition::After(3)));
        assert_eq!(HitCondition::parse("% 4"), Ok(HitCondition::Every(4)));
        assert!(HitCondition::parse("% 0").is_err());
        assert!(HitCondition::parse("often").is_err());
        assert!(HitCondition::Every(4).accepts(8));
        assert!(!HitCondition::Every(4).accepts(9));
        assert!(HitCondition::After(3).accepts(4) && !HitCondition::After(3).accepts(3));
    }

    #[test]
    fn events_arrive_in_order_and_only_one_reader_gets_them() {
        let hub = Hub::new();

        hub.emit(Event::Console {
            stream: Stream::Stdout,
            text: "a".into(),
        });
        hub.emit(Event::Terminated {
            exit_code: 3,
        });

        let events = hub.take_events().unwrap();

        assert!(hub.take_events().is_none());
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [
                Event::Console {
                    stream: Stream::Stdout,
                    text: "a".into()
                },
                Event::Terminated {
                    exit_code: 3
                }
            ]
        );
    }

    #[test]
    fn waiting_for_the_end_gives_up_after_the_limit() {
        let hub = Hub::new();

        hub.wait_finished(Duration::from_millis(1));
        hub.mark_finished();
        hub.wait_finished(Duration::from_secs(60));
    }
}
