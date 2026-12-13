#import "Basic";
F :: #import "File";
Image :: #import "Extensions/Image";
#load "cases.jai";

failures: int;

check :: (ok: bool, name: string, reason: string) {
    if !ok {
        failures += 1;
        print("FAIL %: %\n", name, reason);
    }
}

write_bytes :: (bytes: [] u8, folder: string, name: string, suffix: string) {
    defer free(bytes.data);
    path := sprint("%/%.%", folder, name, suffix);
    defer free(path);
    check(bytes.count > 0 && F.write_entire_file(path, cast(string) bytes), name, suffix);
}

encode_variant :: (image: Image.Image, folder: string, name: string, variant: string) {
    for level: 0..9 {
        suffix := sprint("%.%.png", variant, level);
        defer free(suffix);
        write_bytes(Image.encode_image(image, .PNG, .{ level = cast(s32) level }), folder, name, suffix);
    }

    suffix := sprint("%.bmp", variant);

    defer free(suffix);
    write_bytes(Image.encode_image(image, .BMP), folder, name, suffix);
    qoi_suffix := sprint("%.qoi", variant);

    defer free(qoi_suffix);
    write_bytes(Image.encode_image(image, .QOI), folder, name, qoi_suffix);
    pnm_suffix := sprint("%.pnm", variant);

    defer free(pnm_suffix);
    write_bytes(Image.encode_image(image, .PNM), folder, name, pnm_suffix);
}

same_pixels :: (image: Image.Image, expected: string) -> bool {
    channels := Image.bytes_per_pixel(image.format);
    if image.pixels.count != image.width * image.height * channels || expected.count != image.width * image.height * 4 return false;

    for pixel: 0..cast(s64) image.width * image.height - 1 {
        gray := image.format == .GRAY8 || image.format == .GRAY_ALPHA8;

        for channel: 0..2 {
            at := pixel * channels + ifx gray then 0 else channel;
            if image.pixels[at] != expected[pixel * 4 + channel] return false;
        }

        alpha: u8 = 255;
        if image.format == .GRAY_ALPHA8 alpha = image.pixels[pixel * 2 + 1];
        if image.format == .RGBA8 alpha = image.pixels[pixel * 4 + 3];
        if alpha != expected[pixel * 4 + 3] return false;
    }

    return true;
}

run_case :: (test: Case, source: string, output: string, expected_dir: string) {
    defer print("DONE %\n", test.name);
    path := sprint("%/%", source, test.name);

    defer free(path);
    data, read_ok := F.read_entire_file(path);

    defer free(data);
    check(read_ok, test.name, "read input");
    if !read_ok return;

    image, failure_ok := Image.decode_image(cast([] u8) data, .{ max_pixels = Image.DEFAULT_MAX_PIXELS });
    ok := failure_ok.kind == .NONE;
    error := Image.error_text(failure_ok);

    defer Image.free(*image);
    direct, failure_direct_ok := Image.decode_image(cast([] u8) data, .{ format = .PNG, max_pixels = Image.DEFAULT_MAX_PIXELS });
    direct_ok := failure_direct_ok.kind == .NONE;
    direct_error := Image.error_text(failure_direct_ok);

    defer Image.free(*direct);
    print("RESULT % % % % % %\n", test.name, ok, direct_ok, image.width, image.height, error);
    check(ok == test.valid && direct_ok == test.valid, test.name, "full core PNG acceptance");

    if !ok || !test.valid {
        if !ok && !direct_ok check(image.pixels.count == 0 && direct.pixels.count == 0, test.name, "rejections return empty images");
        return;
    }

    check(image.width == test.width && image.height == test.height, test.name, "dimensions");
    expected_path := sprint("%/%.rgba", expected_dir, test.name);

    defer free(expected_path);
    expected, expected_ok := F.read_entire_file(expected_path);

    defer free(expected);
    check(expected_ok, test.name, "read independent expected pixels");
    if !expected_ok return;

    check(same_pixels(image, expected), test.name, "decode_image vs independent RGBA");
    check(same_pixels(direct, expected), test.name, "decode_png vs independent RGBA");
    limited, failure_limited_ok := Image.decode_image(cast([] u8) data, .{ format = .PNG, max_pixels = cast(s64) test.width * test.height - 1 });
    limited_ok := failure_limited_ok.kind == .NONE;

    defer Image.free(*limited);
    check(!limited_ok, test.name, "pixel limit");
    detected_limited, failure_detected_limited_ok := Image.decode_image(cast([] u8) data, .{ max_pixels = cast(s64) test.width * test.height - 1 });
    detected_limited_ok := failure_detected_limited_ok.kind == .NONE;

    defer Image.free(*detected_limited);
    check(!detected_limited_ok && detected_limited.pixels.count == 0 && limited.pixels.count == 0, test.name, "direct and detected cap rejection is empty");
    exact, failure_exact_ok := Image.decode_image(cast([] u8) data, .{ format = .PNG, max_pixels = cast(s64) test.width * test.height });
    exact_ok := failure_exact_ok.kind == .NONE;

    defer Image.free(*exact);
    detected_exact, failure_detected_exact_ok := Image.decode_image(cast([] u8) data, .{ max_pixels = cast(s64) test.width * test.height });
    detected_exact_ok := failure_detected_exact_ok.kind == .NONE;

    defer Image.free(*detected_exact);
    check(exact_ok && detected_exact_ok && same_pixels(exact, expected) && same_pixels(detected_exact, expected), test.name, "direct and detected exact-cap pixels");
    encode_variant(image, output, test.name, "direct");
    bgra := Image.convert(image, .BGRA8);

    defer Image.free(*bgra);
    encode_variant(bgra, output, test.name, "bgra");
    print("CORE % accepted\n", test.name);
}

main :: () {
    args := get_command_line_arguments();

    assert(args.count == 4);
    for CASES run_case(it, args[1], args[2], args[3]);

    print("Core PNG: % cases, % failures\n", CASES.count, failures);
    assert(failures == 0);
}
