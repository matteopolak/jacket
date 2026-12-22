// test: only(.ANDROID) check_only
// `Socket` and `POSIX` name the same Android socket declarations, so a program that imports both can call them.
// Running it needs a device; `jacket test --os android` type-checks it on any machine.
// Ours: the two modules named together.
#import "Socket";
#import "POSIX";

main :: () {
    listener := socket(AF_INET, .SOCK_STREAM, .TCP);
    yes: s32 = 1;

    setsockopt(listener, SOL_SOCKET, SO_REUSEADDR, *yes, size_of(s32));

    address: sockaddr_in;
    address.sin_family = AF_INET;
    bind(listener, cast(*sockaddr) *address, size_of(sockaddr_in));
    listen(listener, 1);
    shutdown(listener, .RDWR);

    channel: [2] s32;

    socketpair(AF_UNIX, .SOCK_STREAM, cast(IPPROTO) 0, *channel);

    message: msghdr;

    sendmsg(channel[0], *message, cast(MSG) 0);
    recvmsg(channel[1], *message, cast(MSG) 0);
}

//= exit 0
