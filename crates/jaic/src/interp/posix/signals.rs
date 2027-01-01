//! Signal numbers and `sigset_t` for a program built for another POSIX OS than the host's.
//! Sets are built in the program's layout; masks and signals sent are translated by name.
//! Installing handlers is not answered: the host would call into the interpreter.
// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]

use std::ffi::c_int;

use super::native::NativePosix;
use super::{Libraries, PosixAbi};
use crate::interp::errno::{Errno, HostErrno};
use crate::interp::params::GuestAddr;
use crate::interp::sandbox::guest::{fill, read_uint, write_uint};
use crate::interp::signals::{Fails, SignalCall, SignalRequest};

/// A signal: its name, then Linux's (and bionic's) and macOS's numbers for it.
pub(super) const SIGNALS: &[(&str, u64, u64)] = &[
    ("SIGHUP", 1, 1),
    ("SIGINT", 2, 2),
    ("SIGQUIT", 3, 3),
    ("SIGILL", 4, 4),
    ("SIGTRAP", 5, 5),
    ("SIGABRT", 6, 6),
    ("SIGBUS", 7, 10),
    ("SIGFPE", 8, 8),
    ("SIGKILL", 9, 9),
    ("SIGUSR1", 10, 30),
    ("SIGSEGV", 11, 11),
    ("SIGUSR2", 12, 31),
    ("SIGPIPE", 13, 13),
    ("SIGALRM", 14, 14),
    ("SIGTERM", 15, 15),
    ("SIGCHLD", 17, 20),
    ("SIGCONT", 18, 19),
    ("SIGSTOP", 19, 17),
    ("SIGTSTP", 20, 18),
    ("SIGTTIN", 21, 21),
    ("SIGTTOU", 22, 22),
    ("SIGURG", 23, 16),
    ("SIGXCPU", 24, 24),
    ("SIGXFSZ", 25, 25),
    ("SIGVTALRM", 26, 26),
    ("SIGPROF", 27, 27),
    ("SIGWINCH", 28, 28),
    ("SIGIO", 29, 23),
    ("SIGSYS", 31, 12),
];

/// How a new mask applies: the name, Linux's number and macOS's.
pub(super) const MASK_HOW: &[(&str, u64, u64)] = &[
    ("SIG_BLOCK", 0, 1),
    ("SIG_UNBLOCK", 1, 2),
    ("SIG_SETMASK", 2, 3),
];

/// The number the other library has for `number` of the first, in a table of
/// `(name, linux, darwin)`.
fn translate(table: &[(&str, u64, u64)], from: PosixAbi, to: PosixAbi, number: u64) -> Option<u64> {
    let pick = |abi: PosixAbi, &(_, linux, darwin): &(&str, u64, u64)| {
        if abi.darwin() {
            darwin
        } else {
            linux
        }
    };

    table
        .iter()
        .find(|entry| pick(from, entry) == number)
        .map(|entry| pick(to, entry))
}

impl Libraries {
    /// The host's number for the program's signal `number`; 0, which only asks whether a
    /// process exists, is 0.
    pub(super) fn host_signal(self, number: u64) -> Option<u64> {
        if number == 0 {
            return Some(0);
        }

        translate(SIGNALS, self.target, self.host, number)
    }
}

/// For the sandbox's supervised children, which are the host's processes.
impl PosixAbi {
    /// The host's number for this system's signal `number`; 0, which only asks whether a
    /// process exists, is 0.
    pub(in crate::interp) fn signal_on_host(self, number: u64) -> Option<u64> {
        let host = PosixAbi::host()?;

        Libraries {
            target: self,
            host,
        }
        .host_signal(number)
    }

    /// This system's number for the host's signal `number`, or the number itself for one
    /// without a name in both.
    pub(in crate::interp) fn signal_of_host(self, number: u64) -> u64 {
        PosixAbi::host()
            .and_then(|host| translate(SIGNALS, host, self, number))
            .unwrap_or(number)
    }
}

impl PosixAbi {
    /// The bytes of a `sigset_t`, and of the words its bits are in.
    pub(super) fn sigset(self) -> (usize, u8) {
        match (self.darwin(), self.bionic()) {
            (true, _) => (4, 4),
            (_, true) => (8, 8),
            _ => (128, 8),
        }
    }
}

/// A host `sigset_t`, at least as large as any host's.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub(super) struct HostSet([u64; 16]);

unsafe extern "C" {
    fn sigemptyset(set: *mut HostSet) -> c_int;
    fn sigaddset(set: *mut HostSet, signal: c_int) -> c_int;
    fn sigismember(set: *const HostSet, signal: c_int) -> c_int;
    fn pthread_sigmask(how: c_int, set: *const HostSet, old: *mut HostSet) -> c_int;
    fn sigpending(set: *mut HostSet) -> c_int;
    fn sigwait(set: *const HostSet, signal: *mut c_int) -> c_int;
    fn kill(process: c_int, signal: c_int) -> c_int;
    fn raise(signal: c_int) -> c_int;
}

/// The word of the program's set at `set` holding `signal`, and the signal's bit in it.
fn bit(abi: PosixAbi, set: u64, signal: u64) -> Option<(u64, u8, u64)> {
    let (size, word) = abi.sigset();
    let index = signal.checked_sub(1)?;

    if index >= 64.min(size as u64 * 8) {
        return None;
    }

    let bits = u64::from(word) * 8;

    Some((
        set + index / bits * u64::from(word),
        word,
        1 << (index % bits),
    ))
}

fn has(abi: PosixAbi, set: u64, signal: u64) -> bool {
    bit(abi, set, signal).is_some_and(|(at, width, mask)| read_uint(at, width) & mask != 0)
}

fn add(abi: PosixAbi, set: u64, signal: u64) -> bool {
    let Some((at, width, mask)) = bit(abi, set, signal) else {
        return false;
    };

    write_uint(at, width, read_uint(at, width) | mask);
    true
}

/// The host's set of the signals the program's set at `set` holds.
pub(super) fn host_set(libraries: Libraries, set: u64) -> HostSet {
    let mut host = HostSet([0; 16]);

    // SAFETY: `host` is a writable set of the host's size or more.
    unsafe { sigemptyset(&raw mut host) };

    for &(_, linux, darwin) in SIGNALS {
        let pick = |abi: PosixAbi| {
            if abi.darwin() {
                darwin
            } else {
                linux
            }
        };

        if has(libraries.target, set, pick(libraries.target)) {
            // SAFETY: as above.
            unsafe { sigaddset(&raw mut host, pick(libraries.host) as c_int) };
        }
    }

    host
}

/// Fill the program's set at `out` with the signals of the host's `set`.
fn write_set(libraries: Libraries, set: &HostSet, out: u64) {
    fill(out, 0, libraries.target.sigset().0);

    for &(_, linux, darwin) in SIGNALS {
        let pick = |abi: PosixAbi| {
            if abi.darwin() {
                darwin
            } else {
                linux
            }
        };

        // SAFETY: `set` is a set the host's library filled.
        if unsafe { sigismember(set, pick(libraries.host) as c_int) } == 1 {
            add(libraries.target, out, pick(libraries.target));
        }
    }
}

impl NativePosix {
    /// Performs `call` with the host's signals. `None`: a number with no name in both.
    pub(super) fn signal(
        &mut self,
        libraries: Libraries,
        call: SignalCall,
        args: &[u64],
    ) -> Option<u64> {
        let (request, fails) = call.read(args);

        Some(match perform(libraries, request)? {
            Ok(value) => value,
            Err(error) => match fails {
                Fails::Returned => u64::from(libraries.to_target(error).0),
                Fails::MinusOne => self.fail(libraries, error),
            },
        })
    }
}

fn perform(libraries: Libraries, request: SignalRequest) -> Option<Result<u64, HostErrno>> {
    use SignalRequest as R;

    let target = libraries.target;
    let invalid = libraries.host_errno(Errno::INVAL);
    // The word and bit of `signal` in the program's set, changed as `change` says.
    let member = |set: GuestAddr, signal: u32, change: fn(u64, u64) -> u64| {
        let (at, width, mask) = bit(target, set.0, u64::from(signal)).ok_or(invalid)?;

        write_uint(at, width, change(read_uint(at, width), mask));
        Ok(0)
    };
    let failed = |status: c_int| {
        if status == 0 {
            Ok(0)
        } else {
            Err(HostErrno(status as u32))
        }
    };

    Some(match request {
        R::Empty {
            set,
        } => {
            fill(set.0, 0, target.sigset().0);
            Ok(0)
        }
        R::Fill {
            set,
        } => {
            fill(set.0, 0xff, target.sigset().0);
            Ok(0)
        }
        R::Add {
            set,
            signal,
        } => member(set, signal, |word, mask| word | mask),
        R::Delete {
            set,
            signal,
        } => member(set, signal, |word, mask| word & !mask),
        R::IsMember {
            set,
            signal,
        } => match bit(target, set.0, u64::from(signal)) {
            Some((at, width, mask)) => Ok(u64::from(read_uint(at, width) & mask != 0)),
            None => Err(invalid),
        },
        // `sigprocmask` does what `pthread_sigmask` does and leaves the error in `errno`.
        R::ThreadMask {
            how,
            set,
            old,
        }
        | R::ProcessMask {
            how,
            set,
            old,
        } => failed(mask(libraries, how, set, old)),
        R::Pending {
            out,
        } => {
            let mut set = HostSet([0; 16]);

            // SAFETY: `set` is writable and large enough.
            if unsafe { sigpending(&raw mut set) } != 0 {
                return Some(Err(invalid));
            }

            write_set(libraries, &set, out.0);
            Ok(0)
        }
        R::Wait {
            set,
            signal,
        } => {
            let set = host_set(libraries, set.0);
            let mut received = 0;
            // SAFETY: both pointers are to locals of the right types.
            let status = unsafe { sigwait(&raw const set, &raw mut received) };

            if status != 0 {
                return Some(Err(HostErrno(status as u32)));
            }

            let number = translate(SIGNALS, libraries.host, target, received as u64)?;

            write_uint(signal.0, 4, number);
            Ok(0)
        }
        R::Kill {
            process,
            signal,
        } => {
            let Some(signal) = libraries.host_signal(u64::from(signal)) else {
                return Some(Err(invalid));
            };

            // A compile-time program may not signal the compiler's whole process group.
            if process == 0 {
                return Some(Err(libraries.host_errno(Errno::PERM)));
            }

            // SAFETY: the call takes only numbers.
            sent(unsafe { kill(process, signal as c_int) })
        }
        R::Raise {
            signal,
        } => {
            let Some(signal) = libraries.host_signal(u64::from(signal)) else {
                return Some(Err(invalid));
            };

            // SAFETY: the call takes only a number.
            sent(unsafe { raise(signal as c_int) })
        }
    })
}

/// The result of a call that returns 0, or -1 with `errno` set.
fn sent(status: c_int) -> Result<u64, HostErrno> {
    if status == 0 {
        return Ok(0);
    }

    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(5);

    Err(HostErrno(code as u32))
}

/// `pthread_sigmask` for the program's `how` and sets; the host's error number.
fn mask(libraries: Libraries, how: u32, set: GuestAddr, old: GuestAddr) -> c_int {
    let how = translate(MASK_HOW, libraries.target, libraries.host, u64::from(how));
    let wanted = (set.0 != 0).then(|| host_set(libraries, set.0));
    let mut previous = HostSet([0; 16]);
    let status = match how {
        None if wanted.is_some() => libraries.host_errno(Errno::INVAL).0 as c_int,
        // SAFETY: the pointers are null or to sets of the host's size or more.
        _ => unsafe {
            pthread_sigmask(
                how.unwrap_or(0) as c_int,
                wanted.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
                &raw mut previous,
            )
        },
    };

    if status == 0 && old.0 != 0 {
        write_set(libraries, &previous, old.0);
    }

    status
}
