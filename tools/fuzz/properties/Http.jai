REQUEST_PARTS :: string.["GET / HTTP/1.1\r\nHost: a\r\n\r\n", "POST /x?y=1 HTTP/1.1\r\nHost: example.org\r\nContent-Length: 5\r\n\r\nhello", "POST /u HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n5;e=\"v\"\r\nhello\r\n0\r\nT: 1\r\n\r\n", "CONNECT a:443 HTTP/1.1\r\nHost: a:443\r\n\r\n", "GET http://a/b HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n", "OPTIONS * HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\n\r\n", "GET / HTTP/1.0\r\n\r\n", "HEAD /h HTTP/1.1\r\nHost: a\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n"];
RESPONSE_PARTS :: string.["HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi", "HTTP/1.1 204 No Content\r\n\r\n", "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n", "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n", "HTTP/1.0 200 OK\r\n\r\nuntil close", "HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"];
NOISE :: string.["\r\n", "\n", "\r", ": ", ":", " ", "\t", "Content-Length: ", "Transfer-Encoding: chunked", "Host: ", "0", "9999999999999999999", ";", "\"", "\\", "%", "\x00", "\xff"];

// A message of the shapes the parser distinguishes, glued from valid ones and noise, or plain bytes.
http_random_message :: (r: *Rng, kind: Target.Parser_Kind) -> string {
    if chance(r, 4) return gen(r, string);

    builder: String_Builder;

    for 0..below(r, 2) {
        if kind == .REQUEST append(*builder, REQUEST_PARTS[below(r, REQUEST_PARTS.count)]);
        else append(*builder, RESPONSE_PARTS[below(r, RESPONSE_PARTS.count)]);
    }

    text := builder_to_string(*builder,, temp);
    bytes: [..] u8;
    bytes.allocator = temp;
    array_add(*bytes, ..cast([] u8) text);

    for 1..below(r, 4) {
        if bytes.count == 0 break;

        at := below(r, bytes.count);
        what := below(r, 4);

        if what == 0 bytes[at] ^= cast(u8) (1 << cast(u8) below(r, 8));
        else if what == 1 array_ordered_remove_by_index(*bytes, at);
        else if what == 2 for cast([] u8) NOISE[below(r, NOISE.count)] array_insert_at(*bytes, it, at + it_index);
        else bytes.count = at;
    }

    return string.{ bytes.count, bytes.data };
}

// Every event the parser raises for the bytes, fed `piece` at a time (0: all at once), body bytes joined.
http_summary :: (input: string, kind: Target.Parser_Kind, limits: Target.Limits, piece: int, simd: bool) -> string {
    saved := Target.http_use_simd;

    defer Target.http_use_simd = saved;
    Target.http_use_simd = simd;

    parser: Target.Parser;

    Target.parser_init(*parser, kind, limits);
    defer Target.parser_free(*parser);
    if kind == .RESPONSE parser.response_to = cast(Target.Method) below_pick(input.count);

    builder: String_Builder;
    body: [..] u8;
    body.allocator = temp;
    at := 0;

    flush :: (builder: *String_Builder, body: *[..] u8) {
        if body.count == 0 return;
        print_to_builder(builder, "BODY %\n", string.{ body.count, body.data });
        body.count = 0;
    }

    for 1..20000 {
        count := input.count - at;
        if piece > 0 count = min(count, piece);

        data: [] u8 = .{ count, input.data + at };
        used, event := Target.parse(*parser, data);

        assert(used >= 0 && used <= count, "parse uses no more than it is given");
        at += used;

        if event.kind == {
            case .BODY;
                array_add(*body, ..event.data);
            case .NEED_MORE;
                if at >= input.count {
                    flush(*builder, *body);
                    break;
                }
            case .HEAD;
                flush(*builder, *body);
                head := parser.head;

                print_to_builder(*builder, "HEAD % % % % % % %\n", head.method_text, head.target, head.status, head.reason, head.version, head.body, head.headers.count);

                for head.headers print_to_builder(*builder, " %: %\n", it.name, it.value);
            case .END;
                flush(*builder, *body);
                print_to_builder(*builder, "END %\n", parser.trailers.count);
            case .ERROR;
                flush(*builder, *body);
                print_to_builder(*builder, "ERROR % %\n", parser.error.kind, parser.error.offset);
                break;
            case;
                flush(*builder, *body);
                print_to_builder(*builder, "%\n", event.kind);
                break;
        }
    }

    event := Target.parse_eof(*parser);

    print_to_builder(*builder, "EOF % %\n", event.kind, parser.error.kind);

    return builder_to_string(*builder,, temp);
}

below_pick :: (n: int) -> int {
    return n % 3;
}

http_random_limits :: (r: *Rng) -> Target.Limits {
    limits: Target.Limits;

    if chance(r, 3) {
        limits.max_line_size = 40;
        limits.max_head_size = 120;
        limits.max_headers = 3;
        limits.max_body_size = 16;
        limits.max_trailer_size = 20;
        limits.max_chunk_extension = 8;
    }

    limits.require_host = !chance(r, 4);
    limits.skip_leading_empty_lines = !chance(r, 4);

    return limits;
}

// The parser reports the same events however the bytes are split, and with or without the vector scans.
fuzz_http_parser_split :: (r: *Rng) {
    kind := cast(Target.Parser_Kind) below(r, 2);
    input := http_random_message(r, kind);
    limits := http_random_limits(r);

    whole := http_summary(input, kind, limits, 0, true);
    scalar := http_summary(input, kind, limits, 0, false);
    pieces := http_summary(input, kind, limits, 1 + below(r, 9), true);

    if whole != scalar || whole != pieces print("input: %\nwhole:\n%\nscalar:\n%\npieces:\n%\n", input, whole, scalar, pieces);

    assert(whole == scalar, "vector and scalar scans agree");
    assert(whole == pieces, "splitting the input does not change the events");
}

// An HTTP date prints and reads back, for any second in the supported years.
fuzz_http_date_round_trip :: (r: *Rng) {
    seconds := cast(s64) (gen(r, u64) % 253402300800);
    text: [Target.HTTP_DATE_SIZE] u8;

    Target.format_http_date(seconds, *text);
    back, ok := Target.parse_http_date(string.{ text.count, text.data });

    assert(ok && back == seconds, "an HTTP date reads back");
}

// Percent-encoding then decoding returns the text.
fuzz_http_percent_round_trip :: (r: *Rng) {
    input := gen(r, string);

    encoded := Target.percent_encode(input);

    defer free(encoded);
    decoded := Target.percent_decode(encoded);

    defer if decoded.data != encoded.data free(decoded);

    assert(decoded == input, "percent encoding round trips");
}
