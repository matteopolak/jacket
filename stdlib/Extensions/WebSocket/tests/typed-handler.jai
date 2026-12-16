// test: skip_on(.WASM, reason = "needs Io fibers")
// A handler with its own state, `free` on every owning type and `error_text`.
#import "Basic";
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";

Tally :: struct {
    messages: int;
    bytes: int;
}

tally: Tally;

count :: (connection: *Ws_Connection, state: *Tally) {
    while true {
        event := read(connection);

        if event.kind != .MESSAGE return;

        state.messages += 1;
        state.bytes += event.data.count;
    }
}

route :: (request: *Http.Request) -> Http.Response {
    return ws_upgrade(request, count, *tally);
}

main :: () {
    Io.io_run(() {
        app: Http.App;

        defer Http.free(*app);
        Http.get(*app, "/", route);

        connection, error := ws_connect("ws://localhost/", .{ client = Http.test_client(*app) });

        assert(error.kind == .NONE, "%", error_text(error));
        assert(write(*connection, cast([] u8) "one").kind == .NONE);
        assert(write(*connection, cast([] u8) "three").kind == .NONE);
        assert(close(*connection).kind == .NONE);
        free(*connection);
        free(*connection);

        assert(tally.messages == 2 && tally.bytes == 8);
        assert(write(*connection, cast([] u8) "late").kind == .CLOSED);
        assert(error_text(Ws_Error.{}) == "no error");
    });

    codec := Ws_Codec.{ role = .CLIENT };

    free(*codec);
    free(*codec);
    assert(codec.role == .SERVER);
}

//= exit 0
