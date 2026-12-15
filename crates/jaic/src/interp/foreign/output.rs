//! Which foreign calls can put text on the terminal, so the build status line goes down first.
use super::{COVERAGE_MARK, KEEPS_MEMORY_SYMBOLS, UNOBSERVABLE_SYMBOLS};

/// Calls that write to a descriptor, which is their first argument: they reach the terminal only
/// when it is standard output or error, or a terminal.
pub(super) const DESCRIPTOR_WRITES: &[&str] = &["write", "_write", "writev", "pwrite", "pwrite64"];

/// Calls that cannot print: sleeping, files and directories, the clock, the environment, the
/// working directory, waiting on descriptors and loading libraries. A call to anything else may print (`system`, `dprintf`, `printf` and
/// `fwrite` on a stream, a spawned child, a library's own output), so the status line goes down
/// before it.
const QUIET_SYMBOLS: &[&str] = &[
    "nanosleep",
    "usleep",
    "sleep",
    "clock_nanosleep",
    "sched_yield",
    COVERAGE_MARK,
    // Streams opened and read: a write to a stream may reach the terminal, these never do.
    "fopen",
    "fopen64",
    "fclose",
    "fread",
    "fseek",
    "fseeko",
    "ftell",
    "ftello",
    "feof",
    "ferror",
    "fileno",
    "clearerr",
    "rewind",
    // Waiting for descriptors and child processes, and a child's pipes.
    "poll",
    "ppoll",
    "select",
    "pselect",
    "pipe",
    "pipe2",
    "dup",
    "dup2",
    "fcntl",
    "waitpid",
    "wait4",
    // Error numbers, loading libraries and looking up Objective-C names.
    "__error",
    "__errno_location",
    "dlopen",
    "dlsym",
    "dlclose",
    "dlerror",
    "sel_registerName",
    "objc_getClass",
    "objc_getMetaClass",
    "class_getInstanceSize",
    "gmtime_r",
    "localtime_r",
    "open",
    "open64",
    "openat",
    "creat",
    "close",
    "read",
    "pread",
    "pread64",
    "readv",
    "lseek",
    "lseek64",
    "ftruncate",
    "fsync",
    "fdatasync",
    "stat",
    "stat64",
    "lstat",
    "lstat64",
    "fstat",
    "fstat64",
    "fstatat",
    "access",
    "faccessat",
    "mkdir",
    "mkdirat",
    "rmdir",
    "unlink",
    "unlinkat",
    "rename",
    "renameat",
    "symlink",
    "readlink",
    "chmod",
    "fchmod",
    "opendir",
    "fdopendir",
    "readdir",
    "readdir64",
    "closedir",
    "realpath",
    "getcwd",
    "chdir",
    "getenv",
    "setenv",
    "unsetenv",
    "clock_gettime",
    "gettimeofday",
    "mach_absolute_time",
    "mach_timebase_info",
    "time",
    "mmap",
    "munmap",
    "mprotect",
    "getpid",
    "getpagesize",
    "sysconf",
    "CreateFileW",
    "CreateFileA",
    "ReadFile",
    "CloseHandle",
    "SetFilePointerEx",
    "GetFileSizeEx",
    "GetFileAttributesW",
    "GetFileAttributesExW",
    "CreateDirectoryW",
    "DeleteFileW",
    "FindFirstFileW",
    "FindNextFileW",
    "FindClose",
    "GetCurrentDirectoryW",
    "GetEnvironmentVariableW",
    "QueryPerformanceCounter",
    "QueryPerformanceFrequency",
    "GetSystemTimeAsFileTime",
    "GetTickCount64",
    "Sleep",
];

/// Might the call leave the terminal untouched, whatever its arguments? Descriptor writes
/// depend on them ([`reaches_terminal`]).
pub(super) fn is_quiet(symbol: &str) -> bool {
    KEEPS_MEMORY_SYMBOLS.contains(&symbol) && !DESCRIPTOR_WRITES.contains(&symbol)
        || UNOBSERVABLE_SYMBOLS.contains(&symbol)
        || QUIET_SYMBOLS.contains(&symbol)
        || symbol.starts_with("pthread_")
}

/// Can this call put text on the terminal, so the status line must go down first? Writes to a
/// descriptor do so for standard output, standard error or a terminal; a file, a pipe or a
/// socket leave it alone. Known quiet calls never do; any other call may.
pub(super) fn reaches_terminal(symbol: &str, args: &[u64]) -> bool {
    if DESCRIPTOR_WRITES.contains(&symbol) {
        return args.first().is_none_or(|&fd| descriptor_is_terminal(fd));
    }

    !is_quiet(symbol)
}

/// Is `fd` standard output, standard error or a terminal?
fn descriptor_is_terminal(fd: u64) -> bool {
    if fd == 1 || fd == 2 {
        return true;
    }

    #[cfg(unix)]
    #[allow(unsafe_code)]
    if let Ok(raw) = i32::try_from(fd) {
        // SAFETY: only asks whether the number is a terminal; a closed one answers no.
        return rustix::termios::isatty(unsafe { std::os::fd::BorrowedFd::borrow_raw(raw) });
    }

    false
}

#[cfg(test)]
mod tests {
    use super::reaches_terminal;

    #[test]
    fn file_calls_leave_the_status_line_up() {
        for symbol in [
            "open",
            "read",
            "close",
            "fstat",
            "lseek",
            "mkdir",
            "opendir",
            "readdir",
            "realpath",
            "getcwd",
            "clock_gettime",
            "mach_absolute_time",
            "getenv",
            "CreateFileW",
            // A build program that reads files through streams, waits on a child process or
            // loads a library must not keep the line down: it does these all the time.
            "fopen",
            "fclose",
            "fread",
            "fseeko",
            "ftello",
            "ferror",
            "poll",
            "pipe",
            "waitpid",
            "dlopen",
            "dlsym",
            "__error",
            "sel_registerName",
            "objc_getClass",
        ] {
            assert!(!reaches_terminal(symbol, &[3, 0, 0]), "{symbol}");
        }
    }

    #[test]
    fn writes_reach_the_terminal_only_by_descriptor() {
        let dir = std::env::temp_dir().join(format!("jaic-status-{}", std::process::id()));
        let file = std::fs::File::create(&dir).unwrap();
        #[cfg(unix)]
        let fd = std::os::fd::AsRawFd::as_raw_fd(&file) as u64;
        #[cfg(not(unix))]
        let fd = 99;

        for symbol in ["write", "writev", "pwrite"] {
            assert!(!reaches_terminal(symbol, &[fd, 0, 0]), "{symbol} to a file");
            assert!(reaches_terminal(symbol, &[1, 0, 0]), "{symbol} to stdout");
            assert!(reaches_terminal(symbol, &[2, 0, 0]), "{symbol} to stderr");
        }

        drop(file);
        let _ = std::fs::remove_file(&dir);
    }

    #[test]
    fn unknown_and_stream_calls_still_take_the_line_down() {
        for symbol in [
            "printf",
            "puts",
            "fwrite",
            "fflush",
            "system",
            "posix_spawn",
            "fork",
            "some_library_call",
        ] {
            assert!(reaches_terminal(symbol, &[3, 0, 0]), "{symbol}");
        }
    }
}
