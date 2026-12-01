// -9223372036854775808 is the constant -2^63, which fits s64, with or without a cast.

#import "Basic";

main :: () {
    a := cast(s64) (-9223372036854775808); // the minus applies before the cast checks the range
    b: s64 = -9223372036854775808;

    print("% %\n", a, b);
    assert(a == b);
    print("ok\n");
}
