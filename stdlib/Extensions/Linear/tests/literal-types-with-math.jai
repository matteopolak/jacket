// The typed calls of `literal-types.jai` with Math imported before Linear. A typed integer keeps
// its type instead of becoming a `float64`. A bare integer literal goes to Math's float `abs`, as
// Math declares one, so the program types its literals.
#import "Basic";
#import "Math";
#import "Extensions/Linear";

main :: () {
    n: s32 = -4;
    u: u32 = 9;
    f: float64 = -1.5;

    print("abs(s32): % %\n", abs(n), type_of(abs(n)));
    print("abs(s64): % %\n", abs(cast(s64) -3), type_of(abs(cast(s64) -3)));
    print("abs(float64): % %\n", abs(f), type_of(abs(f)));
    print("min(u32, 3): % %\n", min(u, 3), type_of(min(u, 3)));
    print("max(u32, 3): % %\n", max(u, 3), type_of(max(u, 3)));
    print("clamp(u32, 1, 4): % %\n", clamp(u, 1, 4), type_of(clamp(u, 1, 4)));
    print("sign(u32): % %\n", sign(u), type_of(sign(u)));
    print("mix(float64): % %\n", mix(f, 2, 0.5), type_of(mix(f, 2, 0.5)));
    print("recip(float64): % %\n", recip(f), type_of(recip(f)));
}

//= stdout
//| abs(s32): 4 s32
//| abs(s64): 3 s64
//| abs(float64): 1.5 float64
//| min(u32, 3): 3 u32
//| max(u32, 3): 9 u32
//| clamp(u32, 1, 4): 4 u32
//| sign(u32): 1 u32
//| mix(float64): 0.25 float64
//| recip(float64): -0.666667 float64
