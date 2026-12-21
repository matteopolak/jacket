// Transfer codings (RFC 9112 6.1, 6.3, 7): the body is framed by the last coding, and the codings
// before chunked are undone afterwards. Every message also runs one byte at a time.
//
//     jaic stdlib/Extensions/Http/tests/transfer-coding.jai -interp

#load "support/support.jai";

// The codings of a head, as `name,name`.
codings_of :: (d: *Driver) -> string {
    builder: String_Builder;

    for d.parser.head.codings {
        if it_index > 0 append(*builder, ",");

        append(*builder, tprint("%", it));
    }

    return builder_to_string(*builder,, temp);
}

request_of :: (codings: string, rest := "\r\n5\r\nWorld\r\n0\r\n\r\n") -> string {
    return tprint("POST / HTTP/1.1\r\nHost: a\r\n%\r\n%", codings, rest);
}

main :: () {
    // ---- Requests: chunked last, anything before it is a coding to undo.
    for 0..1 {
        d := make_driver(.REQUEST);

        defer free_driver(d);

        text := ifx it == 0 then request_of("Transfer-Encoding: deflate, chunked") else request_of("Transfer-Encoding: deflate\r\nTransfer-Encoding: chunked");

        drive(d, text);

        check(d.ends == 1, "deflate, chunked is framed by chunked");
        check(d.parser.head.body == .CHUNKED, "deflate, chunked is a chunked body");
        check(codings_of(d) == "DEFLATE,CHUNKED", tprint("the codings of deflate, chunked: %", codings_of(d)));
        check(body_text(d) == "World", "the chunks are removed and the coding is left to the reader");
    }

    d := make_driver(.REQUEST);

    defer free_driver(d);

    drive(d, request_of("Transfer-Encoding: x-gzip, GZIP, Chunked"));
    check(codings_of(d) == "GZIP,GZIP,CHUNKED", tprint("x-gzip is gzip, names ignore case: %", codings_of(d)));

    e := make_driver(.REQUEST);

    defer free_driver(e);

    drive(e, request_of("Transfer-Encoding: chunked"));
    check(codings_of(e) == "CHUNKED", "plain chunked");

    // ---- Requests: a coding we cannot decode is 501 (6.1); chunked not last is 400 (6.3).
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: pigeons")) == .UNSUPPORTED_TRANSFER_ENCODING, "an unknown coding alone");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: pigeons, chunked")) == .UNSUPPORTED_TRANSFER_ENCODING, "an unknown coding before chunked");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: gzip, compress, chunked")) == .UNSUPPORTED_TRANSFER_ENCODING, "compress is not decoded");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: identity, chunked")) == .UNSUPPORTED_TRANSFER_ENCODING, "identity is not a coding");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: chunked, gzip")) == .BAD_TRANSFER_ENCODING, "chunked is not last in a request");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: chunked, pigeons")) == .BAD_TRANSFER_ENCODING, "chunked is not last, whatever follows");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: gzip")) == .BAD_TRANSFER_ENCODING, "a request that does not end in chunked");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: gzip, chunked, chunked")) == .BAD_TRANSFER_ENCODING, "chunked twice");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: chunkedchunked")) == .BAD_TRANSFER_ENCODING, "chunkedchunked is no coding name");
    check(error_kind_of(.REQUEST, request_of("Transfer-Encoding: gzip, chunkedchunked")) == .BAD_TRANSFER_ENCODING, "chunkedchunked after another coding");

    finish();
}

//= exit 0
