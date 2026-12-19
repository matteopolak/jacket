// GIF: files from generate_gif_cases.py (palette sizes, code-size growth, table resets, interlacing,
// local palettes, transparency, disposal, clipping), the caller's limits, and damaged input.

#import "Basic";
#import "Extensions/Image";
#load "helpers/common.jai";
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

#insert #run Env_Output_File.read_entire_file(Env_Output.output_path("image-conformance/gif_cases.jai"));

EDGE_BYTES :: 32;

find_case :: (name: string) -> string {
    for GIF_CASES if it.name == name return it.gif;

    check(false, name);
    return "";
}

main :: () {
    for case: GIF_CASES {
        gif, error := decode_gif(bytes_of(case .gif));

        defer free(*gif);
        check(error.kind == .NONE, case .name);

        if error.kind != .NONE {
            print("  %: %\n", case .name, error_text(error));
            continue;
        }

        check(gif.width == case .width && gif.height == case .height, case .name);
        check(gif.loop_count == case .loop_count, case .name);
        check(gif.frames.count == case .delays_ms.count, case .name);
        if gif.frames.count != case .delays_ms.count continue;

        size := case .width * case .height * 4;

        for frame, index: gif.frames {
            check(frame.delay_ms == case .delays_ms[index], case .name);
            check(frame.image.width == case .width && frame.image.height == case .height && frame.image.format == .RGBA8, case .name);

            want := bytes_of(case .canvases);
            check(same_bytes(frame.image.pixels, .{ size, want.data + index * size }), case .name);
        }
    }

    animation := find_case("animation_disposals");

    // Frame count limit: exactly the count passes, one fewer fails before the rest is decoded.
    gif, error := decode_gif(bytes_of(animation), .{ max_frames = 5 });

    check(error.kind == .NONE && gif.frames.count == 5, "max_frames equal");
    free(*gif);
    gif, error = decode_gif(bytes_of(animation), .{ max_frames = 4 });
    check(error.kind == .TOO_LARGE && gif.frames.count == 0, "max_frames exceeded");

    // Memory limit: every frame, the two working canvases (4x4 RGBA is 64 bytes each) and the
    // index buffer of the frame being decoded (the last frame is 4x1, four bytes).
    gif, error = decode_gif(bytes_of(animation), .{ max_bytes = 7 * 64 + 4 });
    check(error.kind == .NONE, "max_bytes equal");
    free(*gif);
    gif, error = decode_gif(bytes_of(animation), .{ max_bytes = 7 * 64 + 3 });
    check(error.kind == .TOO_LARGE && gif.frames.count == 0, "max_bytes exceeded");
    gif, error = decode_gif(bytes_of(animation), .{ max_pixels = 15 });
    check(error.kind == .TOO_LARGE, "max_pixels");

    // A header that claims 65535 x 65535 pixels is refused before anything is allocated.
    huge := u8.[0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x3b];

    gif, error = decode_gif(huge);
    check(error.kind == .TOO_LARGE, "huge canvas");

    // Not a GIF, no frames, and a bad signature version.
    _, error = decode_gif(bytes_of("junk"));
    check(error.kind == .UNKNOWN_FORMAT, "junk");
    empty := u8.[0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x3b];

    _, error = decode_gif(empty);
    check(error.kind == .CORRUPT, "no frames");
    old := find_case("single_3x2");
    old_bytes := copy_string(old);

    defer free(old_bytes);
    old_bytes[4] = #char "7";
    old_bytes[5] = #char "a";
    gif, error = decode_gif(bytes_of(old_bytes));
    check(error.kind == .NONE, "GIF87a");
    free(*gif);
    old_bytes[4] = #char "5";
    _, error = decode_gif(bytes_of(old_bytes));
    check(error.kind == .UNKNOWN_FORMAT, "GIF85a");

    // A palette index past the colour table, and an LZW code past the dictionary.
    table_bytes := copy_string(find_case("single_3x2"));

    defer free(table_bytes);
    // single_3x2: header 6 + descriptor 7 + palette 12 + image descriptor 10 + code size 1, then data.
    data_at := 6 + 7 + 12 + 10 + 1 + 1;
    table_bytes[data_at] = 0xff;
    _, error = decode_gif(bytes_of(table_bytes));
    check(error.kind == .CORRUPT, "bad LZW data");

    // Prefixes, and copies with one byte damaged, fail or decode without reading out of range. Every cut of a
    // small file is tried; a larger file's first and last bytes (the header, the first palette bytes and the
    // trailer) and evenly spaced cuts through the rest, because each cut decodes the file up to it again.
    for case: GIF_CASES {
        cut_step := max(1, case .gif.count / 97);

        for length: 0..case .gif.count - 1 {
            if length >= EDGE_BYTES && length < case .gif.count - EDGE_BYTES && length % cut_step != 0 continue;

            prefix, prefix_error := decode_gif(bytes_of(.{ length, case .gif.data }));

            // Cut inside a frame is an error; cut between blocks (the trailer is optional) keeps
            // the frames already complete.
            check(prefix_error.kind != .NONE || prefix.frames.count >= 1, case .name);
            check(prefix_error.kind == .NONE || prefix.frames.count == 0, case .name);
            free(*prefix);
        }

        damaged := copy_string(case .gif);

        defer free(damaged);

        step := max(1, damaged.count / 97);

        for *damaged {
            if it_index % step != 0 continue;

            it.* ^= 0x55;
            broken, _ := decode_gif(bytes_of(damaged));

            free(*broken);
            it.* ^= 0x55;
        }
    }

    finish();
}

//= exit 0
