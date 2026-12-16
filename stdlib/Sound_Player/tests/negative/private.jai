// test: skip_on(.ANDROID, .WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)") compile_fail
#import "Sound_Player";

main :: () {
    lock_producer();
}

//= stderr
//| private.jai:5:5: error[unknown-identifier]: unknown identifier `lock_producer`
//|         lock_producer();
//|         ^^^^^^^^^^^^^
//| help: a similar name exists: `unlock_producer`
//|
