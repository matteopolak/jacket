// A socket handle: Winsock's `SOCKET` here, an `s32` file descriptor on Unix. Compare against
// `INVALID_SOCKET`, never a number.
//
// ```jai,skip_on(wasm)
// s: Socket = INVALID_SOCKET;
// assert(s == INVALID_SOCKET);
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:6], [@smari/jai-redis, module.jai:10], [@rluba/jai-redis, module.jai:2]
Socket :: SOCKET;
// The value that stands for no socket.
// Sources: [@dinkelspiel/prairie, prairie.jai:75], [@rluba/jai-redis, module.jai:2], [@rytc/enet-jai, enet.jai:270]
INVALID_SOCKET :: cast(Socket) 0xffffffffffffffff;
// The value a socket call returns when it fails.
// Sources: [@dinkelspiel/prairie, prairie.jai:80], [@rytc/enet-jai, enet.jai:1376], [@commrade-goad/jai-wasm-dom, modules/HTTP_Server/modules/mysocket/module.jai:82]
SOCKET_ERROR :: -1;
// The error `get_last_socket_error()` gives when a non-blocking call has nothing to do yet.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
// s := socket(AF_INET, .SOCK_DGRAM, .UDP);
// defer close_and_reset(*s);
// assert(set_blocking(s, false));
//
// buffer: [8] u8;
// assert(bind(s, "127.0.0.1", 0) == 0);
// assert(recv(s, buffer.data, buffer.count, cast(MSG) 0) == -1);
// assert(get_last_socket_error() == SOCKET_WOULDBLOCK);
// ```
// Sources: [@dbechrd/jai-netcode, module.jai:1258], [@candtechsoftware/jainet, src/modules.jai:95], [@pursche/hyperserve, module.jai:800]
SOCKET_WOULDBLOCK :: WSAEWOULDBLOCK;
// The error a non-blocking `connect` leaves while the connection is still being made. On Windows it
// is the same as `SOCKET_WOULDBLOCK`; on Unix it differs.
SOCKET_WOULDBLOCK_CONNECT :: SOCKET_WOULDBLOCK;

// Builds a Winsock `ioctlsocket` control code from a group character, a command number and the type of its argument.
IOW :: Control.IOW;

// Official Winsock2 FIONBIO encoding; the character literal form is incomplete.
// Sources: [@rytc/enet-jai, enet.jai:1252], [@dirthutgames/emberborn-voxel, modules/enet/module.jai:1254]
FIONBIO :: #run IOW(102, 126, u32);

// Starts Winsock 2.2 and returns whether it is ready.
//
// Winsock counts the calls, so calling it again is harmless. A failure is logged through `context.logger` and returns
// false. Call it once before the first socket call; on Unix it only returns true.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:72], [@smari/jai-redis, module.jai:22], [@rluba/jai-redis, test.jai:2]
socket_init :: () -> bool {
    data: WSADATA;
    status := WSAStartup(WINSOCK_VERSION, *data);

    if status != 0 {
        text := sprint("Winsock initialization error %\n", status);
        defer free(text);
        context.logger(text, context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false;
    }

    return true;
}

// The error code of the last failed socket call on this thread: `WSAGetLastError` on Windows, `errno` on Unix.
//
// Read it straight after the call that failed. Compare it with `SOCKET_WOULDBLOCK`, `SOCKET_WOULDBLOCK_CONNECT` or the
// `WSAE...` constants.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// // Nothing listens on port 1, so the connection is refused.
// address: sockaddr_in;
// address.sin_family = AF_INET;
// address.sin_port = htons(1);
// #if OS == .WINDOWS address.sin_addr.S_un.S_addr = htonl(INADDR_LOOPBACK);
// else address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
// length: socklen_t = size_of(sockaddr_in);
// assert(connect(s, cast(*sockaddr) *address, length) != 0);
// assert(get_last_socket_error() != 0);
// ```
// Sources: [@rluba/wait_group, examples/example.jai:94], [@dinkelspiel/prairie, prairie.jai:102], [@rluba/jai-redis, module.jai:373]
get_last_socket_error :: inline () -> Windows_Api.OS_Error_Code {
    return WSAGetLastError();
}

// Switches `s` between blocking and non-blocking mode and returns whether it worked.
//
// In non-blocking mode `recv`, `send`, `accept` and `connect` return an error instead of waiting, and
// `get_last_socket_error()` is `SOCKET_WOULDBLOCK`. Reads and writes can then move fewer bytes than asked for. A failure is
// logged through `context.logger`. New sockets start in blocking mode.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// assert(set_blocking(s, false));
// assert(set_blocking(s, true));
// ```
// Sources: [@rluba/wait_group, examples/example.jai:44], [@pursche/wait_group, examples/example.jai:44], [@rluba/cluster, cluster.jai:169]
set_blocking :: (s: Socket, blocking: bool) -> bool {
    nonblocking: u32 = 1;
    if blocking nonblocking = 0;

    if ioctlsocket(s, FIONBIO, *nonblocking) != 0 {
        report_error();
        return false;
    }

    return true;
}

// Turns TCP keep-alive probes on `s` on or off and returns whether it worked.
//
// With `keepalive` false the probes are switched off and the timings are ignored. When it is true, each timing that is
// above zero replaces the system default: seconds of idleness before the first probe, seconds between probes, and the
// number of unanswered probes before the connection is dropped. Zero keeps the system's value. A failure is logged through
// `context.logger` and returns false; options already set stay set.
//
// Winsock counts the two timings in milliseconds; they are converted from seconds here. The probe count is applied only where
// the system has the option (Windows 10 and later) and is otherwise left at the system's own.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// assert(set_keepalive(s, true));
// assert(set_keepalive(s, true, 30, 5, 4));
// assert(set_keepalive(s, false));
// ```
// Sources: [@smari/jai-redis, module.jai:89], [@rluba/jai-redis, module.jai:436], [@rluba/hyperserve, module.jai:851]
set_keepalive :: (s: Socket, keepalive: bool, idle_seconds_before_keepalive: s32 = 0, keepalive_interval_seconds: s32 = 0, num_keepalive_attempts: s32 = 0) -> bool {
    enabled: s32;
    if keepalive enabled = 1;

    if setsockopt(s, SOL_SOCKET, SO_KEEPALIVE, cast(*u8) *enabled, 4) != 0 {
        report_error();
        return false;
    }

    if !keepalive return true;

    // Two hours before the first probe and one second between them are what the system uses when none is set.
    options := tcp_keepalive.{ 1, Control.keepalive_milliseconds(idle_seconds_before_keepalive, 7200000), Control.keepalive_milliseconds(keepalive_interval_seconds, 1000) };
    returned: u32;

    if WSAIoctl(s, SIO_KEEPALIVE_VALS, *options, size_of(tcp_keepalive), null, 0, *returned, null, null) != 0 {
        report_error();
        return false;
    }

    if num_keepalive_attempts > 0 setsockopt(s, cast(s32) IPPROTO.TCP, TCP_KEEPCNT, cast(*u8) *num_keepalive_attempts, 4);

    return true;
}

// Closes the socket `s` points to and sets it to `INVALID_SOCKET`.
//
// A handle that is already `INVALID_SOCKET` is left alone, so it is safe to call twice. A failing close is logged through
// `context.logger` but the handle is reset anyway.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// assert(s != INVALID_SOCKET);
//
// close_and_reset(*s);
// assert(s == INVALID_SOCKET);
// close_and_reset(*s); // safe to repeat
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:81], [@smari/jai-redis, module.jai:79], [@rluba/jai-redis, module.jai:16]
close_and_reset :: (s: *Socket, loc := #caller_location) {
    if s.* != INVALID_SOCKET {
        status := closesocket(s.*);
        if status != 0 report_error();
        s.* = INVALID_SOCKET;
    }
}

// Adds `fd` to `set`. A socket already in the set is not added twice, and a full set (`fd_array.count` sockets, 64 by
// default) ignores further sockets without an error.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// set: fd_set;
// FD_SET(s, *set);
// assert(FD_ISSET(s, *set) != 0);
// ```
// Sources: [@rytc/enet-jai, enet.jai:1312], [@dirthutgames/emberborn-voxel, modules/enet/module.jai:1314], [@dbechrd/dlb_001, enet/enet.jai:368]
FD_SET :: (fd: Socket, set: *fd_set) {
    Control.add_descriptor(fd, set);
}

// Removes `fd` from `set`, shifting the later sockets down. A socket that is not in the set is ignored.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// set: fd_set;
// FD_SET(s, *set);
// FD_CLR(s, *set);
// assert(FD_ISSET(s, *set) == 0);
// ```
// Sources: [@dbechrd/dlb_001, enet/enet.jai:369]
FD_CLR :: (fd: Socket, set: *fd_set) {
    Control.remove_descriptor(fd, set);
}

// Returns nonzero when `fd` is in `set` and 0 when it is not. A null set holds no socket, so it reads 0.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// set: fd_set;
// assert(FD_ISSET(s, *set) == 0);
// FD_SET(s, *set);
// assert(FD_ISSET(s, *set) != 0);
// assert(FD_ISSET(s, null) == 0);
// ```
// Sources: [@rytc/enet-jai, enet.jai:1322], [@dirthutgames/emberborn-voxel, modules/enet/module.jai:1324], [@dbechrd/dlb_001, enet/enet.jai:370]
FD_ISSET :: (fd: Socket, set: *fd_set) -> s32 {
    if set == null return 0;

    return __WSAFDIsSet(fd, set);
}

#scope_module
// The result of a `bind` that was refused before reaching the system: `-1`, with the socket error set to invalid argument.
refuse_address :: () -> s32 {
    WSASetLastError(WSAEINVAL);

    return -1;
}

#scope_file
#import "Basic";
Windows_Api :: #import "internal/bindings/windows-api";

Control :: #import "internal/net/winsock-control";
