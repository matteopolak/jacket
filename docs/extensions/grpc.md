# gRPC

`Extensions/Grpc` runs gRPC clients and servers over TLS HTTP/2: unary and server, client and bidirectional streaming methods share one call lifecycle, with length-prefixed messages (identity or bounded gzip), metadata, canonical status and owned [Protobuf](protobuf.md) message helpers. `Extensions/Protobuf/Schema` generates typed adapters with `GRPC = true`.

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

A server registers its methods on an [Http server](http-server.md) `App`, and a client keeps a `Grpc.Channel` at one address inside an `Io.io_run` scheduler. The TLS configuration needs trusted roots and ALPN `h2`, and it and the channel have to outlive every call and `close_channel`. There's no HTTP/1.1 fallback, plaintext transport, redirect, automatic retry, or replay after REFUSED_STREAM or GOAWAY.

## Calls

Without a generated adapter, or for streaming, you drive the call yourself:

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

Check each status. `receive` returns MESSAGE, END or ERROR, and a valid message can arrive before a non-OK end: only `finish`, which discards unread messages, gives the RPC's status, and a decoded message, an HTTP 200 or an end of stream don't show success. A status owns its message, rich details and trailing metadata, and `finish` again gives an independent copy. `close` releases an unfinished call and does nothing on a cleared handle.

`send` borrows its value until it returns and `receive` decodes into owned memory, so release a MESSAGE with `Proto.free_protobuf`. `send_bytes` and `receive_bytes` let you use your own codec, received arrays being freed with `free(data)`. Framing takes any HTTP/2 fragmentation and coalescing, rejects oversized lengths before allocating and never collects a whole stream. One sender and one receiver may work at once on a scheduler, so use two fibers for large sends and receives in both directions and join them before closing (sending forever without reading can deadlock against a peer doing the same). More readers or writers are rejected and threads can't share a call.

When the peer answers before taking the whole upload, a blocked send returns FAILED_PRECONDITION and closes only the send direction, so go on to `finish` for the real status. A reader and a sender see the end in either order, and the generated `<Method>_call` helpers do the same, keeping a successful early response's payload, a remote error's code, message and trailing metadata, and a local failure's recorded result.

## Compression and initial metadata

`Call_Options.compression = .GZIP` compresses outgoing messages. Clients advertise `identity,gzip`, a server set to gzip falls back to identity for a peer that doesn't, `Send_Options.{ compress = false }` sends one message uncompressed (generated context send methods take the same option) and `received_compressed` reports the last message's wire flag. The encoded and decompressed bounds apply separately, and gzip is decoded as a whole payload: every concatenated member and checksum must validate, trailing garbage is rejected and the decompressed limit stops expansion past the message bound, with bounded temporary buffers and never a whole stream.

A handler may call `set_initial_metadata(call, entries)` before its first send to replace the response metadata, having seen the request; generated server contexts offer it too. Entries are copied, the first send or the handler's return commits the initial HEADERS, invalid metadata leaves the earlier block and a later call returns FAILED_PRECONDITION without cancelling.

## Generated services

Each service in the schema gets method descriptors, `<Method>_Client`, `<Method>_Server` and `<Method>_open`, a `Handlers` record and `register`, unary methods `<Method>_call` too. Client contexts send, receive, half-close, finish, cancel, close and give the context; server contexts receive, send and read metadata, cancellation and the deadline. Wire paths keep the original package, service and method names however the Jai identifiers are escaped, and all wrappers share one message graph and runtime.

Registration goes through Http's router and middleware. Each route borrows its handlers record and state, so keep them alive through registration and every running handler; services have independent state; routes can't be unregistered or replaced while serving, duplicates record startup errors and a missing handler answers UNIMPLEMENTED. `Handlers.options` sets the server's message, metadata and deadline limits, its metadata being the initial response metadata. Status fields a handler returns borrow your storage until `serve_call` returns, so use literals, persistent state or the request fiber's temporary allocator.

## Deadlines and cancellation

`Call_Options.deadline_ms` is an absolute monotonic deadline in milliseconds, 0 for none, covering connect and admission, writes, reads and the end, and not restarting between messages. The remainder goes out as `grpc-timeout`, servers parsing all six units and rounding sub-millisecond budgets up, and an incoming one also scopes a handler's waits on conditions, channels and wait groups. Pass `call_deadline(parent)` to child calls. `initial_metadata` borrows call-owned metadata until close, on a client once the initial headers arrive.

`cancel` records CANCELLED and wakes blocked transport work, expiry records DEADLINE_EXCEEDED, the first terminal result seen locally wins (so client and server needn't agree) and a peer reset cancels the request fiber. Nothing preempts your code, so CPU work must yield and poll `cancelled`. Shielded cleanup may outlast the shutdown grace: server close joins it before releasing handler or TLS state, and client channel close shields its last TLS join from the caller's cancellation and deadlines.

A call deadline doesn't override the shared transport's write timeout: the channel's `transport.write_timeout` is 0 by default, Http's server writer times out after 30 seconds (set `app.config.write_timeout = 0` before starting for long stalls), and HTTP/2 calls don't inherit the request-body or idle timeouts.

## Metadata, status and limits

Metadata is an ordered list keeping repeats. Application names are lowercase letters, digits and `_-.`, `grpc-*` being reserved. `-bin` values are raw bytes, written as unpadded Base64 and read padded, unpadded or comma-joined. Status messages use UTF-8 percent encoding, and `status_details` keeps `google.rpc.Status` bytes and checks an embedded code against the status. The HTTP status mapping applies only when `grpc-status` is missing, while reset and GOAWAY details keep the HTTP/2 code and the peer's `not_processed` claim, which doesn't authorize a replay.

| Setting | Default | Effect |
| --- | --- | --- |
| `Call_Options.max_message` | 4 MiB | Per uncompressed Protobuf message |
| `Call_Options.max_wire_message` | 4 MiB | Per encoded envelope payload, checked before allocation |
| `Call_Options.compression` | IDENTITY | Outgoing algorithm; GZIP permits per-message identity overrides |
| `Call_Options.max_metadata` | 64 KiB | Each initial or terminal metadata block |
| `Channel.max_active_calls` | 128 | Admission fails RESOURCE_EXHAUSTED at the limit |
| `channel.transport.max_connections` | 8 | Bounded connection scope; must be positive |
| `channel.transport.write_timeout` | 0 | Physical write budget, milliseconds |
| `app.config.h2_window`, `h2_connection_window`, `h2_max_streams` | Http defaults | Inbound flow control and active server streams |

Connection admission counts connects in progress, and peer-ended connections until their writer and TLS teardown finish, a second call to a connecting origin sharing its attempt and another resource scope being rejected at the channel's limit. A call holds one partial message and a fixed input buffer, decoded messages move to you with no background queue, typed sending holds the encoded message and envelope for a moment, and HTTP/2 backpressure counts queued and writer-owned bytes, one frame or header block possibly crossing the threshold. What your application holds is outside these limits.

Only identity and gzip compression are accepted, and reflection, health services, interceptors, automatic credentials, balancing, retries and hedging, transcoding and gRPC-Web are outside this API. The transport uses Io and Tls (IOCP sockets and the certificate store on Windows) and rejects wasm, where the framing, status and metadata codecs still work, and message-only Protobuf generation doesn't depend on Http or Tls with `GRPC` false. Windows runtime support is established by the Windows job that runs the Io, Tls, HTTP/2 and RPC tests and peers; source and cross-target type checks don't establish it.
