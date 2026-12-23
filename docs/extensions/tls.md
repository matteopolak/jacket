# Tls

`Extensions/Tls` provides TLS 1.2 and 1.3 for fibers on a vendored mbedTLS (LTS). It wraps any `Io.Reader` and `Io.Writer` pair, such as a TCP stream, in a client or server connection whose reader and writer are again an `Io.Reader` and `Io.Writer`, so the [HTTP client and server](http-client.md) run over it unchanged. It isn't available on wasm, and the rules it shares with Io, Http and Json are in the [README](README.md#conventions-of-io-tls-http-and-json).

```jai no_run
#import "Basic";
Io  :: #import "Extensions/Io";
Tls :: #import "Extensions/Tls";

main :: () {
    Io.io_run(() {
        config: Tls.Tls_Config;                       // a client that trusts the system's roots
        config.alpn = string.["http/1.1"];
        error := Tls.tls_config_init(*config);
        if error.kind != .NONE { print("%\n", Tls.error_text(error)); return; }
        defer Tls.tls_config_free(*config);

        tcp, io_error := Io.connect("example.com:443");
        if io_error != .NONE { print("%\n", io_error); return; }
        stream, tls_error := Tls.tls_connect(*config, Io.reader_of(tcp), Io.writer_of(tcp), "example.com");
        if tls_error.kind != .NONE { print("%\n", Tls.error_text(tls_error)); Io.close(tcp); return; }
        defer Tls.close(stream);

        Tls.write(stream, "GET / HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n");
        reply, _ := Io.read_all(Tls.reader_of(stream));
        defer free(reply.data);
        print("% bytes\n", reply.count);
    });
}
```

`tls_config_init` parses PEM and builds the mbedTLS configs once, which threads then share read-only. `tls_connect` checks the server name (SNI and certificate name) and `tls_accept` serves a connection, both returning `*Tls_Stream, Tls_Error`; on error the caller closes the connection. `Tls_Error.kind` is `IO`, `CONFIG`, `HANDSHAKE`, `VERIFY`, `PROTOCOL`, `TRUNCATED` or `CLOSED`, with `alert` holding a fatal alert the peer sent. No mbedTLS type or `WANT_READ` reaches you: a handshake is an ordinary blocking call that `Io.with_deadline` bounds and `Io.cancel` ends.

`close` sends close_notify and frees the stream, once. `read` returns 0 only after the peer's close_notify, and a connection ending without it gives `.CONNECTION_RESET` with `last_error(stream).kind == .TRUNCATED`, which Http interprets for a message. One fiber can read while another writes, and writes batch up to 64 KiB and reads look ahead by as much, about 15 times fewer system calls, so the cipher is the limit (`benches/bench.jai`).

## Trust and certificates

With `roots_pem` set, mbedTLS checks the chain and name against exactly those roots on every system. Otherwise the system's roots are used: on Unix the first readable bundle among `$SSL_CERT_FILE` and the usual `/etc/ssl` and `/etc/pki` paths, plus `$SSL_CERT_DIR`; on macOS `Security.framework` judges the chain after the handshake; and on Windows CryptoAPI does, without a revocation check. Those stores aren't read into mbedTLS because they don't expose what the system trusts, and the check runs on the scheduler thread and may block briefly.

`verify_proc` hooks your own chain check and `verify = false` skips every check. Names match DNS and IP subject alternative names, never the CN alone, host names only against DNS entries and addresses only against IP ones, a final dot being dropped and an address not sent as SNI (RFC 6066); `verify_name = false` still checks the chain. `crl_pem` supplies revocation lists for the server's certificate, or on a server with `client_auth` for the clients', and that certificate then needs one from its issuer, while `root_must_be_self_signed` makes the chain end in a self-signed root. `peer_certificate_der(stream)` gives the leaf's DER, `peer_certificate_signature_hash(stream)` its signature hash name (SCRAM-PLUS in [Postgres](postgres.md) uses it) and `certificate_names` the SANs and CN for callers matching names themselves.

Private keys can be PEM or DER: PKCS#8, RSA, EC, encrypted PKCS#8 or OpenSSL-style encrypted PEM, a wrong or missing password being `.CONFIG` with `wrong_key_password`. A client offering protocols fails the handshake against a server whose ALPN list shares none, and the HTTP server accepts none, `http/1.1` or `h2`, which must be in its `alpn`.

## Limits

There's no renegotiation, session resumption, OCSP, RSASSA-PSS-keyed certificate, more than one certificate per config or version other than 1.2 and 1.3, and a certificate chain over about 8 KiB can't be served because `MBEDTLS_SSL_OUT_CONTENT_LEN` (8192) bounds the largest handshake message. `key_log_proc` emits NSS key log lines for decrypting captures. Each stream uses about 34 KiB, a 16 KiB input buffer, an 8 KiB output buffer and the contexts. Each connection's context is used only by its scheduler thread, all share one immutable `Tls_Config`, and mbedTLS is built with `MBEDTLS_THREADING_C` because TLS 1.3, PSA key slots and the RNG are global.

The library never waits for the network while holding its lock: the receive callback makes the fiber wait outside it (`Io.wait_readable`), the send callback only appends ciphertext to the stream's `out` buffer and `flush` writes it under a separate `Fiber_Mutex` after each call, so both ends can write a megabyte into small socket buffers and still read each other. Parking inside the send callback deadlocked on IOCP, which `test_duplex_with_small_socket_buffers` covers.

## Build and benchmarks

`tools/bindings/sources.json` pins the tarball, which builds into one `mbedtls` library with `tools/bindings/recipes/mbedtls/jai_mbedtls_config.h`. `libmbedtls.a` must be in the native libraries directory (release archives ship it; `python3 tools/native_libs/build_native_libs.py mbedtls` builds it in a checkout), and Windows links `bcrypt`. `jacket bench --path stdlib/Extensions/Tls` runs the cases in `benches/`, the TCP, TLS upload, download and handshake ones starting a loopback peer with the committed test certificates.
