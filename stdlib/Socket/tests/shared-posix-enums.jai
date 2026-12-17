// test: only(.LINUX,.MACOS)
// A program that imports both Socket and POSIX sees one `AI`, `MSG`, `IPPROTO`, `SHUT`, `SCM`, `IFF`, `TCP` and `SOCK`:
// a flag read from POSIX goes into Socket's `addrinfo`, and the same enum names the protocol.
#import "Basic";
#import "Socket";
#import "POSIX";

main :: () {
    hints: addrinfo;
    hints.ai_flags = AI.NUMERICHOST | AI.PASSIVE;
    hints.ai_socktype = .STREAM;
    hints.ai_protocol = .TCP;
    print("flags % socktype % protocol %\n", cast(u32) hints.ai_flags, cast(u32) hints.ai_socktype, cast(u32) hints.ai_protocol);
    assert(cast(u32) (hints.ai_flags & .PASSIVE) != 0);
    assert(cast(u32) (hints.ai_flags & .CANONNAME) == 0);

    flags := MSG.PEEK | MSG.DONTROUTE;

    print("message flags %\n", cast(u32) flags);
    assert(cast(u32) (flags & .PEEK) != 0);

    assert(type_of(SHUT.RD) == type_of(SHUT.WR));
    assert(cast(u32) SHUT.RDWR == 2);
}

// Ours: POSIX bindings shared with Socket
//= stdout
//| flags 5 socktype 1 protocol 6
//| message flags 6
