# Audio_Stream

`Extensions/Audio_Stream` decodes audio files without loading them whole, and supports seeking. It reads WAV (8, 16, 24 and 32-bit integer PCM, and IMA ADPCM; mono or stereo) and Ogg Vorbis into interleaved `s16` frames. It is `@experimental`. The [music player](../tools/dogfood.md) streams through it.

```jai
Audio :: #import "Extensions/Audio_Stream";

r: Audio.Reader;
if Audio.open(*r, "song.ogg") {
    defer Audio.close(*r);
    samples: [4096 * 2] s16;                  // whole frames only
    while true {
        frames := Audio.read(*r, samples);    // 0 at the end, -1 on error
        if frames <= 0 break;
        ...
    }
    Audio.seek(*r, r.rate * 30);              // jump to 0:30
}
```

## Opening and reading

- `open` picks the codec by file extension. It copies Vorbis `ARTIST`, `ALBUM` and `TITLE` comments into the reader.
- `rate`, `channels` and `frames` describe the stream. `position` counts frames.
- `seek` is exact and clamps to the ends. For IMA it decodes from the start of the containing block.
- Float WAV and more than two channels are rejected.

## Memory

Memory stays bounded whatever the file size.

- Vorbis uses `stb_vorbis`' file API.
- WAV headers go through `Wav_File`. PCM reads through a 4096-frame cache. IMA keeps one compressed block and its decoded samples.

## WebAssembly

WebAssembly supports WAV PCM and IMA. `open` returns false for `.ogg` there, because the native Vorbis calls are excluded from the compiled module.

## Changing it

- A new codec needs a case in `open`, `read` and `seek`, plus fields on `Reader`. Keep the per-reader memory bounded.
- A `Reader` owns its file and buffers. Use it on one thread, do not copy it, and `close` it before reopening. `close` is safe after a failed open.
- Float WAV and more than two channels need a conversion step in `read` before they can be accepted.
- Keep native codec calls inside target guards when adding operations, so portable WAV programs need no decoder imports.
- Depends on `File`, `Wav_File`, `Adpcm` and `stb_vorbis`.

Tests use generated fixtures and need no audio device:

```sh
jacket test --path stdlib/Extensions/Audio_Stream
jacket test --path stdlib/Extensions/Audio_Stream --interp --os wasm   # portable decoder tests
```

The Vorbis seek test runs on native targets. A WebAssembly test checks the rejection without a foreign call.
