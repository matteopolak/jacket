// The types of bare literals given to the scalar procedures, with Linear and Basic only: an
// integer literal gives an integer (`min(3, 7)` is an `s64`; `abs(-3)` is a `float32`, as in `Math`), a float literal
// given to a generic procedure a `float64`, and typed values keep their types.
#import "Basic";
#import "Extensions/Linear";

main :: () {
    print("abs(-3): % %\n", abs(-3), type_of(abs(-3)));
    print("abs(-2.5): % %\n", abs(-2.5), type_of(abs(-2.5)));
    print("min(3, 7): % %\n", min(3, 7), type_of(min(3, 7)));
    print("max(3, 7): % %\n", max(3, 7), type_of(max(3, 7)));
    print("clamp(-5, 0, 9): % %\n", clamp(-5, 0, 9), type_of(clamp(-5, 0, 9)));
    print("sign(-3): % %\n", sign(-3), type_of(sign(-3)));
    print("sign(-0.5): % %\n", sign(-0.5), type_of(sign(-0.5)));

    n: s32 = -4;
    u: u32 = 9;
    f: float64 = -1.5;

    print("abs(s32): % %\n", abs(n), type_of(abs(n)));
    print("abs(float64): % %\n", abs(f), type_of(abs(f)));
    print("min(u32, 3): % %\n", min(u, 3), type_of(min(u, 3)));
    print("max(u32, 3): % %\n", max(u, 3), type_of(max(u, 3)));
    print("clamp(u32, 1, 4): % %\n", clamp(u, 1, 4), type_of(clamp(u, 1, 4)));
    print("sign(u32): % %\n", sign(u), type_of(sign(u)));
    print("mix(0, 10, 0.5): % %\n", mix(0, 10, 0.5), type_of(mix(0, 10, 0.5)));
    print("recip(4): % %\n", recip(4), type_of(recip(4)));
}
