# Tls

`Extensions/Tls` provides TLS 1.2 and 1.3 for fibers, on a vendored mbedTLS (LTS). It wraps any `Io.Reader` and `Io.Writer` pair, such as a TCP stream, in a client or server connection whose own reader and writer are again an `Io.Reader` and `Io.Writer`, so the [HTTP client and server](http-client.md) run over it unchanged. It is not available on wasm. Shared rules are in the [README](README.md#conventions-of-io-tls-http-and-json).

```jai
Tls :: #import "Extensions/Tls";

config: Tls.Tls_Config;                        // a client that trusts the system's roots
config.alpn = string.["http/1.1"];
error := Tls.tls_config_init(*config);
if error.kind != .NONE { print("%\n", Tls.error_text(error)); return; }

tcp, io_error := Io.connect("example.com:443");
stream, tls_error := Tls.tls_connect(*config, Io.reader_of(tcp), Io.writer_of(tcp), "example.com");
if tls_error.kind != .NONE { Io.close(tcp); return; }       // on error the caller closes the connection
defer Tls.close(stream);

Tls.write(stream, "GET / HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n");
reply, _ := Io.read_all(Tls.reader_of(stream));
```

## Connecting and serving

`tls_config_init` parses PEM and builds the mbedTLS configs once; all threads then share the config read-only.

`tls_connect` checks the server name (SNI plus certificate name check). `tls_accept` serves a connection. Both return `*Tls_Stream, Tls_Error`.

`Tls_Error.kind` is `IO`, `CONFIG`, `HANDSHAKE`, `VERIFY`, `PROTOCOL`, `TRUNCATED` or `CLOSED`. `alert` holds a fatal alert the peer sent.

No mbedTLS type or `WANT_READ` reaches your code. A handshake is an ordinary blocking call; `Io.with_deadline` bounds it and `Io.cancel` ends it.

## Reading, writing and closing

- `close` sends close_notify and frees the stream. Call it once.
- `read` returns 0 only after the peer's close_notify.
- A connection that ends without close_notify gives `.CONNECTION_RESET` with `last_error(stream).kind == .TRUNCATED`. Http decides what that means for a message.
- One fiber can read while another writes.
- Writes batch up to 64 KiB and reads look ahead up to 64 KiB, about 15x fewer system calls. The cipher is the limit (`benches/bench.jai`).

## Trust and certificates

With `roots_pem` set, mbedTLS checks the chain and name against exactly those roots on every OS. Otherwise the system's roots are used:

- On Unix, the first readable bundle among `$SSL_CERT_FILE` and the usual `/etc/ssl` and `/etc/pki` paths, plus `$SSL_CERT_DIR`.
- On macOS, `Security.framework` judges the chain after the handshake.
- On Windows, CryptoAPI judges the chain, with no revocation check.

The OS stores are not read into mbedTLS, because they do not expose what the system trusts. The OS check runs on the scheduler thread and may block briefly.

Other trust options:

- `verify_proc` hooks your own chain check.
- `verify = false` skips every check.
- Names match against DNS and IP SANs, never the CN alone: a host name only against DNS entries, an IP address only against IP entries. A final dot of the name is dropped, and an IP address is not sent as SNI (RFC 6066). `verify_name = false` still checks the chain.
- `crl_pem` supplies revocation lists. The server's certificate needs one from its issuer.
- `root_must_be_self_signed` makes the chain end in a self-signed root.

To inspect the peer's certificate:

- `peer_certificate_der(stream)` gives the leaf's DER.
- `peer_certificate_signature_hash(stream)` gives its signature hash name. SCRAM-PLUS in [Postgres](postgres.md) uses it.
- `certificate_names` lists SANs and CN, for callers that match names themselves.

## Private keys

Private keys can be PEM or DER: PKCS#8, RSA, EC, encrypted PKCS#8 or OpenSSL-style encrypted PEM. A wrong or missing password is `.CONFIG` with `wrong_key_password` set.

## ALPN

A client that offers protocols fails the handshake against a server whose list shares none. The HTTP server accepts no ALPN, `http/1.1` or `h2`; `h2` must be in its `alpn`.

## Limits

- TLS 1.2 and 1.3 only.
- No renegotiation.
- One certificate per config.
- No session resumption.
- No OCSP.
- No RSASSA-PSS-keyed certificates.
- A certificate chain over about 8 KiB cannot be served. `MBEDTLS_SSL_OUT_CONTENT_LEN` (8192) bounds the largest handshake message.
- `key_log_proc` emits NSS key log lines for decrypting captures.

Each stream uses about 34 KiB: a 16 KiB input buffer, an 8 KiB output buffer, and the library and stream contexts.

Each connection has one mbedTLS context, used only by its scheduler thread, and all connections share one immutable `Tls_Config`. mbedTLS is built with `MBEDTLS_THREADING_C`, because TLS 1.3, PSA key slots and the RNG are global.

## Why the library never waits for the network

The receive callback makes the fiber wait outside the library (`Io.wait_readable`). The send callback only appends ciphertext to the stream's `out` buffer, and `flush` writes that buffer under a separate `Fiber_Mutex` after each library call.

No fiber holds the library lock while waiting on the peer, so both ends can write a megabyte into small socket buffers and still read each other. Parking inside the send callback deadlocked on IOCP. `test_duplex_with_small_socket_buffers` covers this.

## Build

`tools/bindings/sources.json` pins the tarball. It builds one merged `mbedtls` library with `tools/native/mbedtls/jai_mbedtls_config.h` ([native-libs](../tools/native-libs.md)). `libmbedtls.a` must be in the native-libs directory; release archives ship it. Windows links `bcrypt`. Environment variables: `SSL_CERT_FILE` and `SSL_CERT_DIR`.

## Benchmarks

Run `jacket bench --path stdlib/Extensions/Tls`. Cases live in `benches/`: setup precedes the `for b` loop, and inputs and results use `black_box`. The TCP, TLS upload and download, and handshake cases start their own loopback peer using the committed test certificates.

## Changing it

- Explicit-parameter EC keys, which LibreSSL writes, are handled by a patch to mbedTLS's `pkparse.c` (`prepare_mbedtls_pkparse` in `tools/native/build_native_libs.py`). The patch fails loudly if an mbedTLS pin bump moves the code; recheck it then.
- Another mbedTLS function: declare it in `bindings.jai` (opaque `*void` objects). A `static inline` function or struct field goes through `tools/native/mbedtls/jai_mbedtls.c`.
- SNI selection, tickets, OCSP stapling and resumption: `build_server` and `build_client` in `config.jai`. `sni_callback` in `stream.jai` already sees the name first. ALPN-to-protocol choice for HTTP is `choose_protocol` in `Http/server.jai`.
- Library options (suites, record sizes, versions): edit the config header, then run `PYTHONPATH=tools python3 tools/native/build_native_libs.py mbedtls`.
- Tests are in `stdlib/Extensions/Tls/tests/`. `tls.jai` runs per backend natively and under `-interp`. `interop.jai` talks to `openssl s_client` and `s_server`, and is skipped without OpenSSL 3 or on Windows.
- Test certificates are string constants in `tests/fixtures/certs.jai`, regenerated with `fixtures/make_certs.sh`. They are valid 2020 to 2120 and for tests only.
