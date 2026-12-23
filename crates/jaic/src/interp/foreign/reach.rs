//! Which procedures of a target's libraries compile-time code may call on a machine whose OS
//! differs, and how: natively, by another name, answered in the target's ABI, or not at all.
//!
//! Nothing in the table depends on the OS this file is compiled for, so it can be asked about
//! any machine (`reach_on`).
use super::super::native;
#[cfg(unix)]
use super::super::posix;
use super::super::sandbox::symbols::WinFn;
use super::super::threads_inline::ThreadFn;
use crate::ir::{self, Program};
use crate::target::{TargetCpu, TargetOs};

/// C library procedures whose arguments, results and effects mean the same in every C library
/// the compiler meets (Linux's, macOS's and the Windows C runtime): memory, strings, numbers
/// of types they all size alike, the environment and process exit. Their failures show only
/// through `errno`, which each library numbers its own way.
const SAME_IN_EVERY_C_LIBRARY: &[&str] = &[
    "malloc",
    "calloc",
    "realloc",
    "free",
    "memcpy",
    "memmove",
    "memset",
    "memcmp",
    "memchr",
    "strlen",
    "strcmp",
    "strncmp",
    "strchr",
    "strrchr",
    "strstr",
    "strcpy",
    "strncpy",
    "strtod",
    "strtof",
    "strtoll",
    "strtoull",
    "atof",
    "atoi",
    "atoll",
    "getenv",
    "exit",
    "_exit",
    "abort",
    "abs",
    "sqrt",
    "sqrtf",
    "sin",
    "sinf",
    "cos",
    "cosf",
    "tan",
    "tanf",
    "atan2",
    "atan2f",
    "pow",
    "powf",
    "floor",
    "ceil",
    "fmod",
    "log",
    "exp",
    "strcat",
    "strncat",
    "strtok",
    "qsort",
    "bsearch",
    "acos",
    "acosf",
    "asin",
    "asinf",
    "atan",
    "atanf",
    "sinh",
    "sinhf",
    "cosh",
    "coshf",
    "tanh",
    "tanhf",
    "logf",
    "expf",
    "log2",
    "log2f",
    "log10",
    "log10f",
    "exp2",
    "exp2f",
    "fabs",
    "fabsf",
    "round",
    "roundf",
    "trunc",
    "truncf",
    "floorf",
    "ceilf",
    "fmodf",
    "copysign",
    "copysignf",
    "cbrt",
    "cbrtf",
    "hypot",
    "hypotf",
    "fma",
    "fmaf",
    "ldexp",
    "frexp",
    "modf",
];

/// Procedures that mean the same in the Linux and macOS C libraries but not in the Windows C
/// runtime, whose `long` has 32 bits, whose streams translate line ends and which has no
/// descriptor or path calls of these names: `long` numbers, descriptor reads and writes,
/// `FILE*` streams (opaque handles, standard mode strings, `SEEK_*` 0 to 2, 64-bit `off_t`) and
/// path calls that take only paths, `mkdir`'s permission bits, `mkdtemp`'s `XXXXXX` template or `access`'s `F_OK` family.
const SAME_IN_POSIX_C_LIBRARIES: &[&str] = &[
    "strtol",
    "strtoul",
    "atol",
    "labs",
    "posix_memalign",
    "aligned_alloc",
    "fopen",
    "fclose",
    "fread",
    "fwrite",
    "fflush",
    "fseeko",
    "ftello",
    "fseek",
    "ftell",
    "ferror",
    "feof",
    "realpath",
    "getcwd",
    "chdir",
    "access",
    "mkdir",
    "mkdtemp",
    "rmdir",
    "unlink",
    "rename",
    "link",
    "read",
    "write",
    "close",
    "lseek",
    "isatty",
    // The variable both libraries keep the environment in.
    "environ",
    // Files and directories: paths, descriptors and permission bits.
    "symlink",
    "readlink",
    "chmod",
    "fchmod",
    "chown",
    "fchown",
    "lchown",
    "fchdir",
    "truncate",
    "ftruncate",
    "fsync",
    "umask",
    "mkstemp",
    "tmpfile",
    "remove",
    "pread",
    "pwrite",
    "readv",
    "writev",
    "dup",
    "dup2",
    // Streams.
    "fdopen",
    "fileno",
    "rewind",
    "fgets",
    "fputs",
    "fgetc",
    "fputc",
    "getc",
    "putc",
    "puts",
    "putchar",
    "ungetc",
    "clearerr",
    "setvbuf",
    "setbuf",
    "getline",
    "getdelim",
    // Strings, numbers and sorting beyond the C standard's.
    "strdup",
    "memmem",
    "strndup",
    "strtok_r",
    "snprintf",
    "sprintf",
    "printf",
    "fprintf",
    "sscanf",
    "rand",
    "srand",
    // The environment and the machine.
    "setenv",
    "unsetenv",
    "putenv",
    "getuid",
    "geteuid",
    "getgid",
    "getegid",
    "gethostname",
    // Time: 64-bit `time_t`, `struct tm` and `struct timespec` are laid out alike.
    "time",
    "difftime",
    "gmtime",
    "gmtime_r",
    "localtime",
    "localtime_r",
    "mktime",
    "timegm",
    "strftime",
    "tzset",
    "clock",
    "nanosleep",
    "usleep",
    "sleep",
    "getentropy",
    // Processes: polled descriptors, `wait` statuses and `/bin/sh` commands mean the same.
    "fork",
    "vfork",
    "execv",
    "execve",
    "execvp",
    "pipe",
    "poll",
    "wait",
    "waitpid",
    "getpid",
    "getppid",
    "popen",
    "pclose",
    "system",
];

/// Procedures one POSIX C library names differently from the other: glibc's 64-bit file
/// offset names (every host's `off_t` has 64 bits) and Darwin's `realpath`.
const POSIX_RENAMED: &[(&str, &str)] = &[
    ("fopen64", "fopen"),
    ("fseeko64", "fseeko"),
    ("ftello64", "ftello"),
    ("lseek64", "lseek"),
    ("realpath$DARWIN_EXTSN", "realpath"),
    ("__environ", "environ"),
];

/// The variables that hold the standard streams, by Linux's name and by Darwin's.
const POSIX_STREAMS: &[(&str, &str)] = &[
    ("stdin", "__stdinp"),
    ("stdout", "__stdoutp"),
    ("stderr", "__stderrp"),
];

/// The procedures `posix::native` answers on a macOS or Linux machine for the C library of
/// another POSIX OS, by every name a library gives them. Darwin's x86-64 `$INODE64` spellings
/// are the same procedures.
const POSIX_ANSWERED: &[&str] = &[
    // `errno`, files and directories, `strerror`, system calls.
    "__errno_location",
    "__error",
    "__errno",
    "stat",
    "stat64",
    "__stat64_time64",
    "lstat",
    "lstat64",
    "__lstat64_time64",
    "fstat",
    "fstat64",
    "__fstat64_time64",
    "fstatat",
    "fstatat64",
    "__fstatat64_time64",
    "open",
    "open64",
    "openat",
    "openat64",
    "opendir",
    "readdir",
    "readdir64",
    "closedir",
    "strerror",
    "syscall",
    "sysconf",
    "sysctlbyname",
    // Clocks.
    "clock_gettime",
    "__clock_gettime64",
    "clock_getres",
    "__clock_getres64",
    "gettimeofday",
    "__gettimeofday64",
    "mach_absolute_time",
    "mach_timebase_info",
    // Signals.
    "sigemptyset",
    "sigfillset",
    "sigaddset",
    "sigdelset",
    "sigismember",
    "pthread_sigmask",
    "sigprocmask",
    "sigpending",
    "sigwait",
    "kill",
    "raise",
    // Processes.
    "fcntl",
    "fcntl64",
    "__fcntl_time64",
    "pipe2",
    "posix_spawn",
    "posix_spawnp",
    "posix_spawn_file_actions_init",
    "posix_spawn_file_actions_destroy",
    "posix_spawn_file_actions_addopen",
    "posix_spawn_file_actions_adddup2",
    "posix_spawn_file_actions_addclose",
    "posix_spawn_file_actions_addchdir_np",
    "posix_spawn_file_actions_addchdir",
    "posix_spawnattr_init",
    "posix_spawnattr_destroy",
    "posix_spawnattr_setflags",
    "posix_spawnattr_setpgroup",
    "posix_spawnattr_setsigmask",
    "posix_spawnattr_setsigdefault",
    "_NSGetEnviron",
    // Mapped memory.
    "mmap",
    "mmap64",
    "munmap",
    "mprotect",
    "msync",
    "madvise",
    "posix_madvise",
    "mlock",
    "munlock",
    // Semaphores, attributes, read-write locks and thread keys.
    "sem_init",
    "sem_destroy",
    "sem_post",
    "sem_wait",
    "sem_trywait",
    "sem_timedwait",
    "__sem_timedwait64",
    "sem_getvalue",
    "semaphore_create",
    "semaphore_destroy",
    "semaphore_signal",
    "semaphore_wait",
    "semaphore_timedwait",
    "pthread_mutexattr_init",
    "pthread_mutexattr_settype",
    "pthread_mutexattr_gettype",
    "pthread_condattr_init",
    "pthread_attr_init",
    "pthread_attr_setstacksize",
    "pthread_attr_getstacksize",
    "pthread_attr_setdetachstate",
    "pthread_attr_getdetachstate",
    "pthread_attr_setguardsize",
    "pthread_attr_destroy",
    "pthread_mutexattr_destroy",
    "pthread_condattr_destroy",
    "pthread_rwlock_destroy",
    "pthread_rwlock_init",
    "pthread_rwlock_rdlock",
    "pthread_rwlock_wrlock",
    "pthread_rwlock_tryrdlock",
    "pthread_rwlock_trywrlock",
    "pthread_rwlock_unlock",
    "pthread_key_create",
    "pthread_key_delete",
    "pthread_setspecific",
    "pthread_getspecific",
    "pthread_equal",
    "clock_nanosleep",
    "__clock_nanosleep_time64",
];

macro_rules! call_table {
    ($(#[$doc:meta])* $table:ident: $($variant:ident = $($name:literal)|+,)*) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(in crate::interp) enum $table {
            $($variant,)*
        }

        impl $table {
            pub(in crate::interp) fn from_name(symbol: &str) -> Option<$table> {
                Some(match symbol {
                    $($($name)|+ => $table::$variant,)*
                    _ => return None,
                })
            }
        }
    };
}

call_table! {
    /// What a Windows machine answers for a POSIX program (`foreign/answers/windows_host.rs`),
    /// beside its files (`FileCall`): the clock, the calendar, the environment, memory, the
    /// process and its output. Other processes are not among them: that code takes `#run,host`.
    HostCall:
    Errno = "__errno_location" | "__error" | "__errno",
    Write = "write",
    IsTerminal = "isatty",
    ProcessId = "getpid",
    SetVariable = "setenv",
    UnsetVariable = "unsetenv",
    ClockRead = "clock_gettime" | "__clock_gettime64",
    ClockResolution = "clock_getres" | "__clock_getres64",
    TimeOfDay = "gettimeofday" | "__gettimeofday64",
    MachTicks = "mach_absolute_time",
    MachTimebase = "mach_timebase_info",
    Time = "time",
    UtcTime = "gmtime_r",
    LocalTime = "localtime_r",
    SharedUtcTime = "gmtime",
    SharedLocalTime = "localtime",
    Nanosleep = "nanosleep",
    MicroSleep = "usleep",
    Sleep = "sleep",
    Map = "mmap" | "mmap64",
    Unmap = "munmap",
    MapSync = "msync",
    VolumeSpace = "statvfs" | "statvfs64",
    Protect = "mprotect",
    Entropy = "getentropy",
    SystemSetting = "sysconf",
    ProcessorSetting = "sysctlbyname",
}

call_table! {
    /// The file, stream and directory calls a Windows machine answers for a POSIX program over
    /// its own files (`foreign/answers/host_files.rs`): what the stdlib's Linux and macOS file
    /// code calls. A Darwin name's `$INODE64` ending is dropped before it is looked up.
    FileCall:
    StreamOpen = "fopen" | "fopen64",
    StreamOverDescriptor = "fdopen",
    StreamClose = "fclose",
    StreamRead = "fread",
    StreamWrite = "fwrite",
    StreamFlush = "fflush",
    StreamFailed = "ferror",
    StreamAtEnd = "feof",
    StreamSeek = "fseek" | "fseeko" | "fseeko64",
    StreamTell = "ftell" | "ftello" | "ftello64",
    StreamDescriptor = "fileno",
    Open = "open" | "open64",
    Close = "close",
    Read = "read",
    Seek = "lseek" | "lseek64",
    Sync = "fsync",
    Truncate = "ftruncate",
    Lock = "flock",
    Stat = "stat" | "stat64" | "__stat64_time64",
    LinkStat = "lstat" | "lstat64" | "__lstat64_time64",
    DescriptorStat = "fstat" | "fstat64" | "__fstat64_time64",
    SystemCall = "syscall",
    MakeDirectory = "mkdir",
    RemoveDirectory = "rmdir",
    Unlink = "unlink",
    Remove = "remove",
    Rename = "rename",
    Link = "link",
    SymbolicLink = "symlink",
    ReadLink = "readlink",
    ChangeMode = "chmod",
    SetTimes = "utimensat",
    ChangeDirectory = "chdir",
    WorkingDirectory = "getcwd",
    RealPath = "realpath" | "realpath$DARWIN_EXTSN",
    OpenDirectory = "opendir",
    ReadDirectory = "readdir" | "readdir64",
    CloseDirectory = "closedir",
}

call_table! {
    /// What a macOS or Linux machine answers for a Windows program without handles
    /// (`windows_system`), beside the file calls of `sandbox::symbols::WinFn`.
    SystemCall:
    InitCriticalSection = "InitializeCriticalSection" | "InitializeCriticalSectionAndSpinCount"
        | "InitializeCriticalSectionEx" | "InitializeSRWLock" | "DeleteCriticalSection"
        | "SetThreadStackGuarantee",
    Sleep = "Sleep",
    ProcessId = "GetCurrentProcessId",
    ConsoleInfo = "GetConsoleScreenBufferInfo",
    ConsoleAttribute = "SetConsoleTextAttribute",
    Variable = "getenv",
    WideVariable = "_wgetenv",
    SystemInfo = "GetSystemInfo",
    ProcessorCores = "GetLogicalProcessorInformationEx",
}

call_table! {
    /// The synchronisation calls the thread scheduler answers (`threads/posix_sync.rs`) for a
    /// program whose C library is not the machine's. `Accept` is an attribute setting or
    /// release with nothing to do.
    SyncFn:
    SemInit = "sem_init",
    SemDestroy = "sem_destroy",
    SemPost = "sem_post",
    SemWait = "sem_wait",
    SemTryWait = "sem_trywait",
    SemTimedWait = "sem_timedwait" | "__sem_timedwait64",
    SemGetValue = "sem_getvalue",
    MachCreate = "semaphore_create",
    MachDestroy = "semaphore_destroy",
    MachSignal = "semaphore_signal",
    MachWait = "semaphore_wait",
    MachTimedWait = "semaphore_timedwait",
    MutexAttrInit = "pthread_mutexattr_init",
    MutexAttrSetType = "pthread_mutexattr_settype",
    MutexAttrGetType = "pthread_mutexattr_gettype",
    CondAttrInit = "pthread_condattr_init",
    AttrInit = "pthread_attr_init",
    AttrSetStackSize = "pthread_attr_setstacksize",
    AttrGetStackSize = "pthread_attr_getstacksize",
    AttrSetDetachState = "pthread_attr_setdetachstate",
    AttrGetDetachState = "pthread_attr_getdetachstate",
    Accept = "pthread_attr_setguardsize"
        | "pthread_attr_destroy"
        | "pthread_mutexattr_destroy"
        | "pthread_condattr_destroy"
        | "pthread_rwlock_destroy",
    RwInit = "pthread_rwlock_init",
    RwReadLock = "pthread_rwlock_rdlock",
    RwWriteLock = "pthread_rwlock_wrlock",
    RwTryRead = "pthread_rwlock_tryrdlock",
    RwTryWrite = "pthread_rwlock_trywrlock",
    RwUnlock = "pthread_rwlock_unlock",
    KeyCreate = "pthread_key_create",
    KeyDelete = "pthread_key_delete",
    SetSpecific = "pthread_setspecific",
    GetSpecific = "pthread_getspecific",
    Equal = "pthread_equal",
    ClockNanosleep = "clock_nanosleep" | "__clock_nanosleep_time64",
}

/// The machines jaic runs on.
const MACHINES: [Machine; 6] = {
    const fn on(os: TargetOs, cpu: TargetCpu) -> Machine {
        Machine {
            os,
            cpu,
        }
    }

    [
        on(TargetOs::MacOS, TargetCpu::Arm64),
        on(TargetOs::MacOS, TargetCpu::X64),
        on(TargetOs::Linux, TargetCpu::X64),
        on(TargetOs::Linux, TargetCpu::Arm64),
        on(TargetOs::Windows, TargetCpu::X64),
        on(TargetOs::Windows, TargetCpu::Arm64),
    ]
};

/// How compile-time code reaches a procedure of its target's C library, when the target's OS
/// is not the machine's (`reach`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    /// Natively: the procedure means the same in both libraries.
    Native,
    /// Natively, by the machine's library's name for the same procedure.
    Renamed(&'static str),
    /// In the target's ABI: by `posix::native` on macOS and Linux, by `windows_host` on Windows.
    Answered,
    /// A variable only answered procedures receive, whose storage `posix::native` holds.
    Data,
    /// Not at all: the machine's library does not provide it the same way.
    Refused,
}

/// A machine that compiles a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Machine {
    pub os: TargetOs,
    pub cpu: TargetCpu,
}

impl Machine {
    pub(super) fn host() -> Machine {
        let (os, cpu) = crate::sema::compiler_host();

        Machine {
            os,
            cpu,
        }
    }
}

fn is_posix(os: TargetOs) -> bool {
    matches!(
        os,
        TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::IOS
    )
}

/// Whether a program for `os` on `cpu` calls the C library `machine` runs on. A POSIX library
/// also differs by CPU: Linux's system call numbers, open flags and `struct stat`, and macOS's
/// `$INODE64` spellings, are not the machine's when only the CPU is another.
fn is_own_library(machine: Machine, os: TargetOs, cpu: Option<TargetCpu>) -> bool {
    os == machine.os && (!is_posix(os) || cpu.is_none_or(|cpu| cpu == machine.cpu))
}

/// The C libraries of the target of `program` and of this machine, when the target's OS is not
/// this one and both are POSIX ones: then `errno` and the answered calls translate.
#[cfg(unix)]
pub(super) fn other_posix_library(program: &Program) -> Option<posix::Libraries> {
    let (os, cpu) = (program.target_os?, program.target_cpu?);
    let target = posix::PosixAbi::of(os, cpu)?;
    let host = posix::PosixAbi::host()?;

    (!is_own_library(Machine::host(), os, Some(cpu))).then_some(posix::Libraries {
        target,
        host,
    })
}

/// How compile-time code of `program` reaches `foreign` on this machine: `None` when it is not a
/// procedure of the C library, or the target's OS is the machine's, so its call is native.
/// Other libraries keep their native lookup, which names a library the machine lacks. Windows
/// targets reach their system API through `windows_native` instead.
pub(super) fn reach(program: &Program, foreign: &ir::Foreign) -> Option<Reach> {
    reach_on(Machine::host(), program, foreign)
}

/// [`reach`], on any machine.
fn reach_on(machine: Machine, program: &Program, foreign: &ir::Foreign) -> Option<Reach> {
    let library = &program.libraries[foreign.library?];
    let target = program.target_os?;

    if !native::is_c_library(&library.name, library.system)
        || is_own_library(machine, target, program.target_cpu)
    {
        return None;
    }

    let symbol = foreign.symbol.as_str();
    let symbol = symbol.strip_suffix("$INODE64").unwrap_or(symbol);
    let posix_both = is_posix(target) && is_posix(machine.os);

    let windows_answers_posix = machine.os == TargetOs::Windows && is_posix(target);

    if foreign.is_data && symbol == "mach_task_self_" && (posix_both || windows_answers_posix) {
        return Some(Reach::Data);
    }

    if SAME_IN_EVERY_C_LIBRARY.contains(&symbol) {
        return Some(Reach::Native);
    }

    if !posix_both {
        let answered = windows_answers_posix
            && !foreign.is_data
            && (HostCall::from_name(symbol).is_some()
                || FileCall::from_name(symbol).is_some()
                || SyncFn::from_name(symbol).is_some());

        return Some(if answered {
            Reach::Answered
        } else {
            Reach::Refused
        });
    }

    if machine.os == TargetOs::MacOS {
        // Darwin's plain `realpath` is the old one, which reads every directory above the path
        // and fails where one of them may not be read; the current one is native here.
        match symbol {
            "realpath" => return Some(Reach::Renamed("realpath$DARWIN_EXTSN")),
            "realpath$DARWIN_EXTSN" => return Some(Reach::Native),
            _ => {}
        }
    }

    if SAME_IN_POSIX_C_LIBRARIES.contains(&symbol) {
        return Some(Reach::Native);
    }

    if let Some(&(_, name)) = POSIX_RENAMED.iter().find(|(name, _)| *name == symbol) {
        return Some(Reach::Renamed(name));
    }

    if let Some(&(linux, darwin)) = POSIX_STREAMS
        .iter()
        .find(|&&(linux, darwin)| symbol == linux || symbol == darwin)
    {
        let name = if machine.os == TargetOs::MacOS {
            darwin
        } else {
            linux
        };

        return Some(if name == symbol {
            Reach::Native
        } else {
            Reach::Renamed(name)
        });
    }

    if !foreign.is_data && POSIX_ANSWERED.contains(&symbol) {
        return Some(Reach::Answered);
    }

    Some(Reach::Refused)
}

/// Whether compile-time code of `program` can call `foreign` on `machine`.
fn answers(machine: Machine, program: &Program, foreign: &ir::Foreign) -> bool {
    let (Some(target), Some(library)) = (program.target_os, foreign.library) else {
        return true;
    };
    let library = &program.libraries[library];
    let symbol = foreign.symbol.as_str();

    // The interpreter runs threads and locks and ends the process itself, on every machine. A
    // library of the program's own is loaded from the machine's build of it.
    if is_own_library(machine, target, program.target_cpu)
        || !library.system
        || ThreadFn::from_name(symbol).is_some()
        || matches!(
            symbol,
            "exit" | "_exit" | "ExitProcess" | "abort" | "atexit"
        )
    {
        return true;
    }

    if target == TargetOs::Windows
        && is_posix(machine.os)
        && (WinFn::from_name(symbol).is_some_and(WinFn::answered_on_posix)
            || SystemCall::from_name(symbol).is_some())
    {
        return true;
    }

    match reach_on(machine, program, foreign) {
        Some(reach) => reach != Reach::Refused,
        // A system library of the target's own: there on the same OS only.
        None => machine.os == target,
    }
}

/// The machines whose compile-time code cannot call foreign procedure `id` of `program`.
pub(in crate::interp) fn machines_without(program: &Program, id: ir::ForeignId) -> Vec<Machine> {
    let foreign = &program.foreigns[id.0 as usize];

    MACHINES
        .into_iter()
        .filter(|&machine| !answers(machine, program, foreign))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Foreign, Library, Sig};

    fn program(cpu: TargetCpu) -> (Program, Foreign) {
        let (os, _) = crate::sema::compiler_host();
        let program = Program {
            target_os: Some(os),
            target_cpu: Some(cpu),
            libraries: vec![Library {
                name: "libc".into(),
                system: true,
                link_always: false,
                no_dll: false,
                base_dir: String::new(),
            }],
            ..Program::default()
        };

        let foreign = Foreign {
            symbol: "stat".into(),
            library: Some(0),
            sig: Sig {
                params: vec![],
                returns: vec![],
                conv: ir::Conv::C,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
            is_data: false,
        };

        (program, foreign)
    }

    #[cfg(unix)]
    fn other_cpu() -> TargetCpu {
        match crate::sema::compiler_host().1 {
            TargetCpu::X64 => TargetCpu::Arm64,
            _ => TargetCpu::X64,
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_host_os_on_another_cpu_is_another_c_library() {
        let (program, foreign) = program(other_cpu());

        assert!(matches!(reach(&program, &foreign), Some(Reach::Answered)));
        assert!(other_posix_library(&program).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn the_host_os_on_the_host_cpu_is_called_natively() {
        let (program, foreign) = program(crate::sema::compiler_host().1);

        assert_eq!(reach(&program, &foreign), None);
        assert!(other_posix_library(&program).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn android_streams_and_paths_are_called_natively_on_a_linux_host() {
        let (mut program, mut foreign) = program(crate::sema::compiler_host().1);

        program.target_os = Some(crate::target::TargetOs::Android);
        foreign.symbol = "fopen".into();

        let (host, _) = crate::sema::compiler_host();
        let expected = match host {
            crate::target::TargetOs::Linux | crate::target::TargetOs::MacOS => Some(Reach::Native),
            _ => Some(Reach::Refused),
        };

        assert_eq!(reach(&program, &foreign), expected);
        foreign.symbol = "stat".into();
        assert!(matches!(reach(&program, &foreign), Some(Reach::Answered)));
    }

    #[cfg(unix)]
    #[test]
    fn a_variable_is_never_answered_as_a_procedure() {
        let (os, cpu) = crate::sema::compiler_host();
        let (mut program, mut foreign) = program(cpu);
        let other = if os == crate::target::TargetOs::MacOS {
            crate::target::TargetOs::Linux
        } else {
            crate::target::TargetOs::MacOS
        };

        program.target_os = Some(other);
        assert!(matches!(reach(&program, &foreign), Some(Reach::Answered)));
        foreign.is_data = true;
        assert_eq!(reach(&program, &foreign), Some(Reach::Refused));
    }

    /// `mach_task_self_` is the variable only the answered Mach calls receive.
    #[test]
    fn every_machine_holds_the_task_of_a_mac_program_it_answers() {
        for machine in MACHINES {
            for cpu in [TargetCpu::X64, TargetCpu::Arm64] {
                let (mut program, mut foreign) = program(cpu);

                program.target_os = Some(TargetOs::MacOS);
                foreign.symbol = "mach_task_self_".into();
                foreign.is_data = true;

                let own = is_own_library(machine, TargetOs::MacOS, Some(cpu));
                let expected = |reach| (!own).then_some(reach);

                assert_eq!(
                    reach_on(machine, &program, &foreign),
                    expected(Reach::Data),
                    "{machine:?}, {cpu:?}"
                );

                foreign.is_data = false;
                assert_eq!(
                    reach_on(machine, &program, &foreign),
                    expected(Reach::Refused),
                    "{machine:?}, {cpu:?}"
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn another_librarys_realpath_is_darwins_current_one() {
        let (_, cpu) = crate::sema::compiler_host();
        let (mut program, mut foreign) = program(cpu);

        program.target_os = Some(crate::target::TargetOs::Linux);
        foreign.symbol = "realpath".into();
        assert_eq!(
            reach(&program, &foreign),
            Some(Reach::Renamed("realpath$DARWIN_EXTSN"))
        );
    }

    fn on(os: TargetOs, symbol: &str, target: TargetOs) -> Option<Reach> {
        let cpu = TargetCpu::X64;
        let (mut program, mut foreign) = program(cpu);

        program.target_os = Some(target);
        foreign.symbol = symbol.into();

        let machine = Machine {
            os,
            cpu,
        };

        reach_on(machine, &program, &foreign)
    }

    #[test]
    fn a_windows_host_answers_clock_memory_environment_and_file_calls() {
        use TargetOs::{Linux, MacOS, Windows};

        for symbol in [
            "clock_gettime",
            "gmtime_r",
            "mmap",
            "setenv",
            "write",
            "fopen",
            "stat$INODE64",
            "realpath$DARWIN_EXTSN",
            "opendir",
        ] {
            assert_eq!(
                on(Windows, symbol, Linux),
                Some(Reach::Answered),
                "{symbol}"
            );
        }

        for symbol in ["malloc", "getenv", "acos"] {
            assert_eq!(on(Windows, symbol, MacOS), Some(Reach::Native), "{symbol}");
        }

        for symbol in ["posix_spawnp", "popen", "socket", "fork"] {
            assert_eq!(on(Windows, symbol, MacOS), Some(Reach::Refused), "{symbol}");
        }

        // A POSIX host has no answers for a Windows program's C library beyond the common one.
        assert_eq!(on(Linux, "_wfopen", Windows), Some(Reach::Refused));
    }

    /// The systems of the machines that cannot call `symbol` of a program for `target`.
    fn lacking(symbol: &str, target: TargetOs) -> Vec<TargetOs> {
        let (mut program, mut foreign) = program(TargetCpu::X64);

        program.target_os = Some(target);
        foreign.symbol = symbol.into();

        let mut systems: Vec<TargetOs> = MACHINES
            .into_iter()
            .filter(|&machine| !answers(machine, &program, &foreign))
            .map(|machine| machine.os)
            .collect();

        systems.dedup();
        systems
    }

    #[test]
    fn a_windows_host_answers_the_thread_schedulers_posix_calls() {
        use TargetOs::{Linux, MacOS};

        for symbol in [
            "sem_init",
            "sem_timedwait",
            "pthread_rwlock_rdlock",
            "pthread_key_create",
            "pthread_getspecific",
            "pthread_attr_init",
            "clock_nanosleep",
        ] {
            assert_eq!(lacking(symbol, Linux), [], "{symbol}");
        }

        assert_eq!(lacking("semaphore_create", MacOS), []);
        assert_eq!(lacking("semaphore_wait", MacOS), []);
    }

    #[test]
    fn the_machines_lacking_a_call_do_not_depend_on_this_one() {
        use TargetOs::{Linux, MacOS, Windows};

        assert_eq!(lacking("fopen", Linux), []);
        assert_eq!(lacking("stat", MacOS), []);
        assert_eq!(lacking("posix_spawn", Linux), [Windows]);
        assert_eq!(lacking("malloc", Linux), []);
        assert_eq!(lacking("getentropy", Linux), []);
        assert_eq!(lacking("sysconf", Linux), []);
        assert_eq!(lacking("localtime", Linux), []);
        assert_eq!(lacking("pthread_create", Linux), []);
        assert_eq!(lacking("fopen", Windows), [MacOS, Linux]);
        assert_eq!(lacking("_wgetenv", Windows), []);
        assert_eq!(lacking("CreateFileW", Windows), []);
        assert_eq!(lacking("CreateProcessW", Windows), [MacOS, Linux]);
        assert_eq!(lacking("CreateNamedPipeW", Windows), [MacOS, Linux]);
        assert_eq!(lacking("CreateJobObjectA", Windows), [MacOS, Linux]);
        assert_eq!(lacking("GetEnvironmentVariableW", Windows), []);
    }

    #[test]
    fn a_macos_host_keeps_the_current_realpath_of_another_cpus_program() {
        let (mut program, mut foreign) = program(TargetCpu::X64);

        program.target_os = Some(TargetOs::MacOS);
        foreign.symbol = "realpath$DARWIN_EXTSN".into();

        let arm = Machine {
            os: TargetOs::MacOS,
            cpu: TargetCpu::Arm64,
        };

        assert_eq!(reach_on(arm, &program, &foreign), Some(Reach::Native));
        assert_eq!(
            on(TargetOs::Linux, "realpath$DARWIN_EXTSN", TargetOs::MacOS),
            Some(Reach::Renamed("realpath"))
        );
    }

    #[test]
    fn the_standard_streams_take_the_name_of_the_machines_library() {
        for machine in MACHINES.into_iter().filter(|machine| is_posix(machine.os)) {
            for target in [TargetOs::Linux, TargetOs::MacOS] {
                for cpu in [TargetCpu::X64, TargetCpu::Arm64] {
                    if is_own_library(machine, target, Some(cpu)) {
                        continue;
                    }

                    let (mut program, mut foreign) = program(cpu);
                    let name = |os| {
                        if os == TargetOs::MacOS {
                            "__stdinp"
                        } else {
                            "stdin"
                        }
                    };

                    program.target_os = Some(target);
                    foreign.symbol = name(target).into();
                    foreign.is_data = true;

                    let expected = if target == machine.os {
                        Reach::Native
                    } else {
                        Reach::Renamed(name(machine.os))
                    };

                    assert_eq!(
                        reach_on(machine, &program, &foreign),
                        Some(expected),
                        "{machine:?}, {target:?}, {cpu:?}"
                    );
                }
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn every_listed_answer_has_an_implementation() {
        for symbol in POSIX_ANSWERED {
            assert!(
                posix::native::PosixFn::from_name(symbol).is_some(),
                "{symbol}"
            );
        }
    }
}
