// test: skip_on(.ANDROID, .WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)") compile_fail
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
