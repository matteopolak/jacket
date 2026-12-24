// The bits above a narrow argument or result of a C call are undefined: a callee declared with a
// narrow type, called through a wider one, must see only its own width, and so must a caller.
#import "Basic";

shift_by :: (n: s32) -> s64 #c_call {
    one: s32 = 1;
    return one << n;
}

same :: (n: s64) -> s64 #c_call {
    return n;
}

main :: () {
    // A call through another signature traps on WebAssembly.
    if OS == .WASM {
        print("ok\n");
        return;
    }

    // Both halves set: the low 32 bits are 1.
    wide := (cast(s64) 1 << 32) + 1;

    widened := cast(#type (n: s64) -> s64 #c_call) shift_by;

    assert(widened(wide) == 2, "argument: %", widened(wide));

    narrowed := cast(#type (n: s64) -> s32 #c_call) same;
    one: s32 = 1;
    shifted := one << narrowed(wide);

    assert(shifted == 2, "result: %", shifted);

    print("ok\n");
}
// Ours: C leaves the upper bits of narrow arguments and results unspecified
