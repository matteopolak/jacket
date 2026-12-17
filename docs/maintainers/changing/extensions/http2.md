# Changing HTTP/2

Notes for changing the code behind [HTTP/2](../../../extensions/http2.md).

## Making a change

- **New frame type or setting.** Add the codec in `h2_frame.jai`, then a case in `h2_dispatch`. Unknown frame types must stay ignored (RFC 9113 section 4.1).
- **Server-only or client-only behaviour.** Put it in `h2_server.jai` or `h2_client.jai`, reached through the role hooks, and keep `h2.jai` free of role checks.
- **Header rules.** `h2_connection_specific` lists the HTTP/1.1 fields that are malformed in HTTP/2. The server's request checks are in `h2_build_request`.
- **Duplex exchange API.** Extend `h2_exchange.jai`. Keep H2 connection and stream types private, hold one reference per exchange and return flow credit on actual consumption. `h2_server.jai` owns the handler-to-exchange handoff.
- Not supported on purpose: cleartext h2c, server push (the server ignores it and the client sends `ENABLE_PUSH=0`) and priorities (parsed, then ignored).

## Tests

All tests are in `stdlib/Extensions/Http/tests/`; run each from that directory.

- `h2-frames.jai` and `hpack.jai` test the codecs, including the RFC 7541 examples.
- `h2-server.jai` drives the server from a hand-written peer over TLS, so each frame and error code is checked on the wire.
- `h2-client.jai` runs the client against this library's own server on loopback: one shared connection, flow control both ways, streamed responses, and falling back to HTTP/1.1.
- `h2-client-faults.jai` uses a hand-written server that misbehaves: REFUSED_STREAM, and a GOAWAY in the middle of a batch of requests.
- `h2-exchange.jai` sends a response before upload and then echoes more than a window with simultaneous sender and receiver fibers.
- `h2-trailer-lifecycle.jai` deterministically resets a writer blocked on queue room and checks early body-source release.

None of them run on wasm, because the server and TLS are not built there.

### h2spec

`tools/stdlib/h2spec_conformance.py` builds `tools/stdlib/h2spec/server.jai` (HTTPS with ALPN `h2`) and runs the pinned [h2spec](https://github.com/summerwind/h2spec) 2.6.0 against it in strict mode, on Linux:

```sh
PYTHONPATH=tools python3 tools/stdlib/h2spec_conformance.py
```

h2spec and the server run together in the `tools/bench` sandbox (`bwrap`), which has no network but its own loopback. The binary comes from the release page and is checked against its SHA-256. 145 of the 147 cases pass. The two that do not, `5.3.1` (a stream that depends on itself), test a rule of RFC 7540 that RFC 9113 drops together with the priority scheme: the server reads priority fields and ignores them. The server's handlers read the whole request before they answer, as an application that reads its request does, because many cases open a stream without ending it and then misbehave. `tools/stdlib/h2spec_expected_failures.txt` lists the cases that may fail, with the reason; the run fails for any failing case not listed and any listed case that passes. The `h2spec` job of `.github/workflows/http-conformance.yml` runs it.
