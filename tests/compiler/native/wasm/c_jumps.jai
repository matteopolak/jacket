// Runs the checks of c_jumps.c, setjmp and longjmp in C code linked from a wasm `native-libs`
// folder.
// Ours: the wasm setjmp support in tools/native_libs/wasm/sjlj.c

#import "Basic";

c_jumps :: #library,system "c_jumps";
c_jumps_failures :: (first: *s32) -> s32 #foreign c_jumps;

main :: () {
    first: s32;
    failures := c_jumps_failures(*first);

    if failures print("% failed, first check %\n", failures, first);
    else print("all passed\n");
}
