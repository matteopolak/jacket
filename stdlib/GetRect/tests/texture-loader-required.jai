// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") should_fail("texture loader callback required")
// Texture creation requires the caller's actual resource loader.
#import "GetRect";

main :: () {
    require_texture("caller-provided pixels");
}

// Cites: [@jblow-stream-2022-03-13-ui-situation, 0:40:00]
//= stdout
//= stderr
