// test: skip_on(.WASM, reason = "wasm has no processes")
// test: skip_on(.WINDOWS, reason = "the program starts sleep")
// A program started while a socket is open does not keep it open: a closed listener's port is free again, and no
// descriptor the socket calls return is passed on.
#import "Basic";
#import "Process";
#import "Socket";
Files :: #import "internal/bindings/posix/files";

// Whether a program this one starts gets `descriptor`.
inherited :: (descriptor: s32) -> bool {
    flags := Files.fcntl(descriptor, Files.F_GETFD);

    assert(flags >= 0, "fcntl of %", descriptor);

    return flags & Files.FD_CLOEXEC == 0;
}

listener_on :: (port: u16) -> Socket {
    listener := socket(AF_INET, .SOCK_STREAM, .TCP);

    assert(listener != INVALID_SOCKET);
    assert(!inherited(listener), "socket");
    assert(bind(listener, "127.0.0.1", port) == 0, "bind to port %: error %", port, get_last_socket_error());
    assert(listen(listener, 4) == 0);

    return listener;
}

main :: () {
    assert(socket_init());

    listener := listener_on(0);
    local: sockaddr_in;
    length: socklen_t = size_of(sockaddr_in);

    assert(getsockname(listener, cast(*sockaddr) *local, *length) == 0);
    port := ntohs(local.sin_port);

    child: Process;

    assert(create_process(*child, "sleep", "60"));

    defer {
        kill_process(*child);
        deinit(*child);
    }

    close_and_reset(*listener);
    listener = listener_on(port);

    client := socket(AF_INET, .SOCK_STREAM, .TCP);

    assert(connect(client, cast(*sockaddr) *local, length) == 0);
    server, peer := accept(listener);

    assert(server != INVALID_SOCKET && peer.sin_family == AF_INET);
    assert(!inherited(server), "accept");

    pair: [2] s32;

    assert(socketpair(AF_UNIX, .SOCK_STREAM, cast(IPPROTO) 0, *pair) == 0);
    assert(!inherited(pair[0]) && !inherited(pair[1]), "socketpair");

    close_and_reset(*client);
    close_and_reset(*server);
    close_and_reset(*listener);
}

// Ours: close-on-exec sockets
//= exit 0
