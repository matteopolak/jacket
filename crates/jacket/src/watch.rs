//! `jacket watch`: builds, then builds again whenever a `.jai` file changes.
//!
//! With `--debug-meta` the command also holds one debugger session across the builds
//! (docs/tools/debugging-compile-time-code.md). The client talks to this process; each build is
//! a `jaic` started with `-debug_compile_time=stdio`, and this process is the client of that
//! one. It keeps what the client set up (`initialize`, `launch`, the breakpoints of each source)
//! and says it again to the next build, so the editor sees one session whose breakpoints stay.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use jaic_cli_args::arguments::Compiler;
use serde_json::{Value, json};

use crate::compile::{self, Context};
use crate::test::discover::import_folders;
use crate::test::watch::{Stamps, canonical, scan, wait_for_change};

/// Sequence numbers this process gives its own requests to a build start here, far from the
/// client's, so a response is known as ours.
const OWN_SEQ: i64 = 1 << 40;

/// How long a build gets to end after the client has gone before it is killed.
const GRACE: Duration = Duration::from_secs(2);

pub(crate) fn run(args: &[OsString], ctx: &Context) -> ExitCode {
    let debug = match debug_mode(args) {
        Ok(debug) => debug,
        Err(error) => return crate::commands::fail(error),
    };
    let root = ctx.loaded.map_or_else(
        || ctx.cwd.to_path_buf(),
        |loaded| loaded.dir().to_path_buf(),
    );
    let (tx, rx) = channel();

    if debug {
        let tx = tx.clone();

        std::thread::spawn(move || read_client(&tx));
    }

    let mut proxy = Proxy::new(tx, rx, debug);
    let mut watching = false;

    // Set by a command line that only asks about the compiler, which builds nothing to watch.
    let mut answered = false;

    loop {
        let code = crate::build_with(false, args, ctx, &mut |jaic, argv, env, _| {
            answered = Compiler::read(argv).asks_about_compiler();

            // Before the build reads them, so an edit while it runs is seen.
            if !watching {
                watching = true;
                watch(watched_folders(&root, argv, ctx), &proxy.tx);
            }

            proxy.build(jaic, argv, env)
        });

        if answered {
            return code;
        }

        // A build that never started the compiler still has the project to watch.
        if !watching {
            watching = true;
            watch(watched_folders(&root, &[], ctx), &proxy.tx);
        }

        if proxy.client_gone {
            return code;
        }

        // An interrupt ends this process from another thread; say nothing while it does.
        while jaic_toolchain::stop_with_parent::stopping() {
            std::thread::park();
        }

        if !debug {
            let result = if code == ExitCode::SUCCESS {
                "built"
            } else {
                "the build failed"
            };

            eprintln!("jacket: {result}; waiting for a .jai file to change");
        }

        proxy.wait_for_change();

        if proxy.client_gone {
            return ExitCode::SUCCESS;
        }
    }
}

/// Whether `--debug-meta` is given; only the session on this process's own streams is held.
fn debug_mode(args: &[OsString]) -> Result<bool, String> {
    let mut found = false;

    for arg in compile::debug_meta(args) {
        let Some(value) = arg
            .to_str()
            .and_then(|a| a.strip_prefix("-debug_compile_time"))
        else {
            continue;
        };

        if !value.is_empty() && value != "=stdio" {
            return Err(
                "`jacket watch --debug-meta` serves the client on its own standard input and \
                 output; leave out the port (`--debug-meta` or `--debug-meta=stdio`)"
                    .into(),
            );
        }

        found = true;
    }

    Ok(found)
}

enum Msg {
    Client(Value),
    ClientGone,
    Child(u64, Value),
    ChildGone(u64),
    Changed,
}

/// What a build with `argv` reads: the project (`root`), its `-import_dir` folders, and the folder
/// of the file it compiles when that is outside the project.
fn watched_folders(root: &Path, argv: &[OsString], ctx: &Context) -> BTreeSet<PathBuf> {
    let flags: Vec<String> = argv
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let root = canonical(root);
    let input = compile::named_input(argv)
        .and_then(|input| ctx.cwd.join(input).parent().map(canonical))
        .filter(|folder| !folder.starts_with(&root));

    import_folders(&flags)
        .into_iter()
        .chain(input)
        .chain(std::iter::once(root))
        .collect()
}

/// Looks at `folders` for changed `.jai` files and says so on `tx`, until the process ends.
fn watch(folders: BTreeSet<PathBuf>, tx: &Sender<Msg>) {
    let mut stamps: Stamps = scan(&folders);
    let tx = tx.clone();

    std::thread::spawn(move || {
        loop {
            wait_for_change(&folders, &mut stamps);

            if tx.send(Msg::Changed).is_err() {
                return;
            }
        }
    });
}

/// The client's messages from standard input.
fn read_client(tx: &Sender<Msg>) {
    let mut input = io::stdin().lock();

    while let Ok(Some(message)) = jaic_debug::read_message(&mut input) {
        if tx.send(Msg::Client(message)).is_err() {
            return;
        }
    }

    let _ = tx.send(Msg::ClientGone);
}

/// What the client has told the debugger so far, to say again to the next build.
#[derive(Default)]
struct Setup {
    initialize: Option<Value>,
    launch: Option<Value>,
    exceptions: Option<Value>,
    /// The latest `setBreakpoints` request of each source.
    breakpoints: BTreeMap<String, Value>,
    configured: bool,
}

struct Proxy {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    debug: bool,
    /// Which build the messages of a child belong to.
    generation: u64,
    setup: Setup,
    /// The sequence number of the next message to the client.
    seq: i64,
    own: i64,
    /// Breakpoint ids as the client knows them, per source, in request order.
    client_ids: BTreeMap<String, Vec<i64>>,
    /// The current build's breakpoint ids, as the client knows them.
    ids: BTreeMap<i64, i64>,
    next_id: i64,
    /// Requests of the client whose response carries breakpoint ids: sequence number to source.
    forwarded: BTreeMap<i64, String>,
    /// Requests made here: the response is ours, and for `setBreakpoints` says which source.
    own_requests: BTreeMap<i64, Option<String>>,
    /// A file changed while a build was running.
    dirty: bool,
    pub(crate) client_gone: bool,
    /// The current build's exit code, from its `exited` event.
    exit_code: Option<i64>,
    /// The current build has said it is over.
    ended: bool,
}

impl Proxy {
    fn new(tx: Sender<Msg>, rx: Receiver<Msg>, debug: bool) -> Self {
        Self {
            tx,
            rx,
            debug,
            generation: 0,
            setup: Setup::default(),
            seq: 1,
            own: OWN_SEQ,
            client_ids: BTreeMap::new(),
            ids: BTreeMap::new(),
            next_id: 1,
            forwarded: BTreeMap::new(),
            own_requests: BTreeMap::new(),
            dirty: false,
            client_gone: false,
            exit_code: None,
            ended: false,
        }
    }

    /// Runs one build to its end: `jaic` itself, or with a session `jaic` held on pipes.
    fn build(&mut self, jaic: &Path, argv: &[OsString], env: &[(&str, OsString)]) -> ExitCode {
        self.dirty = false;

        if !self.debug {
            return match crate::tools::status(jaic.as_os_str(), argv, env) {
                Ok(0) => ExitCode::SUCCESS,
                Ok(code) => ExitCode::from(code),
                Err(error) => {
                    crate::status::error(crate::tools::not_started(jaic, &error));
                    ExitCode::from(127)
                }
            };
        }

        let argv: Vec<OsString> = argv
            .iter()
            .map(|arg| match arg.to_str() {
                Some(text) if text.starts_with("-debug_compile_time") => {
                    OsString::from("-debug_compile_time=stdio")
                }
                _ => arg.clone(),
            })
            .collect();
        let mut child = match Command::new(jaic)
            .args(&argv)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                crate::status::error(crate::tools::not_started(jaic, &error));
                return ExitCode::from(127);
            }
        };
        let mut to_child = Some(child.stdin.take().expect("piped"));
        let on_child_message = child.stdout.take().expect("piped");

        self.generation += 1;
        self.ids.clear();
        self.exit_code = None;
        self.ended = false;

        let generation = self.generation;
        let tx = self.tx.clone();

        std::thread::spawn(move || {
            let mut reader = BufReader::new(on_child_message);

            while let Ok(Some(message)) = jaic_debug::read_message(&mut reader) {
                if tx.send(Msg::Child(generation, message)).is_err() {
                    return;
                }
            }

            let _ = tx.send(Msg::ChildGone(generation));
        });

        if generation > 1
            && let Some(to_child) = to_child.as_mut()
        {
            self.replay(to_child);
        }

        self.serve(&mut child, &mut to_child, generation);

        let status = child.wait();

        self.finished(&status);
        ExitCode::from(
            status
                .ok()
                .and_then(|s| s.code())
                .map_or(255, |c| u8::try_from(c).unwrap_or(255)),
        )
    }

    /// Passes messages between the client and the build until the build's streams end.
    fn serve(&mut self, child: &mut Child, to_child: &mut Option<ChildStdin>, generation: u64) {
        loop {
            let Ok(message) = self.rx.recv() else {
                return;
            };

            match message {
                Msg::Client(request) => match to_child.as_mut() {
                    Some(stream) => self.send_child(request, stream),
                    None => self.answer(&request),
                },
                Msg::ClientGone => {
                    self.client_gone = true;
                    self.stop(child, generation);

                    return;
                }
                Msg::Child(g, message) if g == generation => {
                    self.on_child_message(message);

                    // A build that has ended waits for its client to disconnect; this one
                    // does not need to.
                    if self.ended {
                        to_child.take();
                    }
                }
                Msg::ChildGone(g) if g == generation => return,
                Msg::Changed => self.dirty = true,
                Msg::Child(..) | Msg::ChildGone(_) => {}
            }

            // A client that asked to disconnect gets the build's answer, then it ends.
            if self.client_gone {
                self.stop(child, generation);
                return;
            }
        }
    }

    /// Gives the build a moment to end by itself, then ends it.
    fn stop(&mut self, child: &mut Child, generation: u64) {
        let deadline = std::time::Instant::now() + GRACE;

        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.rx.recv_timeout(left) {
                Ok(Msg::Child(g, message)) if g == generation => self.on_child_message(message),
                Ok(Msg::ChildGone(g)) if g == generation => return,
                _ => {}
            }
        }

        let _ = child.kill();
    }

    /// The client's request to the build, remembered for the next one.
    fn send_child(&mut self, mut request: Value, to_child: &mut ChildStdin) {
        let command = request["command"].as_str().unwrap_or("").to_string();

        match command.as_str() {
            "initialize" => self.setup.initialize = Some(request.clone()),
            "launch" | "attach" => self.setup.launch = Some(request.clone()),
            "setExceptionBreakpoints" => self.setup.exceptions = Some(request.clone()),
            "configurationDone" => self.setup.configured = true,
            "setBreakpoints" => {
                let key = source_key(&request["arguments"]["source"]);

                self.setup.breakpoints.insert(key.clone(), request.clone());

                if let Some(seq) = request["seq"].as_i64() {
                    self.forwarded.insert(seq, key);
                }
            }
            "disconnect" | "terminate" => self.client_gone = true,
            _ => {}
        }

        request["type"] = json!("request");
        let _ = jaic_debug::write_message(to_child, &request);
    }

    /// The setup again, to a build that has just started.
    fn replay(&mut self, to_child: &mut ChildStdin) {
        let mut requests: Vec<(Value, Option<String>)> = Vec::new();

        requests.extend(self.setup.initialize.clone().map(|r| (r, None)));
        requests.extend(self.setup.launch.clone().map(|r| (r, None)));
        requests.extend(self.setup.exceptions.clone().map(|r| (r, None)));

        for (key, request) in &self.setup.breakpoints {
            requests.push((request.clone(), Some(key.clone())));
        }

        if self.setup.configured {
            requests.push((
                json!({"type": "request", "command": "configurationDone", "arguments": {}}),
                None,
            ));
        }

        for (mut request, key) in requests {
            self.own += 1;
            request["seq"] = json!(self.own);
            self.own_requests.insert(self.own, key);
            let _ = jaic_debug::write_message(to_child, &request);
        }
    }

    /// The client's id for the build's breakpoint `id`.
    fn client_id(&mut self, id: i64) -> i64 {
        if let Some(known) = self.ids.get(&id) {
            return *known;
        }

        let fresh = self.next_id;

        self.next_id += 1;
        self.ids.insert(id, fresh);
        fresh
    }

    /// A message of the build, to the client, unless it only repeats something the client has.
    fn on_child_message(&mut self, mut message: Value) {
        match message["type"].as_str() {
            Some("response") => {
                let request = message["request_seq"].as_i64().unwrap_or(0);

                if let Some(key) = self.own_requests.remove(&request) {
                    // Ours: the client already has `initialize`'s answer, but a breakpoint it
                    // was told about may have moved or been verified.
                    if let Some(key) = key {
                        self.said_again(&key, &message);
                    }

                    return;
                }

                if let Some(key) = self.forwarded.remove(&request) {
                    let ids: Vec<i64> = self.rewrite(&mut message, None);

                    self.client_ids.insert(key, ids);
                }
            }
            Some("event") => match message["event"].as_str() {
                // The client began its session with the first build.
                Some("initialized") if self.generation > 1 => return,
                Some("exited") => {
                    self.exit_code = message["body"]["exitCode"].as_i64();
                    return;
                }
                Some("terminated") => {
                    self.ended = true;
                    self.say_finished();

                    return;
                }
                Some("breakpoint") => {
                    if let Some(id) = message["body"]["breakpoint"]["id"].as_i64() {
                        message["body"]["breakpoint"]["id"] = json!(self.client_id(id));
                    }
                }
                _ => {}
            },
            _ => {}
        }

        self.send_client(message);
    }

    /// Gives the breakpoints of a `setBreakpoints` response the client's ids: `reuse` where the
    /// client already knows them, else new ones. Returns the ids the client now has.
    fn rewrite(&mut self, response: &mut Value, reuse: Option<&[i64]>) -> Vec<i64> {
        let mut ids = Vec::new();
        let Some(list) = response["body"]["breakpoints"].as_array_mut() else {
            return ids;
        };

        for (i, bp) in list.iter_mut().enumerate() {
            let Some(id) = bp["id"].as_i64() else {
                continue;
            };
            let known = reuse.and_then(|ids| ids.get(i)).copied();
            let mine = known.unwrap_or_else(|| self.client_id(id));

            self.ids.insert(id, mine);
            bp["id"] = json!(mine);
            ids.push(mine);
        }

        ids
    }

    /// A replayed `setBreakpoints` was answered: the client's breakpoints of `key` keep their ids,
    /// and say where the build put them.
    fn said_again(&mut self, key: &str, response: &Value) {
        let reuse = self.client_ids.get(key).cloned().unwrap_or_default();
        let mut response = response.clone();
        let ids = self.rewrite(&mut response, Some(&reuse));
        let list = response["body"]["breakpoints"]
            .as_array()
            .cloned()
            .unwrap_or_default();

        self.client_ids.insert(key.to_string(), ids);

        for bp in list {
            self.send_client(json!({
                "type": "event",
                "event": "breakpoint",
                "body": {"reason": "changed", "breakpoint": bp},
            }));
        }
    }

    fn send_client(&mut self, mut message: Value) {
        message["seq"] = json!(self.seq);
        self.seq += 1;

        let mut out = io::stdout().lock();

        let _ = jaic_debug::write_message(&mut out, &message);
        let _ = out.flush();
    }

    fn say_finished(&mut self) {
        let code = self.exit_code.unwrap_or(0);
        let how = if code == 0 {
            "the build finished".to_string()
        } else {
            format!("the build ended with exit code {code}")
        };

        self.output(&format!("{how}; waiting for a .jai file to change\n"));
    }

    fn output(&mut self, text: &str) {
        self.send_client(json!({
            "type": "event",
            "event": "output",
            "body": {"category": "console", "output": text},
        }));
    }

    /// A build ended without saying so (it crashed or was killed).
    fn finished(&mut self, status: &io::Result<std::process::ExitStatus>) {
        if self.debug && !self.client_gone && self.exit_code.is_none() {
            let code = status
                .as_ref()
                .ok()
                .and_then(std::process::ExitStatus::code)
                .unwrap_or(-1);

            self.exit_code = Some(i64::from(code));

            if code != 0 {
                self.say_finished();
            }
        }
    }

    /// Between builds: answers the client where it can, until a `.jai` file has changed.
    fn wait_for_change(&mut self) {
        while !self.dirty && !self.client_gone {
            match self.rx.recv() {
                Ok(Msg::Changed) => break,
                Ok(Msg::Client(request)) => self.answer(&request),
                Ok(Msg::ClientGone) | Err(_) => self.client_gone = true,
                Ok(_) => {}
            }
        }
    }

    /// A client request when no build is running: breakpoints are kept for the next build, the
    /// rest has nothing to act on.
    fn answer(&mut self, request: &Value) {
        let command = request["command"].as_str().unwrap_or("");
        let mut response = json!({
            "type": "response",
            "request_seq": request["seq"],
            "command": command,
            "success": true,
            "body": {},
        });

        match command {
            "setBreakpoints" => {
                let key = source_key(&request["arguments"]["source"]);
                let lines: Vec<Value> = request["arguments"]["breakpoints"]
                    .as_array()
                    .map_or_default(|list| list.iter().map(|b| b["line"].clone()).collect());
                let reuse = self.client_ids.get(&key).cloned().unwrap_or_default();
                let mut ids = Vec::new();
                let mut list = Vec::new();

                for (i, line) in lines.iter().enumerate() {
                    let id = reuse.get(i).copied().unwrap_or_else(|| {
                        self.next_id += 1;
                        self.next_id - 1
                    });

                    ids.push(id);
                    list.push(json!({
                        "id": id,
                        "verified": false,
                        "line": line,
                        "message": "waiting for the next build",
                    }));
                }

                self.client_ids.insert(key.clone(), ids);
                self.setup.breakpoints.insert(key, request.clone());
                response["body"] = json!({"breakpoints": list});
            }
            "setExceptionBreakpoints" => self.setup.exceptions = Some(request.clone()),
            "threads" => response["body"] = json!({"threads": []}),
            "disconnect" | "terminate" => self.client_gone = true,
            "configurationDone" => {}
            _ => {
                response["success"] = json!(false);
                response["message"] =
                    json!("no build is running; it starts again when a .jai file changes");
            }
        }

        self.send_client(response);
    }
}

/// What names a source in a request: its path, else its reference, else its name.
fn source_key(source: &Value) -> String {
    source["path"]
        .as_str()
        .map(str::to_string)
        .or_else(|| {
            source["sourceReference"]
                .as_i64()
                .map(|r| format!("ref:{r}"))
        })
        .or_else(|| source["name"].as_str().map(str::to_string))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_the_session_on_standard_streams_is_held() {
        assert_eq!(debug_mode(&args(&[])), Ok(false));
        assert_eq!(debug_mode(&args(&["--debug-meta"])), Ok(true));
        assert_eq!(debug_mode(&args(&["--debug-meta=stdio"])), Ok(true));
        assert!(debug_mode(&args(&["--debug-meta=4711"])).is_err());
    }

    #[test]
    fn a_source_is_named_by_path_first() {
        assert_eq!(
            source_key(&json!({"path": "/a.jai", "name": "a"})),
            "/a.jai"
        );
        assert_eq!(source_key(&json!({"sourceReference": 3})), "ref:3");
        assert_eq!(source_key(&json!({"name": "a"})), "a");
    }
}
