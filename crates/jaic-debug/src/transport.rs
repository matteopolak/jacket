//! How a client reaches the debugger: a loopback socket (with a one-time token) or this
//! process's standard input and output.
use std::io::{self, BufReader};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;

use jaic::debugger::{Event, Hub};

use crate::server::Server;

/// `-debug_compile_time[=stdio|PORT]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Listen on 127.0.0.1, on this port or one the system picks.
    Listen(Option<u16>),
    Stdio,
}

/// The mode a flag value names: empty listens anywhere free, `stdio`, or a port number.
pub fn parse_mode(text: &str) -> Result<Mode, String> {
    match text {
        "" => Ok(Mode::Listen(None)),
        "stdio" => Ok(Mode::Stdio),
        port => port.parse().map(|p| Mode::Listen(Some(p))).map_err(|_| {
            format!(
                "`-debug_compile_time={port}` takes `stdio` or a port number; \
                 give no value to listen on any free port"
            )
        }),
    }
}

/// Where a listening debugger can be reached.
#[derive(Clone, Debug)]
pub struct Listening {
    pub port: u16,
    pub token: String,
}

impl Listening {
    /// The line written to standard error, which tools may rely on.
    pub fn announce(&self) -> String {
        format!(
            "jaic: debugger listening on 127.0.0.1:{} token={}",
            self.port, self.token
        )
    }

    /// The JSON an editor reads from `JAIC_DEBUG_ADDRESS_FILE`.
    pub fn json(&self) -> String {
        format!(
            "{{\"host\":\"127.0.0.1\",\"port\":{},\"token\":\"{}\"}}\n",
            self.port, self.token
        )
    }
}

/// 128 random bits as hex: the hashers are seeded by the system per process.
fn token() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};

    let mut text = String::new();

    for salt in 0..2u64 {
        let mut hasher = RandomState::new().build_hasher();

        hasher.write_u64(salt);
        hasher.write_u32(std::process::id());

        if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            hasher.write_u128(now.as_nanos());
        }

        text.push_str(&format!("{:016x}", hasher.finish()));
    }

    text
}

/// A debugger serving in the background.
pub struct Session {
    hub: Arc<Hub>,
    /// Where a listening debugger can be reached.
    pub listening: Option<Listening>,
    /// What forwards the compiler's own output, until `finish`.
    redirect: Option<stdio::Redirect>,
}

/// How long a finished compile waits for its client to say `disconnect`.
const FAREWELL: std::time::Duration = std::time::Duration::from_secs(5);

impl Session {
    /// The compile ended with `exit_code`: deliver what it printed, tell the client, and give it
    /// a moment to leave.
    pub fn finish(mut self, exit_code: i32) {
        // Whatever the compile printed travels before the end, in order.
        if let Some(redirect) = self.redirect.take() {
            redirect.drain();
        }

        self.hub.emit(Event::Terminated {
            exit_code,
        });
        self.hub.wait_finished(FAREWELL);
        self.hub.wait_disconnected(FAREWELL);
    }

    pub fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }
}

/// Start serving `hub`'s debugger in the background. Listening binds first and announces where;
/// stdio takes over this process's descriptors (`stdio`).
pub fn start(mode: Mode, hub: Arc<Hub>) -> io::Result<Session> {
    match mode {
        Mode::Listen(port) => {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port.unwrap_or(0)))?;
            let listening = Listening {
                port: listener.local_addr()?.port(),
                token: token(),
            };

            if let Some(file) = jacket_config::env::DEBUG_ADDRESS_FILE.non_empty() {
                std::fs::write(&file, listening.json()).map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!(
                            "cannot write the debugger address to {} (JAIC_DEBUG_ADDRESS_FILE): {e}",
                            file.to_string_lossy()
                        ),
                    )
                })?;
            }

            // The file first: whoever sees the line may read the file at once.
            eprintln!("{}", listening.announce());

            let secret = listening.token.clone();

            let kept = Arc::clone(&hub);

            std::thread::spawn(move || {
                // One client; nobody else may connect afterwards.
                let Ok((stream, _)) = listener.accept() else {
                    hub.disconnect();

                    return;
                };

                drop(listener);

                let Ok(writer) = stream.try_clone() else {
                    hub.disconnect();

                    return;
                };

                Server::new(hub, Some(secret)).serve(BufReader::new(stream), writer);
            });

            Ok(Session {
                hub: kept,
                listening: Some(listening),
                redirect: None,
            })
        }
        Mode::Stdio => {
            let (input, output, redirect) = stdio::take_over(Arc::clone(&hub))?;
            let kept = Arc::clone(&hub);

            std::thread::spawn(move || {
                Server::new(hub, None).serve(BufReader::new(input), output);
            });

            Ok(Session {
                hub: kept,
                listening: None,
                redirect: Some(redirect),
            })
        }
    }
}

#[cfg(unix)]
mod stdio {
    use std::fs::File;
    use std::io::Read;

    use jaic::debugger::{Event, Stream};

    use super::{Arc, Hub, io};

    /// Forward what `source` yields to the client as output of `stream`.
    fn forward(mut source: impl Read, stream: Stream, hub: &Hub) {
        let mut buffer = [0u8; 8192];

        while let Ok(n) = source.read(&mut buffer) {
            if n == 0 {
                break;
            }

            hub.emit(Event::Console {
                stream,
                text: String::from_utf8_lossy(&buffer[..n]).into_owned(),
            });
        }
    }

    /// Move the protocol to private copies of descriptors 0 and 1, and point descriptors 1 and 2
    /// at pipes whose contents become `output` events, so nothing the compiler or a program
    /// prints can corrupt the stream.
    pub(super) fn take_over(hub: Arc<Hub>) -> io::Result<(File, File, Redirect)> {
        use rustix::stdio::{dup2_stderr, dup2_stdin, dup2_stdout, stderr, stdin, stdout};

        let input = File::from(rustix::io::dup(stdin())?);
        let output = File::from(rustix::io::dup(stdout())?);
        let (out_read, out_write) = rustix::pipe::pipe()?;
        let (err_read, err_write) = rustix::pipe::pipe()?;
        let nothing = File::open("/dev/null")?;

        dup2_stdin(&nothing)?;
        dup2_stdout(&out_write)?;
        dup2_stderr(&err_write)?;

        let forwarders = [(out_read, Stream::Stdout), (err_read, Stream::Stderr)]
            .into_iter()
            .map(|(read, stream)| {
                let hub = Arc::clone(&hub);

                std::thread::spawn(move || forward(File::from(read), stream, &hub))
            })
            .collect();

        // `stdout()` and `stderr()` borrow descriptors that now name the pipes.
        let _ = (stdout(), stderr());

        Ok((
            input,
            output,
            Redirect {
                forwarders,
                writers: (out_write, err_write),
            },
        ))
    }

    /// The pipes standard output and error were pointed at.
    pub(super) struct Redirect {
        forwarders: Vec<std::thread::JoinHandle<()>>,
        writers: (rustix::fd::OwnedFd, rustix::fd::OwnedFd),
    }

    impl Redirect {
        /// Point descriptors 1 and 2 away from the pipes and wait until everything written to
        /// them has been forwarded.
        pub(super) fn drain(self) {
            use std::io::Write;

            let _ = io::stdout().flush();
            let _ = io::stderr().flush();

            if let Ok(nothing) = File::options().write(true).open("/dev/null") {
                let _ = rustix::stdio::dup2_stdout(&nothing);
                let _ = rustix::stdio::dup2_stderr(&nothing);
            }

            drop(self.writers);

            for forwarder in self.forwarders {
                let _ = forwarder.join();
            }
        }
    }
}

#[cfg(windows)]
#[path = "stdio_windows.rs"]
mod stdio;

#[cfg(not(any(unix, windows)))]
mod stdio {
    use std::fs::File;

    use super::{Arc, Hub, io};

    /// Nothing is redirected on this host, so no value exists.
    pub(super) enum Redirect {}

    impl Redirect {
        pub(super) fn drain(self) {
            match self {}
        }
    }

    pub(super) fn take_over(_: Arc<Hub>) -> io::Result<(File, File, Redirect)> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "`-debug_compile_time=stdio` needs a Unix or Windows host; use `-debug_compile_time=PORT` here",
        ))
    }
}
