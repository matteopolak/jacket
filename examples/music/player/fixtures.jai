// Test-time 16-bit mono sine sweep, deterministic header and no asset checked into git. `info` is a
// list of RIFF INFO item ids and texts, alternating (`.["INAM", "Title", "IART", "Artist"]`); when it is
// not empty, a LIST/INFO chunk follows the samples.
write_sweep :: (path: string, rate: s32 = 8000, frames: s64 = 8000, info: [] string = .[]) -> bool {
    list_size: s64;

    for item: info {
        // Id, size and text with its NUL, padded to an even length.
        if it_index % 2 == 1 list_size += 8 + ((item.count + 1 + 1) / 2) * 2;
    }

    if list_size > 0 list_size += 12;

    bytes := NewArray(44 + frames * 2 + list_size, u8);

    defer array_free(bytes);
    memcpy(bytes.data, "RIFF".data, 4);
    put32(bytes.data + 4, cast(u32) (bytes.count - 8));
    memcpy(bytes.data + 8, "WAVEfmt ".data, 8);
    put32(bytes.data + 16, 16);
    bytes[20] = 1;
    bytes[22] = 1;
    put32(bytes.data + 24, cast(u32) rate);
    put32(bytes.data + 28, cast(u32) rate * 2);
    bytes[32] = 2;
    bytes[34] = 16;
    memcpy(bytes.data + 36, "data".data, 4);
    put32(bytes.data + 40, cast(u32) frames * 2);
    phase: float64;

    for i: 0..frames - 1 {
        frequency := 110.0 + 990.0 * cast(float64) i / frames;
        value := cast(s16) (sin(phase) * 12000);

        phase += DTAU * frequency / rate;
        bits := cast,no_check(u16) value;

        bytes[44 + i * 2] = cast,trunc(u8) bits;
        bytes[45 + i * 2] = cast,trunc(u8) (bits >> 8);
    }

    at := 44 + frames * 2;

    if list_size > 0 {
        memcpy(bytes.data + at, "LIST".data, 4);
        put32(bytes.data + at + 4, cast(u32) (list_size - 8));
        memcpy(bytes.data + at + 8, "INFO".data, 4);
        at += 12;

        for 0..info.count / 2 - 1 {
            id := info[it * 2];
            text := info[it * 2 + 1];

            memcpy(bytes.data + at, id.data, 4);
            put32(bytes.data + at + 4, cast(u32) (text.count + 1));
            memcpy(bytes.data + at + 8, text.data, text.count);
            at += 8 + ((text.count + 2) / 2) * 2;
        }
    }

    return write_entire_file(path, .{ bytes.count, bytes.data });
}

#scope_file
put32 :: (p: *u8, value: u32) {
    for i: 0..3 p[i] = cast,trunc(u8) (value >> (i * 8));
}
