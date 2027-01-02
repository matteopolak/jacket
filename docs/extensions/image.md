# Image

`Extensions/Image` decodes and encodes PNG, QOI, BMP and PNM, decodes JPEG, GIF and ICO, and converts, resizes, crops, flips and rotates the result. Pick it over the `stb_image` bindings when you want no C library: it's plain Jai, so it runs natively, under `jaic -interp`, in wasm and in the playground.

```jai
#import "Basic";
#import "Extensions/Image";

main :: () {
    pixels: [16 * 16 * 4] u8;
    for i: 0..16 * 16 - 1 {
        x := i % 16;
        pixels[i * 4] = cast(u8) (x * 16);
        pixels[i * 4 + 3] = 255;
    }
    image := Image.{ width = 16, height = 16, format = .RGBA8, pixels = pixels };

    png, error := encode_image(image, .PNG);
    print("% %\n", error.kind, png.count);

    info, read := read_image_info(png);
    print("% %x% %\n", info.format, info.width, info.height, read.kind);

    decoded, failure := decode_image_as(png, .RGB8);
    print("% % %\n", failure.kind, decoded.format, decoded.pixels.count);

    small := resize(decoded, 4, 4, .BOX);
    print("%\n", small.pixels[0]);

    _, limit := decode_image(png, .{ max_pixels = 100 });
    print("%\n", limit.kind);

    free(*decoded);
    free(*small);
    array_free(png);
}
```

```text
NONE 90
PNG 16x16 NONE
NONE RGB8 768
24
TOO_LARGE
```

An `Image` is `width`, `height`, `format` and `pixels`, with rows packed top to bottom, in `GRAY8`, `GRAY_ALPHA8`, `RGB8`, `RGBA8` or `BGRA8`. Everything allocates with `context.allocator`. An `Image_Error` has a `kind` and a static message, `error_text` gives it as one line, and a failed decode returns an empty `Image`.

Every decoder refuses more than `max_pixels` (2^26 by default) before allocating and never reads past the data, so pass a smaller limit for untrusted input.

## Decoding

`decode_image` picks the decoder from the file's signature, or from `Decode_Options.format`, and keeps the file's own pixel format; `decode_image_as` converts to the one you ask for. `read_image_info` reads the format, size and channel count from the header without decoding or allocating. A file with a good header can still fail to decode.

- PNG gives 8-bit channels, with palettes expanded, 16-bit samples cut to their high byte and transparency as an alpha channel. An animated PNG yields its default image.
- JPEG covers baseline, extended and progressive 8-bit files and gives `GRAY8` or `RGB8`, converting CMYK. Arithmetic, 12-bit, lossless and hierarchical files are refused. EXIF orientation isn't applied. A truncated file decodes, with gray where the data is missing.
- BMP covers palettes, RLE and bitfields, and PNM the `P2`, `P3`, `P5` and `P6` forms.

### ICO and GIF

`decode_image` doesn't detect these. `decode_ico(data)` returns the largest icon in the file that it can decode, and `decode_ico_entry(data, index)` a particular one. `decode_gif(data, limits)` returns a `Gif` with a full RGBA8 canvas for each frame, delays in milliseconds and the loop count; free it with `free(*gif)`. `Gif_Limits` sets `max_frames`, `max_bytes` and `max_pixels`, and a file past any of them fails with `.TOO_LARGE`.

## Encoding

`encode_image(image, format, options)` writes `.PNG`, `.QOI`, `.BMP` or `.PNM`. There's no JPEG encoder, so `.JPEG` fails with `.UNSUPPORTED`. For PNG, `Encode_Options.level` runs from 0, which stores without compressing, to 9, the smallest and slowest.

## Transforming

`convert` changes the pixel format. Colour becomes gray by Rec. 709 luma, and alpha is dropped without compositing. `resize` takes `NEAREST`, `BILINEAR` or `BOX`, of which `BOX` is best for large reductions. It treats alpha like any other channel, so call `premultiply_alpha` first if the colours of transparent pixels mustn't bleed into their neighbours. `crop` fails with `.INVALID_IMAGE` for a rectangle that's empty or outside the image, `flip_*` work in place and `rotate_90(image, .CLOCKWISE)` returns a new image.
