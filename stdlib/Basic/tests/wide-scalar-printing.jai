// `print` and `formatInt`/`formatFloat` on s128, u128, float128 and float16, and `string_to_int`
// into the 128-bit integers.
#import "Basic";

abs_half :: (h: float16) -> float16 {
    return cast,force(float16) ((cast,force(u16) h) & 0x7fff);
}

abs_quad :: (q: float128) -> float128 {
    return cast,force(float128) ((cast,force(u128) q) & ~(cast(u128) 1 << 127));
}

main :: () {
    big: s128 = -12345678901234567890;
    big *= 1000000000000;
    all_ones := ~cast(u128) 0;
    third: float128 = 1;
    third /= 3;
    tenth: float128 = 0.1;
    huge: float128 = 1;

    for 1..400 huge *= 10;

    print("% %\n", big, all_ones);
    print("%\n", formatInt(all_ones, base = 16));
    print("%\n", formatInt(cast(u128) 1 << 100, base = 2, digits_per_comma = 4, comma_string = "_"));
    print("%\n", formatInt(cast(s128) -42, minimum_digits = 40));
    print("% %\n", third, tenth);
    print("%\n", formatFloat(third, mode = .SHORTEST));
    print("%\n", formatFloat(tenth, mode = .SHORTEST));
    print("%\n", formatFloat(huge, mode = .SCIENTIFIC, trailing_width = 3));
    print("%\n", formatFloat(-third, trailing_width = 34));
    print("%\n", formatFloat(huge, mode = .SHORTEST));

    zero: float128;
    infinity := 1 / zero;

    quad_nan := zero / zero; // its sign is the machine's

    print("% % % % %\n", infinity, -infinity, quad_nan != quad_nan, abs_quad(quad_nan), -abs_quad(quad_nan));

    // float16: the shortest text is the fewest digits that read back as the same half.
    half_third := cast(float16) (1.0 / 3.0);
    half_tenth: float16 = 0.1;
    largest: float16 = 65504;
    smallest := cast,force(float16) cast(u16) 1;
    half_zero: float16;

    print("% % % %\n", half_third, half_tenth, largest, smallest);
    print("% % %\n", formatFloat(half_third, mode = .SHORTEST), formatFloat(half_tenth, mode = .SHORTEST), formatFloat(smallest, mode = .SHORTEST));
    print("% %\n", formatFloat(half_third, trailing_width = 12), formatFloat(largest, mode = .SCIENTIFIC, trailing_width = 2));
    nan := half_zero / half_zero; // its sign is the machine's

    print("% % % % %\n", 1 / half_zero, -1 / half_zero, -half_zero, nan != nan, abs_half(nan));

    value, ok := string_to_int("-170141183460469231731687303715884105728", 10, s128);

    assert(ok && value == cast(s128) 1 << 127);
    unsigned, fits := string_to_int("340282366920938463463374607431768211455", 10, u128);

    assert(fits && unsigned == all_ones);
    _, over := string_to_int("340282366920938463463374607431768211456", 10, u128);

    assert(!over);
}

// Cites: [@arjenwitteveen/jai-midi, module.jai:159], [@mimhufford/adventofcode, 2015/2015.jai:7]
//= stdout
//| -12345678901234567890000000000000 340282366920938463463374607431768211455
//| ffffffffffffffffffffffffffffffff
//| 1_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000
//| -0000000000000000000000000000000000000042
//| 0.333333 0.1
//| 0.3333333333333333333333333333333333
//| 0.1
//| 1e+400\x20\x20\x20\x20
//| -0.3333333333333333333333333333333333
//| 9.999999999999999999999999999999989e+399
//| Inf -Inf true NaN -NaN
//| 0.333252 0.099976 65504 0
//| 0.3333 0.1 6e-08
//| 0.333251953125 6.55e+04
//| Inf -Inf -0 true NaN
//= stderr
