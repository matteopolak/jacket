//! Every foreign symbol the sandbox answers, in one registry.
//!
//! A symbol belongs to one operating system API ([`Api`]): the C library, Win32 (answered so
//! the editor can check a metaprogram written for Windows) or the Objective-C runtime. The
//! sandbox answers all of them whatever the host is, so `SandboxFn::lookup` is the one place
//! that maps a name to what implements it; the areas match on enum members, never on text.

use crate::macros::raw_enum;

raw_enum! {
    /// A C library procedure the sandbox implements itself.
    pub(in crate::interp) enum LibcFn by name {
        Write = "write",
        WasmWriteString = "wasm_write_string",
        Malloc = "malloc",
        Mmap = "mmap",
        Mmap64 = "mmap64",
        Mprotect = "mprotect",
        Munmap = "munmap",
        Calloc = "calloc",
        Realloc = "realloc",
        Free = "free",
        Memcpy = "memcpy",
        Memmove = "memmove",
        Memset = "memset",
        Memcmp = "memcmp",
        Strlen = "strlen",
        Strcmp = "strcmp",
        Strncmp = "strncmp",
        Exit = "exit",
        ImmediateExit = "_exit",
        Abort = "abort",
        PthreadMutexattrInit = "pthread_mutexattr_init",
        PthreadMutexattrDestroy = "pthread_mutexattr_destroy",
        PthreadMutexattrSettype = "pthread_mutexattr_settype",
        PthreadAttrInit = "pthread_attr_init",
        PthreadAttrDestroy = "pthread_attr_destroy",
        PthreadAttrSetstacksize = "pthread_attr_setstacksize",
        PthreadMutexLock = "pthread_mutex_lock",
        PthreadMutexUnlock = "pthread_mutex_unlock",
        PthreadMutexInit = "pthread_mutex_init",
        PthreadMutexDestroy = "pthread_mutex_destroy",
        Isatty = "isatty",
        Getenv = "getenv",
        JaiHostProvides = "jai_host_provides",
        Strerror = "strerror",
        WasmDebugBreak = "wasm_debug_break",
        Nanosleep = "nanosleep",
        Nanosleep64 = "__nanosleep64",
        Usleep = "usleep",
        Sleep = "sleep",
        SchedYield = "sched_yield",
        Sysconf = "sysconf",
        Getpid = "getpid",
        Getentropy = "getentropy",
        ClockGettime = "clock_gettime",
        ClockGettime64 = "__clock_gettime64",
        Gettimeofday = "gettimeofday",
        Gettimeofday64 = "__gettimeofday64",
        Time = "time",
        Time64 = "__time64",
        GmtimeR = "gmtime_r",
        GmtimeR64 = "__gmtime64_r",
        LocaltimeR = "localtime_r",
        LocaltimeR64 = "__localtime64_r",
        Atof = "atof",
        Strtod = "strtod",
        Strtof = "strtof",
        Setlocale = "setlocale",
        Atoi = "atoi",
        Atol = "atol",
        Atoll = "atoll",
        Strtol = "strtol",
        Strtoll = "strtoll",
        Strtoul = "strtoul",
        Strtoull = "strtoull",
        ErrnoLocation = "__errno_location",
        DarwinError = "__error",
        Getcwd = "getcwd",
        Chdir = "chdir",
        Realpath = "realpath",
        RealpathDarwin = "realpath$DARWIN_EXTSN",
        Access = "access",
        Chmod = "chmod",
        Utimensat = "utimensat",
        Fchmod = "fchmod",
        Flock = "flock",
        Statvfs = "statvfs",
        Statvfs64 = "statvfs64",
        Fstatvfs = "fstatvfs",
        Fstatvfs64 = "fstatvfs64",
        Stat = "stat",
        Lstat = "lstat",
        Fstat = "fstat",
        StatTime64 = "__stat64_time64",
        LstatTime64 = "__lstat64_time64",
        FstatTime64 = "__fstat64_time64",
        Open = "open",
        Open64 = "open64",
        Close = "close",
        Accept = "accept",
        Recv = "recv",
        Send = "send",
        Shutdown = "shutdown",
        Read = "read",
        Lseek = "lseek",
        Lseek64 = "lseek64",
        Fopen = "fopen",
        Fopen64 = "fopen64",
        Fdopen = "fdopen",
        Fclose = "fclose",
        Fflush = "fflush",
        Fread = "fread",
        Fwrite = "fwrite",
        Fseek = "fseek",
        Fseeko = "fseeko",
        Fseeko64 = "fseeko64",
        Ftell = "ftell",
        Ftello = "ftello",
        Ftello64 = "ftello64",
        Rewind = "rewind",
        Feof = "feof",
        Ferror = "ferror",
        Fileno = "fileno",
        Fsync = "fsync",
        Fdatasync = "fdatasync",
        Ftruncate = "ftruncate",
        Ftruncate64 = "ftruncate64",
        Unlink = "unlink",
        Remove = "remove",
        Rename = "rename",
        Link = "link",
        Symlink = "symlink",
        Readlink = "readlink",
        Mkdir = "mkdir",
        Mkdtemp = "mkdtemp",
        Rmdir = "rmdir",
        Opendir = "opendir",
        Readdir = "readdir",
        Readdir64 = "readdir64",
        Closedir = "closedir",
        Pipe = "pipe",
        Pipe2 = "pipe2",
        Socketpair = "socketpair",
        Fork = "fork",
        Vfork = "vfork",
        Execv = "execv",
        Execve = "execve",
        Execvp = "execvp",
        PosixSpawn = "posix_spawn",
        PosixSpawnp = "posix_spawnp",
        PosixSpawnFileActionsInit = "posix_spawn_file_actions_init",
        PosixSpawnFileActionsDestroy = "posix_spawn_file_actions_destroy",
        PosixSpawnFileActionsAdddup2 = "posix_spawn_file_actions_adddup2",
        PosixSpawnFileActionsAddclose = "posix_spawn_file_actions_addclose",
        PosixSpawnFileActionsAddchdir = "posix_spawn_file_actions_addchdir",
        PosixSpawnFileActionsAddchdirNp = "posix_spawn_file_actions_addchdir_np",
        Fcntl = "fcntl",
        FcntlTime64 = "__fcntl_time64",
        Poll = "poll",
        Kill = "kill",
        Waitpid = "waitpid",
        Atexit = "atexit",
        NsGetEnviron = "_NSGetEnviron",
        ShmOpen = "shm_open",
        ShmUnlink = "shm_unlink",
        Fgets = "fgets",
        Getline = "getline",
        Getdelim = "getdelim",
        Fgetc = "fgetc",
        Getc = "getc",
        FgetcUnlocked = "fgetc_unlocked",
        GetcUnlocked = "getc_unlocked",
        Getchar = "getchar",
        GetcharUnlocked = "getchar_unlocked",
        Ungetc = "ungetc",
    }
}

raw_enum! {
    /// A Win32 procedure the sandbox implements itself.
    pub(in crate::interp) enum WinFn by name {
        FlushFileBuffers = "FlushFileBuffers",
        SetEndOfFile = "SetEndOfFile",
        CopyFileW = "CopyFileW",
        CreateHardLinkW = "CreateHardLinkW",
        GetFinalPathNameByHandleW = "GetFinalPathNameByHandleW",
        GetFileAttributesExW = "GetFileAttributesExW",
        GetFileInformationByHandleEx = "GetFileInformationByHandleEx",
        MapViewOfFile = "MapViewOfFile",
        UnmapViewOfFile = "UnmapViewOfFile",
        GetLastError = "GetLastError",
        SetLastError = "SetLastError",
        MultiByteToWideChar = "MultiByteToWideChar",
        WideCharToMultiByte = "WideCharToMultiByte",
        GetSystemTimeAsFileTime = "GetSystemTimeAsFileTime",
        GetSystemTimePreciseAsFileTime = "GetSystemTimePreciseAsFileTime",
        FileTimeToSystemTime = "FileTimeToSystemTime",
        SystemTimeToFileTime = "SystemTimeToFileTime",
        SystemTimeToTzSpecificLocalTimeEx = "SystemTimeToTzSpecificLocalTimeEx",
        TzSpecificLocalTimeToSystemTimeEx = "TzSpecificLocalTimeToSystemTimeEx",
        QueryPerformanceCounter = "QueryPerformanceCounter",
        QueryPerformanceFrequency = "QueryPerformanceFrequency",
        GetCurrentDirectoryW = "GetCurrentDirectoryW",
        SetCurrentDirectoryW = "SetCurrentDirectoryW",
        GetFullPathNameW = "GetFullPathNameW",
        GetLongPathNameW = "GetLongPathNameW",
        GetFileAttributesW = "GetFileAttributesW",
        CreateDirectoryW = "CreateDirectoryW",
        RemoveDirectoryW = "RemoveDirectoryW",
        DeleteFileW = "DeleteFileW",
        MoveFileExW = "MoveFileExW",
        MoveFileW = "MoveFileW",
        CreateFileW = "CreateFileW",
        GetStdHandle = "GetStdHandle",
        CloseHandle = "CloseHandle",
        ReadFile = "ReadFile",
        WriteFile = "WriteFile",
        GetFileSizeEx = "GetFileSizeEx",
        SetFilePointerEx = "SetFilePointerEx",
        FindFirstFileW = "FindFirstFileW",
        FindFirstFileExW = "FindFirstFileExW",
        FindNextFileW = "FindNextFileW",
        FindClose = "FindClose",
        BCryptGenRandom = "BCryptGenRandom",
        GetEnvironmentVariableA = "GetEnvironmentVariableA",
        GetEnvironmentVariableW = "GetEnvironmentVariableW",
        CreatePipe = "CreatePipe",
        CreateProcessW = "CreateProcessW",
        CreateProcessA = "CreateProcessA",
        CreateNamedPipeW = "CreateNamedPipeW",
        ConnectNamedPipe = "ConnectNamedPipe",
        CreateEventW = "CreateEventW",
        ResetEvent = "ResetEvent",
        GetOverlappedResult = "GetOverlappedResult",
        CancelIoEx = "CancelIoEx",
        InitializeProcThreadAttributeList = "InitializeProcThreadAttributeList",
        UpdateProcThreadAttribute = "UpdateProcThreadAttribute",
        DeleteProcThreadAttributeList = "DeleteProcThreadAttributeList",
        CreateJobObjectA = "CreateJobObjectA",
        SetInformationJobObject = "SetInformationJobObject",
        AssignProcessToJobObject = "AssignProcessToJobObject",
        ResumeThread = "ResumeThread",
        GetExitCodeProcess = "GetExitCodeProcess",
        TerminateProcess = "TerminateProcess",
        WaitForSingleObject = "WaitForSingleObject",
        WaitForMultipleObjects = "WaitForMultipleObjects",
        GetCurrentProcessId = "GetCurrentProcessId",
        CreateFileMappingW = "CreateFileMappingW",
        CreateFileMappingA = "CreateFileMappingA",
        OpenFileMappingW = "OpenFileMappingW",
        OpenFileMappingA = "OpenFileMappingA",
        GetSystemInfo = "GetSystemInfo",
        VirtualAlloc = "VirtualAlloc",
        VirtualProtect = "VirtualProtect",
        VirtualFree = "VirtualFree",
    }
}

raw_enum! {
    /// An Objective-C runtime procedure the sandbox implements itself.
    pub(in crate::interp) enum ObjcFn by name {
        SelRegisterName = "sel_registerName",
        SelGetUid = "sel_getUid",
        SelGetName = "sel_getName",
        ClassGetName = "class_getName",
        ObjectGetClassName = "object_getClassName",
        ObjcGetClass = "objc_getClass",
        ObjcLookUpClass = "objc_lookUpClass",
        ObjcGetRequiredClass = "objc_getRequiredClass",
        ObjcGetMetaClass = "objc_getMetaClass",
        ClassGetInstanceSize = "class_getInstanceSize",
        ClassGetSuperclass = "class_getSuperclass",
        MsgSend = "objc_msgSend",
        MsgSendStret = "objc_msgSend_stret",
        MsgSendFpret = "objc_msgSend_fpret",
        MsgSendFpret2 = "objc_msgSend_fpret2",
        MsgSendSuper = "objc_msgSendSuper",
        MsgSendSuperStret = "objc_msgSendSuper_stret",
        MsgSendSuper2 = "objc_msgSendSuper2",
        Dlopen = "dlopen",
        Dlclose = "dlclose",
    }
}

impl WinFn {
    /// Whether a macOS or Linux machine answers it for a compile of a Windows program. The rest
    /// are answered by the sandbox alone: processes, their pipes, jobs and events, and memory
    /// shared between processes.
    pub(in crate::interp) fn answered_on_posix(self) -> bool {
        !matches!(
            self,
            Self::CreatePipe
                | Self::CreateProcessW
                | Self::CreateProcessA
                | Self::CreateNamedPipeW
                | Self::ConnectNamedPipe
                | Self::CreateEventW
                | Self::ResetEvent
                | Self::GetOverlappedResult
                | Self::CancelIoEx
                | Self::InitializeProcThreadAttributeList
                | Self::UpdateProcThreadAttribute
                | Self::DeleteProcThreadAttributeList
                | Self::CreateJobObjectA
                | Self::SetInformationJobObject
                | Self::AssignProcessToJobObject
                | Self::ResumeThread
                | Self::GetExitCodeProcess
                | Self::TerminateProcess
                | Self::WaitForSingleObject
                | Self::WaitForMultipleObjects
                | Self::CreateFileMappingA
                | Self::OpenFileMappingW
                | Self::OpenFileMappingA
        )
    }
}

/// A symbol the sandbox answers, with the API it comes from: the C library, Win32 (answered so
/// the editor can check a metaprogram written for Windows on any host) or the Objective-C
/// runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum SandboxFn {
    Libc(LibcFn),
    Windows(WinFn),
    Objc(ObjcFn),
}

impl SandboxFn {
    /// The implementation of the foreign symbol `name`; macOS's x86-64 names
    /// (`stat$INODE64`) are those of the 64-bit-inode records, the only ones answered.
    pub(in crate::interp) fn lookup(name: &str) -> Option<Self> {
        let name = name.strip_suffix("$INODE64").unwrap_or(name);

        WinFn::from_name(name)
            .map(Self::Windows)
            .or_else(|| ObjcFn::from_name(name).map(Self::Objc))
            .or_else(|| LibcFn::from_name(name).map(Self::Libc))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darwins_x86_64_names_are_answered() {
        for symbol in ["stat", "lstat", "fstat", "opendir", "readdir"] {
            let darwin = format!("{symbol}$INODE64");

            assert_eq!(SandboxFn::lookup(&darwin), SandboxFn::lookup(symbol));
            assert!(SandboxFn::lookup(&darwin).is_some(), "{darwin}");
        }
    }

    #[test]
    fn no_symbol_is_claimed_by_two_apis() {
        let mut seen = crate::fxhash::HashSet::default();
        let names = LibcFn::ALL
            .iter()
            .map(|f| f.name())
            .chain(WinFn::ALL.iter().map(|f| f.name()))
            .chain(ObjcFn::ALL.iter().map(|f| f.name()));

        for name in names {
            assert!(seen.insert(name), "`{name}` is registered twice");
            assert!(SandboxFn::lookup(name).is_some());
        }
    }
}
