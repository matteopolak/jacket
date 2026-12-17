# Changing ICO file creation

Notes for changing the code behind [ICO file creation](../../../stdlib/ico-files.md).

## Making a change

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

## What it relies on

`Basic`, `File`, the encoder and resizer, and native stb or portable `Extensions/Image`.
