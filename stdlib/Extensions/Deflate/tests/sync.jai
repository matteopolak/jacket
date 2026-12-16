#import "Basic";
#import "Extensions/Deflate";

main :: () {
    input := cast([] u8) "hello hello hello";
    packed := deflate(input, .MESSAGE);

    defer free(packed.data);
    plain, error_ok := inflate(packed, .MESSAGE, .{ max_output = 1024 });
    ok := error_ok.kind == .NONE;

    assert(ok && cast(string) plain == cast(string) input);
    free(plain.data);
    _, error_ok = inflate(packed, .MESSAGE, .{ max_output = 2 });
    ok = error_ok.kind == .NONE;
    assert(!ok);
    // zlib Z_SYNC_FLUSH, second message depends on the first message's dictionary.
    plain, error_ok = inflate(u8.[0xCA, 0x40, 0x17, 0, 0], .MESSAGE, .{ dictionary = input, max_output = 1024 });
    ok = error_ok.kind == .NONE;
    assert(ok && cast(string) plain == "hello hello hello");
    free(plain.data);
    data := NewArray(2048, u8);

    defer free(data.data);
    for i: 0..1023 data[i] = cast(u8) ((i * 71 + i / 256) % 256);

    memcpy(data.data + 1024, data.data, 1024);
    seeded := deflate(input, .MESSAGE, .{ level = 6, dictionary = input });

    defer free(seeded.data);
    assert(seeded.count < packed.count);
    plain, error_ok = inflate(seeded, .MESSAGE, .{ dictionary = input, max_output = 1024 });
    ok = error_ok.kind == .NONE;
    assert(ok && cast(string) plain == cast(string) input);
    free(plain.data);
    large := deflate(data, .MESSAGE);

    defer free(large.data);
    _, error_valid := inflate(large, .MESSAGE, .{ max_output = 2048, window_bits = 8 });
    valid := error_valid.kind == .NONE;

    assert(!valid);

    // A small window still compresses, and never reaches past it.
    for bits: 8..15 {
        repeated := NewArray(4000, u8);

        defer free(repeated.data);
        for *repeated it.* = cast,trunc(u8) ((it_index % 100) * 37 + (it_index % 100) / 7);

        narrow := deflate(repeated, .MESSAGE, .{ level = 6, window_bits = bits });

        defer free(narrow.data);
        assert(narrow.count < repeated.count / 4, "window bits % stored the message: % of %", bits, narrow.count, repeated.count);
        plain, error_ok = inflate(narrow, .MESSAGE, .{ max_output = 4000, window_bits = bits });
        ok = error_ok.kind == .NONE;
        assert(ok && cast(string) plain == cast(string) repeated);
        free(plain.data);
    }

    // Matches at 300 bytes back are out of reach of an 8-bit window: the message must still decode with one.
    far := NewArray(1200, u8);

    defer free(far.data);
    for i: 0..299 far[i] = cast(u8) ((i * 71 + i / 256) % 256);

    memcpy(far.data + 300, far.data, 300);
    memcpy(far.data + 600, far.data, 600);

    small := deflate(far, .MESSAGE, .{ level = 6, window_bits = 8 });

    defer free(small.data);
    plain, error_ok = inflate(small, .MESSAGE, .{ max_output = 1200, window_bits = 8 });
    ok = error_ok.kind == .NONE;
    assert(ok && cast(string) plain == cast(string) far);
    free(plain.data);
}

//= exit 0
