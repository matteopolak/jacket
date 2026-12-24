// Entries of an ICO may name the same bytes. A payload that cannot be decoded is not decoded again for
// each of them, so a small file cannot ask for its size times its entries.
#import "Basic";
#import "Extensions/Image";

ENTRIES :: 65535;

put :: (file: string, at: s64, value: s64, count: s64) {
    for 0..count - 1 file[at + it] = cast,trunc(u8) (value >> (8 * it));
}

// An ICO whose entries all name `payload`, from `shorter` bytes less for each entry.
make :: (payload: [] u8, entries: s64, shorter: s64) -> [] u8 {
    start := 6 + 16 * entries;
    file := alloc_string(start + payload.count);

    memset(file.data, 0, start);
    put(file, 2, 1, 2);
    put(file, 4, entries, 2);

    for 0..entries - 1 {
        put(file, 6 + 16 * it + 8, payload.count - it * shorter, 4);
        put(file, 6 + 16 * it + 12, start, 4);
    }

    memcpy(file.data + start, payload.data, payload.count);

    return cast([] u8) file;
}

main :: () {
    image := make_image(256, 256, .RGBA8);
    sound := encode_image(image, .PNG);
    decoded, fine := decode_ico(make(sound, 3, 0));

    assert(fine.kind == .NONE && decoded.width == 256);

    // The header of that image and a long chunk whose checksum is wrong, which only shows once all of
    // it is read. The bytes after it let every entry end somewhere else.
    HEADER :: 33;
    CHUNK :: 2000000;

    damaged := alloc_string(HEADER + CHUNK + ENTRIES + 100);

    memset(damaged.data, 0, damaged.count);
    memcpy(damaged.data, sound.data, HEADER);
    damaged[HEADER + 1] = CHUNK >> 16;
    damaged[HEADER + 2] = (CHUNK >> 8) & 0xff;
    damaged[HEADER + 3] = CHUNK & 0xff;
    memcpy(damaged.data + HEADER + 4, "IDAT".data, 4);

    for shorter: 0..1 {
        _, error := decode_ico(make(cast([] u8) damaged, ENTRIES, shorter));

        assert(error.kind == .CORRUPT && error.message == "PNG chunk checksum mismatch", "% %", error.kind, error.message);
    }

    // An entry after many that fail is still found.
    start := 6 + 16 * 3;
    mixed := alloc_string(start + damaged.count + sound.count);

    memcpy(mixed.data, make(sound, 3, 0).data, start);
    put(mixed, 6 + 8, damaged.count, 4);
    put(mixed, 6 + 16 + 8, sound.count, 4); // past the end, so nothing of it is read
    put(mixed, 6 + 16 + 12, mixed.count - 1, 4);
    memcpy(mixed.data + start, damaged.data, damaged.count);
    memcpy(mixed.data + start + damaged.count, sound.data, sound.count);
    put(mixed, 6 + 16 * 2 + 8, sound.count, 4);
    put(mixed, 6 + 16 * 2 + 12, start + damaged.count, 4);
    found, last := decode_ico(cast([] u8) mixed);

    assert(last.kind == .NONE && found.width == 256);
    print("ok\n");
}

//= stdout
//| ok
