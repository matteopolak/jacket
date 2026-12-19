// test: skip_on(.WASM, reason = "WASI cannot create sockets, so udp_open returns false")
// UDP over 127.0.0.1 with OS-assigned ports: datagram boundaries, sender addresses, empty datagrams, an idle socket
// reporting "nothing waiting" and address parsing. Polling loops are bounded by iteration counts, never by time.
#import "Basic";
#import "Extensions/Udp";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;
    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

// Polls until a datagram arrives (loopback delivery is immediate in practice; the bound only guards against hangs).
poll :: (s: *Udp_Socket, buffer: [] u8) -> s64, Udp_Address {
    for 1..200000 {
        size, from := udp_receive(s, buffer);
        if size >= 0 return size, from;
    }

    return -1, .{};
}

main :: () {
    a, ok_a := udp_open("127.0.0.1", 0);
    b, ok_b := udp_open("127.0.0.1", 0);

    expect(ok_a && ok_b, "open two sockets");

    if !ok_a || !ok_b {
        print("skipped: no sockets\n");
        return;
    }

    expect(a.port != 0 && b.port != 0 && a.port != b.port, "distinct bound ports");

    buffer: [2048] u8;
    size, from := udp_receive(*a, buffer);

    expect(size == -1, "idle socket has nothing waiting");

    to_b := Udp_Address.{ ip = 0x7f000001, port = b.port };
    sizes :: s64.[1, 1200, 0];
    payload: [1200] u8;

    for *payload it.* = cast,trunc(u8) (it_index * 13);

    for sizes expect(udp_send(*a, to_b, .{ count = it, data = payload.data }), "send");

    for sizes {
        size, from = poll(*b, buffer);
        expect(size == it, "datagram keeps its size");
        expect(from.port == a.port && from.ip == 0x7f000001, "sender address");

        for 0..size - 1 if buffer[it] != payload[it] {
            expect(false, "payload");
            break;
        }
    }

    // Reply to the sender found in the datagram.
    expect(udp_send(*b, from, .[7, 8, 9]), "reply");
    size, from = poll(*a, buffer);
    expect(size == 3 && buffer[2] == 9 && from.port == b.port, "reply arrives");
    expect(a.datagrams_sent == 3 && b.datagrams_received == 3 && b.bytes_received == 1201, "counters");

    address, ok := udp_parse_address("10.20.30.40:5000");

    expect(ok && address.ip == 0x0a141e28 && address.port == 5000, "parse with port");
    address, ok = udp_parse_address("1.2.3.4", 77);
    expect(ok && address.ip == 0x01020304 && address.port == 77, "parse with default port");
    _, ok = udp_parse_address("1.2.3");
    expect(!ok, "three parts rejected");
    _, ok = udp_parse_address("1.2.3.256:1");
    expect(!ok, "octet range");
    _, ok = udp_parse_address("1.2.3.4:70000");
    expect(!ok, "port range");
    _, ok = udp_parse_address("a.b.c.d");
    expect(!ok, "letters rejected");
    expect(udp_format_address(address) == "1.2.3.4:77", "format");

    udp_close(*a);
    udp_close(*a);
    expect(!udp_is_open(*a), "closed");
    expect(!udp_send(*a, to_b, .[1]), "send on closed socket fails");
    udp_close(*b);

    if failures > 0 {
        print("% failure(s)\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
