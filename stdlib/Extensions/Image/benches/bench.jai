#scope_file
// Run with jacket bench --path stdlib/Extensions/Image.
#import "Extensions/Testing";
#import "Basic";
#import "Math";
#import "Extensions/Image";
Load :: #import "stb_image";
Write :: #import "stb_image_write";
Resize :: #import "stb_image_resize";

noise_state: u64 = 12345;

noise :: () -> s32 {
    noise_state = noise_state * 6364136223846793005 + 1442695040888963407;
    return cast(s32) (noise_state >> 40) & 0xffff;
}

// Smooth gradients and waves with a little sensor noise: what a photograph looks like to a filter.
photo :: (width: s32, height: s32, format: Pixel_Format) -> Image {
    image := make_image(width, height, format);
    bpp := bytes_per_pixel(format);

    for y: 0..height - 1 {
        for x: 0..width - 1 {
            p := image.pixels.data + (cast(s64) y * width + x) * bpp;
            fx := cast(float) x / width;
            fy := cast(float) y / height;
            base := 128 + 90 * sin(fx * 9 + sin(fy * 5) * 2) * cos(fy * 7);

            for c: 0..bpp - 1 {
                value := base + c * 17 * sin(fx * 3 + c) + cast(float) (noise() % 9) - 4;
                if has_alpha(format) && c == bpp - 1 value = 255 - 60 * fy;
                p[c] = cast(u8) clamp(value, 0, 255);
            }
        }
    }

    return image;
}

// Flat panels, thin lines and a few colours, like a screenshot.
ui :: (width: s32, height: s32, format: Pixel_Format) -> Image {
    image := make_image(width, height, format);
    bpp := bytes_per_pixel(format);

    palette := u8.[250, 245, 240, 40, 90, 200, 230, 60, 60, 20, 20, 30];

    for y: 0..height - 1 {
        for x: 0..width - 1 {
            p := image.pixels.data + (cast(s64) y * width + x) * bpp;
            block := ((x / 97) + (y / 61) * 3) % 4;
            line := (x % 97 == 0) || (y % 61 == 0);
            glyph := ((x / 5) * 7 + (y / 9) * 3) % 11 == 0 && (x % 5) < 3;
            pick := ifx line then 3 else (ifx glyph then 2 else block % 2);

            for c: 0..bpp - 1 {
                p[c] = palette[pick * 3 + c % 3];
                if has_alpha(format) && c == bpp - 1 p[c] = 255;
                if format == .GRAY8 p[c] = palette[pick * 3];
            }
        }
    }

    return image;
}

// ---- State shared with the measured procedures -----------------------------------------------

source: Image;
file: [] u8; // a PNG of `source` from stb_image_write
interlaced_file: [] u8;
channels: s32;
qoi_file: [] u8;
resize_to_w: s32;
resize_to_h: s32;
resize_filter: Resize_Filter;
convert_to: Pixel_Format;

sink_bytes: [..] u8;

collect :: (user: *void, data: *void, size: s32) #c_call {
    base_context: #Context;

    push_context base_context {
        for 0..size - 1 array_add(*sink_bytes, (cast(*u8) data)[it]);
    }
}

stb_encode_png :: () {
    sink_bytes.count = 0;
    Write.stbi_write_png_to_func(collect, null, source.width, source.height, channels, black_box(source.pixels.data), source.width * channels);
}

our_level: s32 = 6;

our_encode_png :: () {
    data := encode_image(black_box(source), .PNG, .{ level = our_level });
    black_box(data);
    array_free(data);
}

stb_decode_png :: () {
    w, h, n: s32;
    pixels := Load.stbi_load_from_memory(black_box(file.data), cast(s32) file.count, *w, *h, *n, 0);
    black_box(pixels);
    Load.stbi_image_free(pixels);
}

our_decode_png :: () {
    image, _ := decode_image(black_box(file), .{ format = .PNG });
    black_box(image);
    free(*image);
}

stb_decode_interlaced :: () {
    w, h, n: s32;
    pixels := Load.stbi_load_from_memory(black_box(interlaced_file.data), cast(s32) interlaced_file.count, *w, *h, *n, 0);
    black_box(pixels);
    Load.stbi_image_free(pixels);
}

our_decode_interlaced :: () {
    image, _ := decode_image(black_box(interlaced_file), .{ format = .PNG });
    black_box(image);
    free(*image);
}

our_encode_qoi :: () {
    data := encode_image(black_box(source), .QOI);
    black_box(data);
    array_free(data);
}

our_decode_qoi :: () {
    image, _ := decode_image(black_box(qoi_file), .{ format = .QOI });
    black_box(image);
    free(*image);
}

our_convert :: () {
    image := convert(black_box(source), convert_to);
    black_box(image);
    free(*image);
}

our_resize :: () {
    image := resize(black_box(source), resize_to_w, resize_to_h, resize_filter);
    black_box(image);
    free(*image);
}

stb_resize_filter: Resize.stbir_filter;

stb_resize :: () {
    out := NewArray(cast(s64) resize_to_w * resize_to_h * channels, u8);
    Resize.stbir_resize_uint8_generic(black_box(source.pixels.data), source.width, source.height, source.width * channels, out.data, resize_to_w, resize_to_h, resize_to_w * channels, channels, Resize.STBIR_ALPHA_CHANNEL_NONE, 0, .CLAMP, stb_resize_filter, .COLORSPACE_LINEAR, null);
    black_box(out);
    array_free(out);
}

// ---- An Adam7 PNG for the interlaced rows (Sub filter, stored through our own deflate) ---------

Pass :: struct {
    x0, y0, dx, dy: s64;
}

PASSES :: Pass.[.{ 0, 0, 8, 8 }, .{ 4, 0, 8, 8 }, .{ 0, 4, 4, 8 }, .{ 2, 0, 4, 4 }, .{ 0, 2, 2, 4 }, .{ 1, 0, 2, 2 }, .{ 0, 1, 1, 2 }];

make_interlaced :: (image: Image) -> [] u8 {
    bpp := bytes_per_pixel(image.format);
    raw: [..] u8;

    defer array_free(raw);

    for pass: PASSES {
        row: [..] u8;

        defer array_free(row);
        y := pass.y0;
        while y < image.height {
            row.count = 0;
            x := pass.x0;
            while x < image.width {
                for c: 0..bpp - 1 array_add(*row, image.pixels[(y * image.width + x) * bpp + c]);
                x += pass.dx;
            }

            if row.count > 0 {
                array_add(*raw, 1);
                for i: 0..row.count - 1 array_add(*raw, row[i] - ifx i >= bpp then row[i - bpp] else cast(u8) 0);
            }

            y += pass.dy;
        }
    }

    packed := deflate_for_bench(raw);

    defer array_free(packed);

    out: [..] u8;
    for 0..7 array_add(*out, "\x89PNG\r\n\x1a\n"[it]);

    color_type: u8 = ifx bpp == 1 then cast(u8) 0 else (ifx bpp == 3 then cast(u8) 2 else 6);
    header := u8.[0, 0, 0, 0, 0, 0, 0, 0, 8, color_type, 0, 0, 1];

    put_be(header, 0, image.width);
    put_be(header, 4, image.height);
    append_chunk(*out, "IHDR", header);
    append_chunk(*out, "IDAT", packed);
    append_chunk(*out, "IEND", .[]);

    return out;
}

put_be :: (data: [] u8, at: s64, value: s64) {
    for 0..3 data[at + it] = cast,trunc(u8) (value >> ((3 - it) * 8));
}

append_chunk :: (out: *[..] u8, kind: string, body: [] u8) {
    start := out.count;

    for 0..3 array_add(out, cast(u8) 0);

    put_be(out.*, start, body.count);
    for 0..3 array_add(out, kind[it]);
    for body array_add(out, it);

    view: [] u8;
    view.data = out.data + start + 4;
    view.count = body.count + 4;
    crc := crc32(view);
    for 0..3 array_add(out, cast,trunc(u8) (crc >> ((3 - it) * 8)));
}

#import "Extensions/Deflate";

deflate_for_bench :: (data: [] u8) -> [] u8 {
    return deflate(data, .ZLIB, .{ level = 6 });
}

image_case :: (b: *Bench, width: s32, height: s32, content: int, format: Pixel_Format, operation: int, option: int = 0) {
    noise_state = 12345;
    source = ifx content == 0 then photo(width, height, format) else ui(width, height, format);
    defer free(*source);
    defer array_reset(*sink_bytes);
    channels = cast(s32) bytes_per_pixel(format);
    set_items(b, cast(s64) width * height);
    if operation == 0 our_level = cast(s32) option;

    if operation == 2 || operation == 3 {
        stb_encode_png();
        file = NewArray(sink_bytes.count, u8);
        memcpy(file.data, sink_bytes.data, file.count);
    }

    defer if operation == 2 || operation == 3 array_free(file);
    if operation == 4 || operation == 5 interlaced_file = make_interlaced(source);

    defer if operation == 4 || operation == 5 array_free(interlaced_file);
    if operation == 7 qoi_file = encode_image(source, .QOI);

    defer if operation == 7 array_free(qoi_file);
    if operation == 8 convert_to = cast(Pixel_Format) option;

    if operation == 9 || operation == 10 {
        resize_filter = cast(Resize_Filter) (option / 2);
        stb_resize_filter = ifx resize_filter == .BOX then Resize.stbir_filter.BOX else .TRIANGLE;
        resize_to_w = ifx option % 2 == 0 then width / 4 else width * 2;
        resize_to_h = ifx option % 2 == 0 then height / 4 else height * 2;
    }

    for b {
        if operation == {
            case 0; our_encode_png();
            case 1;
                stb_encode_png();
                black_box(sink_bytes);
            case 2; our_decode_png();
            case 3; stb_decode_png();
            case 4; our_decode_interlaced();
            case 5; stb_decode_interlaced();
            case 6; our_encode_qoi();
            case 7; our_decode_qoi();
            case 8; our_convert();
            case 9; our_resize();
            case 10; stb_resize();
        }
    }
}

// Emit a distinct procedure per shape and operation without duplicating the fixture setup.
image_benches :: () -> string {
    out: String_Builder;

    for size: 0..1 {
        width: s32 = cast(s32) ifx size == 0 then 1024 else 2896;
        label := ifx size == 0 then "1mp" else "8mp";

        for content: 0..1 for format : Pixel_Format.[.GRAY8, .RGB8, .RGBA8] {
            for operation: 0..7 {
                if format == .GRAY8 && (operation == 6 || operation == 7) continue;

                for level: s32.[1, 6] {
                    if operation != 0 && level == 1 continue;
                    print(*out, "%_%_%_op%_l% :: (b: *Bench) { image_case(b, %, %, %, .%, %, %); } @bench\n",
                        ifx content == 0 then "photo" else "ui", format, label, operation, level,
                        width, width, content, format, operation, level);
                }
            }
        }

        for to: Pixel_Format.[.RGB8, .GRAY8, .BGRA8, .GRAY_ALPHA8] {
            print(*out, "convert_rgba_%_% :: (b: *Bench) { image_case(b, %, %, 0, .RGBA8, 8, %); } @bench\n", to, label, width, width, cast(int) to);
        }

        print(*out, "convert_gray_rgba_% :: (b: *Bench) { image_case(b, %, %, 0, .GRAY8, 8, %); } @bench\n", label, width, width, cast(int) Pixel_Format.RGBA8);

        for format: Pixel_Format.[.RGB8, .RGBA8] for filter : Resize_Filter.[.NEAREST, .BILINEAR, .BOX] for direction : 0..1 for engine : 9..10 {
            if filter == .NEAREST && engine == 10 continue;
            print(*out, "resize_%_%_%_%_% :: (b: *Bench) { image_case(b, %, %, 0, .%, %, %); } @bench\n",
                format, filter, direction, engine, label, width, width, format, engine, cast(int) filter * 2 + direction);
        }
    }

    return builder_to_string(*out);
}

#scope_export
#insert #run image_benches();
