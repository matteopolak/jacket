// A cast to float32 rounds to float32, whether its operand is a constant or a variable.

#import "Basic";

main :: () {
    folded: float64 = cast(float64) cast(float32) 724.301127; // a constant: rounds through float32

    d: float64 = 724.301127; // float64 on purpose: an untyped `d :=` would be float32
    runtime := cast(float64) cast(float32) d; // a variable: rounds through float32

    print("source d = %\n", formatFloat(d, trailing_width = 10));
    print("folded = % (want same as runtime)\n", formatFloat(folded, trailing_width = 10));
    print("runtime = % (want 724.3011474609)\n", formatFloat(runtime, trailing_width = 10));
    print("runtime != d: % (want true)\n", runtime != d);
    print("folded == runtime: % (want true)\n", folded == runtime);
    assert(runtime != d, "the run-time float32 cast rounds");
    assert(folded == runtime, "the constant float32 cast rounds too");
    print("ok\n");
}
