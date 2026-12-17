# Changing Audio

Notes for changing the code behind [Audio](../../../extensions/audio.md).

- A new codec needs a case in `open`, `read` and `seek` in `stream.jai`, plus fields on `Reader`. Keep per-reader memory bounded.
- A `Reader` owns its file and buffers. Use it on one thread, do not copy it, and `close` it before reopening. `close` is safe after a failed open.
- Accepting float WAV or more than two channels needs a conversion step in `read`.
- Keep native codec calls inside target guards, so portable WAV programs need no decoder imports.
- `device.jai` is loaded only where SDL3 runs (macOS, Linux and Windows), so the rest of the module builds on Android and wasm.
- Depends on `File`, `Wav_File`, `Adpcm`, `stb_vorbis` and, for the device, `Extensions/SDL3`.

Tests use generated fixtures and need no audio device:

```sh
jacket test --path stdlib/Extensions/Audio
jacket test --path stdlib/Extensions/Audio --interp --os wasm   # portable decoder tests
```

The Vorbis seek test runs on native targets. A WebAssembly test checks the rejection without a foreign call.
