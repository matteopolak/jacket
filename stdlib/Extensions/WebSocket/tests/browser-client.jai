#import "Basic";
#import "Extensions/WebSocket";

// Without a page that provides the WebSocket host calls (the headless runners), connecting fails
// cleanly and a client that never connected is closed, empty and safe to free.
main :: () {
    #if OS == .WASM check_browser_client();
    print("ok\n");
}

#if OS == .WASM {
    check_browser_client :: () {
        client, error := ws_client_connect("http://example.com/");

        assert(error.kind == .HANDSHAKE);
        assert(ws_client_state(*client) == .CLOSED);

        client, error = ws_client_connect("ws:///nohost");
        assert(error.kind == .HANDSHAKE);

        client, error = ws_client_connect("wss://example.com/echo");

        if ws_client_available() {
            assert(error.kind == .NONE);
            ws_client_close(*client);
        } else {
            assert(error.kind == .TRANSPORT);
            assert(ws_client_send(*client, .[1]).kind == .CLOSED);
            assert(ws_client_receive(*client).kind == .CLOSE);
            assert(ws_client_receive(*client).code == 1006);
        }

        ws_client_close(*client);
        free(*client);
        free(*client);
    }
}

//= stdout
//| ok
