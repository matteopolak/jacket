# Audio

`Extensions/Audio` plays and decodes sound. An `Audio_Output` moves audio from a source to a player with pause and seek that take effect at once; it holds no device, so its logic is tested without hardware. `Audio_Device` is a player on SDL3 (macOS, Linux and Windows). A `Reader` decodes audio files without loading them whole and supports seeking. All of it is `@experimental`. The [music player](../maintainers/tools/dogfood.md) uses them.

## Output and device

```jai
Audio :: #import "Extensions/Audio";

device: Audio.Audio_Device;                      // keep it at one address while open
producer := Audio.Audio_Producer.{ data, fill, seek_to };
if Audio.open_device(*device, 44100, 2, producer) {
    defer Audio.close_device(*device);
    while playing {
        Audio.feed(*device.output);              // every few milliseconds
        heard := Audio.position(*device.output); // frames
    }
    Audio.pause(*device.output);                 // silent before it returns
    Audio.seek(*device.output, 44100 * 30);      // old audio is dropped, not played out
    Audio.resume(*device.output);
}
```

- A producer is `fill` (writes whole interleaved `s16` frames and returns how many; 0 at the end, negative on failure) and an optional `seek`. Without a producer, call `write` yourself.
- `feed` keeps a ring ahead of the sink (a fifth of a second by default) and keeps at most 50 ms in the sink. That small queue is all a pause or seek has to throw away.
- `pause` pauses the sink before it returns. `resume` carries on from the same frame.
- `seek` asks the producer to move first. If it refuses, nothing changes. Otherwise the ring and the sink are cleared and refilled before it returns. It works while paused.
- `position` is the source frame being heard, not the frame last queued. `is_finished` is true once the producer has ended and everything it gave was played.
- The ring (`Audio_Ring`) is safe between one writing and one reading thread. An `Audio_Output` itself belongs to one thread.
- `Audio_Sink` is the interface to a player: `put`, `queued`, `clear`, `pause` and `close`. Write one to use another backend or a test double.
- `Audio_Device` is not there on Android and wasm, where SDL3 does not run.

## Reading files

```jai
Audio :: #import "Extensions/Audio";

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

- `open` picks the codec by file extension. It copies tags into the reader: `title`, `artist`, `album`, `genre`, `date`, `track` and `comment`, empty when the file has none. Vorbis supplies them from its comments (`TITLE`, `ARTIST`, `ALBUM`, `GENRE`, `DATE`, `TRACKNUMBER`, `COMMENT`). WAV supplies them from a `LIST`/`INFO` chunk (`INAM`, `IART`, `IPRD`, `IGNR`, `ICRD`, `ITRK`, `ICMT`) before or after the samples; the first item of a kind wins, text that is not UTF-8 is read as Latin-1, and an item over 4096 bytes or a damaged list is skipped without failing `open`.
- `rate`, `channels` and `frames` describe the stream. `position` counts frames.
- `seek` is exact and clamps to the ends. For IMA it decodes from the start of the containing block.
- Float WAV and more than two channels are rejected.
- Memory stays bounded whatever the file size. Vorbis uses `stb_vorbis`' file API. WAV headers go through `Wav_File`; PCM reads through a 4096-frame cache, and IMA keeps one compressed block and its decoded samples.
- WebAssembly supports WAV PCM and IMA. `open` returns false for `.ogg` there, because the native Vorbis calls are excluded from the compiled module.
- A `Reader` owns its file and buffers. Use it on one thread, do not copy it, and `close` it before reopening. `close` is safe after a failed open.

## Testing

The buffer logic is tested with a fake sink. The device tests run against SDL's `dummy` audio driver, so they check the SDL calls and the position and pause behaviour, not sound from real hardware. The reader tests use generated fixtures and need no audio device:

```sh
jacket test --path stdlib/Extensions/Audio
jacket test --path stdlib/Extensions/Audio --interp --os wasm   # portable decoder tests
```

The Vorbis seek test runs on native targets. A WebAssembly test checks the rejection without a foreign call.
