// Reads an image file (any format the image decoder knows) and returns it as an ICO file, as
// `create_ico_file` does. Returns an empty string after logging an error if it cannot be read or decoded.
// Sources: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 0:48:30], [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 3:08:26], [@jblow-2018-02-05-super-stream-sunday-launcher-box-2, 2:58:04]
create_ico_file_from_bitmap_filename :: (bitmap_filename: string) -> string {
    bytes, read_ok := Files.read_entire_file(bitmap_filename, log_errors = false);
    if !read_ok {
        B.log_error("Unable to read bitmap '%'", bitmap_filename);
        return "";
    }

    defer B.free(bytes);

    if bytes.count > 0x7fffffff {
        B.log_error("Bitmap exceeds the image decoder's input limit: '%'", bitmap_filename);
        return "";
    }

    #if OS == .WASM {
        image, failure_ok := Image.decode_image(cast([] u8) bytes, .{ max_pixels = Image.DEFAULT_MAX_PIXELS });
        ok := failure_ok.kind == .NONE;
        error := Image.error_text(failure_ok);

        defer Image.free(*image);

        if !ok {
            B.log_error("Unable to decode bitmap '%': %", bitmap_filename, error);
            return "";
        }

        // Check decoder output before conversion: gray inputs remain unsupported.
        if image.format != .RGB8 && image.format != .RGBA8 {
            B.log_error("Unsupported bitmap channels: '%'", bitmap_filename);
            return "";
        }

        if image.format == .RGBA8 return encode_rgba(image.pixels.data, image.width, image.height);

        rgba := Image.convert(image, .RGBA8);

        defer Image.free(*rgba);
        if rgba.pixels.count == 0 return "";

        return encode_rgba(rgba.pixels.data, rgba.width, rgba.height);
    } else {
        width: s32;
        height: s32;
        components: s32;
        pixels := Stb.stbi_load_from_memory(bytes.data, cast(s32) bytes.count, *width, *height, *components, 4);

        if !pixels {
            B.log_error("Unable to decode bitmap '%'", bitmap_filename);
            return "";
        }

        defer Stb.stbi_image_free(pixels);

        if (components != 3 && components != 4) || width <= 0 || height <= 0 || cast(s64) width > 0x7fffffffffffffff / 4 / height {
            B.log_error("Unsupported bitmap channels or dimensions: '%'", bitmap_filename);
            return "";
        }

        return encode_rgba(pixels, width, height);
    }
}

#scope_file

// The encoder consumes bottom-up BGRA and borrows it only through this call.
encode_rgba :: (pixels: *u8, width: s32, height: s32) -> string {
    count := cast(s64) width * height * 4;
    converted := cast(*u8) B.alloc(count);

    if !converted return "";

    defer B.free(converted);

    for row: 0..height - 1 for column : 0..width - 1 {
        input := pixels + (cast(s64) row * width + column) * 4;
        output := converted + ((cast(s64) height - 1 - row) * width + column) * 4;
        output[0] = input[2];
        output[1] = input[1];
        output[2] = input[0];
        output[3] = input[3];
    }

    return create_ico_file(width, height, 4, converted);
}

#scope_file
B :: #import "Basic";
Files :: #import "File";

#if OS == .WASM {
    Image :: #import "Extensions/Image";
} else {
    Stb :: #import "stb_image";
}
