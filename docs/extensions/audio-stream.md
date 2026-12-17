# Audio_Stream

`Extensions/Audio_Stream` decodes audio files without loading them whole and supports seeking. It reads WAV (8, 16, 24 and 32-bit integer PCM, and IMA ADPCM; mono or stereo) and Ogg Vorbis into interleaved `s16` frames. It is `@experimental`. The [music player](../maintainers/tools/dogfood.md) streams through it.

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

- `open` picks the codec by file extension. It copies tags into the reader: `title`, `artist`, `album`, `genre`, `date`, `track` and `comment`, empty when the file has none. Vorbis supplies them from its comments (`TITLE`, `ARTIST`, `ALBUM`, `GENRE`, `DATE`, `TRACKNUMBER`, `COMMENT`). WAV supplies them from a `LIST`/`INFO` chunk (`INAM`, `IART`, `IPRD`, `IGNR`, `ICRD`, `ITRK`, `ICMT`) before or after the samples; the first item of a kind wins, text that is not UTF-8 is read as Latin-1, and an item over 4096 bytes or a damaged list is skipped without failing `open`.
- `rate`, `channels` and `frames` describe the stream. `position` counts frames.
- `seek` is exact and clamps to the ends. For IMA it decodes from the start of the containing block.
- Float WAV and more than two channels are rejected.

## Memory

Memory stays bounded whatever the file size. Vorbis uses `stb_vorbis`' file API. WAV headers go through `Wav_File`; PCM reads through a 4096-frame cache, and IMA keeps one compressed block and its decoded samples.

## WebAssembly

WebAssembly supports WAV PCM and IMA. `open` returns false for `.ogg` there, because the native Vorbis calls are excluded from the compiled module.
