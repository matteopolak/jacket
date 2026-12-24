// A float too large to hold a fraction prints its own magnitude, and follows `zero_removal` as a smaller one does.
// Ours: a large float prints its own digits.
#import "Basic";

main :: () {
    large: float64 = 10_000_000_000_000_000.0;

    print("%\n", large);
    print("%\n", formatFloat(large, zero_removal = .NO));
    print("%\n", formatFloat(large, zero_removal = .ONE_ZERO_AFTER_DECIMAL));
    print("%\n", formatFloat(-large, width = 26, zero_removal = .NO));

    // 2^53 + 2, and the two sides of the 18 digits that are printed.
    print("% % %\n", cast(float64) 9_007_199_254_740_994, cast(float64) 123_400_000_000_000_000, cast(float64) 150_000_000_000_000_000_000.0);
}

//= stdout
//| 10000000000000000
//| 10000000000000000.000000
//| 10000000000000000.0
//|  -10000000000000000.000000
//| 9007199254740994 123400000000000000 150000000000000000000
