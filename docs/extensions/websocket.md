# WebSocket

`Extensions/WebSocket` implements RFC 6455 messages and RFC 7692 permessage-deflate. The codec is sans-IO and builds for wasm, and native connections use the [Http](http-server.md) client's transport and TLS configuration and the server's routed upgrade callback. This program serves an echo route and talks to it over loopback:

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

`ws_connect("wss://host/echo")` runs inside `Io.io_run`, with `Ws_Options.client` an optional Http client that supplies the transport and TLS trust. URLs are absolute `ws://` or `wss://`, redirects are refused, upgrade requests force HTTP/1.1 without changing the client's settings, and HTTP/2 WebSockets and other extensions aren't supported.

`ws_upgrade` checks for an HTTP/1.1 GET, version 13 and the canonical 16-byte Base64 key, picks the first configured subprotocol the client offered and returns a 101, which route middleware can reject like any response. After the response Http calls the handler with the plain or TLS link and any bytes read past the head, keeping ownership and closing it when the handler returns. `ws_upgrade(request, handler, *state)` calls `handler(connection, *state)`, the state having to outlive the connection.

`read` returns messages or close events, answering pings and consuming pongs. `write` sends a message, validating text and fragmenting at the configured frame limit. `close` sends close, waits for the peer under a cleanup deadline and closes a client-owned link, `abort` closes without a handshake and `free` releases buffers, asserting if a client-owned link is still open, so call `close` or `abort` first (repeating it is safe). Server handlers borrow their connection and returning closes it, clients own theirs and should `defer free`. Don't copy an active `Ws_Connection`; one reader and one writer may run at once, writes serialized per whole message, and `close` needs no concurrent reader. A `read` waiting in one fiber is ended by `Io.cancel` of that fiber or by `Ws_Options.read_timeout`; either returns `.ERROR` and disposes the connection, so no close frame is sent. EOF without a close frame is an error, protocol failures send a close when they can and transport failures abort.

## In the browser

On wasm the codec is the same, but connections use the page's WebSocket through `Ws_Client` (`wasm.jai`), and `ws_connect`, `ws_upgrade` and `Ws_Connection` don't exist:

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

`ws_client_connect` returns at once, failing with `.HANDSHAKE` for a URL that isn't `ws://` or `wss://` and `.TRANSPORT` when the page has no WebSocket host (`ws_client_available()`) or refuses the URL, so a program can fall back. `ws_client_state` is `.CONNECTING`, `.OPEN`, `.CLOSING` or `.CLOSED`. `ws_client_send` sends a binary message, held while connecting and sent in order on open, failing with `.CLOSED` once closing. `ws_client_receive` never waits and returns `.MESSAGE` (bytes valid until the next call), `.NEED_MORE` or `.CLOSE` with the code (1006 for a failed connection) once closed and drained. `ws_client_close` closes with 1000 and `free` asserts while the connection is live, and a `Ws_Client` mustn't be copied. The page delivers messages only while the program waits, for example in `webgpu_present`, so a loop that never yields sees none.

The page side is `crates/jai-wasm/js/websocket_host.mjs` in the [browser bundle](../tools/playground.md); merge its host functions into the engine's host:

```js
import { createWebSocketHost } from "./websocket_host.mjs";
const sockets = createWebSocketHost();
const host = createWebGPUHost({ canvas });
const engine = await createEngine(bytes, { host: { ...host, functions: { ...host.functions, ...sockets.functions } } });
// when the program ends or the page unloads:
sockets.closeAll();
```

Every host function is synchronous, incoming messages being queued as they arrive: `jai_websocket_open`, `_state`, `_send`, `_peek`, `_take`, `_close_code`, `_close` and `_free`, with signatures in the host file. `tools/bindings/test_websocket_host.ts` runs a Jai program against a real localhost echo server (`JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_websocket_host.ts`), and under the WASI runner the calls are absent and connecting fails cleanly (`tests/browser-client.jai`). The engine's `Net` module uses this client in browsers.

## Limits and compression

`Ws_Limits`, set on `Ws_Codec.limits` or `Ws_Options.limits`, defaults to a 16 MiB frame and 64 MiB message, bounding both wire storage and inflated output, and native writes require a positive frame limit. `Ws_Options.compression` is true by default and `protocols` an empty, borrowed, ordered list. Timeouts are in milliseconds, handshake and write 30000, read 0 and close 5000, a nonpositive one disabling that budget while outer Io deadlines still apply; close cleanup uses `Io.with_grace` and automatic control replies obey the write budget.

`ws_negotiate(header, role)` parses a header of at most 8 KiB (`.CLIENT` reads a server's answer, more strictly than an offer), supporting no-context-takeover on both sides and window bits 8 to 15. A server may decline a bad offer while accepting the base protocol, a client rejects invalid or unsolicited responses, window bits appear in a response only if offered, and a server agrees to `server_no_context_takeover` but never asks for `client_no_context_takeover`. `Deflate.deflate` and `inflate` with `.MESSAGE` handle a message with the RFC 7692 flush tail omitted, keeping only the negotiated sliding history unless no-context-takeover. Uncompressed messages and control frames don't update it. Inflate enforces output size and match distance, windows below 15 are encoded with stored blocks so no distance leaves them and output is bounded while decoding, compressed input counting against the message limit too.

## The codec

`parse(*codec, bytes)` returns the bytes consumed and one `Ws_Event`; feed the rest after each and read more on `.NEED_MORE`. `codec.role` is `.SERVER` by default, so set `.CLIENT` to receive server frames, clients masking every frame and servers none. Reserved bits and opcodes, noncanonical lengths, bad continuations and malformed control frames are rejected before their payload is accepted, text UTF-8 validation continues across fragments (so control frames can interleave) and close codes and reasons are checked. Events borrow codec storage until the next parse, `free(*codec)` frees and resets, and failures are sticky values with a kind, a static message and a byte offset, which for compressed content locates the wire message. The codec keeps one bounded message, a control payload and at most one history window. `ws_frame(*out, opcode, data, options)` appends a frame to your array, with `Ws_Frame_Options` `final`, `compressed`, `masked`, the `key` and limits; the explicit key keeps the portable codec free of an OS random source, and native client writes take a fresh key from the system's secure generator for each frame.

## Testing

```sh
export PATH="$TOOLCHAIN/bin:$PATH" JAIC_STDLIB="$PWD/stdlib"
jacket test --path stdlib/Extensions/WebSocket
jacket test --path stdlib/Extensions/WebSocket --interp
jacket test --path stdlib/Extensions/WebSocket --os wasm --runner 'node tools/wasi_run.ts'
jacket bench --path stdlib/Extensions/WebSocket
```

Unit tests need no external service, and the benchmark starts its own loopback echo server for ws and wss, plain and Deflate, with the committed certificates, message contents passing through `black_box`. A separate Python peer drives the interop conformance:

```sh
jaic stdlib/Extensions/WebSocket/tests/support/peer.jai -exe target/ws-peer
jaic stdlib/Extensions/WebSocket/tests/support/conformance.jai -exe target/ws-conformance
target/ws-conformance python3.14 target/ws-peer target/ws-interop
```

The driver asserts the expected ten-result pass list over ws and wss, with and without compression including no-context-takeover, using the pinned Python `websockets` wheel; the `websocket interop` workflow runs it nightly on Linux.

The [Autobahn testsuite](https://github.com/crossbario/autobahn-testsuite) (the `crossbario/autobahn-testsuite` 25.10.1 image) tests the server with `fuzzingclient` and the client with `fuzzingserver`, over every case including permessage-deflate, with `python3 tools/conformance/websocket/autobahn.py`. No Docker is needed: the script downloads the image's layers, checks the manifest and layers against their SHA-256, unpacks them and runs `wstest` with its own PyPy in the `tools/bench` sandbox (`bwrap`) beside `server.jai` or `client.jai`, with only loopback, no home directory or repository. Each permessage-deflate subcategory gets its own `wstest` process, because the testsuite frees a case's compression streams long after it and one process for all runs a CI runner out of memory. Both directions pass 514 of 517 cases as plain OK; 7.1.6, 7.13.1 and 7.13.2 are graded informational because the specification leaves the behaviour open. `expected-results.json` lists every case that isn't plain OK and a difference in either direction fails the run, in the `autobahn` job of that workflow. The module needs `Basic`, `String`, `Base64`, the internal SHA-1 and `Extensions/Deflate`, and natively Http, Io, Tls and the secure random helper.
