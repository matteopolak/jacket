// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs the native SDL library, which has no binding for Android, iOS or wasm")
K :: #import "Keymap";

main :: () {
    map: K.Keymap;
    K.reset_keymap(*map);
}

// Ours: Windows platform glue (Win32 calls and console, not Jai behaviour)
//= exit 0
