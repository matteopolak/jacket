// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only") compile_fail
#import "Sound_Player";

main :: () {
    pointer := *sound_mutex;
}

//= stderr
//| private-mutex.jai:5:17: error[unknown-identifier]: unknown identifier `sound_mutex`
//|         pointer := *sound_mutex;
//|                     ^^^^^^^^^^^
//|
