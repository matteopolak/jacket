// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Sound_Player has an audio backend on Windows, macOS and Linux only") should_fail("audio magic read outside input")
A :: #import "Sound_Player";

main :: () {
    A.get_magic4("abc", 0);
}

//= stdout
//= stderr
