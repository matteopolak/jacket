//! Which procedures of a target's C library compile-time code may call on a host whose OS
//! differs, and how: natively, by another name, answered in the target's ABI, or not at all.
use super::super::native;
#[cfg(unix)]
use super::super::posix;
use crate::ir::{self, Program};

/// C library procedures whose arguments, results and effects mean the same in every C library
/// the compiler meets (Linux's, macOS's and the Windows C runtime): memory, strings, numbers
/// of types they all size alike, the environment and process exit. Their failures show only
/// through `errno`, which each library numbers its own way.
const SAME_IN_EVERY_C_LIBRARY: &[&str] = &[
    "malloc", "calloc", "realloc", "free", "memcpy", "memmove", "memset", "memcmp", "memchr",
    "strlen", "strcmp", "strncmp", "strchr", "strrchr", "strstr", "strcpy", "strncpy", "strtod",
    "strtof", "strtoll", "strtoull", "atof", "atoi", "atoll", "getenv", "exit", "_exit", "abort",
    "abs", "sqrt", "sqrtf", "sin", "sinf", "cos", "cosf", "tan", "tanf", "atan2", "atan2f", "pow",
    "powf", "floor", "ceil", "fmod", "log", "exp",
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
    "strcat",
    "strncat",
    "strtok",
    "strtok_r",
    "snprintf",
    "sprintf",
    "printf",
    "fprintf",
    "sscanf",
    "qsort",
    "bsearch",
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
    ("__stdinp", "stdin"),
    ("__stdoutp", "stdout"),
    ("__stderrp", "stderr"),
];

/// How compile-time code reaches a procedure of its target's C library, when the target's OS
/// is not the host's (`reach`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    /// Natively: the procedure means the same in both libraries.
    Native,
    /// Natively, by the host library's name for the same procedure.
    Renamed(&'static str),
    /// By `posix::native`, in the target's ABI over the host's files.
    #[cfg(unix)]
    Answered(posix::native::PosixFn),
    /// A variable the host's library lacks, whose storage `posix::native` holds.
    #[cfg(unix)]
    Data,
    /// Not at all: the host's library does not provide it the same way.
    Refused,
}

/// The C libraries of the target of `program` and of the host, when the target's OS is not
/// the host's and both are POSIX ones: then `errno` and the answered calls translate.
#[cfg(unix)]
pub(super) fn other_posix_library(program: &Program) -> Option<posix::Libraries> {
    let (os, cpu) = (program.target_os?, program.target_cpu?);
    let target = posix::PosixAbi::of(os, cpu)?;
    let host = posix::PosixAbi::host()?;

    (!is_host_library(os, Some(cpu))).then_some(posix::Libraries {
        target,
        host,
    })
}

/// Whether a program for `os` on `cpu` calls the C library the compiler runs on. A POSIX
/// library also differs by CPU: Linux's system call numbers, open flags and `struct stat`, and
/// macOS's `$INODE64` spellings, are not the host's when only the CPU is another.
fn is_host_library(os: crate::target::TargetOs, cpu: Option<crate::target::TargetCpu>) -> bool {
    let (host_os, host_cpu) = crate::sema::compiler_host();
    let posix = |os| {
        matches!(
            os,
            crate::target::TargetOs::Linux
                | crate::target::TargetOs::Android
                | crate::target::TargetOs::MacOS
                | crate::target::TargetOs::IOS
        )
    };

    os == host_os && (!posix(os) || cpu.is_none_or(|cpu| cpu == host_cpu))
}

/// How compile-time code of `program` reaches `foreign` on this host: `None` when it is not a
/// procedure of the C library, or the target's OS is the host's, so its call is native.
/// Other libraries keep their native lookup, which names a library the host lacks. Windows
/// targets reach their system API through `windows_native` instead.
pub(super) fn reach(program: &Program, foreign: &ir::Foreign) -> Option<Reach> {
    use crate::target::TargetOs;
    let library = &program.libraries[foreign.library?];
    let target = program.target_os?;
    let host = crate::sema::compiler_host().0;

    if !native::is_c_library(&library.name, library.system)
        || is_host_library(target, program.target_cpu)
    {
        return None;
    }

    let symbol = foreign.symbol.as_str();

    #[cfg(unix)]
    if foreign.is_data && symbol == "mach_task_self_" && host != TargetOs::MacOS {
        return Some(Reach::Data);
    }

    if SAME_IN_EVERY_C_LIBRARY.contains(&symbol) {
        return Some(Reach::Native);
    }

    let posix = |os| {
        matches!(
            os,
            TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::IOS
        )
    };

    if !(posix(target) && posix(host)) {
        return Some(Reach::Refused);
    }

    // Darwin's plain `realpath` is the old one, which reads every directory above the path
    // and fails where one of them may not be read.
    if symbol == "realpath" && matches!(host, TargetOs::MacOS) {
        return Some(Reach::Renamed("realpath$DARWIN_EXTSN"));
    }

    if SAME_IN_POSIX_C_LIBRARIES.contains(&symbol) {
        return Some(Reach::Native);
    }

    if let Some(&(_, name)) = POSIX_RENAMED.iter().find(|(name, _)| *name == symbol) {
        return Some(Reach::Renamed(name));
    }

    #[cfg(unix)]
    if !foreign.is_data
        && let Some(fun) = posix::native::PosixFn::from_name(symbol)
    {
        return Some(Reach::Answered(fun));
    }

    Some(Reach::Refused)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::ir::{Foreign, Library, Sig};
    use crate::target::TargetCpu;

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

    fn other_cpu() -> TargetCpu {
        match crate::sema::compiler_host().1 {
            TargetCpu::X64 => TargetCpu::Arm64,
            _ => TargetCpu::X64,
        }
    }

    #[test]
    fn the_host_os_on_another_cpu_is_another_c_library() {
        let (program, foreign) = program(other_cpu());

        assert!(matches!(
            reach(&program, &foreign),
            Some(Reach::Answered(_))
        ));
        assert!(other_posix_library(&program).is_some());
    }

    #[test]
    fn the_host_os_on_the_host_cpu_is_called_natively() {
        let (program, foreign) = program(crate::sema::compiler_host().1);

        assert_eq!(reach(&program, &foreign), None);
        assert!(other_posix_library(&program).is_none());
    }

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
        assert!(matches!(
            reach(&program, &foreign),
            Some(Reach::Answered(_))
        ));
    }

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
        assert!(matches!(
            reach(&program, &foreign),
            Some(Reach::Answered(_))
        ));
        foreign.is_data = true;
        assert_eq!(reach(&program, &foreign), Some(Reach::Refused));

        // `mach_task_self_` is the variable only the answered Mach calls receive.
        foreign.symbol = "mach_task_self_".into();

        if os != crate::target::TargetOs::MacOS {
            assert_eq!(reach(&program, &foreign), Some(Reach::Data));
            foreign.is_data = false;
            assert_eq!(reach(&program, &foreign), Some(Reach::Refused));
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
}
