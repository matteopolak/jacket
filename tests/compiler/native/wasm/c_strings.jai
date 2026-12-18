// Runs the checks of c_strings.c, C code linked from a wasm `native-libs` folder, against the
// wasm runtime's C library.
// Ours: jaic's WASM runtime C library

#import "Basic";

c_strings :: #library,system "c_strings";
c_strings_failures :: (first: *s32) -> s32 #foreign c_strings;

main :: () {
    // The program's own `memcmp` (the intrinsic) and the C code's are the same C function.
    a := "glyph";
    b := "glyps";

    assert(memcmp(a.data, b.data, a.count) < 0 && memcmp(a.data, a.data, a.count) == 0);

    first: s32;
    failures := c_strings_failures(*first);

    if failures print("% failed, first check %\n", failures, first);
    else print("all passed\n");
}
