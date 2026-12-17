// test: skip_on(.ANDROID, .WASM, reason = "needs a native window, and Window_Type has no wasm target")
// Canonical dependency check, independent of GetRect and rendering callbacks.
S :: #import "Simp";
#import "Basic";

main :: () {
    texture: S.Texture;
    assert(texture.width == 1);
}

// Cites: [@irvingwash/pcompa, main.jai:43]
//= exit 0
