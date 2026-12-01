// formatFloat rounds an exact tie to even, as IEEE 754's default rounding does for binary to decimal
// conversion: the digits come from the value's exact decimal expansion, and a tie keeps the even last digit.

#import "Basic";

main :: () {
    a := tprint("%", formatFloat(2.5, trailing_width = 0)); // exactly halfway between 2 and 3
    b := tprint("%", formatFloat(0.125, trailing_width = 2)); // exactly halfway between 0.12 and 0.13
    x := cast(float32) 123456.7890625; // exact in float32
    c := tprint("%", formatFloat(x, trailing_width = 6));

    print("2.5 with no decimals = % (want 2)\n", a);
    print("0.125 with 2 decimals = % (want 0.12)\n", b);
    print("123456.7890625 with 6 decimals = % (want 123456.789062)\n", c);
    assert(a == "2");
    assert(b == "0.12");
    assert(c == "123456.789062");
    print("ok\n");
}
