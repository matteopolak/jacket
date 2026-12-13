# Http server and test client

A routing HTTP/1.1 server on fibers. Handlers are plain functions that declare what they need as parameter types; the module checks them against the route at compile time and generates the request-reading code. It sits on the [codec](http-codec.md) and [Io](io-engine.md), with the [client](http-client.md) as the other half. It is not available on wasm. Shared rules are in the [README](README.md#conventions-of-io-tls-http-and-json), and runnable examples are in `examples/http/`.

## Compared with other servers

| | Http | [hyperserve](https://github.com/rluba/hyperserve) | [jai-simplehttp](https://github.com/smari/jai-simplehttp) | [Jai-HTTP-Server](https://github.com/farzher/Jai-HTTP-Server) |
| --- | --- | --- | --- | --- |
| Builds on macOS | yes | yes | yes | no (epoll and Windows backends only) |
| Typed handler parameters | path, query, JSON, form | typed `path` and `query` members | no | no |
| Path parameters | yes | yes | no; read from the path by hand | yes |
| Middleware | yes | authentication hooks only | yes | no |
| Streaming and chunked request bodies | yes | no | no | no |
| Body size limit | per route | no | fixed 64 MiB | no |
| Streaming and file responses | yes | no | no | no |
| Slow-client timeouts | header, body, idle | fixed 30 s | no | no |
| HTTPS | yes ([Tls](tls.md)) | no | no | OpenSSL module |
| WebSockets | yes ([WebSocket](websocket.md)) | no | no | yes |
| Test client without a socket | yes | no | no | no |
| Errors as values | yes | no | `HTTPServerError` | no |
| Threads | schedulers | a thread per request | single-threaded | epoll threads |

<!-- bench-results:http -->
| Server | Connections | Requests/s | p50 | p99 | p99.9 | Connect errors | Request errors | Timeouts |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| jacket | 1 | 50,069 | 18 us | 40 us | 69 us | 0 | 0 | 0 |
| jacket | 64 | 125,565 | 490 us | 803 us | 1.08 ms | 0 | 0 | 0 |
| jacket | 1024 | 83,206 | 12.2 ms | 16 ms | 17.3 ms | 0 | 0 | 0 |
| hyperserve | 1 | 32,190 | 28 us | 59 us | 90 us | 0 | 0 | 0 |
| hyperserve | 64 | 77,161 | 825 us | 1.18 ms | 1.53 ms | 0 | 0 | 0 |
| hyperserve | 1024 | 69,527 | 14.6 ms | 19.9 ms | 41.6 ms | 261 | 1471 | 0 |
| simplehttp | 1 | 15,454 | 59 us | 98 us | 136 us | 0 | 0 | 0 |
| simplehttp | 64 | 10,886 | 1.81 ms | 2.3 ms | 74.8 ms | 9316 | 4865 | 0 |
| simplehttp | 1024 | 25,372 | 34 ms | 133 ms | 301 ms | 8 | 13574 | 0 |

| Server | Resident at rest | With 1024 idle connections | Per connection |
| --- | --- | --- | --- |
| jacket | 6.4 MiB | 28.7 MiB | 22.3 KiB |
| hyperserve | 6.2 MiB | 28.6 MiB | 22.4 KiB |
| simplehttp | 2.0 MiB | 68.8 MiB | 66.9 KiB |

simplehttp died under 64 connections in 3 run(s): signal 13.

simplehttp died under 1024 connections in 1 run(s): signal 13.

hyperserve at 1024 connections, first failed connect: CONNECTION_RESET

hyperserve at 1024 connections, first failed request: read of the head after 0 bytes: CONNECTION_RESET

simplehttp at 64 connections, first failed connect: CONNECTION_RESET

simplehttp at 64 connections, first failed request: read of the head after 0 bytes: CONNECTION_RESET

simplehttp at 1024 connections, first failed connect: CONNECTION_RESET

simplehttp at 1024 connections, first failed request: write: BROKEN_PIPE

Median of 3 runs of 5 s over loopback, 4 server threads, 2 load threads. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `http_compare.py --servers jacket,hyperserve,simplehttp --connections 1,64,1024`.
<!-- /bench-results:http -->

`benchmarks/compare/http` serves the same JSON API (`GET /items/{id}` over 1,000 items) from each server and drives it with 1, 64 and 1,024 keep-alive loopback connections, in the bench sandbox. The second table is the server's resident memory at rest and with 1,024 idle connections. Compare ratios on one machine, not absolute numbers. See [library comparisons](../tools/library-comparisons.md).

## A first server

```jai
#import "Extensions/Http";

User :: struct { id: int; name: string; }
New_User :: struct { name: string; }

get_user :: (id: Path("id", int), store: *State(Store)) -> User, Http_Error {
    for store.users if it.id == id.value return it, .{};
    return .{}, not_found("No user with id %", id.value);
}

create_user :: (body: Json(New_User), store: *State(Store)) -> Response {
    user := User.{ store.users.count + 1, copy_string(body.temporary.name) };
    array_add(*store.users, user);
    return created(user, tprint("/users/%", user.id));     // 201 with a Location header
}

main :: () {
    store: Store;
    app: App;
    app.state = *store;
    get(*app, "/users/{id}", get_user);
    post(*app, "/users", create_user);

    error := serve(*app);       // :8080, one scheduler per core, Ctrl-C drains and exits
    if error.kind != .NONE { print("%\n", error_text(error)); exit(1); }
}
```

## Routes

Register a route with `get`, `post`, `put`, `patch`, `delete`, `head` or `options`, called as `(app or group, template, handler, max_body = 0)`.

- The template is parsed at compile time. `/users/{id}` has a parameter, and `/files/{path...}` takes the rest of the path and must be last.
- Route mistakes are reported on the `get(...)` call, in route terms.
- Two routes that match the same requests make `serve` return `.INVALID_ROUTES`.
- Routing uses a segment trie. A static segment beats `{param}`, which beats `{rest...}`, with backtracking.
- A path with the wrong method gets 405 with `Allow`. `HEAD` runs `GET`. `OPTIONS` answers 204.
- `use(*app, mw)` adds middleware `(request, next) -> Response`.
- `group(*app, "/admin", mw)` adds a prefix and middleware. Groups nest.

## Handler parameters

Handler parameters are extractors:

| Extractor | Gives you |
| --- | --- |
| `Path("id", T)`, `Rest("path")`, `Header("n", T)`, `Header_Optional` | One scalar in `value` |
| `Params(T)`, `Query(T)`, `Form(T)`, `Json(T)` | A decoded struct in `temporary` |
| `*Body` | A streaming body |
| `*Request` | Method, target, path, query, headers and peer |
| `*State(T)` | `app.state` |

Failures become 400, 413, 415 or 422 problem responses.

## Return values

| A handler returns | Response |
| --- | --- |
| Nothing | 204 |
| A struct, array or number | JSON |
| `string` | text/plain |
| `[] u8` | octet-stream |
| `Response` | As is |

- A second `Http_Error` return replaces the first when `kind != .NONE`.
- Builders: `json`, `created`, `text`, `html`, `bytes_response`, `redirect`, `status_only`, `with_header`, `file_response` and `stream_response`.
- A POST that returns a value is a 200. Say `created(value)` for 201.

## Errors

`bad_request`, `not_found`, `http_error(status, detail)`, extractor failures, and the server's own 404, 405, 408, 413, 414 and 431 are RFC 9457 `application/problem+json`. `app.on_error` replaces the format.

## Serving

- **Connections.** There is one fiber per connection, and handlers run in order. Temporary storage resets after each response. A crashing handler is not caught, so return `Http_Error` instead.
- **Memory.** An idle keep-alive connection gives its read buffer back to a per-scheduler pool and waits with `Io.wait_readable`. A connection that has served a request also releases the stack pages its handler touched. Do not hold pointers into the read buffer across a wait. `bench/idle_bench.jai` measures the cost per idle connection.
- **Starting.** `serve(*app)` runs `config.threads` schedulers, each with its own `SO_REUSEPORT` listener. It returns a `Serve_Error` (`.INVALID_ROUTES`, `.INVALID_TLS` or `.CANNOT_LISTEN`), or kind `.NONE` after a clean stop. It prints nothing. `start(*app)` inside `Io.io_run` returns a `Server` for tests.
- **Stopping.** SIGINT, SIGTERM or `shutdown(*app)` close the listener. In-flight requests finish with `Connection: close`, and the rest are cut after `shutdown_timeout`.

### HTTPS

Set `app.config.tls = *config`. The config is a `Tls_Config` that went through `tls_config_init` and outlives the server.

- ALPN of none or `http/1.1` is served as HTTP/1.1.
- `h2` is served as HTTP/2 when `tls.alpn` lists it: `string.["h2", "http/1.1"]`.
- Anything else drops the connection.

### HTTP/2

HTTP/2 uses the same handlers, middleware and streaming responses as HTTP/1.1. A handler cannot tell which protocol carried the request.

- To turn it off, set `config.http2 = false`. The server then drops `h2` from the ALPN list it accepts (it uses a copy of `tls`), and clients fall back to HTTP/1.1.
- `h2_max_streams` (100), `h2_window` (256 KiB per stream) and `h2_connection_window` (1 MiB) set the advertised limits.
- Violations get GOAWAY or RST_STREAM with the RFC 9113 code.
- Not supported: cleartext h2c, server push, and priorities (parsed, ignored).

## Request bodies

The server does not read a body before the handler runs. Take `Json(T)` or `Form(T)` for a whole body, or `*Body` (`read`, `read_all`, `read_json`, `content_length`) to stream:

```jai
upload :: (name: Path("name", string), body: *Body) -> Http_Error {
    file, _ := Io.open_file(name.value, .WRITE);
    buffer: [16 * 1024] u8;
    while true {
        count, error := read(body, buffer);
        if error.kind != .NONE return error;      // 413, or 408 when the client stalls
        if count == 0 break;
        Io.write(*file, .{ count, buffer.data });
    }
    return .{};
}

post(*app, "/files/{name}", upload, max_body = 1 << 30);
```

- A route reads at most `max_body` bytes. 0 means `config.max_body_size`, and -1 means no limit. The parser itself has no body limit.
- An oversize `Content-Length` is a 413 before anything is read. Chunked bodies are counted as they arrive.
- After the handler returns, an unread body up to 64 KiB is dropped so the connection can continue. A larger one closes the connection.
- `Expect: 100-continue` is answered when the handler first asks for body bytes, so a handler that refuses without reading never triggers the upload.

### Temporary storage

`Query`, `Params`, `Form`, `Json` and `read_json` build their `T` in temporary storage, which resets after each response. A handler that keeps a string or array must copy it.

For this reason these extractors keep the value in a member called `temporary` instead of using it with `using`. `store.users[0] = body.temporary` looks wrong in review. `Path`, `Rest` and `Header` keep `value`, which also lives until the response is written.

## Streaming responses

- `file_response(path, content_type = "", status = 200)` sends a file in 64 KiB pieces. The type comes from the extension. A missing file is 404. There is no range or caching support.
- `stream_response(produce, data, content_type, status = 200)` calls `produce(stream, data)` after the head. The producer calls `send_chunk` as data appears (false means the client left) and may wait between calls. Server-sent events are a producer writing `data: ...\n\n`.

Headers, status and `data` must stay valid until the producer returns.

## Testing

`test_client(*app)` returns the ordinary [`Client`](http-client.md) wired to the app through an in-memory pipe. Parsing, framing, keep-alive, limits, middleware and error mapping are production code. Only the socket differs. Client and server fibers share one thread, so no test needs a sleep.

```jai
creates_and_reads :: () {
    store: Store;
    app: App;
    notes_routes(*app, *store);
    api := test_client(*app);

    created := expect_json(post(api, "/notes", New_Note.{ title = "milk" }), Note, status = 201);
    expect_equal(created.title, "milk");
    expect_problem(post(api, "/notes", New_Note.{ title = "" }), 422, "title must not be empty");
}

main :: () { run_tests(.[ .{ "creates a note and reads it back", creates_and_reads } ]); }
```

- Outside `Io.io_run`, `send` runs a scheduler per call, so temporary strings a handler recorded are gone afterwards. `copy_string` them.
- Relative URLs go to `base_url` or `http://localhost`.
- Redirects are not followed unless `Test_Options.follow_redirects` is set.
- The default timeout is 10 s.
- A failed call returns `status` 0 with `reason` set.
- Expectations (`expect_status`, `expect_json`, `expect_problem`, `expect_header`, `expect_text`, `expect_redirect`, `expect_equal` and others) record a failure with the request and body and continue. `run_tests` exits 1 on any failure.
- `.{ over_tcp = true }` serves on a free loopback port with the real socket client.

## Server settings

`app.config` is a `Server_Config`. Times are in milliseconds. 0 or less means no limit, except for `shutdown_timeout`, where it means cut at once.

| Field | Default |
| --- | --- |
| `address` | `":8080"` (port 0 picks a free one) |
| `threads` | 0 (one per processor) |
| `header_timeout` / `body_timeout` | 10000 / 30000 |
| `idle_timeout` / `write_timeout` | 60000 / 30000 |
| `shutdown_timeout` | 10000 |
| `max_body_size` | 1 MiB |
| `max_head_size`, `max_headers`, `max_line_size` | 64 KiB, 100, 8 KiB |
| `max_requests_per_connection` | 10000 |
| `read_buffer_size` | 16 KiB |
| `server_name`, `log_requests`, `handle_signals`, `tls` | `"jaic"`, false, true, null |

The app also has `app.state`, `app.on_error` and `app.json_options`.

## Route callbacks with independent state

`register_handler(app, method, path, callback, data)` registers a callback taking `(*Request, *T) -> Response`, with the `*T` you pass, without extractors. It uses the same router and app middleware as typed routes. The route stores a borrowed `data` pointer. This lets several generated services carry independent state without replacing `App.state`.

```jai,ignore
register_handler(*app, .POST, "/example.Service/Method", dispatch, *service);
```

- Keep the state alive for the registration lifetime and every in-flight handler.
- There is no unregister or replacement operation. Register before serving, and keep the app's routing table fixed while handlers run.
- A duplicate route records a setup error and leaves the first route intact. Invalid paths record setup errors too. A null callback is diagnosed before path validation.
- Errors accumulate in registration order, and server startup reports setup errors before opening a listener.
- Paths are copied at registration, so the caller's path storage can be released immediately.
- Freeing the app releases route records, not caller state. First stop the server and wait for its handlers before releasing either.

### Releasing a server handle

`start` returns an owned heap handle.

- `stop` begins shutdown.
- `wait` waits for connections and internal fibers to release their server references. It keeps the handle available for diagnostics.
- `close(*server)` performs stop and wait, frees the handle and clears the pointer. Repeating `close` on the cleared pointer is safe. Other aliases must not be used afterwards.
- Keep the caller-owned App, route state and TLS configurations alive until close returns.
- Cooperative handlers must observe cancellation. Close cannot preempt CPU work that does not yield.
- The ordinary `serve` convenience owns and closes its handles.

The completion group includes the accept, drain and watch fibers and each HTTP/2 connection through its final reference. Changing this accounting requires lifetime tests where callbacks finish after shutdown begins, not just waiting for the listener to close.

### Routed protocol upgrades

`upgrade_response(protocol, handler, data)` returns a 101 response with `Upgrade` and `Connection` headers:

```jai,ignore
return upgrade_response("example", run_protocol, state);
```

The `Upgrade_Handler` receives `(Link, pending_bytes, data)` on the connection fiber, only after the complete response head has been written. Middleware still sees the response and may replace it.

- The request must offer that protocol with HTTP/1.1 upgrade headers and no body. Invalid handoffs return 400.
- HTTP/2 returns 400 for this response. Cleartext h2c remains unsupported.
- The server owns the link and closes it after the callback returns. Do not close it again in the callback.
- Pending bytes are borrowed from the read buffer. Consume them before reading the link.
- For HTTPS, the active TLS link is handed out.
- Keep callback data alive until the callback returns, including across fiber waits.
- Shutdown counts this fiber as an active connection.
- Implement new protocols through this callback. `upgrade_connection` in `server.jai` is the shared ownership boundary, not a protocol dispatcher. See [WebSocket](websocket.md) for one implementation.

## Changing it

- **New extractor.** Add a struct in `extract.jai`, a case in `classify` and `generate_prelude`/`generate_call`, an `extract_*` function, and a test in `tests/server-extractors.jai`. One that decodes a struct names its member `temporary`.
- **New return type.** Add a `respond` overload in `extract.jai`.
- **Something a handler may read from the request.** Add a field of `Request` in `message.jai` or an accessor. Internals go in the private `Request_Frame`.
- **Body reading** is all in `body.jai` (`next_piece` is the only place that parses body events). Streamed bodies are in `stream.jai`.
- **Compile-time errors** go through `report_*` in `extract.jai` ("route `GET /x`: what is wrong"). Add a case to `crates/jaic-cli/tests/http_routes.rs`.
- **New expectation.** Put it in `expect.jai` before `#scope_module`. Count the check, return early on success, report with `fail_response`, and add a case to `failure_messages` in `tests/testing.jai`.
- **Another transport.** Fill `Client.transport.open` with a `Link` (`tcp_link` and `pipe_link` in `link.jai`).
- **`register_route`** (`app.jai`) inspects the handler's type, calls `generate_prelude` and `generate_call` (`extract.jai`), and `#insert`s a thunk `(*Request) -> Response`.
- **Gotchas.** Everything after `#scope_module` in `server.jai`, `router.jai`, `url.jai` and the second half of `extract.jai` is private. There is no UFCS: write `with_header(response, ...)`. A handler that blocks the thread blocks the whole test, so use `Io.sleep`. Routes must not change while clients use the app.

### Tests and benchmarks

- Tests are `server-routing`, `server-extractors`, `server-responses`, `testing`, `server-bodies`, `server-connections`, `https` and `client` in `stdlib/Extensions/Http/tests/`.
- Run parser benchmarks with `jacket bench --path stdlib/Extensions/Http`.
- The network experiments are standalone programs in `bench/`. They need a peer that persists across samples and report RSS or stack residency, which the bench runner does not provide.
- `tools/stdlib/http_conformance.py` also builds `tools/stdlib/http_garden/server.jai`, an echo server for an http-garden image.
