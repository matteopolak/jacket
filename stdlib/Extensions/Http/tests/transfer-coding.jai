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

    // ---- Responses: chunked last frames the body by chunks; otherwise it ends with the connection (6.3).
    f := make_driver(.RESPONSE);

    defer free_driver(f);

    drive(f, "HTTP/1.1 200 OK\r\nTransfer-Encoding: deflate, chunked\r\n\r\n5\r\nWorld\r\n0\r\n\r\n");
    check(f.parser.head.body == .CHUNKED && f.ends == 1 && body_text(f) == "World", "a response coded and chunked");
    check(codings_of(f) == "DEFLATE,CHUNKED", "the codings of a coded, chunked response");

    for 0..3 {
        text: string;

        if it == 0 text = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, deflate\r\n\r\nWorld";
        if it == 1 text = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: identity\r\n\r\nWorld";
        if it == 2 text = "HTTP/1.1 200 OK\r\nTransfer-Encoding: pigeons\r\n\r\nWorld";
        if it == 3 text = "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nWorld";

        g := make_driver(.RESPONSE);

        defer free_driver(g);

        drive(g, text);

        check(g.parser.head.body == .UNTIL_CLOSE, tprint("a response whose last coding is not chunked ends with the connection: %", it));
        check(!g.parser.head.keep_alive, tprint("and the connection cannot be reused: %", it));
        check(body_text(g) == "World" && g.ends == 0, tprint("the body is handed over undecoded: %", it));
        check(parse_eof(*g.parser).kind == .END, tprint("and the close ends it: %", it));
    }

    check(error_kind_of(.RESPONSE, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunkedchunked\r\n\r\n2\r\nOK\r\n0\r\n\r\n") == .BAD_TRANSFER_ENCODING, "chunkedchunked in a response");
    check(error_kind_of(.RESPONSE, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, chunked\r\n\r\n") == .BAD_TRANSFER_ENCODING, "chunked twice in a response");
    check(error_kind_of(.RESPONSE, "HTTP/1.1 200 OK\r\nTransfer-Encoding: \r\n\r\n") == .BAD_TRANSFER_ENCODING, "an empty list in a response");

    // ---- A 101 or other 1xx has no content, whatever the framing headers say (RFC 9112 6.3, RFC 9110 15.2).
    for 0..1 {
        text := ifx it == 0 then "HTTP/1.1 101 Switching Protocols\r\nConnection: upgrade\r\nUpgrade: h2c\r\nContent-Length: 4\r\n\r\nbodyproto" else "HTTP/1.1 101 Switching Protocols\r\nConnection: upgrade\r\nUpgrade: h2c\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nbo\r\n0\r\n\r\nproto";

        g := make_driver(.RESPONSE);

        defer free_driver(g);

        drive(g, text);

        check(g.parser.head.body == .NONE && body_text(g) == "", tprint("a 101 has no body: %", it));
        check(g.last == .SWITCHED && g.ends == 1, tprint("a 101 is an upgrade: %", it));
    }

    h := make_driver(.RESPONSE);

    defer free_driver(h);

    drive(h, "HTTP/1.1 100 Continue\r\nContent-Length: 4\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi");
    check(h.heads == 2 && body_text(h) == "hi" && h.ends == 2, "a 100 ends at its header section");

    // ---- A Connection value that is not a token list still closes when it holds close.
    k := make_driver(.REQUEST);

    defer free_driver(k);

    drive(k, "GET / HTTP/1.1\r\nHost: a\r\nConnection: close foo\r\n\r\nGET / HTTP/1.1\r\nHost: a\r\n\r\n");
    check(!k.parser.head.keep_alive && k.last == .ERROR && k.parser.error.kind == .DATA_AFTER_CLOSE, "`close foo` closes the connection");

    finish();
}

//= exit 0
