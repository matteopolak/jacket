//! Error numbers. A program's system, the machine the interpreter runs on and the interpreter
//! itself each number errors, and a number of one means nothing to another, so each has its type.

/// An error as the interpreter names it, in Linux's numbering. `posix::PosixAbi` turns it into a
/// program's number or the machine's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Errno(pub u32);

/// A failed call: what it returns, and the `errno` the program then reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Failed {
    pub returns: u64,
    pub errno: Errno,
}

/// The number the running program's system gives an error: what its `errno` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ProgramErrno(pub u32);

/// The number the machine the interpreter runs on gives an error.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HostErrno(pub u32);

impl Errno {
    pub(super) const ACCES: Errno = Errno(13);
    /// Also `EWOULDBLOCK`: the call would have to wait.
    pub(super) const AGAIN: Errno = Errno(11);
    pub(super) const BADF: Errno = Errno(9);
    pub(super) const BUSY: Errno = Errno(16);
    #[cfg(unix)]
    pub(super) const CHILD: Errno = Errno(10);
    pub(super) const CONNRESET: Errno = Errno(104);
    pub(super) const EXIST: Errno = Errno(17);
    #[cfg(unix)]
    pub(super) const INTR: Errno = Errno(4);
    pub(super) const INVAL: Errno = Errno(22);
    pub(super) const IO: Errno = Errno(5);
    pub(super) const ISDIR: Errno = Errno(21);
    pub(super) const LOOP: Errno = Errno(40);
    pub(super) const NOENT: Errno = Errno(2);
    pub(super) const NOMEM: Errno = Errno(12);
    pub(super) const NOSPC: Errno = Errno(28);
    pub(super) const NOTCONN: Errno = Errno(107);
    pub(super) const NOTDIR: Errno = Errno(20);
    pub(super) const NOTEMPTY: Errno = Errno(39);
    pub(super) const NOTSOCK: Errno = Errno(88);
    pub(super) const PERM: Errno = Errno(1);
    pub(super) const PIPE: Errno = Errno(32);
    pub(super) const RANGE: Errno = Errno(34);
    #[cfg(windows)]
    pub(super) const ROFS: Errno = Errno(30);
    #[cfg(unix)]
    pub(super) const SRCH: Errno = Errno(3);
    pub(super) const TIMEDOUT: Errno = Errno(110);
    #[cfg(windows)]
    pub(super) const XDEV: Errno = Errno(18);

    /// The number as a `pthread` call returns it. Only for the errors Linux and macOS number
    /// alike; a timeout is translated where the wait ends (`timed_out_for`).
    pub(super) const fn returned(self) -> u64 {
        self.0 as u64
    }
}
