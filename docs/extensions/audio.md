# Audio

`Extensions/Audio` plays and decodes sound. A `Reader` decodes WAV and Ogg Vorbis files without loading them whole, an `Audio_Output` moves audio from a source to a player with a pause and seek that take effect at once, and `Audio_Device` is a player on the system's audio. The output holds no device, so its logic is tested without hardware. All of it is `@experimental`, and the music player uses it.

## Reading files

This writes a one-second mono WAV of a ramp and reads it back:

```jai
#import "Basic";
#import "File";
Audio :: #import "Extensions/Audio";

main :: () {
    write_wav("ramp.wav", 8000, 8000);

    reader: Audio.Reader;
    if !Audio.open(*reader, "ramp.wav") return;
    defer Audio.close(*reader);
    print("% Hz, % channel, % frames\n", reader.rate, reader.channels, reader.frames);

    samples: [1024] s16;
    total := 0;
    while true {
        frames := Audio.read(*reader, samples);
        if frames <= 0 break;
        total += frames;
    }
    print("read %\n", total);

    Audio.seek(*reader, 100);
    Audio.read(*reader, samples);
    print("% at %\n", samples[0], reader.position);
    file_delete("ramp.wav");
}

write_wav :: (path: string, rate: int, frames: int) {
    b: String_Builder;
    word :: (b: *String_Builder, value: int, count: int) {
        for 0..count - 1 append(b, cast,trunc(u8) (value >> (8 * it)));
    }
    append(*b, "RIFF"); word(*b, 36 + frames * 2, 4);
    append(*b, "WAVEfmt "); word(*b, 16, 4);
    word(*b, 1, 2); word(*b, 1, 2); word(*b, rate, 4); word(*b, rate * 2, 4);
    word(*b, 2, 2); word(*b, 16, 2);
    append(*b, "data"); word(*b, frames * 2, 4);
    for 0..frames - 1 word(*b, it, 2);
    write_entire_file(path, builder_to_string(*b));
}
```

```text
8000 Hz, 1 channel, 8000 frames
read 8000
100 at 1124
```

`open` picks the codec by file extension, and `rate`, `channels` and `frames` describe the stream, with `position` counting frames. `read` takes a buffer of whole frames and returns how many it filled, 0 at the end and -1 on error, `seek` is exact and clamps to the ends (for IMA ADPCM it decodes from the start of the containing block) and float WAV and more than two channels are rejected. Memory stays bounded whatever the file's size: Vorbis goes through `stb_vorbis`' file API, PCM reads through a cache of 4096 frames and IMA keeps one compressed block and its samples. A `Reader` owns its file and buffers, so use it on one thread, don't copy it and `close` it before opening again, which is safe after a failed open. wasm decodes WAV PCM and IMA but returns false for `.ogg`, since the Vorbis calls are left out of the module.

`open` also copies tags: `title`, `artist`, `album`, `genre`, `date`, `track` and `comment`, empty when the file has none. Vorbis takes them from its comments, and WAV from a `LIST`/`INFO` chunk before or after the samples, where the first item of a kind wins, text that isn't UTF-8 is read as Latin-1, and an item over 4096 bytes or a damaged list is skipped without failing `open`.

## Writing files

`Audio.write_wav(path, samples, rate, channels)` writes interleaved `s16` frames, the layout `read` returns, as a PCM WAV file. It returns false for a rate that isn't positive, for more than two channels or half a frame, and when the file can't be written.

## Output and device

```jai fragment
Audio :: #import "Extensions/Audio";

device: Audio.Audio_Device;                      // keep it at one address while open
producer := Audio.Audio_Producer.{ data, fill, seek_to };
if Audio.open_device(*device, 44100, 2, producer) {
    defer Audio.close_device(*device);
    while playing {
        Audio.feed(*device.output);              // every few milliseconds
        heard := Audio.position(*device.output); // in frames
    }
    Audio.pause(*device.output);                 // silent before it returns
    Audio.seek(*device.output, 44100 * 30);      // old audio is dropped, not played out
    Audio.resume(*device.output);
}
```

A producer is `fill`, which writes whole interleaved `s16` frames and returns how many (0 at the end, negative on failure), and an optional `seek`; without one, call `write` yourself. `feed` keeps a ring a fifth of a second ahead of the sink by default and at most 50 ms in the sink, which is all a pause or seek has to throw away. `pause` pauses the sink before returning and `resume` carries on from the same frame. `seek` asks the producer to move first, and if it refuses nothing changes, otherwise the ring and sink are cleared and refilled before it returns, which works while paused too. `position` is the source frame being heard rather than the last one queued, though up to a hardware buffer can still be sounding, and `is_finished` is true once the producer has ended and everything it gave was played.

The ring (`Audio_Ring`) is safe between one writing and one reading thread, while an `Audio_Output` belongs to one. `Audio_Sink` is the interface to a player (`put`, `queued`, `clear`, `pause` and `close`), which you implement for another backend or a test double.

`Audio_Device` plays through the standard library's native output (`jai_audio_output`, which `Sound_Player` uses too): WASAPI in shared mode on Windows, an AudioQueue on macOS, and on Linux PulseAudio when `libpulse.so.0` loads and a server answers (PipeWire speaks the same protocol), otherwise ALSA's `default` device, with `JAI_AUDIO_ALSA_DEVICE` naming another. There's none on Android. A program already using SDL3 can play through that instead with `#import "Extensions/Audio"(SDL3 = true);`, which makes `jacket dep sync` build SDL3; see [SDL3](sdl3.md).

`examples/engine` installs `audio_device_driver` in `open_platform`, so games with a window or canvas have sound both natively and in the browser.

## In the browser

On wasm, `Audio_Device` has the same API on WebAudio, its host calls (`jai_audio_open`, `_put`, `_queued`, `_clear`, `_pause` and `_close`) answered by `crates/jai-wasm/js/audio_host.mjs`, which ships with the browser engine:

```js
import { createAudioHost } from "./audio_host.mjs";
const audio = createAudioHost();                 // options: AudioContext, events (for tests)
Object.assign(host.functions, audio.functions);  // merge into the WebGPU host's functions
```

Frames become `AudioBuffer`s scheduled back to back on one `AudioContext`, which resamples, and `queued` counts from the context's clock the frames not yet played. Pause stops the sources and keeps what's unplayed for resume to schedule again, while clear drops it. Browsers start the context suspended, so it resumes at the first pointer, key or touch event and frames queue until then, `open_device` still succeeding. A page that doesn't merge these functions makes `open_device` return false with `error` set.

## Testing

```sh
jacket test --path stdlib/Extensions/Audio
jacket test --path stdlib/Extensions/Audio --interp --os wasm   # portable decoder tests
```

The buffer logic is tested with a fake sink and the reader with generated files, so neither needs a device. The device tests run against ALSA's `null` device on Linux, the default output on macOS and Windows (a host with none passes) and, for SDL3, its `dummy` driver and a missing one. They check position, pause and seek, not sound from real hardware. `tools/native_libs/audio_build_native.py --test-runtime` checks the native output on a host with a sound server, and `JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_audio_host.ts` tests the browser host with a fake `AudioContext`.
