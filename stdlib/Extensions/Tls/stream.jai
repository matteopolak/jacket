// A TLS connection over any `Io.Reader` and `Io.Writer` pair. Read and write it with [read],
// [write_some] and [write], or through [reader_of] and [writer_of].
//
// One stream belongs to one scheduler thread. One fiber may read while another writes; two
// fibers reading, or two writing, take turns call by call, so their data interleaves.
//
// [tls_connect] or [tls_accept] allocates it and [close] frees it, once. The fields are the
// module's own state: use the procedures.
Tls_Stream :: struct {
    reader: Io.Reader;
    writer: Io.Writer;

    ssl: *mbedtls_ssl_context;

    // The running fiber's context, saved before every call into the library, so the callbacks the
    // library makes (which are `#c_call`) can run Jai code and park the fiber.
    fiber_context: #Context;

    // Calls into the library take turns. A fiber never waits for the network while it holds this:
    // the receive callback asks the library to retry and the fiber waits outside, and the send
    // callback only appends to `out`.
    lock: Io.Fiber_Mutex;
    // What the stream keeps is allocated here, not with the allocator of whichever fiber is using it.
    allocator: Allocator;

    // What the library has produced and the connection has not taken yet, in order. Appended to
    // under `lock` by the send callback; `flush` writes it out under `flush_lock`, so the bytes
    // of two flushes never interleave. The library is never parked in a send: that is what lets
    // both ends of a connection write a lot at once and still read each other.
    out: [..] u8;
    flush_lock: Io.Fiber_Mutex;
    // A fiber started by `flush_later` is sending `out` (it counts as a user of the stream).
    flusher_running: bool;

    // What the Io call under the running library call returned, when it failed.
    io_error: Io.Io_Error;

    // Set once the connection is unusable (an Io call failed in the middle of a record, a record
    // did not decrypt, the peer cut the connection short): what every later call returns.
    broken: Io.Io_Error;
    send_failed: bool; // a write to the connection failed, and what was queued is gone
    // The error behind `broken`, for `last_error`.
    failure: Tls_Error;

    // The underlying reader says when it is readable: the library is never made to wait for input
    // inside a callback (it returns "want read" and the fiber waits outside), so a fiber waiting
    // for data does not block a writer of the same stream.
    can_wait: bool;
    ready: bool;

    // Bytes read from the connection and not yet handed to the library. The library asks for one
    // record at a time (at most 16 KiB), and each ask used to cost a wait and a read on the
    // connection; reading more at once and serving the library from here costs one pair for several
    // records. The buffer lives from a read to the moment the library has taken all of it, so a
    // quiet connection holds none; `ahead_size` is how much the next read takes (it grows while
    // reads come back full, and starts again at the size of a record after a short one).
    ahead: [] u8;
    ahead_start: s64;
    ahead_end: s64;
    ahead_size: s64;

    established: bool;
    peer_closed: bool;
    closing: bool;
    // Calls in progress; the stream is freed after `close` when the last one has left.
    users: s64;

    // The client's key log, from its config.
    key_log_proc: Tls_Key_Log_Proc;
    key_log_data: *void;

    // The server name a client asked for (SNI), on a server stream.
    peer_name_count: u8;
    peer_name_bytes: [255] u8;
}

// Connecting

// Runs the client handshake over `reader` and `writer` and checks the server's certificate against
// `server_name` (which is also sent as the SNI name; "" sends none, and with `verify_name` off the
// name is not checked). On success the stream owns the connection:
// `close` closes it. On an error nothing is closed, the connection is the caller's to close.
//
// - config: an initialised config (`tls_config_init`).
// - reader: where the bytes from the server come from.
// - writer: where the bytes to the server go.
// - server_name: the host name to check the certificate against and send as SNI.
//
// ```jai,no_run
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     config: Tls_Config;
//     tls_config_init(*config);
//     defer tls_config_free(*config);
//
//     tcp, io_error := Io.connect("example.com:443");
//     assert(io_error == .NONE);
//
//     stream, error := tls_connect(*config, Io.reader_of(tcp), Io.writer_of(tcp), "example.com");
//     if error.kind != .NONE {
//         Io.close(tcp);
//         return;
//     }
//     defer close(stream);
//
//     write(stream, "hello");
// });
// ```
tls_connect :: (config: *Tls_Config, reader: Io.Reader, writer: Io.Writer, server_name: string) -> *Tls_Stream, Tls_Error {
    native := config.native;

    if !native return null, make_error(.CONFIG, "tls_config_init was not called");
    if !native.client return null, native.client_error;

    if config.verify && config.verify_name && server_name.count == 0 {
        return null, make_error(.CONFIG, "tls_connect needs the server's name to check its certificate against");
    }

    // The library takes the name as a C string: a zero byte would cut it short.
    for server_name if it == 0 return null, make_error(.CONFIG, "the server name has a zero byte in it");

    stream, error := open_stream(native.client, reader, writer);

    if error.kind != .NONE return null, error;

    if config.key_log_proc {
        stream.key_log_proc = config.key_log_proc;
        stream.key_log_data = config.key_log_data;
        mbedtls_ssl_set_export_keys_cb(stream.ssl, log_key, stream);
    }

    // RFC 6066 section 3: the name sent is a host name without a trailing dot, and never an address.
    // The library sends the name it checks, so an address is checked here, against the iPAddress
    // entries of the certificate (RFC 9525 section 6.4), and the library is told there is no name.
    name := server_name;

    if name.count > 1 && name[name.count - 1] == #char "." name.count -= 1;

    literal := is_address_literal(name);

    if name.count > 0 && !literal {
        status := mbedtls_ssl_set_hostname(stream.ssl, temp_c_string(name));

        if status != 0 {
            release_stream(stream);

            return null, from_library(.CONFIG, status);
        }
    } else if literal || !native.check_name {
        // The library refuses to check a chain without a name unless told, once, that there is none.
        mbedtls_ssl_set_hostname(stream.ssl, null);
    }

    error = run_handshake(stream);

    if error.kind == .NONE && literal && native.name_in_library {
        error = verify_address(stream, name);
    }

    if error.kind == .NONE && !literal && name.count > 0 && native.name_in_library {
        error = verify_dns_name(stream, name);
    }

    if error.kind == .NONE && native.external_verify {
        error = verify_externally(stream, native.external_verify, native.external_data, ifx native.check_name then name else "");
    }

    if error.kind != .NONE {
        release_stream(stream);

        return null, error;
    }

    stream.established = true;

    return stream, .{};
}

// Runs the server handshake. The config needs a certificate and key. On success the stream owns
// the connection; on an error the caller closes it.
//
// - config: an initialised config with a certificate and key.
// - reader: where the bytes from the client come from.
// - writer: where the bytes to the client go.
//
// ```jai,no_run
// Io :: #import "Extensions/Io";
//
// // `config` has a certificate chain and private key; `listener` is an Io.Tcp_Listener.
// serve_one :: (config: *Tls_Config, listener: Io.Tcp_Listener) {
//     tcp, io_error := Io.accept(listener);
//     if io_error != .NONE return;
//
//     stream, error := tls_accept(config, Io.reader_of(tcp), Io.writer_of(tcp));
//     if error.kind != .NONE {
//         Io.close(tcp);
//         return;
//     }
//     defer close(stream);
//
//     write(stream, "welcome");
// }
// ```
tls_accept :: (config: *Tls_Config, reader: Io.Reader, writer: Io.Writer) -> *Tls_Stream, Tls_Error {
    native := config.native;

    if !native return null, make_error(.CONFIG, "tls_config_init was not called");
    if !native.server return null, make_error(.CONFIG, "the config has no certificate and key to accept connections with");

    stream, error := open_stream(native.server, reader, writer);

    if error.kind != .NONE return null, error;

    error = run_handshake(stream);

    if error.kind == .NONE && native.client_verify {
        error = verify_externally(stream, native.client_verify, native.client_verify_data, "");
    }

    if error.kind != .NONE {
        release_stream(stream);

        return null, error;
    }

    stream.established = true;

    return stream, .{};
}

// The ALPN protocol both sides chose ("" when none was).
//
// - stream: an established stream.
//
// ```jai,no_run
// uses_http2 :: (stream: *Tls_Stream) -> bool {
//     return alpn_protocol(stream) == "h2";
// }
// ```
alpn_protocol :: (stream: *Tls_Stream) -> string {
    return c_text(mbedtls_ssl_get_alpn_protocol(stream.ssl));
}

// The cipher suite in use, by mbedTLS's name ("TLS1-3-AES-128-GCM-SHA256",
// "TLS-ECDHE-ECDSA-WITH-CHACHA20-POLY1305-SHA256").
//
// - stream: an established stream.
cipher_suite :: (stream: *Tls_Stream) -> string {
    return c_text(mbedtls_ssl_get_ciphersuite(stream.ssl));
}

// The DER of the certificate the peer proved itself with (the first of its chain): the server's
// on a client stream, the client's on a server stream that asked for one. The bytes belong to the
// stream and stay valid until `close`. Empty before the handshake or when the peer sent none.
//
// - stream: the stream to ask.
peer_certificate_der :: (stream: *Tls_Stream) -> [] u8 {
    certificate := mbedtls_ssl_get_peer_cert(stream.ssl);
    if !certificate return .[];

    length: u64;
    der := jai_tls_crt_der(certificate, *length);

    return .{ cast(s64) length, der };
}

// The hash the peer certificate's signature uses, by lower-case name: "md5", "sha1", "sha224",
// "sha256", "sha384" or "sha512". "" when there is no certificate or the algorithm names no hash
// (Ed25519, unknown OIDs). It reads the certificate's own DER, not the library's view of it.
//
// - stream: the stream whose peer certificate to look at.
peer_certificate_signature_hash :: (stream: *Tls_Stream) -> string {
    der := peer_certificate_der(stream);

    // Certificate ::= SEQUENCE { tbsCertificate SEQUENCE, signatureAlgorithm SEQUENCE, ... }
    outer, ok := der_next(der, 0x30);

    if !ok return "";

    content, _ := der_content(outer);
    tbs, rest: [] u8;
    tbs, ok = der_next(content, 0x30);
    if !ok return "";

    rest = .{ content.count - tbs.count, content.data + tbs.count };

    algorithm: [] u8;
    algorithm, ok = der_next(rest, 0x30);
    if !ok return "";

    body, _ := der_content(algorithm);
    oid, oid_ok := der_next(body, 0x06);

    if !oid_ok return "";

    oid_bytes, _ := der_content(oid);

    // RSASSA-PSS names its hash in the parameters.
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0a]) {
        parameters: [] u8 = .{ body.count - oid.count, body.data + oid.count };
        sequence, parameters_ok := der_next(parameters, 0x30);

        if !parameters_ok return "sha1";

        inner, _ := der_content(sequence);
        tagged, tagged_ok := der_next(inner, 0xa0);

        if !tagged_ok return "sha1";

        tagged_content, _ := der_content(tagged);
        hash_algorithm, hash_ok := der_next(tagged_content, 0x30);

        if !hash_ok return "";

        hash_body, _ := der_content(hash_algorithm);
        hash_oid, hash_oid_ok := der_next(hash_body, 0x06);

        if !hash_oid_ok return "";

        hash_bytes, _ := der_content(hash_oid);

        return hash_name(hash_bytes);
    }

    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x04]) return "md5";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x05]) return "sha1";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0e]) return "sha224";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]) return "sha256";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0c]) return "sha384";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0d]) return "sha512";

    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x01]) return "sha1";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x01]) return "sha224";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]) return "sha256";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03]) return "sha384";
    if oid_matches(oid_bytes, .[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x04]) return "sha512";

    return "";
}

// The name a client asked for in its SNI extension, on a stream from `tls_accept` ("" if it sent
// none). It points into the stream.
//
// - stream: a stream from `tls_accept`.
server_name :: (stream: *Tls_Stream) -> string {
    return string.{ stream.peer_name_count, stream.peer_name_bytes.data };
}

// "TLSv1.3" or "TLSv1.2".
//
// - stream: an established stream.
version :: (stream: *Tls_Stream) -> string {
    return c_text(mbedtls_ssl_get_version(stream.ssl));
}

// Why the last call that failed did (`.NONE` before any failure).
//
// - stream: the stream to ask.
last_error :: (stream: *Tls_Stream) -> Tls_Error {
    return stream.failure;
}

// Reading and writing

// Waits for data and reads what is there, up to `buffer.count` bytes. 0 is the end: the peer sent
// close_notify. A connection that ends without it is an error (`.CONNECTION_RESET`, and
// `last_error` says `.TRUNCATED`): the data may have been cut off.
//
// - stream: the stream to read from.
// - buffer: where the bytes go. Empty returns 0 at once.
//
// ```jai,no_run
// read_greeting :: (stream: *Tls_Stream) -> string {
//     buffer: [64] u8;
//     count, error := read(stream, buffer);
//     if error != .NONE || count == 0 return "";
//     return copy_string(string.{ count, buffer.data });
// }
// ```
read :: (stream: *Tls_Stream, buffer: [] u8) -> s64, Io.Io_Error {
    if buffer.count == 0 return 0, .NONE;
    if !enter(stream) return 0, .CLOSED;

    defer leave(stream);

    while true {
        if stream.broken != .NONE return 0, stream.broken;
        if stream.peer_closed return 0, .NONE;

        result, error := call_library(stream, .READ, buffer.data, cast(u64) buffer.count);

        if error != .NONE return 0, error;

        // An alert or a key update the read produced goes out, but not through this fiber: it is
        // the one that reads, and while it waits for the peer to take bytes the peer's reader may
        // be doing the same, with nobody left to take what either has sent.
        flush_later(stream);

        if result > 0 return result, .NONE;

        if result == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY {
            stream.peer_closed = true;

            return 0, .NONE;
        }

        // The library reports a connection that ended without close_notify as a read of 0 bytes.
        if result == 0 return 0, fail(stream, MBEDTLS_ERR_SSL_CONN_EOF);

        if result == MBEDTLS_ERR_SSL_RECEIVED_NEW_SESSION_TICKET continue;

        if result == MBEDTLS_ERR_SSL_WANT_READ {
            error = wait_for_input(stream);

            if error != .NONE return 0, error;

            continue;
        }

        return 0, fail(stream, result);
    }

    return 0, .NONE;
}

// The library makes one record per call (up to 8 KiB of data); a write of more goes through several
// records into `out` and reaches the connection in one send, up to this much, instead of one send
// (and one trip through the scheduler) per record.
BATCH_BYTES :: 64 * 1024;

// Waits until the library has accepted at least one byte of `bytes` and sends it, together with the
// records of as many more bytes as fit in `BATCH_BYTES`; returns how many it took.
//
// - stream: the stream to write to.
// - bytes: the data to send. Only a part may be taken.
write_some :: (stream: *Tls_Stream, bytes: [] u8) -> s64, Io.Io_Error {
    if bytes.count == 0 return 0, .NONE;
    if !enter(stream) return 0, .CLOSED;

    defer leave(stream);

    // Held before the library takes a byte: a write that gives up waiting for its turn has taken
    // nothing, so its caller can send the same bytes again.
    lock_error := Io.lock(*stream.flush_lock);

    if lock_error != .NONE return 0, lock_error;

    held := true;

    defer if held Io.unlock(*stream.flush_lock);

    taken := 0;

    while true {
        if stream.broken != .NONE {
            if taken > 0 break;

            return 0, stream.broken;
        }

        result, error := call_library(stream, .WRITE, bytes.data + taken, cast(u64) (bytes.count - taken));

        if error != .NONE {
            // What the library already made is on its way: report it, the next call meets the error.
            if taken > 0 break;

            return 0, error;
        }

        if result > 0 {
            taken += result;

            if taken >= bytes.count || stream.out.count >= BATCH_BYTES break;

            continue;
        }

        if taken > 0 break;

        // Nothing was taken: an alert or a handshake message (a renegotiation, a key update) went
        // into `out`. Send it, then wait for the peer if the library needs to hear from it.
        error = flush_held(stream);

        if error != .NONE return 0, error;

        if result == MBEDTLS_ERR_SSL_WANT_READ {
            // The peer may be waiting for what another fiber has to send.
            Io.unlock(*stream.flush_lock);
            held = false;

            error = wait_for_input(stream);

            if error != .NONE return 0, error;

            error = Io.lock(*stream.flush_lock);

            if error != .NONE return 0, error;

            held = true;

            continue;
        }

        if result == MBEDTLS_ERR_SSL_RECEIVED_NEW_SESSION_TICKET continue;

        return 0, fail(stream, result);
    }

    // The write is done when its bytes are on the connection: this is where it waits when the
    // peer is slow, and why a writer cannot pile up unbounded output.
    error := flush_held(stream);

    if error != .NONE return 0, error;

    return taken, .NONE;
}

// Sends all of `bytes`. On an error it returns how many went out.
// Sends all of `bytes`, waiting for the peer as needed, and returns how many went out with an `Io.Io_Error`. On `.NONE` that
// is `bytes.count`; on an error it is the bytes that were already sent. It is the same as `write_some` repeated, so a large
// write is split into records and may take several scheduler turns. Use `write_some` to send what fits without
// looping.
//
// - stream: the stream to write to.
// - bytes: the data to send.
//
// ```jai,no_run
// send_frame :: (stream: *Tls_Stream) {
//     frame := u8.[1, 2, 3];
//     sent, error := write(stream, frame);
//     assert(error == .NONE && sent == frame.count);
// }
// ```
write :: (stream: *Tls_Stream, bytes: [] u8) -> s64, Io.Io_Error {
    return Io.write(writer_of(stream), bytes);
}

// The `write` for a `string`: sends all of `text` and returns how many bytes went out.
//
// - stream: the stream to write to.
// - text: the string to send.
write :: (stream: *Tls_Stream, text: string) -> s64, Io.Io_Error {
    return Io.write(writer_of(stream), text);
}

// Waits until `read` would not have to wait for the network: decrypted bytes are waiting, or
// something has arrived (which may still be only part of a record).
//
// - stream: the stream to wait on.
wait_readable :: (stream: *Tls_Stream) -> Io.Io_Error {
    if !enter(stream) return .CLOSED;

    defer leave(stream);

    if stream.broken != .NONE return stream.broken;
    if stream.peer_closed return .NONE;
    if stream.ahead_end > stream.ahead_start return .NONE;
    if mbedtls_ssl_check_pending(stream.ssl) != 0 || mbedtls_ssl_get_bytes_avail(stream.ssl) > 0 return .NONE;
    if !stream.can_wait return .UNSUPPORTED;

    return Io.wait_readable(stream.reader);
}

// Ends the stream: sends close_notify (unless `now`, which does not wait and sends nothing) and
// closes the connection under it, which wakes fibers still waiting on it with `.CLOSED`. The stream is
// freed once those fibers have left, so it must not be used after `close`; close it once.
//
// - stream: the stream to end.
// - now: skip close_notify and the wait; just close the connection.
//
// ```jai,no_run
// finish :: (stream: *Tls_Stream) {
//     close(stream); // sends close_notify, closes the TCP connection, frees the stream
// }
// ```
close :: (stream: *Tls_Stream, now := false) -> Io.Io_Error {
    if stream.closing return .NONE;

    stream.closing = true;
    stream.users += 1;

    if !now && stream.established && stream.broken == .NONE {
        // The peer may be gone, or not reading: the close below does not depend on this, and a
        // peer that is not reading must not hold up whoever closes.
        Io.with_deadline(CLOSE_NOTIFY_MS, #code {
            _, error := call_library(stream, .CLOSE_NOTIFY, null, 0);

            if error == .NONE flush(stream, false);
        });
    }

    error := Io.close(stream.reader, now);

    stream.users -= 1;

    if stream.users == 0 release_stream(stream);

    return error;
}

// Whether `reader` is a TLS stream's reader (from `reader_of`) whose connection ended without the
// peer's close_notify (`last_error(stream).kind == .TRUNCATED`). For a protocol that frames its own
// messages, such as HTTP, where that end is no failure once the message is complete.
//
// - reader: the reader to test. Any reader is fine; others give false.
ended_without_close_notify :: (reader: Io.Reader) -> bool {
    if reader.read_proc != read_proc return false;

    stream := cast(*Tls_Stream) reader.data;

    return stream.failure.kind == .TRUNCATED;
}

// The stream as an `Io.Reader`, for code written against readers (`Io.read_all`, the Http client). Reading it is `read`;
// closing it closes the whole stream, once. The reader points at the stream, so it is only valid until `close`.
//
// - stream: the stream to read through.
//
// ```jai,no_run
// Io :: #import "Extensions/Io";
//
// read_everything :: (stream: *Tls_Stream) -> string {
//     data, error := Io.read_all(reader_of(stream));
//     return cast(string) data;
// }
// ```
reader_of :: (stream: *Tls_Stream) -> Io.Reader {
    reader: Io.Reader;

    reader.data = stream;
    reader.read_proc = read_proc;
    reader.close_proc = close_proc;

    if stream.can_wait reader.wait_proc = wait_proc;

    return reader;
}

// The stream as an `Io.Writer`, for code written against writers. Writing it is `write_some`; closing it closes the whole
// stream, once, so close either the reader or the writer of a stream and not both. It is only valid until `close`.
//
// - stream: the stream to write through.
writer_of :: (stream: *Tls_Stream) -> Io.Writer {
    writer: Io.Writer;

    writer.data = stream;
    writer.write_proc = write_proc;
    // Closing either half closes the stream, once: close just one of them.
    writer.close_proc = close_proc;

    return writer;
}

#scope_module

hash_name :: (oid: [] u8) -> string {
    if oid_matches(oid, .[0x2b, 0x0e, 0x03, 0x02, 0x1a]) return "sha1";
    if oid_matches(oid, .[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x05]) return "md5";
    if oid_matches(oid, .[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x04]) return "sha224";
    if oid_matches(oid, .[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]) return "sha256";
    if oid_matches(oid, .[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02]) return "sha384";
    if oid_matches(oid, .[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03]) return "sha512";

    return "";
}

oid_matches :: (oid: [] u8, expected: [] u8) -> bool {
    if oid.count != expected.count return false;

    for expected if oid[it_index] != it return false;

    return true;
}

// The whole element (tag, length, content) at the start of `data` if its tag is `tag` and it fits.
der_next :: (data: [] u8, tag: u8) -> [] u8, bool {
    if data.count < 2 || data[0] != tag return .[], false;

    header := 2;
    length := cast(s64) data[1];

    if length >= 0x80 {
        bytes := length & 0x7f;
        if bytes == 0 || bytes > 3 || data.count < 2 + bytes return .[], false;

        length = 0;
        for 0..bytes - 1 length = length * 256 + cast(s64) data[2 + it];

        header = 2 + bytes;
    }

    if data.count < header + length return .[], false;

    return .{ header + length, data.data }, true;
}

// The content of an element `der_next` returned.
der_content :: (element: [] u8) -> [] u8, bool {
    header := 2;

    if element[1] >= 0x80 header += cast(s64) (element[1] & 0x7f);

    return .{ element.count - header, element.data + header }, true;
}

read_proc :: (data: *void, buffer: [] u8) -> s64, Io.Io_Error {
    return read(cast(*Tls_Stream) data, buffer);
}

write_proc :: (data: *void, bytes: [] u8) -> s64, Io.Io_Error {
    return write_some(cast(*Tls_Stream) data, bytes);
}

wait_proc :: (data: *void) -> Io.Io_Error {
    return wait_readable(cast(*Tls_Stream) data);
}

close_proc :: (data: *void, now: bool) -> Io.Io_Error {
    return close(cast(*Tls_Stream) data, now);
}

c_text :: (text: *u8) -> string {
    if !text return "";

    length := 0;

    while text[length] != 0 length += 1;

    return string.{ length, text };
}

// How long `close` waits to send close_notify.
CLOSE_NOTIFY_MS :: 1000;

Library_Call :: enum u8 {
    HANDSHAKE;
    READ;
    WRITE;
    CLOSE_NOTIFY;
}

open_stream :: (conf: *mbedtls_ssl_config, reader: Io.Reader, writer: Io.Writer) -> *Tls_Stream, Tls_Error {
    ssl := jai_tls_ssl_new();

    if !ssl return null, make_error(.CONFIG, "out of memory");

    status := mbedtls_ssl_setup(ssl, conf);

    if status != 0 {
        jai_tls_ssl_free(ssl);

        return null, from_library(.CONFIG, status);
    }

    stream := New(Tls_Stream);

    stream.reader = reader;
    stream.writer = writer;
    stream.ssl = ssl;
    stream.can_wait = reader.wait_proc != null;
    stream.allocator = context.allocator;
    stream.out.allocator = stream.allocator;

    mbedtls_ssl_set_bio(ssl, stream, bio_send, bio_receive, null);
    jai_tls_ssl_set_user(ssl, stream);

    return stream, .{};
}

release_stream :: (stream: *Tls_Stream) {
    jai_tls_ssl_free(stream.ssl);

    push_allocator(stream.allocator);

    array_free(stream.out);

    if stream.ahead.data free(stream.ahead.data);

    free(stream);
}

// A call that uses the stream counts as a user, so `close` cannot free it under the call.
enter :: (stream: *Tls_Stream) -> bool {
    if stream.closing return false;

    stream.users += 1;

    return true;
}

leave :: (stream: *Tls_Stream) {
    stream.users -= 1;

    if stream.users == 0 && stream.closing release_stream(stream);
}

// One call into the library, with the stream locked and the fiber's context saved for the
// callbacks. Returns the library's result, or the error of waiting for the lock.
call_library :: (stream: *Tls_Stream, call: Library_Call, buffer: *u8, length: u64) -> s32, Io.Io_Error {
    // A close does not queue behind a fiber that is in the middle of a send: closing the
    // connection is what ends that send.
    if call == .CLOSE_NOTIFY {
        if !Io.try_lock(*stream.lock) return 0, .TIMED_OUT;
    } else {
        error := Io.lock(*stream.lock);

        if error != .NONE return 0, error;
    }

    defer Io.unlock(*stream.lock);

    // Closing ends everything but the close itself.
    if stream.closing && call != .CLOSE_NOTIFY return 0, .CLOSED;

    stream.fiber_context = context;
    stream.fiber_context.stack_trace = null;
    stream.io_error = .NONE;

    result: s32;

    if call == {
        case .HANDSHAKE;
            result = mbedtls_ssl_handshake(stream.ssl);
        case .READ;
            result = mbedtls_ssl_read(stream.ssl, buffer, length);
        case .WRITE;
            result = mbedtls_ssl_write(stream.ssl, buffer, length);
        case .CLOSE_NOTIFY;
            result = mbedtls_ssl_close_notify(stream.ssl);
    }

    return result, .NONE;
}

// The library wants input and none is there: wait for the connection to become readable.
wait_for_input :: (stream: *Tls_Stream) -> Io.Io_Error {
    // Without a way to wait the receive callback reads directly and never asks to wait.
    if !stream.can_wait return .NONE;

    error := Io.wait_readable(stream.reader);

    if error == .NONE stream.ready = true;

    return error;
}

// A library call failed for good: remember why and break the stream. Returns what the caller of
// `read` or `write_some` sees.
fail :: (stream: *Tls_Stream, result: s32) -> Io.Io_Error {
    if stream.io_error != .NONE {
        stream.failure = io_error(stream.io_error);
        stream.broken = stream.io_error;
    } else if result == MBEDTLS_ERR_SSL_CONN_EOF {
        stream.failure = make_error(.TRUNCATED, "the connection ended without close_notify", result, .CONNECTION_RESET);
        stream.broken = .CONNECTION_RESET;
    } else {
        stream.failure = from_stream(stream, .PROTOCOL, result);
        stream.failure.io = .CONNECTION_ABORTED;
        stream.broken = .CONNECTION_ABORTED;
    }

    return stream.broken;
}

// The library's way of reading and writing the connection. These run inside its calls, on the
// fiber that made the call (`stream.fiber_context`). The send callback takes the bytes at once and
// `flush` writes them after the call; the receive callback may park the fiber only for a source
// that cannot say when it is readable.
bio_send :: (context_data: *void, buffer: *u8, length: u64) -> s32 #c_call {
    stream := cast(*Tls_Stream) context_data;

    push_context stream.fiber_context {
        old := stream.out.count;

        needed := old + cast(s64) length;

        // Grow by doubling: a write of several records appends them one after the other.
        if needed > stream.out.allocated array_reserve(*stream.out, max(needed, 2 * stream.out.allocated, 16 * 1024));

        memcpy(stream.out.data + old, buffer, cast(s64) length);

        stream.out.count = old + cast(s64) length;
    }

    return cast(s32) length;
}

// The labels of the key log format, by the library's number for each secret.
KEY_LOG_LABELS :: string.[
    "CLIENT_RANDOM", "CLIENT_EARLY_TRAFFIC_SECRET", "EARLY_EXPORTER_SECRET",
    "CLIENT_HANDSHAKE_TRAFFIC_SECRET", "SERVER_HANDSHAKE_TRAFFIC_SECRET",
    "CLIENT_TRAFFIC_SECRET_0", "SERVER_TRAFFIC_SECRET_0",
];

log_key :: (data: *void, type: mbedtls_ssl_key_export_type, secret: *u8, secret_length: u64, client_random: *[32] u8, server_random: *[32] u8, prf: mbedtls_tls_prf_types) #c_call {
    stream := cast(*Tls_Stream) data;

    push_context stream.fiber_context {
        label := cast(s64) type;

        if label < 0 || label >= KEY_LOG_LABELS.count return;

        builder: String_Builder;
        builder.allocator = temp;
        append(*builder, KEY_LOG_LABELS[label]);
        append(*builder, " ");
        append_hex(*builder, cast(*u8) client_random, 32);
        append(*builder, " ");
        append_hex(*builder, secret, cast(s64) secret_length);
        stream.key_log_proc(builder_to_string(*builder,, temp), stream.key_log_data);
    }
}

append_hex :: (builder: *String_Builder, bytes: *u8, count: s64) {
    DIGITS :: "0123456789abcdef";

    for 0..count - 1 {
        byte := bytes[it];
        append(builder, DIGITS[byte >> 4]);
        append(builder, DIGITS[byte & 15]);
    }
}

bio_receive :: (context_data: *void, buffer: *u8, length: u64) -> s32 #c_call {
    stream := cast(*Tls_Stream) context_data;
    result: s32;

    push_context stream.fiber_context {
        if stream.ahead_end > stream.ahead_start {
            result = serve_ahead(stream, buffer, length);
        } else if stream.can_wait && !stream.ready {
            // Nothing is known to be there: have the fiber wait outside the library.
            result = MBEDTLS_ERR_SSL_WANT_READ;
        } else {
            stream.ready = false;

            // A source that cannot say when it is readable is read here, parking the fiber: what
            // the library has produced so far must reach the peer first, or both would wait.
            if !stream.can_wait flush(stream, true);

            // A connection that can say when it is readable is read ahead (see `ahead`): the read
            // below does not wait, as the wait outside just ended. The others are read as asked.
            count: s64;
            error: Io.Io_Error;

            if stream.can_wait {
                if stream.ahead_size < READ_AHEAD_MIN stream.ahead_size = READ_AHEAD_MIN;

                stream.ahead = .{ stream.ahead_size, alloc(stream.ahead_size,, stream.allocator) };

                count, error = Io.read(stream.reader, stream.ahead);

                // Nothing was read, so nothing is kept.
                if error != .NONE || count == 0 {
                    free(stream.ahead.data,, stream.allocator);

                    stream.ahead = .{};
                }
            } else {
                count, error = Io.read(stream.reader, .{ cast(s64) length, buffer });
            }

            if error != .NONE && stream.can_wait && (error == .TIMED_OUT || error == .CANCELED || error == .CLOSED) {
                // The deadline passed or the fiber was canceled between the wait and this read.
                // The library has lost nothing, so let it ask again: the wait outside reports the
                // same error, and the stream stays usable.
                result = MBEDTLS_ERR_SSL_WANT_READ;
            } else if error != .NONE {
                stream.io_error = error;
                result = MBEDTLS_ERR_NET_RECV_FAILED;
            } else if stream.can_wait {
                stream.ahead_start = 0;
                stream.ahead_end = count;

                // A read that filled the buffer says the connection has more: read more next time.
                if count == stream.ahead.count {
                    stream.ahead_size = min(2 * stream.ahead_size, READ_AHEAD_MAX);
                } else {
                    stream.ahead_size = READ_AHEAD_MIN;
                }

                result = serve_ahead(stream, buffer, length);
            } else {
                result = cast(s32) count;
            }
        }
    }

    return result;
}

READ_AHEAD_MIN :: 16 * 1024;
READ_AHEAD_MAX :: 64 * 1024;

// Hands the library up to `length` of the bytes read ahead, and frees the buffer when they are used up.
serve_ahead :: (stream: *Tls_Stream, buffer: *u8, length: u64) -> s32 {
    count := min(stream.ahead_end - stream.ahead_start, cast(s64) length);

    memcpy(buffer, stream.ahead.data + stream.ahead_start, count);

    stream.ahead_start += count;

    if stream.ahead_start == stream.ahead_end {
        stream.ahead_start = 0;
        stream.ahead_end = 0;

        free(stream.ahead.data,, stream.allocator);

        stream.ahead = .{};
    }

    return cast(s32) count;
}

// Records the name a client sent (the library tells the server before it picks a certificate) and
// accepts every name.
sni_callback :: (data: *void, ssl: *mbedtls_ssl_context, name: *u8, length: u64) -> s32 #c_call {
    stream := cast(*Tls_Stream) jai_tls_ssl_user(ssl);

    count := cast(s64) length;

    if count > stream.peer_name_bytes.count count = stream.peer_name_bytes.count;

    memcpy(stream.peer_name_bytes.data, name, count);

    stream.peer_name_count = cast(u8) count;

    return 0;
}

// Sends what a read made the library produce on a fiber of its own, so that the read can go on
// (and a failure shows up as the stream being broken, to the next call).
flush_later :: (stream: *Tls_Stream) {
    if stream.out.count == 0 || stream.flusher_running return;

    stream.flusher_running = true;
    stream.users += 1;

    Io.spawn(flusher, stream);
}

flusher :: (stream: *Tls_Stream) {
    flush(stream, true);

    stream.flusher_running = false;
    stream.users -= 1;

    if stream.users == 0 && stream.closing release_stream(stream);
}

// Writes what the library produced to the connection, in order. Only one flush writes at a time
// (the others wait their turn, or, with `wait` off, leave their bytes to the one that is writing,
// which does not stop before `out` is empty). A call that must know its bytes are out, like a
// write, waits; a read that produced an alert or a key update hands it to `flush_later`.
// Deadlines and `cancel` apply as to any write. A failed write breaks the stream.
flush :: (stream: *Tls_Stream, wait: bool) -> Io.Io_Error {
    if stream.out.count == 0 return .NONE;

    if wait {
        error := Io.lock(*stream.flush_lock);

        if error != .NONE return error;
    } else if !Io.try_lock(*stream.flush_lock) {
        return .NONE;
    }

    defer Io.unlock(*stream.flush_lock);

    return flush_held(stream);
}

// `flush` for a caller that holds the lock.
flush_held :: (stream: *Tls_Stream) -> Io.Io_Error {
    // The write that held the lock failed and dropped what was queued, this caller's bytes among it.
    // A stream broken by a read still sends what it has queued: the alert that says why.
    if stream.send_failed return stream.broken;

    failure := Io.Io_Error.NONE;

    while stream.out.count > 0 && failure == .NONE {
        // Take everything there is: the library may add more while this waits, into a new buffer,
        // so the memory being written never moves.
        chunk := stream.out;

        stream.out = type_of(stream.out).{};
        stream.out.allocator = chunk.allocator;

        sent := 0;

        while sent < chunk.count {
            count, error := Io.write_some(stream.writer, .{ chunk.count - sent, chunk.data + sent });

            if error != .NONE {
                failure = error;

                break;
            }

            if count <= 0 {
                failure = .NO_SPACE;

                break;
            }

            sent += count;
        }

        array_free(chunk);
    }

    if failure != .NONE {
        array_reset(*stream.out);
        stream.send_failed = true;

        // A write that fails because the stream is being closed under it says so.
        if stream.closing failure = .CLOSED;

        if stream.broken == .NONE {
            stream.failure = io_error(failure);
            stream.broken = failure;
        }

        return failure;
    }

    return .NONE;
}

// The handshake

run_handshake :: (stream: *Tls_Stream) -> Tls_Error {
    while true {
        result, error := call_library(stream, .HANDSHAKE, null, 0);

        if error != .NONE return io_error(error);

        // The handshake messages (and the alert of a failed one) go out before waiting for the peer.
        flush_error := flush(stream, true);

        if flush_error != .NONE && result != 0 return io_error(flush_error);
        if result == 0 return ifx flush_error != .NONE then io_error(flush_error) else Tls_Error.{};

        if result == MBEDTLS_ERR_SSL_WANT_READ {
            error = wait_for_input(stream);

            if error != .NONE return io_error(error);

            continue;
        }

        return handshake_failure(stream, result);
    }

    return .{};
}

handshake_failure :: (stream: *Tls_Stream, result: s32) -> Tls_Error {
    if stream.io_error != .NONE return io_error(stream.io_error);

    if result == MBEDTLS_ERR_X509_CERT_VERIFY_FAILED {
        return verify_failure(mbedtls_ssl_get_verify_result(stream.ssl));
    }

    if result == MBEDTLS_ERR_SSL_CONN_EOF {
        return make_error(.IO, "the peer closed the connection during the handshake", result, .CONNECTION_RESET);
    }

    return from_stream(stream, .HANDSHAKE, result);
}

// The reasons mbedTLS found, in words.
verify_failure :: (flags: u32) -> Tls_Error {
    // Room for every reason: the library gives no text at all when they do not fit.
    buffer: [1024] u8;

    count := mbedtls_x509_crt_verify_info(buffer.data, buffer.count, temp_c_string(""), flags);
    text := string.{ max(count, 0), buffer.data };

    // One line per reason, each ending in a newline.
    for 0..text.count - 1 {
        if buffer[it] == #char "\n" buffer[it] = #char ";";
    }

    if text.count > 0 && buffer[text.count - 1] == #char ";" text.count -= 1;

    error := make_error(.VERIFY, text, MBEDTLS_ERR_X509_CERT_VERIFY_FAILED);

    error.verify_flags = flags;

    return error;
}

// Whether `name` is an IPv4 or IPv6 address, not a host name (no port, no brackets, no zone).
is_address_literal :: (name: string) -> bool {
    if name.count == 0 return false;

    colons := 0;

    for name {
        if it == #char "[" || it == #char "%" return false;
        if it == #char ":" colons += 1;
    }

    if colons == 1 return false;

    _, ok := Io.parse_address(name);

    return ok;
}

// A server certificate must list the address a client connected by as an iPAddress (RFC 9525
// section 6.4); a dNSName that looks like the address does not count.
verify_address :: (stream: *Tls_Stream, name: string) -> Tls_Error {
    address, ok := Io.parse_address(name);

    if !ok return verify_failure(MBEDTLS_X509_BADCERT_CN_MISMATCH);

    wanted: [] u8 = .{ ifx address.family == .IPV4 then 4 else 16, address.bytes.data };

    names: Certificate_Names;

    defer free_certificate_names(*names);

    if !certificate_names(peer_certificate_der(stream), *names) return verify_failure(MBEDTLS_X509_BADCERT_CN_MISMATCH);

    for names.addresses {
        if it.count == wanted.count && memcmp(it.data, wanted.data, wanted.count) == 0 return .{};
    }

    return verify_failure(MBEDTLS_X509_BADCERT_CN_MISMATCH);
}

// A host name is matched against the dNSName entries only (RFC 9525 section 6.3). The library also
// accepts a URI entry that spells the name, and the subject's common name, which this refuses.
verify_dns_name :: (stream: *Tls_Stream, name: string) -> Tls_Error {
    names: Certificate_Names;

    defer free_certificate_names(*names);

    if certificate_names(peer_certificate_der(stream), *names) {
        for names.dns if dns_entry_matches(it, name) return .{};
    }

    return verify_failure(MBEDTLS_X509_BADCERT_CN_MISMATCH);
}

// Whether the dNSName `entry` names `name`, ignoring ASCII case. A leading "*." stands for exactly
// one label (RFC 9525 section 6.3).
dns_entry_matches :: (entry: string, name: string) -> bool {
    if equal_nocase(entry, name) return true;
    if entry.count < 3 || entry[0] != #char "*" || entry[1] != #char "." return false;

    dot := 0;

    while dot < name.count && name[dot] != #char "." dot += 1;

    if dot == 0 || dot == name.count return false;

    return equal_nocase(.{ entry.count - 1, entry.data + 1 }, .{ name.count - dot, name.data + dot });
}

// A second look at the peer's certificate chain, by the verifier the config names (the operating
// system's, or the user's).
verify_externally :: (stream: *Tls_Stream, verify: Tls_Verify_Proc, data: *void, server_name: string) -> Tls_Error {
    chain: [..][] u8;

    defer array_free(chain);

    certificate := mbedtls_ssl_get_peer_cert(stream.ssl);

    while certificate {
        length: u64;
        der := jai_tls_crt_der(certificate, *length);

        array_add(*chain, .{ cast(s64) length, der });

        certificate = jai_tls_crt_next(certificate);
    }

    if chain.count == 0 return make_error(.VERIFY, "the peer sent no certificate");

    reason := verify(chain, server_name, data);

    if reason.count > 0 return make_error(.VERIFY, reason);

    return .{};
}
