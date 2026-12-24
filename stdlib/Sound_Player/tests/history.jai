// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only")
#import "Basic";
#import "Sound_Player";

main :: () {
    // Direct advancement also works before init and without recording samples.
    // Private extrema/counters have no public observation API.
    for 0..129 advance_history_cursor();
    print("ok\n");
}

// Cites: [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:35:38]
//= exit 0
