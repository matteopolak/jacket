// The sum and product of two NaNs with different payloads have the first one's, in every lane of
// an AVX2 procedure with many floats live. `crates/jaic-cli/tests/native/vector_ops.rs` compares
// each backend with the interpreter.
//
// Each pair of operands appears in one order only: LLVM's optimizer takes `a + b` and `b + a` for
// the same value.
//
// Ours: jaic's lane arithmetic follows the processor's.
#import "Basic";
#import "Extensions/SIMD";

quiet_nan :: (payload: u32) -> float {
    bits := 0x7fc00000 | payload;
    return (cast(*float) *bits).*;
}

show :: (name: string, v: Vector(float, 8)) {
    lanes := v.lanes;
    bits := cast(*u32) lanes.data;

    print("%", name);
    for 0..7 print(" %", formatInt(bits[it], base = 16));

    print("\n");
}

mix :: (a: Vector(float, 8), b: Vector(float, 8), k: float) #target_features "avx2" {
    x0 := k + 1;
    x1 := k + 2;
    x2 := k + 3;
    x3 := k + 4;
    x4 := k + 5;
    x5 := k + 6;
    x6 := k + 7;
    x7 := k + 8;
    x8 := k + 9;
    x9 := k + 10;

    ab := a + b;
    product := a * b;
    scaled := a * x0;

    show("a+b", ab);
    show("a*b", product);
    show("a*k", scaled);
    print("%\n", x0 + x1 + x2 + x3 + x4 + x5 + x6 + x7 + x8 + x9);
}

main :: () {
    mix(splat(Vector(float, 8), quiet_nan(1)), splat(Vector(float, 8), quiet_nan(2)), 1);
}
