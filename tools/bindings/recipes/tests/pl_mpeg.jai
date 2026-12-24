// Run by tools/bindings/recipe_tests.py for each tested version of the `pl_mpeg` recipe.

#import "Basic";
#import "Extensions/Bindings/Pl_Mpeg";

main :: () {
    // The sequence header of a video of 176 by 144 pixels at 25 frames a second. The decoder waits until
    // the longest header would fit, which is 140 bytes.
    header := u8.[0, 0, 1, 0xB3, 0x0B, 0x00, 0x90, 0x13, 0xFF, 0xFF, 0xE0, 0x18];
    stream: [160] u8;

    for header stream[it_index] = it;

    buffer := plm_buffer_create_with_memory(stream.data, stream.count, 0);
    video := plm_video_create_with_buffer(buffer, 1);

    assert(plm_video_has_header(video) != 0);

    width, height := plm_video_get_width(video), plm_video_get_height(video);

    assert(width == 176 && height == 144, "% by %", width, height);
    assert(plm_video_get_framerate(video) == 25, "% frames a second", plm_video_get_framerate(video));
    assert(plm_video_decode(video) == null, "there is no picture to decode");
    plm_video_destroy(video);

    print("ok\n");
}
