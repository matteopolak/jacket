# HTTP/2

The HTTP/2 (RFC 9113) and HPACK (RFC 7541) part of `Extensions/Http`, for both server and client. Ordinary requests never call it directly: a TLS connection that picks `h2` through ALPN is handed to it, and `App` handlers and `Client` calls work unchanged, with the switches and limits in [http-server](http-server.md) and [http-client](http-client.md). What's HTTP/2-only is response trailers and duplex exchanges, where both sides send and receive on one stream at once. This program serves an echo and calls it, reading its certificate and key from files:

```jai no_run
#import "Basic";
#import "File";
#import "Extensions/Http";
Io  :: #import "Extensions/Io";
Tls :: #import "Extensions/Tls";

// The server side: send headers, echo what arrives, end with trailers.
echo :: (request: *Request) -> Response {
    exchange, ok := accept_http2_exchange(request, Header_Field.[.{ name = "content-type", value = "text/plain" }]);
    if !ok return status_only(400);
    defer close_exchange(*exchange);

    buffer: [1024] u8;
    while true {
        count, error := exchange_read(*exchange, buffer);
        if error.kind != .NONE || count == 0 break;
        exchange_write(*exchange, array_view(buffer, 0, count));
    }
    exchange_finish(*exchange, Header_Field.[.{ name = "x-checked", value = "yes" }]);
    return status_only(200);
}

call :: (url: string, config: *Tls.Tls_Config) {
    channel: Http2_Channel;
    channel.base_url = url;
    channel.tls = config;
    defer close_http2_channel(*channel);

    exchange, error := open_http2_exchange(*channel, "/echo", .[]);
    assert(error.kind == .NONE);
    defer close_exchange(*exchange);
    exchange_write(*exchange, cast([] u8) "hello", end_stream = true);

    status := exchange_head(*exchange);
    buffer: [1024] u8;
    count, _ := exchange_read(*exchange, buffer);
    print("% %\n", status, string.{ count, buffer.data });
    exchange_read(*exchange, buffer);                 // 0 is the end of the body
    trailers, complete := exchange_trailers(*exchange);
    for trailers  print("%: %\n", it.name, it.value);
    print("%\n", complete);
}

main :: () {
    Io.io_run(() {
        server_tls: Tls.Tls_Config;
        server_tls.certificate_chain_pem = read_entire_file("server.pem");
        server_tls.private_key_pem = read_entire_file("server.key");
        server_tls.alpn = string.["h2"];
        client_tls: Tls.Tls_Config;
        client_tls.roots_pem = read_entire_file("ca.pem");
        client_tls.alpn = string.["h2"];
        assert(Tls.tls_config_init(*server_tls).kind == .NONE);
        assert(Tls.tls_config_init(*client_tls).kind == .NONE);

        app: App;
        defer free(*app);
        app.config.address = "127.0.0.1:0";
        app.config.tls = *server_tls;
        post(*app, "/echo", echo);
        server, failed := start(*app);
        assert(failed.kind == .NONE);
        defer close(*server);

        call(server_url(server), *client_tls);
    });
}
```

```text
200 hello
x-checked: yes
true
```

## Trailers

After reading an HTTP/2 response body to the end, `response_trailers(*response)` gives the terminal fields and whether they're complete, which tells an empty block from a read that failed or hasn't finished; HTTP/1.1 returns false. The response owns the fields until `close`, even after its stream is released, repeated names keeping wire order. Application protocols interpret their own terminal status, since 200 and end of stream don't show an RPC succeeded. Trailers with pseudo headers, connection-specific fields, uppercase names or no END_STREAM are rejected. A streaming producer can call `finish_stream(stream, fields)` after its last `send_chunk` to send a terminal block, which ends its sending so later writes fail; it returns false for HTTP/1.1, invalid names or a stream already ended or reset, and borrows the fields until it returns.

## Duplex exchanges

`open_http2_exchange` queues POST headers and returns before sending DATA or waiting for a response, on a `Http2_Channel` that scopes HTTP/2-only pooled connections to its address and TLS configuration. It needs a running Io scheduler, HTTPS and ALPN `h2`, never redirects, retries a refused stream or falls back to HTTP/1.1, and `write_timeout` is 0 (unlimited) by default, deadlines being yours to wrap around each blocking call. Keep the channel at one address until its exchanges and `close_http2_channel` are done. A server handler calls `accept_http2_exchange(request, headers)` to send initial headers and take over the response, completes it before returning (an ordinary second response is then suppressed) and both directions share the framing, flow control and cancellation.

`exchange_read` copies into your memory and returns window credit only as bytes are consumed, keeping one transport block and what's in the window, with no message queue; `count` 0 without an error is the end of the bytes. One reader and one writer may work at once on a scheduler, so use two fibers for large transfers in both directions, join them before `close_exchange` and don't use headers or trailers, which borrow exchange storage, after it. `exchange_finish` ends a server's output with trailers and `exchange_cancel` wakes blocked calls.

An exchange counts against the channel's admission from connection setup until `close_exchange`. The final response HEADERS record whether they carried END_STREAM, which higher protocols must check before treating a response as trailers-only. A server that answers before reading the whole request stops the upload with NO_ERROR, and the client keeps the completed response (RFC 9113 8.1). A bounded channel opens connections up to `max_connections`, and once all matching live ones are at the peer's stream limit, new calls wait for capacity before assigning a stream or sending, within their deadline; closed or draining ones still holding TLS count against the cap. After GOAWAY, accepted calls keep their state and the client retires the connection when they finish even if the peer leaves TCP open, and channel close keeps peer-ended connections until TLS teardown finishes, so keep the TLS configuration alive until it returns. Header limits apply to each complete initial or trailer block including HPACK expansion, and an oversized one resets only its stream while the decoder still processes it so other streams' compression tables stay in step; server trailer blocks also obey the field count.

## How a connection runs

| File | Holds |
| --- | --- |
| `h2_frame.jai` | the frame codec, no IO |
| `hpack.jai`, `hpack_huffman.jai` | header compression, the decoder table built with `#run` |
| `h2.jai` | `H2_Conn` and `H2_Stream`, the reader loop, writer fiber and flow control |
| `h2_server.jai` | `serve_h2` |
| `h2_client.jai` | one pooled `H2_Conn` per origin, and `converse_h2` |
| `h2_exchange.jai` | duplex exchanges |

A connection's fibers run on one Io scheduler, so there are no locks: the reader (`h2_read_loop`) dispatches frames by type and calls `h2_server_headers` or `h2_client_headers` when a header block completes; the writer (`h2_writer`), the only one waiting on the socket, swaps `conn.out` with `conn.spare` and writes the batch; and request fibers are handlers on the server and callers on the client. Since only the writer blocks, a peer that stops reading can't stall the reader, and senders wait on `conn.drained` only past `H2_QUEUE_LIMIT` (256 KiB), waiting on stream state too so a reset wakes them without socket progress. Frames enter `conn.out` in the order the peer must see them because HPACK depends on it: a header block is encoded when queued, never earlier.

`H2_Stream` and `H2_Conn` are reference counted: the stream table holds one, each user (handler, body reader) another, `h2_stream_release` and `h2_conn_release` free on the last, and `removed` marks a stream taken from the table. A stream closes when both sides sent END_STREAM or one reset it (`h2_check_closed`), and `h2_mark_dead` wakes every waiter and cancels handlers when a connection fails. Trailer storage follows the stream until the client's body source owns it, so changing that lifetime means updating both `h2_source_release` and `discard_source`.

On receiving, padding is discarded and credited at once, data credit is earned when `h2_consumed` runs as you take body bytes, a stream `WINDOW_UPDATE` goes out after half the initial window and the connection's in `H2_UPDATE_BATCH` (16 KiB) steps. Bytes nobody has taken fill the connection's window for all of its streams, until they are taken or their stream ends. On sending, `h2_send_data` splits by the peer's frame size and waits on the stream's `changed` condition when either window runs out. The server's starting windows are `h2_window` and `h2_connection_window`; the client's are `H2_CLIENT_WINDOW` (256 KiB a stream) and `H2_CLIENT_CONNECTION_WINDOW` (1 MiB), the extra connection room sent right after the first SETTINGS (`h2_conn_start`).

A connection error returns a non-`NO_ERROR` `H2_Error` from a frame handler, and the reader calls `h2_terminate` (GOAWAY, close); a stream error calls `h2_reset_stream` and keeps the connection. Header blocks larger than `H2_BLOCK_FACTOR` times the list limit, or over `H2_MAX_CONTINUATIONS` CONTINUATION frames (empty ones add no bytes), are refused before decoding with `ENHANCE_YOUR_CALM`. Graceful shutdown (`h2_shutdown`) sends GOAWAY with the last stream the peer opened and sets `draining`, refusing new ones while open ones finish, and the client marks unprocessed streams `refused` and its request loop retries them once.

The module needs `Extensions/Tls` for the link and ALPN and `Io` for fibers, and reuses HTTP/1.1's `Request_Frame`, `Body` and `Stream`, so a handler can't tell which protocol carried a request.
