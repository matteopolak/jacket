// The Socket module is made of these files; the per-OS socket-abi files hold the native
// declarations.
#if OS == .WINDOWS {
    #load "socket-abi-windows.jai";
    #load "socket-windows.jai";
    #load "socket-fields-windows.jai";
} else #if OS == .WASM {
    #load "socket-wasm.jai";
} else {
    #load "socket-posix.jai";
    #load "socket-cmsg.jai";
}

#if OS == .MACOS {
    #load "socket-abi-macos.jai";
    #load "socket-fields-macos.jai";
}

#if OS == .LINUX {
    #load "socket-abi-linux.jai";
    #load "socket-fields-tcp-unix.jai";
}

#if OS == .ANDROID {
    #load "socket-abi-android.jai";
    #load "socket-fields-tcp-unix.jai";
}

// Appends an IPv4 address to `builder` as dotted decimal, such as `127.0.0.1`.
//
// `address` is in network byte order, the way it is stored in `sockaddr_in.sin_addr`: the first octet is the first byte
// in memory, so loopback is `htonl(INADDR_LOOPBACK)`. The caller releases the builder with `free_buffers`.
//
// ```jai,skip_on(wasm)
// builder: String_Builder;
// defer free_buffers(*builder);
//
// append_address(*builder, htonl(INADDR_LOOPBACK));
// text := builder_to_string(*builder);
// defer free(text);
//
// assert(text == "127.0.0.1");
// ```
// Sources: [@rluba/hyperserve, module.jai:75], [@rluba/cluster, module.jai:319], [@0xab3/webrtc-jai, modules/Net.jai:50]
append_address :: (builder: *String_Builder, address: u32) {
    bytes := cast(*u8) *address;

    for i: 0..3 {
        if i > 0 append(builder, cast(u8) 46);
        text := sprint("%", bytes[i]);
        defer free(text);
        append(builder, text);
    }
}

// Appends an IPv6 address to `builder` as eight colon-separated groups of lowercase hex, such as `0:0:0:0:0:0:0:1`.
//
// `address` holds the 16 bytes in network order, as in `sockaddr_in6.sin6_addr`. Groups have no leading zeros, runs of
// zero groups are not shortened to `::`, and there are no brackets. An IPv4-mapped address prints as plain hex groups,
// not as dotted decimal.
//
// ```jai,skip_on(wasm)
// loopback: [16] u8;
// loopback[15] = 1;
//
// builder: String_Builder;
// defer free_buffers(*builder);
//
// append_address(*builder, loopback);
// text := builder_to_string(*builder);
// defer free(text);
//
// assert(text == "0:0:0:0:0:0:0:1");
// ```
// Sources: [@rluba/hyperserve, module.jai:75], [@rluba/cluster, module.jai:319], [@0xab3/webrtc-jai, modules/Net.jai:50]
append_address :: (builder: *String_Builder, address: [16] u8) {
    for i: 0..7 {
        if i > 0 append(builder, cast(u8) 58);
        value := (cast(u32) address[i * 2]) * 256 + cast(u32) address[i * 2 + 1];
        append_hex(builder, value);
    }
}

// Formats an IPv4 endpoint as `address:port`, such as `127.0.0.1:8080`.
//
// The port is read in network order and printed in decimal; the address is never resolved to a name. The result is
// allocated with `context.allocator` and the caller frees it.
//
// ```jai,skip_on(wasm)
// address: sockaddr_in;
// address.sin_family = AF_INET;
// address.sin_port = htons(8080);
//
// #if OS == .WINDOWS address.sin_addr.S_un.S_addr = htonl(INADDR_LOOPBACK);
// else address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
//
// text := to_string(address);
// defer free(text);
//
// assert(text == "127.0.0.1:8080");
//
// // An all-zero record is the unspecified address on port 0.
// empty: sockaddr_in;
// zero := to_string(empty);
// defer free(zero);
//
// assert(zero == "0.0.0.0:0");
// ```
// Sources: [@rluba/jai-redis, module.jai:418], [@dirthutgames/emberborn-voxel, modules/enet/examples/example.jai:149], [@rytc/enet-jai, examples/example.jai:149]
to_string :: (addr: sockaddr_in) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    append_address(*builder, read_ipv4(*addr.sin_addr));
    append(*builder, cast(u8) 58);
    port := sprint("%", host_port(addr.sin_port));

    defer free(port);
    append(*builder, port);

    return builder_to_string(*builder);
}

// Formats an IPv6 endpoint as `[address]:port`, such as `[::1]:443`.
//
// The address is written in the usual short form: lowercase hex groups without leading zeros, with the longest run of two
// or more zero groups (the first, when two are as long) shown as `::`. The brackets keep the port apart from the address.
// An IPv4-mapped address prints as hex groups, not as dotted decimal. The scope id and flow label are not shown. The result is
// allocated with `context.allocator` and the caller frees it. `append_address` gives the eight groups in full instead.
//
// ```jai,skip_on(wasm)
// address: sockaddr_in6;
// address.sin6_family = AF_INET6;
// address.sin6_port = htons(443);
// bytes: [16] u8;
// bytes[15] = 1;
// memcpy(*address.sin6_addr, bytes.data, 16);
//
// text := to_string(address);
// defer free(text);
//
// assert(text == "[::1]:443");
//
// empty: sockaddr_in6;
// zero := to_string(empty);
// defer free(zero);
//
// assert(zero == "[::]:0");
// ```
// Sources: [@rluba/jai-redis, module.jai:418], [@dirthutgames/emberborn-voxel, modules/enet/examples/example.jai:149], [@rytc/enet-jai, examples/example.jai:149]
to_string :: (addr: sockaddr_in6) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    bytes: [16] u8;

    memcpy(bytes.data, *addr.sin6_addr, 16);
    append(*builder, cast(u8) 91);
    append_compressed_address(*builder, bytes);
    append(*builder, "]:");
    port := sprint("%", host_port(addr.sin6_port));

    defer free(port);
    append(*builder, port);

    return builder_to_string(*builder);
}

// Takes the next pending connection from the listening socket `s` and returns it with the peer's IPv4 address.
//
// A blocking listener waits for a connection. A non-blocking one returns `INVALID_SOCKET` at once when none is pending,
// and `get_last_socket_error()` then equals `SOCKET_WOULDBLOCK`; any other error also gives `INVALID_SOCKET`, with the
// address left zeroed. The returned socket is owned by the caller, who releases it with `close_and_reset`. Whether it
// starts in non-blocking mode depends on the platform, so call `set_blocking` to pick one explicitly. Use `accept_v6`
// for a listener bound to an IPv6 address; an IPv4 record cannot hold an IPv6 peer.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// listener := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*listener);
//
// assert(bind(listener, "127.0.0.1", 0) == 0);
// assert(listen(listener, 4) == 0);
//
// local: sockaddr_in;
// length: socklen_t = size_of(sockaddr_in);
// assert(getsockname(listener, cast(*sockaddr) *local, *length) == 0);
//
// client := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*client);
// assert(connect(client, cast(*sockaddr) *local, length) == 0);
//
// peer, from := accept(listener);
// defer close_and_reset(*peer);
//
// assert(peer != INVALID_SOCKET);
// assert(from.sin_family == AF_INET);
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:100]
accept :: (s: Socket) -> Socket, sockaddr_in {
    addr: sockaddr_in;
    size: socklen_t = size_of(sockaddr_in);
    socket := accept(s, cast(*sockaddr) *addr, *size);
    return socket, addr;
}

// The IPv6 form of `accept`: takes the next pending connection from `s` and returns it with the peer's IPv6 address.
//
// Blocking, the `INVALID_SOCKET` result and ownership of the returned socket are as for `accept`. The listener must
// be an `AF_INET6` socket; a host without IPv6 fails at `socket` or `bind` before this is reached.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// listener := socket(AF_INET6, .SOCK_STREAM, .TCP);
//
// // Hosts without IPv6 or without ::1 have nothing to show.
// if listener != INVALID_SOCKET {
//     defer close_and_reset(*listener);
//
//     if bind(listener, "::1", 0, AF_INET6) == 0 {
//         assert(listen(listener, 4) == 0);
//
//         local: sockaddr_in6;
//         length: socklen_t = size_of(sockaddr_in6);
//         assert(getsockname(listener, cast(*sockaddr) *local, *length) == 0);
//
//         client := socket(AF_INET6, .SOCK_STREAM, .TCP);
//         defer close_and_reset(*client);
//         assert(connect(client, cast(*sockaddr) *local, length) == 0);
//
//         peer, from := accept_v6(listener);
//         defer close_and_reset(*peer);
//
//         assert(peer != INVALID_SOCKET);
//         assert(from.sin6_family == AF_INET6);
//     }
// }
// ```
// Sources: [@rluba/hyperserve, module.jai:842], [@rluba/cluster, cluster.jai:492], [@pursche/hyperserve, module.jai:990]
accept_v6 :: (s: Socket) -> Socket, sockaddr_in6 {
    addr: sockaddr_in6;
    size: socklen_t = size_of(sockaddr_in6);
    socket := accept(s, cast(*sockaddr) *addr, *size);
    return socket, addr;
}

// Binds `s` to a numeric address written as text and a port, and returns 0 on success.
//
// `family` is `AF_INET` (the default) or `AF_INET6` and must match the socket. `address` is parsed as numbers only, such
// as `127.0.0.1` or `::1`; a host name is never resolved. `port` is in host order, and 0 lets the OS pick a free port
// that `getsockname` then reports. An address that does not parse, one of the other family, and a `family` that is
// neither all return -1 without touching the socket, and `get_last_socket_error()` then says invalid argument (`EINVAL`,
// `WSAEINVAL`). A failure of the bind itself returns the native error value, and `get_last_socket_error()` says why
// (`EADDRINUSE` for a taken port).
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// s := socket(AF_INET, .SOCK_STREAM, .TCP);
// defer close_and_reset(*s);
//
// assert(bind(s, "127.0.0.1", 0) == 0);
// assert(bind(s, "not an address", 0) == -1);
// assert(bind(s, "::1", 0) == -1);
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:80], [@rytc/enet-jai, enet.jai:1286]
bind :: (s: Socket, address: string, port: u16, family: type_of(sockaddr_in.sin_family) = AF_INET) -> s32 {
    cname := to_c_string(address);

    defer free(cname);

    if family == AF_INET {
        addr: sockaddr_in;
        if inet_pton(AF_INET, cname, *addr.sin_addr) != 1 return refuse_address();
        return bind(s, read_ipv4(*addr.sin_addr), port);
    }

    if family == AF_INET6 {
        bytes: [16] u8;
        if inet_pton(AF_INET6, cname, bytes.data) != 1 return refuse_address();
        return bind(s, bytes, port);
    }

    return refuse_address();
}

// Binds `s` to an IPv4 address and a port, and returns 0 on success or the native error value.
//
// `address` is in network byte order (`htonl(INADDR_LOOPBACK)`, or 0 for every interface) and `port` is in host order,
// where 0 asks the OS for a free port. The cause of a failure is in `get_last_socket_error()`.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// s := socket(AF_INET, .SOCK_DGRAM, .UDP);
// defer close_and_reset(*s);
//
// assert(bind(s, htonl(INADDR_LOOPBACK), 0) == 0);
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:80], [@rytc/enet-jai, enet.jai:1286]
bind :: (s: Socket, address: u32, port: u16) -> s32 {
    addr: sockaddr_in;

    #if OS == .MACOS addr.sin_len = size_of(sockaddr_in);
    addr.sin_family = AF_INET;
    addr.sin_port = host_port(port);
    write_ipv4(*addr.sin_addr, address);

    return bind(s, cast(*sockaddr) *addr, size_of(sockaddr_in));
}

// Binds `s` to an IPv6 address given as its 16 bytes in network order, and a port, and returns 0 on success.
//
// `port` is in host order and 0 asks the OS for a free port. The all-zero address is every interface, and `::1` is a
// zero array with the last byte set to 1. The cause of a failure is in `get_last_socket_error()`; a host without IPv6
// fails when the socket is created.
//
// ```jai,skip_on(wasm)
// assert(socket_init());
//
// s := socket(AF_INET6, .SOCK_STREAM, .TCP);
//
// if s != INVALID_SOCKET {
//     defer close_and_reset(*s);
//
//     loopback: [16] u8;
//     loopback[15] = 1;
//
//     // A host without ::1 refuses the bind; where it exists the bind works.
//     if bind(s, loopback, 0) == 0 assert(listen(s, 1) == 0);
// }
// ```
// Sources: [@dinkelspiel/prairie, prairie.jai:80], [@rytc/enet-jai, enet.jai:1286]
bind :: (s: Socket, address: [16] u8, port: u16) -> s32 {
    addr: sockaddr_in6;

    #if OS == .MACOS addr.sin6_len = size_of(sockaddr_in6);
    addr.sin6_family = AF_INET6;
    addr.sin6_port = host_port(port);
    memcpy(*addr.sin6_addr, address.data, 16);

    return bind(s, cast(*sockaddr) *addr, size_of(sockaddr_in6));
}

#scope_module
#import "Basic";

// Swaps a port between host and network order: the network's is big-endian, so a big-endian CPU keeps it.
host_port :: (value: u16) -> u16 {
    #if ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64 return value;
    else return (value >> 8) | (value << 8);
}

append_hex :: (builder: *String_Builder, value: u32) {
    bytes: [8] u8;
    cursor: s64 = 8;
    n := value;

    while true {
        cursor -= 1;
        bytes[cursor] = "0123456789abcdef"[n & 15];
        n >>= 4;
        if n == 0 break;
    }

    append(builder, bytes.data + cursor, 8 - cursor);
}

// The 16 bytes as hex groups with the longest run of two or more zero groups (the first of equals) written as `::`.
append_compressed_address :: (builder: *String_Builder, address: [16] u8) {
    groups: [8] u32;
    for i: 0..7 groups[i] = (cast(u32) address[i * 2]) * 256 + cast(u32) address[i * 2 + 1];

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

        if end - start > best_length {
            best_start = start;
            best_length = end - start;
        }

        start = end;
    }

    if best_length < 2 best_start = -1;

    i := 0;
    while i < 8 {
        if i == best_start {
            append(builder, "::");
            i += best_length;
            continue;
        }

        if i > 0 && i != best_start + best_length append(builder, cast(u8) 58);

        append_hex(builder, groups[i]);
        i += 1;
    }
}

report_error :: () {
    code := get_last_socket_error();
    text := sprint("socket error %\n", cast(s32) code);
    defer free(text);
    context.logger(text, context.logger_data, Log_Info.{ common_flags = .ERROR });
}

read_ipv4 :: (address: *in_addr) -> u32 {
    #if OS == .WINDOWS return address.S_un.S_addr;
    else return address.s_addr;
}

write_ipv4 :: (address: *in_addr, value: u32) {
    #if OS == .WINDOWS address.S_un.S_addr = value;
    else address.s_addr = value;
}
