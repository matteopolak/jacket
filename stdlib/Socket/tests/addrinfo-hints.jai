// test: skip_on(.WASM, reason = "WASI preview 1 cannot create sockets")
// The flags, socket type and protocol of an `addrinfo` are enums on every system: a program sets them by name and hands
// the result's fields to `socket` and `send`. The members have a short name and, where the header has one, a long one.
#import "Basic";
#import "Socket";

main :: () {
    assert(socket_init(), "socket_init");

    hints: addrinfo;
    hints.ai_family = AF_INET;
    hints.ai_flags = .NUMERICHOST;
    hints.ai_socktype = .STREAM;
    hints.ai_protocol = .TCP;

    result: *addrinfo;
    status := getaddrinfo("127.0.0.1", null, *hints, *result);

    assert(status == 0, "getaddrinfo: %", status);
    defer freeaddrinfo(result);

    s := socket(result.ai_family, result.ai_socktype, result.ai_protocol);

    assert(s != INVALID_SOCKET, "socket from the result");
    defer close_and_reset(*s);

    address := cast(*sockaddr_in) result.ai_addr;

    assert(address.sin_family == AF_INET, "AF_INET compares without a cast");
    address.sin_family = AF_INET;
    assert(hints.ai_socktype == .STREAM && result.ai_protocol == .TCP, "the result holds the enums");

    six: sockaddr_in6;
    six.sin6_family = AF_INET6;
    assert(six.sin6_family == AF_INET6, "AF_INET6 compares without a cast");

    #if OS == .WINDOWS {
        wide: addrinfoW;
        wide.ai_flags = .NUMERICHOST;
        wide.ai_socktype = .STREAM;
        wide.ai_protocol = .TCP;

        extended: addrinfoexA;
        extended.ai_flags = .NUMERICHOST;
        extended.ai_socktype = .DGRAM;
        extended.ai_protocol = .UDP;

        extended_wide: addrinfoexW;
        extended_wide.ai_flags = .NUMERICHOST;
        extended_wide.ai_socktype = .STREAM;
        extended_wide.ai_protocol = .TCP;

        // The long names the module has offered beside the short ones.
        level := SCOPE_LEVEL.Link;

        assert(level == .ScopeLevelLink);

        // Types named by hand are the ones the records hold.
        priority: PRIORITY_STATUS;
        priority.Sender = SOCKET_PRIORITY_HINT.PriorityHintLow;
        version: WSAVersion;
        version.ecHow = WSAEcomparator.NOTLESS;
        scope: SCOPE_ID;
        scope.Value = 3;
        six.sin6_scope_struct = scope;
        assert(six.sin6_scope_id == 3);
    }

    print("ok\n");
}

// Ours: the Socket module's enum-typed fields and parameters
//= stdout
//| ok
