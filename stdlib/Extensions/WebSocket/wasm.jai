// The browser's WebSocket (`OS == .WASM`). A [Ws_Client] is a client connection the page owns: the
// program never sees frames, only whole messages, and nothing blocks. The page side is
// crates/jai-wasm/js/websocket_host.mjs, which queues incoming messages until [ws_client_receive]
// asks for them. Where the page does not provide it, [ws_client_connect] fails instead of trapping.
//
// ```jai,no_run,only(wasm)
// #import "Extensions/WebSocket";
//
// main :: () {
//     client, error := ws_client_connect("wss://example.com/echo");
//     if error.kind != .NONE {
//         print("%\n", error_text(error));
//         return;
//     }
//     defer free(*client);
//     defer ws_client_close(*client);
//
//     ws_client_send(*client, cast([] u8) "hello"); // held until the connection opens
//     while ws_client_state(*client) != .CLOSED {
//         event := ws_client_receive(*client);
//         if event.kind == .MESSAGE print("got % bytes\n", event.data.count);
//         // ...once per frame, or after waiting for the page
//     }
// }
// ```

// Where a [Ws_Client] is in its life. A connection only moves forward.
Ws_Client_State :: enum {
    CONNECTING; // the handshake has not finished; sends are held until it does
    OPEN;
    CLOSING; // [ws_client_close] ran or the peer sent a close; messages already received can still be read
    CLOSED; // finished, or never connected
}

// A connection through the browser's WebSocket. Start one with [ws_client_connect], end it with
// [ws_client_close] and then release it with [free]. Do not copy it: copies share the connection
// but not the receive buffer.
Ws_Client :: struct {
    handle: s32 = -1;
    message: [..] u8; // the last received message; see [ws_client_receive]
}

// Whether the page provides WebSocket host calls at all. [ws_client_connect] answers this with
// an error, so call it only to choose a fallback before connecting.
//
// ```jai,no_run,only(wasm)
// if !ws_client_available() print("no WebSocket here\n");
// ```
ws_client_available :: () -> bool {
    name :: "jai_websocket_open";
    return jai_host_provides(name.data, cast(u64) name.count) != 0;
}

// Starts connecting to a `ws://` or `wss://` URL and returns at once; poll [ws_client_state] to
// see when it opens. It fails with `.HANDSHAKE` for another scheme or an empty host, and with
// `.TRANSPORT` when the page provides no WebSocket or refuses the URL (a `ws://` URL from an
// `https://` page, a blocked port). A connection that fails later ends as `.CLOSED` with close
// code 1006 on the `.CLOSE` event of [ws_client_receive].
//
// ```jai,no_run,only(wasm)
// client, error := ws_client_connect("ws://localhost:8080/net");
// if error.kind == .NONE {
//     ws_client_close(*client);
//     free(*client);
// }
// ```
ws_client_connect :: (url: string) -> Ws_Client, Ws_Error {
    client: Ws_Client;

    rest := ifx begins_with(url, "ws://") then slice(url, 5, url.count - 5)
        else ifx begins_with(url, "wss://") then slice(url, 6, url.count - 6)
        else "";

    if rest.count == 0 || rest[0] == #char "/" {
        return client, .{ .HANDSHAKE, "a WebSocket URL starts with ws:// or wss:// and names a host", 0 };
    }

    if !ws_client_available() return client, .{ .TRANSPORT, "this page provides no WebSocket", 0 };

    client.handle = jai_websocket_open(url.data, cast(s32) url.count);
    if client.handle < 0 return client, .{ .TRANSPORT, "the page refused the URL", 0 };

    return client, .{};
}

// The state of the connection; `.CLOSED` for a client that never connected or was freed.
ws_client_state :: (client: *Ws_Client) -> Ws_Client_State {
    if client.handle < 0 return .CLOSED;

    return cast(Ws_Client_State) clamp(jai_websocket_state(client.handle), 0, 3);
}

// Sends `data` as one binary message. While the connection is still `.CONNECTING` the message is held
// and sent, in order, when it opens. Fails with `.CLOSED` once it is closing or closed.
//
// ```jai,no_run,only(wasm)
// client, error := ws_client_connect("ws://localhost:8080/net");
// if error.kind == .NONE {
//     assert(ws_client_send(*client, .[1, 2, 3]).kind == .NONE);
//     ws_client_close(*client);
//     free(*client);
// }
// ```
ws_client_send :: (client: *Ws_Client, data: [] u8) -> Ws_Error {
    if client.handle < 0 || jai_websocket_send(client.handle, data.data, cast(s32) data.count) != 0 {
        return .{ .CLOSED, "the connection is closing or closed", 0 };
    }

    return .{};
}

// Takes the next received message without waiting. The result is a `.MESSAGE` (`opcode` says
// text or binary; `data` is valid until the next call or [free]), `.NEED_MORE` when nothing has
// arrived, or `.CLOSE` once the connection is closed and every message was read; `code` is the
// close code, 1006 when it failed. A `.CLOSE` repeats on every later call.
ws_client_receive :: (client: *Ws_Client) -> Ws_Event {
    if client.handle >= 0 {
        size: s64;
        text: u32;

        if jai_websocket_peek(client.handle, *size, *text) != 0 {
            array_resize(*client.message, size, initialize = false);
            taken := jai_websocket_take(client.handle, client.message.data, size);
            assert(taken == size, "the page lost a message it announced");

            return .{ kind = .MESSAGE, opcode = ifx text != 0 then Ws_Opcode.TEXT else .BINARY, data = client.message };
        }

        if ws_client_state(client) != .CLOSED return .{ kind = .NEED_MORE };

        return .{ kind = .CLOSE, code = cast(u16) clamp(jai_websocket_close_code(client.handle), 0, 65535) };
    }

    return .{ kind = .CLOSE, code = 1006 };
}

// Closes a live connection with the normal close code 1000: the peer is told and the state goes
// to `.CLOSING`, then `.CLOSED`. Messages already received stay readable. Closing a connection that is
// closing, closed or never connected does nothing. It does not release memory; call [free] after.
ws_client_close :: (client: *Ws_Client) {
    if client.handle >= 0 jai_websocket_close(client.handle);
}

// Releases the client's memory and the page's record of it. It never closes anything, so close a live
// connection first: it asserts when the connection is still `.CONNECTING` or `.OPEN`. Safe to repeat.
free :: (client: *Ws_Client) {
    if client.handle >= 0 {
        state := ws_client_state(client);
        assert(state == .CLOSING || state == .CLOSED, "call ws_client_close before free");
        jai_websocket_free(client.handle);
    }

    array_free(client.message);
    client.handle = -1;
}

#scope_module

// Host procedures (no library: the sandbox resolves them by name; see websocket_host.mjs).
// Whether the page provides the host procedure `name` (0 when it has no host at all).
jai_host_provides :: (name: *u8, count: u64) -> u32 #foreign;
jai_websocket_open :: (url: *u8, length: s32) -> s32 #foreign;
jai_websocket_state :: (handle: s32) -> s32 #foreign;
jai_websocket_send :: (handle: s32, data: *u8, length: s32) -> s32 #foreign;
jai_websocket_peek :: (handle: s32, size: *s64, text: *u32) -> u32 #foreign;
jai_websocket_take :: (handle: s32, buffer: *u8, capacity: s64) -> s64 #foreign;
jai_websocket_close_code :: (handle: s32) -> s32 #foreign;
jai_websocket_close :: (handle: s32) #foreign;
jai_websocket_free :: (handle: s32) #foreign;
