# UDP

`#import "Extensions/Udp"` provides non-blocking IPv4 UDP datagram sockets. `Extensions/Io` has no UDP; this module is a thin layer over `Socket` that never blocks, so a game polls it once per frame.

```jai
server, ok := udp_open("127.0.0.1", 0);   // port 0: the OS chooses, read it from server.port
udp_send(*client, Udp_Address.{ip = 0x7f000001, port = server.port}, .[1, 2, 3]);
buffer: [1500] u8;
size, from := udp_receive(*server, buffer);   // size is -1 when nothing is waiting
udp_close(*server);
```

- `Udp_Address` is an IPv4 endpoint with `ip` in host order. `udp_parse_address("a.b.c.d:port", default_port)` and `udp_format_address` convert to and from text.
- `udp_send` returns false when the OS did not accept the datagram (a full buffer is a drop, which UDP allows).
- `Udp_Socket` keeps datagram and byte counters for network panels.
- Under `OS == .WASM` sockets do not exist, so `udp_open` returns false.
- IPv6 is not supported.

The test `stdlib/Extensions/Udp/tests/udp.jai` exchanges datagrams over 127.0.0.1 with bounded polling loops.
