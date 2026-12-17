// test: only(.LINUX,.MACOS)
// The flags, socket type and protocol of an `addrinfo` are the enums of their macros, so they are set by name.
#import "Basic";
P :: #import "POSIX";

main :: () {
    hints: P.addrinfo;

    hints.ai_flags = .PASSIVE | .NUMERICSERV;
    hints.ai_socktype = .STREAM;
    hints.ai_protocol = .TCP;

    assert(cast(u32) hints.ai_flags == P.AI_PASSIVE | P.AI_NUMERICSERV, "the flags are the macros' bits");
    assert(cast(u32) hints.ai_socktype == P.SOCK_STREAM, "the type is the macro's value");
    assert(cast(u32) hints.ai_protocol == P.IPPROTO_TCP, "the protocol is the macro's value");
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
