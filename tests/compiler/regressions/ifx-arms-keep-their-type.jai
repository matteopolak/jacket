// An `ifx` whose arms share a type has that type, even under a wider target: arithmetic on it
// wraps in that type before the result widens.
#import "Basic";

main :: () {
    a: s8 = -14;
    b: s8 = 0;
    c := true;

    product: s64 = (ifx c then a else b) * a; // s8: 196 wraps to -60

    assert(product == -60);
    masked: s64 = ((ifx c then a else b) * a) | b;

    assert(masked == -60);
    with_constant: s64 = (ifx c then a else 5) * a; // 5 fits s8, so the arms are s8

    assert(with_constant == -60);

    u: u8 = 200;
    v: u8 = 10;
    sum: u32 = (ifx c then u else v) + u; // u8: 400 wraps to 144

    assert(sum == 144);

    small: u8 = 7;
    wide: s32 = 100000;
    mixed: s32 = ifx c then small else wide; // different types still meet in the target

    assert(mixed == 7);
    print("ok\n");
}
// Cites: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:25], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:37]
