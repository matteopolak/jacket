#import "Basic";

// The format chunk of a WAV file: encoding, channels, sample rate and sample size.
// Sources: [@qiekn/ootss-cmd, src/platform/windows/time_audio.jai:3], [@awayofmusic/awayofmusic, platform_thegame.jai:1032], [@arnaudvalensi/squirrel-whisperer, src/tests.jai:61]
Waveformatex :: struct #no_padding {
    wFormatTag: s16;
    nChannels: s16;
    nSamplesPerSec: s32;
    nAvgBytesPerSec: s32;
    nBlockAlign: s16;
    wBitsPerSample: s16;
    cbSize: s16;
}

#scope_module
Extras :: #import "internal/audio/wav-extras";
#scope_export

// `Waveformatex.wFormatTag` value for uncompressed PCM data, which `get_wav_header` accepts.
// Sources: [@ivo-balbaert/the_way_to_jai, examples/33/33.10_play_sound.jai:52], [@cakez77/terraria_clone, terraria_clone.jai:193], [@daafu/sokoban, src/audio.jai:112]
WAVE_FORMAT_PCM :: 0x0001;

// `Waveformatex.wFormatTag` value for IMA/DVI ADPCM data, which `get_wav_header` accepts.
// Sources: [@bsalmon842/bs_modules, Sound_Player_bs842/load.jai:61], [@ivo-balbaert/the_way_to_jai, examples/33/33.10_play_sound.jai:56], [@cakez77/terraria_clone, terraria_clone.jai:199]
WAVE_FORMAT_DVI_ADPCM :: 0x0011;

// Reads the format and sample data out of a WAV file held in memory. `samples` points into
// `file_data`; nothing is copied. `success` is false when the file is not a RIFF/WAVE with a
// readable `fmt ` and `data` chunk in PCM or ADPCM. PCM written as `WAVE_FORMAT_EXTENSIBLE` is read
// and reported as `WAVE_FORMAT_PCM`.
//
// ```jai
// bytes: [48] u8 = .[
//     82, 73, 70, 70, 40, 0, 0, 0, 87, 65, 86, 69, // "RIFF", size, "WAVE"
//     102, 109, 116, 32, 16, 0, 0, 0, 1, 0, 1, 0, // "fmt ", PCM, mono
//     0x40, 0x1f, 0, 0, 0x40, 0x1f, 0, 0, 1, 0, 8, 0, // 8000 Hz, 8 bits
//     100, 97, 116, 97, 4, 0, 0, 0, 1, 2, 3, 4]; // "data", 4 samples
// file: string = .{ 48, bytes.data };
// format, samples, ok := get_wav_header(file);
// assert(ok && format.nChannels == 1 && format.nSamplesPerSec == 8000 && samples.count == 4);
// ```
// Sources: [@arnaudvalensi/squirrel-whisperer, src/tests.jai:59], [@ivo-balbaert/the_way_to_jai, examples/33/33.10_play_sound.jai:46], [@cakez77/terraria_clone, terraria_clone.jai:186]
get_wav_header :: (file_data: string) -> (format: Waveformatex, samples: string, success: bool = false, extra: Extras.Wav_Extras) {
    result: Waveformatex;
    details: Extras.Wav_Extras;
    data: string;

    if file_data.count < 12 return result, data, false, details;
    if !tag(file_data.data, "RIFF") || !tag(file_data.data + 8, "WAVE") return result, data, false, details;

    limit := min(file_data.count, cast(s64) read_u32(file_data.data + 4) + 8);
    cursor: s64 = 12;
    have_format := false;
    have_data := false;

    while cursor <= limit - 8 {
        header := file_data.data + cursor;
        length := cast(s64) read_u32(header + 4);

        cursor += 8;
        available := min(length, limit - cursor);
        bytes := file_data.data + cursor;

        if tag(header, "fmt ") && !have_format {
            if available < 16 return result, data, false, details;

            result.wFormatTag = cast,no_check(s16) read_u16(bytes);
            result.nChannels = cast,no_check(s16) read_u16(bytes + 2);
            result.nSamplesPerSec = cast,no_check(s32) read_u32(bytes + 4);
            result.nAvgBytesPerSec = cast,no_check(s32) read_u32(bytes + 8);
            result.nBlockAlign = cast,no_check(s16) read_u16(bytes + 12);
            result.wBitsPerSample = cast,no_check(s16) read_u16(bytes + 14);
            if available >= 18 result.cbSize = cast,no_check(s16) read_u16(bytes + 16);
            // The extensible form carries the encoding in a GUID; PCM written that way is reported as PCM.
            if cast,no_check(u16) result.wFormatTag == EXTENSIBLE && available >= 40 && cast,no_check(u16) result.cbSize >= 22 && is_pcm_guid(bytes + 24) result.wFormatTag = WAVE_FORMAT_PCM;
            if result.wFormatTag != WAVE_FORMAT_PCM && result.wFormatTag != WAVE_FORMAT_DVI_ADPCM return result, data, false, details;

            if result.wFormatTag == WAVE_FORMAT_DVI_ADPCM {
                if available < 20 || read_u16(bytes + 16) < 2 return result, data, false, details;
                details.wSamplesPerBlock = cast,no_check(s32) read_u16(bytes + 18);
            }

            have_format = true;
        } else if tag(header, "fact") {
            if available < 4 return result, data, false, details;
            details.wSamplesAccordingToFactChunk = cast,no_check(s32) read_u32(bytes);
        } else if tag(header, "data") && !have_data {
            data = .{ available, bytes };
            have_data = true;
        }

        if length > limit - cursor break;

        cursor += length + (length & 1);
    }

    return result, data, have_format && have_data, details;
}

#scope_file

EXTENSIBLE :: 0xFFFE;

// The GUID that marks integer PCM in an extensible `fmt ` chunk.
is_pcm_guid :: (bytes: *u8) -> bool {
    expected := u8.[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

    for expected if bytes[it_index] != it return false;

    return true;
}

tag :: (bytes: *u8, expected: string) -> bool {
    for i: 0..3 if bytes[i] != expected[i] return false;
    return true;
}

read_u16 :: (bytes: *u8) -> u16 {
    low := cast(u16) bytes[0];
    high := cast(u16) bytes[1];
    return low | (high << 8);
}

read_u32 :: (bytes: *u8) -> u32 {
    a := cast(u32) bytes[0];
    b := cast(u32) bytes[1];
    c := cast(u32) bytes[2];
    d := cast(u32) bytes[3];

    return a | (b << 8) | (c << 16) | (d << 24);
}
