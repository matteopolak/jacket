# Image

`Extensions/Image` decodes and encodes PNG, QOI, BMP and PNM, decodes JPEG and ICO entries, converts pixel formats and applies a few transforms: resize, crop, flip, rotate and premultiply. It is plain Jai with no foreign code, so it runs natively, under `jaic -interp`, in `-os wasm` and in the playground.

```jai
#import "Extensions/Image";

image, error := decode_image_as(bytes, .RGBA8);   // any supported file, converted; error.kind is .NONE on success
if !ok { print("%\n", error); return; }
defer free(*image);

small := resize(image, 64, 64, .BOX);
png, _ := encode_image(small, .PNG);                         // [] u8, free with array_free
```

An `Image` is `width`, `height`, `format` and `pixels`, with rows packed top to bottom. Formats are `GRAY8`, `GRAY_ALPHA8`, `RGB8`, `RGBA8` and `BGRA8`.

- Everything allocates with `context.allocator`.
- Errors are static strings, and a failed decode returns an empty `Image`.
- Every decoder refuses `width * height > max_pixels` (default 2^26) before allocating and never reads outside the data. Pass a smaller limit for untrusted input.

## Decoding

`decode_image` picks the decoder from the file signature, or from `Decode_Options.format` when you set it and returns the file's own format. Failures are an `Image_Error` with a `kind`; `error_text` renders one. `Decode_Options.max_pixels` bounds the size. `decode_image_as` then calls `convert`.

`read_image_info` reports format, size and channel count from the header of any supported format without decoding or allocating, and applies the same `max_pixels` check. `info.format` names the format even when the header is damaged.

- **PNG:** the signature, then IHDR must be whole with a valid checksum, a non-zero size and a valid bit depth and colour type pair. Nothing after IHDR is read.
- **JPEG:** markers are walked to the first frame header (SOF0-2), which is checked as the decoder checks it, and a deferred height is resolved from DNL. Tables, scans and pixel data are not checked, so use `decode_image` to know that a file decodes.

### PNG

- Returns the nearest of the four 8-bit formats. Palettes expand, a `tRNS` key adds alpha, low-depth gray scales to 0..255, and 16-bit keeps the high byte.
- All filters and Adam7 work.
- Critical-chunk CRCs are checked. Other ancillary chunks are ignored. APNG yields only the default image.
- `IDAT` is inflated straight into one buffer sized from the header and unfiltered with loops specialised on bytes per pixel (the Up filter uses SIMD). For common layouts that buffer becomes `pixels`.

### JPEG

- Baseline, extended and progressive Huffman, 8-bit, any sampling factors 1-4, and restart intervals.
- One component gives `GRAY8`. Everything else gives `RGB8` (YCbCr, Adobe RGB, CMYK and YCCK).
- A deferred height is resolved from the DNL marker after the first scan, before pixels are allocated. A DNL marker with a nonzero frame height is an error, as T.81 requires. DNL validates dimensions and placement, but the permissive entropy reader does not certify that the encoded MCU-row count matches.
- JFIF takes precedence over conflicting Adobe color hints. Ordinary CMYK and Adobe-inverted CMYK use their respective conversions.
- Arithmetic, 12-bit, lossless and hierarchical files are refused. EXIF orientation is not applied.
- Structural errors are rejected, including zero quantizers, invalid scan order and invalid progressive refinement history.
- Truncated entropy data is recovered with neutral samples, and a bad restart interval costs only its own MCUs. This recovery is not strict validation of every damaged stream.

### Other formats

- **QOI:** 3 or 4 channels. The API requires one fully framed file: an exact end marker, no excess chunks and no run past the declared pixel count.
- **BMP:** OS/2 and V3-V5 headers, palettes, RLE, bitfields, bottom-up and top-down.
- **PNM:** `P2`, `P3`, `P5` and `P6`.
- **ICO:** `decode_ico(data)` (in `ico.jai`) decodes the largest icon entry and `decode_ico_entry(data, index)` a chosen one. Entries may be PNG or a DIB with a 1, 4 or 8-bit palette, 16, 24 or 32-bit colour, or `BI_BITFIELDS` channel masks; run-length DIBs are `.UNSUPPORTED`. If the largest entry cannot be decoded, `decode_ico` tries the next largest and so on; `decode_ico_entry` never falls back. `decode_image` does not detect ICO files, so call `decode_ico` directly. AND bits become transparency; background-dependent legacy XOR and invert effects are not represented by the RGBA result.
- **GIF:** `decode_gif(data, limits)` (in `gif.jai`) returns a `Gif` with one full-size RGBA8 canvas per frame, with transparency and disposal applied, a delay in milliseconds and the loop count; call `free(*gif)`. The caller sets `Gif_Limits`: `max_frames`, `max_bytes` (pixel memory held at once, including the two working canvases) and `max_pixels` (screen size). A file past a limit fails with `.TOO_LARGE` before the excess is allocated. Disposal "restore to background" clears to transparent. The file may end without its trailer after a complete frame. `decode_image` does not detect GIF.

## Encoding

`encode_image(image, format, options)` writes `.PNG`, `.QOI`, `.BMP` or `.PNM`; JPEG fails with `.UNSUPPORTED`.

- **PNG:** `Encode_Options.level` 1-8 picks one filter per row by a sampled sum-of-absolute-values heuristic. Level 9 tries all five filters over the whole row. Level 0 stores. There is no palette reduction.
- **BMP** writes 24-bit, or 32-bit with alpha.
- **PNM** writes `P6` or `P5`.

## Converting and transforming

- **`convert`** has one loop per format pair, from a single template. Gray from colour is Rec. 709 luma in fixed point. Alpha is added as 255 and dropped without compositing.
- **`resize`** takes `NEAREST`, `BILINEAR` or `BOX`. `BOX` averages the exact area and is best for big shrinks. The filtered modes are separable, with weights that sum to exactly one. Alpha is not premultiplied, so call `premultiply_alpha` first if transparent colours must not bleed.
- **`crop`** fails with `.INVALID_IMAGE` for an empty or outside rectangle.
- **`flip_*`** work in place. **`rotate_90(image, .CLOCKWISE)`** returns a new image.

## Related modules and coverage

PNG time is mostly [Deflate](deflate.md). The module also uses `Extensions/SIMD` for unfilter and resize loops and `Extensions/Byte_Search` for JPEG marker preflight.

`Ico_File.create_ico_file_from_bitmap_filename` uses these decoders on wasm, applies `DEFAULT_MAX_PIXELS` (`1 << 26`) and requires RGB or RGBA output before conversion. Native filename loading keeps stb and its format coverage. See [ICO file creation](../stdlib/ico-files.md) for ownership, limits and WASI execution.

[Image codec coverage](../tools/image-conformance.md) lists the pinned corpora, independent encoder checks, alternative API profiles and validation commands.

## Tests and benchmarks

`stdlib/Extensions/Image/tests/` covers PNG, QOI, BMP, PNM, conversion and transforms.

- PNG uses 125 generated fixtures. Regenerate them with `python3 stdlib/Extensions/Image/tests/fixtures/generate_png_cases.py`.
- `malformed.jai` runs every decoder on files cut and mutated at every byte, under a tracking allocator.
- `stb_png.jai` needs the C libraries, so it runs native and interp only.
- Fuzz: `PYTHONPATH=tools python3 tools/fuzz/stdlib_fuzz.py Extensions/Image --jaic <jaic>`.

JPEG checks real byte-alignment fill bits at observed scan and restart boundaries: each remaining bit must be one. Synthetic refill bits and unread damaged entropy keep the recovery behaviour above. The check does not certify complete encoded MCU rows.

```sh
jacket bench --path stdlib/Extensions/Image
```

The benchmark compares against `stb_image`, `stb_image_write` and `stb_image_resize` on synthetic photo and UI content, for PNG decode and encode (level 6) and resize.

`image_benches` in `benches/bench.jai` emits the PNG, QOI, conversion and resize case matrix; add shapes or operations there. JPEG cases are in `benches/jpeg_bench.jai` and need the native stb providers, plus `cjpeg` for progressive, grayscale and restart fixtures. Generated files use `target/jpeg-bench`, which `JACKET_OUTPUT_DIR` relocates.

## Changing it

- **New file format.** Give it its own file with a private `decode_<name>` returning `Image, bool, string`; `decode_image` turns the message into an `Image_Error`. Add an entry in `Image_File_Format`, `detect_image_format` and `decode_image` in `module.jai`, and a `#load`. Keep helpers in `#scope_file` with a format prefix (`png_`, `qoi_`), because all files share one module scope.
  Check sizes with `image_size_ok` and the data length before allocating, and call `image_is_valid` at the top of anything that takes an `Image`.
- **New pixel format.** Add it to `Pixel_Format`, `bytes_per_pixel`, `has_alpha` and every pair in `convert`. The `#complete` switches fail to compile until you do.
- **PNG unfilter kernels** are `png_unfilter_bpp` (`$BPP` is compile-time) and `png_paeth`. `png_filter_rows` is the encoder's mirror and must pick the same predictors.
- **JPEG.** Sampling and colour are in `jpeg_output.jai`. A new scan type goes in `jpeg_decode_scan`. Keep DNL preflight and normal marker validation consistent, and maintain each coefficient's progressive bit history in `jpeg_read_scan`. The hot procedures are `#no_abc`, so keep every index guarded and rerun `tests/jpeg_robust.jai` plus a fuzz run under `-sanitize address`. Fixtures come from `tests/fixtures/jpeg/make_fixtures.sh`, which needs `cjpeg`, `djpeg` and `python3`.
- Casts check overflow, so narrowing needs `cast,trunc`. `cast(u32) x << 8` casts the whole shift; parenthesise.
