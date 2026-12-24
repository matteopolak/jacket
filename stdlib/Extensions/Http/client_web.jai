// The client in a web page: each request is a `fetch` the page's host functions run
// (crates/jai-wasm/js), and a call suspends the program until the browser answers. There are no
// fibers, so one request is in flight at a time, and `close` is how a response is cancelled. The
// browser follows redirects, pools connections, checks certificates and chooses HTTP/1.1, 2 or 3
// itself; a request or a client that asks for something else is a `.UNSUPPORTED` error.

// What `client_upgrade` returns. A web page cannot upgrade a connection, so it never holds one.
//
// ```jai
// upgrade: Client_Upgrade;
// close(*upgrade);
// ```
Client_Upgrade :: struct {
    response: Client_Response;
    pending: [] u8;
}

// A web page cannot upgrade a connection: the error is always `.UNSUPPORTED`.
//
// ```jai
// api: Client;
// _, error := client_upgrade(*api, "http://localhost/", .[]);
// assert(error.kind != .NONE);
// ```
client_upgrade :: (client: *Client, url_text: string, headers: [] Header_Field) -> Client_Upgrade, Client_Error {
    return .{}, unsupported("a web page cannot upgrade a connection");
}

// Releases what `client_upgrade` returned.
//
// ```jai
// upgrade: Client_Upgrade;
// close(*upgrade);
// ```
close :: (upgrade: *Client_Upgrade) {
    close(*upgrade.response);
}

// Releases a response: its request, which is cancelled when the body has not been read to the end,
// and its memory. Safe to call at any time and more than once.
close :: (response: *Client_Response) {
    if response.source {
        finish(response.source);
        free(response.source);
    }

    if response.storage free(response.storage);

    response.* = .{};
}

// Releases the default headers `client` holds; it may be used again.
free :: (client: *Client) {
    for client.headers {
        free(it.name.data);
        free(it.value.data);
    }

    array_reset(*client.headers);
    client.* = .{};
}

// A browser shows no trailers, so there are never any and `complete` is false.
response_trailers :: (response: *Client_Response) -> fields: [] Header_Field, complete: bool {
    return .[], false;
}

// The browser owns its connections: there are none here to close.
close_idle_connections :: () {}

// As natively: sends `request` and returns once the status line and headers have arrived.
send :: (client: *Client, request: Client_Request) -> Client_Response, Client_Error {
    note: Request_Note;
    note.method = request.method;
    note.url = request.url;
    note.body = request.body;

    response, error := exchange(client, request, note);

    if error.kind != .NONE return build_response(0, error_text(error), .[], note), error;

    return response, .{};
}

// The whole body, in memory from the context allocator (release it with `free`).
read_bytes :: (response: *Client_Response) -> [] u8, Client_Error {
    source, error := readable(response);

    if error.kind != .NONE return .[], error;

    data: [..] u8;

    while true {
        if data.allocated - data.count < CHUNK_BYTES / 4 {
            array_reserve(*data, max(data.allocated * 2, CHUNK_BYTES));
        }

        count, failure := pull(source, .{ data.allocated - data.count, data.data + data.count });

        if failure.kind != .NONE {
            array_reset(*data);

            return .[], failure;
        }

        if count == 0 break;

        data.count += count;

        if data.count > source.max_size {
            array_reset(*data);

            return .[], too_large(source);
        }
    }

    return .{ data.count, data.data }, .{};
}

// The body decoded as a `T`, as it arrives. The limit and the read-once rule are those of `read_text`.
read_json :: (response: *Client_Response, $T: Type) -> T, Client_Error {
    status := response.status;
    source, error := readable(response);

    if error.kind != .NONE return .{}, error;

    body := Json_Body.{ source = source };

    value, failure := from_json(T, Json_Source.{ *body, json_fill });

    // What the decoder did not need is not read: the body counts as read.
    finish(source);

    if body.failure.kind != .NONE return .{}, body.failure;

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

// The next part of the body: at least one byte while there is more, then 0.
read_some :: (response: *Client_Response, buffer: [] u8) -> int, Client_Error {
    existing := response.source;

    if existing && existing.done && existing.streamed return 0, .{};

    source, error := readable(response);

    if error.kind != .NONE return 0, error;

    source.streamed = true;

    if buffer.count == 0 return 0, .{};

    count, failure := pull(source, buffer);

    return count, failure;
}

#scope_module

CHUNK_BYTES :: 64 * 1024;

// The body of a response: the page's handle on it, 0 once the page has been told to drop it.
Body_Source :: struct {
    handle: s64;
    max_size: int;
    total: int;
    done: bool;
    failed: bool;
    streamed: bool;
}

#scope_file

Json_Body :: struct {
    source: *Body_Source;
    failure: Client_Error;
}

json_fill :: (data: *void, buffer: [] u8) -> s64, string {
    body := cast(*Json_Body) data;
    count, error := pull(body.source, buffer);

    if error.kind == .NONE && body.source.total > body.source.max_size error = too_large(body.source);

    if error.kind != .NONE {
        body.failure = error;

        return 0, "reading the body failed";
    }

    return count, "";
}

readable :: (response: *Client_Response) -> *Body_Source, Client_Error {
    source := response.source;

    if !source return null, client_error(.BODY, .NONE, "the response has no body to read: it was closed, or the request failed");
    if source.failed return null, client_error(.BODY, .NONE, "an earlier read of this body failed");
    if source.done return null, client_error(.BODY, .NONE, "the body was already read: a body can be read once");

    return source, .{};
}

pull :: (source: *Body_Source, buffer: [] u8) -> int, Client_Error {
    if source.done return 0, .{};

    count := jai_http_read(source.handle, buffer.data, cast(u64) buffer.count);

    if count < 0 {
        error := host_error(count);

        source.failed = true;
        finish(source);

        return 0, error;
    }

    if count == 0 finish(source);

    source.total += count;

    return count, .{};
}

too_large :: (source: *Body_Source) -> Client_Error {
    source.failed = true;
    finish(source);

    return client_error(.TOO_LARGE, .NONE, tprint("the body is longer than the limit of % bytes (max_response_size)", source.max_size));
}

// Ends the request: the page cancels what is left of it and forgets the handle.
finish :: (source: *Body_Source) {
    source.done = true;

    if source.handle jai_http_close(source.handle);

    source.handle = 0;
}

exchange :: (client: *Client, request: Client_Request, note: Request_Note) -> Client_Response, Client_Error {
    if request.method == .OTHER return .{}, client_error(.INVALID_METHOD, .NONE, "the method `.OTHER` cannot be sent: it stands for a method the client has no name for");

    url_text, problem := absolute_url(client, request.url);

    if problem.kind != .NONE return .{}, problem;

    _, invalid := parse_url(url_text);

    if invalid != .NONE return .{}, client_error(.INVALID_URL, .NONE, tprint("`%` is not an http:// or https:// URL", url_text));

    refused := refusal(client, request);

    if refused.kind != .NONE return .{}, refused;

    if !provides("jai_host_provides") return .{}, unsupported("this WebAssembly host has no HTTP: the client needs a web page");
    if !provides("jai_http_open") return .{}, unsupported("this page does not offer HTTP: pass `http: {}` to createEngine or instantiateProgram (the browser also needs WebAssembly.Suspending)");

    headers := with_default_headers(client, request.headers);
    builder: String_Builder;
    builder.allocator = temp;

    for headers {
        append(*builder, it.name);
        append(*builder, "\0");
        append(*builder, it.value);
        append(*builder, "\0");
    }

    head := builder_to_string(*builder,, temp);
    method := method_name(request.method);
    timeout := ifx request.timeout < 0 then client.timeout else request.timeout;
    follow := redirect_limit(client, request) > 0;

    handle := jai_http_open(method.data, cast(u64) method.count, url_text.data, cast(u64) url_text.count, head.data, cast(u64) head.count, request.body.data, cast(u64) request.body.count, timeout, xx follow);

    if handle <= 0 return .{}, host_error(handle);

    response := read_head(handle, note);

    source := New(Body_Source);
    source.handle = handle;
    source.max_size = request.max_response_size;
    response.source = source;

    return response, .{};
}

// The status, reason and headers behind `handle`: NUL-terminated reason, then names and values.
read_head :: (handle: s64, note: Request_Note) -> Client_Response {
    size := jai_http_head_size(handle);
    bytes := NewArray(size, u8, initialize = false,, temp);

    jai_http_head(handle, bytes.data, cast(u64) bytes.count);

    parts: [..] string;
    parts.allocator = temp;
    start := 0;

    for bytes {
        if it != 0 continue;

        array_add(*parts, .{ it_index - start, bytes.data + start });
        start = it_index + 1;
    }

    headers: [..] Header_Field;
    headers.allocator = temp;
    reason := ifx parts.count then parts[0] else "";

    for i: 0..(parts.count - 1) / 2 - 1 {
        field: Header_Field;
        field.name = parts[1 + i * 2];
        field.value = parts[2 + i * 2];
        field.id = lookup_header_name(field.name);
        array_add(*headers, field);
    }

    return build_response(jai_http_status(handle), reason, headers, note);
}

redirect_limit :: (client: *Client, request: Client_Request) -> int {
    return ifx request.max_redirects < 0 then client.max_redirects else request.max_redirects;
}

// What in this request or client a browser cannot do, or `.NONE`.
refusal :: (client: *Client, request: Client_Request) -> Client_Error {
    defaults: Client;

    if client.user_agent != defaults.user_agent return unsupported("a browser sends its own User-Agent: `user_agent` cannot be set");
    if client.http2 != defaults.http2 return unsupported("a browser chooses the HTTP version: `http2` cannot be turned off");

    if client.max_idle_per_host != defaults.max_idle_per_host || client.idle_timeout != defaults.idle_timeout || client.max_open_responses != defaults.max_open_responses {
        return unsupported("a browser pools its own connections: `max_idle_per_host`, `idle_timeout` and `max_open_responses` cannot be set");
    }

    limit := redirect_limit(client, request);

    if limit != 0 && limit != defaults.max_redirects {
        return unsupported("a browser follows up to 20 redirects by itself: `max_redirects` can only be 0 or left as it is");
    }

    if (request.method == .GET || request.method == .HEAD) && request.body.count {
        return unsupported("a browser cannot send a body with GET or HEAD");
    }

    for request.headers {
        error := header_refusal(it);
        if error.kind != .NONE return error;
    }

    for client.headers {
        error := header_refusal(it);
        if error.kind != .NONE return error;
    }

    return .{};
}

// The request headers a browser drops or overwrites (the Fetch standard's forbidden names, and User-Agent).
FORBIDDEN_HEADERS :: string.[
    "Accept-Charset", "Accept-Encoding", "Access-Control-Request-Headers", "Access-Control-Request-Method",
    "Access-Control-Request-Private-Network", "Connection", "Content-Length", "Cookie", "Cookie2", "Date", "DNT",
    "Expect", "Host", "Keep-Alive", "Origin", "Referer", "Set-Cookie", "TE", "Trailer", "Transfer-Encoding",
    "Upgrade", "User-Agent", "Via",
];

header_refusal :: (field: Header_Field) -> Client_Error {
    forbidden := false;

    for FORBIDDEN_HEADERS if equal_nocase(it, field.name) forbidden = true;

    if begins_with_nocase(field.name, "Proxy-") || begins_with_nocase(field.name, "Sec-") forbidden = true;

    if equal_nocase(field.name, "X-HTTP-Method") || equal_nocase(field.name, "X-HTTP-Method-Override") || equal_nocase(field.name, "X-Method-Override") {
        if has_token(field.value, "CONNECT") || has_token(field.value, "TRACE") || has_token(field.value, "TRACK") forbidden = true;
    }

    if !forbidden return .{};

    return unsupported(tprint("a browser does not let a page set the `%` header", field.name));
}

unsupported :: (what: string) -> Client_Error {
    return client_error(.UNSUPPORTED, .NONE, what);
}

// The error a negative result of the page stands for, with the text it kept.
host_error :: (result: s64) -> Client_Error {
    buffer: [512] u8;
    count := jai_http_error(buffer.data, cast(u64) buffer.count);
    text := string.{ cast(int) count, buffer.data };
    kind := Client_Error_Kind.TRANSPORT;

    if -result > 0 && -result <= cast(s64) Client_Error_Kind.UNSUPPORTED kind = cast(Client_Error_Kind) -result;

    transport := Io.Io_Error.NONE;

    if kind == .TRANSPORT transport = .OTHER;
    if kind == .TIMED_OUT transport = .TIMED_OUT;

    return client_error(kind, transport, text);
}

provides :: (procedure: string) -> bool {
    return jai_host_provides(procedure.data, cast(u64) procedure.count) != 0;
}

jai_host_provides :: Wasm_Host.jai_host_provides;
jai_http_open :: Wasm_Host.jai_http_open;
jai_http_status :: Wasm_Host.jai_http_status;
jai_http_head_size :: Wasm_Host.jai_http_head_size;
jai_http_head :: Wasm_Host.jai_http_head;
jai_http_read :: Wasm_Host.jai_http_read;
jai_http_error :: Wasm_Host.jai_http_error;
jai_http_close :: Wasm_Host.jai_http_close;
