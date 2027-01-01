//! Real child processes for compile-time code the embedder trusts (the language server in a
//! trusted workspace).
//!
//! The standard library starts a program with `posix_spawnp` and talks to it through pipes. This
//! host answers those calls by starting the program for real, on descriptors of its own: the
//! guest sees numbers from the same counter as its files, and the pipe ends behind them stay
//! here. Nothing is forked, so the host process is never copied.
//!
//! A child lives only as long as the host: it is killed when it outlasts `LIMIT`, when the
//! output a run reads grows past `OUTPUT_CAP`, when the host is asked to stop, and when the host
//! is dropped. A program that was not given a pipe for a stream writes to nothing.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags};
use rustix::io::FdFlags;

use super::guest::{read_u64, read_uint, read_word, write_i32, write_u64, write_uint};
use super::{LibcFn, SandboxHost, cstr, read_bytes, write_bytes};
use crate::fxhash::HashMap;
use crate::interp::errno::Errno;
use crate::interp::files::{Fd, Files};


const POLLIN: i16 = 0x1;
const POLLOUT: i16 = 0x4;
const POLLERR: i16 = 0x8;
const POLLHUP: i16 = 0x10;
const POLLNVAL: i16 = 0x20;

const F_GETFL: u64 = 3;
const F_SETFL: u64 = 4;

const WNOHANG: u64 = 1;

/// How long a blocked call waits before it looks at the limits again.
const SLICE: Duration = Duration::from_millis(10);

/// How long a child may run.
const LIMIT: Duration = Duration::from_secs(5);

/// How many bytes one run may read from its children.
const OUTPUT_CAP: usize = 1 << 20;

/// What the guest can ask a child's file actions to do before the program starts.
enum Action {
    Dup2(i32, i32),
    Chdir(String),
}

struct Live {
    child: Child,
    started: Instant,
}

impl Live {
    /// Kills the child and everything it started: the programs a shell runs are its children,
    /// and one left running would hold the pipes open. A child leads a process group of its own.
    fn end(&mut self) {
        let group = i32::try_from(self.child.id())
            .ok()
            .and_then(rustix::process::Pid::from_raw);

        if let Some(group) = group {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }

        let _ = self.child.kill();
    }
}

/// One end of a pipe to or from a child.
struct PipeEnd {
    fd: OwnedFd,
    nonblocking: bool,
}

/// Everything a host keeps for the children of its program.
#[derive(Default)]
pub(super) struct Children {
    live: BTreeMap<i64, Live>,
    pipes: HashMap<i64, PipeEnd>,
    actions: HashMap<u64, Vec<Action>>,
    next_actions: u64,
    /// The `environ` the guest sees: a null pointer, because children inherit the real one.
    environment: u64,
    output: usize,
    /// The command line of the last program started.
    pub(super) last_command: Option<String>,
}

impl Children {
    /// Ends every child that still runs; each stays known until its end is collected.
    fn stop_all(&mut self) {
        for live in self.live.values_mut() {
            live.end();
        }
    }

    /// Ends every child and forgets it.
    pub(super) fn kill_all(&mut self) {
        self.stop_all();

        for live in self.live.values_mut() {
            let _ = live.child.wait();
        }

        self.live.clear();
    }
}

impl Drop for Children {
    fn drop(&mut self) {
        self.kill_all();
    }
}

/// What a blocked call found out.
enum Ready {
    Yes,
    No,
    Stopped,
}

impl SandboxHost {
    /// The calls that start and talk to a child, when this host lets code do that. `None`: not
    /// one of them, or not a descriptor of a child.
    pub(super) fn child_call(&mut self, fun: LibcFn, arg: impl Fn(usize) -> u64) -> Option<u64> {
        if !self.run_processes {
            return None;
        }

        Some(match fun {
            LibcFn::Pipe => self.make_pipe(arg(0), false),
            LibcFn::Pipe2 => self.make_pipe(arg(0), arg(1) & self.nonblock_flag() != 0),
            LibcFn::Fcntl | LibcFn::FcntlTime64 => {
                let fd = arg(0) as i32 as i64;
                let flag = self.nonblock_flag();

                if let Some(end) = self.children.pipes.get_mut(&fd) {
                    match arg(1) {
                        F_GETFL => u64::from(end.nonblocking) * flag,
                        F_SETFL => {
                            end.nonblocking = arg(2) & flag != 0;
                            0
                        }
                        _ => 0,
                    }
                } else if self.files.is_open(Fd(fd as i32)) {
                    // A flag the sandbox has no use for (`FD_CLOEXEC`, `O_NONBLOCK` on a file).
                    0
                } else {
                    self.set_errno(Errno::BADF)
                }
            }
            LibcFn::Close if self.children.pipes.contains_key(&(arg(0) as i32 as i64)) => {
                self.children.pipes.remove(&(arg(0) as i32 as i64));
                0
            }
            LibcFn::Read if self.children.pipes.contains_key(&(arg(0) as i32 as i64)) => {
                self.read_pipe(arg(0) as i32 as i64, arg(1), arg(2) as usize)
            }
            LibcFn::Write if self.children.pipes.contains_key(&(arg(0) as i32 as i64)) => {
                self.write_pipe(arg(0) as i32 as i64, arg(1), arg(2) as usize)
            }
            LibcFn::Poll => self.poll(arg(0), arg(1) as usize, arg(2) as i32),
            LibcFn::PosixSpawnFileActionsInit => {
                self.children.next_actions += 1;
                self.children
                    .actions
                    .insert(self.children.next_actions, Vec::new());
                write_u64(arg(0), self.children.next_actions);
                0
            }
            LibcFn::PosixSpawnFileActionsDestroy => {
                self.children.actions.remove(&read_u64(arg(0)));
                0
            }
            LibcFn::PosixSpawnFileActionsAdddup2 => {
                self.add_action(arg(0), Action::Dup2(arg(1) as i32, arg(2) as i32))
            }
            // Every descriptor of the guest is already closed in a child: they are not inherited.
            LibcFn::PosixSpawnFileActionsAddclose => 0,
            LibcFn::PosixSpawnFileActionsAddchdir | LibcFn::PosixSpawnFileActionsAddchdirNp => {
                self.add_action(arg(0), Action::Chdir(cstr(arg(1))))
            }
            LibcFn::PosixSpawn | LibcFn::PosixSpawnp => {
                let search = fun == LibcFn::PosixSpawnp;

                self.spawn(search, arg(0), arg(1), arg(2), arg(4), arg(5))
            }
            LibcFn::Waitpid => self.wait(arg(0) as i32 as i64, arg(1), arg(2)),
            LibcFn::Kill => self.signal(arg(0) as i32 as i64, arg(1) as i32),
            // The compiler's own exit is not the program's: nothing runs at it.
            LibcFn::Atexit => 0,
            LibcFn::NsGetEnviron => self.environment_cell(),
            _ => return None,
        })
    }

    /// The address of the variable `environ` (or what `_NSGetEnviron` points to): a cell holding
    /// a null pointer.
    pub(super) fn environment_variable(&mut self, symbol: &str) -> Option<u64> {
        (self.run_processes && symbol == "environ").then(|| self.environment_cell())
    }

    fn environment_cell(&mut self) -> u64 {
        if self.children.environment == 0 {
            self.children.environment = self.alloc(8);
        }

        self.children.environment
    }

    fn nonblock_flag(&self) -> u64 {
        if self.darwin_files {
            0x4
        } else {
            0x800
        }
    }

    fn make_pipe(&mut self, out: u64, nonblocking: bool) -> u64 {
        let Ok((read, write)) = rustix::pipe::pipe() else {
            return self.set_errno(Errno::PERM);
        };

        for end in [&read, &write] {
            if rustix::io::fcntl_setfd(end, FdFlags::CLOEXEC).is_err() {
                return self.set_errno(Errno::PERM);
            }
        }

        let fds = [self.new_descriptor(), self.new_descriptor()];

        for (fd, end) in fds.into_iter().zip([read, write]) {
            self.children.pipes.insert(
                fd,
                PipeEnd {
                    fd: end,
                    nonblocking,
                },
            );
        }

        write_i32(out, fds[0] as i32);
        write_i32(out + 4, fds[1] as i32);
        0
    }

    fn new_descriptor(&mut self) -> i64 {
        i64::from(self.files.reserve().0)
    }

    fn add_action(&mut self, handle: u64, action: Action) -> u64 {
        match self.children.actions.get_mut(&read_u64(handle)) {
            Some(list) => {
                list.push(action);
                0
            }
            None => Errno::INVAL.returned(),
        }
    }

    /// `posix_spawn(pid, path, actions, attributes, argv, environment)`, and with `search`
    /// `posix_spawnp`: the error number, or 0 with the child's id at `pid`.
    fn spawn(
        &mut self,
        search: bool,
        pid: u64,
        program: u64,
        actions: u64,
        argv: u64,
        envp: u64,
    ) -> u64 {
        let argv = self.read_argv(argv);
        let mut program = os_string(program);

        // A name without a slash is a file of the working directory unless the call searches
        // `PATH` for it.
        if !search && !program.as_bytes().contains(&b'/') {
            let mut path = OsString::from("./");

            path.push(&program);
            program = path;
        }

        let mut command = Command::new(&program);

        if let Some(first) = argv.first() {
            command.arg0(first);
        }

        command.args(argv.iter().skip(1));
        // The program does not see the environment its children inherit (`environ` is null),
        // so what it passes is set on top of it.
        let environment = self.read_argv(envp);

        command.envs(environment.iter().filter_map(|entry| {
            let bytes = entry.as_bytes();
            let at = bytes.iter().position(|&byte| byte == b'=')?;

            Some((
                OsStr::from_bytes(&bytes[..at]),
                OsStr::from_bytes(&bytes[at + 1..]),
            ))
        }));
        command.current_dir(super::host_path(self.files.cwd()));
        command.process_group(0);

        let mut streams = [Stdio::null(), Stdio::null(), Stdio::null()];
        let list = self
            .children
            .actions
            .get(&read_u64(actions))
            .map_or_default(Vec::as_slice);

        for action in list {
            match action {
                Action::Dup2(from, to @ 0..=2) => {
                    streams[*to as usize] = self
                        .children
                        .pipes
                        .get(&i64::from(*from))
                        .and_then(|end| end.fd.try_clone().ok())
                        .map_or_else(Stdio::null, Stdio::from);
                }
                Action::Dup2(..) => {}
                Action::Chdir(path) => {
                    let path = super::absolute(self.files.cwd(), path);

                    command.current_dir(super::host_path(&path));
                }
            }
        }

        let [input, output, error] = streams;

        command.stdin(input).stdout(output).stderr(error);

        let line = argv.join(OsStr::new(" ")).to_string_lossy().into_owned();

        match command.spawn() {
            Ok(child) => {
                let id = i64::from(child.id());

                self.effects.spawned += 1;
                self.children.last_command = Some(line);
                self.children.live.insert(
                    id,
                    Live {
                        child,
                        started: Instant::now(),
                    },
                );
                write_i32(pid, id as i32);
                0
            }
            Err(e) => match e.kind() {
                std::io::ErrorKind::NotFound => Errno::NOENT.returned(),
                std::io::ErrorKind::PermissionDenied => Errno::ACCES.returned(),
                _ => Errno::PERM.returned(),
            },
        }
    }

    fn read_argv(&self, mut at: u64) -> Vec<OsString> {
        let mut argv = Vec::new();
        let width = u64::from(super::guest::layout().pointer_size);

        while at != 0 {
            let text = read_word(at);

            if text == 0 {
                break;
            }

            argv.push(os_string(text));
            at += width;
        }

        argv
    }

    /// Kills the children that ran too long, and all of them once the host is asked to stop.
    /// Returns whether it was asked to.
    fn enforce_limits(&mut self) -> bool {
        let limit = LIMIT;
        let stopped = super::Host::stop_requested(self);
        let mut late = false;

        for live in self.children.live.values_mut() {
            if stopped || live.started.elapsed() >= limit {
                late |= live.child.try_wait().is_ok_and(|status| status.is_none());
                live.end();
            }
        }

        if late && !stopped {
            self.effects.timed_out += 1;
        }

        stopped
    }

    fn wait(&mut self, pid: i64, status: u64, options: u64) -> u64 {
        loop {
            let stopped = self.enforce_limits();
            let Some(live) = self.children.live.get_mut(&pid) else {
                return self.set_errno(Errno::CHILD);
            };

            match live.child.try_wait() {
                Ok(Some(done)) => {
                    self.children.live.remove(&pid);

                    if status != 0 {
                        write_i32(status, done.into_raw());
                    }

                    return pid as u64;
                }
                Ok(None) if options & WNOHANG != 0 => {
                    // Whoever polls for a child's end is waiting for it: let it run.
                    std::thread::sleep(Duration::from_millis(1));
                    return 0;
                }
                Ok(None) if stopped => return self.set_errno(Errno::INTR),
                Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                Err(_) => return self.set_errno(Errno::CHILD),
            }
        }
    }

    fn signal(&mut self, pid: i64, signal: i32) -> u64 {
        if !self.children.live.contains_key(&pid) {
            return self.set_errno(Errno::SRCH);
        }

        if signal == 0 {
            return 0;
        }

        let sent = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .zip(rustix::process::Signal::from_named_raw(signal))
            .is_some_and(|(pid, signal)| rustix::process::kill_process(pid, signal).is_ok());

        if sent {
            0
        } else {
            self.set_errno(Errno::INVAL)
        }
    }

    /// Waits up to `timeout` for `events` on a pipe end of a child.
    fn pipe_ready(&mut self, fd: i64, events: PollFlags, timeout: Option<Duration>) -> Ready {
        let started = Instant::now();

        loop {
            let stopped = self.enforce_limits();
            let Some(end) = self.children.pipes.get(&fd) else {
                return Ready::No;
            };
            let slice = timeout.map_or(SLICE, |t| t.saturating_sub(started.elapsed()).min(SLICE));
            let mut fds = [PollFd::from_borrowed_fd(end.fd.as_fd(), events)];
            let wait = rustix::fs::Timespec {
                tv_sec: 0,
                tv_nsec: slice.as_nanos() as _,
            };

            if rustix::event::poll(&mut fds, Some(&wait)).is_ok_and(|ready| ready > 0) {
                return Ready::Yes;
            }

            if stopped {
                return Ready::Stopped;
            }

            if timeout.is_some_and(|t| started.elapsed() >= t) {
                return Ready::No;
            }
        }
    }

    fn read_pipe(&mut self, fd: i64, out: u64, count: usize) -> u64 {
        if self.children.pipes[&fd].nonblocking {
            match self.pipe_ready(fd, PollFlags::IN, Some(Duration::ZERO)) {
                Ready::Yes => {}
                Ready::No => return self.set_errno(Errno::AGAIN),
                Ready::Stopped => return 0,
            }
        } else if matches!(self.pipe_ready(fd, PollFlags::IN, None), Ready::Stopped) {
            return 0;
        }

        let cap = OUTPUT_CAP;

        if self.children.output >= cap {
            return 0;
        }

        let mut buffer = vec![0; count.min(1 << 16).min(cap - self.children.output)];
        let Ok(n) = rustix::io::read(&self.children.pipes[&fd].fd, &mut buffer) else {
            return self.set_errno(Errno::INVAL);
        };

        write_bytes(out, &buffer[..n]);
        self.children.output += n;

        if self.children.output >= cap {
            self.effects.capped += 1;
            self.children.stop_all();
        }

        n as u64
    }

    fn write_pipe(&mut self, fd: i64, from: u64, count: usize) -> u64 {
        if !matches!(self.pipe_ready(fd, PollFlags::OUT, None), Ready::Yes) {
            return self.set_errno(Errno::PIPE);
        }

        let bytes = read_bytes(from, count.min(1 << 16));

        match rustix::io::write(&self.children.pipes[&fd].fd, &bytes) {
            Ok(n) => n as u64,
            Err(_) => self.set_errno(Errno::PIPE),
        }
    }

    /// `poll(fds, count, timeout_ms)`. Pipes of children are polled for real; files are always
    /// ready; with nothing to wait on, waiting only moves the virtual clock.
    fn poll(&mut self, fds: u64, count: usize, timeout: i32) -> u64 {
        // struct pollfd { int fd; short events; short revents; }
        let entry = |i: usize| fds + 8 * i as u64;
        let wanted: Vec<(i32, i16)> = (0..count)
            .map(|i| (read_i32(entry(i)), read_i16(entry(i) + 4)))
            .collect();
        let started = Instant::now();
        let wait = (timeout >= 0).then(|| Duration::from_millis(timeout as u64));

        loop {
            let stopped = self.enforce_limits();
            let mut revents = vec![0i16; count];
            let mut ready = 0;
            let mut real = Vec::new();

            for (i, &(fd, events)) in wanted.iter().enumerate() {
                if fd < 0 {
                    continue;
                }

                let fd = i64::from(fd);

                if self.children.pipes.contains_key(&fd) {
                    real.push((i, fd, events));
                } else if self.files.is_open(Fd(fd as i32)) {
                    revents[i] = events & (POLLIN | POLLOUT);
                } else {
                    revents[i] = POLLNVAL;
                }

                ready += usize::from(revents[i] != 0);
            }

            let left = wait.map(|w| w.saturating_sub(started.elapsed()));
            let slice = if ready > 0 {
                Duration::ZERO
            } else {
                left.map_or(SLICE, |l| l.min(SLICE))
            };

            if real.is_empty() && self.children.live.is_empty() {
                // Nothing to wait for: sleeping is only the virtual clock moving.
                if ready == 0
                    && let Some(w) = wait
                {
                    self.clock_ns = self.clock_ns.saturating_add(w.as_nanos() as u64);
                }

                return self.finish_poll(fds, &revents, ready);
            }

            let mut polled: Vec<PollFd<'_>> = real
                .iter()
                .map(|&(_, fd, events)| {
                    let mut flags = PollFlags::empty();

                    if events & POLLIN != 0 {
                        flags |= PollFlags::IN;
                    }

                    if events & POLLOUT != 0 {
                        flags |= PollFlags::OUT;
                    }

                    PollFd::from_borrowed_fd(self.children.pipes[&fd].fd.as_fd(), flags)
                })
                .collect();
            let timespec = rustix::fs::Timespec {
                tv_sec: 0,
                tv_nsec: slice.as_nanos() as _,
            };

            if polled.is_empty() {
                std::thread::sleep(slice);
            } else {
                let _ = rustix::event::poll(&mut polled, Some(&timespec));
            }

            for (&(i, ..), done) in real.iter().zip(&polled) {
                let found = done.revents();
                let mut bits = 0;

                if found.contains(PollFlags::IN) {
                    bits |= POLLIN;
                }

                if found.contains(PollFlags::OUT) {
                    bits |= POLLOUT;
                }

                if found.contains(PollFlags::ERR) {
                    bits |= POLLERR;
                }

                if found.contains(PollFlags::HUP) {
                    bits |= POLLHUP;
                }

                revents[i] = bits;
                ready += usize::from(bits != 0);
            }

            let over = wait.is_some_and(|w| started.elapsed() >= w);

            if ready > 0 || over || stopped {
                return self.finish_poll(fds, &revents, ready);
            }
        }
    }

    fn finish_poll(&mut self, fds: u64, revents: &[i16], ready: usize) -> u64 {
        for (i, &bits) in revents.iter().enumerate() {
            write_i16(fds + 8 * i as u64 + 6, bits);
        }

        ready as u64
    }
}

/// The string at `addr`, byte for byte.
fn os_string(addr: u64) -> OsString {
    OsString::from_vec(super::cbytes(addr))
}

fn read_i32(addr: u64) -> i32 {
    read_uint(addr, 4) as u32 as i32
}

fn read_i16(addr: u64) -> i16 {
    read_uint(addr, 2) as u16 as i16
}

fn write_i16(addr: u64, value: i16) {
    write_uint(addr, 2, u64::from(value as u16));
}

impl SandboxHost {
    /// How the last program a run started was spelled, for the editor to say what ran.
    pub(super) fn last_command(&self) -> Option<&str> {
        self.children.last_command.as_deref()
    }
}
