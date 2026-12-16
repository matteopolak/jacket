// test: skip_on(.ANDROID, .WASM, reason = "needs OpenGL, which has no wasm target") compile_fail
#import "Simp";

main :: () {
    pack_bitmap(null);
}

//= stderr
//| private-helper.jai:5:5: error[unknown-identifier]: unknown identifier `pack_bitmap`
//|         pack_bitmap(null);
//|         ^^^^^^^^^^^
//|
