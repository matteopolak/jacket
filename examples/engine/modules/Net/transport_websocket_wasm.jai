// Browser WebSocket transport (client only), used when `OS == .WASM`. It runs on the browser client of
// `Extensions/WebSocket` (`Ws_Client`), whose page side is `websocket_host.mjs`; see the top of
// transport_websocket.jai for what the page must do.

// The browser's WebSocket; there is no server in a browser.
websocket_listener :: (bind_address: string, port: u16) -> *Transport {
    return null;
}

// Makes a client transport over the browser's WebSocket.
websocket_client :: () -> *Transport {
    state := New(Wasm_Ws);

    t := New(Transport);
    t.name = "websocket-browser";
    t.data = state;
    t.reliable = true;
    t.max_packet = 1200;
    t.send = (t: *Transport, peer: Peer, bytes: [] u8) {
        state := cast(*Wasm_Ws) t.data;
        if state.connected && peer == 1 Ws.ws_client_send(*state.client, bytes);
    };

    t.poll = (t: *Transport, event: *Transport_Event) -> bool {
        state := cast(*Wasm_Ws) t.data;
        if !state.connected return false;

        while true {
            received := Ws.ws_client_receive(*state.client);

            if received.kind == {
                case .MESSAGE;
                    // Packets are binary; ignore any text message. The data lasts until the next poll.
                    if received.opcode != .BINARY continue;

                    event.* = .{ kind = .PACKET, peer = 1, data = received.data };

                    return true;
                case .CLOSE;
                    if state.reported return false;

                    state.reported = true;
                    event.* = .{ kind = .DISCONNECTED, peer = 1 };

                    return true;
                case;
                    return false;
            }
        }

        return false;
    };

    t.connect = (t: *Transport, address: string) -> Peer {
        state := cast(*Wasm_Ws) t.data;

        release(state);

        client, error := Ws.ws_client_connect(address);
        if error.kind != .NONE return NO_PEER;

        state.client = client;
        state.connected = true;
        state.reported = false;

        return 1;
    };

    t.disconnect = (t: *Transport, peer: Peer) {
        state := cast(*Wasm_Ws) t.data;
        release(state);
    };

    t.close = (t: *Transport) {
        state := cast(*Wasm_Ws) t.data;
        release(state);
        free(state);
    };

    return t;
}

#scope_file

Ws :: #import "Extensions/WebSocket";

Wasm_Ws :: struct {
    client: Ws.Ws_Client;
    connected: bool; // `client` holds a connection
    reported: bool; // the disconnect was reported
}

// Closes the connection, if any, and releases the client.
release :: (state: *Wasm_Ws) {
    if !state.connected return;

    Ws.ws_client_close(*state.client);
    Ws.free(*state.client);
    state.connected = false;
}
