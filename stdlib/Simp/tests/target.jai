// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Canonical dependency check, independent of GetRect and rendering callbacks.
S :: #import "Simp";
#import "Basic";

main :: () {
    texture: S.Texture;
    assert(texture.width == 1);
}

// Cites: [@irvingwash/pcompa, main.jai:43]
//= exit 0
