// A `long double` converts to `float16` rounded once, to the nearest half, ties to even.
// Through `float64` the value below would round twice: 1 + 2^-11 + 2^-60 loses its 2^-60 in a
// `float64`, leaving the tie 1 + 2^-11, which goes down to 1; the half nearest it is 1 + 2^-10.
#import "Basic";
#import "Math";

Long_Double :: #jaic_type long_double;

main :: () {
    one: Long_Double = 1;
    half_unit := one / 2048;
    tiny := one / cast(Long_Double) (1 << 60);

    above_tie := cast(float16) (one + half_unit + tiny);

    assert(cast(float32) above_tie == 1.0009765625, "rounded once, above the tie");

    tie := cast(float16) (one + half_unit);

    assert(cast(float32) tie == 1, "a tie goes to the even half");

    negative := cast(float16) (-one * 3 / 2);

    assert(cast(float32) negative == -1.5);

    too_big := cast(float16) (one * 70000);

    assert(cast(float32) too_big == FLOAT32_INFINITY, "past the largest half");

    print("ok\n");
}

// test.required_cpu: "x64"
// test.required_os: ["linux", "macos"]
// Ours: how jaic's backends print and convert the x87 long double
