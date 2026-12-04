// The Win32 and Winsock calls the Windows backends make, and the Windows versions of the `sys_*`
// calls of platform.jai. The calls come from the generated bindings (`Windows_Api`, `Winsock`); only
// what those lack is declared here. Io keeps HANDLE and SOCKET values as `s64` in its own
// structures (they are pointer sized, and -1 is INVALID_HANDLE_VALUE and INVALID_SOCKET), and
// `as_handle` and `as_socket` give them their Windows types at each call.
//
// Everything here returns a result of 0 or more, or the negative Win32/Winsock error number, like
// the POSIX versions return the negative errno.

#scope_module

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api";
    Winsock :: #import "Socket";

    HANDLE :: Windows_Api.HANDLE;
    SOCKET :: Winsock.SOCKET;

    as_handle :: inline (value: s64) -> HANDLE {
        return cast(HANDLE) value;
    }

    as_socket :: inline (value: s64) -> SOCKET {
        return cast(SOCKET) value;
    }

    // Calls and types the generated bindings do not have. `kernel32` is declared in stacks.jai.

    GetQueuedCompletionStatusEx :: (CompletionPort: HANDLE, lpCompletionPortEntries: *OVERLAPPED_ENTRY, ulCount: u32, ulNumEntriesRemoved: *u32, dwMilliseconds: u32, fAlertable: Windows_Api.BOOL) -> Windows_Api.BOOL #foreign kernel32;
    PostQueuedCompletionStatus :: (CompletionPort: HANDLE, dwNumberOfBytesTransferred: u32, dwCompletionKey: u64, lpOverlapped: *Windows_Api.OVERLAPPED) -> Windows_Api.BOOL #foreign kernel32;
    CancelIoEx :: (hFile: HANDLE, lpOverlapped: *Windows_Api.OVERLAPPED) -> Windows_Api.BOOL #foreign kernel32;
    GetActiveProcessorCount :: (GroupNumber: u16) -> u32 #foreign kernel32;
    GetEnvironmentVariableA :: (lpName: *u8, lpBuffer: *u8, nSize: u32) -> u32 #foreign kernel32;
    SetEvent :: (hEvent: HANDLE) -> Windows_Api.BOOL #foreign kernel32;

    // What GetQueuedCompletionStatusEx returns for each packet.
    OVERLAPPED_ENTRY :: struct {
        lpCompletionKey: u64;
        lpOverlapped: *Windows_Api.OVERLAPPED;
        Internal: u64;
        dwNumberOfBytesTransferred: u32;
    }

    LPFN_ACCEPTEX :: #type (sListenSocket: SOCKET, sAcceptSocket: SOCKET, lpOutputBuffer: *void, dwReceiveDataLength: u32, dwLocalAddressLength: u32, dwRemoteAddressLength: u32, lpdwBytesReceived: *u32, lpOverlapped: *Windows_Api.OVERLAPPED) -> Windows_Api.BOOL #c_call;
    LPFN_CONNECTEX :: #type (s: SOCKET, name: *Winsock.sockaddr, namelen: s32, lpSendBuffer: *void, dwSendDataLength: u32, lpdwBytesSent: *u32, lpOverlapped: *Windows_Api.OVERLAPPED) -> Windows_Api.BOOL #c_call;
    RTL_NT_STATUS_TO_DOS_ERROR :: #type (Status: s32) -> u32 #c_call;

    INFINITE :: 0xffff_ffff;
    ERROR_TIMEOUT :: 1460;
    ERROR_HANDLE_EOF :: 38;
    GENERIC_READ :: 0x8000_0000;
    GENERIC_WRITE :: 0x4000_0000;
    FILE_APPEND_DATA :: 0x4;
    FILE_SHARE_ALL :: Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    INVALID_FILE_ATTRIBUTES :: 0xffff_ffff;

    SIO_GET_EXTENSION_FUNCTION_POINTER :: 0xC800_0006;
    SO_UPDATE_ACCEPT_CONTEXT :: 0x700B;
    SO_UPDATE_CONNECT_CONTEXT :: 0x7010;

    // Completion keys of the packets that belong to no operation.
    KEY_OPERATION :: 0;
    KEY_WAKE :: 1;
    KEY_RING :: 2;

    // The most a single WSASend takes. A send of a large buffer only completes when the peer has
    // taken all of it, and one that is canceled half way may report no progress; in pieces of a
    // socket buffer's size the caller can count what went out.
    SEND_CHUNK :: 1 << 16;

    // The length AcceptEx wants reserved for each of the two addresses it writes.
    ACCEPT_ADDRESS_BYTES :: 44;

    // The calling thread's last Win32 error.
    win_error :: () -> s64 {
        return cast(s64) Windows_Api.GetLastError();
    }

    // The calling thread's last Winsock error.
    wsa_error :: () -> s64 {
        return cast(s64) Winsock.WSAGetLastError();
    }

    // The extension function `guid` names, for a socket of this provider, or null.
    win_extension :: (socket: SOCKET, guid: Windows_Api.GUID) -> *void {
        copy := guid;
        function: *void;
        returned: u32;

        result := Winsock.WSAIoctl(socket, SIO_GET_EXTENSION_FUNCTION_POINTER, *copy, size_of(Windows_Api.GUID), *function, size_of(*void), *returned, null, null);

        if result != 0 return null;

        return function;
    }

    GUID_ACCEPT_EX :: Windows_Api.GUID.{ 0xB5367DF1, 0xCBAC, 0x11CF, .[0x95, 0xCA, 0x00, 0x80, 0x5F, 0x48, 0xA1, 0x92] };
    GUID_CONNECT_EX :: Windows_Api.GUID.{ 0x25A207B9, 0xDDF3, 0x4660, .[0x8E, 0xE9, 0x76, 0xE5, 0x8C, 0x74, 0x06, 0x3E] };

    // The Win32 error behind an NTSTATUS, the way a completion packet reports failures.
    win_status_error :: (status: s32) -> s64 {
        if status >= 0 return 0;

        ntdll := Windows_Api.GetModuleHandleA("ntdll.dll");
        function := cast(RTL_NT_STATUS_TO_DOS_ERROR) Windows_Api.GetProcAddress(ntdll, "RtlNtStatusToDosError");

        if !function return E_INVAL;

        return cast(s64) function(status);
    }

    // Win32 errors with no `E_*` constant of their own that mean one of the portable errors.
    windows_error :: (code: s64) -> Io_Error {
        if code == {
            case 3; return .NOT_FOUND;
            case 183; return .ALREADY_EXISTS;
            case 32; return .PERMISSION_DENIED;
            case 39; return .NO_SPACE;
            case 123; return .INVALID;
            case 161; return .INVALID;
            case 206; return .INVALID;
            case 64; return .CONNECTION_RESET;
            case 232; return .BROKEN_PIPE;
            case 121; return .TIMED_OUT;
            case 1225; return .CONNECTION_REFUSED;
            case 1229; return .NOT_CONNECTED;
            case 1230; return .CONNECTION_RESET;
            case 1231; return .NETWORK_UNREACHABLE;
            case 1232; return .HOST_UNREACHABLE;
            case 1234; return .CONNECTION_REFUSED;
            case 1236; return .CONNECTION_ABORTED;
            case 10013; return .PERMISSION_DENIED;
            case 10022; return .INVALID;
            case 10024; return .TOO_MANY_OPEN_FILES;
            case 10050; return .NETWORK_UNREACHABLE;
            case 10052; return .CONNECTION_RESET;
            case 10058; return .BROKEN_PIPE;
        }

        return .OTHER;
    }

    // The sys_* calls

    env_text :: (name: *u8, buffer: *[256] u8) -> string {
        length := GetEnvironmentVariableA(name, buffer.data, 255);
        if length == 0 || length > 255 return "";

        return string.{ length, buffer.data };
    }

    // A socket that completion packets will be reported for: overlapped, not inherited, and tied
    // to the running scheduler's port.
    sys_socket :: (family: s32, nonblocking: bool) -> s64 {
        socket := Winsock.WSASocketW(family, .STREAM, .TCP, null, 0, Winsock.WSA_FLAG_OVERLAPPED | Winsock.WSA_FLAG_NO_HANDLE_INHERIT);
        if socket == Winsock.INVALID_SOCKET return -wsa_error();

        port := current_scheduler().engine.iocp.port;

        if !Windows_Api.CreateIoCompletionPort(cast(HANDLE) socket, as_handle(port), KEY_OPERATION, 0) {
            error := win_error();
            Winsock.closesocket(socket);

            return -error;
        }

        return cast(s64) socket;
    }

    wsa_checked :: (result: s32) -> s64 {
        if result != 0 return -wsa_error();

        return 0;
    }

    sys_set_option :: (fd: s64, level: s32, name: s32, value: s32) -> s64 {
        copy := value;

        return wsa_checked(Winsock.setsockopt(as_socket(fd), level, name, cast(*u8) *copy, size_of(s32)));
    }

    // Windows has no SO_REUSEPORT, and its SO_REUSEADDR lets other programs take the port over. A
    // plain listener therefore asks for the opposite (exclusive use); one that wants to share the
    // port between threads uses SO_REUSEADDR, which on Windows does not balance connections: the
    // system hands them to one of the listeners.
    sys_prepare_listener :: (fd: s64, reuse_port: bool) -> s64 {
        if reuse_port return sys_set_option(fd, SOL_SOCKET, SO_REUSEADDR, 1);

        return sys_set_option(fd, SOL_SOCKET, Winsock.SO_EXCLUSIVEADDRUSE, 1);
    }

    sys_bind :: (fd: s64, address: *Sock_Storage, length: u32) -> s64 {
        return wsa_checked(Winsock.bind(as_socket(fd), cast(*Winsock.sockaddr) address, cast(s32) length));
    }

    sys_listen :: (fd: s64, backlog: s32) -> s64 {
        return wsa_checked(Winsock.listen(as_socket(fd), backlog));
    }

    sys_socket_name :: (fd: s64, address: *Sock_Storage, peer: bool) -> s64 {
        length: s32 = size_of(Sock_Storage);

        if peer return wsa_checked(Winsock.getpeername(as_socket(fd), cast(*Winsock.sockaddr) address, *length));

        return wsa_checked(Winsock.getsockname(as_socket(fd), cast(*Winsock.sockaddr) address, *length));
    }

    sys_shutdown :: (fd: s64, how: s32) -> s64 {
        return wsa_checked(Winsock.shutdown(as_socket(fd), how));
    }

    sys_socket_error :: (fd: s64) -> s64 {
        return E_UNSUPPORTED;
    }

    // Opens `path` (UTF-8) for overlapped IO. The POSIX flags of files.jai are translated.
    sys_open :: (path: *u8, flags: s32, mode: u32) -> s64 {
        length := 0;
        while path[length] length += 1;

        wide := cast(*u16) alloc((length + 1) * 2);

        defer free(wide);

        converted := Windows_Api.MultiByteToWideChar(Windows_Api.CP_UTF8, 0, path, cast(s32) length, wide, cast(s32) length);
        if converted <= 0 && length > 0 return -E_INVAL;

        wide[converted] = 0;

        access: u32;
        write := (flags & 3) != O_RDONLY;

        if (flags & 3) == O_RDWR access = GENERIC_READ | GENERIC_WRITE;
        else if (flags & O_APPEND) access = FILE_APPEND_DATA;
        else if write access = GENERIC_WRITE;
        else access = GENERIC_READ;

        creation: u32 = Windows_Api.OPEN_EXISTING;

        if flags & O_CREAT {
            if flags & O_EXCL creation = Windows_Api.CREATE_NEW;
            else if flags & O_TRUNC creation = Windows_Api.CREATE_ALWAYS;
            else creation = Windows_Api.OPEN_ALWAYS;
        }

        handle := Windows_Api.CreateFileW(wide, access, FILE_SHARE_ALL, null, creation, Windows_Api.FILE_ATTRIBUTE_NORMAL | Windows_Api.FILE_FLAG_OVERLAPPED, null);

        if handle == Windows_Api.INVALID_HANDLE_VALUE {
            error := win_error();

            // Opening a directory for writing is "access denied" here; say what is wrong.
            if error == E_ACCES {
                attributes := Windows_Api.GetFileAttributesW(wide);
                if attributes != INVALID_FILE_ATTRIBUTES && (attributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY) != 0 return -E_ISDIR;
            }

            return -error;
        }

        // With an IoRing the file is not tied to the port: the ring reports on its own.
        iocp := current_scheduler().engine.iocp;

        if iocp.ring == 0 {
            if !Windows_Api.CreateIoCompletionPort(handle, as_handle(iocp.port), KEY_OPERATION, 0) {
                error := win_error();
                Windows_Api.CloseHandle(handle);

                return -error;
            }
        }

        return cast(s64) handle;
    }

    sys_close :: (fd: s64) -> s64 {
        if Windows_Api.CloseHandle(as_handle(fd)) == 0 return -win_error();

        return 0;
    }

    // Closes a socket or file. Operations still under way on it complete with the cancel error.
    sys_close_handle :: (handle: Handle) -> s64 {
        CancelIoEx(as_handle(handle.fd), null);

        if handle.kind == .SOCKET {
            if Winsock.closesocket(as_socket(handle.fd)) != 0 return -wsa_error();

            return 0;
        }

        return sys_close(handle.fd);
    }

    sys_processors :: () -> s64 {
        // ALL_PROCESSOR_GROUPS
        count := GetActiveProcessorCount(0xffff);
        if count < 1 return 1;

        return count;
    }

    sys_file_size :: (fd: s64) -> s64 {
        size: Windows_Api.LARGE_INTEGER;

        if Windows_Api.GetFileSizeEx(as_handle(fd), *size) == 0 return -win_error();

        return size.QuadPart;
    }

    // POSIX-only calls, which the readiness backends make and no Windows backend ever reaches.

    sys_pipe :: (fds: *[2] s32, nonblocking: bool) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_accept :: (fd: s64, address: *Sock_Storage, length: *u32) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_connect :: (fd: s64, address: *Sock_Storage, length: u32) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_recv :: (fd: s64, buffer: *void, length: s64) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_peek :: (fd: s64) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_send :: (fd: s64, buffer: *void, length: s64) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_read :: (fd: s64, buffer: *void, length: s64, offset: s64) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_write :: (fd: s64, buffer: *void, length: s64, offset: s64) -> s64 {
        return -E_UNSUPPORTED;
    }
}
