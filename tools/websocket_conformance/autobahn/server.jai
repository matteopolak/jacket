// The echo server Autobahn's fuzzingclient connects to: every message goes back as it came, text as text and
// binary as binary, with permessage-deflate on. tools/websocket_conformance/autobahn.py builds it and runs it.
//
//     jaic tools/websocket_conformance/autobahn/server.jai -exe ./ws_server
//     ./ws_server 127.0.0.1:9001
#import "Basic";
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";

echo :: (connection: *Ws_Connection) {
    while true {
        event := read(connection);

        if event.kind != .MESSAGE return;
        if write(connection, event.data, event.opcode).kind != .NONE return;
    }
}

route :: (request: *Http.Request) -> Http.Response {
    return ws_upgrade(request, echo);
}

main :: () {
    app: Http.App;

    app.config.address = "127.0.0.1:9001";
    app.config.threads = 1;

    args := get_command_line_arguments();

    if args.count > 1 app.config.address = args[1];

    Http.get(*app, "/", route);

    error := Http.serve(*app);

    if error.kind != .NONE {
        print("%\n", Http.error_text(error), to_standard_error = true);
        exit(1);
    }
}
