# Tls

`Extensions/Tls` gives fibers TLS 1.2 and 1.3, using mbedTLS. It wraps any `Io.Reader` and `Io.Writer` pair, such as a TCP stream, in a client or server connection that is again a reader and writer. You need it directly for protocols of your own, since the [HTTP client and server](http-client.md) already use it. It isn't available on wasm.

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

A native program links the mbedTLS library, which release archives ship; in a checkout, build it with `python3 tools/native_libs/build_native_libs.py mbedtls`.

## Connections

Call `tls_config_init` once, and share the configuration between connections and threads; don't change it afterwards. `tls_connect` is the client side and checks the server name, `tls_accept` is the server side, and both return `*Tls_Stream, Tls_Error`. On error you still own the underlying connection and close it. A handshake is an ordinary blocking call, so bound it with `Io.with_deadline` or end it with `Io.cancel`.

`close` sends close_notify and frees the stream; call it once. `read` returns 0 only after the peer's close_notify. A connection that ends without one gives `.CONNECTION_RESET`, with `last_error(stream).kind == .TRUNCATED`. One fiber may read while another writes.

`Tls_Error.kind` is `IO`, `CONFIG`, `HANDSHAKE`, `VERIFY`, `PROTOCOL`, `TRUNCATED` or `CLOSED`, and `alert` holds a fatal alert the peer sent. `error_text` gives one line for a log.

## Trust and certificates

A client trusts the system's root certificates. On Linux and other Unixes that's the usual bundle files, `SSL_CERT_FILE` and `SSL_CERT_DIR`; on macOS and Windows the system itself judges the chain, and Windows does so without checking revocation. Setting `roots_pem` trusts exactly those roots on every system.

- Names are matched against subject alternative names only, never the common name.
- `verify_name = false` skips the name check but still checks the chain, and `verify = false` skips every check.
- `verify_proc` adds a check of your own.
- `crl_pem` supplies revocation lists, and `client_auth` makes a server ask clients for certificates.
- `peer_certificate_der(stream)` and `certificate_names` let you inspect the peer.

Private keys can be PEM or DER, encrypted or not; a wrong or missing password is a `.CONFIG` error with `wrong_key_password`. For ALPN, list protocols in `alpn`. The handshake fails if both sides list protocols and share none.

## Limits

There's no renegotiation, session resumption or OCSP, no certificates with RSASSA-PSS keys and only one certificate per configuration. A server can't send a certificate chain over about 8 KiB. Each connection uses about 34 KiB. `key_log_proc` receives NSS key log lines for decrypting captures.
