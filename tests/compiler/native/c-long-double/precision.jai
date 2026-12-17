// Bit patterns of x87 extended-precision arithmetic on pseudo-random operands. The interpreter's
// soft-float output (`jaic -interp -target x86_64-...`) must match the hardware's (a native x86-64
// build) byte for byte.
#import "Basic";

// C's `long double` on the target: float64, float128 or the x87 format.
Long_Double :: #jaic_type long_double;
LONG_DOUBLE_IS_WIDE :: Long_Double != float64;

state: u64 = 0x1234_5678_9abc_def1;

next :: () -> u64 {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}

random_value :: () -> Long_Double {
    r := next();
    mantissa := cast(Long_Double) cast(s64) (r >> 11);
    k := cast(s64) (r & 63) - 32;
    scale: Long_Double = 1;
    two: Long_Double = 2;

    if k > 0 for 1..k scale *= two;
    if k < 0 for 1..-k scale /= two;

    v := mantissa * scale / 3;
    if r & 0x100 v = -v;

    return v;
}

dump :: (x: Long_Double) {
    bytes := cast(*u8) *x;
    for i: 0..9 print("%", formatInt(bytes[9 - i], base = 16, minimum_digits = 2));
    print(" ");
}

main :: () {
    acc: Long_Double = 1;

    for 1..300 {
        a := random_value();
        b := random_value();

        dump(a + b);
        dump(a - b);
        dump(a * b);
        dump(a / b);
        acc = acc * a / (b + 1) + a;
        dump(acc);
        print("% % % %|", a < b, a == b, cast(s64) a, cast(float64) b);
        if it % 4 == 0 print("\n");
    }

    print("\n");

    // A conversion to an integer saturates past its range and turns NaN into zero, as compiled code does.
    big: Long_Double = 1;
    for 1..70 big *= 2;

    zero: Long_Double = 0;
    nan := zero / zero;

    print("% % % % %\n", cast(s64) big, cast(s64) -big, cast(s64) nan, cast(u64) big, cast(s64) cast(Long_Double) 12345);
}
// Ours: C long double handling on each jaic backend and in the interpreter
