# Audio

`Extensions/Audio` plays and decodes sound. An `Audio_Output` moves audio from a source to a player with pause and seek that take effect at once; it holds no device, so its logic is tested without hardware. `Audio_Device` is a player on the system's own audio (macOS, Linux and Windows) or WebAudio (the browser). A `Reader` decodes audio files without loading them whole and supports seeking. All of it is `@experimental`. The music player uses them.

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
- `Audio_Device` is not there on Android.

## Devices

`Audio_Device` plays through the system's own audio API, through the standard library's native output (`jai_audio_output`, which Sound_Player also uses):

- Windows: WASAPI, in shared mode. The system converts the format and rate.
- macOS: an AudioQueue on the default output device.
- Linux: PulseAudio when its client library (`libpulse.so.0`) loads and a server answers. PipeWire serves the same protocol. Otherwise ALSA's `default` device. `JAI_AUDIO_ALSA_DEVICE` names an ALSA device to use instead.

A program that already uses SDL3 can play through it instead: `#import "Extensions/Audio"(SDL3 = true);`. SDL3 is never needed otherwise. With it, `jacket dep sync` builds SDL3; `jacket dep add sdl3@=3.4.0` chooses another version ([SDL3](sdl3.md)).

## In the browser

On `OS == .WASM`, `Audio_Device` has the same API on WebAudio. Its host calls (`jai_audio_open`, `_put`, `_queued`, `_clear`, `_pause`, `_close`) are answered by `crates/jai-wasm/js/audio_host.mjs`, bundled with the browser engine:

```js
import { createAudioHost } from "./audio_host.mjs";
const audio = createAudioHost();                 // options: AudioContext, events (for tests)
Object.assign(host.functions, audio.functions);  // merge into the WebGPU host's functions
```

- Interleaved `s16` frames become `AudioBuffer`s scheduled back to back on one `AudioContext`; the browser resamples from the device's rate. `queued` counts the frames not yet played, from the context's clock.
- Pause stops the sources and keeps the unplayed frames; resume schedules them again. Clear drops them.
- Browsers start the context suspended. It resumes at the first pointer, key or touch event on the page; frames queue until then (`open_device` still succeeds).
- A page that does not merge the audio functions makes `open_device` return false with `error` set.
- Test: `JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_audio_host.ts` (fake `AudioContext`; the first four tests need no bundle).

## In the engine

`examples/engine` installs `audio_device_driver` in `open_platform` (`modules/Engine/platform.jai`), so games with a window or canvas have sound, natively and in the browser (`examples/engine/web/main.mjs` merges the audio host).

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

The buffer logic is tested with a fake sink. The native device test runs on Linux against ALSA's `null` device, the system test on macOS and Windows against the default output (a host with none passes), and the SDL3 ones, on every desktop OS, against SDL's `dummy` driver and against a missing driver. They check the position, pause and seek behaviour, not sound from real hardware. `tools/native_libs/audio_build_native.py --test-runtime` runs the native output's own checks on a host with a sound server. The reader tests use generated fixtures and need no audio device:

```sh
jacket test --path stdlib/Extensions/Audio
jacket test --path stdlib/Extensions/Audio --interp --os wasm   # portable decoder tests
```

The Vorbis seek test runs on native targets. A WebAssembly test checks the rejection without a foreign call.
