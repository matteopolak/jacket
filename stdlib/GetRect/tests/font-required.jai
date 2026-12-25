// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") should_fail("em requires a font")
// Metrics require an actual canonical font pointer.
G :: #import "GetRect";

main :: () {
    G.em(1.0, null);
}

// Ours: GetRect's platform clipboard and cursor glue
//= stdout
//= stderr
