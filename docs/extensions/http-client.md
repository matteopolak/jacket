# Http client

An HTTP/1.1 client for fibers, with a per-scheduler connection pool, timeouts, redirects and `https://` (over [Tls](tls.md)). A request returns a response that holds the status and headers; the body stays on the connection and you read it from the response.

The client shares `#import "Extensions/Http"` with the [server](http-server.md) and [codec](http-codec.md) and is not available on wasm. Shared rules are in the [README](README.md#conventions-of-io-tls-http-and-json). `examples/http/client.jai` is a full program.

For one request, `get_text` and `get_json` need no client and no response to free. A status outside 2xx is a `.STATUS` error:

```jai
text, error := get_text("https://example.com/hello");
defer free(text);

user, error2 := get_json("https://example.com/users/1", User);
```

A `Client` holds what requests share:

```jai
api: Client;                                   // zeroed works: TCP, 30 s, no base URL
api.base_url = "http://localhost:8080";

response, error := get(*api, "/users/1");
if error.kind != .NONE { print("%\n", error_text(error)); return; }
defer close(*response);

if response.status != 200 return;              // a 404 is a response, not an error
user, error2 := read_json(*response, User);    // the body, once
free(*user, Json_Decoded);

created := post(*api, "/users", New_User.{ name = "Ada" });   // struct body is sent as JSON
```

## Requests

Send a request with `send(client, .{ method, url, headers, body, timeout, ... })`, or with a verb: `get`, `head`, `options`, `delete`, `post`, `put` or `patch`.

- The client adds `Host`, `User-Agent`, `Content-Length`, and `Content-Type: application/json` for a value body. Headers you pass win.
- `timeout` is 30 s by default, and 0 means none. It covers the whole exchange, redirects and body reads included.
- Outside a scheduler, `send` runs one for the call, so the whole body is read inside it.
- `client.transport` decides how a connection is made. The default is TCP; [`test_client`](http-server.md#testing) connects to an `App` through a pipe.
- The default transport tries every address a host has, IPv6 included, so `localhost` and dual-stack names connect over whichever family answers first. A URL host can be an IPv6 literal such as `http://[::1]:8080/`.

Redirects:

- 301, 302, 303, 307 and 308 are followed, up to `max_redirects` (10).
- 301 and 302 on POST, and 303, become GET.
- `Authorization` and `Cookie` are dropped when the scheme, host or port changes.

## Responses

Read the body once through the response:

- `read_text` and `read_bytes` refuse a body over `max_response_size` (64 MiB).
- `read_json` decodes a body.
- `read_some` streams a body.
- `error_for_status` turns a status into an error.
- A second read is a `.BODY` error.

A response holds its connection until the body is read or `close(*response)` runs. Small answers are buffered and release the connection at once. At most `max_open_responses` unread large responses are kept; the oldest is closed.

`Client_Error.kind` is one of `.TRANSPORT`, `.TIMED_OUT`, `.INVALID_URL`, `.INVALID_METHOD`, `.TLS`, `.REDIRECTS`, `.DECODE`, `.BODY`, `.TOO_LARGE` or `.STATUS`.

## Connection pool

The pool belongs to a scheduler. The client reuses the newest idle connection to the same scheme, host, port and TLS config. A dead pooled connection is retried once, only for idempotent methods and only if no answer byte arrived.

## HTTPS and HTTP/2

`https://` runs TLS over whatever link the transport returns.

- The default config uses system roots, checks the host name and offers `h2` and `http/1.1` through ALPN. Set `client.tls = *config` to change it; a custom config offers HTTP/2 only if its `alpn` lists `h2`.
- `client.http2 = false` stops the client offering `h2` whatever the config lists.
- `Client_Response.http2` says which protocol answered.
- A peer that closes without close_notify ends a read-until-close body normally. A cut-off sized body is `.TRANSPORT`.

When the server picks `h2`, requests to an origin share one connection as concurrent streams, and another connection opens at the server's `MAX_CONCURRENT_STREAMS`. The API, redirects, timeouts and streaming are the same as for HTTP/1.1.

- `send` retries a request once on a stream the server refused (`REFUSED_STREAM`, GOAWAY).
- `open_http2_exchange` (and so gRPC) never replays. It reports the refusal through `exchange_terminal`.
- Cleartext h2c and server push are not supported. The client sends `ENABLE_PUSH=0`.

### Releasing a TLS config

Free a custom `client.tls` config with `release_tls_config(*config)`, not `Tls.tls_config_free`. It first closes the idle pooled connections (HTTP/1.1 and HTTP/2) made with the config.

- Close or read every response first, and let requests that use the config finish on every scheduler.
- It can be called from any thread. The running scheduler's pool is cleared at once; other schedulers' pools close their connections the next time they make or finish a request, or when the scheduler ends. The config's TLS setup is freed after the last of them has.
- Pooled connections are keyed by the config's address and `Tls.tls_config_generation`. After switching `client.tls` to another config, the old config's idle connections stay until they time out or the old config is released.

## Protocol upgrades

`client_upgrade(*client, absolute_http_url, headers)` performs one GET switch on the calling Io fiber, with HTTP/1.1-only ALPN, no redirect and no replay:

```jai,ignore
upgrade, error := client_upgrade(*api, url, headers);
```

- The caller supplies the `Upgrade` and `Connection` headers. A successful response must select an offered protocol and contain `Connection: upgrade`.
- The connection leaves HTTP ownership at once, including bytes received with the head, and never enters the idle pool. `close(*upgrade)` releases the reply, closes the link and frees `pending`; zero a field you took out. On failure no link is returned and `upgrade.response` holds the reply.
- Wrap the call in `Io.with_deadline` to bound the handshake. Higher protocols validate their own response headers, as [WebSocket](websocket.md) does.

## Changing it

- HTTPS lives in `checkout`, `tls_config_of`, `default_tls_ready` and `tls_failure` in `client.jai`.
- `Body_Source` touches the connection only through its `Io.Reader` and `close(link)`. `fill_pending` is the one place that reads and parses. A new reader goes over it, calls `readable(response)` first, sets `source.done` at the end, and keeps `source.reading` set while it can block.
- A `Client_Response` is shared by value. Copies point at one `Body_Source`, and `expect.jai` relies on that.
- `max_idle_per_host`, `idle_timeout`, `user_agent`, `max_open_responses` and `http2` are fields of `Client`. The connection pool is shared by the clients of a scheduler; each client's limits apply to the connections it returns to it.
- When changing buffering or source ownership, change the early handoff in `converse` and the detach logic in `client_upgrade` together.
- Tests: `stdlib/Extensions/Http/tests/client.jai` and `https.jai`.
- To test a transport failure phase, inject a `Transport` whose writer accepts the request and whose reader returns the intended `Io_Error`. Keep wall-clock timeout tests separate, since a deadline can expire while connecting, writing or reading.
- Free the client configs of TLS fixtures with `release_tls_config`, and join a raw test server's fiber before releasing its configuration.
