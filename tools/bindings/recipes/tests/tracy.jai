// Run by tools/bindings/recipe_tests.py for each tested version of the `tracy` recipe. It needs no profiler:
// the test connects to the client as one would, and is told that its protocol version is not the client's.

#import "Basic";
#import "Socket";
#import "Extensions/Bindings/Tracy";

// Where the client listens, or the next of the twenty ports after it when another program has that one.
PORT :: 8086;

// The client's answer to a profiler that speaks protocol version 0. Its thread opens the port after the
// program has started.
greet_the_client :: () -> u8 {
    for attempt: 1..500 {
        status := greet_a_port();

        if status return status;

        sleep_milliseconds(10);
    }

    return 0;
}

greet_a_port :: () -> u8 {
    for PORT..PORT + 19 {
        peer := socket(AF_INET, .SOCK_STREAM, .TCP);

        defer close_and_reset(*peer);

        address: sockaddr_in;
        address.sin_family = AF_INET;
        address.sin_port = htons(cast(u16) it);
        set_loopback(*address);

        if connect(peer, cast(*sockaddr) *address, size_of(sockaddr_in)) != 0 continue;

        hello: [12] u8;

        memcpy(hello.data, "TracyPrf".data, 8);
        assert(send(peer, hello.data, hello.count, cast(MSG) 0) == hello.count);

        status: u8;

        if recv(peer, *status, 1, cast(MSG) 0) == 1 return status;
    }

    return 0;
}

set_loopback :: (address: *sockaddr_in) {
    bytes := cast(*u8) *address.sin_addr;

    bytes[0] = 127;
    bytes[1] = 0;
    bytes[2] = 0;
    bytes[3] = 1;
}

// Tracy keeps a pointer to a zone's record, so it is a global.
zone_record := ___tracy_source_location_data.{ function = "main", file = "tracy.jai", line = 1 };

main :: () {
    assert(socket_init());

    ___tracy_set_thread_name("test");

    outer := ___tracy_emit_zone_begin(*zone_record, 1);
    inner := ___tracy_emit_zone_begin(*zone_record, 1);

    assert(outer.active == 1 && inner.active == 1 && inner.id != outer.id);

    ___tracy_emit_zone_text(inner, "inside", 6);
    ___tracy_emit_zone_value(inner, 42);
    ___tracy_emit_zone_end(inner);
    ___tracy_emit_zone_end(outer);
    ___tracy_emit_plot_int("count", 3);
    ___tracy_emit_logStringL(2, 0, 0, "a message");
    ___tracy_emit_frame_mark(null);

    value: s64;

    ___tracy_emit_memory_alloc(*value, size_of(s64));
    ___tracy_emit_memory_free(*value);

    // `HandshakeProtocolMismatch`: the client's own thread answered.
    assert(greet_the_client() == 2);
    assert(___tracy_connected() == 0);

    print("ok\n");
}
