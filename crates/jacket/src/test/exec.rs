//! Running a test program and reading what it reports.
//!
//! A test program started with `--run NAME...` (the Testing module's `run_tests`) writes records
//! to standard error: `\x02`, the kind, each field after `\x1f`, then `\x03`. It also writes the
//! `start` record to standard output, so the output that follows can be given to its test.
//! Everything else on either stream is the tests' own output.
//!
//! One process runs one or more tests in order. It may stop early (a crash, `exit`, or a kill
//! after a timeout); [`run`] says which tests it finished, and the caller starts another process
//! for the rest.
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A program to start.
#[derive(Clone, Debug, Default)]
pub(crate) struct Invocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// Environment variables set for it, over those it inherits.
    pub env: Vec<(String, String)>,
    /// Gives the process a pipe for standard input ([`Started::hand_over`]); else it has none.
    pub pipe_input: bool,
}

/// One failed check, as the test program reported it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failure {
    /// The test or subtest it failed in (`table/two`).
    pub test: String,
    pub file: String,
    pub line: u32,
    pub message: String,
}

/// A subtest's result.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Subtest {
    pub name: String,
    pub status: String,
    pub duration: Duration,
}

/// What one test did in a process.
#[derive(Clone, Debug, Default)]
pub(crate) struct Raw {
    pub name: String,
    /// `pass`, `fail` or `skip` from its `end` record; `None` when the process stopped first.
    pub end: Option<String>,
    pub failures: Vec<Failure>,
    pub skip_reason: Option<String>,
    pub subtests: Vec<Subtest>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub duration: Duration,
}

/// How the process ended.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ending {
    Exited(i32),
    /// Only a Unix process is ended by a signal.
    #[cfg_attr(not(unix), allow(dead_code))]
    Signal(i32),
    /// Killed after the running test passed its timeout.
    TimedOut,
    /// Could not be started.
    NotStarted(String),
}

/// A process's run: the tests it started, in order, and how it ended. The last test may have no
/// `end` record: it is the one the process stopped in.
#[derive(Debug)]
pub(crate) struct Outcome {
    pub tests: Vec<Raw>,
    pub ending: Ending,
    /// Names asked for that the program does not have.
    pub missing: Vec<String>,
    /// Output before the first test started (all of a program that writes no records).
    pub preamble_stdout: Vec<u8>,
    pub preamble: Vec<u8>,
}

/// What a running process tells the scheduler as it happens.
pub(crate) enum Live<'a> {
    Started(&'a str),
    Slow(&'a str, Duration),
    /// Output to show as it comes (`--no-capture`).
    Output(&'a [u8], bool),
}

/// Limits of one process: the running test's timeout and when it counts as slow.
pub(crate) struct Limits<'a> {
    /// Total run limit for a plain program, measured from process launch.
    pub process_timeout: Option<Duration>,
    pub timeout: &'a dyn Fn(&str) -> Option<Duration>,
    pub slow: Option<Duration>,
    pub stream: bool,
}

/// One piece of a stream: text, or a record's fields (the kind first).
#[derive(Debug, PartialEq)]
pub(crate) enum Piece {
    Text(Vec<u8>),
    Record(Vec<String>),
}

/// Splits a stream into text and records, across reads.
#[derive(Default, Debug)]
pub(crate) struct Demux {
    pending: Vec<u8>,
    in_record: bool,
}

/// A record longer than this is not one: its bytes are text.
const MAX_RECORD: usize = 1 << 20;

impl Demux {
    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut text = Vec::new();

        for &b in bytes {
            if self.in_record {
                if b == 0x03 {
                    self.in_record = false;
                    let body = String::from_utf8_lossy(&self.pending).into_owned();

                    self.pending.clear();

                    if !text.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut text)));
                    }

                    pieces.push(Piece::Record(
                        body.split('\x1f').map(String::from).collect(),
                    ));
                } else if b == 0x02 || self.pending.len() > MAX_RECORD {
                    // Not a record after all.
                    text.push(0x02);
                    text.append(&mut self.pending);
                    self.in_record = b == 0x02;

                    if b != 0x02 {
                        text.push(b);
                    }
                } else {
                    self.pending.push(b);
                }
            } else if b == 0x02 {
                self.in_record = true;
            } else {
                text.push(b);
            }
        }

        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }

        pieces
    }

    /// What is left at the end of the stream.
    pub(crate) fn finish(&mut self) -> Vec<u8> {
        if !self.in_record {
            return Vec::new();
        }

        self.in_record = false;
        let mut text = vec![0x02];

        text.append(&mut self.pending);
        text
    }
}

#[derive(Debug)]
enum Chunk {
    Out(Vec<u8>),
    Err(Vec<u8>),
    Closed,
}

fn reader(mut stream: impl Read + Send + 'static, out: bool, tx: mpsc::Sender<Chunk>) {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];

        loop {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let bytes = buffer[..n].to_vec();
                    let chunk = if out {
                        Chunk::Out(bytes)
                    } else {
                        Chunk::Err(bytes)
                    };

                    if tx.send(chunk).is_err() {
                        return;
                    }
                }
            }
        }

        let _ = tx.send(Chunk::Closed);
    });
}

/// Stops `child` and whatever it started.
pub(crate) fn kill_tree(child: &mut Child) {
    let pid = child.id();

    #[cfg(unix)]
    {
        // The child leads its own process group (see `spawn`).
        let _ = Command::new("kill")
            .args(kill_group_args(pid))
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// `kill` arguments that kill process group `pid`. The `--` matters: without it procps `kill`
/// reads `-1234` as an option, keeps only its first digit and signals pid -1, which is every
/// process the user owns.
#[cfg(unix)]
fn kill_group_args(pid: u32) -> [String; 4] {
    ["-s".into(), "KILL".into(), "--".into(), format!("-{pid}")]
}

static DECLARED_NEEDS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Sets what `JACKET_NEEDS` says in the programs the run starts: the capabilities the run has.
pub(super) fn declare_needs(needs: &[String]) {
    if let Ok(mut declared) = DECLARED_NEEDS.lock() {
        *declared = Some(needs.join(","));
    }
}

pub(super) fn spawn(invocation: &Invocation) -> std::io::Result<Child> {
    let mut command = Command::new(&invocation.program);

    if let Some(needs) = DECLARED_NEEDS
        .lock()
        .ok()
        .and_then(|declared| declared.clone())
    {
        command.env(jacket_config::env::NEEDS.name, needs);
    }

    command
        .args(&invocation.args)
        .envs(invocation.env.iter().map(|(name, value)| (name, value)))
        .current_dir(&invocation.cwd)
        .stdin(if invocation.pipe_input {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group, so a timeout kills the programs it started too.
        command.process_group(0);
    }
    // A test may crash on purpose; the OS need not write a report for it.
    jaic_toolchain::quiet_crash::quiet(&mut command);

    spawn_command(&mut command)
}

/// Starts `command`, one start at a time. The program is stopped with this one when a signal ends it.
///
/// macOS makes a pipe and then marks it close-on-exec in two calls. A program started from
/// another thread between them keeps the pipe open, and its reader waits for that program to
/// end. One start at a time leaves no such moment, so every start that pipes output goes here.
pub(crate) fn spawn_command(command: &mut Command) -> std::io::Result<Child> {
    static ONE_START: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_START
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let child = command.spawn()?;

    jaic_toolchain::stop_with_parent::track(child.id());
    Ok(child)
}

/// `output` for [`Command`] that starts the program through [`spawn_command`].
pub(crate) trait OutputOneStart {
    /// Runs the program to its end with standard output and error captured and standard input
    /// empty, like [`Command::output`].
    ///
    /// ```ignore
    /// let out = Command::new("jaic").arg("-version").output_one_start()?;
    /// ```
    fn output_one_start(&mut self) -> std::io::Result<std::process::Output>;
}

impl OutputOneStart for Command {
    fn output_one_start(&mut self) -> std::io::Result<std::process::Output> {
        self.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        spawn_command(self)?.wait_with_output()
    }
}

/// What a program run by [`run_bounded`] printed, and its exit status; `None` when it ran past
/// the limit and was killed.
#[derive(Debug)]
pub(crate) struct Bounded {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Option<std::process::ExitStatus>,
}

/// Runs `invocation` to its end, or past `limit` kills it and every process it started
/// ([`kill_tree`]), and returns what it printed. An error is a program that would not start or
/// could not be waited for.
///
/// ```ignore
/// let ran = run_bounded(&invocation, Some(Duration::from_secs(60)))?;
/// if ran.status.is_none() { /* timed out */ }
/// ```
pub(crate) fn run_bounded(
    invocation: &Invocation,
    limit: Option<Duration>,
) -> std::io::Result<Bounded> {
    let mut child = spawn(invocation)?;
    let drain = |mut stream: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stream.read_to_end(&mut bytes);

            bytes
        })
    };
    let out = drain(Box::new(child.stdout.take().expect("piped")));
    let err = drain(Box::new(child.stderr.take().expect("piped")));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }

        if limit.is_some_and(|limit| started.elapsed() > limit) {
            kill_tree(&mut child);
            child.wait()?;

            break None;
        }

        std::thread::sleep(Duration::from_millis(5));
    };

    Ok(Bounded {
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
        status,
    })
}

/// The name of the top-level test a (sub)test name belongs to.
pub(crate) fn top_name(name: &str) -> &str {
    name.split('/').next().unwrap_or(name)
}

/// A started process whose output is being read. Its first records can be taken before the rest
/// goes to [`run_child`].
#[derive(Debug)]
pub(crate) struct Started {
    child: Child,
    input: Option<ChildStdin>,
    launched: Instant,
    rx: mpsc::Receiver<Chunk>,
    open: usize,
    out: Demux,
    /// What was read while taking records, for `run_child` to see in its turn.
    backlog: Vec<Chunk>,
}

/// Starts `invocation` and begins reading its output.
pub(crate) fn start(invocation: &Invocation) -> std::io::Result<Started> {
    let launched = Instant::now();
    let mut child = spawn(invocation)?;
    let input = child.stdin.take();
    let (tx, rx) = mpsc::channel();

    reader(child.stdout.take().expect("piped"), true, tx.clone());
    reader(child.stderr.take().expect("piped"), false, tx);
    Ok(Started {
        child,
        input,
        launched,
        rx,
        open: 2,
        out: Demux::default(),
        backlog: Vec::new(),
    })
}

impl Started {
    /// Reads standard output's records until one of kind `until`, or to the end of the process's
    /// output without one. Everything else it prints is kept for `run_child`.
    pub(crate) fn records(&mut self, until: Option<&str>) -> Vec<Vec<String>> {
        let mut records = Vec::new();
        let mut done = false;

        while self.open > 0 && !done {
            match self.rx.recv() {
                Ok(Chunk::Closed) => self.open -= 1,
                Ok(chunk @ Chunk::Err(_)) => self.backlog.push(chunk),
                Ok(Chunk::Out(bytes)) => {
                    for piece in self.out.feed(&bytes) {
                        match piece {
                            Piece::Text(text) => self.backlog.push(Chunk::Out(text)),
                            // What follows the record asked for is for the run, as it was.
                            Piece::Record(fields) if done => {
                                let text = format!("\x02{}\x03", fields.join("\x1f"));

                                self.backlog.push(Chunk::Out(text.into_bytes()));
                            }
                            Piece::Record(fields) => {
                                done = until.is_some_and(|kind| fields[0] == kind);
                                records.push(fields);
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }

        records
    }

    /// What the process printed besides records, once it has ended: its errors, then the rest, then
    /// how it ended if it crashed or said nothing.
    pub(crate) fn failure(mut self) -> String {
        let status = self.child.wait();
        let mut text = Vec::new();

        for want_err in [true, false] {
            for chunk in &self.backlog {
                match chunk {
                    Chunk::Err(bytes) if want_err => text.extend_from_slice(bytes),
                    Chunk::Out(bytes) if !want_err => text.extend_from_slice(bytes),
                    _ => {}
                }
            }
        }

        let printed = String::from_utf8_lossy(&text).into_owned();

        match status {
            Ok(status) => super::jobs::with_ending(printed, &ending_of(status)),
            Err(_) => printed,
        }
    }

    /// Waits for the process to end: `Err` with what it printed besides records if it failed.
    pub(crate) fn finish(mut self) -> Result<(), String> {
        match self.child.wait() {
            Ok(status) if status.success() => Ok(()),
            _ => Err(self.failure()),
        }
    }

    /// Writes `text` to its standard input and closes it, which is what a process blocked
    /// reading its arguments waits for.
    pub(crate) fn hand_over(&mut self, text: &str) -> std::io::Result<()> {
        let mut input = self.input.take().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "no standard input to write")
        })?;
        input.write_all(text.as_bytes())
    }

    /// Stops it and what it started.
    pub(crate) fn kill(&mut self) {
        kill_tree(&mut self.child);
        let _ = self.child.wait();
    }
}

/// Runs `invocation` to its end, reading its records.
pub(crate) fn run(invocation: &Invocation, limits: &Limits, live: &mut dyn FnMut(Live)) -> Outcome {
    run_child(start(invocation), invocation, limits, live)
}

/// Reads the records of a process started for `invocation` (or that failed to start).
pub(crate) fn run_child(
    process: std::io::Result<Started>,
    invocation: &Invocation,
    limits: &Limits,
    live: &mut dyn FnMut(Live),
) -> Outcome {
    let mut outcome = Outcome {
        tests: Vec::new(),
        ending: Ending::Exited(0),
        missing: Vec::new(),
        preamble_stdout: Vec::new(),
        preamble: Vec::new(),
    };
    let Started {
        mut child,
        launched,
        rx,
        mut open,
        backlog,
        ..
    } = match process {
        Ok(process) => process,
        Err(error) => {
            outcome.ending = Ending::NotStarted(format!(
                "could not start `{}`: {error}",
                invocation.program.display()
            ));
            return outcome;
        }
    };
    let mut state = State {
        last_end: Some(Instant::now()),
        ..State::default()
    };

    for chunk in backlog {
        match chunk {
            Chunk::Out(bytes) => state.stdout(&bytes, &mut outcome, limits.stream, live),
            Chunk::Err(bytes) => state.stderr(&bytes, &mut outcome, limits.stream, live),
            Chunk::Closed => {}
        }
    }

    let process_deadline = limits.process_timeout.map(|limit| launched + limit);
    let mut timed_out = false;
    let mut status = None;

    loop {
        // Closing captured output does not mean the program has exited.
        if open == 0
            && let Some(exited) = child.try_wait().transpose()
        {
            status = Some(exited);
            break;
        }

        let wake = [
            state.deadline(&outcome, limits, process_deadline),
            state.slow_at(limits),
        ]
        .into_iter()
        .flatten()
        .min()
        .map_or(Duration::from_millis(500), |at| {
            at.saturating_duration_since(Instant::now())
        });

        if open > 0 {
            match rx.recv_timeout(wake) {
                Ok(Chunk::Closed) => open -= 1,
                Ok(Chunk::Out(bytes)) => state.stdout(&bytes, &mut outcome, limits.stream, live),
                Ok(Chunk::Err(bytes)) => state.stderr(&bytes, &mut outcome, limits.stream, live),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => open = 0,
            }
        } else {
            // There are no readers to wake us; poll exit without spinning or missing a deadline.
            std::thread::sleep(wake.min(Duration::from_millis(50)));
        }

        // The child may have exited while we waited with its streams already closed.
        let observation = after_wait(
            open,
            || child.try_wait().transpose(),
            // Asked again: what was read may have ended the test we waited for and started another.
            || {
                state
                    .deadline(&outcome, limits, process_deadline)
                    .is_some_and(|at| Instant::now() >= at)
            },
        );

        if let WaitState::Exited(exited) = observation {
            status = Some(exited);
            break;
        }

        let now = Instant::now();

        if matches!(observation, WaitState::TimedOut) {
            kill_tree(&mut child);
            timed_out = true;

            // Drain what is left; the pipes close once the processes are gone.
            while open > 0 {
                match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(Chunk::Closed) => open -= 1,
                    Ok(Chunk::Out(bytes)) => state.stdout(&bytes, &mut outcome, false, live),
                    Ok(Chunk::Err(bytes)) => state.stderr(&bytes, &mut outcome, false, live),
                    Err(_) => break,
                }
            }

            break;
        }

        if let Some((name, began)) = state.running(&outcome)
            && state.slow_at(limits).is_some_and(|at| now >= at)
        {
            state.reported_slow = true;
            live(Live::Slow(&name, now - began));
        }
    }

    let status = status.unwrap_or_else(|| child.wait());

    state.finish(&mut outcome);
    outcome.ending = if timed_out {
        Ending::TimedOut
    } else {
        match status {
            Ok(status) => ending_of(status),
            Err(error) => Ending::NotStarted(error.to_string()),
        }
    };
    let end = Instant::now();

    if let Some(last) = outcome.tests.last_mut()
        && last.end.is_none()
        && let Some(started) = state.started
    {
        last.duration = end - started;
    }

    outcome
}

impl Ending {
    /// Whether the process died of a fault: a signal, or on Windows an exception status such as
    /// `0xC0000005`.
    pub(crate) fn crashed(&self) -> bool {
        match self {
            Ending::Signal(_) => true,
            Ending::Exited(code) => cfg!(windows) && (*code as u32) >> 28 == 0xC,
            _ => false,
        }
    }
}

pub(super) fn ending_of(status: std::process::ExitStatus) -> Ending {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;

        if let Some(signal) = status.signal() {
            return Ending::Signal(signal);
        }
    }
    Ending::Exited(status.code().unwrap_or(-1))
}

/// Completion wins over expiry after a wait when every captured stream has closed.
/// Open streams still need draining, including output inherited by descendants.
fn after_wait<T>(
    open: usize,
    completed: impl FnOnce() -> Option<T>,
    expired: impl FnOnce() -> bool,
) -> WaitState<T> {
    if open == 0
        && let Some(status) = completed()
    {
        return WaitState::Exited(status);
    }

    if expired() {
        WaitState::TimedOut
    } else {
        WaitState::Waiting
    }
}

#[derive(Debug, PartialEq)]
enum WaitState<T> {
    Exited(T),
    TimedOut,
    Waiting,
}

/// Who the output belongs to while the process runs.
#[derive(Default)]
struct State {
    out: Demux,
    err: Demux,
    /// The test standard output is written for, by its marks.
    out_test: Option<usize>,
    /// The test running, by its records.
    current: Option<usize>,
    /// Since when its recorded time counts.
    started: Option<Instant>,
    /// When its start was read: its limit counts from here, not from the process's start, when the
    /// first test would pay for a compiler that still builds the program (`--interp`).
    began: Option<Instant>,
    subtest_started: Vec<(String, Instant)>,
    reported_slow: bool,
    /// When the last test ended; at first, when the process started.
    last_end: Option<Instant>,
}

impl State {
    /// The test running and when it began.
    fn running(&self, outcome: &Outcome) -> Option<(String, Instant)> {
        let test = outcome.tests.get(self.current?)?;
        Some((test.name.clone(), self.began?))
    }

    /// When the process has run too long: the running test's limit or its own.
    fn deadline(
        &self,
        outcome: &Outcome,
        limits: &Limits,
        process: Option<Instant>,
    ) -> Option<Instant> {
        let test = self
            .running(outcome)
            .and_then(|(name, began)| Some(began + (limits.timeout)(&name)?));

        test.into_iter().chain(process).min()
    }

    /// When the running test is to be reported as slow, if it has not been.
    fn slow_at(&self, limits: &Limits) -> Option<Instant> {
        let slow = limits.slow.filter(|_| !self.reported_slow)?;

        Some(self.began? + slow)
    }

    fn give(outcome: &mut Outcome, test: Option<usize>, bytes: &[u8], out: bool) {
        match test.and_then(|i| outcome.tests.get_mut(i)) {
            Some(raw) if out => raw.stdout.extend_from_slice(bytes),
            Some(raw) => raw.stderr.extend_from_slice(bytes),
            None if out => outcome.preamble_stdout.extend_from_slice(bytes),
            None => outcome.preamble.extend_from_slice(bytes),
        }
    }

    fn index_of(outcome: &Outcome, name: &str) -> Option<usize> {
        let top = top_name(name);
        outcome.tests.iter().rposition(|t| t.name == top)
    }

    fn stdout(
        &mut self,
        bytes: &[u8],
        outcome: &mut Outcome,
        stream: bool,
        live: &mut dyn FnMut(Live),
    ) {
        for piece in self.out.feed(bytes) {
            match piece {
                Piece::Text(text) => {
                    if stream {
                        live(Live::Output(&text, true));
                    }

                    Self::give(outcome, self.out_test, &text, true);
                }
                Piece::Record(fields) if fields.len() == 2 && fields[0] == "start" => {
                    self.out_test = Self::index_of(outcome, &fields[1]).or(self.out_test);
                }
                Piece::Record(_) => {}
            }
        }
    }

    fn stderr(
        &mut self,
        bytes: &[u8],
        outcome: &mut Outcome,
        stream: bool,
        live: &mut dyn FnMut(Live),
    ) {
        for piece in self.err.feed(bytes) {
            match piece {
                Piece::Text(text) => {
                    if stream {
                        live(Live::Output(&text, false));
                    }

                    Self::give(outcome, self.current, &text, false);
                }
                Piece::Record(fields) => self.record(&fields, outcome, live),
            }
        }
    }

    fn record(&mut self, fields: &[String], outcome: &mut Outcome, live: &mut dyn FnMut(Live)) {
        let field = |i: usize| fields.get(i).cloned().unwrap_or_default();
        let now = Instant::now();

        match fields[0].as_str() {
            "start" if !field(1).contains('/') => {
                outcome.tests.push(Raw {
                    name: field(1),
                    ..Raw::default()
                });
                self.current = Some(outcome.tests.len() - 1);
                // A test's recorded time runs from the end of the one before (or the process's
                // start): its records come in quick succession, often in one read.
                self.started = Some(self.last_end.unwrap_or(now));
                self.began = Some(now);
                self.reported_slow = false;

                if outcome.tests.len() == 1 {
                    outcome.tests[0].stderr = std::mem::take(&mut outcome.preamble);
                }

                live(Live::Started(&field(1)));
            }
            "start" => self.subtest_started.push((field(1), now)),
            "end" => {
                let name = field(1);
                let status = field(2);

                if name.contains('/') {
                    let started = self
                        .subtest_started
                        .iter()
                        .rposition(|(n, _)| *n == name)
                        .map(|i| self.subtest_started.remove(i).1);

                    if let Some(i) = Self::index_of(outcome, &name) {
                        outcome.tests[i].subtests.push(Subtest {
                            name,
                            status,
                            duration: started.map_or(Duration::ZERO, |s| now - s),
                        });
                    }
                } else if let Some(i) = Self::index_of(outcome, &name) {
                    outcome.tests[i].end = Some(status);

                    if let Some(started) = self.started {
                        outcome.tests[i].duration = now - started;
                    }

                    self.current = None;
                    self.started = None;
                    self.began = None;
                    self.last_end = Some(now);
                }
            }
            "fail" => {
                let name = field(1);

                if let Some(i) = Self::index_of(outcome, &name) {
                    outcome.tests[i].failures.push(Failure {
                        test: name,
                        file: field(2),
                        line: field(3).parse().unwrap_or(0),
                        message: field(4),
                    });
                }
            }
            "skip" => {
                if let Some(i) = Self::index_of(outcome, &field(1)) {
                    let reason = field(2);

                    outcome.tests[i].skip_reason = Some(reason);
                }
            }
            "missing" => outcome.missing.push(field(1)),
            _ => {}
        }
    }

    fn finish(&mut self, outcome: &mut Outcome) {
        let out = self.out.finish();

        Self::give(outcome, self.out_test, &out, true);

        // Standard output before the first mark: the first test's, when there is one.
        if let Some(first) = outcome.tests.first_mut() {
            let mut stdout = std::mem::take(&mut outcome.preamble_stdout);

            stdout.append(&mut first.stdout);
            first.stdout = stdout;
        }

        let err = self.err.finish();

        Self::give(
            outcome,
            self.current.or(outcome.tests.len().checked_sub(1)),
            &err,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_observed_after_wait_wins_over_an_expired_clock() {
        // The child exits during the final poll interval; no OS scheduling promise is needed.
        assert_eq!(after_wait(0, || Some(0), || true), WaitState::Exited(0));
        assert_eq!(after_wait(0, || None::<i32>, || true), WaitState::TimedOut);
        assert_eq!(after_wait(0, || None::<i32>, || false), WaitState::Waiting);
        assert_eq!(
            after_wait(1, || panic!("open output must drain"), || true),
            WaitState::<i32>::TimedOut
        );
    }

    #[test]
    fn records_split_across_reads() {
        let mut demux = Demux::default();
        let mut pieces = demux.feed(b"hi\x02start\x1fa");

        pieces.extend(demux.feed(b"dds\x03 there\x02x"));
        assert_eq!(
            pieces,
            [
                Piece::Text(b"hi".to_vec()),
                Piece::Record(vec!["start".into(), "adds".into()]),
                Piece::Text(b" there".to_vec()),
            ]
        );
        assert_eq!(demux.finish(), b"\x02x");
    }

    #[test]
    fn a_stray_start_byte_is_text() {
        let mut demux = Demux::default();
        let pieces = demux.feed(b"a\x02b\x02end\x1fx\x1fpass\x03");

        assert_eq!(
            pieces,
            [
                Piece::Text(b"a\x02b".to_vec()),
                Piece::Record(vec!["end".into(), "x".into(), "pass".into()]),
            ]
        );
    }
}

#[cfg(all(test, unix))]
mod process_tests {
    use super::*;

    fn script(body: &str) -> Invocation {
        Invocation {
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), body.into()],
            cwd: std::env::temp_dir(),
            ..Invocation::default()
        }
    }

    #[test]
    fn output_one_start_captures_both_streams() {
        let out = Command::new("/bin/sh")
            .args(["-c", "printf out; printf err >&2; exit 3"])
            .output_one_start()
            .unwrap();

        assert_eq!(out.stdout, b"out");
        assert_eq!(out.stderr, b"err");
        assert_eq!(out.status.code(), Some(3));
    }

    fn no_limit(_: &str) -> Option<Duration> {
        None
    }

    #[test]
    fn a_bounded_run_past_its_limit_kills_what_the_program_started() {
        let marker = std::env::temp_dir().join(format!("jacket-bounded-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        // The grandchild would write the marker after the limit, unless it is killed too.
        let body = format!(
            "(sleep 2; touch '{}') & echo started; sleep 30",
            marker.display()
        );
        let ran = run_bounded(&script(&body), Some(Duration::from_millis(300))).unwrap();

        assert!(ran.status.is_none(), "{ran:?}");
        assert_eq!(ran.stdout, b"started\n");
        std::thread::sleep(Duration::from_secs(3));
        assert!(!marker.exists(), "the grandchild outlived the timeout");
        let ran = run_bounded(&script("echo out; echo err >&2; exit 4"), None).unwrap();

        assert_eq!(ran.status.and_then(|s| s.code()), Some(4));
        assert_eq!(
            (ran.stdout, ran.stderr),
            (b"out\n".to_vec(), b"err\n".to_vec())
        );
        let missing = Invocation {
            program: PathBuf::from("/nowhere/program"),
            ..script("")
        };

        assert!(run_bounded(&missing, None).is_err());
    }

    #[test]
    fn records_become_tests() {
        let limits = Limits {
            process_timeout: None,
            timeout: &no_limit,
            slow: None,
            stream: false,
        };
        let body = r"printf '\002start\037a\003' >&2; printf '\002start\037a\003out'; printf 'err\002fail\037a\037/f.jai\0377\037bad\003\002end\037a\037fail\003' >&2; printf '\002start\037b\003' >&2; exit 3";
        let outcome = run(&script(body), &limits, &mut |_| {});

        assert_eq!(outcome.tests.len(), 2, "{outcome:?}");
        assert_eq!(outcome.tests[0].end.as_deref(), Some("fail"));
        assert_eq!(outcome.tests[0].stdout, b"out");
        assert_eq!(outcome.tests[0].stderr, b"err");
        assert_eq!(outcome.tests[0].failures[0].line, 7);
        assert_eq!(outcome.tests[1].end, None);
        assert_eq!(outcome.ending, Ending::Exited(3));
    }

    #[test]
    fn a_start_record_without_a_name_does_not_stop_jacket() {
        let limits = Limits {
            process_timeout: None,
            timeout: &no_limit,
            slow: None,
            stream: false,
        };
        let outcome = run(&script(r"printf '\002start\003' >&2"), &limits, &mut |_| {});

        assert_eq!(outcome.ending, Ending::Exited(0), "{outcome:?}");
    }

    #[test]
    fn records_taken_first_leave_the_rest_for_the_run() {
        let limits = Limits {
            process_timeout: None,
            timeout: &no_limit,
            slow: None,
            stream: false,
        };
        let body = r"printf 'noise\002manifest\037t\003\002done\003'; printf 'warn' >&2; printf '\002start\037a\003out'; printf '\002start\037a\003\002end\037a\037pass\003' >&2";
        let mut process = start(&script(body)).unwrap();
        let taken = process.records(Some("done"));

        assert_eq!(taken[0], ["manifest", "t"]);
        assert_eq!(taken.last().unwrap(), &["done"]);
        let outcome = run_child(Ok(process), &script(body), &limits, &mut |_| {});

        assert_eq!(outcome.tests.len(), 1, "{outcome:?}");
        assert_eq!(outcome.tests[0].end.as_deref(), Some("pass"));
        // What the process printed before the record is still seen, ahead of the test's own.
        assert_eq!(outcome.tests[0].stdout, b"noiseout");
        assert_eq!(outcome.tests[0].stderr, b"warn");
    }

    #[test]
    fn a_process_that_ends_without_the_record_says_what_it_printed() {
        let mut process = start(&script("echo out; echo bad >&2; exit 1")).unwrap();

        assert!(process.records(Some("done")).is_empty());
        assert_eq!(process.failure(), "bad\nout\n");
    }

    #[test]
    fn a_process_that_crashes_says_how_it_ended() {
        let mut process = start(&script("echo bad >&2; kill -SEGV $$")).unwrap();

        assert!(process.records(Some("done")).is_empty());
        assert_eq!(
            process.failure(),
            "bad\nerror: the process was killed by signal 11 (SIGSEGV)\n"
        );
    }

    #[test]
    fn a_process_that_exits_without_a_word_says_its_status() {
        let mut process = start(&script("exit 3")).unwrap();

        assert!(process.records(Some("done")).is_empty());
        assert_eq!(
            process.failure(),
            "error: the process exited with status 3\n"
        );
    }

    #[test]
    fn programs_started_at_once_do_not_hold_each_other_open() {
        // A program started while another's output pipe is being made must not inherit it:
        // the reader of the first would wait for the other to end. The sleepers outlast the test by
        // far, and the time counted starts once the program is running: waiting for the one start
        // at a time behind the other starts says nothing about an inherited pipe.
        let sleepers: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    (0..60)
                        .map(|_| spawn(&script("sleep 30")).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let readers: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    let mut slowest = Duration::ZERO;

                    for _ in 0..80 {
                        let mut child = spawn(&script("printf out")).unwrap();
                        let started = Instant::now();
                        let mut out = Vec::new();

                        child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
                        child.wait().unwrap();
                        slowest = slowest.max(started.elapsed());
                    }

                    slowest
                })
            })
            .collect();
        let slowest = readers
            .into_iter()
            .map(|reader| reader.join().unwrap())
            .max()
            .unwrap();

        for sleeper in sleepers {
            for mut child in sleeper.join().unwrap() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }

        assert!(slowest < Duration::from_millis(2000), "{slowest:?}");
    }

    #[test]
    fn the_process_group_is_named_after_the_end_of_options() {
        assert_eq!(kill_group_args(1234), ["-s", "KILL", "--", "-1234"]);
    }

    #[test]
    fn a_quick_plain_program_keeps_its_output() {
        let outcome = super::super::golden::run_plain(
            &script("printf out; printf err >&2"),
            Some(Duration::from_secs(1)),
            &mut |_| {},
        );

        assert_eq!(outcome.ending, Ending::Exited(0));
        assert_eq!(outcome.preamble_stdout, b"out");
        assert_eq!(outcome.preamble, b"err");
    }

    #[test]
    fn closing_output_does_not_disable_the_running_process_deadline() {
        let limit = |_: &str| Some(Duration::from_millis(50));

        for framed in [false, true] {
            let limits = Limits {
                process_timeout: None,
                timeout: &limit,
                slow: None,
                stream: false,
            };
            let prefix = if framed {
                r"printf '\002start\037a\003' >&2;"
            } else {
                ""
            };
            // Self-ending even if the supervisor incorrectly stops watching closed pipes.
            let invocation = script(&format!("{prefix} exec 1>&- 2>&-; sleep 1"));
            let outcome = if framed {
                run(&invocation, &limits, &mut |_| {})
            } else {
                super::super::golden::run_plain(&invocation, limit(""), &mut |_| {})
            };

            assert_eq!(outcome.ending, Ending::TimedOut, "framed={framed}");
        }
    }

    #[test]
    fn a_quick_plain_program_can_close_its_output() {
        for body in [
            "exec 1>&- 2>&-; exit 0",
            "exec 1>&- 2>&-; sleep 0.01; exit 0",
        ] {
            let outcome = super::super::golden::run_plain(&script(body), None, &mut |_| {});

            assert_eq!(outcome.ending, Ending::Exited(0), "{body}");
        }
    }

    #[test]
    fn framed_tests_keep_individual_deadlines() {
        let limit = |_: &str| Some(Duration::from_secs(2));
        let limits = Limits {
            process_timeout: None,
            timeout: &limit,
            slow: None,
            stream: false,
        };
        let outcome = run(
            &script(
                r"printf '\002start\037a\003' >&2; sleep 1.2; printf '\002end\037a\037pass\003\002start\037b\003' >&2; sleep 1.2; printf '\002end\037b\037pass\003' >&2",
            ),
            &limits,
            &mut |_| {},
        );

        assert_eq!(outcome.ending, Ending::Exited(0));
        assert_eq!(outcome.tests.len(), 2);
        assert!(
            outcome
                .tests
                .iter()
                .all(|test| test.end.as_deref() == Some("pass"))
        );
    }

    #[test]
    fn the_time_before_the_first_test_is_not_charged_to_it() {
        let limit = |_: &str| Some(Duration::from_millis(500));
        let limits = Limits {
            process_timeout: None,
            timeout: &limit,
            slow: Some(Duration::from_millis(400)),
            stream: false,
        };
        let mut slow = 0;
        // Under `--interp` the process compiles the module before it runs a test.
        let outcome = run(
            &script(
                r"sleep 1; printf '\002start\037a\003' >&2; sleep 0.1; printf '\002end\037a\037pass\003' >&2",
            ),
            &limits,
            &mut |event| slow += usize::from(matches!(event, Live::Slow(..))),
        );

        assert_eq!(outcome.ending, Ending::Exited(0), "{outcome:?}");
        assert_eq!(outcome.tests[0].end.as_deref(), Some("pass"));
        assert_eq!(slow, 0);
        // The recorded time has it: the partitions of a run weigh tests by what they cost.
        assert!(outcome.tests[0].duration >= Duration::from_secs(1));
    }

    #[test]
    fn a_test_is_not_stopped_at_the_deadline_of_the_one_before() {
        let limit = |_: &str| Some(Duration::from_secs(1));
        let limits = Limits {
            process_timeout: None,
            timeout: &limit,
            slow: None,
            stream: false,
        };
        // Jacket is held up at the start of `b` until `a`'s deadline has passed.
        let outcome = run(
            &script(
                r"printf '\002start\037a\003' >&2; sleep 0.6; printf '\002end\037a\037pass\003\002start\037b\003' >&2; sleep 0.4; printf '\002end\037b\037pass\003' >&2",
            ),
            &limits,
            &mut |event| {
                if matches!(event, Live::Started("b")) {
                    std::thread::sleep(Duration::from_millis(600));
                }
            },
        );

        assert_eq!(outcome.ending, Ending::Exited(0), "{outcome:?}");
        assert_eq!(outcome.tests[1].end.as_deref(), Some("pass"));
    }

    #[test]
    fn plain_program_timeout_does_not_wait_for_testing_records() {
        // The child ends by itself so a broken supervisor cannot hang this regression.
        let outcome = super::super::golden::run_plain(
            &script("sleep 1"),
            Some(Duration::from_millis(50)),
            &mut |_| {},
        );

        assert_eq!(outcome.ending, Ending::TimedOut);
    }

    #[test]
    fn a_timeout_kills_the_process_and_what_it_started() {
        for framed in [false, true] {
            let sleeper =
                std::env::temp_dir().join(format!("jacket-sleeper-{}", std::process::id()));
            let second = |_: &str| Some(Duration::from_millis(300));
            let limits = Limits {
                process_timeout: None,
                timeout: &second,
                slow: None,
                stream: false,
            };
            let started = Instant::now();
            let prefix = if framed {
                r"printf '\002start\037a\003' >&2;"
            } else {
                ""
            };
            let invocation = script(&format!(
                r"{prefix} sleep 30 & echo $! > {sleeper}; wait",
                sleeper = sleeper.display()
            ));
            let outcome = if framed {
                run(&invocation, &limits, &mut |_| {})
            } else {
                super::super::golden::run_plain(&invocation, second(""), &mut |_| {})
            };

            assert_eq!(outcome.ending, Ending::TimedOut);
            assert!(started.elapsed() < Duration::from_secs(10));
            // The grandchild is gone too, and this test process is still here to check.
            let pid = std::fs::read_to_string(&sleeper).unwrap();
            let _ = std::fs::remove_file(&sleeper);
            // SIGKILL lands asynchronously and a killed process stays a zombie until it is reaped,
            // so wait for it to go or to be a zombie.
            let running = || {
                let state = Command::new("ps")
                    .args(["-o", "stat=", "-p", pid.trim()])
                    .output_one_start()
                    .unwrap();
                let state = String::from_utf8_lossy(&state.stdout);

                !state.trim().is_empty() && !state.trim().starts_with('Z')
            };
            let deadline = Instant::now() + Duration::from_secs(5);

            while running() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }

            assert!(!running(), "the sleep the test started is still running");
        }
    }
}
