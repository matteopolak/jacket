# Http client

`Extensions/Http` holds both halves of HTTP, this client and the [server](http-server.md), over the [codec](http-codec.md). The client runs on fibers, pools connections per scheduler, follows redirects, speaks HTTP/1.1 and HTTP/2, and does `https://` through [Tls](tls.md). The same calls work [in a web page](#in-a-web-page), and `examples/http/client.jai` is a full program that uses it.

The program below talks to a server it starts itself, so it runs without a network. The client never notices, since it's an ordinary HTTP connection to a port on this machine:

```jai
#import "Basic";
#import "Extensions/Http";
Io :: #import "Extensions/Io";
F :: #import "Extensions/File";

Note :: struct {
    id: int;
    title: string;
}

notes: [..] Note;

show :: (id: Path("id", int)) -> Note, Http_Error {
    for notes if it.id == id.value return it, .{};
    return .{}, not_found("no note %", id.value);
}

add :: (body: Json(Note)) -> Response {
    note := Note.{ notes.count + 1, copy_string(body.temporary.title) };
    array_add(*notes, note);
    return created(note, tprint("/notes/%", note.id));
}

app: App;

main :: () {
    get(*app, "/notes/{id}", show);
    post(*app, "/notes", add);
    app.config.address = "127.0.0.1:0";

    Io.io_run(() {
        server, _ := start(*app);
        defer close(*server);

        api: Client;
        api.base_url = server_url(server);

        response, error := post(*api, "/notes", Note.{ title = "buy oats" });
        if error.kind != .NONE { print("%\n", error_text(error)); return; }
        defer close(*response);

        note := read_json(*response, Note);
        print("% % % %\n", response.status, note.id, note.title, header(*response, "Location"));

        missing, _ := get(*api, "/notes/9");
        defer close(*missing);
        refused := error_for_status(*missing);
        print("% %: %\n", refused.kind, refused.status, refused.title);

        one, failure := get_json(tprint("%/notes/1", api.base_url), Note);
        print("% %\n", failure.kind, one.title);

        folder, _ := F.make_temp_dir("notes-");
        defer F.remove_temp_dir(*folder);

        path := F.join(folder.path, "note.json");
        saved := download(tprint("%/notes/1", api.base_url), path, max_size = 1024);
        text, _ := F.read_text(path);
        print("% %\n", saved.kind, text);
    });
}
```

```text
201 1 buy oats /notes/1
STATUS 404: Not Found
NONE buy oats
NONE {"id":1,"title":"buy oats"}
```

## One request, or a client

For a single request there's no client to set up and no response to close: `get_text(url)` returns the body, `get_json(url, T)` decodes it and `download(url, path)` saves it to a file, following redirects and refusing a body over `max_size` (1 GiB). All three report a status outside 2xx as a `.STATUS` error.

A `Client` holds what requests have in common, and its zero value works: TCP, a 30 second timeout and no base URL. Set `base_url` so requests can name just a path, and `set_header` for something every request should carry. The verbs are `get`, `head`, `options`, `delete`, `post`, `put` and `patch`, and passing a struct to `post`, `put` or `patch` sends it as JSON. For anything else, `send(client, .{ method, url, headers, body, ... })` takes it all, with `timeout`, `max_redirects` and `max_response_size` overriding the client's for one request. The client adds `Host`, `User-Agent`, `Content-Length` and, for a struct body, `Content-Type: application/json`, and headers you pass win.

A response arrives once the status and headers are in, so a 404 is a response and not an error, and `error_for_status` turns a status into one when you want it. The body stays on the connection until you read it, once:

- `read_text` and `read_bytes` give the whole body, and `read_json` decodes it. They refuse a body over `max_response_size` (64 MiB).
- `read_some` hands it over in pieces, with no limit.
- A second read is a `.BODY` error.
- `header` looks up one header.

```jai
#import "Basic";
#import "Extensions/Http";

who :: (agent: Header("User-Agent", string), token: Header("X-Token", string)) -> string {
    return tprint("% %", agent.value, token.value);
}

numbers :: () -> Response {
    return stream_response((stream: *Stream, data: *void) {
        for 1..3 send_chunk(stream, tprint("line %\n", it));
    }, null, "text/plain");
}

moved :: () -> Response { return redirect("/who", 301); }

app: App;

main :: () {
    get(*app, "/who", who);
    get(*app, "/numbers", numbers);
    get(*app, "/old", moved);

    api := test_client(*app, .{ follow_redirects = true });
    set_header(api, "X-Token", "abc");

    response, _ := send(api, .{ url = "/old", timeout = 2000 });
    text, _ := read_text(*response);
    print("% %\n", response.status, text);
    close(*response);

    stream, _ := get(api, "/numbers");
    buffer: [4] u8;
    total := 0;
    while true {
        count, error := read_some(*stream, buffer);
        if error.kind != .NONE || count == 0 break;
        total += count;
    }
    _, again := read_text(*stream);
    print("% bytes, then %\n", total, again.kind);
    close(*stream);

    big, _ := send(api, .{ url = "/numbers", max_response_size = 5 });
    _, too_long := read_text(*big);
    print("%\n", too_long.kind);
    close(*big);
}
```

```text
200 jaic-http abc
21 bytes, then BODY
TOO_LARGE
```

`test_client` connects a client to an `App` through a pipe, which is how the server's handlers are [tested](http-server.md#testing). Outside a scheduler, `send` runs one for the call, so the whole body is read inside it.

`Client_Error.kind` is `.TRANSPORT`, `.TIMED_OUT`, `.INVALID_URL`, `.INVALID_METHOD`, `.TLS`, `.REDIRECTS`, `.DECODE`, `.BODY`, `.TOO_LARGE`, `.STATUS`, `.FILE` or `.UNSUPPORTED` (a [web page](#in-a-web-page) only), and `error_text` gives one line for a log. The conventions shared with the other network modules are in the [README](README.md#conventions-of-io-tls-http-and-json).

## Redirects, timeouts and encodings

Up to `max_redirects` (10) redirects with status 301, 302, 303, 307 or 308 are followed. A 303, and a 301 or 302 answering a POST, turn into a GET, and `Authorization` and `Cookie` are dropped when the scheme, host or port changes. A [cookie jar](#cookies) picks its cookies again for each URL. `timeout` covers the whole exchange, redirects and body reads included, and 0 means no limit.

The answer is read while the request body is sent. A server that answers with a status of 300 or more before it has the whole body gets no more of it, and that answer is the result, on a connection that isn't used again.

The default transport tries every address of a host, IPv6 included, and takes whichever family answers first, and a URL may name an IPv6 literal such as `http://[::1]:8080/`.

Transfer codings are decoded however you read the body. A response sent as `Transfer-Encoding: gzip, chunked` (or `deflate` or `x-gzip`) is de-chunked and then decoded last coding first. When the last coding isn't `chunked`, the body ends where the server closes the connection (RFC 9112 6.3) and the connection isn't reused. Such a body is collected before the first read and `max_response_size` counts the decoded bytes, so a small compressed body that expands past it is `.TOO_LARGE`. A coding the client can't decode, chunked inside another coding, or data that isn't in its coding is a `.DECODE` error that names the coding, so you never get undecoded bytes.

A response holds its connection until its body is read or `close(*response)` runs. Small answers are buffered and give the connection back at once, and past `max_open_responses` unread large ones the oldest is closed.

## Cookies

A client ignores cookies until you give it a `Cookie_Jar`. The jar stores the `Set-Cookie` headers of every response, redirects included, and sends them back by the rules of RFC 6265. Free it with `free(*jar)`.

```jai
#import "Basic";
#import "Extensions/Http";

main :: () {
    jar: Cookie_Jar;
    defer free(*jar);

    api: Client;
    api.cookie_jar = *jar;

    // The client does this for each response.
    assert(store_cookie(*jar, "https://www.example.com/login", "id=1; Domain=example.com; Path=/; Secure"));

    assert(cookies_for(*jar, "https://api.example.com/").count == 1);
    assert(cookies_for(*jar, "http://api.example.com/").count == 0);
    assert(cookies_for(*jar, "https://example.org/").count == 0);
}
```

- A cookie without `Domain` goes back only to the host that set it.
- A `Domain` that does not cover that host is refused.
- `Path`, `Max-Age` and `Expires` are honoured.
- A `Secure` cookie goes over HTTPS, and over HTTP only to `localhost`, `127.0.0.1` or `::1`.
- A plain HTTP response can't set a `Secure` cookie or replace one.
- A request with its own `Cookie` header is sent as written.
- The jar keeps at most 50 cookies for a domain and 3000 in all.
- The jar is not synchronized, so use it from one thread.

There is no public suffix list. A `Domain` of one label, such as `com`, is refused. A shared suffix of two labels, such as `co.uk`, is not recognized. Don't share a jar between sites under such a suffix that don't trust each other.

`SameSite` is a rule for browsers, so the jar ignores it. In a web page the browser keeps the cookies and there is no `cookie_jar`.

## The pool

The pool belongs to a scheduler. A request takes the newest idle connection with the same scheme, host, port and TLS configuration. A pooled connection that turns out to be dead is retried once, only for idempotent methods and only if no byte of the answer had arrived.

## HTTPS and HTTP/2

`https://` runs TLS over whatever link the transport returns. By default the system's root certificates are used, the host name is checked and `h2` and `http/1.1` are offered through ALPN. Point `client.tls` at your own `Tls_Config` to change that, in which case HTTP/2 is offered only if its `alpn` lists `h2`, and `client.http2 = false` stops it being offered at all. `Client_Response.http2` says which protocol answered. A peer that closes without close_notify ends a body that is read until close normally, while a body cut off short of its stated size is `.TRANSPORT`. Linking a program natively needs the mbedTLS library, which release archives ship (see [Tls](tls.md)).

When the server picks `h2`, requests to one origin share a connection as concurrent streams, and another opens when the server's `MAX_CONCURRENT_STREAMS` is reached. The API, redirects, timeouts and streaming are the same as with HTTP/1.1. `send` retries once a stream the server refused (`REFUSED_STREAM` or GOAWAY), but `open_http2_exchange`, which gRPC uses, never replays and reports the refusal through `exchange_terminal`. Cleartext h2c and server push aren't supported, and the client sends `ENABLE_PUSH=0`.

Free a `client.tls` configuration of your own with `release_tls_config(*config)`, not `Tls.tls_config_free`, since the former first closes the idle pooled connections that were made with it. Close or read every response first and let requests using it finish on every scheduler. It may be called from any thread: the running scheduler's pool is cleared at once, others close theirs the next time they make or finish a request or when the scheduler ends, and the TLS setup is freed after the last of them. Pooled connections are keyed by the configuration's address and `Tls.tls_config_generation`, so after switching `client.tls` the old configuration's idle connections stay until they time out or it is released.

## Protocol upgrades

`client_upgrade(*client, absolute_http_url, headers)` performs one GET that switches protocols, on the calling Io fiber, offering only HTTP/1.1, without redirects or replay:

```jai fragment
upgrade, error := client_upgrade(*api, url, headers);
```

You supply the `Upgrade` and `Connection` headers, and a successful response must choose one of the offered protocols and contain `Connection: upgrade`. The connection leaves HTTP at once, with any bytes that arrived with the response head, and never goes back to the pool. `close(*upgrade)` releases the reply, closes the link and frees `pending` (zero a field you've taken out). On failure no link is returned and `upgrade.response` holds the reply. Wrap the call in `Io.with_deadline` to bound the handshake, and have the protocol check its own response headers, as [WebSocket](websocket.md) does.

## In a web page

A program built for the web, or run in the playground, calls the same procedures with the same result types, and each request is a `fetch`. A call suspends the program until the browser answers, so one request is in flight at a time, and `close` cancels what is left of a response. `read_some` takes the body as the browser receives it, `timeout` covers the whole exchange, and `max_response_size` counts decoded bytes. The other server must allow the page's origin (CORS), by sending `Access-Control-Allow-Origin` (and for a preflight `Access-Control-Allow-Methods` and `-Headers`), and a refusal looks like a network failure: `.TRANSPORT`, with the reason only in the browser's console. The server stays native.

A page that `jacket build --target web` writes offers HTTP, as do the playground and the examples in these docs, and none of them sends cookies, HTTP authentication or a referrer. A page you write yourself passes `http: {}` or `http: { credentials: "same-origin" }` to the [host](../../crates/jai-wasm/js/README.md). Without it, without a browser with JSPI, or under WASI, every request is `.UNSUPPORTED`.

What a browser cannot do is a `.UNSUPPORTED` error whose message names it, or doesn't compile, and is never ignored:

| Asked for | In a web page |
| --- | --- |
| A header the browser owns: `Accept-Charset`, `Accept-Encoding`, `Access-Control-Request-*`, `Connection`, `Content-Length`, `Cookie`, `Cookie2`, `Date`, `DNT`, `Expect`, `Host`, `Keep-Alive`, `Origin`, `Referer`, `Set-Cookie`, `TE`, `Trailer`, `Transfer-Encoding`, `Upgrade`, `User-Agent`, `Via`, `Proxy-*`, `Sec-*`, or a method override naming `CONNECT`, `TRACE` or `TRACK` | `.UNSUPPORTED` |
| `client.user_agent`, `http2 = false`, `max_idle_per_host`, `idle_timeout`, `max_open_responses` | `.UNSUPPORTED` when not left as they are |
| `client.tls`, `client.transport`, `release_tls_config`, `http_statistics`, `test_client` | not declared, so the program doesn't compile |
| `client_upgrade` | `.UNSUPPORTED` |
| `max_redirects` other than 0 or the default 10 | `.UNSUPPORTED`; the browser follows redirects itself, up to 20 |
| `max_redirects = 0` and the server redirects | `.UNSUPPORTED`, since a page can't read a redirect |
| A body with `GET` or `HEAD` | `.UNSUPPORTED` |
| Trailers | `response_trailers` reports none, and `complete` is false |
| Response headers | another origin shows only those CORS allows, repeated names are joined with `, ` and `Set-Cookie` is never shown |
| `reason` and `http2` | the reason may be empty and `http2` is false |

A level editor covers both sides with one program: natively it writes the scene into the project with [File](file.md), in a browser it posts the scene to the server that does, and [Storage](storage.md) remembers what was open in either:

```jai
#import "Basic";
#import "Extensions/Http";
#import "Extensions/Json";
Files :: #import "Extensions/File";
Storage :: #import "Extensions/Storage"(NAME = "level-editor");

Scene :: struct {
    name: string;
    tiles: int;
}

save_scene :: (scene: Scene) -> bool {
    #if OS == .WASM {
        api: Client;
        api.base_url = "http://localhost:8000";
        response, error := post(*api, "/scenes", scene);
        defer close(*response);
        return error.kind == .NONE && error_for_status(*response).kind == .NONE;
    } else {
        return !Files.failed(Files.write_all("scene.json", cast([] u8) to_json(scene)));
    }
}

main :: () {
    scene := Scene.{ "cave", 64 };
    print("saved %\n", save_scene(scene));

    error := Storage.save("last-scene", cast([] u8) scene.name);
    name, loaded := Storage.load("last-scene");
    print("% % %\n", error, loaded, cast(string) name);

    Storage.delete("last-scene");
    #if OS != .WASM Files.remove_tree("scene.json");
}
```

```text
saved true
NONE NONE cave
```
