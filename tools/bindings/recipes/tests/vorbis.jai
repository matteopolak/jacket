// Run by tools/bindings/recipe_tests.py for each tested version of the `vorbis` recipe.

#import "Basic";
#import "Math";
#import "Extensions/Bindings/Ogg";
#import "Extensions/Bindings/Vorbis";

RATE   :: 44100;
FRAMES :: RATE / 2;

// Encodes half a second of a tone to an Ogg Vorbis file in memory, and decodes it with vorbisfile.
main :: () {
    file := encode();
    defer array_free(file);

    said := to_string(vorbis_version_string()); // "Xiph.Org libVorbis 1.3.7"

    advance(*said, "Xiph.Org libVorbis ".count);
    print("version %\n", said);

    frames, peak := decode(file);

    assert(frames == FRAMES, "% frames", frames);
    assert(peak > 0.4 && peak < 0.6, "peak %", peak);
    print("% frames from % bytes\n", frames, file.count);
    print("ok\n");
}

encode :: () -> [..] u8 {
    file: [..] u8;

    info: vorbis_info;

    vorbis_info_init(*info);
    defer vorbis_info_clear(*info);
    assert(vorbis_encode_init_vbr(*info, 1, RATE, 0.4) == 0);

    comment: vorbis_comment;

    vorbis_comment_init(*comment);
    defer vorbis_comment_clear(*comment);
    vorbis_comment_add_tag(*comment, "TITLE", "tone");

    dsp: vorbis_dsp_state;
    block: vorbis_block;

    assert(vorbis_analysis_init(*dsp, *info) == 0);
    defer vorbis_dsp_clear(*dsp);
    assert(vorbis_block_init(*dsp, *block) == 0);
    defer vorbis_block_clear(*block);

    stream: ogg_stream_state;

    assert(ogg_stream_init(*stream, 1) == 0);
    defer ogg_stream_clear(*stream);

    append :: (file: *[..] u8, page: *ogg_page) {
        for 0..page.header_len - 1  array_add(file, page.header[it]);
        for 0..page.body_len - 1    array_add(file, page.body[it]);
    }

    headers: [3] ogg_packet;

    assert(vorbis_analysis_headerout(*dsp, *comment, *headers[0], *headers[1], *headers[2]) == 0);

    for * headers  ogg_stream_packetin(*stream, it);

    page: ogg_page;

    while ogg_stream_flush(*stream, *page)  append(*file, *page);

    // The samples, and then none, which says that they have ended.
    channels := vorbis_analysis_buffer(*dsp, FRAMES);

    for 0..FRAMES - 1  channels[0][it] = cast(float) (0.5 * sin(TAU * 440.0 * it / RATE));

    for count: int.[FRAMES, 0] {
        assert(vorbis_analysis_wrote(*dsp, xx count) == 0);

        while vorbis_analysis_blockout(*dsp, *block) == 1 {
            assert(vorbis_analysis(*block, null) == 0);
            vorbis_bitrate_addblock(*block);

            packet: ogg_packet;

            while vorbis_bitrate_flushpacket(*dsp, *packet) == 1 {
                ogg_stream_packetin(*stream, *packet);

                while ogg_stream_pageout(*stream, *page)  append(*file, *page);
            }
        }
    }

    while ogg_stream_flush(*stream, *page)  append(*file, *page);

    return file;
}

Memory :: struct {
    data: [] u8;
    at: int;
}

read_memory :: (destination: *void, size: u64, count: u64, source: *void) -> u64 #c_call {
    memory := cast(*Memory) source;
    wanted := cast(int) (size * count);

    if wanted > memory.data.count - memory.at  wanted = memory.data.count - memory.at;

    bytes := cast(*u8) destination;

    for 0..wanted - 1  bytes[it] = memory.data[memory.at + it];

    memory.at += wanted;
    return cast(u64) wanted / size;
}

decode :: (bytes: [] u8) -> frames: int, peak: float {
    memory := Memory.{bytes, 0};
    callbacks: ov_callbacks;
    callbacks.read_func = read_memory;

    file: OggVorbis_File;

    assert(ov_open_callbacks(*memory, *file, null, 0, callbacks) == 0);
    defer ov_clear(*file);
    assert(ov_info(*file, -1).rate == RATE);

    frames := 0;
    peak: float = 0;

    while true {
        channels: **float;
        section: s32;
        read := ov_read_float(*file, *channels, 1024, *section);

        assert(read >= 0);
        if read == 0  break;

        for 0..read - 1  peak = max(peak, abs(channels[0][it]));

        frames += read;
    }

    return frames, peak;
}
