# WebSocket

`Extensions/WebSocket` implements RFC 6455 messages and RFC 7692 permessage-deflate. The codec is sans-IO and builds for wasm. Native connections use the Http client's transport and TLS configuration and the Http server's routed upgrade callback.

```jai,skip_on(wasm)
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";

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
    defer Http.free(*app);
    Http.get(*app, "/echo", route);
    Http.serve(*app);
}
```

## Connecting as a client

Call `ws_connect("wss://host/echo")` inside `Io.io_run`. `Ws_Options.client` is an optional Http client that supplies the transport and TLS trust configuration.

- URLs must be absolute `ws://` or `wss://`.
- Redirects are refused.
- Upgrade requests force HTTP/1.1 without changing global client settings.
- HTTP/2 WebSockets and extensions other than permessage-deflate are not supported.

## In the browser

On `OS == .WASM` the codec is the same, and connections use the page's own WebSocket through `Ws_Client` (`wasm.jai`) instead of `ws_connect`. `ws_connect`, `ws_upgrade` and `Ws_Connection` do not exist there.

```jai,no_run,only(wasm)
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

- `ws_client_connect(url)` starts connecting and returns at once. It fails with `.HANDSHAKE` for a URL that is not `ws://` or `wss://`, and with `.TRANSPORT` when the page provides no WebSocket host (`ws_client_available()`) or refuses the URL, so a program falls back instead of trapping.
- `ws_client_state` is `.CONNECTING`, `.OPEN`, `.CLOSING` or `.CLOSED`. `ws_client_send` sends one binary message; while connecting the message is held and sent in order when it opens. It fails with `.CLOSED` once the connection is closing or closed.
- `ws_client_receive` never waits. It returns a `.MESSAGE` (text or binary; the bytes are valid until the next call), `.NEED_MORE` when nothing arrived, or `.CLOSE` with the close code (1006 for a failed connection) once the connection is closed and every received message was read.
- `ws_client_close` shuts a live connection down with code 1000. `free` only releases memory, so it asserts if the connection is still connecting or open. Do not copy a `Ws_Client`.
- The page delivers messages only while the program waits for it (for instance `webgpu_present` waiting for a frame); a loop that never yields never sees one.

The page side is `crates/jai-wasm/js/websocket_host.mjs`, shipped in the [browser bundle](../tools/playground.md). Merge its host functions into the engine's host:

```js
import { createWebSocketHost } from "./websocket_host.mjs";
const sockets = createWebSocketHost();
const host = createWebGPUHost({ canvas });
const engine = await createEngine(bytes, { host: { ...host, functions: { ...host.functions, ...sockets.functions } } });
// when the program ends or the page unloads:
sockets.closeAll();
```

Every host function is synchronous: incoming messages are queued as they arrive (`binaryType = "arraybuffer"`). The calls are `jai_websocket_open`, `_state`, `_send`, `_peek`, `_take`, `_close_code`, `_close` and `_free`; their signatures are documented in the host file. `tools/bindings/test_websocket_host.ts` runs a Jai program against a real localhost echo server (`JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_websocket_host.ts`). Under the WASI runner the host calls are absent and connecting fails cleanly (`tests/browser-client.jai`). The engine's `Net` module uses this client for its browser transport.

## Serving upgrades

`ws_upgrade` validates the HTTP/1.1 GET, version 13 and the canonical 16-byte Base64 key. It chooses the first configured subprotocol the client offered and returns a 101 response. Route middleware can reject the request like any response.

After writing the response, Http invokes the handler with the active plain or TLS link and any bytes already read after the head. The server keeps ownership of the link and closes it when the handler returns.

A handler that works on state of yours takes a typed pointer: `ws_upgrade(request, handler, *state)` calls `handler(connection, *state)`. The state must outlive the connection.

## Reading, writing and closing

- `read` returns messages or close events. It answers pings and consumes pongs.
- `write` sends a message. Native `write` validates text and fragments messages at the configured frame limit.
- `close` sends close, waits for the peer under a cleanup deadline, then closes any client-owned link.
- `abort` closes the link without a close handshake.
- `free` releases the buffers. It asserts if the client-owned link is still open, so call `close` or `abort` first; repeating it is safe.

Server handlers borrow their connection, and returning closes it. Client callers own their connection and should `defer free` after `close` or `abort`.

Do not copy an active `Ws_Connection`. One reader and one writer may run concurrently; writes are serialized across whole messages. Close must run without a concurrent reader.

A raw EOF without a close frame is an error. Protocol failures send a close when possible, and transport failures abort the connection.

## Limits and timeouts

`Ws_Limits` defaults to a 16 MiB frame and a 64 MiB message. Set it on `Ws_Codec.limits` or `Ws_Options.limits`. Both wire message storage and inflated output are bounded. Native writes require a positive frame limit.

`Ws_Options.compression` defaults to true. `protocols` is an ordered borrowed list, empty by default.

Timeouts are in milliseconds: handshake and write 30000, read 0, close 5000. A nonpositive timeout disables that budget, and outer Io deadlines still apply. Close cleanup uses `Io.with_grace`. Automatic control replies obey the write budget.

## Compression

`ws_negotiate(header, role)` parses a header capped at 8 KiB; `.CLIENT` reads a server's answer, which is stricter than an offer. Server and client no-context-takeover and window bits 8 to 15 are supported.

- A server can decline an unsupported or invalid offer while accepting the base protocol.
- A client rejects invalid or unsolicited extension responses.
- Window bits appear in the server response only when offered.
- A server agrees to `server_no_context_takeover` but never asks for `client_no_context_takeover`: a client that offers it keeps its context unless it chooses to reset it.

`Deflate.deflate` and `Deflate.inflate` with `.MESSAGE` operate on a message with the RFC 7692 four-byte flush tail omitted.

- Both directions retain only the negotiated sliding history, unless no-context-takeover is selected.
- Uncompressed messages and control frames do not update compression history.
- Inflate enforces both output size and negotiated match distance.
- For outgoing windows below 15, encoding uses stored blocks, so it never emits a distance outside the smaller window.
- Output is bounded while decoding, before any allocation or copy beyond the limit, and compressed input also counts against the message limit.

## The sans-IO codec

`parse(*codec, bytes)` returns the consumed bytes and one `Ws_Event`. Feed the remainder after each event, and read more after `.NEED_MORE`.

Set `codec.role` to `.CLIENT` when receiving server frames (the default is `.SERVER`). Clients must mask every frame and servers must not.

The codec rejects reserved bits and opcodes, noncanonical lengths, invalid continuations and malformed control frames before accepting their payloads. Text UTF-8 validation continues across fragments, which allows control frames between them. Close codes and UTF-8 reasons are checked too.

Events borrow codec-owned storage until the next parse. `free(*codec)` frees all buffers and resets the codec.

Failures are sticky values with a kind, a static message and a byte offset. For compressed content the offset locates the wire message, since an output byte has no unique wire offset.

The codec retains only one bounded message, a control payload and at most one negotiated history window.

`ws_frame(*out, opcode, data, options)` appends one frame to a caller-owned dynamic byte array. `Ws_Frame_Options` holds `final`, `compressed`, `masked`, the masking `key` and the limits. The explicit key keeps the portable codec independent of an OS random source; native client writes get a fresh key from the OS secure generator for every frame.

## Testing

```sh
export PATH="$TOOLCHAIN/bin:$PATH" JAIC_STDLIB="$PWD/stdlib"
jacket test --path stdlib/Extensions/WebSocket
jacket test --path stdlib/Extensions/WebSocket --interp
jacket test --path stdlib/Extensions/WebSocket --os wasm --runner 'node tools/wasi_run.ts'
jacket bench --path stdlib/Extensions/WebSocket
```

Unit tests need no external service. The benchmark starts its own loopback echo server for ws and wss, in plain and Deflate modes, using the committed TLS certificates. Setup precedes the `for b` loop, and message contents and replies pass through `black_box`. These cases do not run Python or Autobahn conformance.

### Interop conformance

The external Python conformance driver uses a separate echo peer:

```sh
jaic stdlib/Extensions/WebSocket/tests/support/peer.jai -exe target/ws-peer
jaic stdlib/Extensions/WebSocket/tests/support/conformance.jai -exe target/ws-conformance
target/ws-conformance python3.14 target/ws-peer target/ws-interop
```

The driver asserts the expected ten-result pass list over ws and wss, with and without compression, including no-context-takeover. It uses the pinned Python `websockets` wheel. The `websocket interop` workflow (`.github/workflows/websocket-conformance.yml`) runs it nightly on Linux.

### Autobahn

The [Autobahn testsuite](https://github.com/crossbario/autobahn-testsuite) (the `crossbario/autobahn-testsuite` 25.10.1 image) tests the server with `fuzzingclient` against an echo server, and the client with `fuzzingserver`, over every case including permessage-deflate:

```sh
python3 tools/conformance/websocket/autobahn.py
```

No Docker is needed. The script downloads the image's layers from the registry, checks the manifest and each layer against their SHA-256, and unpacks them into a folder. `wstest` runs from that folder, with its own PyPy and libraries, in the `tools/bench` sandbox (`bwrap`) beside `tools/conformance/websocket/autobahn/server.jai` or `client.jai`: no network but their own loopback, no home directory, no repository.

Each permessage-deflate subcategory runs in a `wstest` process of its own, against the one server: the testsuite frees a case's compression streams only long after it, and one process for every case runs a CI runner out of memory.

As the server and as the client, 514 of the 517 cases are plain OK. The other three, 7.1.6, 7.13.1 and 7.13.2, are ones Autobahn grades informational because the specification leaves the behaviour open (the order of a message and a close sent back to back, and the answer to close codes 5000 and 65535).

`tools/conformance/websocket/expected-results.json` holds every case whose result is not plain OK, and the run fails when a result differs from it in either direction. The `autobahn` job of the same workflow runs it.

## Requirements

`Basic`, `String`, `Base64`, the internal SHA-1, and `Extensions/Deflate`. Native code also uses Http, Io, Tls through Http, and the internal OS secure random helper.
