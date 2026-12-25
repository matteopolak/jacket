// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
#import "Basic";
#import "Sound_Player";

computed: int;

compute :: (decoder: *Cached_Decoder, page: *Cached_Decoder_Page) {
    computed += 1;
    page.num_samples_contained = 7;
}

main :: () {
    init_sound_player_decode_queue();
    decoder: Cached_Decoder;
    decoder.recompute_page = compute;
    page: Cached_Decoder_Page;
    page.owner = *decoder;
    add_decode_queue_item(*page);
    completed: *Cached_Decoder_Page;

    for i: 0..999 {
        completed = get_next_completed_decode_queue_item();
        if completed break;
        sleep_milliseconds(1);
    }

    assert(completed == *page && page.num_samples_contained == 7 && computed == 1);
    assert(!get_next_completed_decode_queue_item());
    sound_player_shutdown();
    print("ok\n");
}

// Cites: [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:16:03], [@jblow-2016-03-04-demo-code-modification, 1:21:31], [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:40:16]
//= exit 0
