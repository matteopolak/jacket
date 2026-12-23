// test: only(.LINUX, .ANDROID)
// The TCP options and interface names of the system's headers are names of `Socket`, the same on Linux and Android.
// Ours: the names the Android module lacked, and the Linux calls that take them.
#import "Basic";
#import "Socket";

main :: () {
    assert(socket_init());

    s := socket(AF_INET, .SOCK_STREAM, .TCP);

    assert(s >= 0);
    defer close_and_reset(*s);

    on: s32 = 1;

    assert(setsockopt(s, SOL_TCP, TCP_CORK, *on, size_of(s32)) == 0);

    timeout: u32 = 5000;

    assert(setsockopt(s, SOL_TCP, TCP_USER_TIMEOUT, *timeout, size_of(u32)) == 0);

    info: tcp_info;
    length: socklen_t = size_of(tcp_info);

    assert(getsockopt(s, SOL_TCP, TCP_INFO, *info, *length) == 0);

    // The rest only has to be there.
    options := int.[
        TCP_CONGESTION, TCP_DEFER_ACCEPT, TCP_FASTOPEN, TCP_FASTOPEN_CONNECT, TCP_LINGER2, TCP_MAXSEG, TCP_MD5SIG,
        TCP_NOTSENT_LOWAT, TCP_QUICKACK, TCP_SYNCNT, TCP_WINDOW_CLAMP, TCP_ZEROCOPY_RECEIVE,
        IFNAMSIZ, IF_NAMESIZE, IFHWADDRLEN,
    ];

    assert(options.count > 0);

    card: ifreq;
    request: ip_mreq_source;
    packet: in6_pktinfo;

    assert(size_of(type_of(card)) > 0 && size_of(type_of(request)) > 0 && size_of(type_of(packet)) > 0);
    assert(INADDR_ANY == 0);
}

//= exit 0
