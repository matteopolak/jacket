// test: skip_on(.ANDROID, .WASM, reason = "needs a native window, and Window_Type has no wasm target") needs(.TEST_FONT) args("${JAIC_TEST_FONT_PATH}")
#import "Basic";
File :: #import "File";
S :: #import "Simp";
#load "support/font-test.jai";

// Ours: Simp's bitmap and font glue
//= exit 0
