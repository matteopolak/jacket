// test: only(.LINUX,.MACOS)
// A program that imports both Socket and POSIX sees one `sockaddr_in`, one `sockaddr` and one `in_addr`:
// an address built from the POSIX names goes through Socket's `to_string` and Socket's own calls.
#import "Basic";
#import "Socket";
#import "POSIX";

main :: () {
    address: sockaddr_in;
    address.sin_family = AF_INET;
    address.sin_port = htons(8080);
    address.sin_addr.s_addr = htonl(0x7f000001);

    text := to_string(address);

    defer free(text);
    print("%\n", text);
    assert(text == "127.0.0.1:8080");

    listener := socket(AF_INET, .SOCK_STREAM, 0);

    assert(listener >= 0);
    defer close(listener);

    // The call a program makes with the POSIX spelling of the address types.
    loopback: sockaddr_in;
    loopback.sin_family = AF_INET;
    loopback.sin_addr.s_addr = htonl(0x7f000001);
    assert(bind(listener, cast(*sockaddr) *loopback, size_of(sockaddr_in)) == 0);
    print("ok\n");
}

// Ours: POSIX bindings shared with Socket
//= exit 0
