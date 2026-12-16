# ICO file creation

`Ico_File` creates ICO bytes from BGR/BGRA pixels or an image filename. Each output contains 256, 128, 48, 32 and 16 pixel entries. Free the returned `string` with `Basic.free`. On error, it logs and returns an empty string.

## Supported image formats

`Ico_File/load.jai` reads the file and picks the decoder. There is no fallback decoder across the target boundary.

- **Native targets** use stb decoding, including native-only formats such as uncompressed TGA.
- **Wasm** uses `Extensions/Image.decode_image`: PNG, JPEG, QOI, BMP and PNM.

RGB and RGBA decoded formats are accepted. Grayscale and grayscale-alpha outputs are rejected. Palette expansion and JPEG color conversion follow each decoder's output format, so the source encoding alone does not decide which channel layouts are accepted.

## Limits and configuration

- Both loaders reject encoded files larger than `0x7fffffff` bytes.
- Wasm also checks `Image.DEFAULT_MAX_PIXELS` (`1 << 26`) before allocating decoded pixels.
- Native keeps its decoder's dimension checks and the bridge's integer-overflow checks.
- No environment options change decoder routing.
- `JAIC_STDLIB` selects this checkout's stdlib. Native execution requires stb in `JAIC_NATIVE_LIBS`.

## How pixels become an icon

Both paths convert top-down straight RGBA to top-down BGRA before the encoder runs; the encoder stores the rows bottom-up, as the DIB format requires. File bytes, decoded pixels and conversion buffers stay owned until their consumer completes, and are then released. The caller owns only the resulting ICO.

Resizing starts from the original pixels for each entry. It averages sRGB colors in linear light, weighted by alpha, and stores straight BGRA.

Colors whose stored alpha is zero become black. That includes faint colors that quantize to zero while shrinking, and transparent pixels at the source size.

The bottom-up AND mask marks exactly the resized pixels whose alpha is zero, with each mask row padded to four bytes. Windows needs that mask for fully transparent icons, because an all-zero alpha plane invokes legacy icon handling.

Each entry is the 40-byte bitmap header (height doubled), one pixel plane and one mask plane, with no padding after the mask. `get_bytes_for_image` gives those sizes.

## What it relies on

`Basic`, `File`, the encoder and resizer, and native stb or portable `Extensions/Image`.

## Changing it

- Keep reusable decoders in `Extensions/Image`. Keep filename acquisition and format bridging private in `load.jai`.
- Extend the target's fixture matrix before changing accepted formats.
- `Ico_File/encode.jai` owns entry layout and `ico-resize.jai` owns filtering. `Image.resize` has different alpha and color semantics and is not a substitute.
- Changes to conversion or ownership need native and WASI filename regressions, plus the Image malformed-input and ICO/resize tests.

### Running the filename regression

```sh
PYTHONPATH=tools python3 tools/portable/portable_data/wire_consumer.py /tmp/ico-test fixtures
jaic -interp stdlib/Ico_File/tests/filename.jai -- /tmp/ico-test /tmp/ico-test
jaic -os wasm stdlib/Ico_File/tests/filename.jai -exe /tmp/ico-test/filename.wasm
node --no-warnings tools/wasi_run.ts /tmp/ico-test/filename.wasm /tmp/ico-test /tmp/ico-test
```

The two arguments are the input fixture folder and a writable output folder. The WASI run requires Node 24 or newer and a filesystem host. It does not provide browser access to native paths.

The portable-data suite requires the filename, ICO wire and resource-directory WASI cases, and native interpreted, O0 and O2 execution. Its fixture generator constructs independent PNG, BMP and TGA data. Assertions inspect directory offsets and same-size BGRA orientation and alpha, without decoding the resulting ICO through our own decoder.

On Windows, the portable-data suite also consumes clear, mixed-alpha, opaque and faint output through `CreateIconFromResourceEx`. It reads the AND mask with `GetIconInfo` and checks actual `DrawIconEx` compositing for all five sizes.
