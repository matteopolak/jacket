# gRPC

`Extensions/Grpc` provides TLS HTTP/2 client and server RPCs, identity and bounded gzip message framing, metadata, canonical status and owned Protobuf message helpers.

Unary, server-streaming, client-streaming and bidirectional methods all use one call lifecycle. `Extensions/Protobuf/Schema` can generate typed adapters with `GRPC = true`.

## Calls and completion

Keep a channel at a stable address inside an active `Io.io_run` scheduler. Initialize its TLS configuration with trusted roots and ALPN `h2`, and configure `channel.transport.base_url` and `channel.transport.tls`. The configuration and channel must outlive all calls and `close_channel`.

There is no HTTP/1.1 fallback, plaintext transport, redirect, automatic retry, or replay after REFUSED_STREAM or GOAWAY.

```jai,ignore
method := Grpc.Method.{ path = "/example.Echo/Unary" };
call, opened := Grpc.open_call(*channel, method);
defer Grpc.close(*call);
sent := Grpc.send(*call, request);
half := Grpc.close_send(*call);
response, kind := Grpc.receive(*call, Api.Response);
defer Proto.free(*response);
status := Grpc.finish(*call);
defer Grpc.free_status(*status);
```

Check each returned status.

- `receive` distinguishes MESSAGE, END and ERROR. A valid message can come before a non-OK final result.
- `finish` gives the authoritative RPC status and discards unread messages individually. A decoded message, an HTTP 200 and a byte EOF are not enough to know the call succeeded.
- A returned status owns its message, rich status details and trailing metadata. A repeated `finish` returns independent owned results.
- `close` releases an unfinished call. It is idempotent on its cleared handle.

### Sending and receiving

- `send` borrows its value until it returns.
- `receive` uses owned Protobuf decode. Release a MESSAGE with `Proto.free`.
- `send_bytes` and `receive_bytes` support a caller's own message codec. Received byte arrays are owned and freed with `free(data)`.
- Framing accepts arbitrary HTTP/2 fragmentation and coalescing, rejects oversized lengths before allocating payload storage, and never collects a whole stream.

Exactly one sender and one receiver may operate concurrently on a scheduler.

- Use separate fibers for simultaneous large sends and receives, and join them before closing the call.
- Multiple concurrent readers or writers are rejected.
- An application that sends indefinitely without reading can deadlock against a peer doing the same.
- Cross-thread use is unsupported.

### When the server answers early

When the peer completes a response before accepting the whole upload, a blocked send returns FAILED_PRECONDITION and marks only the send direction closed. Continue to `finish` for the authoritative response status. The stopped upload does not replace it with a connection failure. This also lets a reader and a sender observe terminal progress in either scheduler order.

Generated unary `<Method>_call` helpers keep the same receive and finish path after a send-direction stop. Early successful responses keep their actual payload. Remote errors keep their code, message and trailing metadata. A true local terminal failure returns the same recorded result without waiting for another response.

## Compression and initial response metadata

Set `Call_Options.compression = .GZIP` for outgoing compressed messages.

- Clients advertise `identity,gzip`.
- A server configured for gzip falls back to identity when its peer does not advertise gzip.
- `Send_Options.{compress = false}` on `send` or `send_bytes` sends an uncompressed envelope on the same call. Generated context send methods expose the same option.
- `received_compressed` reports the wire flag of the last received MESSAGE.

The encoded and decompressed bounds apply separately. Gzip is decoded as a complete payload:

- All concatenated members and checksums must validate.
- Trailing garbage is rejected.
- The aggregate decompressed limit prevents expansion beyond the configured message bound.

Compression temporarily owns bounded encoded and decoded buffers. It does not collect a stream.

A server handler can call `set_initial_metadata(call, entries)` before its first send to replace the application response metadata. Generated server contexts expose the same operation. This lets a handler choose metadata from its request while keeping one sender and an independent receiver.

- Entries are copied, so their source can be released immediately.
- The first send or handler completion commits the initial HEADERS.
- Invalid metadata leaves the previous block intact.
- Attempts after commitment return FAILED_PRECONDITION without cancelling the call.

## Generated services

```jai,ignore
Api :: #import "Extensions/Protobuf/Schema"(
    GRPC = true, PATH = #run Proto.beside("echo.proto"));
response, status := Api.example.Echo.Unary_call(*channel, request);
```

Each service exposes method descriptors, `<Method>_Client`, `<Method>_Server`, `<Method>_open`, a `Handlers` record and `register`. Unary methods also expose `<Method>_call`.

- Client contexts provide typed send and receive, half-close, finish, cancel, close and context access.
- Server contexts provide typed receive and send, metadata, cancellation and deadline access.
- Wire paths keep the original package, service and method names, independent of escaped Jai identifiers.
- All wrappers share the schema's message graph and the common runtime.

```jai,ignore
echo :: (call: *Api.example.Echo.Unary_Server, state: *void) -> Grpc.Status {
    request, kind := Api.example.Echo.Unary_Server.receive(call);
    if kind != .MESSAGE return .{ code = .INVALID_ARGUMENT };
    defer Proto.free(*request);
    return Api.example.Echo.Unary_Server.send(call, request);
}
handlers := Api.example.Echo.Handlers.{ state = *state, Unary = echo };
Api.example.Echo.register(*app, *handlers);
```

Registering routes:

- Each route borrows its handlers record and state. Keep both alive through registration and every in-flight handler.
- Different services keep independent route state. Registration uses Http's router and middleware.
- Routes cannot be unregistered or replaced while serving.
- Duplicate registrations record startup errors.
- A missing typed handler responds UNIMPLEMENTED.
- `Handlers.options` configures server message, metadata and deadline limits. Its metadata supplies the initial response metadata.
- Status fields that a handler returns borrow application storage through `serve_call`'s return. Use literals, persistent state or the request fiber's temporary allocator.

## Deadlines and cancellation

`Call_Options.deadline_ms` is an absolute monotonic deadline in milliseconds. Zero means no RPC deadline. The deadline covers connect and admission, writes, reads and final completion, and does not restart between messages.

- The remaining budget becomes `grpc-timeout`. Servers parse all six units and round sub-millisecond budgets up.
- Pass `call_deadline(parent)` explicitly to child call options.
- `initial_metadata` borrows call-owned metadata until close. Client metadata becomes available after the initial response headers arrive.
- An incoming `grpc-timeout` also scopes handler synchronization waits, including conditions, channels and wait groups.

`cancel` records CANCELLED and wakes blocked transport operations. Local expiry records DEADLINE_EXCEEDED. The first locally observed terminal result wins. Client and server observations need not agree during races. A peer reset cancels the request fiber.

CPU work must yield and poll `cancelled`, because the runtime does not preempt application code.

Shielded cooperative cleanup may outlive the shutdown grace. Server close joins it before releasing handler or TLS state. Client channel close likewise shields its final TLS join from caller cancellation and deadlines.

### Transport timeouts

Transport timeouts are separate from RPC deadlines. A call deadline does not override the shared transport's physical write timeout.

- The client channel's `transport.write_timeout` defaults to zero.
- Http's default physical writer timeout on a server is 30 seconds. For a server that supports unlimited or long-stalled writes, set `app.config.write_timeout = 0` before starting.
- Active HTTP/2 calls do not inherit the ordinary request-body or idle timeout.
- Choose a finite physical write timeout deliberately when deployment policy requires one.

## Metadata, status and limits

Metadata is an ordered list that keeps repeated values.

- Application names are lowercase letters and digits plus `_-.`. `grpc-*` names are reserved.
- Values of `-bin` entries are raw bytes. The wire encoding is unpadded Base64, and decoding accepts padded, unpadded and comma-joined binary values.
- Status messages use UTF-8 byte percent encoding.
- `status_details` preserves `google.rpc.Status` bytes and validates an embedded code against the explicit status.
- The HTTP status mapping is used only when the final `grpc-status` is missing.
- Reset and GOAWAY details keep the HTTP/2 code and the peer's explicit `not_processed` claim, without authorizing replay.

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

Connection admission counts in-progress connections, and peer-ended connections until their writer and TLS teardown finishes. A second call to the same connecting origin waits for that attempt and shares it. Another resource scope is rejected at the configured channel connection limit.

Memory per call:

- One partial message and a fixed input buffer belong to each call.
- Decoded messages transfer to the application. There is no background decoded-message queue.
- Typed sending temporarily owns the encoded message and its envelope.
- HTTP/2 backpressure counts queued and writer-owned bytes. One frame or header block can cross the queue threshold.
- Messages and metadata that the application holds are outside these limits.

## What is not supported

- Compression other than identity and gzip, which use the Protobuf codec, is rejected.
- Reflection, health services, interceptors, automatic credentials, balancing, retries and hedging, transcoding and gRPC-Web are outside this API.
- Generated transport rejects WebAssembly use explicitly.
- The portable framing, status and metadata codecs work without the native call API. Message-only Protobuf generation stays independent of Http and Tls when `GRPC` is false.

Native RPC transport uses the existing Io and Tls backends, including Windows IOCP sockets and Windows certificate trust. The Windows acceptance job must run the targeted Io and Tls, HTTP/2 and RPC tests and the independent peers. Source availability or cross-target type-checks alone do not establish runtime support.

## Changing it

- Keep envelope logic in `wire.jai`, metadata and status rules in their codec files, call ownership and deadlines in `call.jai`, and routing in `server.jai`.
- Http owns the opaque exchange and stream engine. gRPC must not reach into private H2 types.
- Extend schema syntax, resolution and emission together, and preserve original wire names and one shared message graph.
- Generated code must delegate transport semantics to the runtime rather than copy framing or cancellation logic.
- Run the module tests through `jacket test` and the [independent peer matrix](../tools/grpc-interop.md). See the [interop and comparison guide](../tools/grpc-interop.md) for pinned peers and the benchmark method.
- Framing and metadata fuzz properties live in `tools/fuzz/properties/Grpc.jai`.
- Jacket discovers the module automatically. It is also listed in `tests/compiler/optimized-modules.txt` for the optimized sanitizer sweep.
- Dependencies are Basic, String, Base64, Deflate, Protobuf and the Http codecs. Native transport also uses Http, Tls, Io and the pinned MbedTLS native archive, plus platform trust libraries where needed. Independent grpcio and protoc packages are test dependencies only.
