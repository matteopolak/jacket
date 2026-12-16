// Complete protocol payloads reject trailing bytes and bound all concatenated gzip members.
#load "support/helpers.jai";

main :: () {
    for container: Deflate_Container.[.RAW, .ZLIB, .GZIP] {
        packed := deflate(bytes_of("first"), container);

        defer free(packed.data);
        output, error_ok := inflate(packed, container, .{ max_output = 5 });
        ok := error_ok.kind == .NONE;

        check(ok && same_bytes(output, bytes_of("first")), "one complete stream");
        if output.data free(output.data);

        extra := NewArray(packed.count + 1, u8);

        defer free(extra.data);
        memcpy(extra.data, packed.data, packed.count);
        extra[packed.count] = 0x7f;
        output, error_ok = inflate(extra, container, .{ max_output = 100 });
        ok = error_ok.kind == .NONE;
        check(!ok && output.count == 0 && !output.data, "trailing garbage rejected atomically");
    }

    first := deflate(bytes_of("first"), .GZIP);
    second := deflate(bytes_of("second"), .GZIP);
    empty := deflate(.[], .GZIP);

    defer free(first.data);
    defer free(second.data);
    defer free(empty.data);
    joined := NewArray(first.count + empty.count + second.count, u8);

    defer free(joined.data);
    memcpy(joined.data, first.data, first.count);
    memcpy(joined.data + first.count, empty.data, empty.count);
    memcpy(joined.data + first.count + empty.count, second.data, second.count);
    output, error_ok := inflate(joined, .GZIP, .{ max_output = 11 });
    ok := error_ok.kind == .NONE;

    check(ok && same_bytes(output, bytes_of("firstsecond")), "all gzip members and empty member decoded");
    if output.data free(output.data);

    output, error_ok = inflate(joined, .GZIP, .{ max_output = 10 });
    ok = error_ok.kind == .NONE;
    check(!ok && !output.data && output.count == 0, "aggregate decompressed limit");

    joined[joined.count - 8] ^= 1;
    output, error_ok = inflate(joined, .GZIP, .{ max_output = 100 });
    ok = error_ok.kind == .NONE;
    check(!ok && !output.data, "later member CRC checked before returning any payload");
    output, error_ok = inflate(.[], .GZIP, .{ max_output = 100 });
    ok = error_ok.kind == .NONE;
    check(!ok && !output.data, "empty input is not a gzip stream");
    output, error_ok = inflate(first, .GZIP, .{ max_output = -1 });
    ok = error_ok.kind == .NONE;
    check(!ok && !output.data, "negative output bound rejected");
    assert(failures == 0);
    print("ok\n");
}

//= exit 0
