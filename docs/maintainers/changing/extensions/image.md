# Changing Image

Notes for changing the code behind [Image](../../../extensions/image.md).

## Making a change

- **New file format.** Give it its own file with a private `decode_<name>` returning `Image, bool, string`; `decode_image` turns the message into an `Image_Error`. Add an entry in `Image_File_Format`, `detect_image_format` and `decode_image` in `module.jai`, and a `#load`. Keep helpers in `#scope_file` with a format prefix (`png_`, `qoi_`), because all files share one module scope.
  Check sizes with `image_size_ok` and the data length before allocating, and call `image_is_valid` at the top of anything that takes an `Image`.
- **New pixel format.** Add it to `Pixel_Format`, `bytes_per_pixel`, `has_alpha` and every pair in `convert`. The `#complete` switches fail to compile until you do.
- **PNG unfilter kernels** are `png_unfilter_bpp` (`$BPP` is compile-time) and `png_paeth`. `png_filter_rows` is the encoder's mirror and must pick the same predictors.
- **JPEG.** Sampling and colour are in `jpeg_output.jai`. A new scan type goes in `jpeg_decode_scan`. Keep DNL preflight and normal marker validation consistent, and maintain each coefficient's progressive bit history in `jpeg_read_scan`. The hot procedures are `#no_abc`, so keep every index guarded and rerun `tests/jpeg_robust.jai` plus a fuzz run under `-sanitize address`. Fixtures are not committed: `jacket test` runs `tools/conformance/image/generate_jpeg.py`, which builds `cjpeg` and `djpeg` from the libjpeg-turbo commit in `tools/test-data.toml` (needs `git`, `cmake`, a C compiler and `python3`, and says how to install what is missing) and then `tools/conformance/image/jpeg/make_fixtures.sh`. They land in `target/image-conformance/jpeg/`.
- Casts check overflow, so narrowing needs `cast,trunc`. `cast(u32) x << 8` casts the whole shift; parenthesise.

## Tests and benchmarks

`stdlib/Extensions/Image/tests/` covers PNG, QOI, BMP, PNM, conversion and transforms.

- PNG uses 125 generated fixtures. Regenerate them with `python3 stdlib/Extensions/Image/tests/fixtures/generate_png_cases.py`.
- `malformed.jai` runs every decoder on files cut and mutated at every byte, under a tracking allocator.
- `stb_png.jai` needs the C libraries, so it runs native and interp only.
- Fuzz: `python3 tools/fuzz/stdlib_fuzz.py Extensions/Image --jaic <jaic>`.

JPEG checks real byte-alignment fill bits at observed scan and restart boundaries: each remaining bit must be one. Synthetic refill bits and unread damaged entropy keep the recovery behaviour above. The check does not certify complete encoded MCU rows.

```sh
jacket bench --path stdlib/Extensions/Image
```

The benchmark compares against `stb_image`, `stb_image_write` and `stb_image_resize` on synthetic photo and UI content, for PNG decode and encode (level 6) and resize.

`image_benches` in `benches/bench.jai` emits the PNG, QOI, conversion and resize case matrix; add shapes or operations there. JPEG cases are in `benches/jpeg_bench.jai` and need the native stb providers, plus `cjpeg` for progressive, grayscale and restart fixtures. Generated files use `target/jpeg-bench`, which `JACKET_OUTPUT_DIR` relocates.
