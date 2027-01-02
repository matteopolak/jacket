// Bindings to the POSIX C library: file and directory operations, processes, threads, signals and dynamic
// loading, using each platform's own declarations.
//
// On Linux, [stat], [lstat] and [fstat] fill the same `stat_t` record on every architecture.
//
// A record that shares its name with a function has `_t` added to it: `stat_t`, `sigaction_t` and `wait_t`.
//
// The descriptors of `socket`, `accept` and `socketpair` are not passed on to a program started later, as in `Socket`;
// `fcntl(fd, F_SETFD, 0)` passes one on. `pipe` and `accept4` behave as the C library's do.

#assert OS == .LINUX || OS == .MACOS || OS == .ANDROID || OS == .IOS, "POSIX requires its documented native platform";

// Each part of the declarations (`internal/bindings/posix/<part>`, one for each group of headers) is imported here, so
// `#import "POSIX"` names everything the C headers declare. The library's own code imports just the parts it uses, so a
// project that ships its own `POSIX` module never reaches the library internals.
using Posix_Types :: #import "internal/bindings/posix/types";
using Posix_Platform :: #import "internal/bindings/posix/platform";
using Posix_Limits :: #import "internal/bindings/posix/limits";
using Posix_Errno :: #import "internal/bindings/posix/errno";
using Posix_Time :: #import "internal/bindings/posix/time";
using Posix_Memory :: #import "internal/bindings/posix/memory";
using Posix_Signals :: #import "internal/bindings/posix/signals";
using Posix_Threads :: #import "internal/bindings/posix/threads";
using Posix_Poll :: #import "internal/bindings/posix/poll";
using Posix_Process :: #import "internal/bindings/posix/process";
using Posix_Users :: #import "internal/bindings/posix/users";
using Posix_Terminal :: #import "internal/bindings/posix/terminal";
// `socket`, `accept` and `socketpair` come from `internal/net/close-on-exec`, as `Socket`'s do, so a program that
// imports both modules sees one of each. Android's `socketpair` takes a pointer to the first descriptor here and the
// array in `Socket`, so both stay.
using,except(socket, accept, socketpair) Posix_Sockets :: #import "internal/bindings/posix/sockets";
Close_On_Exec :: #import "internal/net/close-on-exec";

// A new socket's descriptor, or -1. A program started later does not inherit it.
//
// ```jai,skip_on(windows, wasm)
// fd := socket(AF_INET, .STREAM, .TCP);
// assert(fd >= 0);
// defer close(fd);
//
// assert(fcntl(fd, F_GETFD, 0) & FD_CLOEXEC != 0);
// ```
// Sources: [@spec-opengroup-posix-socket, socket]
socket :: Close_On_Exec.socket;

// The descriptor of the next connection to the listening socket `fd`, or -1. `address` and `length`, both null or both
// given, receive the peer's address. A program started later does not inherit the connection.
//
// ```jai,skip_on(windows, wasm)
// // `fd` is not a listening socket, so there is nothing to accept.
// fd := socket(AF_INET, .STREAM, .TCP);
// defer close(fd);
//
// assert(accept(fd, null, null) == -1);
// ```
// Sources: [@spec-opengroup-posix-accept, accept]
accept :: Close_On_Exec.accept;

// Two sockets connected to each other, or -1. A program started later inherits neither. On Android `fds` points to the
// first of two descriptors.
//
// ```jai,skip_on(windows, wasm, android)
// fds: [2] s32;
// assert(socketpair(AF_UNIX, .STREAM, cast(IPPROTO) 0, *fds) == 0);
// defer {
//     close(fds[0]);
//     close(fds[1]);
// }
//
// assert(fcntl(fds[1], F_GETFD, 0) & FD_CLOEXEC != 0);
// ```
// Sources: [@spec-opengroup-posix-socketpair, socketpair]
socketpair :: Close_On_Exec.socketpair;

using Posix_Dynamic_Loading :: #import "internal/bindings/posix/dynamic-loading";
using Posix_Stdlib :: #import "internal/bindings/posix/stdlib";
using Posix_Text :: #import "internal/bindings/posix/text";
using Posix_Files :: #import "internal/bindings/posix/files";
using Posix_Syscalls :: #import "internal/bindings/posix/syscalls";
using Posix_Mach :: #import "internal/bindings/posix/mach";
using Posix_Mach_Semaphore :: #import "internal/bindings/posix/mach_semaphore";
using Posix_System :: #import "internal/bindings/posix/system";
