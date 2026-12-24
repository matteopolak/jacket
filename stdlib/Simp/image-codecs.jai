// Reads an image file into `bitmap`. Returns `false` when the file is missing or is not an image.
//
// The bitmap comes out as `R8`, `RG8`, `RGB8` or `RGBA8`, whichever matches the channels in the file.
//
// - bitmap: receives the pixels. Free them with `deinit`.
// - filepath: an image file in a format `stb_image` reads, such as PNG or JPEG.
//
// ```jai,no_run,skip_on(wasm)
// bitmap: Bitmap;
// if !bitmap_load(*bitmap, "sprite.png") return;
// defer deinit(*bitmap);
// ```
// Sources: [@jdswebb/jai-ml, src/rendering.jai:654], [@james-oswald/jai-simp-and-embed, main1.jai:13]
bitmap_load :: (bitmap: *Bitmap, filepath: string) -> bool {
    // `stb_image` opens files with `fopen`, which on Windows reads neither a long path nor one outside the ANSI code page.
    bytes, read := File.read_entire_file(filepath);

    if !read return false;

    defer Basic.free(bytes);

    return bitmap_load_from_memory(bitmap, cast([] u8) bytes);
}

// Like `bitmap_load`, for an image that is already in memory.
//
// - bitmap: receives the pixels. Free them with `deinit`.
// - memory: the bytes of an image file.
//
// ```jai
// #import "Extensions/Image";
//
// png := encode_image(make_image(2, 2, .RGB8), .PNG);
// defer free(png.data);
//
// bitmap: Bitmap;
// assert(bitmap_load_from_memory(*bitmap, png));
// defer deinit(*bitmap);
// assert(bitmap.width == 2 && bitmap.format == .RGB8);
// ```
// Sources: [@bhattaraiashish/pixl, modules/Raddbg/example.jai:58], [@dirthutgames/emberborn-voxel, modules/raddbg_markup/example.jai:58], [@charlesastaylor/jai-raddebugger, example.jai:58]
bitmap_load_from_memory :: (bitmap: *Bitmap, memory: [] u8) -> bool {
    if memory.count <= 0 || memory.count > 0x7fffffff || !memory.data return false;

    w, h, channels: s32;
    pixels := Image.stbi_load_from_memory(memory.data, cast(s32) memory.count, *w, *h, *channels, 0);

    if !pixels return false;

    defer Image.stbi_image_free(pixels);
    adopt_decoded_pixels(bitmap, pixels, w, h, channels);

    return true;
}

// Writes `bitmap` to an image file. Returns `false` for any other extension, for a bitmap that is not `RGB8` or `RGBA8`, or when the write fails.
//
// - filepath: where to write. The extension picks the format: `.png`, `.bmp`, `.tga`, `.jpg` or
//   `.jpeg`.
// - save_alpha: keeps the alpha channel of an `RGBA8` bitmap. Off by default, which writes RGB.
//
// ```jai,no_run,skip_on(wasm)
// bitmap: Bitmap;
// bitmap_alloc(*bitmap, 16, 16, .RGB8);
// defer deinit(*bitmap);
// bitmap_save(*bitmap, "out.png");
// ```
// Sources: [@bhattaraiashish/pixl, source/main.jai:343]
bitmap_save :: (bitmap: *Bitmap, filepath: string, save_alpha := false) -> bool {
    source_channels := get_image_bytes_per_texel(bitmap.format);

    if bitmap.width <= 0 || bitmap.height <= 0 || !bitmap.data.data return false;
    if bitmap.format != .RGB8 && bitmap.format != .RGBA8 return false;

    minimum_stride := cast(int) bitmap.width * source_channels;
    stride := row_stride(bitmap);

    if stride < minimum_stride return false;

    required := cast(int) (bitmap.height - 1) * stride + minimum_stride;
    if bitmap.data.count < required return false;

    channels := source_channels;
    if !save_alpha && source_channels == 4 channels = 3;

    row_bytes := cast(int) bitmap.width * channels;
    size := row_bytes * bitmap.height;

    if row_bytes > 0x7fffffff return false;

    pixels := cast(*u8) Basic.alloc(size);

    assert(pixels != null, "image encoding allocation failed");
    defer Basic.free(pixels);

    for row: 0..bitmap.height - 1 {
        for column: 0..bitmap.width - 1 {
            source := bitmap.data.data + row * stride + column * source_channels;
            dest := pixels + row * row_bytes + column * channels;

            memcpy(dest, source, channels);
        }
    }

    // As in `bitmap_load`, the file is written here and not by `stb_image_write`.
    encoded: Basic.String_Builder;

    Basic.init_string_builder(*encoded);
    defer Basic.free_buffers(*encoded);

    append_encoded :: (_context: *void, data: *void, size: s32) #c_call {
        push_context .{} {
            Basic.append(cast(*Basic.String_Builder) _context, cast(*u8) data, size);
        }
    }

    written: s32;

    if has_suffix(filepath, ".png") written = Image_Write.stbi_write_png_to_func(append_encoded, *encoded, bitmap.width, bitmap.height, cast(s32) channels, pixels, cast(s32) row_bytes);
    else if has_suffix(filepath, ".bmp") written = Image_Write.stbi_write_bmp_to_func(append_encoded, *encoded, bitmap.width, bitmap.height, cast(s32) channels, pixels);
    else if has_suffix(filepath, ".tga") written = Image_Write.stbi_write_tga_to_func(append_encoded, *encoded, bitmap.width, bitmap.height, cast(s32) channels, pixels);
    else if has_suffix(filepath, ".jpg") || has_suffix(filepath, ".jpeg") written = Image_Write.stbi_write_jpg_to_func(append_encoded, *encoded, bitmap.width, bitmap.height, cast(s32) channels, pixels, 80);

    if written == 0 return false;

    file, opened := File.file_open(filepath, true);

    if !opened return false;

    defer File.file_close(*file);

    return File.file_write(*file, *encoded) && File.file_flush(file);
}

#scope_module
adopt_decoded_pixels :: (bitmap: *Bitmap, pixels: *u8, width: s32, height: s32, channels: s32) {
    formats := Texture_Format.[.R8, .RG8, .RGB8, .RGBA8];
    assert(channels >= 1 && channels <= 4, "native image decoder returned invalid channel count");
    bitmap_alloc(bitmap, width, height, formats[channels - 1]);
    memcpy(bitmap.data.data, pixels, bitmap.data.count);
}

has_suffix :: (text: string, suffix: string) -> bool {
    if suffix.count > text.count return false;

    for c, i: suffix {
        value := text[text.count - suffix.count + i];
        if value >= #char "A" && value <= #char "Z" value += #char "a" - #char "A";
        if value != c return false;
    }

    return true;
}
