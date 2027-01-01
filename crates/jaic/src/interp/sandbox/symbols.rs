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
use crate::interp::params::{GuestAddr, calls};
use crate::interp::spawn::SpawnCall;
use crate::interp::windows_types::Handle;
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
        ExitProcess = "ExitProcess",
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

calls! {
    /// The Win32 procedures answered in place of Windows, by the sandbox (`windows.rs`,
    /// `win_children.rs`) and, for a compile of a Windows program, by this machine
    /// (`windows_native.rs`). Each reports failure through its result and the last error.
    pub(in crate::interp) enum WinFn => WinRequest;
    FlushFileBuffers(file: Handle) = "FlushFileBuffers",
    SetEndOfFile(file: Handle) = "SetEndOfFile",
    CopyFileW(from_at: GuestAddr, to_at: GuestAddr, keep_existing: u32) = "CopyFileW",
    CreateHardLinkW(link_at: GuestAddr, existing_at: GuestAddr, security: u64) = "CreateHardLinkW",
    GetFinalPathNameByHandleW(file: Handle, buffer_at: GuestAddr, capacity: u32, flags: u32) = "GetFinalPathNameByHandleW",
    GetFileAttributesExW(path_at: GuestAddr, level: u32, record_at: GuestAddr) = "GetFileAttributesExW",
    GetFileInformationByHandleEx(file: Handle, class: u32, record_at: GuestAddr, capacity: u32) = "GetFileInformationByHandleEx",
    MapViewOfFile(mapping: Handle, access: u32, offset_high: u32, offset_low: u32, wanted: u64) = "MapViewOfFile",
    UnmapViewOfFile(view_at: GuestAddr) = "UnmapViewOfFile",
    GetLastError() = "GetLastError",
    SetLastError(code: u32) = "SetLastError",
    FormatMessageW() = "FormatMessageW",
    MultiByteToWideChar(code_page: u32, flags: u32, text_at: GuestAddr, text_length: i32, wide_at: GuestAddr, wide_length: i32) = "MultiByteToWideChar",
    WideCharToMultiByte(code_page: u32, flags: u32, wide_at: GuestAddr, wide_length: i32, text_at: GuestAddr, text_length: i32, default_at: GuestAddr, used_at: GuestAddr) = "WideCharToMultiByte",
    GetSystemTimeAsFileTime(time_at: GuestAddr) = "GetSystemTimeAsFileTime",
    GetSystemTimePreciseAsFileTime(time_at: GuestAddr) = "GetSystemTimePreciseAsFileTime",
    FileTimeToSystemTime(time_at: GuestAddr, system_at: GuestAddr) = "FileTimeToSystemTime",
    SystemTimeToFileTime(system_at: GuestAddr, time_at: GuestAddr) = "SystemTimeToFileTime",
    SystemTimeToTzSpecificLocalTimeEx(zone_at: GuestAddr, from_at: GuestAddr, to_at: GuestAddr) = "SystemTimeToTzSpecificLocalTimeEx",
    TzSpecificLocalTimeToSystemTimeEx(zone_at: GuestAddr, from_at: GuestAddr, to_at: GuestAddr) = "TzSpecificLocalTimeToSystemTimeEx",
    QueryPerformanceCounter(count_at: GuestAddr) = "QueryPerformanceCounter",
    QueryPerformanceFrequency(frequency_at: GuestAddr) = "QueryPerformanceFrequency",
    GetCurrentDirectoryW(capacity: u32, buffer_at: GuestAddr) = "GetCurrentDirectoryW",
    SetCurrentDirectoryW(path_at: GuestAddr) = "SetCurrentDirectoryW",
    GetFullPathNameW(path_at: GuestAddr, capacity: u32, buffer_at: GuestAddr, file_part_at: GuestAddr) = "GetFullPathNameW",
    GetLongPathNameW(path_at: GuestAddr, buffer_at: GuestAddr, capacity: u32) = "GetLongPathNameW",
    GetFileAttributesW(path_at: GuestAddr) = "GetFileAttributesW",
    CreateDirectoryW(path_at: GuestAddr, security: u64) = "CreateDirectoryW",
    RemoveDirectoryW(path_at: GuestAddr) = "RemoveDirectoryW",
    DeleteFileW(path_at: GuestAddr) = "DeleteFileW",
    MoveFileExW(from_at: GuestAddr, to_at: GuestAddr, flags: u32) = "MoveFileExW",
    MoveFileW(from_at: GuestAddr, to_at: GuestAddr) = "MoveFileW",
    CreateFileW(path_at: GuestAddr, access: u32, share: u32, security: u64, disposition: u32, attributes: u32, template: u64) = "CreateFileW",
    GetStdHandle(which: u32) = "GetStdHandle",
    CloseHandle(object: Handle) = "CloseHandle",
    ReadFile(file: Handle, buffer_at: GuestAddr, wanted: u32, done_at: GuestAddr, overlapped_at: GuestAddr) = "ReadFile",
    WriteFile(file: Handle, buffer_at: GuestAddr, wanted: u32, done_at: GuestAddr, overlapped_at: GuestAddr) = "WriteFile",
    GetFileSizeEx(file: Handle, size_at: GuestAddr) = "GetFileSizeEx",
    SetFilePointerEx(file: Handle, distance: u64, position_at: GuestAddr, method: u32) = "SetFilePointerEx",
    FindFirstFileW(pattern_at: GuestAddr, data_at: GuestAddr) = "FindFirstFileW",
    FindFirstFileExW(pattern_at: GuestAddr, level: u32, data_at: GuestAddr, search: u32, filter_at: GuestAddr, flags: u32) = "FindFirstFileExW",
    FindNextFileW(find: Handle, data_at: GuestAddr) = "FindNextFileW",
    FindClose(find: Handle) = "FindClose",
    BCryptGenRandom(algorithm: u64, buffer_at: GuestAddr, wanted: u32, flags: u32) = "BCryptGenRandom",
    GetEnvironmentVariableA(name_at: GuestAddr, buffer_at: GuestAddr, capacity: u32) = "GetEnvironmentVariableA",
    GetEnvironmentVariableW(name_at: GuestAddr, buffer_at: GuestAddr, capacity: u32) = "GetEnvironmentVariableW",
    CreatePipe() = "CreatePipe",
    CreateProcessW(application_at: GuestAddr, line_at: GuestAddr, process_security: u64, thread_security: u64, inherit: u32, flags: u32, environment_at: GuestAddr, directory_at: GuestAddr, startup_at: GuestAddr, information_at: GuestAddr) = "CreateProcessW",
    CreateProcessA(application_at: GuestAddr, line_at: GuestAddr, process_security: u64, thread_security: u64, inherit: u32, flags: u32, environment_at: GuestAddr, directory_at: GuestAddr, startup_at: GuestAddr, information_at: GuestAddr) = "CreateProcessA",
    CreateNamedPipeW(name_at: GuestAddr, open_mode: u32) = "CreateNamedPipeW",
    ConnectNamedPipe(pipe: Handle) = "ConnectNamedPipe",
    CreateEventW(security: u64, manual: u32, set: u32, name_at: GuestAddr) = "CreateEventW",
    ResetEvent(event: Handle) = "ResetEvent",
    GetOverlappedResult(file: Handle, overlapped_at: GuestAddr, done_at: GuestAddr, wait: u32) = "GetOverlappedResult",
    CancelIoEx(file: Handle, overlapped_at: GuestAddr) = "CancelIoEx",
    InitializeProcThreadAttributeList(list_at: GuestAddr, wanted: u32, flags: u32, size_at: GuestAddr) = "InitializeProcThreadAttributeList",
    UpdateProcThreadAttribute() = "UpdateProcThreadAttribute",
    DeleteProcThreadAttributeList() = "DeleteProcThreadAttributeList",
    CreateJobObjectA() = "CreateJobObjectA",
    SetInformationJobObject(job: Handle, class: u32, record_at: GuestAddr, capacity: u32) = "SetInformationJobObject",
    AssignProcessToJobObject(job: Handle, process: Handle) = "AssignProcessToJobObject",
    ResumeThread(thread: Handle) = "ResumeThread",
    GetExitCodeProcess(process: Handle, code_at: GuestAddr) = "GetExitCodeProcess",
    TerminateProcess(process: Handle) = "TerminateProcess",
    WaitForSingleObject(object: Handle, milliseconds: u32) = "WaitForSingleObject",
    WaitForMultipleObjects(wanted: u32, handles_at: GuestAddr, all: u32, milliseconds: u32) = "WaitForMultipleObjects",
    GetCurrentProcessId() = "GetCurrentProcessId",
    CreateFileMappingW(file: Handle, security: u64, protection: u32, size_high: u32, size_low: u32, name_at: GuestAddr) = "CreateFileMappingW",
    CreateFileMappingA() = "CreateFileMappingA",
    OpenFileMappingW() = "OpenFileMappingW",
    OpenFileMappingA() = "OpenFileMappingA",
    GetSystemInfo(info_at: GuestAddr) = "GetSystemInfo",
    VirtualAlloc(address: GuestAddr, size: u64, kind: u32, protection: u32) = "VirtualAlloc",
    VirtualProtect(address: GuestAddr, size: u64, protection: u32, old_at: GuestAddr) = "VirtualProtect",
    VirtualFree(address: GuestAddr, size: u64, kind: u32) = "VirtualFree",
}

impl WinFn {
    /// The call with `args`.
    #[inline]
    pub(in crate::interp) fn read(self, args: &[u64]) -> WinRequest {
        self.request(args)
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
