# UDP

`Extensions/Udp` is non-blocking IPv4 UDP datagram sockets, a thin layer over `Socket` that never blocks so a game can poll it once a frame. A program on fibers uses [Io's UDP](io-engine.md#udp), where a receive waits without polling.

```jai
#import "Basic";
#import "Extensions/Udp";

main :: () {
    server, ok := udp_open("127.0.0.1", 0);       // port 0: the OS chooses, read it from server.port
    client, _ := udp_open("127.0.0.1", 0);
    defer udp_close(*server);
    defer udp_close(*client);
    assert(ok);

    udp_send(*client, Udp_Address.{ ip = 0x7f000001, port = server.port }, .[1, 2, 3]);

    buffer: [1500] u8;
    size, from := udp_receive(*server, buffer);   // -1 when nothing is waiting
    while size < 0 {
        sleep_milliseconds(1);
        size, from = udp_receive(*server, buffer);
    }
    print("% bytes: %\n", size, array_view(buffer, 0, size));
    print("% %\n", from.ip == 0x7f000001, from.port == client.port);
    print("%\n", udp_format_address(udp_parse_address("10.0.0.2", 7000),, temp));
}
```

```text
3 bytes: [1, 2, 3]
true true
10.0.0.2:7000
```

`Udp_Address` is an endpoint with `ip` in host order, which `udp_parse_address("a.b.c.d:port", default_port)` and `udp_format_address` convert from and to text. `udp_send` returns false when the system didn't take the datagram, a full buffer being a drop that UDP allows, and `Udp_Socket` keeps datagram and byte counters for network panels. There are no sockets on wasm, so `udp_open` returns false there, and IPv6 isn't supported. `stdlib/Extensions/Udp/tests/udp.jai` exchanges datagrams over 127.0.0.1 with bounded polling loops.
