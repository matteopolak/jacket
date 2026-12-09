//! Native transport only. The library and wasm caller never touch stdio.
use std::sync::Arc;

/// How long input must be quiet before the diagnostics of the edits so far are computed and
/// published: a quarter of the last publication's time, within these bounds. Checks stop for
/// newer interactive input; debouncing also avoids starting them for every keystroke. Edits
/// already waiting are read together, so small programs only need a short quiet interval.
#[cfg(not(target_arch = "wasm32"))]
const DIAGNOSTICS_DEBOUNCE: std::ops::RangeInclusive<std::time::Duration> =
    std::time::Duration::from_millis(15)..=std::time::Duration::from_millis(200);

/// How often an idle server looks for compile-time service answers it is waiting for.
#[cfg(not(target_arch = "wasm32"))]
const SERVICE_POLL: std::time::Duration = std::time::Duration::from_millis(25);

/// Messages read together.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Input {
    messages: Vec<String>,
    oversized: Vec<jai_language_server::framing::Oversized>,
    ended: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Input {
    fn end() -> Self {
        Self {
            ended: true,
            ..Self::default()
        }
    }
}

/// The method of a message, all the reader looks at.
#[cfg(not(target_arch = "wasm32"))]
#[derive(serde::Deserialize)]
struct Route<'a> {
    #[serde(borrow)]
    method: Option<&'a str>,
}

/// What the loop waits for: input, or a compile a worker finished.
#[cfg(not(target_arch = "wasm32"))]
enum Event {
    Input(std::io::Result<Input>),
    Compiled,
}

/// Reads stdin on its own thread and sends what it decodes as `Event::Input`. Decoding here
/// means only complete interactive messages interrupt checks: background diagnostic polls and
/// replies must not keep restarting idle analysis.
#[cfg(not(target_arch = "wasm32"))]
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

        if received
            .as_ref()
            .is_ok_and(|b| !b.ended && b.messages.is_empty() && b.oversized.is_empty())
        {
            continue;
        }

        let disconnected = chunks.send(Event::Input(received)).is_err();

        // Send before requesting interruption: the worker clears the flag then checks
        // the channel, so it cannot miss an interactive message already waiting there.
        if urgent {
            jaic::interrupt::request(true);
        }

        if disconnected || done {
            return;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn serve(untrusted: bool, stdlib: std::path::PathBuf) -> Result<u8, Box<dyn std::error::Error>> {
    use std::io::Write;
    let limits = jai_language_server::Limits::default();
    let mut session =
        jai_language_server::JsonSession::with_environment(limits, native_environment(stdlib));

    use_cache_folder(&mut session);
    session.defer_publications(true);
    session.defer_compiles(true);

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
        let _ = woken.send(Event::Compiled);
    }));

    std::thread::spawn(move || read_input(chunks, limits));
    let mut compiles = 0;
    // How long the last publication took, which sets how long to wait for more edits.
    let mut last_publication = std::time::Duration::from_millis(40);
    let mut warm_needed = false;
    // The last step of background work left a compile on a worker: no step that compiles is
    // tried again until something arrives (input, or a compile done).
    let mut blocked = false;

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
        for message in session.dependency_arrivals()? {
            output.write_all(&jai_language_server::framing::encode(&message))?;
        }

        if session.services_waiting() {
            for message in session.service_arrivals()? {
                output.write_all(&jai_language_server::framing::encode(&message))?;
            }

            output.flush()?;
        }

        // Diagnostics for edits wait until no input has come for `DIAGNOSTICS_DEBOUNCE`, so
        // requests that are queued (completion, hover) are answered first and a burst of
        // keystrokes costs one compile.
        let working = session.indexing_pending() || session.compile_pending();
        let (awaiting_progress, messages) = session.indexing_progress(working)?;

        for message in messages {
            output.write_all(&jai_language_server::framing::encode(&message))?;
        }

        output.flush()?;
        let ready = !blocked;
        let received = if ready && session.publications_pending() {
            let wait = (last_publication / 4)
                .clamp(*DIAGNOSTICS_DEBOUNCE.start(), *DIAGNOSTICS_DEBOUNCE.end());

            match input.recv_timeout(wait) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // The check stops for input that arrives while it runs; input already
                    // here is read first.
                    jaic::interrupt::request(false);

                    match input.try_recv() {
                        Ok(received) => received,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            Event::Input(Ok(Input::end()))
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            let started = std::time::Instant::now();
                            let published = session.flush_publications_unless_interrupted()?;

                            // A stopped check says nothing about how long one takes.
                            if !published.is_empty() {
                                last_publication = started.elapsed();
                            }

                            for response in published {
                                output
                                    .write_all(&jai_language_server::framing::encode(&response))?;
                            }

                            output.flush()?;
                            blocked = session.compiles_waiting();

                            continue;
                        }
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    Event::Input(Ok(Input::end()))
                }
                Ok(received) => received,
            }
        } else if ready && session.lints_pending() {
            // The compiler's diagnostics are out; the lints wait for input to be quiet, so the
            // requests that follow an edit are not queued behind a rule, and stop for input
            // that comes while they run.
            match input.recv_timeout(*DIAGNOSTICS_DEBOUNCE.end()) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    jaic::interrupt::request(false);

                    match input.try_recv() {
                        Ok(received) => received,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            Event::Input(Ok(Input::end()))
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            for message in session.flush_lints_unless_interrupted()? {
                                output
                                    .write_all(&jai_language_server::framing::encode(&message))?;
                            }

                            output.flush()?;
                            blocked = session.compiles_waiting();

                            continue;
                        }
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    Event::Input(Ok(Input::end()))
                }
                Ok(received) => received,
            }
        } else if ready && session.compile_pending() {
            // The compile that ranks completion waits for quiet input like the diagnostics
            // do, so it does not hold up the next keystroke's request.
            let wait = (last_publication / 4)
                .clamp(*DIAGNOSTICS_DEBOUNCE.start(), *DIAGNOSTICS_DEBOUNCE.end());

            match input.recv_timeout(wait) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    jaic::interrupt::request(false);

                    match input.try_recv() {
                        Ok(received) => received,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            Event::Input(Ok(Input::end()))
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            for message in session.warm_pending()? {
                                output
                                    .write_all(&jai_language_server::framing::encode(&message))?;
                            }

                            output.flush()?;
                            blocked = session.compiles_waiting();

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
        } else if warm_needed || (ready && session.has_background_work()) {
            // Idle after a message: do the work requests left for later one piece at a time,
            // then read the indexes completion will want, unless input is waiting.
            jaic::interrupt::request(false);

            match input.try_recv() {
                Ok(received) => received,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    // Background work first: it mostly hands compiles to the workers, which
                    // then run while the warm-up reads here.
                    if ready && session.has_background_work() {
                        for message in session.background_work()? {
                            output.write_all(&jai_language_server::framing::encode(&message))?;
                        }

                        output.flush()?;
                    } else {
                        warm_needed = !session.warm_up_unless_interrupted();
                    }

                    blocked = session.compiles_waiting();

                    continue;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Event::Input(Ok(Input::end())),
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
            input.recv().unwrap_or(Event::Input(Ok(Input::end())))
        };

        blocked = false;
        let batch = match received {
            Event::Compiled => {
                for message in session.compiles_landed()? {
                    output.write_all(&jai_language_server::framing::encode(&message))?;
                }

                output.flush()?;

                continue;
            }
            Event::Input(batch) => batch?,
        };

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
                Ok(Event::Compiled) => landed = true,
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

        // Nobody reads diagnostics after `exit` or once input ends.
        if let Some(status) = session.exit_status() {
            return Ok(status);
        }

        if ended {
            return Ok(1);
        }

        if landed {
            for message in session.compiles_landed()? {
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

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    jai_language_server::windows_alloc::purge_immediately();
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
#[cfg(not(target_arch = "wasm32"))]
fn command_line() -> Result<bool, std::process::ExitCode> {
    use std::io::IsTerminal;
    let mut untrusted = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--stdio" => {}
            "--untrusted" => untrusted = true,
            "--help" | "-h" => {
                print!("{USAGE}");
                return Err(std::process::ExitCode::SUCCESS);
            }
            "--version" | "-V" => {
                println!("jailsp {}", env!("CARGO_PKG_VERSION"));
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
#[cfg(not(target_arch = "wasm32"))]
fn use_cache_folder(session: &mut jai_language_server::JsonSession) {
    session.set_index_store(index_store());
    session.set_update_check(Box::new(update_check));
}

/// A release newer than this server, from the cache `jacket` keeps (`jacket_config::update`).
/// When the cache is old this also starts `jacket internal-update-check`, detached, which looks
/// the release up for the next session; nothing here waits for the network.
#[cfg(not(target_arch = "wasm32"))]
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
#[cfg(not(target_arch = "wasm32"))]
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

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP.
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }

    if let Ok(mut child) = command.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// Where the stdlib's auto-import index is kept between runs: `jailsp` in the jaic cache folder.
/// Without a cache folder the index is made at every start.
#[cfg(not(target_arch = "wasm32"))]
fn index_store() -> Option<std::path::PathBuf> {
    jacket_config::jaic_cache_dir()
        .ok()
        .map(|dir| dir.join("jailsp"))
}

/// Large blocks go back to the operating system when freed (see `large_alloc`).
#[cfg(unix)]
#[global_allocator]
static ALLOCATOR: jai_language_server::large_alloc::LargeBlocksToOs =
    jai_language_server::large_alloc::LargeBlocksToOs;

/// Freed pages go back to the operating system (see `windows_alloc`).
#[cfg(windows)]
#[global_allocator]
static ALLOCATOR: jai_language_server::windows_alloc::Allocator = mimalloc::MiMalloc;

/// Modules come from disk: the `modules` folder next to the main file, then `stdlib`
/// (`JAIC_STDLIB`, else `stdlib/` next to the executable). Compile-time services run with the
/// `jaic` next to this executable, else the first on `PATH`.
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
fn main() {
}
