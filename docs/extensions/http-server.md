# Http server and test client

`Extensions/Http` serves HTTP/1.1 and HTTP/2 on fibers. A handler is an ordinary procedure whose parameter types say what it needs from the request, and the module checks those against the route while compiling and generates the code that reads the request. It sits on the [codec](http-codec.md) and [Io](io-engine.md), has the [client](http-client.md) as its other half, and isn't available on wasm. Runnable servers are in `examples/http/`.

The program below is a small user API, driven by a test client so that it runs to the end without listening anywhere:

```jai
#import "Basic";
#import "Extensions/Http";

User :: struct { id: int; name: string; }
New_User :: struct { name: string; }
Store :: struct { users: [..] User; }

get_user :: (id: Path("id", int), store: *State(Store)) -> User, Http_Error {
    for store.users if it.id == id.value return it, .{};
    return .{}, not_found("No user with id %", id.value);
}

create_user :: (body: Json(New_User), store: *State(Store)) -> Response {
    user := User.{ store.users.count + 1, copy_string(body.temporary.name) };
    array_add(*store.users, user);
    return created(user, tprint("/users/%", user.id));
}

store: Store;
app: App;

show :: (response: Client_Response) {
    body, _ := read_text(*response);
    defer free(body);
    print("% %\n", response.status, body);
    close(*response);
}

main :: () {
    app.state = *store;
    get(*app, "/users/{id}", get_user);
    post(*app, "/users", create_user);

    api := test_client(*app);
    show(post(api, "/users", New_User.{ "Ada" }));
    show(get(api, "/users/1"));
    show(get(api, "/users/2"));
    show(get(api, "/users/two"));
    show(send(api, .{ method = .POST, url = "/users", body = xx "not json" }));
    show(send(api, .{ method = .PUT, url = "/users/1" }));
    show(options(api, "/users"));
}
```

```text
201 {"id":1,"name":"Ada"}
200 {"id":1,"name":"Ada"}
404 {"type":"about:blank","title":"Not Found","status":404,"detail":"No user with id 2","instance":"/users/2"}
400 {"type":"about:blank","title":"Bad Request","status":400,"detail":"invalid path parameter `id`: invalid type: expected an integer, found a string","instance":"/users/two","location":"path","field":"id"}
415 {"type":"about:blank","title":"Unsupported Media Type","status":415,"detail":"expected a JSON body (Content-Type: application/json), but there was no Content-Type header","instance":"/users","location":"body"}
405 {"type":"about:blank","title":"Method Not Allowed","status":405,"detail":"PUT is not allowed for /users/1; use GET, HEAD, OPTIONS","instance":"/users/1"}
204 
```

To serve it instead, call `error := serve(*app);` in place of the client, which listens on `:8080` with one scheduler per core until Ctrl-C.

The last four lines of that output are the server doing its own work. A path parameter that doesn't parse, a body that isn't JSON and a method a path doesn't have are answered before any handler runs, as RFC 9457 `application/problem+json`, and so are the 404, 408, 413, 414 and 431 the server produces itself. `app.on_error` replaces the format.

## Routes

`get`, `post`, `put`, `patch`, `delete`, `head` and `options` register a route, as `(app or group, template, handler, max_body = 0)`. The template is read at compile time, so a mistake in it is reported on the call, in terms of the route. `{id}` stands for one segment and `{path...}` for the rest of the path, which has to come last. A fixed segment beats `{param}`, which beats `{rest...}`, and the router backtracks. Two routes that match the same requests make `serve` return `.INVALID_ROUTES`. `HEAD` runs the `GET` handler, `OPTIONS` answers 204 and a path with the wrong method gets 405 with `Allow`.

Middleware is a procedure `(request, next) -> Response` added with `use`, which wraps everything including 404s, or to a `group`, which adds a path prefix, with parameters of its own, to the routes registered on it. Groups nest.

```jai
#import "Basic";
#import "Extensions/Http";

Search :: struct @json(default) { q: string; limit := 10; }

require_token :: (request: *Request, next: Next) -> Response {
    token, found := header(request, "Authorization");
    if !found return error_response(request, unauthorized("send an Authorization header"));
    if token != "Bearer letmein" return error_response(request, forbidden("that token is not accepted"));
    return next(request);
}

served_by :: (request: *Request, next: Next) -> Response {
    return with_header(next(request), "X-Served-By", "docs");
}

member :: (team: Path("team", int), id: Path("id", int)) -> string {
    return tprint("member % of team %", id.value, team.value);
}

search :: (query: Query(Search)) -> string {
    return tprint("% %", query.temporary.q, query.temporary.limit);
}

file :: (rest: Rest("path")) -> string { return tprint("file %", rest.value); }
readme :: () -> string { return "the readme"; }

app: App;

main :: () {
    use(*app, served_by);
    get(*app, "/search", search);
    get(*app, "/files/{path...}", file);
    get(*app, "/files/readme", readme);

    teams := group(*app, "/teams/{team}", require_token);
    get(teams, "/members/{id}", member);

    api := test_client(*app);

    for string.["/search?q=jai&limit=3", "/search", "/files/a/b.txt", "/files/readme", "/teams/7/members/3"] {
        response, _ := get(api, it);
        body, _ := read_text(*response);
        print("% %\n", response.status, ifx response.status == 200 then body else "");
        if response.status == 200 print("  %\n", header(*response, "X-Served-By"));
        close(*response);
    }

    set_header(api, "Authorization", "Bearer letmein");
    response, _ := get(api, "/teams/7/members/3");
    body, _ := read_text(*response);
    print("% %\n", response.status, body);
    close(*response);
}
```

```text
200 jai 3
  docs
200  10
  docs
200 file a/b.txt
  docs
200 the readme
  docs
401 
200 member 3 of team 7
```

## What a handler can ask for

| Parameter type | Gives |
| --- | --- |
| `Path("id", T)`, `Rest("path")`, `Header("n", T)`, `Header_Optional` | one value, in `value` |
| `Params(T)`, `Query(T)`, `Form(T)`, `Json(T)` | a decoded struct, in `temporary` |
| `*Body` | the body, to read in pieces |
| `*Request` | method, target, path, query, headers and peer |
| `*State(T)` | `app.state` |

A parameter that can't be read is answered with 400, 413, 415 or 422. The decoded structs follow [Json](json.md)'s notes and rules, and they live in temporary storage, which resets after each response. That's why the field is called `temporary` and isn't `using`ed: `store.users[0] = body.temporary` ought to look wrong in review. A handler that keeps a string or an array must copy it, as `create_user` does. `Path`, `Rest` and `Header` keep theirs in `value`, which lasts until the response is written.

`Path` and `Rest` values are percent-decoded and nothing removes `..` from them; `%2F` puts a `/` in a `Path` value too. Don't join one to a folder yourself: [`folder_response` and `folder_path`](#static-files) refuse names that leave the folder.

What a handler returns becomes the response:

| Returns | Response |
| --- | --- |
| nothing | 204 |
| a struct, array or number | JSON |
| `string` | `text/plain` |
| `[] u8` | octet-stream |
| `Response` | as it is |

A second `Http_Error` result replaces the first when its `kind` isn't `.NONE`, and `not_found`, `bad_request` and `http_error(status, detail)` build one. A `POST` that returns a value answers 200, so say `created(value)` for 201. The other builders are `json`, `text`, `html`, `bytes_response`, `redirect`, `status_only`, `with_header`, `file_response` and `stream_response`.

## Request bodies

The server doesn't read a body before the handler runs. `Json(T)` and `Form(T)` take a whole one, and `*Body` streams it, with `read`, `read_all`, `read_json` and `content_length`. A route reads at most its `max_body` bytes, where 0 means `config.max_body_size` and -1 no limit. An oversized `Content-Length` is a 413 before anything is read, and chunked bodies are counted as they arrive.

A body sent with `Transfer-Encoding: gzip, chunked` (or `deflate`, `x-gzip`, several in a row) is decoded before your handler reads it, and `max_body` then counts decoded bytes, so a small compressed body that expands past it is a 413. Data that isn't in the coding it names is a 400, a coding other than `gzip`, `deflate` and `chunked` is a 501, and `content_length` is -1 for these. After a handler returns, up to 64 KiB of unread body is thrown away so the connection can carry on, and more closes it. `Expect: 100-continue` is answered only when the handler first asks for body bytes, so one that refuses a request unread never triggers the upload.

## Streaming responses

`stream_response(produce, data, content_type)` calls `produce(stream, data)` after the head has gone out, and the producer calls `send_chunk` as data turns up (`false` means the client has left), waiting between calls if it likes, which is all server-sent events take. `file_response(path)` sends a file in 64 KiB pieces, with a type taken from the extension and 404 for a missing file. It doesn't do ranges or caching. Headers, the status and `data` must stay valid until the producer returns.

```jai
#import "Basic";
#import "Extensions/Http";

upload :: (body: *Body) -> string, Http_Error {
    buffer: [8] u8;
    total := 0;
    while true {
        count, error := read(body, buffer);
        if error.kind != .NONE return "", error;
        if count == 0 break;
        total += count;
    }
    return tprint("% bytes", total), .{};
}

events :: () -> Response {
    return stream_response((stream: *Stream, data: *void) {
        for 1..3 send_chunk(stream, tprint("data: tick %\n\n", it));
    }, null, "text/event-stream");
}

app: App;

main :: () {
    post(*app, "/upload", upload, max_body = 32);
    get(*app, "/events", events);
    api := test_client(*app);

    ok, _ := send(api, .{ method = .POST, url = "/upload", body = xx "twenty bytes of text" });
    a, _ := read_text(*ok);
    print("% %\n", ok.status, a);
    close(*ok);

    big, _ := send(api, .{ method = .POST, url = "/upload", body = xx "this is rather more than thirty-two bytes long" });
    print("%\n", big.status);
    close(*big);

    live, _ := get(api, "/events");
    text, _ := read_text(*live);
    print("%", text);
    close(*live);
}
```

```text
200 20 bytes
413
data: tick 1

data: tick 2

data: tick 3

```

## Cookies

`request_cookie(request, "session")` reads one cookie and `request_cookies(request)` reads all of them. A cookie comes from the network, so check it before you trust it.

`set_cookie(*response, name, value)` adds a `Set-Cookie` header with `Path=/`, `HttpOnly`, `Secure` and `SameSite=Lax`. `Cookie_Options` turns a protection off, or sets `path`, `domain`, `max_age` or `same_site`. `remove_cookie` deletes a cookie, given the `path` and `domain` it was set with.

Both return false, and add nothing, for a cookie that is unsafe or that browsers would drop. That covers a name or value that could add a header or an attribute. A value with spaces or other special bytes has to be encoded first. A `Secure` cookie needs HTTPS, except on `localhost`.

```jai
#import "Basic";
#import "Extensions/Http";

login :: () -> Response {
    response := text("welcome");

    if !set_cookie(*response, "session", "f3a9c1", .{ max_age = 3600 }) return status_only(500);

    return response;
}

me :: (request: *Request) -> string {
    session, found := request_cookie(request, "session");

    return ifx found then tprint("session %", session) else "not signed in";
}

main :: () {
    app: App;
    defer free(*app);

    get(*app, "/login", login);
    get(*app, "/me", me);

    jar: Cookie_Jar;
    defer free(*jar);

    api := test_client(*app);
    api.cookie_jar = *jar;

    first, _ := get(api, "/login");
    close(*first);

    second, _ := get(api, "/me");
    body, _ := read_text(*second);
    defer free(body);

    assert(body == "session f3a9c1");
}
```

## Static files

`folder_response(folder, path)` serves the files below one folder. Give it the value of a `{path...}` route:

```jai
#import "Basic";
#import "Extensions/Http";
Files :: #import "Extensions/File";

folder: string;

asset :: (path: Rest("path")) -> Response, Http_Error {
    return folder_response(folder, path.value);
}

main :: () {
    temporary := Files.make_temp_dir("jai-doc-site-");
    defer Files.remove_temp_dir(*temporary);
    folder = temporary.path;
    Files.write_text(Files.join(folder, "site.css"), "p {}");

    app: App;
    defer free(*app);
    get(*app, "/assets/{path...}", asset);
    api := test_client(*app);

    found, _ := get(api, "/assets/site.css");
    defer close(*found);
    assert(found.status == 200);

    outside, _ := get(api, "/assets/%2e%2e/secret.txt");
    defer close(*outside);
    assert(outside.status == 404);
}
```

A `GET` route also answers `HEAD`. The `Content-Type` comes from the extension, and `X-Content-Type-Options: nosniff` is added. Every refusal is the same 404.

These are refused:

- `..`, `.`, empty names, backslashes, `:`, `%` and control bytes;
- names starting with `.`, unless you pass `dotfiles = true`;
- Windows device names such as `CON`, `NUL` and `COM1`, trailing dots or spaces, and short names such as `PROGRA~1`;
- symbolic links and junctions below the folder, wherever they point;
- anything that is not a regular file, folders included.

There is no index file: route `/` to `file_response` yourself. `folder_path` applies the same rules and returns the file's path, for a handler that reads the file itself. The file is checked first and opened afterwards, so don't serve a folder that untrusted users can write to.

## Testing

`test_client(*app)` is the ordinary [client](http-client.md) connected to the app through a pipe in memory. Parsing, framing, keep-alive, limits, middleware and error mapping are the same code a real connection runs, and the client and server fibers share one thread, so no test needs to sleep. The expectations (`expect_status`, `expect_json`, `expect_problem`, `expect_header`, `expect_text`, `expect_redirect`, `expect_equal` and others) record a failure with the request and body and carry on, and `run_tests` exits 1 if any failed.

`expect`, `expect_equal`, `run_tests` and `Test_Case` are those of [`Extensions/Testing`](testing.md), so a program may import both modules. The response expectations work in its `@test` procedures, and its other checks, such as `expect_near`, count in `run_tests`.

```jai
#import "Basic";
#import "Extensions/Http";

Note :: struct { id: int; title: string; }
New_Note :: struct { title: string; }
notes: [..] Note;

add :: (body: Json(New_Note)) -> Response, Http_Error {
    title := body.temporary.title;
    if !title return .{}, http_error(422, "title must not be empty");
    note := Note.{ notes.count + 1, copy_string(title) };
    array_add(*notes, note);
    return created(note, tprint("/notes/%", note.id)), .{};
}

creates_and_reads :: () {
    app: App;
    post(*app, "/notes", add);
    api := test_client(*app);

    note := expect_json(post(api, "/notes", New_Note.{ "milk" }), Note, status = 201);
    expect_equal(note.title, "milk");
    expect_problem(post(api, "/notes", New_Note.{ "" }), 422, "title must not be empty");
}

main :: () {
    run_tests(.[.{ "creates a note and refuses an empty one", creates_and_reads }]);
}
```

Outside `Io.io_run`, each request runs a scheduler of its own, so temporary strings a handler recorded are gone afterwards unless you `copy_string` them. Relative URLs go to `base_url` or `http://localhost`, redirects aren't followed unless `Test_Options.follow_redirects` is set, the default timeout is 10 seconds and a request that fails has `status` 0 with `reason` saying why. `test_client(*app, .{ over_tcp = true })` serves on a free loopback port and uses the real socket client.

## Serving

`serve` runs `config.threads` schedulers, each with its own `SO_REUSEPORT` listener, one fiber per connection, and handlers on a connection in order. It returns a `Serve_Error` (`.INVALID_ROUTES`, `.INVALID_TLS` or `.CANNOT_LISTEN`), or kind `.NONE` after a clean stop, and prints only the address it listens on. SIGINT, SIGTERM and `shutdown(*app)` close the listener, let requests in flight finish with `Connection: close` and cut off the rest after `shutdown_timeout`. A crashing handler isn't caught, so report problems with `Http_Error`. A [Postgres pool](postgres.md#with-the-http-server) belongs to one scheduler, so make one per thread.

An idle keep-alive connection returns its read buffer to a per-scheduler pool and waits with `Io.wait_readable`, and after a request it releases the stack pages the handler touched, so don't keep pointers into the read buffer across a wait. `bench/idle_bench.jai` measures the cost of an idle connection.

`app.config` is a `Server_Config`, with times in milliseconds, where 0 or less means no limit except for `shutdown_timeout`, where it means cut at once. `app.state`, `app.on_error` and `app.json_options` sit beside it.

| Field | Default |
| --- | --- |
| `address` | `":8080"` (port 0 picks a free one) |
| `threads` | 0 (one per processor) |
| `header_timeout` / `body_timeout` | 10000 / 30000 |
| `idle_timeout` / `write_timeout` | 60000 / 30000 |
| `shutdown_timeout` | 10000 |
| `min_data_rate` / `data_rate_grace` | 240 bytes a second / 10000 |
| `max_body_size` | 1 MiB |
| `max_head_size`, `max_headers`, `max_line_size` | 64 KiB, 100, 8 KiB |
| `max_requests_per_connection` | 10000 |
| `read_buffer_size` | 16 KiB |
| `server_name`, `log_requests`, `handle_signals`, `tls` | `"jaic"`, false, true, null |

`body_timeout` and `write_timeout` limit each read and write. `min_data_rate` limits the whole transfer, so a client can't hold a connection by moving a few bytes inside each timeout: after `data_rate_grace`, a request body must have arrived, and a response must have been taken, at that rate on average. Only time the server spends waiting for the client counts, so an event stream with nothing to send and an upgraded connection such as a WebSocket are not cut. A slow sender gets 408, a slow reader is disconnected (over HTTP/2 its stream is reset). 0 turns the minimum off, which a server needs when a client is meant to send one request body in sparse pieces. An `Http2_Exchange`, which gRPC uses, reads at its own pace and is not measured on the way in.

## HTTPS and HTTP/2

Set `app.config.tls = *config` to a `Tls_Config` that has been through `tls_config_init` and outlives the server. A client offering `http/1.1` or no ALPN is served as HTTP/1.1, `h2` is served as HTTP/2 when `tls.alpn` lists it (`string.["h2", "http/1.1"]`), and anything else drops the connection.

Handlers, middleware and streaming responses are the same for both protocols, and a handler can't tell which carried a request. `config.http2 = false` turns HTTP/2 off, dropping `h2` from the accepted list (on a copy of `tls`), and `h2_max_streams` (100), `h2_window` (256 KiB a stream) and `h2_connection_window` (1 MiB) set the advertised limits. A violation gets GOAWAY or RST_STREAM with the RFC 9113 code. Cleartext h2c, server push and priorities (parsed, then ignored) aren't supported.

## Callbacks with their own state

`register_handler(app, method, path, callback, data)` registers a procedure `(*Request, *T) -> Response` with the `*T` you give it and no extractors, behind the same router and middleware as typed routes. Such a callback reads the request's body from `body_of(request)`, the `*Body` an extractor would give. Registration lets several generated services hold their own state without replacing `App.state`:

```jai fragment
register_handler(*app, .POST, "/example.Service/Method", dispatch, *service);
```

The route borrows `data`, so keep it alive while the registration stands and while any handler runs. There's no way to unregister or replace a route, so register before serving. A duplicate or invalid path records an error and leaves the first route as it was, a null callback is reported before the path is checked, errors pile up in order and server startup reports them before listening. Paths are copied, and freeing the app releases the route records but not your state.

`start(*app)`, inside `Io.io_run`, returns a `Server` handle you own, which `server_url` turns into an address in temporary storage (copy it to keep it). `stop` begins shutting down, `wait` waits for connections and internal fibers to let go of the server and keeps the handle for diagnostics, and `close(*server)` does both, frees the handle and clears the pointer, so closing again is harmless but other copies of the pointer mustn't be used. Keep the `App`, route state and TLS configurations alive until `close` returns. Close can't interrupt work that never yields, so handlers should watch for cancellation. The accept, drain and watch fibers and every HTTP/2 connection count until their last reference goes. `serve` owns and closes its handles itself.

## Upgrades

`upgrade_response(protocol, handler, data)` answers 101 with `Upgrade` and `Connection` headers:

```jai fragment
return upgrade_response("example", run_protocol, state);
```

The handler receives `(Link, pending_bytes, data)` on the connection's fiber, after the whole response head has been written, and middleware has had its chance to replace the response. The request must offer that protocol with HTTP/1.1 upgrade headers and no body, or it gets 400, which HTTP/2 always does. The server owns the link and closes it when the callback returns, so don't close it yourself, and it's the TLS link under HTTPS. The pending bytes are borrowed from the read buffer, so use them before reading the link, and keep `data` alive until the callback returns, across any waits. Shutdown counts the fiber as an active connection. New protocols go through this callback, `upgrade_connection` in `server.jai` being the shared ownership boundary and no protocol dispatcher; [WebSocket](websocket.md) is one.

## Compared with other servers

| | Http | [hyperserve](https://github.com/rluba/hyperserve) | [jai-simplehttp](https://github.com/smari/jai-simplehttp) | [Jai-HTTP-Server](https://github.com/farzher/Jai-HTTP-Server) |
| --- | --- | --- | --- | --- |
| Builds on macOS | yes | yes | yes | no (epoll and Windows backends only) |
| Typed handler parameters | path, query, JSON, form | typed `path` and `query` members | no | no |
| Path parameters | yes | yes | regex captures | yes |
| Middleware | yes | authentication hooks only | yes | every matching handler runs in order |
| Streaming and chunked request bodies | yes | no | no | no |
| Body size limit | per route | no | fixed 64 MiB | the whole request fits a fixed buffer (2 KiB on Linux, 10 KiB on Windows) |
| Streaming responses | yes | yes | no | no |
| File responses | yes | no | no | yes, read whole |
| Slow-client timeouts | header, body, idle | fixed 30 s | no | no |
| HTTPS | yes ([Tls](tls.md)) | no | no | OpenSSL module |
| WebSockets | yes ([WebSocket](websocket.md)) | no | no | yes |
| Test client without a socket | yes | no | no | no |
| Errors as values | yes | no | `HTTPServerError` | no |
| Threads | schedulers | a request thread pool and an event loop | single-threaded | epoll threads |

`benchmarks/compare/http` serves the same JSON API (`GET /items/{id}` over 1,000 items) from each server and drives it with 1, 64 and 1,024 keep-alive loopback connections in the bench sandbox. The servers take turns, and every figure is a ratio to Jacket's in the same round. The second table counts what failed over all rounds. A latency ratio covers only the requests a server answered, so read it beside the failures: `simplehttp` answers some of 1,024 connections quickly and leaves the rest to time out or be refused, until it dies. `hyperserve` does not build on Linux, where its dependency `wait_group` names `signal` instead of its callback's parameter.

<!-- bench-results:http -->
| Measure | jacket | hyperserve | simplehttp |
| --- | --- | --- | --- |
| requests/s, 1 connections | 1x | n/a | 0.448x (0.427 to 0.466) |
| p50 latency, 1 connections | 1x | n/a | 2.13x (2 to 2.18) |
| p99 latency, 1 connections | 1x | n/a | 1.88x (1.8 to 2.14) |
| p99.9 latency, 1 connections | 1x | n/a | 1.58x (1.27 to 2.13) |
| requests/s, 64 connections | 1x | n/a | 0.102x (0.0748 to 0.119) |
| p50 latency, 64 connections | 1x | n/a | 0.877x (0.841 to 0.93) |
| p99 latency, 64 connections | 1x | n/a | 0.404x (0.357 to 1.75) |
| p99.9 latency, 64 connections | 1x | n/a | 59.2x (0.17 to 245) |
| requests/s, 1024 connections | 1x | n/a | 0.364x (0.196 to 0.589) |
| p50 latency, 1024 connections | 1x | n/a | 0.0112x (0.00816 to 0.0138) |
| p99 latency, 1024 connections | 1x | n/a | 0.0175x (0.013 to 0.0862) |
| p99.9 latency, 1024 connections | 1x | n/a | 62.8x (45.1 to 126) |
| resident at rest | 1x | n/a | 0.628x (0.615 to 0.636) |
| memory per idle connection | 1x | n/a | 3.18x |

| Server | Connections | Failed connects | Failed requests | Timeouts |
| --- | --- | --- | --- | --- |
| jacket | 1 | 0 | 0 | 0 |
| jacket | 64 | 0 | 0 | 0 |
| jacket | 1024 | 0 | 0 | 0 |
| hyperserve | 1 | n/a | n/a | n/a |
| hyperserve | 64 | n/a | n/a | n/a |
| hyperserve | 1024 | n/a | n/a | n/a |
| simplehttp | 1 | 0 | 0 | 0 |
| simplehttp | 64 | 0 | 0 | 282 |
| simplehttp | 1024 | 521 | 1604 | 8822 |

hyperserve does not build.

simplehttp died under 1024 connections in 10 run(s): signal 13.

simplehttp died with 1024 idle connections in 9 run(s): signal 13.

simplehttp died under 64 connections in 2 run(s): signal 13.

simplehttp at 64 connections, first failed request: read of the head after 0 bytes: TIMED_OUT

simplehttp at 1024 connections, first failed connect: CONNECTION_REFUSED

simplehttp at 1024 connections, first failed request: read of the head after 0 bytes: TIMED_OUT

Ratios to jacket: requests/s higher is better, latency and memory lower. The median of 10 rounds of 5 s over loopback, then the lowest and highest; 4 server threads, 2 load threads. x86_64, Linux 6.18.44-fc-v5705; 2026-12-23; jacket 544781c0c; `http_compare.py --servers jacket,hyperserve,simplehttp --connections 1,64,1024 --rounds 10`.
<!-- /bench-results:http -->
