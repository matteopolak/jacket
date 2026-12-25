// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only") compile_fail
#import "Sound_Player";

main :: () {
    lock_player();
}

//= stderr
//| private-player-helper.jai:5:5: error[unknown-identifier]: unknown identifier `lock_player`
//|         lock_player();
//|         ^^^^^^^^^^^
//| help: a similar name exists: `unlock_player`
//|
