//! Every foreign symbol the sandbox answers, in one registry.
//!
//! A symbol belongs to one operating system API ([`Api`]): the C library, Win32 (answered so
//! the editor can check a metaprogram written for Windows) or the Objective-C runtime. The
//! sandbox answers all of them whatever the host is, so `SandboxCall::lookup` is the one place
//! that maps a name to what implements it; the areas match on enum members, never on text. File
//! calls are named in `files/calls.rs`.

use crate::interp::clock::TimeCall;
use crate::interp::files::calls::FileCall;
use crate::interp::mapping::MapCall;
use crate::interp::spawn::SpawnCall;
use crate::macros::raw_enum;

raw_enum! {
    /// A C library procedure the sandbox implements itself.
    pub(in crate::interp) enum LibcFn by name {
        Write = "write",
        WasmWriteString = "wasm_write_string",
        Malloc = "malloc",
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
        SchedYield = "sched_yield",
        Sysconf = "sysconf",
        Getpid = "getpid",
        Getentropy = "getentropy",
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
        Close = "close",
        Accept = "accept",
        Recv = "recv",
        Send = "send",
        Shutdown = "shutdown",
        Read = "read",
        Fread = "fread",
        Feof = "feof",
        Socketpair = "socketpair",
        Fork = "fork",
        Vfork = "vfork",
        Execv = "execv",
        Execve = "execve",
        Execvp = "execvp",
        Poll = "poll",
        Kill = "kill",
        Waitpid = "waitpid",
        Atexit = "atexit",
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

/// What the sandbox does for a foreign symbol: the API it comes from (the C library, Win32,
/// answered so the editor can check a metaprogram written for Windows on any host, or the
/// Objective-C runtime) and the procedure there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) enum SandboxCall {
    Windows(WinFn),
    Objc(ObjcFn),
    /// A C library procedure: what one of the sandbox's areas does for it (`area`), or the time
    /// (`time`), file (`file`), process (`process`) or mapping (`mapping`) operation it is. It
    /// has at least one; a descriptor may be a pipe's or the standard input's, which the areas
    /// answer before the files.
    Library {
        area: Option<LibcFn>,
        time: Option<TimeCall>,
        file: Option<FileCall>,
        process: Option<SpawnCall>,
        mapping: Option<MapCall>,
    },
}

impl SandboxCall {
    /// The description of the foreign symbol `name`; macOS's x86-64 names (`stat$INODE64`) are
    /// those of the 64-bit-inode records, the only ones answered.
    pub(in crate::interp) fn lookup(name: &str) -> Option<Self> {
        let name = name.strip_suffix("$INODE64").unwrap_or(name);

        if let Some(fun) = WinFn::from_name(name) {
            return Some(Self::Windows(fun));
        }

        if let Some(fun) = ObjcFn::from_name(name) {
            return Some(Self::Objc(fun));
        }

        let (area, time, file, process, mapping) = (
            LibcFn::from_name(name),
            TimeCall::from_name(name),
            FileCall::from_name(name),
            SpawnCall::from_name(name).filter(|call| call.supervised()),
            MapCall::from_name(name).filter(|call| call.sandboxed()),
        );
        let known = area.is_some()
            || time.is_some()
            || file.is_some()
            || process.is_some()
            || mapping.is_some();

        known.then_some(Self::Library {
            area,
            time,
            file,
            process,
            mapping,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(SandboxCall::lookup(name).is_some());
        }
    }
}
