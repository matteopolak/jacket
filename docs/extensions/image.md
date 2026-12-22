# Image

`Extensions/Image` decodes and encodes PNG, QOI, BMP and PNM, decodes JPEG, GIF and ICO, converts pixel formats and applies a few transforms: resize, crop, flip, rotate and premultiply. It's plain Jai with no foreign code, so it runs natively, under `jaic -interp`, in wasm and in the playground.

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

An `Image` is `width`, `height`, `format` and `pixels`, rows packed top to bottom, in `GRAY8`, `GRAY_ALPHA8`, `RGB8`, `RGBA8` or `BGRA8`. Everything allocates with `context.allocator`, and errors are an `Image_Error` with a `kind` and a static message, `error_text` rendering one, with a failed decode returning an empty `Image`. Every decoder refuses `width * height > max_pixels` (2^26 by default) before allocating and never reads outside the data, so pass a smaller limit for untrusted input.

## Decoding

`decode_image` picks the decoder from the file's signature, or from `Decode_Options.format`, and returns the file's own format; `decode_image_as` then converts. `read_image_info` reports format, size and channel count from the header of any supported format without decoding or allocating, with the same `max_pixels` check, and `info.format` names the format even when the header is damaged. For PNG it requires the signature and a whole IHDR with a valid checksum, a nonzero size and a valid bit depth and colour type pair, reading nothing after it; for JPEG it walks markers to the first frame header (SOF0 to 2), checked as the decoder does and resolving a deferred height from DNL, but not tables, scans or pixels, so only `decode_image` tells you a file decodes.

PNG returns the nearest of the four 8-bit formats, palettes expanded, a `tRNS` key adding alpha, low-depth gray scaled to 0..255 and 16-bit keeping the high byte, with all filters and Adam7. Critical-chunk CRCs are checked, other ancillary chunks ignored and APNG yields only the default image. `IDAT` is inflated straight into one buffer sized from the header and unfiltered in loops specialised on bytes per pixel (the Up filter with SIMD), and for common layouts that buffer becomes `pixels`.

JPEG covers baseline, extended and progressive Huffman at 8 bits with any sampling factors and restart intervals. One component gives `GRAY8` and the rest `RGB8` (YCbCr, Adobe RGB, CMYK, YCCK), JFIF taking precedence over conflicting Adobe hints and plain and Adobe-inverted CMYK converted each their own way. A deferred height comes from the DNL marker after the first scan, before pixels are allocated, and a DNL with a nonzero frame height is an error as T.81 requires, though the permissive entropy reader doesn't certify that the MCU row count matches. Arithmetic, 12-bit, lossless and hierarchical files are refused and EXIF orientation isn't applied. Structural errors such as zero quantizers, invalid scan order or progressive refinement history are rejected, while truncated entropy data is recovered with neutral samples and a bad restart interval costs only its own MCUs, which isn't strict validation of every damaged stream.

QOI takes 3 or 4 channels in one fully framed file (exact end marker, no extra chunks, no run past the pixel count), BMP the OS/2 and V3 to V5 headers with palettes, RLE, bitfields, bottom-up and top-down, and PNM `P2`, `P3`, `P5` and `P6`. `decode_ico(data)` decodes the largest icon entry, trying the next largest if it can't, and `decode_ico_entry(data, index)` a chosen one without falling back; entries may be PNG or a DIB of 1, 4 or 8-bit palette, 16, 24 or 32-bit colour or `BI_BITFIELDS` masks (run-length DIBs are `.UNSUPPORTED`), AND bits become transparency and legacy XOR and invert effects aren't represented. `decode_gif(data, limits)` returns a `Gif` with a full RGBA8 canvas per frame, transparency and disposal applied, delays in milliseconds and the loop count, freed with `free(*gif)`; `Gif_Limits` sets `max_frames`, `max_bytes` (pixels held at once, two working canvases included) and `max_pixels`, a file past one failing with `.TOO_LARGE` before the excess is allocated, "restore to background" clears to transparent and the trailer may be missing after a complete frame. `decode_image` detects neither ICO nor GIF.

## Encoding and transforming

`encode_image(image, format, options)` writes `.PNG`, `.QOI`, `.BMP` or `.PNM`, JPEG failing with `.UNSUPPORTED`. PNG `Encode_Options.level` 1 to 8 picks a filter per row by sampled sum of absolute values, 9 tries all five over the whole row and 0 stores, with no palette reduction. BMP writes 24-bit, or 32-bit with alpha, and PNM `P6` or `P5`.

`convert` has a loop per format pair from one template, gray from colour being Rec. 709 luma in fixed point, alpha added as 255 and dropped without compositing. `resize` takes `NEAREST`, `BILINEAR` or `BOX`, `BOX` averaging the exact area and best for big shrinks, the filtered modes separable with weights summing to one; alpha isn't premultiplied, so call `premultiply_alpha` first if transparent colours mustn't bleed. `crop` fails with `.INVALID_IMAGE` for an empty or outside rectangle, `flip_*` work in place and `rotate_90(image, .CLOCKWISE)` returns a new image.

PNG time is mostly [Deflate](deflate.md), and the module also uses `Extensions/SIMD` for unfilter and resize loops and `Extensions/Text` to preflight JPEG markers. `Ico_File.create_ico_file_from_bitmap_filename` uses these decoders on wasm with `DEFAULT_MAX_PIXELS`, requiring RGB or RGBA before converting, while native filename loading keeps stb and its formats.
