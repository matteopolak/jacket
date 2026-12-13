// The HTTP/2 codecs (HPACK and the frame layer) are private to the module, so the hooks load
// their files, as the module's own HPACK test does.
#import "Extensions/Http";
#load "../../../stdlib/Extensions/Http/bytes.jai";
#load "../../../stdlib/Extensions/Http/h2_frame.jai";
#load "../../../stdlib/Extensions/Http/hpack.jai";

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

HPACK_NAMES :: string.[":method", ":path", ":status", "accept", "authorization", "cookie", "content-type", "x-a", "x-token", "set-cookie", "user-agent"];
HPACK_VALUES :: string.["", "GET", "/", "200", "gzip, deflate", "text/plain; charset=utf-8"];

// A header field name: a lowercase one HPACK knows, one of arbitrary lowercase letters, or any bytes
// lowered (the encoder needs lowercase names; the decoder takes whatever it is given).
hpack_random_name :: (r: *Rng) -> string {
    if chance(r, 2) return HPACK_NAMES[below(r, HPACK_NAMES.count)];

    name := copy_temporary_string(gen(r, string));

    for 0..name.count - 1 if name[it] >= #char "A" && name[it] <= #char "Z" name[it] += 32;

    return name;
}

hpack_random_value :: (r: *Rng) -> string {
    if chance(r, 3) return HPACK_VALUES[below(r, HPACK_VALUES.count)];
    return gen(r, string);
}

// A run of header blocks reads back field for field, the decoder's dynamic table stays the same as
// the encoder's (entries and size), and table-size changes between blocks are announced and obeyed.
fuzz_http_hpack_round_trip :: (r: *Rng) {
    limit := ifx chance(r, 3) then below(r, 300) else 4096;
    encoder: Hpack_Encoder;
    decoder: Hpack_Decoder;

    hpack_encoder_init(*encoder, limit);
    hpack_decoder_init(*decoder, limit);
    defer hpack_encoder_free(*encoder);
    defer hpack_decoder_free(*decoder);

    names: [..] string;
    values: [..] string;

    names.allocator = temp;
    values.allocator = temp;

    for 0..below(r, 4) {
        if chance(r, 4) hpack_encoder_limit(*encoder, below(r, limit + 1));

        out: [..] u8;

        defer array_reset(*out);
        names.count = 0;
        values.count = 0;

        hpack_encode_start(*encoder, *out);

        for 0..below(r, 6) {
            name := hpack_random_name(r);
            value := hpack_random_value(r);

            array_add(*names, name);
            array_add(*values, value);
            hpack_encode_field(*encoder, *out, name, value);
        }

        block: Hpack_Block;

        defer hpack_block_free(*block);

        assert(hpack_decode(*decoder, out, -1, *block) == .NO_ERROR, "an encoded block decodes");
        assert(!block.too_large && block.fields.count == names.count, "every field comes back");
        for block.fields assert(it.name == names[it_index] && it.value == values[it_index], "fields read back in order");

        assert(decoder.table.size == encoder.table.size && decoder.table.count == encoder.table.count, "the dynamic tables agree");
        assert(decoder.table.max_size == encoder.table.max_size, "the table size change was announced");

        for 0..decoder.table.count - 1 {
            ours := hpack_table_at(*decoder.table, it);
            theirs := hpack_table_at(*encoder.table, it);

            assert(ours.name == theirs.name && ours.value == theirs.value, "the dynamic table entries agree");
        }
    }
}

// Arbitrary bytes as header blocks, one after another on one decoder: no crash, the table stays
// within the size announced, and a block under the list limit holds no more than the limit.
fuzz_http_hpack_damaged :: (r: *Rng) {
    limit := ifx chance(r, 2) then below(r, 200) else 4096;
    max_list := ifx chance(r, 2) then below(r, 300) else -1;
    decoder: Hpack_Decoder;

    hpack_decoder_init(*decoder, limit);
    defer hpack_decoder_free(*decoder);

    for 0..below(r, 3) {
        input := gen(r, string);
        block: Hpack_Block;

        defer hpack_block_free(*block);

        error := hpack_decode(*decoder, cast([] u8) input, max_list, *block);

        assert(error == .NO_ERROR || error == .COMPRESSION_ERROR, "a damaged block is a compression error");
        assert(decoder.table.size <= decoder.table.max_size && decoder.table.max_size <= limit, "the table stays within the announced size");
        if error != .NO_ERROR break;

        total := 0;
        for block.fields total += it.name.count + it.value.count + HPACK_ENTRY_OVERHEAD;
        if max_list >= 0 assert(total <= max_list, "kept fields stay within the list limit");
        if !block.too_large && max_list >= 0 assert(total <= max_list, "a block within the limit is whole");
    }
}

// The Huffman code reads back any bytes, at the size it predicts; a damaged code never crashes.
fuzz_http_hpack_huffman :: (r: *Rng) {
    input := gen(r, string);
    encoded: [..] u8;
    decoded: [..] u8;

    defer array_reset(*encoded);
    defer array_reset(*decoded);

    hpack_huffman_encode(*encoded, input);
    assert(encoded.count == hpack_huffman_size(input), "the Huffman size is exact");
    assert(hpack_huffman_decode(encoded, *decoded), "encoded text decodes");
    assert(string.{ decoded.count, decoded.data } == input, "the Huffman code round trips");

    if encoded.count == 0 return;

    encoded[below(r, encoded.count)] ^= cast(u8) (1 << cast(u8) below(r, 8));
    decoded.count = 0;
    hpack_huffman_decode(encoded, *decoded);
}

// A header block split into HEADERS and CONTINUATION frames reads back from the frame headers and
// payloads; a padded or prioritised HEADERS or DATA payload never reaches outside the frame.
fuzz_http_h2_frames :: (r: *Rng) {
    block := cast([] u8) gen(r, string);
    max_frame := 1 + below(r, 40);
    stream := cast(u32) (1 + below(r, 0x7fffffff));
    out: [..] u8;

    defer array_reset(*out);

    h2_put_headers(*out, stream, block, chance(r, 2), max_frame);

    joined: [..] u8;

    defer array_reset(*joined);
    at := 0;
    ended := false;
    first := true;

    while at < out.count {
        assert(out.count - at >= H2_FRAME_HEADER_SIZE, "frames are whole");
        header := h2_decode_header(array_view(out, at, H2_FRAME_HEADER_SIZE));

        assert(!ended, "nothing follows END_HEADERS");
        assert(header.type == ifx first then H2_Frame_Type.HEADERS else .CONTINUATION, "HEADERS, then CONTINUATION");
        assert(header.stream == stream && header.length <= max_frame, "frames keep the stream and size");
        at += H2_FRAME_HEADER_SIZE;
        assert(at + header.length <= out.count, "a frame's payload is inside the output");
        array_add(*joined, ..array_view(out, at, header.length));
        at += header.length;
        ended = (header.flags & H2_END_HEADERS) != 0;
        first = false;
    }

    assert(ended && joined.count == block.count, "the last frame ends the headers");
    for block assert(joined[it_index] == it, "the header block reads back");

    payload := cast([] u8) gen(r, string);
    flags := gen(r, u8);
    data, data_error := h2_data_payload(flags, payload);

    if data_error == .NO_ERROR && data.count > 0 assert(data.data >= payload.data && data.data + data.count <= payload.data + payload.count, "DATA stays inside its frame");

    headers, headers_error := h2_headers_payload(flags, payload);

    if headers_error == .NO_ERROR && headers.count > 0 assert(headers.data >= payload.data && headers.data + headers.count <= payload.data + payload.count, "HEADERS stays inside its frame");
}
