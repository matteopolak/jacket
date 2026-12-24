// test: skip_on(.WASM, reason = "needs Io fibers")
#import "Basic";
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";

echo :: (connection: *Ws_Connection) {
    event := read(connection);

    assert(event.kind == .MESSAGE && cast(string) event.data == "hello");
    error := write(connection, event.data, event.opcode);

    assert(error.kind == .NONE);
    event = read(connection);
    assert(event.kind == .CLOSE && event.code == 1000);
}

route :: (request: *Http.Request) -> Http.Response {
    return ws_upgrade(request, echo);
}

// Pings before it reads, so the ping reaches a client that has already sent its close.
pinger :: (connection: *Ws_Connection) {
    assert(write(connection, cast([] u8) "there?", .PING).kind == .NONE);
    event := read(connection);
    assert(event.kind == .CLOSE && event.code == 1000);
}

ping_route :: (request: *Http.Request) -> Http.Response {
    return ws_upgrade(request, pinger);
}

main :: () {
    Io.io_run(() {
        app: Http.App;

        Http.get(*app, "/", route);
        Http.get(*app, "/ping", ping_route);
        api := Http.test_client(*app);
        connection, error := ws_connect("ws://localhost/", .{ client = api });

        assert(error.kind == .NONE);
        error = write(*connection, cast([] u8) "hello", .TEXT);
        assert(error.kind == .NONE);
        event := read(*connection);

        assert(event.kind == .MESSAGE && cast(string) event.data == "hello");
        error = close(*connection);
        assert(error.kind == .NONE, "%: %", error.kind, error.message);
        free(*connection);

        connection, error = ws_connect("ws://localhost/ping", .{ client = api });
        assert(error.kind == .NONE);
        error = close(*connection);
        assert(error.kind == .NONE, "% during close: %", error.kind, error.message);
        free(*connection);
    });
}

//= exit 0
