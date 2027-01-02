# Audio

`Extensions/Audio` plays and decodes sound, and is `@experimental`. A `Reader` decodes WAV and Ogg Vorbis files without loading them whole, an `Audio_Output` moves audio from your code to a player with pause and seek that take effect at once, and `Audio_Device` is a player on the system's audio. For SDL3's own audio API instead, see [SDL3](sdl3.md).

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

`open` picks the codec by file extension. `rate`, `channels` and `frames` describe the stream and `position` counts frames read. `read` fills a buffer with whole frames and returns how many, 0 at the end and -1 on error. `seek` is exact and clamps to the ends, though for IMA ADPCM it has to decode from the start of the block. A `Reader` owns its file and buffers, so use it on one thread, don't copy it and `close` it before opening another; closing after a failed `open` is safe.

WAV files may be PCM or IMA ADPCM; float samples and more than two channels are rejected. Memory use doesn't grow with the file's size. On wasm, WAV works but `open` returns false for `.ogg`.

`open` also reads the tags `title`, `artist`, `album`, `genre`, `date`, `track` and `comment`, each empty if the file has none. WAV tags come from a `LIST`/`INFO` chunk, where text that isn't UTF-8 is read as Latin-1, and a damaged tag is skipped without failing `open`.

## Writing files

`Audio.write_wav(path, samples, rate, channels)` writes interleaved `s16` frames, the layout `read` returns, as a PCM WAV file. It returns false for a rate that isn't positive, for more than two channels or half a frame, and when the file can't be written.

## Playing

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

You supply a producer: a `fill` procedure that writes whole interleaved `s16` frames and returns how many (0 at the end, negative on failure), and optionally a `seek`. Without a producer, call `write` yourself. Call `feed` every few milliseconds; it keeps about a fifth of a second buffered and at most 50 ms of that in the player, which is all a pause or seek has to discard.

`pause` silences the player before it returns and `resume` carries on from the same frame. `seek` asks the producer to move first, and if the producer refuses, nothing changes. Otherwise the old audio is dropped and new audio queued before it returns, even while paused. `position` is the frame being heard, not the last one queued (up to one hardware buffer may still be sounding), and `is_finished` is true once the producer has ended and everything it gave has played.

To play through another backend, or a fake in a test, implement `Audio_Sink` (`put`, `queued`, `clear`, `pause` and `close`). An `Audio_Output` belongs to one thread, while the ring inside it is safe between one writing and one reading thread.

## Devices

| System | `Audio_Device` plays through |
| --- | --- |
| Windows | WASAPI in shared mode |
| macOS | AudioQueue |
| Linux | PulseAudio (or PipeWire) when a server answers, else ALSA's `default` device; `JAI_AUDIO_ALSA_DEVICE` names another |
| Web page | WebAudio |
| Android | nothing |

A program that already uses SDL3 can play through it with `#import "Extensions/Audio"(SDL3 = true);`, which makes `jacket dep sync` build SDL3.

## In a web page

`Audio_Device` works the same on wasm. A page hosting your own build merges the audio functions that ship with the browser engine into the ones it gives the program:

```js
import { createAudioHost } from "./audio_host.mjs";
const audio = createAudioHost();                 // options: AudioContext, events
Object.assign(host.functions, audio.functions);  // merge into the WebGPU host's functions
```

A page that doesn't makes `open_device` return false with `error` set. Browsers start audio suspended, so playback begins at the first pointer, key or touch event and frames queue until then.
