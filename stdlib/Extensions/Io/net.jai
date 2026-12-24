// TCP for fibers: addresses, listeners and streams. Every procedure that can wait (`accept`,
// `connect`, `read`, `write`, `close`, `resolve`) blocks only the calling fiber and must run on a
// fiber, inside `io_run`. They return what happened and an `Io_Error`; `platform_code()` has the
// system's own number when the error is `.OTHER`.
//
// ```jai,ignore
// listener, error := tcp_listen(":8080");
// while true {
//     conn, error := accept(listener);
//     if error != .NONE break;
//     spawn(handle, conn);
// }
// ```

// The IP version of an `Address`: `IPV4`, `IPV6`, or `NONE` for an `Address` that was never filled in (and for what
// `parse_address` returns when the text is not an address).
//
// ```jai
// Io :: #import "Extensions/Io";
//
// address, ok := Io.parse_address("[::1]:8080");
// assert(ok && address.family == .IPV6 && address.port == 8080);
//
// address, ok = Io.parse_address("127.0.0.1:80");
// assert(ok && address.family == .IPV4);
//
// address, ok = Io.parse_address("not an address");
// assert(!ok && address.family == .NONE);
// ```
Address_Family :: enum u8 {
    NONE;
    IPV4;
    IPV6;
}

// An IP address and port. `bytes` is in network order; an IPv4 address uses the first four. Build
// one with [address_v4] or [parse_address].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// address := Io.address_v4(10, 0, 0, 1, 8080);
// assert(address.port == 8080 && address.bytes[0] == 10 && address.bytes[3] == 1);
// ```
Address :: struct {
    family: Address_Family;
    // In host order.
    port: u16;
    bytes: [16] u8;
    // IPv6 scope (interface index), 0 if none.
    scope: u32;
}

// A listening socket from [tcp_listen]. Take connections with [accept] and close it with [close].
// See [tcp_listen] for an example.
Tcp_Listener :: struct {
    handle: Handle;
}

// A connected socket, from [accept] or [connect]. Close it with [close].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         listener, _ := Io.tcp_listen("127.0.0.1:0");
//         defer Io.close(listener);
//         address, _ := Io.local_address(listener);
//
//         Io.spawn((address: Io.Address) {
//             client, error := Io.connect(address);
//             assert(error == .NONE);
//             Io.write(client, "hi");
//             Io.close(client);
//         }, address);
//
//         server, error := Io.accept(listener);
//         assert(error == .NONE);
//         defer Io.close(server);
//         buffer: [2] u8;
//         count, _ := Io.read_full(server, buffer);
//         assert(count == 2 && cast(string) buffer == "hi");
//     });
// }
// ```
Tcp_Stream :: struct {
    handle: Handle;
}

// An IPv4 address from its four octets, `a.b.c.d`, and a port in host order. `address_to_string` turns it back into text.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// address := Io.address_v4(127, 0, 0, 1, 8080);
//
// assert(address.family == .IPV4);
// assert(address.bytes[0] == 127 && address.bytes[3] == 1);
// assert(Io.address_to_string(address) == "127.0.0.1:8080");
// ```
address_v4 :: (a: u8, b: u8, c: u8, d: u8, port: u16) -> Address {
    address: Address;
    address.family = .IPV4;
    address.port = port;
    address.bytes[0] = a;
    address.bytes[1] = b;
    address.bytes[2] = c;
    address.bytes[3] = d;

    return address;
}

// Reads an address literal: `1.2.3.4:80`, `:8080` (any IPv4 address), `[::1]:80`, `1.2.3.4`,
// `::1`. It does not look names up; `resolve` does.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// address, ok := Io.parse_address("[::1]:8080");
// assert(ok && address.family == .IPV6 && address.port == 8080);
// ```
parse_address :: (text: string) -> Address, bool {
    address: Address;
    host := text;
    port_text: string;
    has_port := false;

    colons := 0;

    for text {
        if it == #char ":" colons += 1;
    }

    if text.count > 0 && text[0] == #char "[" {
        end := -1;

        for text {
            if it == #char "]" {
                end = it_index;
                break;
            }
        }

        if end < 0 return .{}, false;

        host = string.{ end - 1, text.data + 1 };

        rest := string.{ text.count - end - 1, text.data + end + 1 };
        if rest.count > 0 {
            if rest[0] != #char ":" return .{}, false;

            port_text = string.{ rest.count - 1, rest.data + 1 };
            has_port = true;
        }
    } else if colons == 1 {
        for text {
            if it == #char ":" {
                host = string.{ it_index, text.data };
                port_text = string.{ text.count - it_index - 1, text.data + it_index + 1 };
                has_port = true;
            }
        }
    }

    if has_port {
        port, ok := parse_decimal(port_text, 65535);
        if !ok return .{}, false;

        address.port = cast(u16) port;
    }

    if host.count == 0 {
        address.family = .IPV4;

        return address, true;
    }

    if parse_ipv4(host, *address.bytes) {
        address.family = .IPV4;

        return address, true;
    }

    if parse_ipv6(host, *address.bytes) {
        address.family = .IPV6;

        return address, true;
    }

    return .{}, false;
}

// `1.2.3.4:80` or `[::1]:80`, in temporary storage.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// address, _ := Io.parse_address("10.0.0.7:443");
// assert(Io.address_to_string(address) == "10.0.0.7:443");
// ```
address_to_string :: (address: Address) -> string {
    if address.family == .IPV4 {
        return tprint("%.%.%.%:%", address.bytes[0], address.bytes[1], address.bytes[2], address.bytes[3], address.port);
    }

    if address.family != .IPV6 return "none";

    groups: [8] u16;
    for 0..7 groups[it] = join_bytes(address.bytes[it * 2], address.bytes[it * 2 + 1]);

    // The longest run of zero groups, at least two, becomes "::".
    best_start := -1;
    best_length := 0;
    start := 0;

    while start < 8 {
        if groups[start] != 0 {
            start += 1;

            continue;
        }

        end := start;
        while end < 8 && groups[end] == 0 end += 1;

        if end - start > best_length && end - start >= 2 {
            best_start = start;
            best_length = end - start;
        }

        start = end;
    }

    builder: String_Builder;

    init_string_builder(*builder);

    append(*builder, "[");

    index := 0;
    while index < 8 {
        if index == best_start {
            append(*builder, "::");
            index += best_length;

            continue;
        }

        if index > 0 && index != best_start + best_length append(*builder, ":");

        print_to_builder(*builder, "%", formatInt(groups[index], base = 16));
        index += 1;
    }

    print_to_builder(*builder, "]:%", address.port);

    return builder_to_string(*builder, do_reset = true,, temp);
}

// The system's error number behind the last failed IO call of the running fiber, such as
// `ENOENT`, for when an [Io_Error] of `.OTHER` needs a closer look.
//
// ```jai,only(linux, macos)
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     _, error := Io.open_file("/tmp/jacket-io-missing/none.txt");
//     assert(error == .NOT_FOUND && Io.last_platform_code() != 0);
// });
// ```
last_platform_code :: () -> s32 {
    fiber := current_fiber();

    return fiber.platform_code;
}

// Listening and connecting

// Listens on `address` (a literal such as `":8080"`, port 0 picks a free one; see
// `local_address`). `reuse_port` lets several listeners, one per thread, share the port; the
// kernel then spreads the connections between them.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         listener, error := Io.tcp_listen("127.0.0.1:0");
//         assert(error == .NONE);
//         defer Io.close(listener);
//
//         address, _ := Io.local_address(listener);
//         assert(address.port != 0); // the system picked a free port
//
//         _, bad := Io.tcp_listen("not an address");
//         assert(bad == .INVALID);
//     });
// }
// ```
tcp_listen :: (text: string, backlog := 1024, reuse_port := false) -> Tcp_Listener, Io_Error {
    address, ok := parse_address(text);
    if !ok return .{}, .INVALID;

    return tcp_listen(address, backlog, reuse_port);
}

// [tcp_listen] for an [Address] already built ([address_v4], [parse_address], `resolve`). It
// returns `.INVALID` for an address with no family, and the system's error (`.ADDRESS_IN_USE`,
// `.PERMISSION_DENIED`, ...) when the bind or listen fails. The listener is owned by the caller,
// who closes it with [close]. Its sockets are non-blocking and belong to the scheduler that made
// them.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         listener, error := Io.tcp_listen(Io.address_v4(127, 0, 0, 1, 0));
//         assert(error == .NONE);
//         Io.close(listener);
//
//         _, invalid := Io.tcp_listen(Io.Address.{});
//         assert(invalid == .INVALID);
//     });
// }
// ```
tcp_listen :: (address: Address, backlog := 1024, reuse_port := false) -> Tcp_Listener, Io_Error {
    current_fiber();

    listener: Tcp_Listener;
    storage: Sock_Storage;

    length := to_sockaddr(address, *storage);

    if length == 0 return .{}, .INVALID;

    fd := sys_socket(family_number(address.family), sockets_nonblocking());
    if fd < 0 return .{}, error_from_result(fd);

    handle := handle_of(fd, .SOCKET);

    result := sys_prepare_listener(fd, reuse_port);

    if result >= 0 result = sys_bind(fd, *storage, length);
    if result >= 0 result = sys_listen(fd, cast(s32) backlog);

    if result < 0 {
        error := error_from_result(result);
        discard_handle(handle);

        return .{}, error;
    }

    listener.handle = handle;

    return listener, .NONE;
}

// Waits for the next connection.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     assert(Io.write(client, "hi") == 2);
//
//     buffer: [8] u8;
//     count, error := Io.read(server, buffer);
//     assert(error == .NONE && string.{ count, buffer.data } == "hi");
// });
// ```
accept :: (listener: Tcp_Listener) -> Tcp_Stream, Io_Error {
    stream: Tcp_Stream;

    if !handle_is_open(listener.handle) return stream, .CLOSED;

    #if OS == .LINUX {
        if current_scheduler().engine.backend == .IO_URING {
            used, fd, error := uring_accept(listener.handle);

            if used {
                if error != .NONE return stream, error;

                stream.handle = handle_of(fd, .SOCKET);
                sys_set_option(fd, IPPROTO_TCP, TCP_NODELAY, 1);

                return stream, .NONE;
            }
        }
    }

    op := begin_op(.ACCEPT, listener.handle);
    error := await_op(op);
    fd := op.result;

    end_op(op);

    if error != .NONE return stream, error;

    stream.handle = handle_of(fd, .SOCKET);
    sys_set_option(fd, IPPROTO_TCP, TCP_NODELAY, 1);

    return stream, .NONE;
}

// Connects to `address`. The one with a name is `connect("host:port")`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, error := Io.connect(address);
//     assert(error == .NONE);
//     Io.close(client);
// });
// ```
connect :: (address: Address) -> Tcp_Stream, Io_Error {
    current_fiber();

    stream: Tcp_Stream;
    storage: Sock_Storage;

    length := to_sockaddr(address, *storage);

    if length == 0 return stream, .INVALID;

    fd := sys_socket(family_number(address.family), sockets_nonblocking());
    if fd < 0 return stream, error_from_result(fd);

    handle := handle_of(fd, .SOCKET);

    op := begin_op(.CONNECT, handle);
    op.address = storage;
    op.address_length = length;

    error := await_op(op);

    end_op(op);

    if error != .NONE {
        discard_handle(handle);

        return stream, error;
    }

    sys_set_option(fd, IPPROTO_TCP, TCP_NODELAY, 1);

    stream.handle = handle;

    return stream, .NONE;
}

// Unix-domain sockets. The streams and listeners are the same types as TCP's, so everything
// else (`read`, `write`, `close`, `reader_of`, deadlines) works on them unchanged. A path is
// a file system path of at most `UNIX_PATH_MAX - 1` bytes (103 on macOS, 107 elsewhere) with no
// zero byte; a longer one is `.INVALID`. Not available on Windows (`.UNSUPPORTED`).

// Listens on the socket file `path`. The file must not exist yet; with `replace` an existing
// file at `path` is removed first (whatever it is, so use it only for a path you own). The
// socket file stays after `close`: remove it when the server is done.
//
// ```jai,only(linux, macos)
// Io :: #import "Extensions/Io";
//
// #import "File";
//
// Io.io_run(() {
//     listener, error := Io.unix_listen("/tmp/jacket-io-unix.sock", replace = true);
//     assert(error == .NONE);
//     Io.close(listener);
// });
// file_delete("/tmp/jacket-io-unix.sock");
// ```
unix_listen :: (path: string, backlog := 128, replace := false) -> Tcp_Listener, Io_Error {
    current_fiber();

    #if OS == .WINDOWS {
        return .{}, .UNSUPPORTED;
    } else {
        storage: Sock_Storage;

        length := unix_sockaddr(path, *storage);

        if length == 0 return .{}, .INVALID;

        fd := sys_socket(AF_UNIX, sockets_nonblocking());
        if fd < 0 return .{}, error_from_result(fd);

        handle := handle_of(fd, .SOCKET);

        if replace c_unlink(temp_c_string(path));

        result := sys_bind(fd, *storage, length);
        if result >= 0 result = sys_listen(fd, cast(s32) backlog);

        if result < 0 {
            error := error_from_result(result);
            discard_handle(handle);

            return .{}, error;
        }

        listener: Tcp_Listener;
        listener.handle = handle;

        return listener, .NONE;
    }
}

// Connects to the Unix-domain socket at `path`.
//
// ```jai,only(linux, macos)
// Io :: #import "Extensions/Io";
//
// #import "File";
//
// Io.io_run(() {
//     listener, _ := Io.unix_listen("/tmp/jacket-io-unix2.sock", replace = true);
//     defer Io.close(listener);
//
//     client, error := Io.connect_unix("/tmp/jacket-io-unix2.sock");
//     assert(error == .NONE);
//     Io.close(client);
// });
// file_delete("/tmp/jacket-io-unix2.sock");
// ```
connect_unix :: (path: string) -> Tcp_Stream, Io_Error {
    current_fiber();

    #if OS == .WINDOWS {
        return .{}, .UNSUPPORTED;
    } else {
        stream: Tcp_Stream;
        storage: Sock_Storage;

        length := unix_sockaddr(path, *storage);

        if length == 0 return stream, .INVALID;

        fiber := current_fiber();

        fiber.platform_code = 0;
        if fiber.canceled return stream, .CANCELED;
        if fiber.deadline != 0 && now_nanoseconds() >= fiber.deadline return stream, .TIMED_OUT;

        fd := sys_socket(AF_UNIX, true);
        if fd < 0 return stream, error_from_result(fd);

        handle := handle_of(fd, .SOCKET);

        // A Unix connect is over at once, so it needs no engine. Made to wait, a full backlog would hang: no readiness
        // event says there is room. Linux answers `E_AGAIN` where other systems refuse.
        result := sys_connect(fd, *storage, length);

        if result >= 0 && !sockets_nonblocking() result = sys_set_blocking(fd);

        if result < 0 {
            discard_handle(handle);
            fiber.platform_code = cast(s32) -result;

            return stream, ifx result == -E_AGAIN then Io_Error.CONNECTION_REFUSED else error_from_code(-result);
        }

        stream.handle = handle;

        return stream, .NONE;
    }
}

// Connects to `"host:port"`, `"1.2.3.4:80"` or `"[::1]:80"`, looking `host` up if it is a name and trying every address it has
// (see [connect_any]).
//
// ```jai,no_run
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     client, error := Io.connect("example.com:80");
//     if error == .NONE Io.close(client);
// });
// ```
connect :: (target: string) -> Tcp_Stream, Io_Error {
    split := -1;

    for target {
        if it == #char ":" split = it_index;
    }

    if split < 0 return .{}, .INVALID;

    address, literal := parse_address(target);
    if literal return connect(address);

    port, ok := parse_decimal(string.{ target.count - split - 1, target.data + split + 1 }, 65535);
    if !ok return .{}, .INVALID;

    return connect(string.{ split, target.data }, cast(u16) port);
}

// The address this socket is bound to; with `tcp_listen(":0")`, which port it got.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         listener, _ := Io.tcp_listen("127.0.0.1:0");
//         defer Io.close(listener);
//
//         address, error := Io.local_address(listener);
//         assert(error == .NONE);
//         assert(address.family == .IPV4 && address.port != 0);
//     });
// }
// ```
local_address :: (listener: Tcp_Listener) -> Address, Io_Error {
    return socket_address(listener.handle, false);
}

// The local end of a connected stream: the address and port this side of the connection uses.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     mine, error := Io.local_address(client);
//     assert(error == .NONE && mine.port != address.port);
// });
// ```
local_address :: (stream: Tcp_Stream) -> Address, Io_Error {
    return socket_address(stream.handle, false);
}

// The far end of a connected stream. On the accepting side this is the client's address and its ephemeral port; on the connecting
// side it is the server's.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         listener, _ := Io.tcp_listen("127.0.0.1:0");
//         defer Io.close(listener);
//
//         address, _ := Io.local_address(listener);
//         client, connect_error := Io.connect(address);
//         assert(connect_error == .NONE);
//         defer Io.close(client);
//
//         server, accept_error := Io.accept(listener);
//         assert(accept_error == .NONE);
//         defer Io.close(server);
//
//         far, _ := Io.peer_address(client);
//         assert(far.port == address.port); // the client's peer is the listener
//         near, _ := Io.local_address(client);
//         seen, _ := Io.peer_address(server);
//         assert(seen.port == near.port); // the server sees the client's own port
//     });
// }
// ```
peer_address :: (stream: Tcp_Stream) -> Address, Io_Error {
    return socket_address(stream.handle, true);
}

// Reading and writing

// Waits for data and reads what is there, up to `buffer.count` bytes. 0 means the peer closed its
// end. An error comes with 0 bytes.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     Io.write(client, "hello");
//
//     buffer: [16] u8;
//     count, error := Io.read(server, buffer);
//     assert(error == .NONE && string.{ count, buffer.data } == "hello");
// });
// ```
read :: (stream: Tcp_Stream, buffer: [] u8) -> s64, Io_Error {
    if buffer.count == 0 return 0, .NONE;

    op := begin_op(.RECV, stream.handle);
    op.buffer = buffer.data;
    op.length = buffer.count;

    error := await_op(op);
    count := op.result;

    end_op(op);

    if error != .NONE return 0, error;

    return count, .NONE;
}

// Waits until `read` would not wait: bytes have arrived, the peer closed its end, or the connection
// failed (`read` then says which). Nothing is consumed and no buffer is needed, so a fiber can wait
// for a quiet connection and take its memory only when there is something to read. Ends with
// `.TIMED_OUT` or `.CANCELED` like any other wait, and `.CLOSED` if the socket is closed meanwhile.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     Io.write(client, "x");
//
//     assert(Io.wait_readable(server) == .NONE); // data is waiting, nothing consumed
//     buffer: [4] u8;
//     count, _ := Io.read(server, buffer);
//     assert(count == 1);
// });
// ```
wait_readable :: (stream: Tcp_Stream) -> Io_Error {
    return wait_until_readable(stream.handle);
}

// Reads until `buffer` is full. `.END_OF_FILE` if the peer closed first, with the bytes read.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     Io.write(client, "abcd");
//
//     buffer: [4] u8;
//     count, error := Io.read_full(server, buffer);
//     assert(error == .NONE && count == 4);
// });
// ```
read_full :: (stream: Tcp_Stream, buffer: [] u8) -> s64, Io_Error {
    return read_full(reader_of(stream), buffer);
}

// Sends some of `data`: at least one byte unless `data` is empty. Returns how many. Use [write]
// to send everything.
write_some :: (stream: Tcp_Stream, data: [] u8) -> s64, Io_Error {
    if data.count == 0 return 0, .NONE;

    op := begin_op(.SEND, stream.handle);
    op.buffer = data.data;
    op.length = data.count;

    error := await_op(op);
    count := op.result;

    end_op(op);

    if error != .NONE return 0, error;

    return count, .NONE;
}

// Sends all of `data`, waiting as often as it takes. On an error it returns how many bytes went out.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     count, error := Io.write(client, u8.[1, 2, 3]);
//     assert(error == .NONE && count == 3);
// });
// ```
write :: (stream: Tcp_Stream, data: [] u8) -> s64, Io_Error {
    return write(writer_of(stream), data);
}

// The `write` for a `string`: sends all of `text`.
write :: (stream: Tcp_Stream, text: string) -> s64, Io_Error {
    return write(stream, ([] u8).{ text.count, text.data });
}

// Closes the sending side; the peer reads the end of the stream once it has what was sent.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     server, _ := Io.accept(listener);
//     defer Io.close(client);
//     defer Io.close(server);
//
//     Io.write(client, "done");
//     Io.shutdown_write(client);
//
//     data, _ := Io.read_all(Io.reader_of(server));
//     assert(cast(string) data == "done");
//     free(data.data);
// });
// ```
shutdown_write :: (stream: Tcp_Stream) -> Io_Error {
    current_fiber();

    if !handle_is_open(stream.handle) return .CLOSED;

    return error_from_result(sys_shutdown(stream.handle.fd, SHUT_WR));
}

// Closes the socket. Fibers still waiting on it, of any thread, return `.CLOSED`, and so does any later use of a
// copy of `stream` or of its readers and writers, also once the system has given its number to
// another socket. Works for a canceled fiber too,
// so `defer close(conn)` always cleans up. With `now` it closes at once without waiting, for code
// that cannot block: a `Local_Drop`, or a fiber that must not give up its turn. Fibers still
// waiting on the socket are not woken, so use the plain call unless the scheduler is ending.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//
//     address, _ := Io.local_address(listener);
//     client, _ := Io.connect(address);
//     assert(Io.close(client) == .NONE);
// });
// ```
close :: (stream: Tcp_Stream, now := false) -> Io_Error {
    if now {
        return close_without_waiting(stream.handle);
    }

    return close_handle(stream.handle);
}

// Closes the listening socket. A fiber waiting in `accept` on it returns `.CLOSED`, and so does any
// later `accept` or `close` of a copy of the listener.
// With `now` it closes at once without waiting and without waking such fibers; use it only where the code cannot block.
close :: (listener: Tcp_Listener, now := false) -> Io_Error {
    if now {
        return close_without_waiting(listener.handle);
    }

    return close_handle(listener.handle);
}

// Names

// Looks `host` up (an address literal, or a name for the system's resolver, which
// runs on a helper thread so only this fiber waits) and gives one address: the first IPv4 one, or the first
// address if it has none. To try every address, use [resolve_all] or [connect].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     address, error := Io.resolve("127.0.0.1", 8080);
//     assert(error == .NONE && address.port == 8080);
//
//     host, _ := Io.resolve("localhost", 80);
//     assert(host.family != .NONE);
// });
// ```
resolve :: (host: string, port: u16) -> Address, Io_Error {
    addresses, error := resolve_all(host, port);
    if error != .NONE return .{}, error;

    for addresses {
        if it.family == .IPV4 return it, .NONE;
    }

    return addresses[0], .NONE;
}

// Looks `host` up like [resolve] and gives every address it has, at most 16, in the order to try them: the system's
// preference, with IPv6 and IPv4 addresses alternating (RFC 8305 section 4), so a broken family
// does not hold up the working one. The array is in temporary storage and never empty without an error.
// [connect_any] tries them in this order.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     addresses, error := Io.resolve_all("localhost", 8080);
//     assert(error == .NONE && addresses.count >= 1);
//     assert(addresses[0].port == 8080);
//
//     literal, _ := Io.resolve_all("[::1]", 80);
//     assert(literal.count == 1 && literal[0].family == .IPV6);
// });
// ```
resolve_all :: (host: string, port: u16) -> [] Address, Io_Error {
    current_fiber();

    address, literal := parse_address(host);
    if literal {
        address.port = port;

        list := NewArray(1, Address, initialize = false,, temp);
        list[0] = address;

        return list, .NONE;
    }

    if host.count == 0 || host.count > MAX_HOST_NAME_LENGTH || has_zero_byte(host) return .[], .INVALID;

    found: Resolved;
    error := resolve_with_helper(host, port, *found);

    // A system without a hosts file still knows what localhost is.
    if error == .RESOLVE_FAILED && host == "localhost" {
        found.addresses[0] = address_v4(127, 0, 0, 1, port);
        found.count = 1;
        error = .NONE;
    }

    if error != .NONE return .[], error;

    list := NewArray(found.count, Address, initialize = false,, temp);

    memcpy(list.data, found.addresses.data, found.count * size_of(Address));

    return list, .NONE;
}

// How long [connect_any] waits for an attempt before it starts the next one, in milliseconds (RFC 8305's
// recommended connection attempt delay).
CONNECT_ATTEMPT_DELAY_MS :: 250;

// Connects to `host` on `port` over whichever of its addresses answers first: [resolve_all], then [connect_any].
// Fails with the last attempt's error if none does. It honours `with_deadline` and `cancel` like any other call.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//     address, _ := Io.local_address(listener);
//
//     client, error := Io.connect("localhost", address.port);
//     assert(error == .NONE);
//     Io.close(client);
// });
// ```
connect :: (host: string, port: u16) -> Tcp_Stream, Io_Error {
    addresses, error := resolve_all(host, port);
    if error != .NONE return .{}, error;

    return connect_any(addresses);
}

// Connects to the first of `addresses` that accepts, by Happy Eyeballs (RFC 8305): the first address is tried at
// once and each next one `delay_ms` after the previous attempt started, or as soon as one fails, while earlier
// attempts keep going. The first connection to succeed wins; the others are canceled and closed. If every address
// fails, the result is the last error. A `delay_ms` of 0 starts all at once; a negative one starts the next
// only when the earlier attempts have failed. Put the family to prefer first, as [resolve_all] does. Fails with
// `.INVALID` for an empty list.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     listener, _ := Io.tcp_listen("127.0.0.1:0");
//     defer Io.close(listener);
//     good, _ := Io.local_address(listener);
//
//     // Nothing listens on the first address: the second one connects.
//     dead := Io.address_v4(127, 0, 0, 1, 1);
//     client, error := Io.connect_any(.[dead, good]);
//     assert(error == .NONE);
//     Io.close(client);
// });
// ```
connect_any :: (addresses: [] Address, delay_ms := CONNECT_ATTEMPT_DELAY_MS) -> Tcp_Stream, Io_Error {
    fiber := current_fiber();

    if addresses.count == 0 return .{}, .INVALID;

    // With one address there is nothing to race.
    if addresses.count == 1 return connect(addresses[0]);

    race := New(Connect_Race);
    race.allocator = context.allocator;
    race.results = make_channel(Attempt_Result, addresses.count);
    race.references = 1;

    handles := NewArray(addresses.count, Fiber_Handle, initialize = false,, temp);

    started := 0;
    pending := 0;
    winner: Tcp_Stream;
    won := false;
    failure := Io_Error.NONE;
    last_error := Io_Error.NONE;

    while true {
        if started < addresses.count {
            race.references += 1;
            handles[started] = spawn(connect_attempt, Connect_Attempt.{ race, addresses[started] });
            started += 1;
            pending += 1;
        }

        if pending == 0 break;

        // A later address is waited for only `delay_ms`; the last one until the attempts end.
        outer_deadline := fiber.deadline;
        previous := push_deadline(ifx started < addresses.count then delay_ms else -1);
        result, error := recv(race.results);

        pop_deadline(previous);

        if error == .TIMED_OUT && started < addresses.count && (outer_deadline == 0 || now_nanoseconds() < outer_deadline) continue;

        if error != .NONE {
            failure = error;

            break;
        }

        pending -= 1;

        if result.error == .NONE {
            winner = result.stream;
            won = true;

            break;
        }

        last_error = result.error;
    }

    // The attempts still running are canceled; one that finishes later closes its own socket.
    race.finished = true;

    for 0..started - 1 cancel(handles[it]);

    while true {
        result, found := try_recv(race.results);
        if !found break;

        if result.error == .NONE close(result.stream, now = true);
    }

    release_race(race);

    if won return winner, .NONE;
    if failure != .NONE return .{}, failure;

    return .{}, last_error;
}

#scope_module

wait_until_readable :: (handle: Handle) -> Io_Error {
    op := begin_op(.WAIT_READABLE, handle);

    error := await_op(op);

    end_op(op);

    return error;
}

// What one attempt of [connect_any] reports to it.
Attempt_Result :: struct {
    stream: Tcp_Stream;
    error: Io_Error;
}

// The state the attempts of one [connect_any] share. It outlives the call when an attempt is still
// winding down, so it is counted: the call and each attempt hold one reference.
Connect_Race :: struct {
    allocator: Allocator;
    results: *Channel(Attempt_Result);
    references: s64;
    // Set once the call has its answer: later attempts close their sockets themselves.
    finished: bool;
}

Connect_Attempt :: struct {
    race: *Connect_Race;
    address: Address;
}

connect_attempt :: (attempt: Connect_Attempt) {
    race := attempt.race;

    stream, error := connect(attempt.address);

    delivered := false;

    if !race.finished delivered = try_send(race.results, Attempt_Result.{ stream, error });

    if !delivered && error == .NONE close(stream, now = true);

    release_race(race);
}

release_race :: (race: *Connect_Race) {
    race.references -= 1;
    if race.references > 0 return;

    free(race.results);
    release_owned(race, race.allocator);
}

#if OS == .MACOS || OS == .IOS UNIX_PATH_MAX :: 104;
else UNIX_PATH_MAX :: 108;

// Writes a `sockaddr_un` for `path` into `storage` and returns its length, 0 if the path is
// empty, has a zero byte, or does not fit with its terminator.
unix_sockaddr :: (path: string, storage: *Sock_Storage) -> u32 {
    if path.count == 0 || path.count >= UNIX_PATH_MAX return 0;

    for path if it == 0 return 0;

    storage.* = .{};
    bytes := cast(*u8) storage;

    length := cast(u32) (2 + path.count + 1);

    #if OS == .MACOS || OS == .IOS {
        bytes[0] = cast(u8) length;
        bytes[1] = AF_UNIX;
    } else {
        bytes[FAMILY_BYTE] = AF_UNIX;
    }

    for path bytes[2 + it_index] = it;

    return length;
}

SOCKADDR_IN_SIZE :: 16;

// The byte of a Linux `sockaddr` that holds the low byte of its 16-bit family: the first on a little-endian CPU, the
// second on a big-endian one.
#if ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64 FAMILY_BYTE :: 1;
else FAMILY_BYTE :: 0;
SOCKADDR_IN6_SIZE :: 28;
MAX_HOST_NAME_LENGTH :: 253;

// Whether this scheduler's backend wants non-blocking sockets.
sockets_nonblocking :: () -> bool {
    scheduler := current_scheduler();

    return scheduler.engine.backend != .IO_URING;
}

family_number :: (family: Address_Family) -> s32 {
    return cast(s32) ifx family == .IPV6 then AF_INET6 else AF_INET;
}

parse_decimal :: (text: string, limit: s64) -> s64, bool {
    if text.count == 0 || text.count > 10 return 0, false;

    value := 0;

    for text {
        digit := it;
        if digit < #char "0" || digit > #char "9" return 0, false;

        value = value * 10 + (digit - #char "0");
        if value > limit return 0, false;
    }

    return value, true;
}

parse_ipv4 :: (text: string, bytes: *[16] u8) -> bool {
    part := 0;
    digits := 0;
    value := 0;

    for text {
        c := it;

        if c == #char "." {
            if digits == 0 || part >= 3 return false;

            bytes.*[part] = cast(u8) value;
            part += 1;
            digits = 0;
            value = 0;
        } else if c >= #char "0" && c <= #char "9" {
            value = value * 10 + (c - #char "0");
            digits += 1;

            if digits > 3 || value > 255 return false;
        } else {
            return false;
        }
    }

    if digits == 0 || part != 3 return false;

    bytes.*[3] = cast(u8) value;

    return true;
}

join_bytes :: (high: u8, low: u8) -> u16 {
    value: u16 = high;
    value <<= 8;

    return value | low;
}

parse_ipv6 :: (text: string, bytes: *[16] u8) -> bool {
    values: [8] u16;
    count := 0;
    compress_at := -1;
    index := 0;
    length := text.count;

    if length < 2 return false;

    if text[0] == #char ":" {
        if text[1] != #char ":" return false;

        compress_at = 0;
        index = 2;
    }

    while index < length {
        start := index;
        dotted := false;

        while index < length && text[index] != #char ":" {
            if text[index] == #char "." dotted = true;

            index += 1;
        }

        token := string.{ index - start, text.data + start };
        if token.count == 0 return false;

        if dotted {
            if index != length || count + 2 > 8 return false;

            v4: [16] u8;
            if !parse_ipv4(token, *v4) return false;

            values[count] = join_bytes(v4[0], v4[1]);
            values[count + 1] = join_bytes(v4[2], v4[3]);
            count += 2;

            break;
        }

        if token.count > 4 || count >= 8 return false;

        value := 0;

        for token {
            digit := Text.hex_digit(it);
            if digit < 0 return false;

            value = value * 16 + digit;
        }

        values[count] = cast(u16) value;
        count += 1;

        if index < length {
            index += 1;

            if index < length && text[index] == #char ":" {
                if compress_at >= 0 return false;

                compress_at = count;
                index += 1;
            } else if index == length {
                return false;
            }
        }
    }

    if compress_at < 0 {
        if count != 8 return false;
    } else {
        if count > 7 return false;

        // Shift the groups after the "::" to the end.
        tail := count - compress_at;
        moved := tail - 1;

        while moved >= 0 {
            values[8 - tail + moved] = values[compress_at + moved];
            moved -= 1;
        }

        for 0..8 - count - 1 values[compress_at + it] = 0;
    }

    for 0..7 {
        bytes.*[it * 2] = cast(u8) (values[it] >> 8);
        bytes.*[it * 2 + 1] = cast(u8) (values[it] & 0xff);
    }

    return true;
}

// The kernel's form of `address`, written into `storage`. Returns its length, 0 for no address.
to_sockaddr :: (address: Address, storage: *Sock_Storage) -> u32 {
    storage.* = .{};
    bytes := cast(*u8) storage;

    if address.family == .IPV4 {
        #if OS == .MACOS || OS == .IOS {
            bytes[0] = SOCKADDR_IN_SIZE;
            bytes[1] = AF_INET;
        } else {
            bytes[FAMILY_BYTE] = AF_INET;
        }

        bytes[2] = cast(u8) (address.port >> 8);
        bytes[3] = cast(u8) (address.port & 0xff);
        for 0..3 bytes[4 + it] = address.bytes[it];

        return SOCKADDR_IN_SIZE;
    }

    if address.family == .IPV6 {
        #if OS == .MACOS || OS == .IOS {
            bytes[0] = SOCKADDR_IN6_SIZE;
            bytes[1] = AF_INET6;
        } else {
            bytes[FAMILY_BYTE] = AF_INET6;
        }

        bytes[2] = cast(u8) (address.port >> 8);
        bytes[3] = cast(u8) (address.port & 0xff);
        for 0..15 bytes[8 + it] = address.bytes[it];

        scope := address.scope;
        for 0..3 bytes[24 + it] = cast(u8) (scope >> (8 * cast(u32) it));

        return SOCKADDR_IN6_SIZE;
    }

    return 0;
}

from_sockaddr :: (storage: *Sock_Storage) -> Address {
    bytes := cast(*u8) storage;
    address: Address;

    #if OS == .MACOS || OS == .IOS family := bytes[1];
    else family := bytes[FAMILY_BYTE];

    if family == AF_INET {
        address.family = .IPV4;
        for 0..3 address.bytes[it] = bytes[4 + it];
    } else if family == AF_INET6 {
        address.family = .IPV6;
        for 0..15 address.bytes[it] = bytes[8 + it];
        for 0..3 address.scope |= (cast(u32) bytes[24 + it]) << (8 * cast(u32) it);
    } else {
        return address;
    }

    address.port = join_bytes(bytes[2], bytes[3]);

    return address;
}

socket_address :: (handle: Handle, peer: bool) -> Address, Io_Error {
    if !handle_is_open(handle) return .{}, .CLOSED;

    current_fiber();

    storage: Sock_Storage;

    result := sys_socket_name(handle.fd, *storage, peer);

    if result < 0 return .{}, error_from_result(result);

    return from_sockaddr(*storage), .NONE;
}

// Closes `handle` through the engine, for the running fiber, and cannot be refused because the
// fiber was canceled.
close_handle :: (handle: Handle) -> Io_Error {
    if handle.fd < 0 return .NONE;
    if !retire_handle(handle) return .CLOSED;

    drop_held_accepts(handle);

    scheduler := current_scheduler();

    tell_others_closed(scheduler, handle);

    if handle.kind == .SOCKET && scheduler.engine.backend == .IO_URING uring_listener_closing(scheduler, scheduler.engine, handle.fd);

    op := begin_op(.CLOSE, handle);
    op.fiber = scheduler.current;

    error: Io_Error;

    if !engine_submit(scheduler, op) {
        fiber := scheduler.current;
        fiber.op = op;
        park(scheduler, fiber);
        fiber.op = null;
    }

    if op.result < 0 error = error_from_result(op.result);

    end_op(op);

    return error;
}

// Closes `handle` at once, on the calling thread's scheduler, without parking the fiber (it may
// run outside any fiber, in a `Local_Drop`).
close_without_waiting :: (handle: Handle) -> Io_Error {
    if handle.fd < 0 return .NONE;
    if !retire_handle(handle) return .CLOSED;

    drop_held_accepts(handle);

    scheduler := context.io_scheduler;

    tell_others_closed(scheduler, handle);

    // Outside `io_run` no operation is left on the handle: the system's close is all there is.
    if !scheduler {
        sys_close_handle(handle);

        return .NONE;
    }

    engine := scheduler.engine;

    // What is queued on the number must be over, or bound to its file, before another file can take it.
    if engine.backend == .IO_URING uring_close_now(scheduler, engine, handle);

    #if OS == .WINDOWS {
        if engine.backend != .EPOLL && handle.kind == .FILE && engine.iocp ring_wait_idle(scheduler, engine);
    }

    if engine.backend == .EPOLL || engine.backend == .KQUEUE {
        poll_close(scheduler, engine, handle.fd);

        if handle.kind == .FILE && pool_close(handle.fd) return .NONE;
    }

    sys_close_handle(handle);

    return .NONE;
}

// Closes the connections held for the listener `handle`.
drop_held_accepts :: (handle: Handle) {
    if handle.kind != .SOCKET return;

    socket := take_held_accept(handle);

    while socket >= 0 {
        sys_close(socket);
        socket = take_held_accept(handle);
    }
}

// Closes a handle that never reached the engine, or whose operations all finished.
discard_handle :: (handle: Handle) {
    scheduler := current_scheduler();
    engine := scheduler.engine;

    if engine.backend == .EPOLL || engine.backend == .KQUEUE poll_close(scheduler, engine, handle.fd);

    sys_close_handle(handle);
}
