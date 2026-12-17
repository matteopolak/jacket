// The client Autobahn's fuzzingserver tests: it asks for the case count, echoes every message of each case
// back and asks for the reports. tools/websocket_conformance/autobahn.py builds it and runs it.
//
//     jaic tools/websocket_conformance/autobahn/client.jai -exe ./ws_client
//     ./ws_client 127.0.0.1:9002 jacket
#import "Basic";
#import "Extensions/WebSocket";
Io :: #import "Extensions/Io";

base := "127.0.0.1:9001";
agent := "jacket";

// Connects to `path` and echoes messages until the case ends. With `count_only` it returns the first message
// (the case count request) instead.
run :: (path: string, count_only := false) -> string {
    connection, error := ws_connect(tprint("ws://%/%", base, path));

    if error.kind != .NONE {
        print("connect % failed: %\n", path, error_text(error), to_standard_error = true);

        return "";
    }

    first: string;

    while true {
        event := read(*connection);

        if event.kind != .MESSAGE break;

        if count_only {
            first = copy_string(cast(string) event.data);
            break;
        }

        if write(*connection, event.data, event.opcode).kind != .NONE break;
    }

    close(*connection);
    free(*connection);

    return first;
}

main :: () {
    args := get_command_line_arguments();

    if args.count > 1 base = args[1];
    if args.count > 2 agent = args[2];

    Io.io_run(() {
        text := run("getCaseCount", count_only = true);
        count, ok := string_to_int(text);

        assert(ok, "no case count");
        print("% cases\n", count);

        for 1..count {
            run(tprint("runCase?case=%&agent=%", it, agent));
            reset_temporary_storage();
        }

        run(tprint("updateReports?agent=%", agent));
    });
}
