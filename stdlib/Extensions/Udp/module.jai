// Non-blocking UDP datagram sockets over IPv4, a thin layer on `Socket` for games and discovery protocols.
// `Extensions/Io` has no UDP, so this module is the supported way to send and receive datagrams. Calls never block:
// poll `udp_receive` once per frame (or from a fiber that yields between polls).
//
// ```jai
// #import "Extensions/Udp";
//
// server, ok := udp_open("127.0.0.1", 0); // port 0: the OS picks one
// client, ok2 := udp_open("127.0.0.1", 0);
// udp_send(*client, Udp_Address.{ ip = 0x7f000001, port = server.port }, .[1, 2, 3]);
// buffer: [1500] u8;
// size, from := udp_receive(*server, buffer); // size < 0 when nothing is waiting
// udp_close(*server);
// udp_close(*client);
// ```
//
// Unavailable under `OS == .WASM` (WASI cannot create sockets): `udp_open` then returns `false`.

#import "Basic";
#import "String";
#import "Socket";

// An IPv4 endpoint; `ip` is in host order (127.0.0.1 is 0x7f000001).
Udp_Address :: struct {
    ip: u32;
    port: u16;
}

// A bound, non-blocking UDP socket. `port` is the local port actually bound.
Udp_Socket :: struct {
    handle: Socket = INVALID_SOCKET;
    port: u16;
    datagrams_sent: s64;
    datagrams_received: s64;
    bytes_sent: s64;
    bytes_received: s64;
}

// True when `s` is open.
udp_is_open :: (s: *Udp_Socket) -> bool {
    return s.handle != INVALID_SOCKET;
}

// Opens a non-blocking UDP socket bound to `bind_address` (dotted IPv4, "0.0.0.0" for every interface) and `port`
// (0 lets the OS choose; read it back from `Udp_Socket.port`).
udp_open :: (bind_address: string = "0.0.0.0", port: u16 = 0) -> Udp_Socket, bool {
    result: Udp_Socket;

    #if OS == .WASM {
        return result, false;
    } else {
        if !socket_init() return result, false;

        handle := socket(AF_INET, .SOCK_DGRAM, .UDP);
        if handle == INVALID_SOCKET return result, false;

        if bind(handle, bind_address, port) != 0 || !set_blocking(handle, false) {
            close_and_reset(*handle);
            return result, false;
        }

        local: sockaddr_in;
        length: socklen_t = size_of(sockaddr_in);

        if getsockname(handle, cast(*sockaddr) *local, *length) != 0 {
            close_and_reset(*handle);
            return result, false;
        }

        result.handle = handle;
        result.port = ntohs(local.sin_port);

        return result, true;
    }
}

// Closes the socket; safe to call twice.
udp_close :: (s: *Udp_Socket) {
    if s.handle == INVALID_SOCKET return;
    close_and_reset(*s.handle);
    s.port = 0;
}

// Sends one datagram (at most about 1472 bytes survive a typical Ethernet path). Returns false when the datagram could
// not be handed to the OS (full send buffer counts as a drop, which UDP allows).
udp_send :: (s: *Udp_Socket, to: Udp_Address, data: [] u8) -> bool {
    #if OS == .WASM {
        return false;
    } else {
        if s.handle == INVALID_SOCKET return false;

        target := to_sockaddr(to);
        address := cast(*sockaddr) *target;

        #if OS == .WINDOWS sent := sendto(s.handle, data.data, cast(s32) data.count, NO_FLAGS, address, size_of(sockaddr_in));
        else sent := sendto(s.handle, data.data, cast(Length) data.count, NO_FLAGS, address, size_of(sockaddr_in));

        if sent != data.count return false;

        s.datagrams_sent += 1;
        s.bytes_sent += data.count;

        return true;
    }
}

// Receives one pending datagram into `buffer`. Returns its size and sender, or -1 when nothing is waiting (or the
// socket is closed). Datagrams larger than the buffer are truncated by the OS.
udp_receive :: (s: *Udp_Socket, buffer: [] u8) -> s64, Udp_Address {
    from_address: Udp_Address;

    #if OS == .WASM {
        return -1, from_address;
    } else {
        if s.handle == INVALID_SOCKET return -1, from_address;

        from: sockaddr_in;
        from_length: socklen_t = size_of(sockaddr_in);

        source := cast(*sockaddr) *from;

        #if OS == .WINDOWS got := recvfrom(s.handle, buffer.data, cast(s32) buffer.count, NO_FLAGS, source, *from_length);
        else got := recvfrom(s.handle, buffer.data, cast(Length) buffer.count, NO_FLAGS, source, *from_length);

        if got < 0 return -1, from_address;

        s.datagrams_received += 1;
        s.bytes_received += got;

        return got, from_sockaddr(from);
    }
}

// Parses "a.b.c.d:port" (or "a.b.c.d" with `default_port`).
udp_parse_address :: (text: string, default_port: u16 = 0) -> Udp_Address, bool {
    result: Udp_Address;
    host := text;
    port_text := "";

    colon := find_index_from_left(text, #char ":");

    if colon >= 0 {
        host = slice(text, 0, colon);
        port_text = slice(text, colon + 1, text.count - colon - 1);
    }

    parts := 0;
    value: u32 = 0;
    digits := 0;

    for 0..host.count {
        c: u8 = #char ".";
        if it < host.count c = host[it];

        if c >= #char "0" && c <= #char "9" {
            value = value * 10 + (c - #char "0");
            digits += 1;
            if value > 255 || digits > 3 return result, false;
        } else if c == #char "." {
            if digits == 0 || parts >= 4 return result, false;

            result.ip = (result.ip << 8) | value;
            parts += 1;
            value = 0;
            digits = 0;
        } else {
            return result, false;
        }
    }

    // The loop's final separator closed the fourth part.
    if parts != 4 return result, false;

    result.port = default_port;

    if port_text.count > 0 {
        port: u32 = 0;

        for port_text {
            c := it;
            if c < #char "0" || c > #char "9" return result, false;
            port = port * 10 + (c - #char "0");
            if port > 65535 return result, false;
        }

        result.port = cast(u16) port;
    }

    return result, true;
}

// Formats an address as "a.b.c.d:port" in the temporary allocator.
udp_format_address :: (address: Udp_Address) -> string {
    return tprint("%.%.%.%:%", (address.ip >> 24) & 255, (address.ip >> 16) & 255, (address.ip >> 8) & 255,
                  address.ip & 255, address.port);
}

#scope_file

to_sockaddr :: (address: Udp_Address) -> sockaddr_in {
    result: sockaddr_in;
    result.sin_family = AF_INET;
    result.sin_port = htons(address.port);
    bits := htonl(address.ip);

    #if OS == .MACOS || OS == .IOS result.sin_len = size_of(sockaddr_in);
    #if OS == .WINDOWS result.sin_addr.S_un.S_addr = bits;
    else result.sin_addr.s_addr = bits;

    return result;
}

from_sockaddr :: (address: sockaddr_in) -> Udp_Address {
    result: Udp_Address;
    result.port = ntohs(address.sin_port);

    #if OS == .WINDOWS result.ip = ntohl(address.sin_addr.S_un.S_addr);
    else result.ip = ntohl(address.sin_addr.s_addr);

    return result;
}

NO_FLAGS :: cast(MSG) 0;

#if size_of(*void) == 4 Length :: u32;
else Length :: u64;
