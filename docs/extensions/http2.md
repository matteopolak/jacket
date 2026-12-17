# HTTP/2

The part of `Extensions/Http` that speaks HTTP/2 (RFC 9113) and HPACK (RFC 7541), for both the server and the client.

Ordinary requests never call it directly: a TLS connection that picks `h2` through ALPN is handed to it, and the usual `App` handlers and `Client` calls work unchanged. [http-server.md](http-server.md) and [http-client.md](http-client.md) cover turning it on and off and the limits you can set.

This page covers the HTTP/2-only APIs (response trailers and duplex exchanges) and then how the implementation works.

## Response trailers

After you read an HTTP/2 response body to EOF, call `response_trailers(*response)` to get the terminal fields and a completion flag.

- The response owns the fields until `close`, even after its stream is released.
- Repeated names keep wire order.
- The flag tells a complete empty block apart from a read that failed or has not finished. HTTP/1.1 responses return false.
- Application protocols must interpret their own terminal status fields; HTTP status 200 and byte EOF do not establish RPC success.

The client and server reject trailers with pseudo headers, connection-specific fields, uppercase names or a missing END_STREAM.

A streaming response producer can call `finish_stream(stream, fields)` after its last `send_chunk` to send an HTTP/2 terminal block.

- This ends the sending direction, so later body writes fail.
- Fields are borrowed until the call returns.
- It returns false for HTTP/1.1, invalid field names, or a stream that has ended or been reset.

## Duplex exchanges

A duplex exchange lets a client and a server send and receive on one HTTP/2 stream at the same time. `Http2_Channel` scopes HTTP/2-only pooled connections to its stable address and TLS configuration. `open_http2_exchange` queues POST headers and returns before it sends DATA or waits for a response.

- It requires an active Io scheduler, HTTPS and ALPN `h2`.
- It never redirects, retries a refused stream, or falls back to HTTP/1.1.
- Keep the channel at the same address until all its exchanges and `close_http2_channel` have completed.
- Its `write_timeout` defaults to zero (unlimited). RPC deadlines belong to the caller, who must wrap each blocking operation.

A server handler uses `accept_http2_exchange(request, headers)` to send initial headers and take responsibility for the response. Complete the exchange before the handler returns; the adapter then suppresses an ordinary second response. Both directions share the existing HTTP/2 framing, flow control and cancellation.

```jai,ignore
channel: Http2_Channel;
channel.base_url = "https://localhost:8443";
channel.tls = config; // already initialized, trusted roots and ALPN h2
exchange, error := open_http2_exchange(*channel, "/example.Echo/Unary", headers);
defer close_exchange(*exchange);
error = exchange_write(*exchange, payload, end_stream = true);
status, initial, head_error := exchange_head(*exchange);
count, read_error := exchange_read(*exchange, buffer); // repeat until count=0
terminal, complete := exchange_trailers(*exchange);
```

Reading and writing:

- `exchange_read` copies into caller memory and returns window credit only as bytes are consumed. It keeps one current transport block plus bytes still in the stream window, with no decoded-message queue.
- Use a sender fiber and a receiver fiber for simultaneous large uploads and downloads. Exactly one reader and one writer may operate concurrently on one scheduler; more are rejected.
- `exchange_finish` ends server output with terminal fields.
- `exchange_cancel` wakes blocked operations.
- Join the sender and receiver fibers before `close_exchange` releases storage.
- Headers and trailers borrow exchange storage until close.
- Zero bytes with no read error means byte EOF. Completion still requires interpreting the terminal protocol status; HTTP status 200 alone is not enough.

Connections and shutdown:

- An exchange keeps its channel admission count from the start of connection setup through `close_exchange`.
- Final response HEADERS record whether that initial block carried END_STREAM. Higher protocols must use that fact before treating it as a trailers-only response.
- A server that completes its response before consuming the request stops the upload with NO_ERROR. The client keeps an already completed response when it receives that reset, as RFC 9113 section 8.1 requires.
- A bounded HTTP/2 channel opens more connections while `max_connections` allows. Once all matching live connections reach the peer's stream limit and the cap is reached, new calls wait for stream capacity before they assign a stream identifier or send request bytes, observing the caller's deadline and cancellation. Closed or draining connections that still hold TLS resources count against the cap.
- When a peer sends GOAWAY, accepted calls keep their owned response state. The client retires the connection once those calls finish, even if the peer leaves TCP open. Retirement joins the existing writer and TLS cleanup path, and the connection counts against admission until that cleanup completes.
- Channel close keeps peer-ended connections until TLS teardown finishes and shields the final join from caller deadlines or cancellation. Keep the TLS configuration alive until close returns.

Header limits apply to each complete initial or trailer block, including HPACK indexed expansion. An oversized block resets only its stream; the decoder still processes the full block so sibling streams keep a synchronized compression table. Server trailer blocks also enforce the configured field-count limit.

## How a connection runs

Files:

| File | Holds |
| --- | --- |
| `h2_frame.jai` | The frame codec, no IO |
| `hpack.jai`, `hpack_huffman.jai` | Header compression. The decoder table is built at compile time with `#run` |
| `h2.jai` | The shared `H2_Conn` and `H2_Stream`, the reader loop, the writer fiber and flow control |
| `h2_server.jai` | `serve_h2` |
| `h2_client.jai` | One pooled `H2_Conn` per origin, and `converse_h2` |
| `h2_exchange.jai` | Duplex exchanges |

Three kinds of fibers share an `H2_Conn`, all on one `Io` scheduler, so there are no locks:

- **Reader** (`h2_read_loop`) takes frames off the link and dispatches them by type (`h2_on_data`, `h2_on_headers` and so on). When a header block completes, it calls the side's hook: `h2_server_headers` or `h2_client_headers`.
- **Writer** (`h2_writer`) is the only fiber that waits on the socket. Everyone else appends frames to `conn.out`; the writer swaps that buffer with `conn.spare` and writes the batch.
- **Request fibers** are a handler per stream on the server and the callers on the client.

Because only the writer blocks on writes, a peer that stops reading cannot stall the reader. Senders wait on `conn.drained` only when more than `H2_QUEUE_LIMIT` (256 KiB) is queued. Queue-limited stream writes wait on stream state as well as queue drain, so a reset wakes the blocked sender without socket progress. Writable state is rechecked after every queue wait.

Frames go into `conn.out` in the order the peer must see them. HPACK depends on that: a header block is encoded when its frame is queued, so both dynamic tables stay in step. Never encode a block early and queue it later.

### Streams and lifetimes

`H2_Stream` and `H2_Conn` are reference counted (`refs`):

- The connection's stream table holds one reference, and whoever is using a stream (a handler, a body reader) adds one.
- `h2_stream_release` and `h2_conn_release` free on the last reference.
- `removed` marks a stream already taken out of the table.

A stream closes once both sides have sent `END_STREAM` or one has reset it (`h2_check_closed`). `h2_mark_dead` wakes every waiter and cancels handler fibers when the connection fails.

Trailer storage follows the stream until ownership moves to the client body source. To change this lifetime, update both `h2_source_release` and `discard_source`; freeing the stream must not invalidate terminal fields.

### Flow control

- **Receiving.** The frame reader discards padding and credits the stream immediately; application data earns credit when `h2_consumed` runs as the user takes body bytes. A stream-level `WINDOW_UPDATE` goes out once half the initial window has been taken. The connection level is returned in `H2_UPDATE_BATCH` (16 KiB) steps.
- **Sending.** `h2_send_data` splits by the peer's frame size and waits on the stream's `changed` condition when either window runs out.
- **Start-up windows.** The server's are set by `h2_window` and `h2_connection_window`. The client's are fixed: `H2_CLIENT_WINDOW` (256 KiB per stream) and `H2_CLIENT_CONNECTION_WINDOW` (1 MiB). The extra connection room is sent as a `WINDOW_UPDATE` right after the first SETTINGS (`h2_conn_start`).

### Errors

The code follows the RFC's two kinds of error:

- A **connection error** returns a non-`NO_ERROR` `H2_Error` from a frame handler. The reader then calls `h2_terminate` (GOAWAY, then close).
- A **stream error** calls `h2_reset_stream` (RST_STREAM) and keeps the connection.

Header blocks larger than `H2_BLOCK_FACTOR` times the header list limit, or spread over more than `H2_MAX_CONTINUATIONS` CONTINUATION frames, are refused before decoding (`ENHANCE_YOUR_CALM`). The frame count is limited because empty CONTINUATION frames add no bytes.

Graceful shutdown (`h2_shutdown`) sends GOAWAY with the last stream the peer opened and sets `draining`, so new streams are refused while open ones finish. The client marks streams the server never processed as `refused` (by REFUSED_STREAM, or above GOAWAY's last stream), and its request loop retries those once.

## Requirements

- `Extensions/Tls` provides the link and ALPN.
- `Io` provides fibers, conditions, deadlines and wait groups.
- The HTTP/1.1 side's `Request_Frame`, `Body` and `Stream` are reused, so handlers cannot tell which protocol carried a request.

## Tests

All tests are in `stdlib/Extensions/Http/tests/`; run each from that directory.

- `h2-frames.jai` and `hpack.jai` test the codecs, including the RFC 7541 examples.
- `h2-server.jai` drives the server from a hand-written peer over TLS, so each frame and error code is checked on the wire.
- `h2-client.jai` runs the client against this library's own server on loopback: one shared connection, flow control both ways, streamed responses, and falling back to HTTP/1.1.
- `h2-client-faults.jai` uses a hand-written server that misbehaves: REFUSED_STREAM, and a GOAWAY in the middle of a batch of requests.
- `h2-exchange.jai` sends a response before upload and then echoes more than a window with simultaneous sender and receiver fibers.
- `h2-trailer-lifecycle.jai` deterministically resets a writer blocked on queue room and checks early body-source release.

None of them run on wasm, because the server and TLS are not built there.

### h2spec

`tools/stdlib/h2spec_conformance.py` builds `tools/stdlib/h2spec/server.jai` (HTTPS with ALPN `h2`) and runs the pinned [h2spec](https://github.com/summerwind/h2spec) 2.6.0 against it in strict mode, on Linux:

```sh
PYTHONPATH=tools python3 tools/stdlib/h2spec_conformance.py
```

h2spec and the server run together in the `tools/bench` sandbox (`bwrap`), which has no network but its own loopback. The binary comes from the release page and is checked against its SHA-256. 145 of the 147 cases pass. The two that do not, `5.3.1` (a stream that depends on itself), test a rule of RFC 7540 that RFC 9113 drops together with the priority scheme: the server reads priority fields and ignores them. The server's handlers read the whole request before they answer, as an application that reads its request does, because many cases open a stream without ending it and then misbehave. `tools/stdlib/h2spec_expected_failures.txt` lists the cases that may fail, with the reason; the run fails for any failing case not listed and any listed case that passes. The `h2spec` job of `.github/workflows/http-conformance.yml` runs it.

## Changing it

- **New frame type or setting.** Add the codec in `h2_frame.jai`, then a case in `h2_dispatch`. Unknown frame types must stay ignored (RFC 9113 section 4.1).
- **Server-only or client-only behaviour.** Put it in `h2_server.jai` or `h2_client.jai`, reached through the role hooks, and keep `h2.jai` free of role checks.
- **Header rules.** `h2_connection_specific` lists the HTTP/1.1 fields that are malformed in HTTP/2. The server's request checks are in `h2_build_request`.
- **Duplex exchange API.** Extend `h2_exchange.jai`. Keep H2 connection and stream types private, hold one reference per exchange and return flow credit on actual consumption. `h2_server.jai` owns the handler-to-exchange handoff.
- Not supported on purpose: cleartext h2c, server push (the server ignores it and the client sends `ENABLE_PUSH=0`) and priorities (parsed, then ignored).
