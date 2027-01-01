//! The C library ABI of a POSIX target: the numbers and records its `open`, `stat`, `readdir`
//! and `errno` use, which differ between Linux and macOS (and, for some Linux flags and system
//! calls, between CPUs).
//!
//! The sandbox's libc answers a program in its target's ABI, and `native` answers compile-time
//! code built for another POSIX OS than the host's over the host's files in the same ABI. Both
//! work with neutral values in between: an [`Open`] for open flags, Linux numbers for errors.
//! The tables are the stdlib's generated POSIX declarations' values; a test compiles the
//! declarations for every target and checks each one.

#[cfg(unix)]
mod memory;
#[cfg(unix)]
pub(super) mod native;
#[cfg(unix)]
mod process;
pub(super) mod records;
#[cfg(unix)]
mod signals;
use super::clock::ClockKind;
#[cfg(unix)]
use super::errno::HostErrno;
use super::errno::{Errno, ProgramErrno};
use crate::target::{TargetCpu, TargetOs};

/// Whose C library a POSIX program calls: macOS's, or Linux's on one CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PosixAbi {
    darwin: bool,
    /// Android's C library: Linux's numbers and records, with its own `errno` accessor and
    /// `sysconf` names.
    bionic: bool,
    /// Linux's open flags, system call numbers and `struct stat` differ by CPU. `Wasm` and the
    /// sandbox's default are Linux x86-64's, which the stdlib's wasm records share.
    cpu: TargetCpu,
}

/// The two C libraries a call passes between.
#[cfg(unix)]
#[derive(Clone, Copy)]
pub(super) struct Libraries {
    pub target: PosixAbi,
    pub host: PosixAbi,
}

#[cfg(unix)]
impl Libraries {
    /// The program's number for the host's error `code`.
    pub(super) fn to_target(self, code: HostErrno) -> ProgramErrno {
        // 0 is no error, which the tables do not list.
        if code.0 == 0 {
            return ProgramErrno(0);
        }

        self.target.errno(self.host.neutral_errno(code.0))
    }

    /// The host's number for the program's error `code`.
    pub(super) fn to_host(self, code: ProgramErrno) -> HostErrno {
        // 0 is no error, which the tables do not list.
        if code.0 == 0 {
            return HostErrno(0);
        }

        HostErrno(self.host.errno(self.target.neutral_errno(code.0)).0)
    }

    /// The host's number for `error`.
    pub(super) fn host_errno(self, error: Errno) -> HostErrno {
        HostErrno(self.host.errno(error).0)
    }
}

/// Linux's (and bionic's) and macOS's numbers for each clock, `None` where a library has no
/// such clock.
const CLOCKS: &[(ClockKind, Option<u32>, Option<u32>)] = &[
    (ClockKind::Realtime, Some(0), Some(0)),
    (ClockKind::Monotonic, Some(1), Some(6)),
    (ClockKind::ProcessCpu, Some(2), Some(12)),
    (ClockKind::ThreadCpu, Some(3), Some(16)),
    (ClockKind::MonotonicRaw, Some(4), Some(4)),
    (ClockKind::RealtimeCoarse, Some(5), None),
    (ClockKind::MonotonicCoarse, Some(6), None),
    (ClockKind::Boottime, Some(7), None),
    (ClockKind::MonotonicRawApprox, None, Some(5)),
    (ClockKind::UptimeRaw, None, Some(8)),
    (ClockKind::UptimeRawApprox, None, Some(9)),
];

/// The clock of another library a clock without a counterpart is closest to.
#[cfg(unix)]
fn closest_clock(clock: ClockKind) -> ClockKind {
    match clock {
        ClockKind::RealtimeCoarse => ClockKind::Realtime,
        ClockKind::MonotonicCoarse | ClockKind::Boottime => ClockKind::Monotonic,
        ClockKind::MonotonicRawApprox | ClockKind::UptimeRaw | ClockKind::UptimeRawApprox => {
            ClockKind::MonotonicRaw
        }
        clock => clock,
    }
}

/// The number this Unix host gives `clock`, or the one closest to it.
#[cfg(unix)]
pub(super) fn host_clock_number(clock: ClockKind) -> Option<u32> {
    let column = |&(_, linux, darwin): &(ClockKind, Option<u32>, Option<u32>)| {
        if cfg!(target_vendor = "apple") {
            darwin
        } else {
            linux
        }
    };
    let number = |wanted| CLOCKS.iter().find(|row| row.0 == wanted).and_then(column);

    number(clock).or_else(|| number(closest_clock(clock)))
}

impl PosixAbi {
    /// The clock a program of this system names by `number`.
    pub(super) fn clock_kind(self, number: u64) -> Option<ClockKind> {
        CLOCKS
            .iter()
            .find(|&&(_, linux, darwin)| {
                let theirs = if self.darwin() {
                    darwin
                } else {
                    linux
                };

                theirs.map(u64::from) == Some(number)
            })
            .map(|row| row.0)
    }
}

/// What a program asked `open` for, whichever OS numbers the flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Open {
    pub read: bool,
    pub write: bool,
    pub create: bool,
    pub exclusive: bool,
    pub truncate: bool,
    pub append: bool,
    pub nonblock: bool,
    pub directory: bool,
    pub no_follow: bool,
    pub close_on_exec: bool,
    pub no_tty: bool,
    pub sync: bool,
}

/// One OS's (and CPU's) numbers for the open flags `Open` names.
struct OpenBits {
    create: u64,
    exclusive: u64,
    no_tty: u64,
    truncate: u64,
    append: u64,
    nonblock: u64,
    sync: u64,
    directory: u64,
    no_follow: u64,
    close_on_exec: u64,
    /// Set by a 32-bit `open64`; means nothing to a 64-bit host.
    large_file: u64,
}

const O_WRONLY: u64 = 1;
const O_RDWR: u64 = 2;
const O_ACCMODE: u64 = 3;

const DARWIN_OPEN: OpenBits = OpenBits {
    create: 0x200,
    exclusive: 0x800,
    no_tty: 0x20000,
    truncate: 0x400,
    append: 0x8,
    nonblock: 0x4,
    sync: 0x80,
    directory: 0x0010_0000,
    no_follow: 0x100,
    close_on_exec: 0x0100_0000,
    large_file: 0,
};

/// Linux's flags, with the CPU's own `O_DIRECTORY`, `O_NOFOLLOW` and `O_LARGEFILE`.
const fn linux_open(directory: u64, no_follow: u64, large_file: u64) -> OpenBits {
    OpenBits {
        create: 0x40,
        exclusive: 0x80,
        no_tty: 0x100,
        truncate: 0x200,
        append: 0x400,
        nonblock: 0x800,
        sync: 0x0010_1000,
        directory,
        no_follow,
        close_on_exec: 0x80000,
        large_file,
    }
}

/// A stat-family call a Linux program makes through `syscall(number, ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatSyscall {
    /// `stat(path, buf)`.
    Stat,
    /// `lstat(path, buf)`.
    Lstat,
    /// `fstat(fd, buf)`.
    Fstat,
    /// `fstatat(dirfd, path, buf, flags)`.
    Fstatat,
}

/// Error names with their Linux and macOS numbers: every error both declare.
const ERRORS: &[(&str, u64, u64)] = &[
    ("EPERM", 1, 1),
    ("ENOENT", 2, 2),
    ("ESRCH", 3, 3),
    ("EINTR", 4, 4),
    ("EIO", 5, 5),
    ("ENXIO", 6, 6),
    ("E2BIG", 7, 7),
    ("ENOEXEC", 8, 8),
    ("EBADF", 9, 9),
    ("ECHILD", 10, 10),
    ("EAGAIN", 11, 35),
    ("ENOMEM", 12, 12),
    ("EACCES", 13, 13),
    ("EFAULT", 14, 14),
    ("ENOTBLK", 15, 15),
    ("EBUSY", 16, 16),
    ("EEXIST", 17, 17),
    ("EXDEV", 18, 18),
    ("ENODEV", 19, 19),
    ("ENOTDIR", 20, 20),
    ("EISDIR", 21, 21),
    ("EINVAL", 22, 22),
    ("ENFILE", 23, 23),
    ("EMFILE", 24, 24),
    ("ENOTTY", 25, 25),
    ("ETXTBSY", 26, 26),
    ("EFBIG", 27, 27),
    ("ENOSPC", 28, 28),
    ("ESPIPE", 29, 29),
    ("EROFS", 30, 30),
    ("EMLINK", 31, 31),
    ("EPIPE", 32, 32),
    ("EDOM", 33, 33),
    ("ERANGE", 34, 34),
    ("EDEADLK", 35, 11),
    ("ENAMETOOLONG", 36, 63),
    ("ENOLCK", 37, 77),
    ("ENOSYS", 38, 78),
    ("ENOTEMPTY", 39, 66),
    ("ELOOP", 40, 62),
    ("ENOMSG", 42, 91),
    ("EIDRM", 43, 90),
    ("ENOSTR", 60, 99),
    ("ENODATA", 61, 96),
    ("ETIME", 62, 101),
    ("ENOSR", 63, 98),
    ("EREMOTE", 66, 71),
    ("ENOLINK", 67, 97),
    ("EPROTO", 71, 100),
    ("EMULTIHOP", 72, 95),
    ("EBADMSG", 74, 94),
    ("EOVERFLOW", 75, 84),
    ("EILSEQ", 84, 92),
    ("EUSERS", 87, 68),
    ("ENOTSOCK", 88, 38),
    ("EDESTADDRREQ", 89, 39),
    ("EMSGSIZE", 90, 40),
    ("EPROTOTYPE", 91, 41),
    ("ENOPROTOOPT", 92, 42),
    ("EPROTONOSUPPORT", 93, 43),
    ("ESOCKTNOSUPPORT", 94, 44),
    ("EOPNOTSUPP", 95, 102),
    ("EPFNOSUPPORT", 96, 46),
    ("EAFNOSUPPORT", 97, 47),
    ("EADDRINUSE", 98, 48),
    ("EADDRNOTAVAIL", 99, 49),
    ("ENETDOWN", 100, 50),
    ("ENETUNREACH", 101, 51),
    ("ENETRESET", 102, 52),
    ("ECONNABORTED", 103, 53),
    ("ECONNRESET", 104, 54),
    ("ENOBUFS", 105, 55),
    ("EISCONN", 106, 56),
    ("ENOTCONN", 107, 57),
    ("ESHUTDOWN", 108, 58),
    ("ETOOMANYREFS", 109, 59),
    ("ETIMEDOUT", 110, 60),
    ("ECONNREFUSED", 111, 61),
    ("EHOSTDOWN", 112, 64),
    ("EHOSTUNREACH", 113, 65),
    ("EALREADY", 114, 37),
    ("EINPROGRESS", 115, 36),
    ("ESTALE", 116, 70),
    ("EDQUOT", 122, 69),
    ("ECANCELED", 125, 89),
    ("EOWNERDEAD", 130, 105),
    ("ENOTRECOVERABLE", 131, 104),
];

/// `sysconf` names both C libraries declare, without the `_SC_` prefix, with their Linux and
/// macOS numbers: the limits compile-time code asks the machine it runs on.
#[cfg(any(unix, windows, test))]
const SYSCONF: &[Setting] = &[
    ("ARG_MAX", 0, 1, 0),
    ("CLK_TCK", 2, 3, 6),
    ("OPEN_MAX", 4, 5, 0x0b),
    ("PAGESIZE", 30, 29, 0x27),
    ("GETPW_R_SIZE_MAX", 70, 71, 0x48),
    ("NPROCESSORS_CONF", 83, 57, 0x60),
    ("NPROCESSORS_ONLN", 84, 58, 0x61),
    ("PHYS_PAGES", 85, 200, 0x62),
];

/// A `sysconf` setting: its name, then glibc's, macOS's and bionic's numbers for it.
#[cfg(any(unix, windows, test))]
type Setting = (&'static str, u64, u64, u64);

/// What an error only one of the two declares becomes on the other.
const EIO: u64 = 5;

impl PosixAbi {
    /// The ABI of a program built for `os` on `cpu`; `None` when `os` is not a POSIX OS whose
    /// C library is answered here.
    pub(super) fn of(os: TargetOs, cpu: TargetCpu) -> Option<PosixAbi> {
        match os {
            TargetOs::MacOS | TargetOs::IOS => Some(PosixAbi::new(true, Some(cpu))),
            TargetOs::Linux => Some(PosixAbi::new(false, Some(cpu))),
            TargetOs::Android => Some(PosixAbi::android(Some(cpu))),
            _ => None,
        }
    }

    /// macOS's ABI when `darwin`, else Linux's on `cpu` (x86-64's when it has none, as the
    /// sandbox's wasm records are).
    pub(super) fn new(darwin: bool, cpu: Option<TargetCpu>) -> PosixAbi {
        PosixAbi {
            darwin,
            bionic: false,
            cpu: cpu.unwrap_or(TargetCpu::X64),
        }
    }

    /// Android's ABI on `cpu`.
    pub(super) fn android(cpu: Option<TargetCpu>) -> PosixAbi {
        PosixAbi {
            bionic: true,
            ..PosixAbi::new(false, cpu)
        }
    }

    #[cfg(unix)]
    pub(super) fn bionic(self) -> bool {
        self.bionic
    }

    /// The ABI of the C library the compiler itself runs on, if it is a POSIX one.
    #[cfg(unix)]
    pub(super) fn host() -> Option<PosixAbi> {
        let (os, cpu) = crate::sema::compiler_host();
        PosixAbi::of(os, cpu)
    }

    pub(super) fn darwin(self) -> bool {
        self.darwin
    }

    pub(super) fn cpu(self) -> TargetCpu {
        self.cpu
    }

    fn open_bits(self) -> OpenBits {
        if self.darwin {
            return DARWIN_OPEN;
        }

        match self.cpu {
            TargetCpu::X86 => linux_open(0x10000, 0x20000, 0x8000),
            TargetCpu::Arm => linux_open(0x4000, 0x8000, 0x20000),
            TargetCpu::Arm64 | TargetCpu::PowerPc64 => linux_open(0x4000, 0x8000, 0),
            TargetCpu::X64 | TargetCpu::S390x | TargetCpu::Wasm | TargetCpu::Avr => {
                linux_open(0x10000, 0x20000, 0)
            }
        }
    }

    /// What the open flags `flags` ask for, and the bits of them this ABI declares no flag
    /// `Open` names for.
    pub(super) fn decode_open(self, flags: u64) -> (Open, u64) {
        let bits = self.open_bits();
        let mode = flags & O_ACCMODE;
        let mut rest = flags & !O_ACCMODE & !bits.large_file;
        let mut has = |bit: u64| {
            rest &= !bit;
            bit != 0 && flags & bit == bit
        };
        let open = Open {
            read: mode != O_WRONLY,
            write: mode == O_WRONLY || mode == O_RDWR,
            create: has(bits.create),
            exclusive: has(bits.exclusive),
            truncate: has(bits.truncate),
            append: has(bits.append),
            nonblock: has(bits.nonblock),
            directory: has(bits.directory),
            no_follow: has(bits.no_follow),
            close_on_exec: has(bits.close_on_exec),
            no_tty: has(bits.no_tty),
            sync: has(bits.sync),
        };

        (open, rest)
    }

    /// This ABI's open flags for `open`.
    #[cfg(any(unix, test))]
    pub(super) fn encode_open(self, open: Open) -> u64 {
        let bits = self.open_bits();
        let mode = match (open.read, open.write) {
            (true, true) => O_RDWR,
            (false, true) => O_WRONLY,
            _ => 0,
        };
        let flag = |on: bool, bit: u64| {
            if on {
                bit
            } else {
                0
            }
        };

        mode | flag(open.create, bits.create)
            | flag(open.exclusive, bits.exclusive)
            | flag(open.truncate, bits.truncate)
            | flag(open.append, bits.append)
            | flag(open.nonblock, bits.nonblock)
            | flag(open.directory, bits.directory)
            | flag(open.no_follow, bits.no_follow)
            | flag(open.close_on_exec, bits.close_on_exec)
            | flag(open.no_tty, bits.no_tty)
            | flag(open.sync, bits.sync)
    }

    /// This ABI's number for `error`.
    pub(super) fn errno(self, error: Errno) -> ProgramErrno {
        if !self.darwin {
            return ProgramErrno(error.0);
        }

        let number = ERRORS
            .iter()
            .find(|&&(_, number, _)| number == u64::from(error.0))
            .map_or(EIO, |&(_, _, darwin)| darwin);

        ProgramErrno(number as u32)
    }

    /// The error this ABI numbers `code`.
    pub(super) fn neutral_errno(self, code: u32) -> Errno {
        if !self.darwin {
            return Errno(code);
        }

        let number = ERRORS
            .iter()
            .find(|&&(_, _, darwin)| darwin == u64::from(code))
            .map_or(EIO, |&(_, linux, _)| linux);

        Errno(number as u32)
    }

    /// The index in `SYSCONF` of the setting this ABI numbers `number`, if it is one of them.
    #[cfg(any(unix, windows, test))]
    pub(super) fn sysconf_setting(self, number: i32) -> Option<usize> {
        let number = u64::try_from(number).ok()?;

        (0..SYSCONF.len()).find(|&index| self.sysconf_name(index) == number)
    }

    /// This ABI's number for the `sysconf` setting at `index` in `SYSCONF`.
    #[cfg(any(unix, windows, test))]
    pub(super) fn sysconf_name(self, index: usize) -> u64 {
        let (_, linux, darwin, bionic) = SYSCONF[index];

        match (self.darwin, self.bionic) {
            (true, _) => darwin,
            (_, true) => bionic,
            _ => linux,
        }
    }

    /// The name, without `_SC_`, of the `sysconf` setting this ABI numbers `number`.
    #[cfg(windows)]
    pub(super) fn sysconf_label(self, number: i32) -> Option<&'static str> {
        Some(SYSCONF[self.sysconf_setting(number)?].0)
    }

    /// `AT_FDCWD`: the directory argument of an `*at` call that means the working directory.
    pub(super) fn at_working_directory(self) -> i64 {
        if self.darwin {
            -2
        } else {
            -100
        }
    }

    /// `UTIME_NOW` and `UTIME_OMIT`: the special `tv_nsec` values of `utimensat`.
    pub(super) fn utime_now_and_omit(self) -> (i64, i64) {
        if self.darwin {
            (-1, -2)
        } else {
            ((1 << 30) - 1, (1 << 30) - 2)
        }
    }

    /// `AT_SYMLINK_NOFOLLOW`.
    pub(super) fn at_no_follow(self) -> u64 {
        if self.darwin {
            0x20
        } else {
            0x100
        }
    }

    /// The stat-family call a Linux program's `syscall(number, ...)` makes, if it is one. The
    /// stdlib reaches `struct stat` this way on arm64 (`internal/bindings/posix/files/stat.jai`).
    pub(super) fn stat_syscall(self, number: u64) -> Option<StatSyscall> {
        if self.darwin {
            return None;
        }

        match (self.cpu, number) {
            (TargetCpu::X64, 4) => Some(StatSyscall::Stat),
            (TargetCpu::X64, 5) => Some(StatSyscall::Fstat),
            (TargetCpu::X64, 6) => Some(StatSyscall::Lstat),
            (TargetCpu::X64, 262) | (TargetCpu::Arm64, 79) => Some(StatSyscall::Fstatat),
            (TargetCpu::Arm64, 80) => Some(StatSyscall::Fstat),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
