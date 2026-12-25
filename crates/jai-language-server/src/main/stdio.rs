//! The server over stdin and stdout.
use std::sync::Arc;

/// How long input must pause before the lints of closed files are made: they cannot be
/// stopped part-way, so one started between two requests of a burst makes the second wait.
const CLOSED_LINT_QUIET: std::time::Duration = std::time::Duration::from_millis(200);

/// What an edit leaves for the loop to do once edits pause.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Publish the compiler's diagnostics.
    Publish,
    /// Then the lints.
    Lint,
    /// Make the compile that ranks completion by expected type.
    Rank,
}

/// How often an idle server looks for compile-time service answers it is waiting for.
const SERVICE_POLL: std::time::Duration = std::time::Duration::from_millis(25);

/// Messages read together.
#[derive(Default)]
struct Input {
    messages: Vec<String>,
    oversized: Vec<jai_language_server::framing::Oversized>,
    ended: bool,
}

impl Input {
    fn end() -> Self {
        Self {
            ended: true,
            ..Self::default()
        }
    }
}

/// The method of a message, all the reader looks at.
#[derive(serde::Deserialize)]
struct Route<'a> {
    #[serde(borrow)]
    method: Option<&'a str>,
}

/// When the oldest input the loop has not read yet arrived, in nanoseconds after `ARRIVAL_ORIGIN`
/// (0: none waits). The loop reports how long input waited for the step in progress
/// (`JsonSession::note_wait`), which `jai/stats` shows.
static ARRIVED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The step the loop was in then.
static ARRIVED_DURING: std::sync::Mutex<&'static str> = std::sync::Mutex::new("idle");
static ARRIVAL_ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// What the loop waits for: input, or work another thread finished (a compile, the stdlib's
/// module index).
enum Event {
    Input(std::io::Result<Input>),
    Worked,
}

/// The next event, waiting at most `tick` when there is one: `None` when that ran out with
/// nothing arrived.
fn wait_for(
    input: &std::sync::mpsc::Receiver<Event>,
    tick: Option<std::time::Duration>,
) -> Option<Event> {
    let end = || Event::Input(Ok(Input::end()));

    match tick {
        None => Some(input.recv().unwrap_or_else(|_| end())),
        Some(tick) => match input.recv_timeout(tick) {
            Ok(event) => Some(event),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Some(end()),
        },
    }
}

/// Reads stdin on its own thread and sends what it decodes as `Event::Input`. Decoding here
/// means only complete interactive messages interrupt checks: background diagnostic polls and
/// replies must not keep restarting idle analysis.
fn read_input(chunks: std::sync::mpsc::Sender<Event>, limits: jai_language_server::Limits) {
    use std::io::Read;

    let mut stdin = std::io::stdin().lock();
    let mut chunk = vec![0u8; 64 * 1024];
    let mut decoder = jai_language_server::framing::FrameDecoder::new(limits.message_bytes);

    loop {
        let received = (|| -> std::io::Result<Input> {
            let count = stdin.read(&mut chunk)?;

            if count == 0 {
                decoder.finish().map_err(std::io::Error::other)?;
                return Ok(Input::end());
            }

            let messages = decoder
                .push(&chunk[..count])
                .map_err(std::io::Error::other)?;

            Ok(Input {
                messages,
                oversized: decoder.take_oversized(),
                ended: false,
            })
        })();
        let (urgent, done) = match &received {
            Ok(batch) => (
                batch.ended
                    || !batch.oversized.is_empty()
                    || batch.messages.iter().any(|m| {
                        serde_json::from_str::<Route<'_>>(m).map_or(true, |route| {
                            route.method.is_some_and(|m| m != "workspace/diagnostic")
                        })
                    }),
                batch.ended,
            ),
            Err(_) => (true, true),
        };

        let edits = received.as_ref().is_ok_and(|batch| {
            batch.messages.iter().any(|m| {
                serde_json::from_str::<Route<'_>>(m)
                    .is_ok_and(|route| route.method.is_some_and(|m| m == "textDocument/didChange"))
            })
        });

        if received
            .as_ref()
            .is_ok_and(|b| !b.ended && b.messages.is_empty() && b.oversized.is_empty())
        {
            continue;
        }

        if urgent {
            let origin = *ARRIVAL_ORIGIN.get_or_init(std::time::Instant::now);
            let nanos = origin.elapsed().as_nanos() as u64 + 1;

            if ARRIVED
                .compare_exchange(
                    0,
                    nanos,
                    std::sync::atomic::Ordering::Relaxed,
                    std::sync::atomic::Ordering::Relaxed,
                )
                .is_ok()
                && let Ok(mut during) = ARRIVED_DURING.lock()
            {
                *during = jai_language_server::current_step();
            }
        }

        let disconnected = chunks.send(Event::Input(received)).is_err();

        // Send before requesting interruption: the worker clears the flag then checks
        // the channel, so it cannot miss an interactive message already waiting there.
        if edits {
            jaic::interrupt::edit_arrived();
        } else if urgent {
            jaic::interrupt::request(true);
        }

        if disconnected || done {
            return;
        }
    }
}

fn serve(untrusted: bool, stdlib: std::path::PathBuf) -> Result<u8, Box<dyn std::error::Error>> {
    use std::io::Write;

    use jai_language_server::JsonSession;
    let limits = jai_language_server::Limits::default();
    let mut session = JsonSession::new(limits, native_environment(stdlib));

    use_cache_folder(&mut session);
    session.defer_publications(true);
    session.defer_compiles(true);
    // A debug build says which step held the editor's loop up.
    session.log_slow_steps(cfg!(debug_assertions).then_some(std::time::Duration::from_millis(10)));

    if untrusted {
        session.set_trusted(false);
    }

    #[cfg(feature = "dependency-hints")]
    session.set_dependency_source(std::rc::Rc::new(
        jai_language_server::manifest::live::Live::default(),
    ));
    let stdout = std::io::stdout();
    let mut output = stdout.lock();

    let (chunks, input) = std::sync::mpsc::channel::<Event>();
    let woken = chunks.clone();

    session.compile_on_workers(Arc::new(move || {
        let _ = woken.send(Event::Worked);
    }));

    std::thread::spawn(move || read_input(chunks, limits));
    let mut compiles = 0;
    // How long the last publication took, which sets how long to wait for more edits.
    let mut last_publication = std::time::Duration::from_millis(40);
    // The same for the lints that follow it.
    let mut last_lints = std::time::Duration::from_millis(40);
    let mut warm_needed = false;
    // When the inputs of a check last changed (an edit, a file opened), which the debounce
    // counts from.
    let mut edited = std::time::Instant::now();
    // When input last arrived.
    let mut last_input = std::time::Instant::now();
    let mut revision = session.revision();
    // The last step of background work left a compile on a worker: no step that compiles is
    // tried again until something arrives (input, or a compile done).
    let mut blocked = false;
    // The step input last stopped, with the revision it was for.
    let mut stopped: Option<(Step, u64)> = None;

    loop {
        // A compile (or the eviction it caused) freed many small blocks: hand their pages
        // back while the editor is idle.
        let (started, _) = session.compile_counts();

        if started != compiles {
            compiles = started;
            jai_language_server::release_free_memory();
        }

        // Compile-time service answers that compiles read as pending: once one is in, the
        // open files are checked again (published after the usual debounce).
        for message in session.timed("dependency arrivals", JsonSession::dependency_arrivals)? {
            output.write_all(&jai_language_server::framing::encode(&message))?;
        }

        if session.services_waiting() && !session.parsing() {
            for message in session.timed("service arrivals", JsonSession::service_arrivals)? {
                output.write_all(&jai_language_server::framing::encode(&message))?;
            }

            output.flush()?;
        }

        let working = !session.indexing_finished();
        let (awaiting_progress, messages) = session.indexing_progress()?;

        for message in messages.into_iter().chain(session.program_status()?) {
            output.write_all(&jai_language_server::framing::encode(&message))?;
        }

        output.flush()?;
        // While the workspace's files are scanned on a thread, a publication, the lints and a
        // compile would read the project here instead: they wait for the scan's wake. So they
        // do for a document's parse, and the warm-up with them.
        let parsing = session.parsing();
        let ready = !blocked && !session.scanning() && !parsing;
        // What an edit leaves to do waits until `pacing::quiet_before` after the last edit, so
        // a burst of keystrokes costs one compile and the requests that follow each are
        // answered first. Other input (hovers, pings) does not put it off.
        let debounced = jai_language_server::pacing::quiet_before(last_publication);
        // Work a request left for later is done at once, but the lints of closed files, which
        // cannot be stopped part-way, wait for the input to pause.
        let quiet = CLOSED_LINT_QUIET.saturating_sub(last_input.elapsed());
        let pending = session.has_background_work();
        let work_now = pending && (session.has_urgent_background_work() || quiet.is_zero());
        let lints_wait = pending && !work_now;
        // A lens request left a summary to make: the lints and the ranking would hold the
        // program's analysis again before it is, and the summary would never get its turn.
        let summaries = session.polymorphs_waiting();
        let step = if !ready {
            None
        } else if session.publications_pending() {
            Some((Step::Publish, debounced))
        } else if session.lints_pending() && !summaries {
            Some((
                Step::Lint,
                jai_language_server::pacing::quiet_before(last_lints),
            ))
        } else if session.compile_pending() && !summaries {
            Some((Step::Rank, debounced))
        } else {
            None
        };
        let received = if let Some((step, wait)) = step {
            let left = (edited + wait).saturating_duration_since(std::time::Instant::now());

            match input.recv_timeout(left) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // The step stops for input that arrives while it runs; input already here
                    // is read first.
                    jaic::interrupt::request(false);

                    match input.try_recv() {
                        Ok(received) => received,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            Event::Input(Ok(Input::end()))
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            // A step stopped once gives way to edits alone: requests that
                            // keep coming faster than it takes would stop it every time, and
                            // it would never end.
                            jaic::interrupt::only_edits_stop(stopped == Some((step, revision)));
                            let started = std::time::Instant::now();
                            let out = match step {
                                Step::Publish => session.timed(
                                    "publish",
                                    JsonSession::flush_publications_unless_interrupted,
                                )?,
                                Step::Lint => session
                                    .timed("lints", JsonSession::flush_lints_unless_interrupted)?,
                                Step::Rank => session.timed("rank", JsonSession::warm_pending)?,
                            };

                            stopped = (out.is_empty() && jaic::interrupt::requested())
                                .then_some((step, revision));
                            jaic::interrupt::only_edits_stop(false);

                            // A stopped check says nothing about how long one takes.
                            if !out.is_empty() {
                                match step {
                                    Step::Publish => last_publication = started.elapsed(),
                                    Step::Lint => last_lints = started.elapsed(),
                                    Step::Rank => {}
                                }
                            }

                            for message in out {
                                output
                                    .write_all(&jai_language_server::framing::encode(&message))?;
                            }

                            output.flush()?;
                            blocked = session.background_waits_for_workers();

                            continue;
                        }
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    Event::Input(Ok(Input::end()))
                }
                Ok(received) => received,
            }
        } else if awaiting_progress {
            // Indexing waits for the client to acknowledge its progress token, but diagnostics
            // and completion above do not: a client may hold the acknowledgement back until it
            // has more output to read, and the diagnostics are that output.
            input.recv().unwrap_or(Event::Input(Ok(Input::end())))
        } else if (warm_needed && !parsing) || (ready && work_now) {
            // Idle after a message: do the work requests left for later one piece at a time,
            // then read the indexes completion will want, unless input is waiting.
            jaic::interrupt::request(false);

            match input.try_recv() {
                Ok(received) => received,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    // Background work first: it mostly hands compiles to the workers, which
                    // then run while the warm-up reads here.
                    if ready && work_now {
                        for message in
                            session.timed("background work", JsonSession::background_work)?
                        {
                            output.write_all(&jai_language_server::framing::encode(&message))?;
                        }

                        output.flush()?;
                    } else {
                        warm_needed = !session.timed("warm-up", |s| s.warm_up_unless_interrupted());
                    }

                    blocked = session.background_waits_for_workers();

                    continue;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Event::Input(Ok(Input::end())),
            }
        } else if ready && lints_wait {
            match input.recv_timeout(quiet) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    Event::Input(Ok(Input::end()))
                }
                Ok(received) => received,
            }
        } else if session.services_waiting() || session.dependency_lookups_waiting() {
            match input.recv_timeout(SERVICE_POLL) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    Event::Input(Ok(Input::end()))
                }
                Ok(received) => received,
            }
        } else {
            // Compiles run on workers and nothing wakes this thread until one lands: with
            // progress to show, wake as often as a report may be sent.
            let Some(received) = wait_for(&input, session.progress_wait(working)) else {
                continue;
            };

            received
        };

        blocked = false;
        let batch = match received {
            Event::Worked => {
                for message in session.timed("compiles landed", JsonSession::compiles_landed)? {
                    output.write_all(&jai_language_server::framing::encode(&message))?;
                }

                output.flush()?;
                warm_needed |= session.warm_up_wanted();

                continue;
            }
            Event::Input(batch) => batch?,
        };

        last_input = std::time::Instant::now();

        let arrived = ARRIVED.swap(0, std::sync::atomic::Ordering::Relaxed);

        if let Some(origin) = ARRIVAL_ORIGIN.get().filter(|_| arrived != 0) {
            let during = ARRIVED_DURING.lock().map_or("idle", |during| *during);

            session.note_wait(
                during,
                origin
                    .elapsed()
                    .saturating_sub(std::time::Duration::from_nanos(arrived - 1)),
            );
        }

        warm_needed = true;
        // Collect queued cancellations before serving requests, preserving wire order.
        let mut messages = batch.messages;
        let mut oversized = batch.oversized;
        let mut ended = batch.ended;
        let mut landed = false;

        while !ended {
            match input.try_recv() {
                Ok(Event::Input(more)) => {
                    let more = more?;

                    ended = more.ended;
                    messages.extend(more.messages);
                    oversized.extend(more.oversized);
                }
                Ok(Event::Worked) => landed = true,
                Err(_) => break,
            }
        }

        session.note_cancellations(&messages);

        for message in &messages {
            for response in session.handle_json(message)? {
                output.write_all(&jai_language_server::framing::encode(&response))?;
            }

            output.flush()?;

            if session.exit_status().is_some() {
                break;
            }
        }

        if session.revision() != revision {
            revision = session.revision();
            edited = std::time::Instant::now();
        }

        // Nobody reads diagnostics after `exit` or once input ends.
        if let Some(status) = session.exit_status() {
            return Ok(status);
        }

        if ended {
            return Ok(1);
        }

        if landed {
            for message in session.timed("compiles landed", JsonSession::compiles_landed)? {
                output.write_all(&jai_language_server::framing::encode(&message))?;
            }

            output.flush()?;
        }

        // A message over the size limit was skipped unread: say so rather than go quiet.
        for message in oversized {
            for reply in jai_language_server::oversized_replies(&message, limits.message_bytes) {
                output.write_all(&jai_language_server::framing::encode(&reply))?;
            }

            output.flush()?;
        }
    }
}

pub(super) fn main() -> std::process::ExitCode {
    super::host::start();
    let untrusted = match command_line() {
        Err(code) => return code,
        Ok(untrusted) => untrusted,
    };
    let stdlib = jaic::default_stdlib_dir();

    if let Some(message) = jaic::missing_stdlib(&stdlib) {
        let report = jaic::render::Report::from_text(jaic::diagnostics::Code::CliFailure, &message);

        eprint!("{}", report.render());

        return std::process::ExitCode::FAILURE;
    }

    jaic::set_display_stdlib(&stdlib);

    // Type checking recurses on the syntax tree: give it the compiler's stack (as `jaic` does),
    // not the main thread's 8 MiB.
    let worker = std::thread::Builder::new()
        .name("jailsp".into())
        .stack_size(1 << 30)
        .spawn(move || serve(untrusted, stdlib).map_err(|error| error.to_string()));

    match worker.map(std::thread::JoinHandle::join) {
        Ok(Ok(Ok(code))) => std::process::ExitCode::from(code),
        Ok(Ok(Err(error))) => {
            eprintln!("error: jailsp stopped: {error}");
            eprintln!(
                "note: jailsp reads Language Server Protocol messages (with `Content-Length` headers) on stdin; an editor starts it"
            );
            std::process::ExitCode::FAILURE
        }
        _ => std::process::ExitCode::from(101),
    }
}

const USAGE: &str = "\
usage: jailsp [--stdio] [--untrusted]

The Jai language server. An editor starts it and exchanges Language Server Protocol messages
with it over stdin and stdout; it takes no files on the command line.

options:
  --stdio        talk over stdin and stdout (the default and only transport)
  --untrusted    start without workspace trust: run no compile-time code (`#run`, build
                 metaprograms, computed `#insert`) from the workspace until the client sends
                 `jai/setTrusted` with `{\"trusted\": true}`
  --help, -h     show this text
  --version, -V  show the version

To check a file from a terminal, use `jaic file.jai -check`; for lints, `jailint file.jai`.
";

/// Handles the command line: `Err(status)` when jailsp should exit without serving, else
/// whether to start untrusted.
fn command_line() -> Result<bool, std::process::ExitCode> {
    use std::io::IsTerminal;
    let mut untrusted = false;

    for arg in std::env::args_os().skip(1) {
        let Some(arg) = arg.to_str() else {
            eprintln!("error: argument `{}` is not valid UTF-8", arg.display());

            return Err(std::process::ExitCode::from(2));
        };

        match arg {
            "--stdio" => {}
            "--untrusted" => untrusted = true,
            "--help" | "-h" => {
                jaic::stdout::write_or_exit(USAGE, 1);
                return Err(std::process::ExitCode::SUCCESS);
            }
            "--version" | "-V" => {
                jaic::stdout::write_or_exit(concat!("jailsp ", env!("CARGO_PKG_VERSION"), "\n"), 1);
                return Err(std::process::ExitCode::SUCCESS);
            }
            file if !file.starts_with('-') => {
                eprintln!(
                    "error: jailsp takes no files: it is a language server that an editor starts"
                );
                eprintln!("help: to check `{file}` from a terminal, use `jaic {file} -check`");

                return Err(std::process::ExitCode::from(2));
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                eprintln!("help: `jailsp --help` lists the options");

                return Err(std::process::ExitCode::from(2));
            }
        }
    }

    if std::io::stdin().is_terminal() {
        eprintln!(
            "note: jailsp is waiting for Language Server Protocol messages on stdin; an editor normally starts it (Ctrl-D quits)"
        );
    }

    Ok(untrusted)
}

/// What the server keeps in the user cache folder: the auto-import index, and the update notice's
/// cache (read once, when the client initializes).
fn use_cache_folder(session: &mut jai_language_server::JsonSession) {
    session.set_index_store(index_store());
    session.set_update_check(Box::new(update_check));
}

/// A release newer than this server, from the cache `jacket` keeps (`jacket_config::update`).
/// When the cache is old this also starts `jacket internal-update-check`, detached, which looks
/// the release up for the next session; nothing here waits for the network.
fn update_check() -> Option<jai_language_server::UpdateAvailable> {
    use jacket_config::update;

    if update::disabled_here() {
        return None;
    }

    let current = env!("CARGO_PKG_VERSION");
    let path = update::cache_file().ok()?;
    let plan = update::plan(&update::State::read(&path), current, update::now(), false);

    if plan.refresh {
        start_lookup();
    }

    plan.notice
        .map(|notice| jai_language_server::UpdateAvailable {
            latest: notice.version,
            current: current.to_owned(),
        })
}

/// Starts `jacket internal-update-check` with no standard streams and its own process group, so
/// the editor closing its pipes or sending Ctrl-C does not stop it. A `jacket` that cannot be
/// found or started is the same as a failed lookup: the next session tries again.
fn start_lookup() {
    use std::process::{Command, Stdio};

    let Some(jacket) = jacket_config::tools::locate("jacket") else {
        return;
    };
    let mut command = Command::new(jacket);

    command
        .arg("internal-update-check")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    jacket_config::console::detached(&mut command);

    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// Where the stdlib's auto-import index is kept between runs: `jailsp` in the jaic cache folder.
/// Without a cache folder the index is made at every start.
fn index_store() -> Option<std::path::PathBuf> {
    jacket_config::jaic_cache_dir()
        .ok()
        .map(|dir| dir.join(jacket_config::JAILSP_DIR))
}

/// Modules come from disk: the `modules` folder next to the main file, then `stdlib`
/// (`JAIC_STDLIB`, else `stdlib/` next to the executable). Compile-time services run with the
/// `jaic` next to this executable, else the first on `PATH`.
fn native_environment(stdlib: std::path::PathBuf) -> jai_language_server::Environment {
    // Compile-time services run as separate `jaic` processes; only trusted compiles ask them.
    let services = jaic::service::Services::new(jaic::service::ServiceConfig::default());

    jai_language_server::Environment {
        services: Some(Arc::new(
            jai_language_server::services::EditorServices::new(services),
        )),
        fs: Arc::new(jaic::sema::NativeFs),
        options: Arc::new(move |main| {
            let inputs =
                jaic::project::ProgramInputs::for_file(&jaic::sema::NativeFs, main, &stdlib);
            jaic::sema::Options::for_program(&jaic::sema::NativeFs, main, &inputs)
        }),
    }
}
