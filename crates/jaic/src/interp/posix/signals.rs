//! Signal numbers and `sigset_t` for a program built for another POSIX OS than the host's.
//! Sets are built in the program's layout; masks and signals sent are translated by name.
//! Installing handlers is not answered: the host would call into the interpreter.
// Foreign code: the host libc calls that answer compile-time code.
#![allow(unsafe_code)]

use std::ffi::c_int;

use super::native::NativePosix;
use super::{Libraries, PosixAbi};
use crate::interp::errno::{Errno, HostErrno};
use crate::interp::sandbox::guest::{fill, read_uint, write_uint};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum SignalFn {
    Empty,
    Fill,
    Add,
    Delete,
    IsMember,
    ThreadMask,
    ProcessMask,
    Pending,
    Wait,
    Kill,
    Raise,
}

impl SignalFn {
    pub(super) fn from_name(symbol: &str) -> Option<SignalFn> {
        Some(match symbol {
            "sigemptyset" => SignalFn::Empty,
            "sigfillset" => SignalFn::Fill,
            "sigaddset" => SignalFn::Add,
            "sigdelset" => SignalFn::Delete,
            "sigismember" => SignalFn::IsMember,
            "pthread_sigmask" => SignalFn::ThreadMask,
            "sigprocmask" => SignalFn::ProcessMask,
            "sigpending" => SignalFn::Pending,
            "sigwait" => SignalFn::Wait,
            "kill" => SignalFn::Kill,
            "raise" => SignalFn::Raise,
            _ => return None,
        })
    }
}

impl NativePosix {
    pub(super) fn signal(
        &mut self,
        libraries: Libraries,
        fun: SignalFn,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let target = libraries.target;
        let invalid = libraries.host_errno(Errno::INVAL);

        Some(match fun {
            SignalFn::Empty => {
                fill(arg(0), 0, target.sigset().0);
                0
            }
            SignalFn::Fill => {
                fill(arg(0), 0xff, target.sigset().0);
                0
            }
            SignalFn::Add | SignalFn::Delete | SignalFn::IsMember => {
                let Some((at, width, mask)) = bit(target, arg(0), arg(1) as u32 as u64) else {
                    return Some(self.fail(libraries, invalid));
                };
                let word = read_uint(at, width);

                match fun {
                    SignalFn::Add => write_uint(at, width, word | mask),
                    SignalFn::Delete => write_uint(at, width, word & !mask),
                    _ => return Some(u64::from(word & mask != 0)),
                }

                0
            }
            // `pthread_sigmask` returns the error; `sigprocmask` leaves it in `errno`.
            SignalFn::ThreadMask | SignalFn::ProcessMask => {
                let how = translate(MASK_HOW, target, libraries.host, arg(0) as u32 as u64);
                let set = (arg(1) != 0).then(|| host_set(libraries, arg(1)));
                let mut old = HostSet([0; 16]);
                let status = match how {
                    None if set.is_some() => invalid.0 as c_int,
                    // SAFETY: the pointers are null or to sets of the host's size or more.
                    _ => unsafe {
                        pthread_sigmask(
                            how.unwrap_or(0) as c_int,
                            set.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
                            &raw mut old,
                        )
                    },
                };

                if status == 0 && arg(2) != 0 {
                    write_set(libraries, &old, arg(2));
                }

                match (fun, status) {
                    (_, 0) => 0,
                    (SignalFn::ThreadMask, code) => {
                        u64::from(libraries.to_target(HostErrno(code as u32)).0)
                    }
                    (_, code) => self.fail(libraries, HostErrno(code as u32)),
                }
            }
            SignalFn::Pending => {
                let mut set = HostSet([0; 16]);

                // SAFETY: `set` is writable and large enough.
                if unsafe { sigpending(&raw mut set) } != 0 {
                    return Some(self.fail(libraries, invalid));
                }

                write_set(libraries, &set, arg(0));
                0
            }
            SignalFn::Wait => {
                let set = host_set(libraries, arg(0));
                let mut signal = 0;
                // SAFETY: both pointers are to locals of the right types.
                let status = unsafe { sigwait(&raw const set, &raw mut signal) };

                if status != 0 {
                    return Some(u64::from(libraries.to_target(HostErrno(status as u32)).0));
                }

                let number = translate(SIGNALS, libraries.host, target, signal as u64)?;

                write_uint(arg(1), 4, number);
                0
            }
            SignalFn::Kill | SignalFn::Raise => {
                let signal = arg(usize::from(fun == SignalFn::Kill)) as u32 as u64;
                let Some(signal) = libraries.host_signal(signal) else {
                    return Some(self.fail(libraries, invalid));
                };

                // A compile-time program may not signal the compiler's whole process group.
                if fun == SignalFn::Kill && arg(0) as i32 == 0 {
                    return Some(self.fail(libraries, libraries.host_errno(Errno::PERM)));
                }

                // SAFETY: both calls take only numbers.
                let status = unsafe {
                    if fun == SignalFn::Kill {
                        kill(arg(0) as c_int, signal as c_int)
                    } else {
                        raise(signal as c_int)
                    }
                };

                if status != 0 {
                    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);

                    return Some(self.fail(libraries, HostErrno(code as u32)));
                }

                0
            }
        })
    }
}
