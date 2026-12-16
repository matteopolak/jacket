// test: skip_on(.ANDROID, .WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)") compile_fail
#import "Sound_Player";

main :: () {
    pointer := *sound_mutex;
}

//= stderr
//| private-mutex.jai:5:17: error[unknown-identifier]: unknown identifier `sound_mutex`
//|         pointer := *sound_mutex;
//|                     ^^^^^^^^^^^
//|
