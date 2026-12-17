# Changing Http server and test client

Notes for changing the code behind [Http server and test client](../../../extensions/http-server.md).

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
