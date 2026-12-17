// test: only(.LINUX,.MACOS,.WASM)
// The ICO/DIB layout from its published description: a 6-byte directory header, 16-byte entries,
// then per image a 40-byte BITMAPINFOHEADER with a doubled height, bottom-up pixel rows and a
// 1-bit AND mask padded to 32-bit rows. Encoding must follow it and decoding must read it back.
#import "Basic";
Icons :: #import "Ico_File";
Image :: #import "Extensions/Image";

u16_at :: (data: string, at: int) -> u32 {
    return (cast(u32) data[at]) | ((cast(u32) data[at + 1]) << 8);
}

u32_at :: (data: string, at: int) -> u32 {
    return u16_at(data, at) | (u16_at(data, at + 2) << 16);
}

// Row-distinct, column-distinct BGRA source: top-down, as image files store it.
make_source :: (size: int) -> [] u8 {
    pixels := NewArray(size * size * 4, u8);

    for row: 0..size - 1 for column : 0..size - 1 {
        at := (row * size + column) * 4;
        pixels[at] = cast,trunc(u8) (row * 10 + 1);
        pixels[at + 1] = cast,trunc(u8) (column * 10 + 2);
        pixels[at + 2] = cast,trunc(u8) (100 + row + column);
        pixels[at + 3] = 255;
    }

    return pixels;
}

check_sizes :: () {
    // 40-byte header, comp bytes per pixel, one mask bit per pixel in 32-bit rows.
    image, mask, total := Icons.get_bytes_for_image(4, 16);

    assert(image == 40 + 16 * 16 * 4 && mask == 4 * 16 && total == image + mask);
    image, mask, total = Icons.get_bytes_for_image(3, 48);
    assert(image == 40 + 48 * 48 * 3 && mask == 8 * 48 && total == image + mask);
    assert(Icons.get_total_bytes_for_size(4, 256) == 40 + 256 * 256 * 4 + 32 * 256);
}

check_header :: (file: string, comp: int) {
    sizes := int.[256, 128, 48, 32, 16];

    // Directory header: reserved 0, type 1 (icon), five images.
    assert(u16_at(file, 0) == 0 && u16_at(file, 2) == 1 && u16_at(file, 4) == 5);

    offset := 6 + 5 * 16;

    for size, index: sizes {
        entry := 6 + 16 * index;
        stride := ((size * comp * 8 + 31) / 32) * 4;
        mask_stride := ((size + 31) / 32) * 4;
        expected := 40 + stride * size + mask_stride * size;

        // Width and height bytes (0 means 256), no palette, reserved zero, one plane.
        assert(file[entry] == cast,trunc(u8) size && file[entry + 1] == cast,trunc(u8) size);
        assert(file[entry + 2] == 0 && file[entry + 3] == 0);
        assert(u16_at(file, entry + 4) == 1 && u16_at(file, entry + 6) == cast(u32) (comp * 8));
        assert(u32_at(file, entry + 8) == cast(u32) expected);
        assert(u32_at(file, entry + 12) == cast(u32) offset);

        // BITMAPINFOHEADER: size 40, width, height doubled (XOR plus AND), 1 plane, bit count,
        // BI_RGB, and nothing after the mask.
        assert(u32_at(file, offset) == 40 && u32_at(file, offset + 4) == cast(u32) size);
        assert(u32_at(file, offset + 8) == cast(u32) (2 * size));
        assert(u16_at(file, offset + 12) == 1 && u16_at(file, offset + 14) == cast(u32) (comp * 8));
        assert(u32_at(file, offset + 16) == 0);

        offset += expected;
    }

    assert(offset == file.count);
}

main :: () {
    check_sizes();

    source := make_source(16);

    defer array_free(source);
    file := Icons.create_ico_file(16, 16, 4, source.data);

    defer free(file);
    check_header(file, 4);

    // The first stored row of the 16-pixel image is the picture's bottom row.
    dib := cast(int) u32_at(file, 6 + 16 * 4 + 12) + 40;

    for column: 0..15 for channel : 0..3 {
        assert(file[dib + column * 4 + channel] == source[(15 * 16 + column) * 4 + channel]);
        assert(file[dib + 15 * 64 + column * 4 + channel] == source[column * 4 + channel]);
    }

    // Reading it back yields the original picture upright.
    decoded, failure := Image.decode_ico_entry(cast([] u8) file, 4);

    defer Image.free(*decoded);
    assert(failure.kind == .NONE && decoded.width == 16 && decoded.height == 16);

    for row: 0..15 for column : 0..15 {
        from := (row * 16 + column) * 4;

        assert(decoded.pixels[from] == source[from + 2] && decoded.pixels[from + 1] == source[from + 1]);
        assert(decoded.pixels[from + 2] == source[from] && decoded.pixels[from + 3] == 255);
    }

    // 24-bit images use the same layout.
    rgb := NewArray(16 * 16 * 3, u8);

    defer array_free(rgb);
    for row: 0..15 for column : 0..15 for channel : 0..2 rgb[(row * 16 + column) * 3 + channel] = cast,trunc(u8) (row * 16 + column + channel);

    rgb_file := Icons.create_ico_file(16, 16, 3, rgb.data);

    defer free(rgb_file);
    check_header(rgb_file, 3);

    rgb_dib := cast(int) u32_at(rgb_file, 6 + 16 * 4 + 12) + 40;

    for column: 0..15 for channel : 0..2 assert(rgb_file[rgb_dib + column * 3 + channel] == rgb[(15 * 16 + column) * 3 + channel]);

    // Every size round-trips an upright picture: a bright top-left pixel stays at the top left.
    big := make_source(256);

    defer array_free(big);
    big_file := Icons.create_ico_file(256, 256, 4, big.data);

    defer free(big_file);
    check_header(big_file, 4);

    for index: 0..4 {
        image, error := Image.decode_ico_entry(cast([] u8) big_file, index);

        defer Image.free(*image);
        assert(error.kind == .NONE);
        // Rows grow with the source's blue channel (BGRA byte 0), columns with its green channel:
        // the top row is darker than the bottom row in red, regardless of the size.
        assert(image.pixels[2] < image.pixels[((image.height - 1) * image.width) * 4 + 2]);
    }

    print("ok\n");
}

// Cites: [@jblow-2018-02-05-compiler-debugging-february-3, 3:51:41], [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:44:18]
//= exit 0
