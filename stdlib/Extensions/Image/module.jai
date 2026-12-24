// Decodes, encodes and transforms raster images (PNG, JPEG, QOI, BMP and PNM) in plain Jai, on every
// target including wasm.
//
// `decode_image` reads any supported file and `encode_image` writes one. `read_image_info` reads the
// format and size from the header. `resize`, `crop`, `convert` and the flips and rotation change an `Image`. Procedures that
// return an `Image` or a `[] u8` allocate with `context.allocator`; free the image with `free`. Errors
// are an [Image_Error] that owns nothing.
//
// ```jai
// #import "Extensions/Image";
//
// image := make_image(2, 2, .RGBA8);
// defer free(*image);
// image.pixels[0] = 255; // top left pixel: red
// image.pixels[3] = 255;
//
// png := encode_image(image, .PNG);
// defer free(png.data);
//
// decoded, error := decode_image(png);
// defer free(*decoded);
// assert(error.kind == .NONE && decoded.width == 2 && decoded.pixels[0] == 255);
// ```

// How the bytes of one pixel are laid out. Channels are 8 bits; decoders reduce deeper samples.
Pixel_Format :: enum u8 {
    GRAY8;
    GRAY_ALPHA8;
    RGB8;
    RGBA8;
    BGRA8;
}

// A decoded image. Rows are packed top to bottom with no padding: pixel `(x, y)` starts at
// `(y * width + x) * bytes_per_pixel(format)` in `pixels`.
//
// ```jai
// image := make_image(3, 2, .RGB8);
// defer free(*image);
// assert(image.pixels.count == 3 * 2 * 3);
//
// x, y := 2, 1;
// offset := (y * image.width + x) * bytes_per_pixel(image.format);
// image.pixels[offset] = 200; // red channel of the bottom right pixel
// ```
Image :: struct {
    width: s32;
    height: s32;
    format: Pixel_Format;
    pixels: [] u8;
}

// A file format [read_image_info] can name. `PNM` covers PPM (P6), PGM (P5) and their text forms (P3, P2).
Image_File_Format :: enum u8 {
    UNKNOWN;
    PNG;
    JPEG;
    QOI;
    BMP;
    PNM; // PPM (P6), PGM (P5) and their text forms (P3, P2)
}

// What `read_image_info` learns from a file's header.
Image_Info :: struct {
    format: Image_File_Format;
    width: s32;
    height: s32;
    channels: s32; // samples per pixel as stored: 1 gray, 2 gray and alpha, 3 colour, 4 colour and alpha or CMYK
}

// How `resize` samples the source: `NEAREST` takes the closest pixel, `BILINEAR` blends the four around a
// point, `BOX` averages the whole area under each output pixel.
Resize_Filter :: enum u8 {
    NEAREST;
    BILINEAR;
    BOX;
}

// Decoders refuse images with more pixels than this, before allocating them.
DEFAULT_MAX_PIXELS :: 1 << 26;

// The size of one pixel in bytes.
//
// ```jai
// assert(bytes_per_pixel(.GRAY8) == 1);
// assert(bytes_per_pixel(.RGBA8) == 4);
// ```
bytes_per_pixel :: (format: Pixel_Format) -> s64 {
    if format == {
        case .GRAY8; return 1;
        case .GRAY_ALPHA8; return 2;
        case .RGB8; return 3;
        case .RGBA8; return 4;
        case .BGRA8; return 4;
    }

    return 0; // not a Pixel_Format
}

// Whether the format has an alpha channel.
//
// ```jai
// assert(has_alpha(.RGBA8));
// assert(!has_alpha(.RGB8));
// ```
has_alpha :: (format: Pixel_Format) -> bool {
    return format == .GRAY_ALPHA8 || format == .RGBA8 || format == .BGRA8;
}

// A zeroed image of the given size, or an empty one when the size or format is invalid. Free it with `free`.
//
// ```jai
// image := make_image(16, 8, .RGBA8);
// defer free(*image);
// assert(image.width == 16 && image.pixels.count == 16 * 8 * 4);
// assert(make_image(0, 8, .RGBA8).pixels.count == 0);
// ```
make_image :: (width: s32, height: s32, format: Pixel_Format) -> Image {
    image: Image;
    if width <= 0 || height <= 0 || bytes_per_pixel(format) == 0 return image;
    // More bytes than an s64 counts.
    if cast(s64) width * height > 0x7fff_ffff_ffff_ffff / bytes_per_pixel(format) return image;

    image.width = width;
    image.height = height;
    image.format = format;
    image.pixels = NewArray(cast(s64) width * height * bytes_per_pixel(format), u8);

    return image;
}

// Frees the pixels and empties the image.
//
// ```jai
// image := make_image(2, 2, .RGB8);
// free(*image);
// assert(image.pixels.count == 0);
// ```
free :: (image: *Image) {
    array_free(image.pixels);
    image.* = .{};
}

// Why a decode or encode failed. `kind` is `.NONE` on success.
//
// ```jai
// _, error := decode_image(cast([] u8) "not an image");
// assert(error.kind == .UNKNOWN_FORMAT);
// ```
Image_Error_Kind :: enum u8 {
    NONE;
    UNKNOWN_FORMAT; // the bytes are not a supported image file
    CORRUPT; // damaged or inconsistent data
    UNSUPPORTED; // a valid feature this module does not handle
    TOO_LARGE; // more pixels than `Decode_Options.max_pixels`
    INVALID_IMAGE; // the [Image] to transform is empty or inconsistent
}

// The outcome of an image operation. It owns nothing; `message` is static.
Image_Error :: struct {
    kind: Image_Error_Kind;
    message: string;
}

// One line describing `error`.
//
// ```jai
// _, error := decode_image(cast([] u8) "not an image");
// assert(error_text(error) == "not a PNG, JPEG, QOI, BMP or PNM image");
// ```
error_text :: (error: Image_Error) -> string {
    if error.kind == .NONE return "no error";

    return error.message;
}

// Limits for [decode_image], [decode_image_as], [read_image_info] and [decode_ico].
// `format` forces the decoder, which is how a test or fuzzer reaches one on bytes with no signature.
//
// ```jai
// bytes := encode_image(make_image(4, 4, .RGB8), .QOI);
// defer free(bytes.data);
// _, error := decode_image(bytes, .{ max_pixels = 8 });
// assert(error.kind == .TOO_LARGE);
// ```
Decode_Options :: struct {
    max_pixels: s64 = DEFAULT_MAX_PIXELS; // files with more pixels are refused before anything is allocated
    format: Image_File_Format; // read the bytes as this format; `.UNKNOWN` finds it from the signature
}

// Options for [encode_image].
//
// ```jai
// image := make_image(32, 32, .RGB8);
// defer free(*image);
// fast := encode_image(image, .PNG, .{ level = 1 });
// defer free(fast.data);
// assert(fast.count > 0);
// ```
Encode_Options :: struct {
    level: s32 = 6; // PNG compression, 0 (stored) to 9 (smallest); other formats ignore it
}

// Encodes `image` as a `.PNG`, `.QOI`, `.BMP` or `.PNM` file (PPM, or PGM for gray). The result is
// allocated with `context.allocator`. A JPEG or `.UNKNOWN` format fails with `.UNSUPPORTED`; an
// empty or inconsistent image fails with `.INVALID_IMAGE`.
//
// ```jai
// image := make_image(4, 4, .RGB8);
// defer free(*image);
//
// qoi, error := encode_image(image, .QOI);
// defer free(qoi.data);
// assert(error.kind == .NONE && qoi.count > 14);
//
// _, jpeg := encode_image(image, .JPEG);
// assert(jpeg.kind == .UNSUPPORTED);
// ```
encode_image :: (image: Image, format: Image_File_Format, options := Encode_Options.{}) -> [] u8, Image_Error {
    if format != .PNG && format != .QOI && format != .BMP && format != .PNM {
        return .[], .{ .UNSUPPORTED, "writing this format is not supported" };
    }

    if !image_is_valid(image) return .[], .{ .INVALID_IMAGE, "the image is empty or inconsistent" };

    if format == .PNG return encode_png(image, options.level), .{};
    if format == .QOI return encode_qoi(image), .{};
    if format == .BMP return encode_bmp(image), .{};

    return encode_ppm(image), .{};
}

// Decodes a PNG, JPEG, QOI, BMP or PNM file into the nearest pixel format to the one it's stored in.
// Files with more than `options.max_pixels` pixels are refused before anything is allocated.
//
// ```jai
// qoi := encode_image(make_image(4, 4, .RGB8), .QOI);
// defer free(qoi.data);
//
// image, error := decode_image(qoi);
// defer free(*image);
// assert(error.kind == .NONE && image.format == .RGB8);
//
// _, failure := decode_image(cast([] u8) "not an image");
// assert(failure.kind == .UNKNOWN_FORMAT);
// ```
decode_image :: (data: [] u8, options := Decode_Options.{}) -> Image, Image_Error {
    image: Image;
    ok := false;
    message := "";

    format := options.format;

    if format == .UNKNOWN format = detect_image_format(data);

    if format == {
        case .PNG; image, ok, message = decode_png(data, options.max_pixels);
        case .JPEG; image, ok, message = decode_jpeg(data, options.max_pixels);
        case .QOI; image, ok, message = decode_qoi(data, options.max_pixels);
        case .BMP; image, ok, message = decode_bmp(data, options.max_pixels);
        case .PNM; image, ok, message = decode_pnm(data, options.max_pixels);
        case; return .{}, .{ .UNKNOWN_FORMAT, "not a PNG, JPEG, QOI, BMP or PNM image" };
    }

    if !ok return .{}, classify(message);

    return image, .{};
}

// Names the file format and reads the size and channel count from the header, without decoding
// the pixels or allocating. `info.format` is set whenever the signature is recognised, even when
// the header is damaged. Only the header is checked: later chunks, tables and image data may still
// be damaged, so use [decode_image] when you need the pixels. Files with more pixels than
// `options.max_pixels` fail with `.TOO_LARGE`.
//
// ```jai
// png := encode_image(make_image(5, 3, .RGBA8), .PNG);
// defer free(png.data);
//
// info, error := read_image_info(png);
// assert(error.kind == .NONE && info.format == .PNG && info.width == 5 && info.height == 3 && info.channels == 4);
//
// unknown, failure := read_image_info(cast([] u8) "not an image");
// assert(failure.kind == .UNKNOWN_FORMAT && unknown.format == .UNKNOWN);
// ```
read_image_info :: (data: [] u8, options := Decode_Options.{}) -> Image_Info, Image_Error {
    format := options.format;
    if format == .UNKNOWN format = detect_image_format(data);

    info: Image_Info;
    ok := false;
    message := "";

    if format == {
        case .PNG; info, ok, message = png_read_info(data, options.max_pixels);
        case .JPEG; info, ok, message = jpeg_read_info(data, options.max_pixels);
        case .QOI; info, ok, message = qoi_read_info(data, options.max_pixels);
        case .BMP; info, ok, message = bmp_peek_info(data, options.max_pixels);
        case .PNM; info, ok, message = pnm_read_info(data, options.max_pixels);
        case; return .{}, .{ .UNKNOWN_FORMAT, "not a PNG, JPEG, QOI, BMP or PNM image" };
    }

    if !ok {
        failure := classify(message);
        return .{ format = format }, failure;
    }

    return info, .{};
}

// Like [decode_image], then converts to `format` if the file holds something else.
//
// ```jai
// qoi := encode_image(make_image(4, 4, .RGB8), .QOI);
// defer free(qoi.data);
//
// image, error := decode_image_as(qoi, .RGBA8);
// defer free(*image);
// assert(error.kind == .NONE && image.format == .RGBA8 && image.pixels[3] == 255);
// ```
decode_image_as :: (data: [] u8, format: Pixel_Format, options := Decode_Options.{}) -> Image, Image_Error {
    image, error := decode_image(data, options);
    if error.kind != .NONE || image.format == format return image, error;

    converted := convert(image, format);

    free(*image);
    if converted.pixels.count == 0 return .{}, .{ .INVALID_IMAGE, "not a pixel format" };

    return converted, .{};
}

#scope_module
#import "Basic";
#import "String";
#import "Extensions/Deflate";
#import "Extensions/SIMD";
Byte_Search :: #import "Extensions/Text";

#scope_export
#load "convert.jai";
#load "transform.jai";
#load "png.jai";
#load "jpeg.jai";
#load "qoi.jai";
#load "bmp.jai";
#load "pnm.jai";
#load "ico.jai";
#load "gif.jai";

#scope_module

// Sorts an internal decoder message into an error kind.
classify :: (message: string) -> Image_Error {
    kind := Image_Error_Kind.CORRUPT;

    if contains(message, "unsupported") || contains(message, "not supported") || contains(message, "not a pixel format") kind = .UNSUPPORTED;
    else if contains(message, "too large") || contains(message, "larger than") kind = .TOO_LARGE;
    else if begins_with(message, "not a ") kind = .UNKNOWN_FORMAT;

    return .{ kind, message };
}

// Which file format the bytes start like, from the signature only.
detect_image_format :: (data: [] u8) -> Image_File_Format {
    starts :: (data: [] u8, prefix: string) -> bool {
        if data.count < prefix.count return false;
        for 0..prefix.count - 1 if data[it] != prefix[it] return false;
        return true;
    }

    if starts(data, "\x89PNG\r\n\x1a\n") return .PNG;
    if starts(data, "\xff\xd8\xff") return .JPEG;
    if starts(data, "qoif") return .QOI;
    if starts(data, "BM") return .BMP;
    if data.count >= 2 && data[0] == #char "P" && data[1] >= #char "2" && data[1] <= #char "6" && data[1] != #char "4" return .PNM;

    return .UNKNOWN;
}
