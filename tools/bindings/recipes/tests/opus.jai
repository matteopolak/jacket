// Run by tools/bindings/recipe_tests.py for each tested version of the `opus` recipe.

#import "Basic";
#import "Extensions/Bindings/Opus";

main :: () {
    said := to_string(opus_get_version_string()); // "libopus 1.5.2"

    advance(*said, "libopus ".count);
    print("version %\n", said);

    error: s32;
    encoder := opus_encoder_create(48000, 1, OPUS_APPLICATION_AUDIO, *error);

    assert(error == OPUS_OK);
    defer opus_encoder_destroy(encoder);
    decoder := opus_decoder_create(48000, 1, *error);

    assert(error == OPUS_OK);
    defer opus_decoder_destroy(decoder);

    frame: [960] s16;
    packet: [4000] u8;
    size := opus_encode(encoder, frame.data, 960, packet.data, 4000);

    assert(size > 0);
    assert(opus_decode(decoder, packet.data, size, frame.data, 960, 0) == 960);

    print("ok\n");
}
