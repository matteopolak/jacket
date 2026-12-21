// The client: requests over HTTP/1.1, plain or over TLS, on fibers, with a connection pool per
// scheduler.
//
// One call for the common case, with no client and no response to free:
//
// ```jai
// text, error := get_text("https://example.com/hello");
// defer free(text);
//
// user, error2 := get_json("https://example.com/users/1", User);
// ```
//
// A `Client` holds what requests share (a base URL, default headers, timeouts), and a response
// keeps its status and headers apart from the body:
//
// ```jai
// api: Client;
// api.base_url = "http://localhost:8080";
//
// response, error := get(*api, "/users/1");
// if error.kind != .NONE print("%\n", error_text(error));
// defer close(*response);
//
// if response.status == 200 user, error2 := read_json(*response, User);
//
// response2 := post(*api, "/users", New_User.{ name = "Ada" }); // a struct is sent as JSON
// ```
//
// A request has one shape: `send(*client, request)`, or a verb (`get`, `head`, `options`, `delete`,
// `post`, `put`, `patch`) that fills in the request. It returns once the status line and headers
// are in, whatever the status (a 404 is a response, not an error). The response holds the status
// and headers; the body is still on the connection and is read from the response afterwards, once:
// `read_text`, `read_bytes`, `read_json` or, for a body too large to hold, `read_some`.
//
// A connection goes back to the pool when its body has been read to the end. A response whose body
// is not wanted is released with `close(*response)`, which is safe to call at any time and more
// than once.
//
// Every call takes the `Client` it goes through. A zeroed `Client` is a working one (no base URL,
// TCP, 30 seconds), so `api: Client;` is all a one-off script needs. A call made outside
// `Io.io_run` runs a scheduler of its own for that one call and reads the body before it returns
// (a connection cannot outlive its scheduler), so a script needs no setup; inside a scheduler it
// runs on the calling fiber and only that fiber waits. Idle connections are kept for the next
// request to the same host, so repeated calls on one scheduler reuse a connection.
//
// `https://` URLs work like `http://` ones: the connection is a TLS 1.2 or 1.3 session, the server's
// certificate is checked against the system's trusted roots (macOS and Windows ask the operating
// system) and the name in the URL, and ALPN offers `http/1.1`. `client.tls` replaces that with a
// `Tls_Config` of your own (private roots, a client certificate). A failed
// handshake or certificate check is a `.TLS` error. There is no way to turn certificate
// checking off from the client except a config with `verify = false`.
//
// A client's `transport` decides how it reaches a server. The default opens TCP connections;
// `test_client` (test_client.jai) connects to an `App` in memory, so the same calls drive an
// application without a socket.

// A request. Only `url` is needed; `.{ url = "http://..." }` is a GET.
//
// ```jai,skip_on(wasm)
// who :: (id: Header("X-Id", int)) -> string {
//     return tprint("%", id.value);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/who", who);
//
//     api := test_client(*app);
//     request := Client_Request.{ url = "/who", headers = Header_Field.[.{ name = "X-Id", value = "7" }] };
//     assert(request.method == .GET); // the default
//
//     response, _ := send(api, request);
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(text == "7");
// }
// ```
Client_Request :: struct {
    method := Method.GET;

    // `http://host[:port]/path?query` (or `https://`), or `/path?query` relative to the client's
    // `base_url`.
    url: string;
    headers: [] Header_Field; // `Host`, `Content-Length` and `User-Agent` are added when missing
    body: [] u8;

    // Milliseconds for the whole exchange, redirects and reading the body included (0: no limit,
    // -1: the client's `timeout`).
    timeout := -1;

    // Follow 301, 302, 303, 307 and 308 up to this many times (more is an error), or not at all
    // when 0: the 3xx response is returned. -1 is the client's `max_redirects`. 301, 302 and 303
    // turn a POST into a GET without a body; 307 and 308 repeat the request. `Authorization`
    // and `Cookie` are not sent to another host.
    max_redirects := -1;

    // The largest body `read_text`, `read_bytes` and `read_json` accept, in bytes. `read_some`
    // has no limit: it hands the body over in pieces.
    max_response_size := 64 * 1024 * 1024;
}

// Performs an HTTP/1.1 upgrade without redirects or replay, on the current Io fiber. On success the
// caller owns the connection: `upgrade.link`, the bytes the server sent right behind its head in
// `upgrade.pending`, and the reply. Close the result with `close`, which closes the link too; take
// the link or the pending bytes out and zero those fields to keep them. A rejected switch returns
// its response in `upgrade.response` and a `.STATUS` error; no connection is handed out.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// handoff :: (link: Link, pending: [] u8, data: *void) {
//     Io.write(link.writer, "ready"); // the server's side of the switched connection
// }
//
// route :: () -> Response {
//     return upgrade_response("example", handoff);
// }
//
// main :: () {
//     Io.io_run(() {
//         app: App;
//         defer free(*app);
//
//         get(*app, "/", route);
//         api := test_client(*app);
//
//         headers := Header_Field.[.{ name = "Connection", value = "Upgrade" }, .{ name = "Upgrade", value = "example" }];
//         upgrade, error := client_upgrade(api, "http://localhost/", headers);
//         assert(error.kind == .NONE && upgrade.response.status == 101);
//         defer close(*upgrade);
//
//         // Bytes the server sent right behind its head come in `pending`; the rest is read from the link.
//         builder: String_Builder;
//         append(*builder, cast(string) upgrade.pending);
//
//         buffer: [16] u8;
//         total := upgrade.pending.count;
//
//         while total < 5 {
//             count, read_error := Io.read(upgrade.link.reader, buffer);
//             assert(read_error == .NONE && count > 0);
//
//             append(*builder, string.{ count, buffer.data });
//             total += count;
//         }
//
//         text := builder_to_string(*builder);
//         defer free(text);
//
//         assert(text == "ready");
//     });
// }
// ```
client_upgrade :: (client: *Client, url_text: string, headers: [] Header_Field) -> Client_Upgrade, Client_Error {
    if !Io.in_scheduler() return .{}, client_error(.BODY, .NONE, "upgrades require an Io fiber");

    url, invalid := parse_url(url_text);
    if invalid != .NONE return .{}, client_error(.INVALID_URL, .NONE, "invalid upgrade URL");

    http1 := client.*;

    if url.secure {
        if !client.tls {
            failure := default_tls_ready();
            if failure.kind != .NONE return .{}, tls_failure(failure, url);
        }

        http1.tls = without_h2(tls_config_of(client, url));
    }

    response, error := exchange(*http1, .GET, url_text, headers, .[], 0, .{ method = .GET, url = url_text }, true);
    if error.kind != .NONE return .{ response = response }, error;
    if response.status != 101 return .{ response = response }, client_error(.STATUS, .NONE, "upgrade rejected");

    source := response.source;
    selected, _ := find_header(response.headers, "Upgrade");
    offered, _ := find_header(headers, "Upgrade");
    connection_upgrade := false;

    for response.headers if equal_nocase(it.name, "Connection") && has_token(it.value, "upgrade") connection_upgrade = true;

    if !connection_upgrade || selected.count == 0 || !has_token(offered, selected) {
        drop_connection(source);
        response.source = null;
        discard_source(source);
        return .{ response = response }, client_error(.STATUS, .NONE, "invalid upgrade response");
    }

    stream := source.stream;
    pending := NewArray(source.input.count, u8, false);

    if pending.count memcpy(pending.data, source.input.data, pending.count);

    source.held = false;
    response.source = null;
    discard_source(source);

    return .{ response = response, link = stream, pending = pending }, .{};
}

// What `client_upgrade` returns: the reply, the connection it switched and the bytes already read
// from it.
Client_Upgrade :: struct {
    response: Client_Response;
    link: Link;
    pending: [] u8;
}

// Closes an upgrade: releases the reply, closes the link at once and frees the pending bytes. A zero value is
// safe to close, and a second call does nothing.
//
// ```jai,skip_on(wasm)
// upgrade: Client_Upgrade;
// close(*upgrade);
// assert(upgrade.pending.count == 0);
// ```
close :: (upgrade: *Client_Upgrade) {
    close(*upgrade.response);

    if upgrade.link.reader.read_proc close(upgrade.link, now = true);
    if upgrade.pending.data free(upgrade.pending.data);

    upgrade.* = .{};
}

// A response: the status and headers, and the body still waiting on its connection. `close`
// gives the connection up and releases the response.
//
// A call that got no response at all (the connection failed, a timeout) still returns one beside
// its error: `status` is 0, `reason` says what went wrong and there is no body, so code that only
// keeps the response can still name the request.
//
// Copies of a response share one body: reading it through any copy reads it for all.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     assert(response.status == 200 && response.reason == "OK");
//     assert(response.method == .GET && response.url == "/hello");
//     assert(!response.http2);
//
//     type, found := find_header(response.headers, "Content-Type");
//     assert(found && type.count > 0);
// }
// ```
Client_Response :: struct {
    status: int;
    reason: string;
    headers: [] Header_Field;

    // The request this answers, as it was given: the method, the URL (possibly relative) and the
    // first bytes of its body (`request_body_size` is the full size).
    method: Method;
    url: string;
    request_body: string;
    request_body_size: int;

    // Whether the answer came over HTTP/2 (otherwise HTTP/1.1).
    http2: bool;

    storage: *void;
    source: *Body_Source;
}

// What went wrong when the client did not get, or could not read, an answer (`Client_Error.kind`), with `.NONE` for success. A
// response with any HTTP status, a 404 included, is not an error; `error_for_status` turns a non-2xx status into `.STATUS`.
//
// ```jai,skip_on(wasm)
// // A URL the client cannot request is refused before anything is sent.
// api: Client;
// response, error := get(*api, "ftp://example.com/file");
//
// assert(error.kind == .INVALID_URL);
// assert(response.status == 0);
// ```
Client_Error_Kind :: enum u8 {
    NONE; // no error: `.{}`
    TRANSPORT; // connecting, sending or receiving failed (`transport` says how)
    TIMED_OUT; // the request took longer than its timeout
    INVALID_URL; // the URL cannot be requested
    TLS; // the TLS handshake or the check of the server's certificate failed (`message` says why)
    REDIRECTS; // too many redirects
    DECODE; // the body was not what `read_json` asked for (`json` says why), or its transfer coding cannot be decoded (`message` says why)
    BODY; // the body cannot be read: it was read already, or the response was closed
    TOO_LARGE; // the body is longer than the request's `max_response_size`
    STATUS; // `error_for_status`: the response was not 2xx
    INVALID_METHOD; // the request's method is `.OTHER`, which has no spelling to put on the wire
    FILE; // `download`: the body arrived but could not be written to the file
}

// What the client returns when something went wrong. A handler's `Http_Error` is about answering
// with a status; this is about not getting, or not reading, an answer. `error_text` makes one
// line of it.
//
// ```jai,skip_on(wasm)
// // A request that cannot be made is an error, and the response beside it is empty.
// api: Client;
// response, error := get(*api, "ftp://example.com/file");
//
// assert(error.kind == .INVALID_URL);
// assert(error.message.count > 0);
// assert(response.status == 0);
// ```
Client_Error :: struct {
    kind: Client_Error_Kind;
    message: string; // what happened; a literal or in temporary storage
    transport: Io.Io_Error; // for TRANSPORT and TIMED_OUT: the Io error behind it
    json: Json_Error; // for DECODE: where and why the JSON did not fit; its `path` and `message` are in temporary storage

    // For DECODE and STATUS: the response that was being read.
    status: int;

    // For STATUS: the reason phrase, or the `title` of a problem+json body, and the body text.
    // Both live in temporary storage.
    title: string;
    body: string;
}

// A one-line description of any client error, for logs and messages.
//
// ```jai,skip_on(wasm)
// api: Client;
// _, error := get(*api, "ftp://example.com/file");
// assert(error_text(error).count > 0);
// ```
error_text :: (error: Client_Error) -> string {
    if error.kind == .NONE return "no error";

    if error.kind == .STATUS {
        if error.message.count return tprint("% %: %", error.status, error.title, error.message);

        return tprint("% %", error.status, error.title);
    }

    if error.kind == .DECODE {
        return tprint("%: %", error.message, error_text(error.json));
    }

    if error.kind == .TRANSPORT && error.transport != .NONE return tprint("%: %", error.message, error.transport);

    return error.message;
}

// How a client reaches a server. Both procedures run on a fiber of the running scheduler.
//
// ```jai,skip_on(wasm)
// plain: Client;
// assert(plain.transport.open == null); // the default: TCP to the host in the URL
//
// app: App;
// defer free(*app);
//
// api := test_client(*app);
// assert(api.transport.open != null); // the app, in memory
// ```
Transport :: struct {
    // Passed to both procedures; connections made through one transport are only reused by it.
    data: *void;

    // Where a relative URL points (`"http://localhost:8080"`); null: the client needs a
    // `base_url` for relative URLs.
    base: #type (data: *void) -> string;

    // A new connection for `url` (its scheme, host and port); null: a TCP connection to the host.
    open: #type (data: *void, url: Url) -> Link, Io.Io_Error;
}

// What requests have in common.
//
// ```jai,skip_on(wasm)
// who :: (token: Header("Authorization", string)) -> string {
//     return token.value;
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/who", who);
//
//     api := test_client(*app);
//     assert(api.timeout == 10_000 && api.max_redirects == 0); // what `test_client` sets: it does not follow redirects
//     set_header(api, "Authorization", "Bearer abc"); // sent with every request
//
//     response, _ := get(api, "/who");
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(text == "Bearer abc");
// }
// ```
Client :: struct {
    // Relative request URLs (`/users/1`) are joined to this: `"http://localhost:8080"`.
    base_url: string;

    // Sent with every request that does not set the header itself (an `Authorization` token).
    headers: [..] Header_Field;

    // Milliseconds for a request that does not set its own `timeout`.
    timeout := 30_000;

    // Redirects followed for a request that does not set its own `max_redirects` (0: none).
    max_redirects := 10;

    transport: Transport;

    // The TLS settings for `https://` URLs; null: trust the system's roots and offer `http/1.1`
    // (a config the client makes once for the whole program). A config of your own must have gone
    // through `Tls.tls_config_init` and must outlive the client's connections.
    tls: *Tls.Tls_Config;

    // Sent for a request that does not set `User-Agent`.
    user_agent := "jaic-http";

    // Offer HTTP/2 (ALPN `h2`) on https connections. When the server picks it, requests to that
    // origin share one connection. Off, `h2` is never offered, even when a `tls` config of your own
    // lists it in `alpn` (the client then uses a copy of that config without it).
    http2 := true;

    // Idle pooled connections are closed after `idle_timeout` milliseconds, and when more than
    // `max_idle_per_host` pile up for one host. The pool is shared by the clients of a scheduler;
    // each limit applies to the connections this client returns to it.
    max_idle_per_host := 8;
    idle_timeout := 30_000;

    // Responses whose body is neither read to the end nor closed may hold this many connections
    // per scheduler; past it the oldest is closed (its body can no longer be read).
    max_open_responses := 64;
}

// A header sent with every request of `client` that does not set it: `set_header(*api,
// "Authorization", "Bearer abc")`. Setting a name again replaces the value.
//
// ```jai,skip_on(wasm)
// api: Client;
//
// set_header(*api, "Authorization", "Bearer abc");
// set_header(*api, "authorization", "Bearer xyz"); // the same header: replaced
//
// assert(api.headers.count == 1);
// assert(api.headers[0].value == "Bearer xyz");
//
// remove_header(*api, "Authorization");
// ```
set_header :: (client: *Client, name: string, value: string) {
    for client.headers {
        if equal_nocase(it.name, name) {
            free(it.value.data);

            client.headers[it_index].value = copy_string(value);

            return;
        }
    }

    header: Header_Field;

    header.name = copy_string(name);
    header.value = copy_string(value);
    header.id = lookup_header_name(name);

    array_add(*client.headers, header);
}

// Takes a default header off again.
//
// ```jai,skip_on(wasm)
// api: Client;
// set_header(*api, "X-Debug", "1");
// remove_header(*api, "x-debug");
// assert(api.headers.count == 0);
// ```
remove_header :: (client: *Client, name: string) {
    for client.headers {
        if equal_nocase(it.name, name) {
            free(it.name.data);
            free(it.value.data);

            array_ordered_remove_by_index(*client.headers, it_index);

            return;
        }
    }
}

// The value of the first header called `name` (any case).
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     type, found := header(*response, "content-type");
//     assert(found && type == "text/plain; charset=utf-8");
// }
// ```
header :: (response: *Client_Response, name: string) -> string, bool {
    return find_header(response.headers, name);
}

// The bytes of `text` (the same memory), for a request's `body`.
//
// ```jai,skip_on(wasm)
// request := Client_Request.{ method = .POST, url = "/echo", body = bytes_of("payload") };
// assert(request.body.count == 7);
// ```
bytes_of :: (text: string) -> [] u8 {
    return .{ text.count, text.data };
}

// Releases a response: its connection and its memory. If the body was read to the end the
// connection is already back in the pool. Otherwise a short rest of the body is read and thrown
// away so the connection can serve the next request, and a connection with more left, or one that
// fails while draining, is closed. Safe to call at any time and more than once (it leaves
// `response` empty), so `defer close(*response)` is always right. After it the body cannot be read.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//     response, _ := get(api, "/hello");
//
//     close(*response);
//     close(*response); // safe again: the response is empty now
//     assert(response.status == 0);
// }
// ```
close :: (response: *Client_Response) {
    if response.source {
        release_source(response.source);
        discard_source(response.source);
    }

    if response.storage free(response.storage);

    response.* = .{};
}

// Returns the HTTP/2 terminal fields after the complete body has been read.
// Fields borrow response-owned storage till the response is freed; repeated names retain wire order.
// `complete` is false before EOF, after a failed/cancelled body, or for HTTP/1.1.
// An empty terminal block is valid, so field count alone does not establish completion.
//
// ```jai,skip_on(wasm)
// // Before a complete HTTP/2 body exists, completion is false.
// response: Client_Response;
// fields, complete := response_trailers(*response);
// assert(!complete && fields.count == 0);
// ```
response_trailers :: (response: *Client_Response) -> fields: [] Header_Field, complete: bool {
    if !response.http2 || !response.source return .[], false;
    source := response.source;
    if !source.h2_complete || source.failed return .[], false;
    return source.h2_trailers.fields, true;
}

// Sends `request` and returns once the status line and headers have arrived. The response is
// whatever the server answered (a 404 is a response, not an error); the body is read from it with
// `read_text`, `read_bytes`, `read_json` or `read_some`. Errors are only about not getting a
// response: the URL, the connection, a timeout, a reply that is not HTTP, too many redirects.
//
// ```jai,skip_on(wasm)
// echo :: (body: *Body) -> string {
//     data, _ := read_all(body);
//     return cast(string) data;
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     post(*app, "/echo", echo);
//
//     api := test_client(*app);
//
//     response, error := send(api, .{ method = .POST, url = "/echo", body = bytes_of("ping") });
//     assert(error.kind == .NONE);
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//     assert(text == "ping");
// }
// ```
send :: (client: *Client, request: Client_Request) -> Client_Response, Client_Error {
    if Io.in_scheduler() return send_on_fiber(client, request);

    // No scheduler yet: run one for this call. It ends with the call, and a connection cannot
    // outlive it, so the body is read inside it.
    call: Outside_Call;

    call.client = client;
    call.request = request;

    Io.io_run(run_outside_call, *call);

    return call.response, call.error;
}

// `GET` with no body.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//     response, error := send(api, .{ method = .GET, url = "/hello", headers = Header_Field.[.{ name = "Accept", value = "text/plain" }] });
//     assert(error.kind == .NONE);
//     defer close(*response);
//
//     assert(response.status == 200);
// }
// ```
get :: (client: *Client, url: string) -> Client_Response, Client_Error {
    return send(client, .{ method = .GET, url = url });
}

// The body of a `GET` as text, in one call: no client to declare, no response to free. A status
// outside 2xx is a `.STATUS` error (see `error_for_status`); the text is allocated with
// `context.allocator`, so free it. `client` is the client to go through; null makes a default one.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     text, error := get_text("/hello", test_client(*app));
//     defer free(text);
//
//     assert(error.kind == .NONE && text == "hello");
//
//     _, missing := get_text("/missing", test_client(*app));
//     assert(missing.kind == .STATUS && missing.status == 404);
// }
// ```
get_text :: (url: string, client: *Client = null) -> string, Client_Error {
    fresh: Client;

    defer free(*fresh);

    if !client client = *fresh;

    response, error := get(client, url);

    if error.kind != .NONE return "", error;

    defer close(*response);

    failure := error_for_status(*response);

    if failure.kind != .NONE return "", failure;

    return read_text(*response);
}

// The body of a `GET` read as JSON into a `T`, in one call. Errors are those of `get_text`, with
// `.DECODE` when the body is not a `T`. Strings in the result are allocated with
// `context.allocator`.
//
// ```jai,skip_on(wasm)
// Point :: struct {
//     x: int;
//     y: int;
// }
//
// origin :: () -> Point {
//     return .{ 3, 4 };
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/origin", origin);
//
//     point, error := get_json("/origin", Point, test_client(*app));
//
//     assert(error.kind == .NONE && point.x == 3 && point.y == 4);
// }
// ```
get_json :: (url: string, $T: Type, client: *Client = null) -> T, Client_Error {
    fresh: Client;

    defer free(*fresh);

    if !client client = *fresh;

    response, error := get(client, url);

    if error.kind != .NONE return .{}, error;

    defer close(*response);

    failure := error_for_status(*response);

    if failure.kind != .NONE return .{}, failure;

    return read_json(*response, T);
}

// Saves the body of a `GET` to the file `path`, replacing it, in one call. A status outside 2xx is a `.STATUS` error and
// writes nothing, a body longer than `max_size` bytes is `.TOO_LARGE`, and a file that cannot be written is `.FILE`.
// Redirects are followed. The body is held in memory until it is written, so `max_size` is also the most memory the call
// takes. `client` is the client to go through; null makes a default one.
//
// ```jai,skip_on(wasm)
// Files :: #import "Extensions/File";
//
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     folder := Files.make_temp_dir("jai-doc-download-");
//     defer Files.remove_temp_dir(*folder);
//
//     path := Files.join(folder.path, "hello.txt");
//     error := download("/hello", path, test_client(*app));
//     assert(error.kind == .NONE);
//
//     text, _ := Files.read_text(path);
//     defer free(text);
//     assert(text == "hello");
// }
// ```
download :: (url: string, path: string, client: *Client = null, max_size := 1 << 30) -> Client_Error {
    fresh: Client;

    defer free(*fresh);

    if !client client = *fresh;

    response, error := send(client, .{ url = url, max_response_size = max_size });

    if error.kind != .NONE return error;

    defer close(*response);

    failure := error_for_status(*response);

    if failure.kind != .NONE return failure;

    bytes, read_error := read_bytes(*response);

    if read_error.kind != .NONE return read_error;

    defer free(bytes.data);

    written := Files.write_all(path, bytes);

    if Files.failed(written) return client_error(.FILE, .NONE, tprint("cannot write the download: %", Files.describe(written)));

    return .{};
}

// `HEAD`: the headers a `GET` would get, and no body. The response is returned as `get` does.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := head(api, "/hello");
//     defer close(*response);
//
//     assert(response.status == 200);
// }
// ```
head :: (client: *Client, url: string, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send(client, .{ method = .HEAD, url = url, headers = headers });
}

// `OPTIONS`: asks what the server allows at `url`; the `Allow` header of the response lists the methods.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := options(api, "/hello");
//     defer close(*response);
//
//     allow, found := header(*response, "Allow");
//     assert(found && allow.count > 0);
// }
// ```
options :: (client: *Client, url: string, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send(client, .{ method = .OPTIONS, url = url, headers = headers });
}

// `DELETE` with no body.
//
// ```jai,skip_on(wasm)
// discard :: (id: Path("id", int)) -> Response {
//     return status_only(204);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     delete(*app, "/items/{id}", discard);
//
//     api := test_client(*app);
//     response, _ := delete(api, "/items/7");
//     defer close(*response);
//
//     assert(response.status == 204);
// }
// ```
delete :: (client: *Client, url: string, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send(client, .{ method = .DELETE, url = url, headers = headers });
}

// `POST` with `value` as a JSON body (`Content-Type: application/json`); a struct, array or
// string is encoded with `Extensions/Json`. A request with any other body is a [send].
//
// ```jai,skip_on(wasm)
// #import "String";
//
// Item :: struct {
//     name: string;
// }
//
// kind :: (type: Header("Content-Type", string)) -> string {
//     return type.value;
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     post(*app, "/kind", kind);
//
//     api := test_client(*app);
//     response, _ := post(api, "/kind", Item.{ name = "pen" });
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(begins_with(text, "application/json"));
// }
// ```
post :: (client: *Client, url: string, value: $V, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send_with_json(client, .POST, url, value, headers);
}

// `POST` with no body.
//
// ```jai,skip_on(wasm)
// ping :: () -> string {
//     return "pong";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     post(*app, "/ping", ping);
//
//     api := test_client(*app);
//
//     response, _ := post(api, "/ping");
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//     assert(text == "pong");
// }
// ```
post :: (client: *Client, url: string, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send(client, .{ method = .POST, url = url, headers = headers });
}

// `PUT` with `value` as a JSON body, as `post` sends it.
//
// ```jai,skip_on(wasm)
// Item :: struct {
//     name: string;
// }
//
// store :: (item: Json(Item)) -> Response {
//     return status_only(204);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     put(*app, "/item", store);
//
//     api := test_client(*app);
//
//     response, _ := put(api, "/item", Item.{ name = "pen" });
//     defer close(*response);
//
//     assert(response.status == 204);
// }
// ```
put :: (client: *Client, url: string, value: $V, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send_with_json(client, .PUT, url, value, headers);
}

// `PATCH` with `value` as a JSON body, as `post` sends it.
//
// ```jai,skip_on(wasm)
// Change :: struct {
//     name: string;
// }
//
// apply :: (change: Json(Change)) -> Response {
//     return status_only(204);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     patch(*app, "/item", apply);
//
//     api := test_client(*app);
//
//     response, _ := patch(api, "/item", Change.{ name = "pencil" });
//     defer close(*response);
//
//     assert(response.status == 204);
// }
// ```
patch :: (client: *Client, url: string, value: $V, headers: [] Header_Field = .[]) -> Client_Response, Client_Error {
    return send_with_json(client, .PATCH, url, value, headers);
}

// Reading the body. It can be read once: by one of the whole-body calls, or in pieces with
// `read_some` until it returns 0. A second read is a `.BODY` error. Reading to the end puts the
// connection back in the pool; an error while reading closes it.

// The whole body as text, in memory from the context allocator (release it with `free`). A body
// longer than the request's `max_response_size` is a `.TOO_LARGE` error and is not read.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     text, error := read_text(*response);
//     defer free(text);
//     assert(error.kind == .NONE && text == "hello");
// }
// ```
read_text :: (response: *Client_Response) -> string, Client_Error {
    bytes, error := read_bytes(response);

    return string.{ bytes.count, bytes.data }, error;
}

// The whole body, in memory from the context allocator (release it with `free`).
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     bytes, error := read_bytes(*response);
//     defer free(bytes.data);
//     assert(error.kind == .NONE && bytes.count == 5);
// }
// ```
read_bytes :: (response: *Client_Response) -> [] u8, Client_Error {
    source, error := readable(response);

    if error.kind != .NONE return .[], error;

    data: [..] u8;

    if source.has_stored {
        data = take_stored(source);
    } else {
        source.reading = true;
        defer source.reading = false;

        error = read_all(source, *data);

        if error.kind != .NONE {
            array_reset(*data);

            return .[], error;
        }
    }

    source.done = true;

    return .{ data.count, data.data }, .{};
}

// The body decoded as a `T` (whatever the status: check `response.status` first). It is
// `Io.read_json` over the response's body, so the body is decoded as it arrives; the limit of
// `max_response_size` and the read-once rule are the same as for `read_text`. Strings in the
// value are from the context allocator; `free` releases them.
//
// ```jai,skip_on(wasm)
// #import "Extensions/Json";
//
// User :: struct {
//     id: int;
//     name: string;
// }
//
// ada :: () -> User {
//     return .{ id = 1, name = "Ada" };
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/user", ada);
//
//     api := test_client(*app);
//     response, _ := get(api, "/user");
//     defer close(*response);
//
//     user, error := read_json(*response, User);
//     assert(error.kind == .NONE);
//     defer free_json(*user);
//
//     assert(user.id == 1 && user.name == "Ada");
// }
// ```
read_json :: (response: *Client_Response, $T: Type) -> T, Client_Error {
    status := response.status;
    source, error := readable(response);

    if error.kind != .NONE return .{}, error;

    if source.has_stored == false && source.kind == .LENGTH && source.length > source.max_size {
        drop_connection(source);

        source.failed = true;

        return .{}, client_error(.TOO_LARGE, .NONE, tprint("the body is % bytes, more than the limit of % (max_response_size)", source.length, source.max_size));
    }

    body := Body_Reader.{ response = response, source = source };

    value, failure := Io.read_json(Io.Reader.{ *body, body_read_proc, null, null }, T);

    source.streamed = false;

    if body.failure.kind != .NONE {

        return .{}, body.failure;
    }

    if failure.kind != .NONE {
        failed := Client_Error.{ kind = .DECODE, status = status };

        failed.message = "the response is not the JSON expected";
        failed.json = failure;
        failed.json.message = copy_string(failure.message,, temp);
        failed.json.path = copy_string(failure.path,, temp);

        return .{}, failed;
    }

    return value, .{};
}

// The body of a response as an `Io.Reader`, for `read_json`: each read is a `read_some` that stops
// at the request's `max_response_size` and keeps the client error it ran into, which the reader
// can only report as an `Io_Error`.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     reader := Body_Reader.{ response = *response, source = response.source };
//     buffer: [16] u8;
//
//     count, _ := body_read_proc(*reader, buffer);
//     assert(count == 5 && reader.total == 5);
//     assert(reader.failure.kind == .NONE);
// }
// ```
Body_Reader :: struct {
    response: *Client_Response;
    source: *Body_Source;
    total: int;
    failure: Client_Error;
}

// The `Io.Reader` read procedure over a response body: it reads through `read_some`, stops at the request's
// `max_response_size`, and keeps the client error it ran into in the `Body_Reader` (it can report only an `Io_Error`).
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//     response, _ := get(api, "/hello");
//     defer close(*response);
//
//     reader := Body_Reader.{ response = *response, source = response.source };
//     buffer: [16] u8;
//
//     count, error := body_read_proc(*reader, buffer);
//     assert(error == .NONE && string.{ count, buffer.data } == "hello");
//
//     count, error = body_read_proc(*reader, buffer); // the end of the body
//     assert(error == .NONE && count == 0);
// }
// ```
body_read_proc :: (data: *void, buffer: [] u8) -> s64, Io.Io_Error {
    body := cast(*Body_Reader) data;

    count, error := read_some(body.response, buffer);

    if error.kind != .NONE {
        body.failure = error;

        return 0, .OTHER;
    }

    body.total += count;

    if body.total > body.source.max_size {
        drop_connection(body.source);

        body.source.failed = true;
        body.failure = client_error(.TOO_LARGE, .NONE, tprint("the body is longer than the limit of % bytes (max_response_size)", body.source.max_size));

        return 0, .OTHER;
    }

    return count, .NONE;
}

// Reads the next part of the body into `buffer` and returns how many bytes it wrote: at least one
// while there is more, then 0 once the body has ended (and on every call after that). It waits
// for data when none has arrived. For a body that should not be held in memory:
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/", hello);
//
//     api := test_client(*app);
//     response, _ := get(api, "/");
//     defer close(*response);
//
//     buffer: [4] u8;
//     total := 0;
//
//     while true {
//         count, error := read_some(*response, buffer);
//         if error.kind != .NONE || count == 0 break;
//         total += count;
//     }
//
//     assert(total == 5);
// }
// ```
//
// The request's `max_response_size` does not apply: the caller decides when to stop (and `free`
// the response to give up).
read_some :: (response: *Client_Response, buffer: [] u8) -> int, Client_Error {
    existing := response.source;

    if existing && existing.done && existing.streamed return 0, .{};

    source, error := readable(response);

    if error.kind != .NONE return 0, error;

    source.streamed = true;

    if buffer.count == 0 return 0, .{};

    if source.has_stored {
        count := min(buffer.count, source.stored.count - source.stored_at);

        memcpy(buffer.data, source.stored.data + source.stored_at, count);
        note_sample(source, .{ count, source.stored.data + source.stored_at });

        source.stored_at += count;

        if source.stored_at >= source.stored.count {
            array_reset(*source.stored);

            source.stored_at = 0;
            source.has_stored = false;
            source.done = true;
        }

        return count, .{};
    }

    source.reading = true;
    defer source.reading = false;

    eof, failure := fill_pending(source);

    if failure.kind != .NONE return 0, fail_source(source, failure);

    if eof {
        source.done = true;

        return 0, .{};
    }

    count := min(buffer.count, source.pending.count);

    memcpy(buffer.data, source.pending.data, count);
    note_sample(source, .{ count, source.pending.data });

    source.pending = advance(source.pending, count);

    // A body of known length ends with its last byte: put the connection back now, not on the
    // next call.
    if source.pending.count == 0 && source.kind == .LENGTH && source.received >= source.length {
        fill_pending(source);
    }

    return count, .{};
}

// A non-2xx response as an error, for code that treats those as failures: `.NONE` for a 2xx. The
// error carries `status`, `title` and `message` (from an RFC 9457 problem body, the kind the
// server sends, when there is one) and the `body` text, so this reads the body. The strings of the
// error live in temporary storage.
//
// ```jai,skip_on(wasm)
// main :: () {
//     app: App;
//     defer free(*app);
//
//     api := test_client(*app);
//     response, _ := get(api, "/missing");
//     defer close(*response);
//
//     error := error_for_status(*response);
//
//     assert(error.kind == .STATUS && error.status == 404);
// }
// ```
error_for_status :: (response: *Client_Response) -> Client_Error {
    if response.status >= HTTP_OK && response.status < HTTP_MULTIPLE_CHOICES return .{};

    error: Client_Error;

    error.kind = .STATUS;
    error.status = response.status;
    error.title = status_reason(response.status);

    text, read_error := read_text(response);

    if read_error.kind == .NONE {
        error.body = copy_string(text,, temp);

        free(text);
    }

    content_type, found := header(response, "Content-Type");

    if found && error.body.count && (media_type_is(content_type, "application/problem+json") || media_type_is(content_type, "application/json")) {
        problem, failure := from_json(Problem_Body, error.body);

        if failure.kind == .NONE {
            if problem.detail.count error.message = copy_string(problem.detail,, temp);
            if problem.title.count error.title = copy_string(problem.title,, temp);

            free_json(*problem);
        }
    }

    if error.message.count == 0 error.message = tprint("the server answered % %", response.status, status_reason(response.status));

    return error;
}

// Closes every idle connection of the running scheduler, HTTP/2 ones included (they are also closed when it
// ends). It returns once they are closed, so a TLS config they used may be freed after it.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         close_idle_connections(); // nothing is pooled yet: nothing to close
//         assert(http_statistics().idle_connections == 0);
//     });
// }
// ```
close_idle_connections :: () {
    pool := client_pool();

    while pool.idle.count drop_entry(pool, pool.idle.count - 1);

    h2_close_idle(pool);
}

// Frees a client TLS config that connections were made with. It closes every pooled connection that uses the
// config (HTTP/1.1 and HTTP/2, and the `h2`-less copy that a client with `http2 = false` makes of it), forgets
// what the pools knew about the config, then releases it like `Tls.tls_config_free`. Use this instead of
// `Tls.tls_config_free` for a config that was a `client.tls`: a pooled connection closes through its config, and a
// config allocated at the same address later would otherwise be given connections that were made with the old one.
//
// It can be called from any thread. The running scheduler's pool is cleared before it returns; the pools of other
// schedulers are told, and each closes its connections the next time it makes or finishes a request. The config's
// TLS setup stays alive until the last of them has, so a connection another scheduler still holds keeps working
// until then. A scheduler that makes no more requests clears its pool when it ends.
//
// Responses made with the config must be read to the end or closed first, and no request using it may be in
// flight on any scheduler.
//
// ```jai,skip_on(wasm)
// Tls :: #import "Extensions/Tls";
//
// config: Tls.Tls_Config;
// config.alpn = .["h2", "http/1.1"];
// assert(Tls.tls_config_init(*config).kind == .NONE);
//
// api: Client;
// api.tls = *config;
//
// // ... requests with `api`, every response read or closed ...
//
// release_tls_config(*config);
// assert(config.native == null);
// ```
release_tls_config :: (config: *Tls.Tls_Config) {
    notice := New(Release_Notice);

    notice.config = config;
    notice.derived = take_quiet_copy(config);
    notice.setups[0] = Tls.tls_config_detach(config);

    if notice.derived notice.setups[1] = Tls.tls_config_detach(notice.derived);

    // Outside a scheduler no pool exists: a call made there closes its connections when it ends.
    own: *Client_Pool;

    if Io.in_scheduler() own = client_pool();

    pool_registry_lock();

    // The caller's own share counts too, so the notice outlives the loop.
    notice.shares = 1;

    for pool_registry {
        if it == own continue;

        array_add(*it.notices, notice);
        atomic_store(*it.mail, cast(s32) 1);

        notice.shares += 1;
    }

    pool_registry_unlock();

    if own evict_tls_config(own, config, notice.derived);

    settle_notice(notice);
}

// What the running scheduler's pools hold right now, for tests and diagnostics (nothing here is
// needed to use the module). Call it on a scheduler: inside `Io.io_run` or a test client call.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         statistics := http_statistics();
//
//         assert(statistics.open_responses == 0);
//         assert(statistics.read_buffers_in_use == 0);
//         assert(statistics.connections_opened == 0);
//     });
// }
// ```
Http_Statistics :: struct {
    read_buffers_in_use: int; // server read buffers held by connections that are reading a request
    read_buffers_free: int; // read buffers kept for reuse (a connection between requests holds none)
    idle_connections: int; // client connections waiting in the pool, HTTP/2 ones with no stream open included
    connections_opened: int; // client connections opened over the scheduler's life
    open_responses: int; // responses that still hold their connection (body neither read to the end nor closed)
    body_sources_free: int; // response states kept for reuse
    body_buffers_free: int; // response read buffers kept for reuse
    body_sources_created: int; // response states allocated over the scheduler's life
}

// The counts of the running scheduler's pools, for tests and diagnostics. Call it on a scheduler, inside `Io.io_run` or a
// test client call. A program that closes or reads every response to the end shows no open responses.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         statistics := http_statistics();
//
//         assert(statistics.open_responses == 0);
//         assert(statistics.idle_connections == 0);
//     });
// }
// ```
http_statistics :: () -> Http_Statistics {
    statistics: Http_Statistics;

    buffers := read_buffers();
    pool := client_pool();

    statistics.read_buffers_in_use = buffers.held;
    statistics.read_buffers_free = buffers.free.count;
    statistics.idle_connections = pool.idle.count;

    for pool.h2 {
        if it.open_local == 0 && !it.dead statistics.idle_connections += 1;
    }

    statistics.connections_opened = pool.opened;
    statistics.open_responses = pool.open.count;
    statistics.body_sources_free = pool.sources.count;
    statistics.body_buffers_free = pool.buffers.count;
    statistics.body_sources_created = pool.sources_created;

    return statistics;
}

#scope_module

// Closes the pooled connections made with `config` or `derived` and forgets the pool's records of them.
evict_tls_config :: (pool: *Client_Pool, config: *Tls.Tls_Config, derived: *Tls.Tls_Config) {
    // An entry leaves the pool before it closes: a close can wait, and other fibers use the pool meanwhile.
    while true {
        index := -1;

        for pool.idle {
            if tls_matches(it.tls, config, derived) {
                index = it_index;

                break;
            }
        }

        if index < 0 break;

        drop_entry(pool, index);
    }

    h2_close_idle(pool, config, derived);

    for pool.open {
        assert(!tls_matches(it.tls, config, derived), "release_tls_config: read or close every response made with the config first");
    }

    for pool.h2 {
        assert(!tls_matches(it.tls, config, derived), "release_tls_config: a request using the config is still in flight");
    }

    for *pool.http1_only {
        if tls_matches(it.tls, config, derived) it.tls = null;
    }
}

tls_matches :: (candidate: *Tls.Tls_Config, config: *Tls.Tls_Config, derived: *Tls.Tls_Config) -> bool {
    return candidate != null && (candidate == config || candidate == derived);
}

with_json_headers :: (headers: [] Header_Field) -> [] Header_Field {
    list: [..] Header_Field;

    for headers array_add(*list, it,, temp);

    content: Header_Field;

    content.name = "Content-Type";
    content.value = "application/json";
    content.id = .CONTENT_TYPE;

    array_add(*list, content,, temp);

    return list;
}

send_with_json :: (client: *Client, method: Method, url: string, value: $V, headers: [] Header_Field) -> Client_Response, Client_Error {
    request: Client_Request;

    request.method = method;
    request.url = url;
    request.headers = with_json_headers(headers);

    body := to_json(value,, temp);

    request.body = .{ body.count, body.data };

    return send(client, request);
}

Problem_Body :: struct @json(default) {
    title: string;
    detail: string;
}

client_error :: (kind: Client_Error_Kind, io: Io.Io_Error, what: string) -> Client_Error {
    error: Client_Error;

    error.kind = kind;
    error.transport = io;
    error.message = copy_string(what,, temp);

    return error;
}

// A heap copy of the strings of `error`, for one that outlives temporary storage (a failure kept
// for the first read of a body).
retain_error :: (error: Client_Error) -> Client_Error {
    result := error;

    result.message = copy_string(error.message);
    result.title = copy_string(error.title);
    result.body = copy_string(error.body);
    result.json.message = copy_string(error.json.message);
    result.json.path = copy_string(error.json.path);

    return result;
}

// Frees a copy made by `retain_error`.
release_retained :: (error: *Client_Error) {
    free(error.message);
    free(error.title);
    free(error.body);
    free(error.json.message);
    free(error.json.path);

    error.* = .{};
}

// A copy of a retained error in temporary storage, the form a caller receives.
temp_error :: (error: Client_Error) -> Client_Error {
    result := error;

    result.message = copy_string(error.message,, temp);
    result.title = copy_string(error.title,, temp);
    result.body = copy_string(error.body,, temp);
    result.json.message = copy_string(error.json.message,, temp);
    result.json.path = copy_string(error.json.path,, temp);

    return result;
}

// What a call was asked to do, kept for the response that answers it.
Request_Note :: struct {
    method: Method;
    url: string;
    body: [] u8;
}

// A call made with no scheduler running: `send` runs one for it.
Outside_Call :: struct {
    client: *Client;
    request: Client_Request;
    response: Client_Response;
    error: Client_Error;
}

run_outside_call :: (call: *Outside_Call) {
    // The response outlives this scheduler, so its memory must not come from the scheduler's pool.
    client_pool().recycle = false;

    call.response, call.error = send_on_fiber(call.client, call.request);

    // The scheduler ends with this call, and so does the connection: take the body now. A body
    // that cannot be taken is reported by the first read.
    if call.error.kind == .NONE && call.response.source {
        source := call.response.source;

        if !source.has_stored && !source.finished {
            source.reading = true;

            failure := read_all(source, *source.stored);

            source.reading = false;

            if failure.kind != .NONE {
                source.deferred = retain_error(failure);
                source.failed = true;
            } else {
                source.has_stored = true;
            }
        }
    }
}

send_on_fiber :: (client: *Client, request: Client_Request) -> Client_Response, Client_Error {
    note: Request_Note;

    note.method = request.method;
    note.url = request.url;
    note.body = request.body;

    timeout := ifx request.timeout < 0 then client.timeout else request.timeout;
    started := now_ms();

    response: Client_Response;
    error: Client_Error;

    Io.with_deadline(within(timeout), #code {
        response, error = send_following(client, request, note);
    });

    if error.kind != .NONE return build_response(0, error_text(error), .[], note), error;

    // Reading the body is part of the exchange: it shares the request's time.
    if timeout > 0 && response.source response.source.deadline_ms = started + timeout;

    return response, .{};
}

// One exchange plus the redirects it leads to.
send_following :: (client: *Client, request: Client_Request, note: Request_Note) -> Client_Response, Client_Error {
    url_text, problem := absolute_url(client, request.url);

    if problem.kind != .NONE return .{}, problem;

    method := request.method;
    body := request.body;
    headers := with_default_headers(client, request.headers);
    redirects := 0;
    limit := ifx request.max_redirects < 0 then client.max_redirects else request.max_redirects;

    while true {
        response, error := exchange(client, method, url_text, headers, body, request.max_response_size, note);

        if error.kind != .NONE return .{}, error;

        redirect := limit > 0 && (response.status == HTTP_MOVED_PERMANENTLY || response.status == HTTP_FOUND || response.status == HTTP_SEE_OTHER || response.status == HTTP_TEMPORARY_REDIRECT || response.status == HTTP_PERMANENT_REDIRECT);

        location, has_location := header(*response, "Location");

        if !redirect || !has_location return response, .{};

        if redirects >= limit {
            detail := tprint("more than % redirects, the last to %", limit, location);

            close(*response);

            return .{}, client_error(.REDIRECTS, .NONE, detail);
        }

        redirects += 1;

        next := resolve_location(url_text, location);

        if response.status == HTTP_SEE_OTHER || ((response.status == HTTP_MOVED_PERMANENTLY || response.status == HTTP_FOUND) && method == .POST) {
            if method != .HEAD method = .GET;

            body = .{};
        }

        if !same_origin(url_text, next) headers = without_credentials(headers);

        // An answer we are not going to read: drain it if it is short, so its connection is reused.
        close(*response);

        url_text = next;
    }

    return .{}, .{};
}

// `text` as an absolute URL: a relative one is joined to the client's base URL.
absolute_url :: (client: *Client, text: string) -> string, Client_Error {
    if find_index_from_left(text, "://") > 0 return text, .{};

    base := client.base_url;

    if base.count == 0 && client.transport.base base = client.transport.base(client.transport.data);

    if base.count == 0 {
        return "", client_error(.INVALID_URL, .NONE, tprint("`%`: it is not an absolute URL such as http://host/path, and the client has no base_url to join it to", text));
    }

    while base.count > 0 && base[base.count - 1] == #char "/" base.count -= 1;

    if text.count == 0 || text[0] == #char "/" return tprint("%%", base, text), .{};

    return tprint("%/%", base, text), .{};
}

// The request's headers and, for every name it does not set, the client's default.
with_default_headers :: (client: *Client, headers: [] Header_Field) -> [] Header_Field {
    if client.headers.count == 0 return headers;

    list: [..] Header_Field;

    for headers array_add(*list, it,, temp);

    for client.headers {
        _, found := find_header(headers, it.name);

        if !found array_add(*list, it,, temp);
    }

    return list;
}

same_origin :: (a: string, b: string) -> bool {
    first, problem_a := parse_url(a);
    second, problem_b := parse_url(b);

    if problem_a != .NONE || problem_b != .NONE return false;

    return equal_nocase(first.scheme, second.scheme) && equal_nocase(first.host, second.host) && first.port == second.port;
}

without_credentials :: (headers: [] Header_Field) -> [] Header_Field {
    list: [..] Header_Field;

    for headers {
        if equal_nocase(it.name, "Authorization") || equal_nocase(it.name, "Cookie") continue;

        array_add(*list, it,, temp);
    }

    return list;
}

// The URL a `Location` header means, relative to the URL it came with.
resolve_location :: (base: string, location: string) -> string {
    if find_index_from_left(location, "://") > 0 return copy_string(location,, temp);

    url, problem := parse_url(base);

    if problem != .NONE return copy_string(location,, temp);

    origin := tprint("%://%", url.scheme, host_with_port(url));

    if begins_with(location, "//") return tprint("%:%", url.scheme, location);
    if begins_with(location, "/") return tprint("%%", origin, location);

    slash := find_index_from_right(url.path, #char "/");
    directory := slice(url.path, 0, slash + 1);

    return tprint("%%%", origin, directory, location);
}

host_with_port :: (url: Url) -> string {
    host := ifx url.ipv6 then tprint("[%]", url.host) else url.host;

    if url.port == default_port(url) return host;

    return tprint("%:%", host, url.port);
}

// One request on one connection (a pooled one when there is one), and its response head.
exchange :: (client: *Client, method: Method, url_text: string, extra: [] Header_Field, body: [] u8, max_response_size: int, note: Request_Note, upgrade := false) -> Client_Response, Client_Error {
    if method == .OTHER return .{}, client_error(.INVALID_METHOD, .NONE, "the method `.OTHER` cannot be sent: it stands for a method the client has no name for");

    url, problem := parse_url(url_text);

    if problem != .NONE {
        if problem == .UNSUPPORTED_SCHEME {
            return .{}, client_error(.INVALID_URL, .NONE, tprint("`%`: the scheme `%` is not supported, use http or https", url_text, url.scheme));
        }

        what := ifx problem == .NOT_A_URL then "it is not an absolute URL such as http://host/path"
                else ifx problem == .NO_HOST then "it names no host"
                else ifx problem == .BAD_PORT then "the port is not a number up to 65535"
                else "the host is not valid";

        return .{}, client_error(.INVALID_URL, .NONE, tprint("`%`: %", url_text, what));
    }

    headers: [..] Header_Field;

    host_given := false;
    agent_given := false;

    for extra {
        if it.id == .HOST host_given = true;
        if it.id == .USER_AGENT agent_given = true;

        array_add(*headers, it,, temp);
    }

    if !host_given {
        host: Header_Field;

        host.name = "Host";
        host.value = host_with_port(url);
        host.id = .HOST;

        array_add(*headers, host,, temp);
    }

    if !agent_given {
        agent: Header_Field;

        agent.name = "User-Agent";
        agent.value = client.user_agent;
        agent.id = .USER_AGENT;

        array_add(*headers, agent,, temp);
    }

    method_text := method_name(method);

    idempotent := !upgrade && (method == .GET || method == .HEAD || method == .PUT || method == .DELETE || method == .OPTIONS);

    attempt := 0;

    while true {
        conn, stream, reused, error := open_connection(client, url);

        if error.kind != .NONE return .{}, error;

        if conn {
            response, reply_started, failure, retry := converse_h2(client, conn, method, method_text, url, headers, body, max_response_size, note);

            h2_conn_release(conn);

            if failure.kind == .NONE return response, .{};

            // A stream the server refused, or a connection that was going away: another try is safe, as it is for a
            // request that can be repeated when a connection that sat in the pool turns out to be gone.
            if attempt == 0 && !reply_started && (retry || (reused && idempotent && failure.kind == .TRANSPORT)) {
                attempt += 1;

                continue;
            }

            return .{}, failure;
        }

        response, reply_started, failure := converse(client, stream, method, method_text, url, headers, body, max_response_size, note, upgrade);

        if failure.kind == .NONE return response, .{};

        close(stream);

        // A pooled connection the server closed while it sat idle fails before any answer came:
        // that is not the request's fault, so try once more on a fresh connection.
        if reused && !reply_started && idempotent && attempt == 0 && failure.kind == .TRANSPORT {
            attempt += 1;

            continue;
        }

        return .{}, failure;
    }

    return .{}, .{};
}

// Writes the request on `stream` and reads the response up to the end of its head. The body is
// left on the stream, in the response's `source`. `reply_started` says whether any byte of an
// answer arrived.
converse :: (client: *Client, stream: Link, method: Method, method_text: string, url: Url, headers: [] Header_Field, body: [] u8, max_response_size: int, note: Request_Note, upgrade := false) -> Client_Response, reply_started: bool, Client_Error {
    out: [..] u8;

    defer array_reset(*out);

    _, ok := write_request_head(*out, method_text, url.target, headers, body.count);

    if !ok {
        return .{}, false, client_error(.INVALID_URL, .NONE, "a request header is not valid (a bad name or value, or one that sets the framing itself)");
    }

    append_bytes(*out, body.data, body.count);

    _, write_error := Io.write(stream.writer, out);

    if write_error != .NONE return .{}, false, io_failure(write_error, "sending the request");

    source := take_source();
    success := false;

    defer {
        if !success discard_source(source);
    }

    source.stream = stream;
    source.owner = client.transport.data;
    source.max_idle = client.max_idle_per_host;
    source.max_open = client.max_open_responses;
    source.host = copy_string(url.host);
    source.port = url.port;
    source.tls = tls_config_of(client, url);
    source.tls_generation = Tls.tls_config_generation(source.tls);
    source.max_size = max_response_size;

    // The parser does not limit the body: `read_text` and friends do, and `read_some` streams.
    limits: Limits;

    limits.max_body_size = -1;

    init(*source.parser, .RESPONSE, limits);

    source.parser.response_to = method;

    status := 0;
    reason: string;
    headers_list: [..] Header_Field;
    started := false;
    got_head := false;

    defer array_reset(*headers_list);

    while !got_head {
        count, read_error := Io.read(stream.reader, source.buffer);

        if read_error != .NONE return .{}, started, io_failure(read_error, "reading the response");

        if count == 0 {
            return .{}, started, client_error(.TRANSPORT, .END_OF_FILE, "the server closed the connection before the response was complete");
        }

        started = true;

        data: [] u8 = .{ count, source.buffer.data };

        while !got_head {
            used, event := parse(*source.parser, data);

            data = advance(data, used);

            if event.kind == .NEED_MORE break;

            if event.kind == .HEAD {
                if source.parser.head.informational continue;

                status = source.parser.head.status;
                reason = source.parser.head.reason;

                // The head's strings die with the parser's next step: keep copies.
                for source.parser.head.headers array_add(*headers_list, it);

                got_head = true;

                continue;
            }

            if event.kind == .ERROR {
                return .{}, started, client_error(.TRANSPORT, .INVALID, tprint("the response is not valid HTTP: %", source.parser.error.message));
            }

            if event.kind == .SWITCHED {
                return .{}, started, client_error(.TRANSPORT, .INVALID, "the server switched protocols, which the client does not do");
            }
        }

        source.input = data;
    }

    source.kind = source.parser.head.body;
    source.length = source.parser.head.content_length;
    note_codings(source, headers_list);
    source.keep_alive = source.parser.head.keep_alive;
    source.held = true;

    response := build_response(status, reason, headers_list, note);

    response.source = source;

    success = true;

    if upgrade && status == 101 return response, true, .{};

    // No body to wait for (HEAD, 204, 304, Content-Length: 0), or all of it came with the head
    // (a small answer): take it into memory, and the connection is free at once. A response
    // that is dropped unread then costs nothing.
    arrived := source.kind == .NONE || (source.kind == .LENGTH && source.length <= source.input.count && source.length <= source.max_size);

    if arrived {
        failure := read_all(source, *source.stored);

        if failure.kind != .NONE {
            source.deferred = retain_error(failure);
            source.failed = true;
        } else {
            source.has_stored = true;
        }
    }

    // Everything that arrived is in memory (or the read failed): the buffer is not needed.
    if arrived release_buffer(source);

    if source.held register_source(source);

    return response, true, .{};
}

io_failure :: (error: Io.Io_Error, what: string) -> Client_Error {
    if error == .TIMED_OUT || error == .CANCELED {
        return client_error(.TIMED_OUT, error, tprint("timed out while %", what));
    }

    return client_error(.TRANSPORT, error, tprint("%: %", what, error));
}

REQUEST_BODY_KEPT :: 256;

// One allocation for the headers, their text, the reason and the request's summary.
build_response :: (status: int, reason: string, headers: [] Header_Field, note: Request_Note) -> Client_Response {
    kept := min(note.body.count, REQUEST_BODY_KEPT);
    size := headers.count * size_of(Header_Field) + reason.count + note.url.count + kept + 16;

    for headers size += it.name.count + it.value.count;

    memory := cast(*u8) alloc(size);

    response: Client_Response;

    response.status = status;
    response.storage = memory;

    cursor := memory;

    list := cast(*Header_Field) cursor;

    cursor += headers.count * size_of(Header_Field);

    take :: (text: string, cursor: **u8) -> string #expand {
        result: string;

        result.data = cursor.*;
        result.count = text.count;

        memcpy(cursor.*, text.data, text.count);

        cursor.* += text.count;

        return result;
    }

    for headers {
        list[it_index].name = take(it.name, *cursor);
        list[it_index].value = take(it.value, *cursor);
        list[it_index].id = it.id;
    }

    response.headers = .{ headers.count, list };
    response.reason = take(reason, *cursor);
    response.method = note.method;
    response.url = take(note.url, *cursor);
    response.request_body = take(string.{ kept, note.body.data }, *cursor);
    response.request_body_size = note.body.count;

    return response;
}

// The body of a response
//
// A `Body_Source` is what is left of a response once its head is parsed: the connection, the
// parser positioned at the start of the body, and the bytes read past the head. It sits on the
// heap so every copy of the `Client_Response` shares it. It reads through the connection's `Io.Reader`
// procedures only, so it does not care what the connection is.
Body_Source :: struct {
    // The connection, and what it is pooled under.
    stream: Link;
    owner: *void;
    host: string;
    port: u16;
    tls: *Tls.Tls_Config; // null: plain http
    tls_generation: u64;
    max_idle: int; // the owning client's max_idle_per_host
    max_open: int; // the owning client's max_open_responses
    held := false; // the connection is checked out: this body is still on the wire

    // HTTP/2: the stream the body arrives on instead of a connection of its own, and the data
    // block the reader is working through.
    h2: *H2_Stream;
    h2_block: [] u8;
    h2_trailers: Hpack_Block;
    h2_complete: bool;

    parser: Parser;
    kind: Body_Kind;
    length: s64;
    keep_alive: bool;
    buffer: [] u8; // what the stream is read into
    input: [] u8; // the part of it the parser has not seen
    pending: [] u8; // body bytes the parser returned and the reader has not taken
    received: s64; // body bytes the parser has returned
    finished := false; // the parser reached the end of the message

    // The body held in memory (read ahead by an expectation, or by a call outside a scheduler).
    stored: [..] u8;
    stored_at: int;
    has_stored := false;

    // Where the reader is.
    done := false; // the body was handed over completely
    streamed := false; // `read_some` was used
    reading := false; // a read is waiting on the stream
    failed := false; // a read failed: the connection is gone
    deferred: Client_Error; // the failure to report on the first read
    released := false; // closed or evicted before the end
    why: string;

    sample: [..] u8; // the first bytes handed over, for failure messages
    sample_total: int;

    // The scheduler's pool gave it out and takes it back (`take_source`, `discard_source`).
    pooled: bool;

    max_size: int;
    deadline_ms: s64; // an absolute `now_ms()` (0: none)

    // Transfer codings other than plain chunked: the body is collected and decoded before the first read.
    undo: [..] Transfer_Coding;
    undone := false;
    unknown_coding: string; // the first coding that cannot be decoded
}

SAMPLE_KEPT :: 512;

// How much of a body `free` reads and throws away to keep a connection, and for how long.
DRAIN_LIMIT :: 64 * 1024;
DRAIN_TIMEOUT :: 500;

// A response state with a read buffer: recycled ones come from the scheduler's pool. A call made
// outside a scheduler gets new ones every time, since its response outlives the scheduler.
take_source :: () -> *Body_Source {
    pool := client_pool();
    source: *Body_Source;

    if pool.recycle && pool.sources.count > 0 {
        source = pool.sources[pool.sources.count - 1];
        pool.sources.count -= 1;
    } else {
        source = New(Body_Source);
        source.pooled = pool.recycle;

        pool.sources_created += 1;
    }

    if pool.recycle && pool.buffers.count > 0 {
        source.buffer = .{ SOURCE_BUFFER_BYTES, pool.buffers[pool.buffers.count - 1] };
        pool.buffers.count -= 1;
    } else {
        source.buffer = NewArray(SOURCE_BUFFER_BYTES, u8, false);
    }

    return source;
}

// What `read_some` reads the connection into, and the most sources and buffers a scheduler keeps
// for reuse (each).
SOURCE_BUFFER_BYTES :: 16 * 1024;
SOURCES_KEPT :: 64;

// The read buffer is not needed once the body is in memory or the connection is gone: it goes back
// to the scheduler's pool (or is freed, outside a scheduler), so a response that is held but
// already complete costs only its state.
release_buffer :: (source: *Body_Source) {
    if !source.buffer.data return;

    // Nothing may still point into it.
    source.input = .{};
    source.pending = .{};

    if Io.in_scheduler() {
        pool := client_pool();

        if pool.recycle && pool.buffers.count < SOURCES_KEPT {
            array_add(*pool.buffers, source.buffer.data);
            source.buffer = .[];

            return;
        }
    }

    free(source.buffer.data);

    source.buffer = .[];
}

// Frees the memory of a source, or puts it back in the pool; the connection must be released first.
discard_source :: (source: *Body_Source) {
    free(*source.parser);
    release_buffer(source);

    if source.h2_block.data free(source.h2_block.data);

    hpack_block_free(*source.h2_trailers);

    if source.host.count free(source.host.data);

    array_reset(*source.stored);
    array_reset(*source.sample);
    array_reset(*source.undo);

    if source.unknown_coding.count free(source.unknown_coding.data);

    release_retained(*source.deferred);

    // Back to the pool of the scheduler it is released on (any: it is plain memory), unless that
    // is full or there is none, which is the case for a response from a call outside a scheduler.
    if source.pooled && Io.in_scheduler() {
        pool := client_pool();

        if pool.recycle && pool.sources.count < SOURCES_KEPT {
            source.* = .{};
            source.pooled = true;

            array_add(*pool.sources, source);

            return;
        }
    }

    free(source);
}

// The connection is of no further use: close it.
drop_connection :: (source: *Body_Source) {
    if !source.held return;

    if source.h2 {
        h2_source_release(source);

        return;
    }

    unregister_source(source);
    close(source.stream);

    source.held = false;
}

// A read failed: close the connection and remember that.
fail_source :: (source: *Body_Source, error: Client_Error) -> Client_Error {
    drop_connection(source);

    source.failed = true;

    return error;
}

// The body has been received to its end: the connection goes back to the pool when the framing
// allows another request on it.
connection_done :: (source: *Body_Source) {
    if !source.held return;

    if source.h2 {
        h2_source_release(source);

        return;
    }

    unregister_source(source);

    source.held = false;

    if source.keep_alive && source.kind != .UNTIL_CLOSE && source.input.count == 0 {
        checkin(source.owner, source.max_idle, source.host, source.port, source.tls, source.tls_generation, source.stream);
    } else {
        close(source.stream);
    }
}

read_wire :: (source: *Body_Source) -> int, Io.Io_Error {
    remaining := Io.NO_DEADLINE;

    if source.deadline_ms > 0 {
        remaining = source.deadline_ms - now_ms();

        if remaining <= 0 return 0, .TIMED_OUT;
    }

    count: s64;
    error: Io.Io_Error;

    Io.with_deadline(remaining, #code {
        count, error = Io.read(source.stream.reader, source.buffer);
    });

    return count, error;
}

// Makes `source.pending` hold body bytes, reading from the connection when it has none. Returns
// true when the body has ended instead (and the connection has been dealt with). On an error the
// connection is left for the caller to close.
fill_pending :: (source: *Body_Source) -> bool, Client_Error {
    if source.h2 return h2_fill_pending(source);

    while source.pending.count == 0 {
        if source.finished return true, .{};

        used, event := parse(*source.parser, source.input);

        source.input = advance(source.input, used);

        if event.kind == {
            case .BODY;
                source.pending = event.data;
                source.received += event.data.count;

            case .END;
                source.finished = true;

                connection_done(source);

                return true, .{};

            case .NEED_MORE;
                count, read_error := read_wire(source);

                // A body that ends where the connection does cannot tell a TLS peer that left
                // without close_notify from one that said goodbye (browsers and Python's ssl
                // accept it too): the end is the end. Other framings still see the error.
                if read_error == .CONNECTION_RESET && source.kind == .UNTIL_CLOSE && Tls.ended_without_close_notify(source.stream.reader) {
                    read_error = .NONE;
                    count = 0;
                }

                if read_error != .NONE return false, io_failure(read_error, "reading the response body");

                if count == 0 {
                    end := parse_eof(*source.parser);

                    if end.kind != .END {
                        return false, client_error(.TRANSPORT, .END_OF_FILE, "the server closed the connection before the response body was complete");
                    }

                    source.finished = true;

                    connection_done(source);

                    return true, .{};
                }

                source.input = .{ count, source.buffer.data };

            case .ERROR;
                return false, client_error(.TRANSPORT, .INVALID, tprint("the response body is not valid HTTP: %", source.parser.error.message));

            case;
                return false, client_error(.TRANSPORT, .INVALID, "the response body is not valid HTTP: an unexpected message");
        }
    }

    return false, .{};
}

note_sample :: (source: *Body_Source, data: [] u8) {
    source.sample_total += data.count;

    room := SAMPLE_KEPT - source.sample.count;

    if room > 0 append_bytes(*source.sample, data.data, min(room, data.count));
}

// Appends the rest of the body to `into`.
read_all :: (source: *Body_Source, into: *[..] u8) -> Client_Error {
    if source.kind == .LENGTH && source.length - source.received + into.count > source.max_size {
        drop_connection(source);

        source.failed = true;

        return client_error(.TOO_LARGE, .NONE, tprint("the body is % bytes, more than the limit of % (max_response_size)", source.length, source.max_size));
    }

    while true {
        eof, error := fill_pending(source);

        if error.kind != .NONE return fail_source(source, error);

        if eof break;

        if into.count + source.pending.count > source.max_size {
            drop_connection(source);

            source.failed = true;

            return client_error(.TOO_LARGE, .NONE, tprint("the body is longer than the limit of % bytes (max_response_size)", source.max_size));
        }

        append_bytes(into, source.pending.data, source.pending.count);
        note_sample(source, source.pending);

        source.pending = .{};
    }

    return .{};
}

take_stored :: (source: *Body_Source) -> [..] u8 {
    data := source.stored;

    if source.stored_at > 0 {
        memcpy(data.data, data.data + source.stored_at, data.count - source.stored_at);

        data.count -= source.stored_at;
    }

    note_sample(source, .{ data.count, data.data });

    source.stored = [..] u8.{};
    source.stored_at = 0;
    source.has_stored = false;

    return data;
}

// The source if the body can be read, else why not.
readable :: (response: *Client_Response) -> *Body_Source, Client_Error {
    source := response.source;

    if !source {
        return null, client_error(.BODY, .NONE, "the response has no body to read: it was closed, or the request failed");
    }

    if source.deferred.kind != .NONE {
        error := temp_error(source.deferred);

        release_retained(*source.deferred);

        return null, error;
    }

    if source.released return null, client_error(.BODY, .NONE, source.why);

    if source.failed return null, client_error(.BODY, .NONE, "an earlier read of this body failed");

    if source.done return null, client_error(.BODY, .NONE, "the body was already read: a body can be read once");

    if source.undo.count > 0 && !source.undone {
        error := undo_body(source);

        if error.kind != .NONE return null, error;
    }

    return source, .{};
}

// Notes the transfer codings of the response head: anything but plain chunked has to be undone before the body is read.
note_codings :: (source: *Body_Source, headers: [] Header_Field) {
    codings := source.parser.head.codings;

    if codings.count == 0 || (codings.count == 1 && codings[0] == .CHUNKED) return;

    array_add(*source.undo, ..codings);

    unknown := first_unknown_coding(headers);

    if unknown.count > 0 source.unknown_coding = copy_string(unknown);
}

// Reads the whole body, undoes its transfer codings last applied first (RFC 9112 6) and keeps the result as the stored
// body, so every way of reading sees the decoded bytes. The limit counts the decoded size. A coding the client cannot
// decode, or chunked inside another coding, is an error that names it.
undo_body :: (source: *Body_Source) -> Client_Error {
    source.undone = true;

    names: [..] string;

    for source.undo array_add(*names, coding_name(it),, temp);

    list := join(..names, ", ",, temp);

    if source.unknown_coding.count > 0 {
        return fail_source(source, client_error(.DECODE, .NONE, tprint("the response uses the transfer coding `%` (%), which the client cannot decode", source.unknown_coding, list)));
    }

    for source.undo {
        if it == .CHUNKED && it_index != source.undo.count - 1 {
            return fail_source(source, client_error(.DECODE, .NONE, tprint("the response applies chunked before another coding (%), which the client cannot decode", list)));
        }
    }

    if !source.has_stored {
        source.reading = true;

        error := read_all(source, *source.stored);

        source.reading = false;

        if error.kind != .NONE return error;

        source.has_stored = true;
    }

    raw: [] u8 = .{ source.stored.count - source.stored_at, source.stored.data + source.stored_at };

    plain, failure := undo_codings(source.undo, raw, source.max_size);

    if failure.kind != .NONE {
        array_reset(*source.stored);

        source.stored_at = 0;
        source.has_stored = false;

        if failure.kind == .TOO_LARGE {
            return fail_source(source, client_error(.TOO_LARGE, .NONE, tprint("the decoded body is longer than the limit of % bytes (max_response_size)", source.max_size)));
        }

        return fail_source(source, client_error(.DECODE, .NONE, tprint("the response body is not valid data for its transfer codings (%): %", list, failure.message)));
    }

    array_reset(*source.stored);

    source.stored_at = 0;

    array_add(*source.stored, ..plain);
    free(plain.data);

    // What the sample kept is the coded bytes.
    source.sample.count = 0;
    source.sample_total = 0;

    return .{};
}

// The body held in memory without using it up, for the expectations: the same bytes can be
// shown in a failure and read again. The second value says why it is not available.
peek_body :: (response: *Client_Response) -> string, string {
    source := response.source;

    if !source return "", "the response has no body";

    if source.undo.count > 0 && !source.undone && source.deferred.kind == .NONE && !source.released && !source.failed && !source.done {
        error := undo_body(source);

        if error.kind != .NONE return "", error_text(error);
    }

    if source.has_stored return string.{ source.stored.count - source.stored_at, source.stored.data + source.stored_at }, "";

    if source.deferred.kind != .NONE return "", error_text(source.deferred);

    if source.released return "", source.why;

    if source.failed return "", "an earlier read of this body failed";

    if source.done return "", "the body was already read";

    source.reading = true;

    error := read_all(source, *source.stored);

    source.reading = false;

    if error.kind != .NONE {
        return "", error_text(error);
    }

    source.has_stored = true;

    return string.{ source.stored.count, source.stored.data }, "";
}

// Gives up the connection of an unread body: reads and drops a short rest so the connection can
// be pooled, else closes it.
release_source :: (source: *Body_Source) {
    if !source.held return;

    // An HTTP/2 stream has nothing to drain: the rest of the body is cancelled.
    if source.h2 {
        h2_source_release(source);

        return;
    }

    if source.finished || source.kind == .UNTIL_CLOSE || !source.keep_alive || source.failed || (source.kind == .LENGTH && source.length - source.received > DRAIN_LIMIT) {
        drop_connection(source);

        return;
    }

    total := 0;

    source.reading = true;

    Io.with_deadline(DRAIN_TIMEOUT, #code {
        while source.held {
            eof, error := fill_pending(source);

            if error.kind != .NONE {
                break;
            }

            if eof break;

            total += source.pending.count;
            source.pending = .{};

            if total > DRAIN_LIMIT break;
        }
    });

    source.reading = false;

    // Whatever is left over is not worth waiting for.
    drop_connection(source);
}

// A connection held by a response that was neither read nor closed is part of the scheduler's
// list. There is a bounded number of those: the oldest is closed when a new one would pass it.
register_source :: (source: *Body_Source) {
    pool := client_pool();

    array_add(*pool.open, source);

    index := 0;

    while pool.open.count > source.max_open && index < pool.open.count - 1 {
        old := pool.open[index];

        if old.reading {
            index += 1;

            continue;
        }

        drop_connection(old);

        old.released = true;
        old.why = "the connection was closed because too many responses were open at once (the client's max_open_responses): read bodies to the end or close responses";
    }
}

unregister_source :: (source: *Body_Source) {
    pool := client_pool();

    for pool.open {
        if it == source {
            array_ordered_remove_by_index(*pool.open, it_index);

            return;
        }
    }
}

// The connection pool

Pool_Entry :: struct {
    host: string;
    port: u16;
    tls: *Tls.Tls_Config; // null for plain http: a TLS connection is only reused under the same config
    tls_generation: u64; // the setup of `tls` it was made with: a config freed and set up again at the address is another config
    owner: *void; // the transport's data: a connection is only reused by the transport that made it
    stream: Link;
    since: s64;
}

Client_Pool :: struct {
    idle: [..] Pool_Entry;
    opened: int;
    open: [..] *Body_Source; // responses holding a connection, oldest first

    // HTTP/2: the connections (one serves many requests), the origins being connected to, and the ones found to speak HTTP/1.1.
    h2: [..] *H2_Conn;
    h2_capacity: Io.Condition; // peer stream slots changed
    connecting: [..] *H2_Connecting;
    http1_only: [..] H2_Known_Origin;

    // Response bodies' state and read buffers, kept for the next response.
    sources: [..] *Body_Source;
    buffers: [..] *u8;
    sources_created: int;
    recycle := true; // false in the scheduler of a call made outside one

    // Configs released on other schedulers that this pool still has to forget, and whether there are any (read without
    // the registry lock).
    notices: [..] *Release_Notice;
    mail: s32;
}

// A config released with `release_tls_config` while pools of other schedulers may hold connections made with it. The
// pools only compare the pointers; the TLS setups and the `h2`-less copy stay until the last share is settled.
Release_Notice :: struct {
    config: *Tls.Tls_Config;
    derived: *Tls.Tls_Config;
    setups: [2] *void;
    shares: s32;
}

pool_key: s32;

// Every live pool and the lock that guards the list and the pools' `notices`.
pool_registry: [..] *Client_Pool;
pool_registry_flag: s32;

pool_registry_lock :: () {
    while true {
        exchanged, _ := compare_and_swap(*pool_registry_flag, 0, 1);

        if exchanged break;
    }
}

pool_registry_unlock :: () {
    atomic_store(*pool_registry_flag, cast(s32) 0);
}

// Gives up one share of `notice`; the last one frees what the config set up.
settle_notice :: (notice: *Release_Notice) {
    if atomic_add(*notice.shares, -1) != 1 return;

    for notice.setups Tls.tls_detached_free(it);

    if notice.derived {
        kept := notice.derived.alpn.data;

        free(kept);
        free(notice.derived);
    }

    free(notice);
}

// Closes what the pool holds for configs that were released on other schedulers.
drain_notices :: (pool: *Client_Pool) {
    pool_registry_lock();

    taken := pool.notices;

    pool.notices = [..] *Release_Notice.{};
    atomic_store(*pool.mail, cast(s32) 0);

    pool_registry_unlock();

    for taken {
        evict_tls_config(pool, it.config, it.derived);
        settle_notice(it);
    }

    array_free(taken);
}

client_pool :: () -> *Client_Pool {
    pool := cast(*Client_Pool) Io.scheduler_local(*pool_key);

    if pool {
        if atomic_load(*pool.mail) != 0 drain_notices(pool);

        return pool;
    }

    pool = New(Client_Pool);

    pool_registry_lock();
    array_add(*pool_registry, pool);
    pool_registry_unlock();

    Io.set_scheduler_local(*pool_key, pool, drop_pool);

    return pool;
}

drop_pool :: (value: *void) {
    pool := cast(*Client_Pool) value;

    pool_registry_lock();

    for pool_registry if it == pool {
        remove it;

        break;
    }

    taken := pool.notices;

    pool.notices = [..] *Release_Notice.{};

    // The last pool takes the registry's buffer with it.
    if pool_registry.count == 0 array_reset(*pool_registry);

    pool_registry_unlock();

    // Everything this pool holds closes below: its share of each notice is done.
    for taken settle_notice(it);

    array_free(taken);

    for pool.idle {
        close(it.stream, now = true);
        free(it.host.data);
    }

    for pool.h2 h2_conn_release(it);
    for pool.http1_only free(it.host.data);
    for pool.connecting free(it);

    array_reset(*pool.h2);
    array_reset(*pool.http1_only);
    array_reset(*pool.connecting);

    // Responses that were never read or closed lose their connection with the scheduler.
    for pool.open {
        close(it.stream, now = true);

        it.held = false;
        it.released = true;
        it.why = "the scheduler ended before the body was read";
    }

    for pool.sources free(it);
    for pool.buffers free(it);

    array_reset(*pool.idle);
    array_reset(*pool.open);
    array_reset(*pool.sources);
    array_reset(*pool.buffers);
    free(pool);
}

// A connection to the URL's host: an idle one from the pool, or a new one.
checkout :: (client: *Client, url: Url) -> Link, reused: bool, Client_Error {
    pool := client_pool();
    now := now_ms();
    owner := client.transport.data;
    tls := tls_config_of(client, url);
    generation := Tls.tls_config_generation(tls);

    // Newest first; connections that waited too long are closed on the way.
    index := pool.idle.count - 1;

    while index >= 0 {
        entry := pool.idle[index];

        if now - entry.since > client.idle_timeout {
            drop_entry(pool, index);
        } else if entry.owner == owner && entry.port == url.port && entry.tls == tls && entry.tls_generation == generation && entry.host == url.host {
            stream := entry.stream;

            free(entry.host.data);
            array_ordered_remove_by_index(*pool.idle, index);

            return stream, true, .{};
        }

        index -= 1;
    }

    stream: Link;
    error: Io.Io_Error;

    if client.transport.open {
        stream, error = client.transport.open(owner, url);
    } else {
        tcp: Io.Tcp_Stream;

        tcp, error = Io.connect(url.host, url.port);

        if error == .NONE stream = tcp_link(tcp);
    }

    if error != .NONE {
        return .{}, false, io_failure(error, tprint("connecting to %:%", url.host, url.port));
    }

    if url.secure {
        secured, failure := secure_link(client, stream, url);

        if failure.kind != .NONE {
            close(stream);

            return .{}, false, failure;
        }

        stream = secured;
    }

    pool.opened += 1;

    return stream, false, .{};
}

drop_entry :: (pool: *Client_Pool, index: int) {
    entry := pool.idle[index];

    // Out of the pool before closing: a close can wait (io_uring), and other fibers may use the
    // pool meanwhile.
    array_ordered_remove_by_index(*pool.idle, index);
    free(entry.host.data);
    close(entry.stream);
}

checkin :: (owner: *void, max_idle: int, host: string, port: u16, tls: *Tls.Tls_Config, generation: u64, stream: Link) {
    pool := client_pool();

    if max_idle <= 0 {
        close(stream);

        return;
    }

    entry: Pool_Entry;

    entry.host = copy_string(host);
    entry.port = port;
    entry.tls = tls;
    entry.tls_generation = generation;
    entry.owner = owner;
    entry.stream = stream;
    entry.since = now_ms();

    array_add(*pool.idle, entry);

    // Too many for this host: the oldest ones go. They leave the pool before any close, since a
    // close can wait and let other fibers check connections in meanwhile.
    count := 0;

    for pool.idle {
        if it.owner == owner && it.port == port && it.tls == tls && it.tls_generation == generation && it.host == host count += 1;
    }

    excess: [..] Link;
    excess.allocator = temp;

    index := 0;

    while count > max_idle && index < pool.idle.count {
        it := pool.idle[index];

        if it.owner == owner && it.port == port && it.tls == tls && it.tls_generation == generation && it.host == host {
            array_add(*excess, it.stream);
            free(it.host.data);
            array_ordered_remove_by_index(*pool.idle, index);
            count -= 1;
        } else {
            index += 1;
        }
    }

    for excess close(it);
}

// TLS

// The config an `https://` URL's connection is made with (null for plain http): the client's own,
// or the program's default.
tls_config_of :: (client: *Client, url: Url) -> *Tls.Tls_Config {
    if !url.secure return null;

    if client.tls {
        if client.http2 return client.tls;

        return without_h2(client.tls);
    }

    if !client.http2 && default_tls_ready().kind == .NONE return without_h2(*default_tls);

    return *default_tls;
}

// A config of the program's own that never offers `h2`, standing in for `source` while
// the client's `http2` is off. One is made for each config the first time it is used and kept
// for the life of the program; if it cannot be made, `source` is used as it is.
Quiet_Tls :: struct {
    source: *Tls.Tls_Config;
    native: *void;
    copy: *Tls.Tls_Config;
}

quiet_tls: [..] Quiet_Tls;
quiet_tls_lock: s32;

without_h2 :: (source: *Tls.Tls_Config) -> *Tls.Tls_Config {
    offers := false;

    for source.alpn if it == "h2" offers = true;

    if !offers || !source.native return source;

    while true {
        exchanged, _ := compare_and_swap(*quiet_tls_lock, 0, 1);

        if exchanged break;

        Io.sleep(1);
    }

    defer atomic_store(*quiet_tls_lock, cast(s32) 0);

    for quiet_tls {
        if it.source == source && it.native == cast(*void) source.native return it.copy;
    }

    copy := New(Tls.Tls_Config);

    copy.* = source.*;
    copy.native = null;

    kept: [..] string;

    for source.alpn {
        if it != "h2" array_add(*kept, it);
    }

    copy.alpn = kept;

    if Tls.tls_config_init(copy).kind != .NONE return source;

    array_add(*quiet_tls, .{ source, source.native, copy });

    return copy;
}

// Removes and returns the `h2`-less copy `without_h2` made of `source`, or null.
take_quiet_copy :: (source: *Tls.Tls_Config) -> *Tls.Tls_Config {
    while true {
        exchanged, _ := compare_and_swap(*quiet_tls_lock, 0, 1);

        if exchanged break;

        Io.sleep(1);
    }

    defer atomic_store(*quiet_tls_lock, cast(s32) 0);

    for quiet_tls {
        if it.source == source {
            copy := it.copy;

            array_unordered_remove_by_index(*quiet_tls, it_index);

            return copy;
        }
    }

    return null;
}

// The default for clients with no `tls`: system roots, ALPN `http/1.1`. Built once by whichever
// scheduler thread needs it first; the others wait for it.
default_tls: Tls.Tls_Config;
default_tls_error: Tls.Tls_Error;
default_tls_state: s32; // 0: not built, 1: being built, 2: ready, 3: failed

default_tls_ready :: () -> Tls.Tls_Error {
    while true {
        state := atomic_load(*default_tls_state);

        if state == 2 return .{};
        if state == 3 return default_tls_error;

        if state == 0 {
            exchanged, _ := compare_and_swap(*default_tls_state, 0, 1);

            if exchanged {
                default_tls.alpn = ALPN_H2_FIRST;

                default_tls_error = Tls.tls_config_init(*default_tls);

                atomic_store(*default_tls_state, cast(s32) ifx default_tls_error.kind == .NONE then 2 else 3);

                continue;
            }
        }

        Io.sleep(1);
    }

    return .{};
}

// Starts TLS on a new connection: the handshake runs on the calling fiber, under the request's
// deadline. The link it returns replaces `link` (it closes the connection underneath); on a
// failure `link` is still the caller's to close.
secure_link :: (client: *Client, link: Link, url: Url) -> Link, Client_Error {
    config := tls_config_of(client, url);

    if config == *default_tls {
        error := default_tls_ready();

        if error.kind != .NONE return .{}, tls_failure(error, url);
    } else if !config.native {
        return .{}, client_error(.TLS, .NONE, "the client's tls config was not set up: call Tls.tls_config_init on it first");
    }

    stream, error := Tls.tls_connect(config, link.reader, link.writer, url.host);

    if error.kind != .NONE return .{}, tls_failure(error, url);

    secured: Link;

    secured.reader = Tls.reader_of(stream);
    secured.writer = Tls.writer_of(stream);
    secured.peer = link.peer;
    secured.h2 = Tls.alpn_protocol(stream) == "h2";

    if secured.h2 && !client.http2 {
        Tls.close(stream, now = true);

        return .{}, client_error(.TLS, .NONE, "the server chose HTTP/2, which the client's http2 turned off");
    }

    return secured, .{};
}

tls_failure :: (error: Tls.Tls_Error, url: Url) -> Client_Error {
    // A timeout or cancellation is the request's, like any other wait.
    if error.kind == .IO return io_failure(error.io, tprint("the TLS handshake with %:%", url.host, url.port));

    return client_error(.TLS, .NONE, tprint("TLS with %:%: %", url.host, url.port, Tls.error_text(error)));
}

ALPN_H2_FIRST: [2] string : .["h2", "http/1.1"];
