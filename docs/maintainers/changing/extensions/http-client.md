# Changing Http client

Notes for changing the code behind [Http client](../../../extensions/http-client.md).

- HTTPS lives in `checkout`, `tls_config_of`, `default_tls_ready` and `tls_failure` in `client.jai`.
- `Body_Source` touches the connection only through its `Io.Reader` and `close(link)`. `fill_pending` is the one place that reads and parses. A new reader goes over it, calls `readable(response)` first, sets `source.done` at the end, and keeps `source.reading` set while it can block.
- A `Client_Response` is shared by value. Copies point at one `Body_Source`, and `expect.jai` relies on that.
- `max_idle_per_host`, `idle_timeout`, `user_agent`, `max_open_responses` and `http2` are fields of `Client`. The connection pool is shared by the clients of a scheduler; each client's limits apply to the connections it returns to it.
- When changing buffering or source ownership, change the early handoff in `converse` and the detach logic in `client_upgrade` together.
- Tests: `stdlib/Extensions/Http/tests/client.jai` and `https.jai`.
- To test a transport failure phase, inject a `Transport` whose writer accepts the request and whose reader returns the intended `Io_Error`. Keep wall-clock timeout tests separate, since a deadline can expire while connecting, writing or reading.
- Free the client configs of TLS fixtures with `release_tls_config`, and join a raw test server's fiber before releasing its configuration.
