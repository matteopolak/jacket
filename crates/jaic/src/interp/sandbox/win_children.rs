//! Real child processes for compile-time code the embedder trusts, on a Windows host.
//!
//! The standard library starts a program with `CreateProcessW`, reads its output through named
//! pipes with overlapped `ReadFile` and waits on events. This host answers those calls with the
//! behaviour the library relies on and nothing more: a named pipe is a pair of operating system
//! pipes, a thread fills the buffer an overlapped read is answered from, an event is a flag (or,
//! for a read that has not finished, whether the pipe has something), and a process is a
//! `std::process::Child`.
//!
//! Each child runs in a job object of its own that ends it with everything it started, and is
//! killed when it outlasts `LIMIT`, when a run reads more than `OUTPUT_CAP` bytes from its
//! children, when the host is asked to stop, and when the host is dropped. A program that was
//! not given pipes for its streams writes to nothing.
#![allow(
    unsafe_code,
    reason = "Win32 job objects have no safe wrapper in the standard library"
)]

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};

use super::SandboxHost;
use super::guest::{read_bytes, read_u64, write_bytes, write_u32, write_u64};
use super::symbols::WinFn;
use crate::fxhash::HashMap;
use crate::interp::word_or_zero;

const ERROR_BROKEN_PIPE: u64 = 109;
const ERROR_INSUFFICIENT_BUFFER: u64 = 122;
const ERROR_OPERATION_ABORTED: u64 = 995;
const ERROR_IO_INCOMPLETE: u64 = 996;
const ERROR_IO_PENDING: u64 = 997;
const ERROR_NOT_FOUND: u64 = 1168;
const ERROR_PIPE_CONNECTED: u64 = 535;
const ERROR_INVALID_HANDLE: u64 = 6;
const ERROR_FILE_NOT_FOUND: u64 = 2;

const WAIT_TIMEOUT: u64 = 258;
const WAIT_FAILED: u64 = 0xffff_ffff;
const STILL_ACTIVE: u32 = 259;
const INFINITE: u64 = 0xffff_ffff;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const USE_STD_HANDLES: u32 = 0x100;

/// Handles this host makes are numbered from here, above those of the file layer.
const FIRST_HANDLE: u64 = 0x5000_0000;

/// How long a child may run.
const LIMIT: Duration = Duration::from_secs(5);

/// How many bytes one run may read from its children.
const OUTPUT_CAP: usize = 1 << 20;

/// How long a blocked call waits before it looks at the limits again.
const SLICE: Duration = Duration::from_millis(2);

/// What a thread has read from a child's pipe, until the program asks for it.
#[derive(Default)]
struct Pump {
    state: Mutex<PumpState>,
    arrived: Condvar,
}

#[derive(Default)]
struct PumpState {
    data: VecDeque<u8>,
    done: bool,
}

impl Pump {
    fn ready(&self) -> bool {
        let state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        !state.data.is_empty() || state.done
    }
}

/// Reads a pipe to its end into `pump`, and stops early once the run has read its cap.
fn fill(mut reader: std::io::PipeReader, pump: Arc<Pump>, produced: Arc<AtomicUsize>) {
    let mut buffer = [0_u8; 8192];

    loop {
        if produced.load(Ordering::Relaxed) >= OUTPUT_CAP + 65_536 {
            break;
        }

        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                produced.fetch_add(n, Ordering::Relaxed);
                pump.state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .data
                    .extend(&buffer[..n]);
                pump.arrived.notify_all();
            }
        }
    }

    pump.state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .done = true;
    pump.arrived.notify_all();
}

/// The end of a pipe a child is given.
enum Client {
    Writer(std::io::PipeWriter),
    Reader(std::io::PipeReader),
}

impl Client {
    fn stdio(&self) -> Stdio {
        match self {
            Client::Writer(w) => w.try_clone().map_or_else(|_| Stdio::null(), Stdio::from),
            Client::Reader(r) => r.try_clone().map_or_else(|_| Stdio::null(), Stdio::from),
        }
    }
}

struct Proc {
    child: Child,
    job: OwnedHandle,
    started: Instant,
}

enum Object {
    /// A manual-reset event: whether it is set.
    Event(bool),
    /// The program's end of a pipe it reads from a child.
    Reading {
        pump: Arc<Pump>,
        client: Option<Client>,
    },
    /// The program's end of a pipe it writes to a child.
    Writing {
        writer: std::io::PipeWriter,
        client: Option<Client>,
    },
    /// The child's end of a pipe, opened by name.
    Client(Client),
    Process(Box<Proc>),
    Thread,
    Job(OwnedHandle),
}

/// A read that has not finished: where its bytes go when they come.
struct Pending {
    event: u64,
    pipe: u64,
    buffer: u64,
    length: usize,
    cancelled: bool,
}

/// Everything a host keeps for the children of its program.
#[derive(Default)]
pub(super) struct WinChildren {
    next: u64,
    objects: HashMap<u64, Object>,
    names: HashMap<String, u64>,
    reads: HashMap<u64, Pending>,
    /// Bytes an overlapped write took, by the address of its `OVERLAPPED`.
    written: HashMap<u64, usize>,
    produced: Arc<AtomicUsize>,
    /// Children whose handle the program closed.
    detached: Vec<Proc>,
    last: Option<String>,
    capped: bool,
}

impl WinChildren {
    fn add(&mut self, object: Object) -> u64 {
        self.next = self.next.max(FIRST_HANDLE) + 4;
        self.objects.insert(self.next, object);
        self.next
    }

    fn end(proc: &mut Proc) {
        // SAFETY: the job handle is owned and open.
        unsafe { TerminateJobObject(proc.job.as_raw_handle(), 1) };
        let _ = proc.child.kill();
    }

    fn stop_all(&mut self) {
        for object in self.objects.values_mut() {
            if let Object::Process(proc) = object {
                Self::end(proc);
            }
        }

        for proc in &mut self.detached {
            Self::end(proc);
        }
    }

    /// Ends every child and forgets them.
    pub(super) fn kill_all(&mut self) {
        self.stop_all();

        for object in self.objects.values_mut() {
            if let Object::Process(proc) = object {
                let _ = proc.child.wait();
            }
        }

        for proc in &mut self.detached {
            let _ = proc.child.wait();
        }

        self.detached.clear();
        self.objects.retain(|_, o| !matches!(o, Object::Process(_)));
    }
}

impl Drop for WinChildren {
    fn drop(&mut self) {
        self.kill_all();
    }
}

fn wide(addr: u64) -> String {
    let mut units = Vec::new();
    let mut at = addr;

    while addr != 0 {
        let pair = read_bytes(at, 2);
        let unit = u16::from_le_bytes([pair[0], pair[1]]);

        if unit == 0 {
            break;
        }

        units.push(unit);
        at += 2;
    }

    String::from_utf16_lossy(&units)
}

impl SandboxHost {
    /// The Win32 calls that start and talk to a child, when this host lets code do that. `None`:
    /// not one of them, or not a handle of a child.
    pub(super) fn win_process_call(&mut self, fun: WinFn, args: &[u64]) -> Option<u64> {
        if !self.run_processes {
            return None;
        }

        let arg = |i: usize| word_or_zero(args, i);
        let handle = arg(0);

        Some(match fun {
            WinFn::CreateNamedPipeW => self.win_named_pipe(arg(0), arg(1) as u32),
            WinFn::CreateFileW => {
                let name = wide(arg(0));
                let server = *self.win.names.get(&name)?;
                let client = match self.win.objects.get_mut(&server)? {
                    Object::Reading {
                        client, ..
                    }
                    | Object::Writing {
                        client, ..
                    } => client.take()?,
                    _ => return None,
                };

                self.win.add(Object::Client(client))
            }
            WinFn::ConnectNamedPipe if self.win.objects.contains_key(&handle) => {
                self.win_error(ERROR_PIPE_CONNECTED);
                0
            }
            WinFn::CreateEventW => {
                let set = arg(2) != 0;

                self.win.add(Object::Event(set))
            }
            WinFn::ResetEvent => match self.win.objects.get_mut(&handle) {
                Some(Object::Event(set)) => {
                    *set = false;
                    1
                }
                _ => return None,
            },
            WinFn::CloseHandle if self.win.objects.contains_key(&handle) => {
                match self.win.objects.remove(&handle) {
                    Some(Object::Process(proc)) => self.win.detached.push(*proc),
                    Some(Object::Reading {
                        ..
                    }) => {
                        self.win.names.retain(|_, h| *h != handle);
                    }
                    _ => {}
                }

                1
            }
            WinFn::ReadFile if self.win.objects.contains_key(&handle) => {
                self.win_read(handle, arg(1), arg(2) as u32 as usize, arg(3), arg(4))
            }
            WinFn::WriteFile if self.win.objects.contains_key(&handle) => {
                self.win_write(handle, arg(1), arg(2) as u32 as usize, arg(3), arg(4))
            }
            WinFn::GetOverlappedResult if self.win.objects.contains_key(&handle) => {
                self.win_result(arg(1), arg(2), arg(3) != 0)
            }
            WinFn::CancelIoEx if self.win.objects.contains_key(&handle) => {
                match self.win.reads.get_mut(&arg(1)) {
                    Some(read) => {
                        read.cancelled = true;
                        1
                    }
                    None => {
                        self.win_error(ERROR_NOT_FOUND);
                        0
                    }
                }
            }
            WinFn::InitializeProcThreadAttributeList => {
                // The list is only a place for `UpdateProcThreadAttribute`, which is not needed:
                // the child is given the three handles of the startup record.
                if arg(0) == 0 {
                    write_u64(arg(3), 64);
                    self.win_error(ERROR_INSUFFICIENT_BUFFER);
                    0
                } else {
                    1
                }
            }
            WinFn::UpdateProcThreadAttribute => 1,
            WinFn::DeleteProcThreadAttributeList => 0,
            WinFn::CreateJobObjectA => {
                // SAFETY: no pointers are passed.
                let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };

                if job.is_null() {
                    return Some(0);
                }

                // SAFETY: the call returned a handle this host owns.
                let job = unsafe { OwnedHandle::from_raw_handle(job) };

                self.win.add(Object::Job(job))
            }
            WinFn::SetInformationJobObject => match self.win.objects.get(&handle) {
                Some(Object::Job(job)) => {
                    // SAFETY: the record is the guest's, with the layout the call reads.
                    u64::from(
                        unsafe {
                            SetInformationJobObject(
                                job.as_raw_handle(),
                                arg(1) as i32,
                                arg(2) as *const _,
                                arg(3) as u32,
                            )
                        } != 0,
                    )
                }
                _ => return None,
            },
            WinFn::AssignProcessToJobObject => match self.win.objects.get(&handle) {
                Some(Object::Job(job)) => match self.win.objects.get(&arg(1)) {
                    Some(Object::Process(proc)) => {
                        // SAFETY: both handles are open and owned.
                        u64::from(
                            unsafe {
                                AssignProcessToJobObject(
                                    job.as_raw_handle(),
                                    proc.child.as_raw_handle(),
                                )
                            } != 0,
                        )
                    }
                    _ => return None,
                },
                _ => return None,
            },
            WinFn::CreateProcessW => self.win_spawn(args),
            WinFn::ResumeThread
                if matches!(self.win.objects.get(&handle), Some(Object::Thread)) =>
            {
                0
            }
            WinFn::GetExitCodeProcess => match self.win.objects.get_mut(&handle) {
                Some(Object::Process(proc)) => {
                    let code = match proc.child.try_wait() {
                        Ok(Some(status)) => status.code().map_or(1, |c| c as u32),
                        _ => STILL_ACTIVE,
                    };

                    write_u32(arg(1), code);
                    1
                }
                _ => return None,
            },
            WinFn::TerminateProcess => match self.win.objects.get_mut(&handle) {
                Some(Object::Process(proc)) => {
                    WinChildren::end(proc);
                    1
                }
                _ => return None,
            },
            WinFn::WaitForSingleObject if self.win.objects.contains_key(&handle) => {
                self.win_wait(&[handle], arg(1))
            }
            WinFn::WaitForMultipleObjects => {
                let count = arg(0) as u32 as usize;
                let handles: Vec<u64> = (0..count)
                    .map(|i| read_u64(arg(1) + 8 * i as u64))
                    .collect();

                if !handles.iter().all(|h| self.win.objects.contains_key(h)) {
                    return None;
                }

                self.win_wait(&handles, arg(3))
            }
            WinFn::GetCurrentProcessId => u64::from(std::process::id()),
            _ => return None,
        })
    }

    pub(super) fn win_last_command(&self) -> Option<String> {
        self.win.last.clone()
    }

    fn win_error(&mut self, code: u64) {
        self.windows.last_error = code;
    }

    fn win_named_pipe(&mut self, name: u64, mode: u32) -> u64 {
        let Ok((reader, writer)) = std::io::pipe() else {
            self.win_error(ERROR_FILE_NOT_FOUND);
            return u64::MAX;
        };
        let name = wide(name);
        let handle = if mode & 3 == 1 {
            // The program reads what the child writes.
            let pump = Arc::new(Pump::default());
            let (pump_in, produced) = (pump.clone(), self.win.produced.clone());

            std::thread::spawn(move || fill(reader, pump_in, produced));
            self.win.add(Object::Reading {
                pump,
                client: Some(Client::Writer(writer)),
            })
        } else {
            self.win.add(Object::Writing {
                writer,
                client: Some(Client::Reader(reader)),
            })
        };

        self.win.names.insert(name, handle);
        handle
    }

    fn win_read(
        &mut self,
        handle: u64,
        buffer: u64,
        length: usize,
        done: u64,
        overlapped: u64,
    ) -> u64 {
        let Some(Object::Reading {
            pump, ..
        }) = self.win.objects.get(&handle)
        else {
            self.win_error(ERROR_INVALID_HANDLE);
            return 0;
        };
        let pump = pump.clone();
        let taken = take(&pump, buffer, length);

        match taken {
            Taken::Bytes(n) => {
                self.win.written.insert(overlapped, n);

                if done != 0 {
                    write_u32(done, n as u32);
                }

                1
            }
            Taken::Ended => {
                self.win_error(ERROR_BROKEN_PIPE);
                0
            }
            Taken::Nothing => {
                let event = if overlapped == 0 {
                    0
                } else {
                    read_u64(overlapped + 24)
                };

                if let Some(Object::Event(set)) = self.win.objects.get_mut(&event) {
                    *set = false;
                }

                self.win.reads.insert(
                    overlapped,
                    Pending {
                        event,
                        pipe: handle,
                        buffer,
                        length,
                        cancelled: false,
                    },
                );
                self.win_error(ERROR_IO_PENDING);
                0
            }
        }
    }

    fn win_write(
        &mut self,
        handle: u64,
        from: u64,
        length: usize,
        done: u64,
        overlapped: u64,
    ) -> u64 {
        let bytes = read_bytes(from, length);
        let Some(Object::Writing {
            writer, ..
        }) = self.win.objects.get_mut(&handle)
        else {
            self.win_error(ERROR_INVALID_HANDLE);
            return 0;
        };

        if writer.write_all(&bytes).is_err() {
            self.win_error(ERROR_BROKEN_PIPE);
            return 0;
        }

        self.win.written.insert(overlapped, length);

        if done != 0 {
            write_u32(done, length as u32);
        }

        1
    }

    fn win_result(&mut self, overlapped: u64, done: u64, wait: bool) -> u64 {
        if let Some(n) = self.win.written.remove(&overlapped) {
            write_u32(done, n as u32);
            return 1;
        }

        loop {
            let stopped = self.win_enforce();
            let Some(read) = self.win.reads.get(&overlapped) else {
                self.win_error(ERROR_NOT_FOUND);
                return 0;
            };
            let (pipe, buffer, length, cancelled, event) = (
                read.pipe,
                read.buffer,
                read.length,
                read.cancelled,
                read.event,
            );
            let pump = match self.win.objects.get(&pipe) {
                Some(Object::Reading {
                    pump, ..
                }) => pump.clone(),
                _ => {
                    self.win.reads.remove(&overlapped);
                    self.win_error(ERROR_INVALID_HANDLE);

                    return 0;
                }
            };

            match take(&pump, buffer, length) {
                Taken::Bytes(n) => {
                    self.win.reads.remove(&overlapped);
                    self.win_signal(event);
                    write_u32(done, n as u32);

                    return 1;
                }
                Taken::Ended => {
                    self.win.reads.remove(&overlapped);
                    self.win_signal(event);
                    self.win_error(ERROR_BROKEN_PIPE);

                    return 0;
                }
                Taken::Nothing if cancelled || stopped => {
                    self.win.reads.remove(&overlapped);
                    self.win_signal(event);
                    self.win_error(ERROR_OPERATION_ABORTED);

                    return 0;
                }
                Taken::Nothing if !wait => {
                    self.win_error(ERROR_IO_INCOMPLETE);
                    return 0;
                }
                Taken::Nothing => {
                    let state = pump
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);

                    let _ = pump
                        .arrived
                        .wait_timeout_while(state, SLICE, |s| s.data.is_empty() && !s.done);
                }
            }
        }
    }

    fn win_signal(&mut self, event: u64) {
        if let Some(Object::Event(set)) = self.win.objects.get_mut(&event) {
            *set = true;
        }
    }

    fn win_ready(&mut self, handle: u64) -> bool {
        match self.win.objects.get_mut(&handle) {
            Some(Object::Process(proc)) => matches!(proc.child.try_wait(), Ok(Some(_))),
            Some(Object::Event(set)) if *set => true,
            Some(Object::Event(_)) => self.win.reads.values().any(|read| {
                read.event == handle
                    && (read.cancelled
                        || matches!(
                            self.win.objects.get(&read.pipe),
                            Some(Object::Reading { pump, .. }) if pump.ready()
                        ))
            }),
            _ => true,
        }
    }

    fn win_wait(&mut self, handles: &[u64], milliseconds: u64) -> u64 {
        let started = Instant::now();

        loop {
            let stopped = self.win_enforce();

            for (i, &handle) in handles.iter().enumerate() {
                if self.win_ready(handle) {
                    return i as u64;
                }
            }

            if stopped {
                return WAIT_FAILED;
            }

            if milliseconds != INFINITE && started.elapsed() >= Duration::from_millis(milliseconds)
            {
                return WAIT_TIMEOUT;
            }

            std::thread::sleep(SLICE);
        }
    }

    /// Kills the children that ran too long, and all of them once the host is asked to stop or
    /// the run has read its cap. Returns whether the host was asked to stop.
    fn win_enforce(&mut self) -> bool {
        let stopped = super::Host::stop_requested(self);
        let over = self.win.produced.load(Ordering::Relaxed) >= OUTPUT_CAP;

        if over && !self.win.capped {
            self.win.capped = true;
            self.effects.capped += 1;
        }

        let mut late = false;

        for object in self.win.objects.values_mut() {
            if let Object::Process(proc) = object
                && (stopped || over || proc.started.elapsed() >= LIMIT)
            {
                late |=
                    !over && !stopped && proc.child.try_wait().is_ok_and(|status| status.is_none());
                WinChildren::end(proc);
            }
        }

        if late {
            self.effects.timed_out += 1;
        }

        stopped
    }

    fn win_spawn(&mut self, args: &[u64]) -> u64 {
        let arg = |i: usize| word_or_zero(args, i);
        let line = wide(if arg(1) != 0 {
            arg(1)
        } else {
            arg(0)
        });
        let line = line.trim();
        let (program, rest) = match line.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => line.split_once(' ').unwrap_or((line, "")),
        };
        let mut command = Command::new(program);
        let directory = wide(arg(7));

        command.raw_arg(rest.trim());
        command.creation_flags(CREATE_NO_WINDOW);
        command.current_dir(if directory.is_empty() {
            super::host_path(&self.cwd).into_owned()
        } else {
            std::path::PathBuf::from(directory)
        });

        let info = arg(8);
        let flags = read_bytes(info + 60, 4);
        let uses_pipes =
            u32::from_le_bytes([flags[0], flags[1], flags[2], flags[3]]) & USE_STD_HANDLES != 0;
        let stream = |host: &Self, offset: u64| -> Stdio {
            if !uses_pipes {
                return Stdio::null();
            }

            match host.win.objects.get(&read_u64(info + offset)) {
                Some(Object::Client(client)) => client.stdio(),
                _ => Stdio::null(),
            }
        };

        command
            .stdin(stream(self, 80))
            .stdout(stream(self, 88))
            .stderr(stream(self, 96));

        let child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                self.win_error(e.raw_os_error().map_or(ERROR_FILE_NOT_FOUND, |c| c as u64));
                return 0;
            }
        };
        // SAFETY: no pointers are passed.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };

        if job.is_null() {
            return 0;
        }

        // SAFETY: the call returned a handle this host owns.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        // SAFETY: the record is plain data that is valid all zero.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };

        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        // SAFETY: the record is initialised and the handles are open.
        unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            );
            AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle());
        }

        let id = child.id();

        self.effects.spawned += 1;
        self.win.last = Some(line.to_owned());

        let process = self.win.add(Object::Process(Box::new(Proc {
            child,
            job,
            started: Instant::now(),
        })));
        let thread = self.win.add(Object::Thread);
        let out = arg(9);

        write_bytes(out, &process.to_le_bytes());
        write_bytes(out + 8, &thread.to_le_bytes());
        write_u32(out + 16, id);
        write_u32(out + 20, id);
        1
    }
}

enum Taken {
    Bytes(usize),
    Ended,
    Nothing,
}

/// Moves what the pump holds, at most `length` bytes, to the guest's `buffer`.
fn take(pump: &Pump, buffer: u64, length: usize) -> Taken {
    let mut state = pump
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    if state.data.is_empty() {
        return if state.done {
            Taken::Ended
        } else {
            Taken::Nothing
        };
    }

    let n = length.min(state.data.len());
    let bytes: Vec<u8> = state.data.drain(..n).collect();

    write_bytes(buffer, &bytes);
    Taken::Bytes(n)
}
