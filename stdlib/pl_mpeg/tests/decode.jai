// test: skip_on(.WASM, reason = "links a native C library that has no wasm build")
// Ours: the pl_mpeg bindings decode a published MPEG-1 clip, the FFmpeg FATE sample mpeg1/full_pel.m1v
// pl_mpeg against the pinned C library (tools/native_libs/build_native_libs.py): decode `full_pel.m1v` of the FFmpeg FATE
// sample suite (the `pl_mpeg-conformance` folder of the output directory, made by tools/conformance/pl_mpeg/fetch.py).
// The clip holds 7 pictures of 176x144 video at the 25 frames per second its sequence header gives. pl_mpeg returns a
// picture once the data after it has been read, so the last two, which end the file, are not returned: it decodes 5.
// The mean luma of the first frame, 114.14, is what FFmpeg's decoder produces; a decoder may differ from it by
// rounding in the inverse transform, so it is checked to within one level.
#import "Basic";
#import "File";
#import "Extensions/System";
#import "pl_mpeg";

// The C `size_t`, which is 32 bits on a 32-bit target.
Size :: type_of(plm_packet_t.length);

main :: () {
    data, found := read_entire_file(tprint("%/pl_mpeg-conformance/full_pel.m1v", output_directory()));

    assert(found, "no clip: fetch it with `python3 tools/portable/build_portable.py data`");

    // The decoder reads the bytes in place, so they stay allocated until it is destroyed.
    buffer := plm_buffer_create_with_memory(data.data, cast(Size) data.count, 0);
    video := plm_video_create_with_buffer(buffer, 1);

    assert(plm_video_has_header(video) != 0, "the clip has a sequence header");
    assert(plm_video_get_width(video) == 176 && plm_video_get_height(video) == 144, "size is %x%", plm_video_get_width(video), plm_video_get_height(video));
    assert(plm_video_get_framerate(video) == 25, "frame rate is %", plm_video_get_framerate(video));

    frames := 0;
    first_mean: float64;
    last_time: float64 = -1.0;

    for 1..100 {
        frame := plm_video_decode(video);

        if frame == null break;

        assert(frame.width == 176 && frame.height == 144, "frame % is %x%", frames, frame.width, frame.height);
        assert(frame.y.width >= 176 && frame.y.height >= 144, "the luma plane covers the frame");
        assert(frame.cb.width == frame.y.width / 2 && frame.cr.height == frame.y.height / 2, "the chroma planes are half the size");
        assert(frame.time > last_time, "frame times increase: % after %", frame.time, last_time);
        offset := frame.time * 25 - cast(float64) cast(s64) (frame.time * 25 + 0.5);

        assert(offset > -0.001 && offset < 0.001, "frame % is at % seconds, not a multiple of the frame time", frames, frame.time);
        last_time = frame.time;

        if frames == 0 {
            sum: u64;

            for row: 0..cast(s32) frame.height - 1 {
                for column: 0..cast(s32) frame.width - 1 sum += frame.y.data[row * cast(s32) frame.y.width + column];
            }

            first_mean = cast(float64) sum / cast(float64) (frame.width * frame.height);
        }

        frames += 1;
    }

    assert(frames == 5, "decoded % frames", frames);
    assert(first_mean > 113.14 && first_mean < 115.14, "the first frame's mean luma is %", first_mean);

    plm_video_destroy(video);
    free(data);
    print("decoded % frames\n", frames);
}

//= stdout
//| decoded 5 frames
