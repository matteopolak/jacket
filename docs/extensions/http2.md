# HTTP/2

`Extensions/Http` speaks HTTP/2 (RFC 9113) on both the server and the client, and most programs never have to think about it: when a TLS connection picks `h2`, `App` handlers and `Client` calls work as they do over HTTP/1.1. Read this page if you need what only HTTP/2 offers here, which is response trailers and duplex exchanges, where both sides send and receive on one stream at once.

HTTP/2 needs TLS with ALPN `h2`. On the server, set `app.config.tls` and list `h2` in its `alpn` ([server settings](http-server.md#https-and-http2)); the client offers it by default ([client settings](http-client.md#https-and-http2)). Cleartext h2c and server push aren't supported. This program serves an echo and calls it, reading its certificate and key from files:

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

A server handler that streams a response can end it with `finish_stream(stream, fields)` after the last `send_chunk`. On the client, read the body to the end and then call `response_trailers(*response)`, which returns the fields and whether they're complete, so you can tell an empty block from a read that failed. Both return false over HTTP/1.1. The response owns the fields until `close`, and `finish_stream` borrows yours until it returns. A 200 and the end of the stream don't show that an RPC succeeded, so a protocol with its own status in the trailers has to check it.

## Duplex exchanges

On the client, make an `Http2_Channel` with a `base_url` and TLS configuration, and call `open_http2_exchange(*channel, path, headers)`. It sends the headers of a POST and returns without waiting for a response, and you then call `exchange_write`, `exchange_head`, `exchange_read` and `exchange_trailers` in whatever order the protocol needs. On the server, a handler calls `accept_http2_exchange(request, headers)` to take over the response, uses the same procedures, and ends with `exchange_finish` and its trailers before returning.

- `exchange_read` returning 0 without an error is the end of the bytes.
- One fiber may read while another writes. For large transfers in both directions use two, and join them before `close_exchange`.
- Headers and trailers live in the exchange, so don't use them after `close_exchange`.
- `exchange_cancel` wakes blocked calls.
- Exchanges need a running Io scheduler. They never follow redirects, retry or fall back to HTTP/1.1.
- Nothing times out by default (`write_timeout` is 0), so wrap blocking calls in `Io.with_deadline`.
- A server may answer before it has read the whole request; the client stops uploading and keeps the response.

Keep the channel at one address, and its TLS configuration alive, until `close_http2_channel` returns. A channel opens up to `max_connections` connections, and when all of them are at the server's stream limit, new calls wait for room within their deadline.

## Limits

The server's limits are the `h2_max_streams`, `h2_window` and `h2_connection_window` fields of [`Server_Config`](http-server.md#https-and-http2). The client receives with 256 KiB windows for a stream and 1 MiB for a connection. Bytes you haven't read count against the connection's window, so a stream left unread can stall the others. A header block over the size limit resets only its own stream.
