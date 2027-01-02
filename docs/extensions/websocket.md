# WebSocket

`Extensions/WebSocket` implements RFC 6455 messages and permessage-deflate (RFC 7692). Natively it connects through the [Http](http-server.md) client and serves from a route of the Http server; in a browser it uses the page's WebSocket; and its codec does no IO, for other transports. This program serves an echo route and talks to it over loopback:

```jai
#import "Basic";
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";
Io   :: #import "Extensions/Io";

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
    Io.io_run(() {
        app: Http.App;
        defer Http.free(*app);
        Http.get(*app, "/echo", route);
        app.config.address = "127.0.0.1:0";
        server, failed := Http.start(*app);
        assert(failed.kind == .NONE);
        defer Http.close(*server);

        url := Http.server_url(server);
        client, error := ws_connect(tprint("ws%/echo", advance(url, 4)));
        assert(error.kind == .NONE);
        defer free(*client);

        write(*client, cast([] u8) "hello", .TEXT);
        event := read(*client);
        print("% %\n", event.kind, cast(string) event.data);
        close(*client);
    });
}
```

```text
MESSAGE hello
```

## Clients and servers

`ws_connect("wss://host/echo")` runs inside `Io.io_run`. Pass an Http client in `Ws_Options.client` to use its transport and TLS trust. Redirects are refused, and WebSocket over HTTP/2 isn't supported.

On a server, return `ws_upgrade(request, echo)` from a route. It checks the handshake, picks the first of your `protocols` that the client offered and answers 101, which middleware can still refuse. `ws_upgrade(request, handler, *state)` passes your state to the handler, which has to outlive the connection. The connection closes when the handler returns.

`read` returns a message or a close event, answering pings itself. `write` sends a message, splitting it into frames. One fiber may read while another writes.

A client owns its connection: `close` it (or `abort`, which skips the closing handshake) and then `free` it. `free` asserts if the link is still open. Don't copy a live `Ws_Connection`. To stop a `read` that's waiting, cancel its fiber with `Io.cancel` or set `Ws_Options.read_timeout`; either gives `.ERROR` and drops the connection without a close frame.

## In the browser

On wasm, `ws_connect`, `ws_upgrade` and `Ws_Connection` don't exist. Use `Ws_Client`, which never waits:

```jai fragment
#import "Basic";
#import "Extensions/WebSocket";

main :: () {
    client, error := ws_client_connect("wss://example.com/echo");
    if error.kind != .NONE {
        print("%\n", error_text(error));
        return;
    }
    defer free(*client);
    defer ws_client_close(*client);

    ws_client_send(*client, cast([] u8) "hello"); // held until the connection opens
    // ...each frame:
    event := ws_client_receive(*client);
    if event.kind == .MESSAGE print("got % bytes\n", event.data.count);
}
```

`ws_client_connect` returns at once. It fails with `.HANDSHAKE` for a URL that isn't `ws://` or `wss://`, and with `.TRANSPORT` if the page has no WebSocket support (`ws_client_available()`) or refuses the URL. `ws_client_send` queues binary messages while the connection opens. `ws_client_receive` returns `.MESSAGE`, whose bytes are valid until the next call, `.NEED_MORE` or `.CLOSE` with a code, 1006 for a failed connection. Messages arrive only while the program waits, for example in `webgpu_present`, so a loop that never yields sees none.

A page of your own merges the WebSocket functions from the [browser bundle](../tools/playground.md) into the engine's host:

```js
import { createWebSocketHost } from "./websocket_host.mjs";
const sockets = createWebSocketHost();
const host = createWebGPUHost({ canvas });
const engine = await createEngine(bytes, { host: { ...host, functions: { ...host.functions, ...sockets.functions } } });
// when the program ends or the page unloads:
sockets.closeAll();
```

Under WASI there's no WebSocket, and connecting fails.

## Limits and compression

| Setting | Default |
| --- | --- |
| `Ws_Limits`, on `Ws_Options.limits` or `Ws_Codec.limits` | 16 MiB a frame, 64 MiB a message |
| `compression` | true |
| handshake and write timeouts | 30000 ms |
| read timeout | 0, none |
| close timeout | 5000 ms |

The limits apply to what arrives on the wire and to what it inflates to. A timeout of 0 or less is no limit. `ws_negotiate(header, role)` parses a `Sec-WebSocket-Extensions` header if you do the handshake yourself.

## The codec

`parse(*codec, bytes)` returns how many bytes it consumed and one `Ws_Event`. Feed it the rest, and read more on `.NEED_MORE`. Set `codec.role` to `.CLIENT` to receive a server's frames; it is `.SERVER` by default. Events borrow the codec's storage until the next parse, and `free(*codec)` releases it. A protocol violation is a sticky error with a kind, a message and a byte offset. `ws_frame(*out, opcode, data, options)` appends a frame to your array; for a client's frames set `masked` and supply the `key`.

## Conformance

Both the client and the server are tested against the [Autobahn testsuite](https://github.com/crossbario/autobahn-testsuite), including permessage-deflate. Every case passes except 7.1.6, 7.13.1 and 7.13.2, which the suite grades as informational because the specification leaves the behaviour open.
