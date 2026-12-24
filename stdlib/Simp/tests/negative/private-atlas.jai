// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") compile_fail
#import "Simp";

main :: () {
    atlas_create_page(64, 64);
}

//= stderr
//| private-atlas.jai:5:5: error[unknown-identifier]: unknown identifier `atlas_create_page`
//|         atlas_create_page(64, 64);
//|         ^^^^^^^^^^^^^^^^^
//|
