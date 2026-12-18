# Changing Audio

Notes for changing the code behind [Audio](../../../extensions/audio.md).

- A new codec needs a case in `open`, `read` and `seek` in `stream.jai`, plus fields on `Reader`. Keep per-reader memory bounded.
- A `Reader` owns its file and buffers. Use it on one thread, do not copy it, and `close` it before reopening. `close` is safe after a failed open.
- Accepting float WAV or more than two channels needs a conversion step in `read`.
- Keep native codec calls inside target guards, so portable WAV programs need no decoder imports.
- `device.jai` is loaded on macOS, Linux, Windows and wasm. `native.jai` plays through `jai_audio_output` (`stdlib/internal/audio/native/output.c`: CoreAudio, WASAPI, PulseAudio, ALSA); `sdl.jai` is used only with `SDL3 = true`.
- Depends on `File`, `Wav_File`, `Adpcm`, `stb_vorbis`, the `jai_audio_output` library and, with `SDL3 = true`, `Extensions/SDL3`.

Tests use generated fixtures. `tests/system.jai` plays a short tone on the default device of macOS and Windows and passes when the host has none:

```sh
jacket test --path stdlib/Extensions/Audio
jacket test --path stdlib/Extensions/Audio --interp --os wasm   # portable decoder tests
```

The Vorbis seek test runs on native targets. A WebAssembly test checks the rejection without a foreign call.
