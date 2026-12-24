// test: skip_on(.WASM, reason = "needs Io fibers")
// A connection's message and compression buffers are not allocated with the allocator of whichever call grew them
// first: an arena a `read` or `write` ran under can be reset and reused while the connection stays open.
#import "Basic";
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";

memory: [] u8;
used: s64;
over: bool;

arena :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode != .ALLOCATE && mode != .RESIZE && mode != .FREE return null;

    assert(!over, "% through an allocator that is gone", mode);

    if mode == .FREE return null;

    start := (used + 15) & ~15;

    assert(start + size <= memory.count, "the arena is full");

    used = start + size;

    result := memory.data + start;

    if mode == .RESIZE && old_memory memcpy(result, old_memory, min(old_size, size));

    return result;
}

echo :: (connection: *Ws_Connection) {
    while true {
        event := read(connection);

        if event.kind != .MESSAGE break;

        assert(write(connection, event.data, event.opcode).kind == .NONE);
    }
}

route :: (request: *Http.Request) -> Http.Response {
    return ws_upgrade(request, echo);
}

exchange :: (connection: *Ws_Connection, size: int) {
    message := NewArray(size, u8, false);

    defer free(message.data);

    for *message it.* = cast(u8) (#char "a" + it_index % 23);

    assert(write(connection, message, .TEXT).kind == .NONE);

    event := read(connection);

    assert(event.kind == .MESSAGE && cast(string) event.data == cast(string) message, "% of %", event.data.count, size);
}

main :: () {
    memory = NewArray(8 * 1024 * 1024, u8);

    Io.io_run(() {
        app: Http.App;

        Http.get(*app, "/", route);

        api := Http.test_client(*app);
        connection, error := ws_connect("ws://localhost/", .{ client = api });

        assert(error.kind == .NONE);

        {
            push_allocator(arena, null);

            exchange(*connection, 100);
        }

        memset(memory.data, 0xAB, memory.count);
        over = true;

        exchange(*connection, 100_000);
        assert(close(*connection).kind == .NONE);
        free(*connection);
    });

    print("kept\n");
}

//= exit 0
//= stdout
//| kept
