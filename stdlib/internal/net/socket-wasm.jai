// The helpers of the Socket module on WASI preview 1, beside the system's own names in `socket-abi-wasm.jai`.

// A socket handle: the file descriptor. Compare a handle against `INVALID_SOCKET`, never against a number.
// Sources: [@dinkelspiel/prairie, prairie.jai:6], [@smari/jai-redis, module.jai:10], [@rluba/jai-redis, module.jai:2]
Socket :: s32;
INVALID_SOCKET: Socket : -1;
SOCKET_ERROR :: -1;

// The error `get_last_socket_error()` reports when a non-blocking call has nothing to do yet.
// Sources: [@dbechrd/jai-netcode, module.jai:1258], [@pursche/hyperserve, module.jai:800], [@candtechsoftware/jainet, src/modules.jai:95]
SOCKET_WOULDBLOCK :: cast(Wasi.OS_Error_Code) 11;

// Prepares the socket layer and returns whether it is ready. There is nothing to prepare.
// Sources: [@dinkelspiel/prairie, prairie.jai:72], [@smari/jai-redis, module.jai:22], [@rluba/jai-redis, test.jai:2]
socket_init :: inline () -> bool {
    return true;
}

// The error code of the last failed socket call: `errno`.
// Sources: [@rluba/wait_group, examples/example.jai:94], [@dinkelspiel/prairie, prairie.jai:102], [@rluba/jai-redis, module.jai:373]
get_last_socket_error :: inline () -> Wasi.OS_Error_Code {
    return Wasi.errno();
}

// Switches `s` between blocking and non-blocking mode. WASI cannot change it, so this is `false`, with the error `ENOSYS`
// (and the failure logged, as everywhere else).
// Sources: [@rluba/wait_group, examples/example.jai:44], [@rluba/cluster, cluster.jai:169], [@pursche/wait_group, examples/example.jai:44]
set_blocking :: (s: Socket, blocking: bool) -> bool {
    unsupported();
    report_error();

    return false;
}

// Turns TCP keep-alive probes on `s` on or off. WASI has no socket options, so this is `false`, with the error `ENOSYS`
// (and the failure logged).
// Sources: [@rluba/hyperserve, module.jai:851], [@smari/jai-redis, module.jai:89], [@rluba/jai-redis, module.jai:436]
set_keepalive :: (s: Socket, keepalive: bool, idle_seconds_before_keepalive: s32 = 0, keepalive_interval_seconds: s32 = 0, num_keepalive_attempts: s32 = 0) -> bool {
    unsupported();
    report_error();

    return false;
}

// Closes the socket `s` points to and sets it to `INVALID_SOCKET`. A handle that is already `INVALID_SOCKET` is left alone.
// Sources: [@dinkelspiel/prairie, prairie.jai:81], [@smari/jai-redis, module.jai:79], [@rluba/jai-redis, module.jai:16]
close_and_reset :: (s: *Socket, loc := #caller_location) {
    if s.* != INVALID_SOCKET {
        if Wasi.close(s.*) != 0 report_error();
        s.* = INVALID_SOCKET;
    }
}

// Whether descriptor `fd` is in `set`; 0 for a null set and for a descriptor outside the set.
// Sources: [@dirthutgames/emberborn-voxel, modules/enet/module.jai:1324], [@dbechrd/dlb_001, enet/enet.jai:370], [@rytc/enet-jai, enet.jai:1322]
FD_ISSET :: (fd: s32, set: *fd_set) -> s32 {
    if !fits_set(fd, set) return 0;
    bits := cast(*u8) set;
    if (bits[fd / 8] & ((cast(u8) 1) << (fd % 8))) != 0 return 1;
    return 0;
}

// Adds descriptor `fd` to `set`; one past the set's capacity is ignored.
// Sources: [@dirthutgames/emberborn-voxel, modules/enet/module.jai:1314], [@dbechrd/dlb_001, enet/enet.jai:368], [@rytc/enet-jai, enet.jai:1312]
FD_SET :: (fd: s32, set: *fd_set) {
    if fd >= size_of(fd_set) * 8 return;
    assert(fits_set(fd, set));
    (cast(*u8) set)[fd / 8] |= (cast(u8) 1) << (fd % 8);
}

// Removes descriptor `fd` from `set`.
// Sources: [@dbechrd/dlb_001, enet/enet.jai:369]
FD_CLR :: (fd: s32, set: *fd_set) {
    if fd >= size_of(fd_set) * 8 return;
    assert(fits_set(fd, set));
    (cast(*u8) set)[fd / 8] &= ~((cast(u8) 1) << (fd % 8));
}

#scope_module
// The result of a `bind` that was refused before reaching the system: `-1`, with the socket error set to invalid argument.
refuse_address :: () -> s32 {
    Wasi.set_errno(cast(Wasi.OS_Error_Code) Wasi.EINVAL);

    return -1;
}

#scope_file
Wasi :: #import "internal/files/wasi-libc";
#import "internal/descriptor-set";
#import "Basic";
