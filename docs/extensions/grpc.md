# gRPC

`Extensions/Grpc` runs gRPC clients and servers over HTTP/2 with TLS, with all four method shapes: unary, server streaming, client streaming and bidirectional. Messages are [Protobuf](protobuf.md), and importing a schema with `GRPC = true` generates typed clients and handlers. Calls need Linux, macOS or Windows; there's no wasm transport.

## Getting started

A server registers its methods on an [Http server](http-server.md) `App`. A client keeps a `Grpc.Channel` and makes calls inside `Io.io_run`. Both need a TLS configuration with `h2` in its ALPN list.

```jai no_run
#import "Basic";
Io    :: #import "Extensions/Io";
Tls   :: #import "Extensions/Tls";
Http  :: #import "Extensions/Http";
Grpc  :: #import "Extensions/Grpc";
Proto :: #import "Extensions/Protobuf";
Api   :: #import "Extensions/Protobuf/Schema"(GRPC = true, TEXT = "syntax='proto3'; package example; message Payload { bytes data = 1; } service Echo { rpc Unary(Payload) returns (Payload); }");

echo :: (call: *Api.example.Echo.Unary_Server, state: *void) -> Grpc.Status {
    request, kind := Api.example.Echo.Unary_Server.receive(call);
    if kind != .MESSAGE return .{ code = .INVALID_ARGUMENT };
    defer Proto.free_protobuf(*request);
    return Api.example.Echo.Unary_Server.send(call, request);
}

// Registers the handler; `app.config.tls` needs a certificate and `h2` in its ALPN list before serving.
serve_echo :: (app: *Http.App) {
    handlers: Api.example.Echo.Handlers;
    handlers.Unary = echo;
    Api.example.Echo.register(app, *handlers);
}

call_echo :: (roots_pem: string) {
    config: Tls.Tls_Config;
    config.roots_pem = roots_pem;
    config.alpn = string.["h2"];
    assert(Tls.tls_config_init(*config).kind == .NONE);
    defer Tls.tls_config_free(*config);

    channel: Grpc.Channel;
    channel.transport.base_url = "https://localhost:50051";
    channel.transport.tls = *config;
    defer Grpc.close_channel(*channel);

    response, status := Api.example.Echo.Unary_call(*channel, Api.example.Payload.{ data = u8.[1, 2, 3] });
    defer Proto.free_protobuf(*response);
    defer Grpc.free_status(*status);
    print("% %\n", status.code, response.data);
}

main :: () {
    Io.io_run(() {
        call_echo("");
    });
}
```

Keep the channel at one address, and it and the TLS configuration alive, until `close_channel` returns.

## Generated services

For each service in the schema you get, per method, a descriptor, a `<Method>_Client` and `<Method>_Server` context and `<Method>_open`, plus a `Handlers` struct and `register`. Unary methods also get `<Method>_call`, which does the whole exchange. A missing handler answers UNIMPLEMENTED.

The server borrows the `Handlers` struct and your state, so keep them alive while it runs. `Handlers.options` sets the server's limits and deadlines. Routes can't be unregistered while serving. The strings in a status your handler returns are borrowed until the response is written, so use literals, long-lived state or temporary storage.

## Streaming calls

Without a generated context, or for streaming, drive the call yourself:

```jai fragment
method := Grpc.Method.{ path = "/example.Echo/Unary" };
call, opened := Grpc.open_call(*channel, method);
defer Grpc.close(*call);
sent := Grpc.send(*call, request);
half := Grpc.close_send(*call);
response, kind := Grpc.receive(*call, Api.example.Payload);
defer Proto.free_protobuf(*response);
status := Grpc.finish(*call);
defer Grpc.free_status(*status);
```

`receive` returns `.MESSAGE`, `.END` or `.ERROR`. A good message can be followed by a failing status, and only `finish` tells you how the RPC went, so always call it. It discards unread messages and returns a status that owns its message, details and trailing metadata; free it with `free_status`. `close` releases the call, finished or not.

`send` borrows its value until it returns. A received message is yours, to release with `Proto.free_protobuf`. To use a codec of your own, call `send_bytes` and `receive_bytes`, and `free` what you receive.

One fiber may send while another receives. For large streams in both directions use both and join them before `close`, since a side that only sends can deadlock against a peer doing the same. Threads can't share a call. If the server answers before it has read everything, a blocked `send` returns FAILED_PRECONDITION, and `finish` gives the real status.

## Deadlines and cancellation

`Call_Options.deadline_ms` is an absolute monotonic time in milliseconds, 0 for none, that covers the whole call, connecting included. It's sent to the server, where it also limits the handler's waits. Pass `call_deadline(parent)` to calls made on behalf of another.

`cancel` ends a call with CANCELLED and wakes whatever is blocked on it, and an expired deadline ends it with DEADLINE_EXCEEDED. Nothing interrupts code that doesn't wait, so long computations in a handler should check `cancelled`.

A server gives up on a client that doesn't read after 30 seconds, whatever the deadline; set `app.config.write_timeout = 0` before starting if long stalls are normal.

## Metadata and compression

Metadata is an ordered list that keeps repeats. Names are lowercase letters, digits and `_-.`, and `grpc-` is reserved. Values of names ending `-bin` are raw bytes. A handler can call `set_initial_metadata` before its first send, and `initial_metadata` reads what arrived.

`Call_Options.compression = .GZIP` compresses outgoing messages, and `Send_Options.{ compress = false }` skips it for one. A server set to gzip falls back to identity for a client that doesn't accept it.

## Limits

| Setting | Default |
| --- | --- |
| `Call_Options.max_message`, a decompressed message | 4 MiB |
| `Call_Options.max_wire_message`, as encoded | 4 MiB |
| `Call_Options.max_metadata` | 64 KiB |
| `Channel.max_active_calls`, over which calls fail RESOURCE_EXHAUSTED | 128 |
| `channel.transport.max_connections` | 8 |
| `channel.transport.write_timeout` | none |

Server flow control and stream limits are the [HTTP/2 settings](http2.md#limits) of the app.

## Not supported

There's no plaintext or HTTP/1.1 transport, redirect or automatic retry, and no compression other than gzip. Reflection, health checks, interceptors, automatic credentials, load balancing, hedging, transcoding and gRPC-Web aren't provided. The framing, status and metadata codecs work on wasm, but calls don't.
