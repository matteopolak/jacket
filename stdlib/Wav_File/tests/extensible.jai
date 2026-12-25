// Ours: `get_wav_header` reads the `WAVE_FORMAT_EXTENSIBLE` form of PCM and reports it as PCM.
#import "Basic";
#import "Wav_File";

// A file whose `fmt ` chunk is extensible, with `subformat` as the first two bytes of its GUID.
extensible :: (subformat: u8) -> string {
    head := u8.[82, 73, 70, 70, 66, 0, 0, 0, 87, 65, 86, 69, 102, 109, 116, 32, 40, 0, 0, 0,
        0xFE, 0xFF, 1, 0, 0x40, 0x1f, 0, 0, 0xC0, 0x5d, 0, 0, 3, 0, 24, 0, 22, 0, 24, 0, 4, 0, 0, 0,
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
        100, 97, 116, 97, 6, 0, 0, 0, 1, 2, 3, 4, 5, 6];
    head[44] = subformat;

    return copy_string(.{ head.count, head.data });
}

main :: () {
    format, samples, ok := get_wav_header(extensible(1));

    assert(ok && format.wFormatTag == WAVE_FORMAT_PCM);
    assert(format.nChannels == 1 && format.wBitsPerSample == 24 && samples.count == 6 && samples[0] == 1);

    // IEEE float is not accepted in either form.
    _, _, float := get_wav_header(extensible(3));

    assert(!float);

    // An extension size with the top bit set is a large size, not a negative one.
    large := extensible(1);
    large[37] = 0x80;
    _, _, large_ok := get_wav_header(large);

    assert(large_ok);
    print("ok\n");
}

//= stdout
//| ok
