# Changing Audio_Stream

Notes for changing the code behind [Audio_Stream](../../../extensions/audio-stream.md).

- A new codec needs a case in `open`, `read` and `seek`, plus fields on `Reader`. Keep per-reader memory bounded.
- A `Reader` owns its file and buffers. Use it on one thread, do not copy it, and `close` it before reopening. `close` is safe after a failed open.
- Accepting float WAV or more than two channels needs a conversion step in `read`.
- Keep native codec calls inside target guards, so portable WAV programs need no decoder imports.
- Depends on `File`, `Wav_File`, `Adpcm` and `stb_vorbis`.

Tests use generated fixtures and need no audio device:

```sh
jacket test --path stdlib/Extensions/Audio_Stream
jacket test --path stdlib/Extensions/Audio_Stream --interp --os wasm   # portable decoder tests
```

The Vorbis seek test runs on native targets. A WebAssembly test checks the rejection without a foreign call.
