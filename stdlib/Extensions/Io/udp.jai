// UDP for fibers. A datagram arrives whole or not at all, in any order, and may be lost or repeated.
// Every procedure that can wait (`send_to`, `receive_from`, `send`, `receive`, `close`, and
// `udp_connect` with a name to look up) blocks only the calling fiber and must run inside `io_run`.
// `with_deadline` and `cancel` work on them as on TCP.
//
// ```jai,ignore
// socket, error := udp_bind(":9000");
// buffer: [1500] u8;
// while true {
//     count, from, error := receive_from(socket, buffer);
//     if error != .NONE && error != .TRUNCATED break;
//     send_to(socket, array_view(buffer, 0, count), from);
// }
// ```

// A UDP socket, from [udp_bind] (any peer) or [udp_connect] (one peer). Close it with [close].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, error := Io.udp_bind("127.0.0.1:0");
//     assert(error == .NONE);
//     assert(Io.close(socket) == .NONE);
// });
// ```
Udp_Socket :: struct {
    handle: Handle;
    family: Address_Family;
    // Made by [udp_connect]: it has one peer.
    connected: bool;
}

// Opens a socket bound to `text`, a literal such as `"127.0.0.1:0"`, `":9000"` or `"[::]:0"`.
// Port 0 picks a free one; see `local_address`. A client that only sends binds port 0 too.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, error := Io.udp_bind("127.0.0.1:0");
//     assert(error == .NONE);
//     defer Io.close(socket);
//
//     address, _ := Io.local_address(socket);
//     assert(address.port != 0);
//
//     _, bad := Io.udp_bind("not an address");
//     assert(bad == .INVALID);
// });
// ```
udp_bind :: (text: string) -> Udp_Socket, Io_Error {
    address, ok := parse_address(text);
    if !ok return .{}, .INVALID;

    return udp_bind(address);
}

// [udp_bind] for an [Address] already built. It returns `.INVALID` for an address with no family,
// and the system's error (`.ADDRESS_IN_USE`, `.PERMISSION_DENIED`, ...) when the bind fails.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, error := Io.udp_bind(Io.address_v4(127, 0, 0, 1, 0));
//     assert(error == .NONE);
//     Io.close(socket);
//
//     _, invalid := Io.udp_bind(Io.Address.{});
//     assert(invalid == .INVALID);
// });
// ```
udp_bind :: (address: Address) -> Udp_Socket, Io_Error {
    current_fiber();

    storage: Sock_Storage;
    length := to_sockaddr(address, *storage);

    if length == 0 return .{}, .INVALID;

    socket, error := udp_socket(address.family);
    if error != .NONE return .{}, error;

    result := sys_prepare_datagram(socket.handle.fd, false);
    if result >= 0 result = sys_bind(socket.handle.fd, *storage, length);

    if result < 0 {
        error = error_from_result(result);
        discard_handle(socket.handle);

        return .{}, error;
    }

    return socket, .NONE;
}

// Opens a socket whose one peer is `address`, for [send] and [receive]: only datagrams from that
// address arrive. Nothing goes over the network, so success does not mean that anyone listens.
// A later [send] or [receive] may return `.CONNECTION_REFUSED` if the system learns that nobody does.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     server, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(server);
//     address, _ := Io.local_address(server);
//
//     client, error := Io.udp_connect(address);
//     assert(error == .NONE);
//     defer Io.close(client);
//
//     assert(Io.send(client, "ping") == .NONE);
//     buffer: [16] u8;
//     count, from, failure := Io.receive_from(server, buffer);
//     assert(failure == .NONE && count == 4);
//
//     Io.send_to(server, "pong", from);
//     count, failure = Io.receive(client, buffer);
//     assert(failure == .NONE && string.{ count, buffer.data } == "pong");
// });
// ```
udp_connect :: (address: Address) -> Udp_Socket, Io_Error {
    current_fiber();

    storage: Sock_Storage;
    length := to_sockaddr(address, *storage);

    if length == 0 return .{}, .INVALID;

    socket, error := udp_socket(address.family);
    if error != .NONE return .{}, error;

    result := sys_prepare_datagram(socket.handle.fd, true);
    if result >= 0 result = sys_connect_datagram(socket.handle.fd, *storage, length);

    if result < 0 {
        error = error_from_result(result);
        discard_handle(socket.handle);

        return .{}, error;
    }

    socket.connected = true;

    return socket, .NONE;
}

// [udp_connect] to `"host:port"`, `"1.2.3.4:80"` or `"[::1]:80"`, looking `host` up if it is a
// name and taking the address [resolve] gives.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, error := Io.udp_connect("127.0.0.1:9000");
//     assert(error == .NONE);
//     Io.close(socket);
// });
// ```
udp_connect :: (target: string) -> Udp_Socket, Io_Error {
    address, literal := parse_address(target);
    if literal return udp_connect(address);

    split := -1;

    for target {
        if it == #char ":" split = it_index;
    }

    if split < 0 return .{}, .INVALID;

    port, ok := parse_decimal(string.{ target.count - split - 1, target.data + split + 1 }, 65535);
    if !ok return .{}, .INVALID;

    resolved, error := resolve(string.{ split, target.data }, cast(u16) port);
    if error != .NONE return .{}, error;

    return udp_connect(resolved);
}

// Sends `data` as one datagram to `to`, which must be of the socket's address family. `.NONE`
// means the system took it, not that it arrived. An empty `data` is a valid datagram. It returns
// `.INVALID` for a datagram too large to send (over 65507 bytes on IPv4; macOS allows 9216 by
// default) and on a socket from [udp_connect], which uses [send]. Stay under about 1200 bytes to
// cross the internet unfragmented.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     server, _ := Io.udp_bind("127.0.0.1:0");
//     client, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(server);
//     defer Io.close(client);
//
//     address, _ := Io.local_address(server);
//     assert(Io.send_to(client, u8.[1, 2, 3], address) == .NONE);
// });
// ```
send_to :: (socket: Udp_Socket, data: [] u8, to: Address) -> Io_Error {
    if socket.connected return .INVALID;

    datagram: Datagram;
    datagram.data = data;
    datagram.peer_length = to_sockaddr(to, *datagram.peer);

    if datagram.peer_length == 0 || to.family != socket.family return .INVALID;

    return datagram_send(socket, *datagram);
}

// The `send_to` for a `string`: sends the bytes of `text`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(socket);
//
//     address, _ := Io.local_address(socket);
//     assert(Io.send_to(socket, "to myself", address) == .NONE);
// });
// ```
send_to :: (socket: Udp_Socket, text: string, to: Address) -> Io_Error {
    return send_to(socket, ([] u8).{ text.count, text.data }, to);
}

// Waits for the next datagram and puts it in `buffer`. It returns its size and its sender. A size
// of 0 is an empty datagram, not an end. If the datagram was larger than `buffer`, the error is
// `.TRUNCATED`: `buffer` is full, the sender is valid and the rest is lost. 65535 bytes hold any
// datagram. An empty `buffer` is `.INVALID`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(socket);
//     address, _ := Io.local_address(socket);
//
//     Io.send_to(socket, "hello", address);
//     Io.send_to(socket, "too long", address);
//
//     buffer: [5] u8;
//     count, from, error := Io.receive_from(socket, buffer);
//     assert(error == .NONE && count == 5 && from.port == address.port);
//
//     count, from, error = Io.receive_from(socket, buffer);
//     assert(error == .TRUNCATED && string.{ count, buffer.data } == "too l");
//
//     Io.with_deadline(10, #code {
//         count, from, error = Io.receive_from(socket, buffer);
//     });
//     assert(error == .TIMED_OUT);
// });
// ```
receive_from :: (socket: Udp_Socket, buffer: [] u8) -> s64, Address, Io_Error {
    if buffer.count == 0 return 0, .{}, .INVALID;

    datagram: Datagram;
    datagram.data = buffer;
    datagram.peer_length = size_of(Sock_Storage);

    count, error := datagram_receive(socket, *datagram);

    if error != .NONE && error != .TRUNCATED return 0, .{}, error;

    return count, from_sockaddr(*datagram.peer), error;
}

// Sends `data` as one datagram to the peer of a [udp_connect] socket; see [send_to] for the rest.
// It returns `.NOT_CONNECTED` on a socket from [udp_bind].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     bound, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(bound);
//     assert(Io.send(bound, u8.[1]) == .NOT_CONNECTED);
//
//     address, _ := Io.local_address(bound);
//     client, _ := Io.udp_connect(address);
//     defer Io.close(client);
//     assert(Io.send(client, u8.[1]) == .NONE);
// });
// ```
send :: (socket: Udp_Socket, data: [] u8) -> Io_Error {
    if !socket.connected return .NOT_CONNECTED;

    datagram: Datagram;
    datagram.data = data;

    return datagram_send(socket, *datagram);
}

// The `send` for a `string`: sends the bytes of `text`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     client, _ := Io.udp_connect("127.0.0.1:9000");
//     defer Io.close(client);
//     assert(Io.send(client, "hello") == .NONE);
// });
// ```
send :: (socket: Udp_Socket, text: string) -> Io_Error {
    return send(socket, ([] u8).{ text.count, text.data });
}

// [receive_from] for a [udp_connect] socket, whose sender is always its peer. It returns
// `.NOT_CONNECTED` on a socket from [udp_bind].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     server, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(server);
//     address, _ := Io.local_address(server);
//     client, _ := Io.udp_connect(address);
//     defer Io.close(client);
//
//     Io.send(client, "?");
//     buffer: [8] u8;
//     _, from, _ := Io.receive_from(server, buffer);
//     Io.send_to(server, "!", from);
//
//     count, error := Io.receive(client, buffer);
//     assert(error == .NONE && string.{ count, buffer.data } == "!");
// });
// ```
receive :: (socket: Udp_Socket, buffer: [] u8) -> s64, Io_Error {
    if !socket.connected return 0, .NOT_CONNECTED;

    count, _, error := receive_from(socket, buffer);

    return count, error;
}

// The address this socket is bound to; with `udp_bind(":0")`, which port it got.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, _ := Io.udp_bind("127.0.0.1:0");
//     defer Io.close(socket);
//
//     address, error := Io.local_address(socket);
//     assert(error == .NONE && address.port != 0);
// });
// ```
local_address :: (socket: Udp_Socket) -> Address, Io_Error {
    return socket_address(socket.handle, false);
}

// Closes the socket. Fibers still waiting on it return `.CLOSED`. Works for a canceled fiber too,
// so `defer close(socket)` always cleans up. With `now` it closes at once without waiting and
// without waking such fibers; use it only where the code cannot block.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     socket, _ := Io.udp_bind("127.0.0.1:0");
//     assert(Io.close(socket) == .NONE);
// });
// ```
close :: (socket: Udp_Socket, now := false) -> Io_Error {
    if now {
        close_without_waiting(socket.handle);

        return .NONE;
    }

    return close_handle(socket.handle);
}

#scope_file

udp_socket :: (family: Address_Family) -> Udp_Socket, Io_Error {
    fd := sys_socket(family_number(family), sockets_nonblocking(), datagram = true);
    if fd < 0 return .{}, error_from_result(fd);

    socket: Udp_Socket;
    socket.handle = .{ fd, .SOCKET };
    socket.family = family;

    return socket, .NONE;
}

datagram_send :: (socket: Udp_Socket, datagram: *Datagram) -> Io_Error {
    datagram_prepare(datagram);

    op := begin_op(.SEND_TO, socket.handle);
    op.buffer = datagram;

    error := await_op(op);
    code := -op.result;

    end_op(op);

    if error != .NONE return datagram_error(error, code);

    return .NONE;
}

datagram_receive :: (socket: Udp_Socket, datagram: *Datagram) -> s64, Io_Error {
    datagram_prepare(datagram);

    op := begin_op(.RECV_FROM, socket.handle);
    op.buffer = datagram;

    error := await_op(op);
    result := op.result;

    end_op(op);

    if error != .NONE return 0, datagram_error(error, -result);
    if datagram_truncated(datagram) return result, .TRUNCATED;

    return result, .NONE;
}
