// The client: requests over HTTP/1.1, plain or over TLS, on fibers, with a connection pool per
// scheduler. In a web page the same calls go through `fetch` (client_web.jai): the paragraphs below
// about fibers, pooling, TLS and transports describe the native engine.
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
    // turn a POST into a GET without a body; 307 and 308 repeat the request. `Authorization`,
    // `Proxy-Authorization`, `Cookie` and a `Host` of your own are not sent to another origin (a
    // `cookie_jar` picks its cookies for each host).
    max_redirects := -1;

    // The largest body `read_text`, `read_bytes` and `read_json` accept, in bytes. `read_some`
    // has no limit: it hands the body over in pieces.
    max_response_size := 64 * 1024 * 1024;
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
    UNSUPPORTED; // a web page or WebAssembly cannot do what the request or the client asks (`message` names it)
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

    // The native client only: a browser connects and checks certificates by its own rules.
    #if OS != .WASM {
        transport: Transport;

        // The TLS settings for `https://` URLs; null: trust the system's roots and offer `http/1.1`
        // (a config the client makes once for the whole program). A config of your own must have gone
        // through `Tls.tls_config_init` and must outlive the client's connections.
        tls: *Tls.Tls_Config;

        // Keeps the cookies servers set and sends them back (cookie_jar.jai); null: cookies are
        // ignored. A web page's cookies are the browser's business.
        cookie_jar: *Cookie_Jar;
    }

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

#scope_module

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
    allocator: Allocator; // the caller's, for the response; unset: the context's
}

// Whether `text` starts with `scheme://`. A `://` further in, as in a query, is not a scheme.
has_scheme :: (text: string) -> bool {
    marker := find_index_from_left(text, "://");

    if marker <= 0 return false;

    for 0..marker - 1 {
        c := text[it];
        letter := (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z");
        other := (c >= #char "0" && c <= #char "9") || c == #char "+" || c == #char "-" || c == #char ".";

        if !letter && !(it > 0 && other) return false;
    }

    return true;
}

// `text` as an absolute URL: a relative one is joined to the client's base URL.
absolute_url :: (client: *Client, text: string) -> string, Client_Error {
    if has_scheme(text) return text, .{};

    base := client.base_url;

    #if OS != .WASM {
        if base.count == 0 && client.transport.base base = client.transport.base(client.transport.data);
    }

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

REQUEST_BODY_KEPT :: 256;

// One allocation for the headers, their text, the reason and the request's summary.
build_response :: (status: int, reason: string, headers: [] Header_Field, note: Request_Note) -> Client_Response {
    kept := min(note.body.count, REQUEST_BODY_KEPT);
    size := headers.count * size_of(Header_Field) + reason.count + note.url.count + kept + 16;

    for headers size += it.name.count + it.value.count;

    allocator := ifx note.allocator.proc then note.allocator else context.allocator;
    memory := cast(*u8) alloc(size,, allocator);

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
